//! The states of decimals that a record keeps, against a model: the rows
//! an extreme takes, the partial states a merge takes, and the words of a
//! state against the state they hold.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "a test reports a failure by panicking"
)]

use anyhow::{Result, ensure};
use proptest::prelude::*;
use tessera_core::{RowMask, RowMaskView};
use tessera_kernels::decimal::{
    self, Decimal, ExtremeState, ExtremeValue, MAX_READ_SCALE, Offer, Partial, Partials, SUM_BOUND,
    Special, Sum, SumState, Term,
};
use tessera_testing::{bounded_sum, decimal_parts, flags, nrows, property};

fn selection(selected: &[bool]) -> Vec<u64> {
    words(selected.len(), |row| selected[row])
}

fn words(nrows: usize, bits: impl Fn(usize) -> bool) -> Vec<u64> {
    let mut words = vec![0; nrows.div_ceil(64)];
    for row in (0..nrows).filter(|&row| bits(row)) {
        words[row / 64] |= 1 << (row % 64);
    }
    words
}

fn bit(words: &[u64], row: usize) -> bool {
    words[row / 64] >> (row % 64) & 1 == 1
}

/// A sum: a value leaning to the bound's edges at a scale the batch reads,
/// and a count.
fn sum() -> impl Strategy<Value = Sum> {
    (bounded_sum(SUM_BOUND), 0..=MAX_READ_SCALE, 0..1_000_000_u64).prop_map(
        |(value, scale, count)| Sum {
            value,
            scale,
            count,
        },
    )
}

/// A special value of numeric.
fn special() -> impl Strategy<Value = Special> {
    prop_oneof![
        Just(Special::NaN),
        Just(Special::PositiveInfinity),
        Just(Special::NegativeInfinity),
    ]
}

/// A decimal leaning to the digit edges at a scale the batch reads.
fn read_decimal() -> impl Strategy<Value = Decimal> {
    decimal_parts(MAX_READ_SCALE).prop_map(|(value, scale)| Decimal::new(value, scale).unwrap())
}

/// The order `numeric_cmp` gives two values, by their place among the
/// specials and their values at scale 18; `None` for a longer value and
/// another finite one, which only the core orders.
fn numeric_order(left: ExtremeValue, right: ExtremeValue) -> Option<std::cmp::Ordering> {
    let place = |value: ExtremeValue| match value {
        ExtremeValue::Special(Special::NegativeInfinity) => (0, None),
        ExtremeValue::Decimal(decimal) => (
            1,
            Some(i128::from(decimal.value()) * 10_i128.pow(MAX_READ_SCALE - decimal.scale())),
        ),
        ExtremeValue::Empty | ExtremeValue::Numeric => (1, None),
        ExtremeValue::Special(Special::PositiveInfinity) => (2, None),
        ExtremeValue::Special(Special::NaN) => (3, None),
    };
    match (place(left), place(right)) {
        ((1, Some(left)), (1, Some(right))) => Some(left.cmp(&right)),
        ((1, _), (1, _)) => None,
        ((left, _), (right, _)) => Some(left.cmp(&right)),
    }
}

#[test]
fn extreme_states_offer_rows_in_numeric_order() {
    let value = prop_oneof![
        Just(ExtremeValue::Empty),
        read_decimal().prop_map(ExtremeValue::Decimal),
        special().prop_map(ExtremeValue::Special),
        Just(ExtremeValue::Numeric),
    ];
    let term = prop_oneof![
        1 => Just(Term::Null),
        1 => Just(Term::Other),
        // No source of an extreme gives one: taken as a longer value.
        1 => any::<i64>().prop_map(Term::Integer),
        2 => special().prop_map(Term::Special),
        6 => read_decimal().prop_map(Term::Decimal),
    ];
    property(
        (value, proptest::collection::vec(term, 0..64), any::<bool>()),
        |(first, terms, max)| -> Result<()> {
            let mut state = ExtremeState {
                value: first,
                pending: false,
            };
            let (mut best, mut pending) = (first, false);
            for term in terms {
                let offer = state.offer(term, max);
                let row = match term {
                    Term::Null => None,
                    Term::Decimal(decimal) => Some(ExtremeValue::Decimal(decimal)),
                    Term::Special(special) => Some(ExtremeValue::Special(special)),
                    Term::Integer(_) | Term::Other => Some(ExtremeValue::Numeric),
                };
                // The model: a row after one left, or one only the core
                // orders, is left; else the later of equal values wins.
                let expected = match row {
                    None => Offer::Kept,
                    Some(_) if pending => Offer::Rest,
                    Some(ExtremeValue::Numeric) => Offer::Rest,
                    Some(row) if best == ExtremeValue::Empty => {
                        best = row;
                        Offer::Taken
                    }
                    Some(row) => match numeric_order(row, best) {
                        None => Offer::Rest,
                        Some(order)
                            if order
                                == if max {
                                    std::cmp::Ordering::Less
                                } else {
                                    std::cmp::Ordering::Greater
                                } =>
                        {
                            Offer::Kept
                        }
                        Some(_) => {
                            best = row;
                            Offer::Taken
                        }
                    },
                };
                pending |= expected == Offer::Rest;
                ensure!(
                    offer == expected,
                    "{term:?} to {state:?}: {offer:?}, not {expected:?}"
                );
                ensure!(state.value == best && state.pending == pending, "{state:?}");
                let (value, flags) = state.to_words();
                ensure!(
                    ExtremeState::from_words(value, flags)? == state,
                    "{state:?} round trip"
                );
            }
            Ok(())
        },
    );
}

#[test]
fn extreme_states_refuse_unknown_words() {
    assert_eq!(ExtremeState::from_words(0, 0).unwrap(), ExtremeState::EMPTY);
    // A kind past the six, a flag past bit 11, a decimal of 19 digits.
    assert!(ExtremeState::from_words(0, 6 << 8).is_err());
    assert!(ExtremeState::from_words(0, 1 << 12).is_err());
    assert!(ExtremeState::from_words(10_u64.pow(18), 1 << 8).is_err());
}

/// Partial states by row, as a final aggregation's batch gives them.
#[derive(Clone, Debug)]
struct PartialRows(Vec<Partial>);

impl Partials for PartialRows {
    fn partial(&self, row: usize) -> Result<Partial> {
        Ok(self.0[row])
    }
}

#[test]
fn merged_partial_states_add_exactly_or_go_to_the_rest() {
    let partial = prop_oneof![
        1 => Just(Partial::Null),
        1 => Just(Partial::Other),
        8 => (sum(), any::<u8>()).prop_map(|(sum, flags)| Partial::State(SumState {
            sum,
            nan: flags % 13 == 0,
            positive_infinity: flags % 17 == 0,
            negative_infinity: flags % 19 == 0,
        })),
    ];
    let rows = nrows().prop_flat_map(move |nrows| {
        (
            proptest::collection::vec(partial.clone(), nrows).prop_map(PartialRows),
            flags(nrows),
            sum(),
        )
    });
    property(rows, |(partials, selected, start)| -> Result<()> {
        let nrows = partials.0.len();
        let rows = selection(&selected);
        let mut total = start;
        let mut rest = words(nrows, |_| true);
        decimal::merge_partials(
            &partials,
            RowMaskView::try_new(nrows, &rows).unwrap(),
            &mut total,
            &mut RowMask::try_new(nrows, &mut rest).unwrap(),
        )?;
        // The model: in row order, a state without flags whose sum the
        // total takes ([`Sum::add_many`], which its own tests hold to the
        // exact sum); any other state left.
        let mut model = start;
        for (row, partial) in partials.0.iter().enumerate() {
            let left = match partial {
                _ if !selected[row] => false,
                Partial::Null => false,
                Partial::Other => true,
                Partial::State(state) => {
                    let plain = !state.nan && !state.positive_infinity && !state.negative_infinity;
                    !(plain && model.add_many(state.sum.value, state.sum.scale, state.sum.count))
                }
            };
            ensure!(
                bit(&rest, row) == left,
                "row {row}: left {}",
                bit(&rest, row)
            );
        }
        ensure!(total == model, "{total:?} for {model:?}");
        Ok(())
    });
}

/// A decimal of the state's scale, or a sum of some, is added to its words
/// in place: the words come out as the decoded state's would, taken or not.
#[test]
fn a_state_takes_a_decimal_in_its_words_as_decoded() {
    property(
        (sum(), decimal_parts(MAX_READ_SCALE), any::<[bool; 3]>()),
        |(sum, (value, scale), [nan, positive_infinity, negative_infinity])| -> Result<()> {
            let state = SumState {
                sum,
                nan,
                positive_infinity,
                negative_infinity,
            };
            // The same scale one time in two or so: the fast path.
            for scale in [scale, sum.scale] {
                let term = Term::Decimal(Decimal::new(value, scale).unwrap());
                let mut words = state.to_words();
                let mut decoded = state;
                let taken = SumState::add_to(&mut words, term);
                ensure!(taken == decoded.add(term), "{state:?} + {term:?}");
                ensure!(words == decoded.to_words(), "{state:?} + {term:?}");
                let mut words = state.to_words();
                let mut decoded = state;
                let taken = SumState::add_many_to(&mut words, value.into(), scale, 3);
                ensure!(taken == decoded.sum.add_many(value.into(), scale, 3));
                ensure!(words == decoded.to_words(), "{state:?} + 3 in {value}");
            }
            Ok(())
        },
    );
}

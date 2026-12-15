//! The states of decimals that a record of a grouping keeps in its words:
//! of a sum or an average ([`SumState`]), as the core's `NumericAggState`
//! keeps it, and of `min` or `max` ([`ExtremeState`]); and the merge of
//! the partial states a partial grouping hands to the final one.
//! [`crate::decimal`] exports them beside the arithmetic they stand on.

use std::cmp::Ordering;

use anyhow::{Result, ensure};
use tessera_core::{RowMask, RowMaskView, check_rows, ones};

use crate::decimal::{
    Decimal, MAX_READ_SCALE, SUM_BOUND, SUM_COUNT_MOST, Special, Sum, Term, below_bound,
};

/// Merge the selected rows' partial states into `total`, as a plain final
/// aggregation merges its participants' sums ([`Sum::add_many`]), NULL
/// skipped. A state with NaN or an infinity, one the caller merges
/// ([`Partial::Other`]: it has a numeric rest), or one the sum refuses at
/// its bound goes to `rest`, whose other bits are cleared.
///
/// # Errors
///
/// Masks of different row counts, a sum past its bound, of a scale past 18
/// or of a count past [`SUM_COUNT_MOST`], or a partial state of another
/// format, fail before any mutation of `total`.
pub fn merge_partials(
    partials: &impl Partials,
    rows: RowMaskView<'_>,
    total: &mut Sum,
    rest: &mut RowMask<'_>,
) -> Result<()> {
    check_rows(rows.nrows(), &[rest.as_view().nrows()])?;
    ensure!(
        below_bound(total.value) && total.scale <= MAX_READ_SCALE && total.count <= SUM_COUNT_MOST,
        "a decimal sum past its bound"
    );
    let mut sum = *total;
    for_each_word(rows, |word, look| {
        let mut other = 0;
        for bit in ones(look) {
            match partials.partial(word * 64 + bit)? {
                Partial::Null => {}
                Partial::State(state)
                    if !state.nan
                        && !state.positive_infinity
                        && !state.negative_infinity
                        && sum.add_many(state.sum.value, state.sum.scale, state.sum.count) => {}
                _ => other |= 1 << bit,
            }
        }
        Ok(rest.set_word(word, other)?)
    })?;
    *total = sum;
    Ok(())
}

/// The selected rows of each word, with the word's index: the loop of the
/// batch functions of [`crate::decimal`]. Written out in
/// [`merge_partials`], it compiled an instruction longer.
fn for_each_word(
    rows: RowMaskView<'_>,
    mut visit: impl FnMut(usize, u64) -> Result<()>,
) -> Result<()> {
    for word in 0..rows.nrows().div_ceil(64) {
        visit(word, rows.word(word))?;
    }
    Ok(())
}

/// A row's partial state of a sum or an average, as a partial grouping
/// hands it to the final one, which merges it ([`SumState::merge`]).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Partial {
    /// SQL NULL, an empty state: skipped.
    Null,
    /// A state to merge.
    State(SumState),
    /// A state the caller must merge by the core's means: one with a
    /// numeric rest, a stored form not read in place.
    Other,
}

/// The partial states of a batch by row. The batch functions ask only for
/// selected rows, each at most once a call.
pub trait Partials {
    /// The partial state of a row.
    ///
    /// # Errors
    ///
    /// A value of another format.
    fn partial(&self, row: usize) -> Result<Partial>;
}

/// The state of a sum or an average of numeric (or of integers, as
/// decimals at scale 0) that a record keeps in [`SumState::WORDS`] words,
/// as the core's `NumericAggState` keeps it without its moving-aggregate
/// fields: the finite values' [`Sum`], and whether NaN, +Infinity and
/// -Infinity were met, which the core counts apart from the finite ones.
/// The words: the sum's `i128` low and high halves, the count, then the
/// scale in bits 0 to 7 with NaN, +Infinity and -Infinity at bits 8, 9
/// and 10. All zeros is the empty state.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct SumState {
    /// The finite values added.
    pub sum: Sum,
    /// NaN was met.
    pub nan: bool,
    /// +Infinity was met.
    pub positive_infinity: bool,
    /// -Infinity was met.
    pub negative_infinity: bool,
}

impl SumState {
    /// The words of a state.
    pub const WORDS: usize = 4;

    /// The state of its words.
    #[inline(always)]
    pub fn from_words(words: [u64; Self::WORDS]) -> Self {
        let value = (u128::from(words[1]) << 64 | u128::from(words[0])) as i128;
        Self {
            sum: Sum {
                value,
                scale: (words[3] & 0xFF) as u32,
                count: words[2],
            },
            nan: words[3] & 1 << 8 != 0,
            positive_infinity: words[3] & 1 << 9 != 0,
            negative_infinity: words[3] & 1 << 10 != 0,
        }
    }

    /// The words of the state.
    #[inline(always)]
    pub fn to_words(self) -> [u64; Self::WORDS] {
        let value = self.sum.value as u128;
        [
            value as u64,
            (value >> 64) as u64,
            self.sum.count,
            u64::from(self.sum.scale)
                | u64::from(self.nan) << 8
                | u64::from(self.positive_infinity) << 9
                | u64::from(self.negative_infinity) << 10,
        ]
    }

    /// Add the sum `value` of `count` decimals at `scale` to a state's
    /// words in place, as [`Sum::add_many`] adds it: false, the words
    /// unchanged, when the sum refuses it.
    #[inline(always)]
    pub fn add_many_to(
        words: &mut [u64; Self::WORDS],
        value: i128,
        scale: u32,
        count: u64,
    ) -> bool {
        let mut state = Self::from_words(*words);
        let taken = state.sum.add_many(value, scale, count);
        if taken {
            *words = state.to_words();
        }
        taken
    }

    /// Take a term into a state's words in place, as [`Self::add`] takes
    /// it: a decimal of the sum's scale, or an integer into a sum at scale
    /// 0, is added to the words without decoding the rest of the state.
    #[inline(always)]
    pub fn add_to(words: &mut [u64; Self::WORDS], term: Term) -> bool {
        if let Term::Decimal(decimal) = term
            && u64::from(decimal.scale()) == words[3] & 0xFF
        {
            return Self::add_in_place(words, decimal.value());
        }
        if let Term::Integer(value) = term
            && words[3] & 0xFF == 0
        {
            return Self::add_in_place(words, value);
        }
        let mut state = Self::from_words(*words);
        let taken = state.add(term);
        if taken {
            *words = state.to_words();
        }
        taken
    }

    /// Add a term of the state's scale to its words in place: false, the
    /// words unchanged, when the sum would reach the bound.
    #[inline(always)]
    fn add_in_place(words: &mut [u64; Self::WORDS], term: i64) -> bool {
        let stored = (u128::from(words[1]) << 64 | u128::from(words[0])) as i128;
        debug_assert!(below_bound(stored), "a sum state past its bound");
        let value = stored + i128::from(term);
        // The count one more, within an int64's most: past it, or wrapped
        // from 2^64 - 1 to 0, it reads as an int64 of 0 or less.
        let count = words[2].wrapping_add(1);
        // Below the bound in magnitude, both signs in one comparison.
        if (value + (SUM_BOUND - 1)) as u128 > (2 * (SUM_BOUND - 1)) as u128 || count as i64 <= 0 {
            return false;
        }
        words[0] = value as u64;
        words[1] = ((value as u128) >> 64) as u64;
        words[2] = count;
        true
    }

    /// Merge another state into this one, as the core's combine function
    /// merges two: the other's sum added at the larger of their scales
    /// ([`Sum::add_many`]), NaN and the infinities met in either kept;
    /// false, the state unchanged, when the sum refuses the other's at its
    /// bound.
    #[inline(always)]
    pub fn merge(&mut self, other: Self) -> bool {
        if !self
            .sum
            .add_many(other.sum.value, other.sum.scale, other.sum.count)
        {
            return false;
        }
        self.nan |= other.nan;
        self.positive_infinity |= other.positive_infinity;
        self.negative_infinity |= other.negative_infinity;
        true
    }

    /// Take a term: false, the state unchanged, for one the caller adds by
    /// the core's means (a longer value, or a decimal [`Sum::add`]
    /// refuses); NULL changes nothing.
    #[inline(always)]
    pub fn add(&mut self, term: Term) -> bool {
        match term {
            Term::Null => true,
            Term::Decimal(decimal) => self.sum.add(decimal),
            Term::Integer(value) => self.sum.add_many(i128::from(value), 0, 1),
            Term::Special(Special::NaN) => {
                self.nan = true;
                true
            }
            Term::Special(Special::PositiveInfinity) => {
                self.positive_infinity = true;
                true
            }
            Term::Special(Special::NegativeInfinity) => {
                self.negative_infinity = true;
                true
            }
            Term::Other => false,
        }
    }
}

/// What a state of `min` or `max` of numeric holds ([`ExtremeState`]).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExtremeValue {
    /// No value yet.
    Empty,
    /// A decimal.
    Decimal(Decimal),
    /// NaN or an infinity.
    Special(Special),
    /// A finite value the kernels do not compare, a longer one: its copy
    /// is the caller's, at the address in the state's last word.
    Numeric,
}

impl ExtremeValue {
    /// The place in `numeric_cmp`'s order apart from the finite values'
    /// own: -Infinity, finite, +Infinity, NaN (equal to NaN).
    #[inline(always)]
    fn rank(self) -> u8 {
        match self {
            Self::Special(Special::NegativeInfinity) => 0,
            Self::Empty | Self::Decimal(_) | Self::Numeric => 1,
            Self::Special(Special::PositiveInfinity) => 2,
            Self::Special(Special::NaN) => 3,
        }
    }

    /// The order of two values as `numeric_cmp` orders them, `None` when
    /// only the core can tell: a longer value and another finite one.
    #[inline(always)]
    fn compare(self, other: Self) -> Option<Ordering> {
        match (self, other) {
            (Self::Decimal(left), Self::Decimal(right)) => Some(left.compare(right)),
            _ => {
                let (left, right) = (self.rank(), other.rank());
                (left != right || left != 1).then(|| left.cmp(&right))
            }
        }
    }
}

/// What [`ExtremeState::offer`] did with a row.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Offer {
    /// NULL, or a value that loses to the state's.
    Kept,
    /// The row's value is the state's now.
    Taken,
    /// The caller compares the row by the core's means; the state is
    /// pending until it has.
    Rest,
}

/// The state of `min` or `max` of numeric that a record keeps in
/// [`ExtremeState::WORDS`] words, as `numeric_smaller` and `numeric_larger`
/// keep their extreme, a later value equal to it taking its place: a
/// decimal's value, then the flags (the decimal's scale in bits 0 to 7, the
/// kind in bits 8 to 10, pending at bit 11), then the address of the
/// caller's copy of a value of kind [`ExtremeValue::Numeric`], which the
/// kernels never write. All zeros is the empty state.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ExtremeState {
    /// The extreme.
    pub value: ExtremeValue,
    /// A row of the group went to the caller in this batch: the group's
    /// later rows follow it there, so that the rows reach the state in
    /// their order.
    pub pending: bool,
}

impl ExtremeState {
    /// The words of a state.
    pub const WORDS: usize = 3;

    /// The empty state.
    pub const EMPTY: Self = Self {
        value: ExtremeValue::Empty,
        pending: false,
    };

    /// The bit of a pending state in its flags word.
    pub const PENDING: u64 = 1 << 11;

    /// The state of its first two words, the value and the flags.
    ///
    /// # Errors
    ///
    /// Flags of an unknown kind, or a decimal past its digits or scale.
    #[inline(always)]
    pub fn from_words(value: u64, flags: u64) -> Result<Self> {
        let decimal = || {
            Decimal::new(value as i64, (flags & 0xFF) as u32)
                .ok_or_else(|| anyhow::anyhow!("an extreme's decimal past its range"))
        };
        let value = match flags >> 8 & 7 {
            0 => ExtremeValue::Empty,
            1 => ExtremeValue::Decimal(decimal()?),
            2 => ExtremeValue::Special(Special::NaN),
            3 => ExtremeValue::Special(Special::PositiveInfinity),
            4 => ExtremeValue::Special(Special::NegativeInfinity),
            5 => ExtremeValue::Numeric,
            kind => anyhow::bail!("an extreme of kind {kind}"),
        };
        ensure!(flags & !0xFFF == 0, "an extreme's flags past their bits");
        Ok(Self {
            value,
            pending: flags & Self::PENDING != 0,
        })
    }

    /// The state's first two words, the value and the flags.
    #[inline(always)]
    pub fn to_words(self) -> (u64, u64) {
        let (value, scale, kind) = match self.value {
            ExtremeValue::Empty => (0, 0, 0),
            ExtremeValue::Decimal(decimal) => (decimal.value() as u64, decimal.scale(), 1),
            ExtremeValue::Special(Special::NaN) => (0, 0, 2),
            ExtremeValue::Special(Special::PositiveInfinity) => (0, 0, 3),
            ExtremeValue::Special(Special::NegativeInfinity) => (0, 0, 4),
            ExtremeValue::Numeric => (0, 0, 5),
        };
        let pending = if self.pending { Self::PENDING } else { 0 };
        (value, u64::from(scale) | kind << 8 | pending)
    }

    /// Offer a row's term to `max` (or `min`, `max` false): taken when it
    /// beats the state's value or equals it, sent to the caller (and the
    /// state pending) when the state is pending, the term is a longer
    /// value, or only the core can order the two.
    #[inline(always)]
    pub fn offer(&mut self, term: Term, max: bool) -> Offer {
        let row = match term {
            Term::Null => return Offer::Kept,
            _ if self.pending => return Offer::Rest,
            Term::Decimal(decimal) => ExtremeValue::Decimal(decimal),
            Term::Special(special) => ExtremeValue::Special(special),
            // An integer comes from no source of an extreme.
            Term::Integer(_) | Term::Other => {
                self.pending = true;
                return Offer::Rest;
            }
        };
        if self.value != ExtremeValue::Empty {
            let Some(order) = row.compare(self.value) else {
                self.pending = true;
                return Offer::Rest;
            };
            if order
                == if max {
                    Ordering::Less
                } else {
                    Ordering::Greater
                }
            {
                return Offer::Kept;
            }
        }
        self.value = row;
        Offer::Taken
    }
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sum_states_keep_specials_and_round_trip_their_words() {
        let mut state = SumState::default();
        assert_eq!(state.to_words(), [0; SumState::WORDS]);
        assert!(state.add(Term::Null));
        assert!(state.add(Term::Decimal(Decimal::new(-15, 1).unwrap())));
        assert!(state.add(Term::Special(Special::NegativeInfinity)));
        assert!(!state.add(Term::Other));
        assert!(state.add(Term::Special(Special::NaN)));
        assert_eq!(
            (state.sum.value, state.sum.scale, state.sum.count),
            (-15, 1, 1)
        );
        assert!(state.nan && state.negative_infinity && !state.positive_infinity);
        for sample in [
            state,
            SumState {
                sum: Sum {
                    value: -(SUM_BOUND - 1),
                    scale: 18,
                    count: u64::MAX,
                },
                positive_infinity: true,
                ..SumState::default()
            },
        ] {
            assert_eq!(SumState::from_words(sample.to_words()), sample);
        }
        assert_eq!(
            state.to_words()[3],
            1 | 1 << 8 | 1 << 10,
            "scale 1 with NaN and -Infinity"
        );
        // A term of the sum's scale in place: added below the bound of
        // either sign, refused at it, the words unchanged.
        for sign in [1, -1] {
            let near = SumState {
                sum: Sum {
                    value: sign * (SUM_BOUND - 10),
                    scale: 2,
                    count: 3,
                },
                ..SumState::default()
            };
            let mut words = near.to_words();
            assert!(SumState::add_to(
                &mut words,
                Term::Decimal(Decimal::new(sign as i64 * 9, 2).unwrap())
            ));
            assert_eq!(
                SumState::from_words(words).sum.value,
                sign * (SUM_BOUND - 1)
            );
            assert_eq!(SumState::from_words(words).sum.count, 4);
            let before = words;
            assert!(!SumState::add_to(
                &mut words,
                Term::Decimal(Decimal::new(sign as i64, 2).unwrap())
            ));
            assert_eq!(words, before);
        }
    }

    /// A batch of no rows: the checks on the way in alone.
    struct NoRows;

    impl Partials for NoRows {
        fn partial(&self, _: usize) -> Result<Partial> {
            Ok(Partial::Null)
        }
    }

    #[test]
    fn a_merge_refuses_a_sum_past_its_bound_or_count() {
        let rows = RowMaskView::try_new(0, &[]).unwrap();
        let mut none = [0_u64; 0];
        let mut rest = RowMask::try_new(0, &mut none).unwrap();
        for (value, count) in [(i128::MIN, 0), (0, SUM_COUNT_MOST + 1)] {
            let mut total = Sum {
                value,
                scale: 0,
                count,
            };
            assert!(merge_partials(&NoRows, rows, &mut total, &mut rest).is_err());
        }
    }

    #[test]
    fn a_state_counts_within_an_int64() {
        let state = |count| SumState {
            sum: Sum {
                value: 0,
                scale: 0,
                count,
            },
            ..SumState::default()
        };
        let mut words = state(SUM_COUNT_MOST).to_words();
        let before = words;
        let one = Decimal::new(1, 0).unwrap();
        assert!(!SumState::add_to(&mut words, Term::Decimal(one)));
        assert!(!SumState::add_to(&mut words, Term::Integer(i64::MAX)));
        assert_eq!(words, before);
        let half = SUM_COUNT_MOST / 2 + 1;
        assert!(!state(half).merge(state(half)));
    }
}

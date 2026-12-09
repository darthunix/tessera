//! Strategies that generate queries, for proptest: it draws them from a
//! seed and, when one fails, shrinks it to a small one that still fails.
//!
//! Expressions are built by depth and type: at depth 0 a column of the
//! type in scope or a literal of it, at each next depth those or an
//! operation over expressions of the previous depth. Simpler choices come
//! first in each union, so shrinking moves a failing query towards leaves
//! and away from operations.

use std::collections::HashMap;

use proptest::collection::vec;
use proptest::prelude::*;
use proptest::sample::select;
use proptest::strategy::Union;

use crate::ast::{Expr, Grouping, Join, JoinKind, Query, Select, SetOp, Settings, quote};
use crate::schema::{Column, TABLES, Table, Ty};

/// Every type an expression may have.
const TYPES: [Ty; 9] = [
    Ty::Int4,
    Ty::Int8,
    Ty::Int2,
    Ty::Numeric,
    Ty::Float8,
    Ty::Text,
    Ty::Date,
    Ty::Timestamp,
    Ty::Bool,
];

/// The depth of the expressions of a query.
const DEPTH: u32 = 2;

/// The collations a text expression may be put under, which the setup
/// makes where they are not built in: C, the builtin provider's C.UTF-8,
/// `lc` of libc for a language, and `nd`, ICU's nondeterministic one that
/// ignores case. Where an output stands for equal values, as a group's key
/// or the least of them does, only a deterministic one: under `nd` equal
/// values differ in their bytes, and which of them stands is not defined.
const COLLATIONS: [&str; 4] = ["C", "pg_c_utf8", "lc", "nd"];
const DETERMINISTIC: [&str; 3] = ["C", "pg_c_utf8", "lc"];
/// The collations the argument of a regular expression may be put under,
/// whose cases differ: C's of ASCII alone, the builtin provider's and
/// ICU's root's simple mappings of Unicode, and those of libc for a
/// language and Turkish, which the setup makes, whose `i` and `I` are not
/// each other's cases. Deterministic alone: the core refuses `nd`. A
/// result of a regular expression carries its argument's collation into
/// what uses it, as `upper` or an order: more cover, kept.
const REGEXP_COLLATIONS: [&str; 5] = ["C", "pg_c_utf8", "lc", "und-x-icu", "tr"];

/// The patterns of `regexp_replace`, of the forms the crate pg-regex
/// compiles but `***:\d+`, whose director `***:` it refuses, so that the
/// core's function computes it: over the drawn strings they match at the
/// start, inside, at the end, empty and not at all, with groups,
/// characters of two and three bytes, and anchors around a group and a
/// tail, as ClickBench's query 29 has; patterns in capitals, as one of
/// ASCII letters, and of one letter of the worlds of case, whose cases a
/// call without regard to case takes from the collation: `i`, `I`, `ı`
/// and `İ`, which Turkish pairs otherwise than other languages, and `ſ`,
/// whose cases are `ſ` and `S` but not `s`; and classes, escapes and
/// names, alone, negated and in a bracket expression. The crate takes a
/// class's characters from the collation: of ASCII alone under C, and
/// beyond it under the others, whose classes differ over the edges of
/// text, spaces, digits and a numeral beyond ASCII. Where case does not
/// matter, `[[:upper:]]` is `[[:alpha:]]`. Last, constraints: anchors
/// beside a `|` outside every group, inside a group and in a quantified
/// group, which read no fact of a collation; and bounds of a word, which
/// read `alnum`: whole under C, where the crate computes every row, and
/// over ASCII alone under the others, where it computes the strings of
/// ASCII and gives a string past ASCII up to the core's function where
/// its search would walk it. On PostgreSQL 18 under ICU the step gives
/// the crate no class, so the core's function computes every pattern of
/// classes and of bounds there, and every call without regard to case.
const REGEXP_PATTERNS: [&str; 36] = [
    "a",
    "x*",
    "qq",
    "^a",
    "e$",
    "\u{e9}|\u{df}",
    "[\u{e9}\u{df}]+",
    "\u{65e5}\u{672c}.",
    "z{2,3}",
    "(a)(p+)",
    "^(.)(.*)$",
    "^([^%_ ]+)[%_ ].*$",
    "^(?:a|A)?([^%]+)%.*$",
    r"***:\d+",
    "APPLE",
    "CAF\u{c9}",
    "[A-F]+",
    "i",
    "I",
    "\u{131}",
    "\u{130}",
    "\u{17f}",
    r"\s+",
    r"\w+",
    r"\D",
    "[[:alpha:]]+",
    "[^[:alnum:]]",
    r"[\w.-]+",
    "[[:upper:]]",
    "^ +| +$",
    "(^|p)p",
    "e(,|$)",
    "^a|e$",
    r"\yapp",
    r"\m[a-z]+\M",
    "(?:^a)*p",
];
/// The replacements of `regexp_replace`: plain text, a group, the match,
/// two groups, and a backslash.
const REGEXP_REPLACEMENTS: [&str; 7] = ["", "#", "\u{df}", r"\1", r"\&", r"<\2\1>", r"\\"];
/// The flags of `regexp_replace`: empty, `g`, `i`, `gi`, `ig` and `c`, which
/// Tessera takes, the last of `i` and `c` deciding whether case matters,
/// and `gx`, which it leaves to the core's function, as it leaves every
/// letter but `g`, `i` and `c`.
const REGEXP_FLAGS: [&str; 7] = ["", "g", "i", "gi", "ig", "c", "gx"];
/// The flags of `regexp_like` and `regexp_match` that Tessera takes: `i`,
/// `c`, `ic` and `ci`, the last of `i` and `c` deciding. Their `g` it
/// leaves to the core's function, which raises its error.
const MATCH_FLAGS: [&str; 4] = ["i", "c", "ic", "ci"];
/// The starts of `regexp_replace`, a character from 1: the first, inside
/// the drawn strings or just past the short ones, and past every string.
const REGEXP_STARTS: [i32; 5] = [1, 2, 3, 6, i32::MAX];
/// The match `regexp_replace` replaces from its start, `N`: 0 for every
/// one, the first, and two past it.
const REGEXP_COUNTS: [i32; 4] = [0, 1, 2, 3];
/// Patterns the crate pg-regex takes for a filter alone, which the core
/// compiles without its groups: quantified groups and `|` over a branch
/// with a group. A match leaves them to the core's function.
const FILTER_PATTERNS: [&str; 4] = [
    "(caf)?\u{e9}",
    "(a|\u{df})+e",
    "(p|P)+(le|LE)$",
    "(\u{65e5}|z)z|_",
];
/// The patterns of `SIMILAR TO` and of `substring` by one, each with its
/// escape: `\`, which `SIMILAR TO` writes as no ESCAPE clause, or `#` for
/// the form of the standard, whose escaped double quotes mark the piece
/// `substring` returns, and which the crate leaves to the core. `\d`
/// is a class, which the crate takes.
const SIMILAR_PATTERNS: [(&str, &str); 12] = [
    ("%a%", "\\"),
    ("(a|A)pple", "\\"),
    ("a%|%e", "\\"),
    ("%(\u{e9}|\u{df})%", "\\"),
    ("[a-f]*", "\\"),
    ("caf_%", "\\"),
    ("\u{65e5}\u{672c}%", "\\"),
    ("%\\%%", "\\"),
    ("_", "\\"),
    ("%\\d%", "\\"),
    ("%#\"a_#\"%", "#"),
    ("caf#\"_#\"", "#"),
];
/// The subscripts of `regexp_match`'s array: the match or a group, 0 and
/// -1, which are no element, and 3, past the pieces of every pattern.
const SUBSCRIPTS: [i32; 5] = [-1, 0, 1, 2, 3];

/// A pattern of `~`, `!~`, `~*`, `!~*`, `regexp_like` and `regexp_match`:
/// one of `regexp_replace`'s or one a filter alone takes.
fn match_pattern() -> BoxedStrategy<Expr> {
    let patterns: Vec<&str> = REGEXP_PATTERNS
        .iter()
        .chain(&FILTER_PATTERNS)
        .copied()
        .collect();
    select(patterns)
        .prop_map(|pattern| Expr::literal(quote(pattern)))
        .boxed()
}

/// The flags of `regexp_like` or `regexp_match` half the time, as a last
/// argument; none first, so that shrinking drops them. `g` a time in nine:
/// its error fails the whole query in both modes.
fn match_flags() -> impl Strategy<Value = Option<Expr>> {
    proptest::option::of(
        prop_oneof![8 => select(MATCH_FLAGS.to_vec()), 1 => Just("g")]
            .prop_map(|flags| Expr::literal(quote(flags))),
    )
}

/// `regexp_match` of a text expression, an array of text, its argument
/// under a collation of the regular expressions now and then, with flags
/// half the time.
fn regexp_match(text: BoxedStrategy<Expr>) -> BoxedStrategy<Expr> {
    (
        collated(text, &REGEXP_COLLATIONS),
        match_pattern(),
        match_flags(),
    )
        .prop_map(|(arg, pattern, flags)| Expr::Call {
            name: "regexp_match",
            args: [arg, pattern].into_iter().chain(flags).collect(),
        })
        .boxed()
}

/// `regexp_replace` of a text expression, under a collation of the regular
/// expressions now and then, in one of its forms: of three arguments; with
/// flags; with a start; with a start and `N`, and with flags after them a
/// time in three.
fn regexp_replace(text: BoxedStrategy<Expr>) -> BoxedStrategy<Expr> {
    let flags = || select(REGEXP_FLAGS.to_vec()).prop_map(|flags| Expr::literal(quote(flags)));
    let number = |numbers: &[i32]| {
        select(numbers.to_vec()).prop_map(|number| Expr::literal(number.to_string()))
    };
    let rest = prop_oneof![
        Just(Vec::new()),
        flags().prop_map(|flags| vec![flags]),
        number(&REGEXP_STARTS).prop_map(|start| vec![start]),
        (
            number(&REGEXP_STARTS),
            number(&REGEXP_COUNTS),
            proptest::option::weighted(0.35, flags()),
        )
            .prop_map(|(start, count, flags)| [start, count].into_iter().chain(flags).collect()),
    ];
    (
        collated(text, &REGEXP_COLLATIONS),
        select(REGEXP_PATTERNS.to_vec()),
        select(REGEXP_REPLACEMENTS.to_vec()),
        rest,
    )
        .prop_map(|(arg, pattern, replacement, rest)| Expr::Call {
            name: "regexp_replace",
            args: [
                arg,
                Expr::literal(quote(pattern)),
                Expr::literal(quote(replacement)),
            ]
            .into_iter()
            .chain(rest)
            .collect(),
        })
        .boxed()
}

/// A piece of a match as text: an element of `regexp_match`'s array, or
/// `substring` by a pattern, POSIX's or SIMILAR's with its escape.
fn regexp_piece(text: BoxedStrategy<Expr>) -> BoxedStrategy<Expr> {
    let element =
        (regexp_match(text.clone()), select(SUBSCRIPTS.to_vec())).prop_map(|(array, index)| {
            Expr::Subscript {
                arg: boxed(array),
                index,
            }
        });
    let posix =
        (collated(text.clone(), &REGEXP_COLLATIONS), match_pattern()).prop_map(|(arg, pattern)| {
            Expr::Call {
                name: "substring",
                args: vec![arg, pattern],
            }
        });
    let similar = (
        collated(text, &REGEXP_COLLATIONS),
        select(SIMILAR_PATTERNS.to_vec()),
    )
        .prop_map(|(arg, (pattern, escape))| Expr::Call {
            name: "substring",
            args: vec![
                arg,
                Expr::literal(quote(pattern)),
                Expr::literal(quote(escape)),
            ],
        });
    prop_oneof![3 => element, 2 => posix, 1 => similar].boxed()
}

/// A text expression as it is, or under one of `collations`: as it is
/// first, so that shrinking drops the collation. One collation an
/// expression, put on one side, so that no two meet.
fn collated(expr: BoxedStrategy<Expr>, collations: &[&'static str]) -> BoxedStrategy<Expr> {
    (
        expr,
        proptest::option::weighted(0.35, select(collations.to_vec())),
    )
        .prop_map(|(arg, collation)| match collation {
            Some(collation) => Expr::Collate {
                arg: boxed(arg),
                collation,
            },
            None => arg,
        })
        .boxed()
}

/// The columns a query's expressions may read: each with the position of
/// its table in the FROM list.
#[derive(Clone, Debug, Default)]
pub struct Scope {
    pub columns: Vec<(usize, Column)>,
}

impl Scope {
    pub fn of(tables: &[Table]) -> Scope {
        Scope {
            columns: tables
                .iter()
                .enumerate()
                .flat_map(|(index, table)| table.columns.iter().map(move |column| (index, *column)))
                .collect(),
        }
    }

    fn of_type(&self, ty: Ty) -> Vec<Expr> {
        self.columns
            .iter()
            .filter(|(_, column)| column.ty == ty)
            .map(|(table, column)| Expr::Column {
                table: *table,
                name: column.name,
            })
            .collect()
    }
}

fn boxed(expr: Expr) -> Box<Expr> {
    Box::new(expr)
}

/// A literal of the type: its edges often, NULL now and then.
pub fn literal(ty: Ty) -> BoxedStrategy<Expr> {
    let cast = move |text: String| Expr::literal(format!("{}::{}", quote(&text), ty.sql()));
    let value: BoxedStrategy<Expr> = match ty {
        Ty::Int4 => prop_oneof![
            -50_i32..=50,
            select(vec![
                i32::MIN,
                i32::MIN + 1,
                -1,
                0,
                1,
                i32::MAX - 1,
                i32::MAX
            ]),
        ]
        .prop_map(move |v| cast(v.to_string()))
        .boxed(),
        Ty::Int8 => prop_oneof![
            -50_i64..=50,
            select(vec![
                i64::MIN,
                i64::MIN + 1,
                i64::from(i32::MIN),
                i64::from(i32::MAX),
                4_294_967_296,
                -1,
                0,
                1,
                i64::MAX
            ]),
        ]
        .prop_map(move |v| cast(v.to_string()))
        .boxed(),
        Ty::Int2 => prop_oneof![
            -50_i16..=50,
            select(vec![i16::MIN, i16::MIN + 1, -1, 0, 1, i16::MAX]),
        ]
        .prop_map(move |v| cast(v.to_string()))
        .boxed(),
        Ty::Numeric => prop_oneof![
            (-10_000_i64..=10_000, 0_u32..=4).prop_map(|(value, scale)| {
                let divisor = 10_i64.pow(scale);
                let sign = if value < 0 { "-" } else { "" };
                let magnitude = value.unsigned_abs();
                if scale == 0 {
                    format!("{value}")
                } else {
                    format!(
                        "{sign}{}.{:0width$}",
                        magnitude / divisor.unsigned_abs(),
                        magnitude % divisor.unsigned_abs(),
                        width = scale as usize
                    )
                }
            }),
            select(vec![
                "0",
                "-0.01",
                "9999999999.99",
                "999999999999999999",
                "0.000001",
                "1e20",
                "NaN",
            ])
            .prop_map(String::from),
        ]
        .prop_map(cast)
        .boxed(),
        Ty::Float8 => prop_oneof![
            (-200_i32..=200).prop_map(|quarters| (f64::from(quarters) / 4.0).to_string()),
            select(vec!["NaN", "Infinity", "-Infinity", "-0", "1e308"]).prop_map(String::from),
        ]
        .prop_map(cast)
        .boxed(),
        Ty::Text => prop_oneof![
            vec(
                select(vec![
                    'a', 'b', ' ', '%', '_', 'A', 'z', '\u{e9}', '\u{c9}', '\u{df}'
                ]),
                0..4
            )
            .prop_map(|chars| chars.into_iter().collect::<String>()),
            select(vec!["", " ", "zzzz", "a%b", "SS", "e\u{301}", "\u{1f600}"])
                .prop_map(String::from),
        ]
        .prop_map(cast)
        .boxed(),
        Ty::Date => (-2000_i32..=2000)
            .prop_map(|days| Expr::literal(format!("(date '2000-01-01' + {days})")))
            .boxed(),
        Ty::Timestamp => (-48_000_i32..=48_000)
            .prop_map(|hours| {
                Expr::literal(format!(
                    "(timestamp '2000-01-01' + interval '{hours} hours')"
                ))
            })
            .boxed(),
        Ty::Bool => select(vec!["true", "false"])
            .prop_map(Expr::literal)
            .boxed(),
    };
    Union::new_weighted(vec![
        (12, value),
        (
            1,
            Just(Expr::literal(format!("NULL::{}", ty.sql()))).boxed(),
        ),
    ])
    .boxed()
}

/// A leaf of the type: a column in scope three times in four, else a
/// literal.
fn leaf(ty: Ty, scope: &Scope) -> BoxedStrategy<Expr> {
    let columns = scope.of_type(ty);
    if columns.is_empty() {
        return literal(ty);
    }
    Union::new_weighted(vec![(3, select(columns).boxed()), (1, literal(ty))]).boxed()
}

/// Expressions of every type up to `depth`.
pub fn expressions(scope: &Scope, depth: u32) -> HashMap<Ty, BoxedStrategy<Expr>> {
    let mut level: HashMap<Ty, BoxedStrategy<Expr>> =
        TYPES.iter().map(|&ty| (ty, leaf(ty, scope))).collect();
    for _ in 0..depth {
        let next = TYPES
            .iter()
            .map(|&ty| {
                let mut options = vec![(4, level[&ty].clone())];
                options.extend(composites(ty, &level, scope));
                (ty, Union::new_weighted(options).boxed())
            })
            .collect();
        level = next;
    }
    level
}

/// The operations that give a value of `ty` from the expressions of the
/// previous depth, `below`.
fn composites(
    ty: Ty,
    below: &HashMap<Ty, BoxedStrategy<Expr>>,
    scope: &Scope,
) -> Vec<(u32, BoxedStrategy<Expr>)> {
    let same = || below[&ty].clone();
    let bools = || below[&Ty::Bool].clone();
    let binary = |ops: Vec<&'static str>| {
        (select(ops), same(), same())
            .prop_map(|(op, left, right)| Expr::Binary {
                op,
                left: boxed(left),
                right: boxed(right),
            })
            .boxed()
    };
    let case = (bools(), same(), same())
        .prop_map(|(when, then, otherwise)| Expr::Case {
            when: boxed(when),
            then: boxed(then),
            otherwise: boxed(otherwise),
        })
        .boxed();
    let coalesce = (same(), same())
        .prop_map(|(first, second)| Expr::Call {
            name: "coalesce",
            args: vec![first, second],
        })
        .boxed();
    let call = |name: &'static str| {
        same()
            .prop_map(move |arg| Expr::Call {
                name,
                args: vec![arg],
            })
            .boxed()
    };
    let cast_from = |from: Ty| {
        below[&from]
            .clone()
            .prop_map(move |arg| Expr::Cast {
                arg: boxed(arg),
                ty,
            })
            .boxed()
    };
    let mut options = vec![(1, case), (1, coalesce)];
    match ty {
        Ty::Int2 | Ty::Int4 | Ty::Int8 => {
            options.push((4, binary(vec!["+", "-", "*", "/", "%"])));
            options.push((
                1,
                same()
                    .prop_map(|arg| Expr::Prefix {
                        op: "-",
                        arg: boxed(arg),
                    })
                    .boxed(),
            ));
            options.push((1, call("abs")));
            let other = if ty == Ty::Int8 { Ty::Int4 } else { Ty::Int8 };
            options.push((1, cast_from(other)));
            if ty == Ty::Int4 {
                options.push((
                    1,
                    below[&Ty::Text]
                        .clone()
                        .prop_map(|arg| Expr::Call {
                            name: "length",
                            args: vec![arg],
                        })
                        .boxed(),
                ));
            }
        }
        Ty::Numeric => {
            options.push((4, binary(vec!["+", "-", "*", "/"])));
            options.push((1, call("abs")));
            options.push((
                1,
                (same(), 0_i32..=4)
                    .prop_map(|(arg, places)| Expr::Call {
                        name: "round",
                        args: vec![arg, Expr::literal(places.to_string())],
                    })
                    .boxed(),
            ));
            options.push((1, cast_from(Ty::Int4)));
            options.push((1, cast_from(Ty::Int8)));
        }
        Ty::Float8 => {
            options.push((3, binary(vec!["+", "-", "*"])));
            options.push((1, call("abs")));
            options.push((1, cast_from(Ty::Int4)));
        }
        Ty::Text => {
            options.push((2, binary(vec!["||"])));
            // The case of a character is the collation's: of the argument,
            // under a deterministic one now and then.
            for name in ["lower", "upper"] {
                options.push((
                    1,
                    collated(same(), &DETERMINISTIC)
                        .prop_map(move |arg| Expr::Call {
                            name,
                            args: vec![arg],
                        })
                        .boxed(),
                ));
            }
            options.push((
                1,
                (same(), 0_i32..=4, 0_i32..=4)
                    .prop_map(|(arg, from, count)| Expr::Call {
                        name: "substr",
                        args: vec![
                            arg,
                            Expr::literal(from.to_string()),
                            Expr::literal(count.to_string()),
                        ],
                    })
                    .boxed(),
            ));
            // A text column of the scope half the time: the batch step
            // reads its strings as they are stored, the long one among them.
            let columns = scope.of_type(Ty::Text);
            let argument = if columns.is_empty() {
                same()
            } else {
                prop_oneof![same(), select(columns)].boxed()
            };
            options.push((2, regexp_replace(argument)));
            options.push((2, regexp_piece(same())));
            options.push((1, cast_from(Ty::Int4)));
        }
        Ty::Date => {
            options.push((
                2,
                (same(), select(vec!["+", "-"]), -40_i32..=40)
                    .prop_map(|(date, op, days)| Expr::Binary {
                        op,
                        left: boxed(date),
                        right: boxed(Expr::literal(format!("{days}"))),
                    })
                    .boxed(),
            ));
        }
        Ty::Timestamp => {
            options.push((1, cast_from(Ty::Date)));
            options.push((
                1,
                (same(), -100_i32..=100)
                    .prop_map(|(stamp, hours)| Expr::Binary {
                        op: "+",
                        left: boxed(stamp),
                        right: boxed(Expr::literal(format!("interval '{hours} hours'"))),
                    })
                    .boxed(),
            ));
        }
        Ty::Bool => options.extend(predicates(below, scope)),
    }
    options
}

/// The conditions over expressions of the previous depth: comparisons,
/// NULL tests, ranges, lists, patterns and their connectives.
fn predicates(
    below: &HashMap<Ty, BoxedStrategy<Expr>>,
    scope: &Scope,
) -> Vec<(u32, BoxedStrategy<Expr>)> {
    // Compare the types the query reads more than the others.
    let mut read: Vec<Ty> = scope
        .columns
        .iter()
        .map(|(_, column)| column.ty)
        .filter(|ty| *ty != Ty::Bool)
        .collect();
    read.dedup();
    if read.is_empty() {
        read.push(Ty::Int4);
    }
    let any_compared = select(read).prop_flat_map({
        let below = below.clone();
        move |ty| {
            // The right side: the same type, or another of the family.
            let partner = if ty.is_integer() {
                prop_oneof![
                    Just(ty),
                    select(vec![Ty::Int2, Ty::Int4, Ty::Int8, Ty::Numeric])
                ]
                .boxed()
            } else {
                Just(ty).boxed()
            };
            let below = below.clone();
            (Just(ty), partner).prop_flat_map(move |(left, right)| {
                let first = if left == Ty::Text {
                    collated(below[&left].clone(), &COLLATIONS)
                } else {
                    below[&left].clone()
                };
                (first, below[&right].clone())
            })
        }
    });
    let comparison = (select(vec!["=", "<>", "<", "<=", ">", ">="]), any_compared)
        .prop_map(|(op, (left, right))| Expr::Binary {
            op,
            left: boxed(left),
            right: boxed(right),
        })
        .boxed();
    let is_null = (
        select(TYPES.to_vec()).prop_flat_map({
            let below = below.clone();
            move |ty| below[&ty].clone()
        }),
        any::<bool>(),
    )
        .prop_map(|(arg, negated)| Expr::IsNull {
            arg: boxed(arg),
            negated,
        })
        .boxed();
    let between = (
        select(vec![Ty::Int4, Ty::Numeric, Ty::Date]).prop_flat_map({
            let below = below.clone();
            move |ty| (below[&ty].clone(), below[&ty].clone(), below[&ty].clone())
        }),
        any::<bool>(),
    )
        .prop_map(|((arg, low, high), negated)| Expr::Between {
            arg: boxed(arg),
            low: boxed(low),
            high: boxed(high),
            negated,
        })
        .boxed();
    let in_list = (
        select(vec![Ty::Int4, Ty::Int8, Ty::Text, Ty::Date, Ty::Numeric]).prop_flat_map({
            let below = below.clone();
            move |ty| {
                let arg = if ty == Ty::Text {
                    collated(below[&ty].clone(), &COLLATIONS)
                } else {
                    below[&ty].clone()
                };
                (arg, vec(literal(ty), 1..8))
            }
        }),
        any::<bool>(),
    )
        .prop_map(|((arg, list), negated)| Expr::InList {
            arg: boxed(arg),
            list,
            negated,
        })
        .boxed();
    let like = (
        collated(below[&Ty::Text].clone(), &COLLATIONS),
        vec(select(vec!['a', 'b', ' ', '%', '_', 'A', '\u{e9}']), 0..5)
            .prop_map(|chars| chars.into_iter().collect::<String>()),
        any::<bool>(),
    )
        .prop_map(|(arg, pattern, negated)| Expr::Like {
            arg: boxed(arg),
            pattern,
            negated,
        })
        .boxed();
    // A filter by a regular expression, its argument under a collation of
    // the regular expressions now and then: the core refuses the
    // nondeterministic one. regexp_like with flags half the time.
    let text = || collated(below[&Ty::Text].clone(), &REGEXP_COLLATIONS);
    let posix = (
        select(vec!["~", "!~", "~*", "!~*", "regexp_like"]),
        text(),
        match_pattern(),
        match_flags(),
    )
        .prop_map(|(op, arg, pattern, flags)| match op {
            "regexp_like" => Expr::Call {
                name: op,
                args: [arg, pattern].into_iter().chain(flags).collect(),
            },
            _ => Expr::Binary {
                op,
                left: boxed(arg),
                right: boxed(pattern),
            },
        });
    let similar = (any::<bool>(), text(), select(SIMILAR_PATTERNS.to_vec())).prop_map(
        |(negated, arg, (pattern, escape))| Expr::Binary {
            op: if negated {
                "NOT SIMILAR TO"
            } else {
                "SIMILAR TO"
            },
            left: boxed(arg),
            right: boxed(Expr::literal(match escape {
                "\\" => quote(pattern),
                _ => format!("{} ESCAPE {}", quote(pattern), quote(escape)),
            })),
        },
    );
    let regexp = prop_oneof![3 => posix, 2 => similar].boxed();
    // regexp_match, an element of it or substring under IS [NOT] NULL.
    let matched = (
        prop_oneof![
            regexp_match(below[&Ty::Text].clone()),
            regexp_piece(below[&Ty::Text].clone()),
        ],
        any::<bool>(),
    )
        .prop_map(|(arg, negated)| Expr::IsNull {
            arg: boxed(arg),
            negated,
        })
        .boxed();
    let bools = || below[&Ty::Bool].clone();
    let connective = (select(vec!["AND", "OR"]), bools(), bools())
        .prop_map(|(op, left, right)| Expr::Binary {
            op,
            left: boxed(left),
            right: boxed(right),
        })
        .boxed();
    let not = bools()
        .prop_map(|arg| Expr::Prefix {
            op: "NOT",
            arg: boxed(arg),
        })
        .boxed();
    vec![
        (6, comparison),
        (2, is_null),
        (1, between),
        (2, in_list),
        (2, like),
        (2, regexp),
        (1, matched),
        (3, connective),
        (1, not),
    ]
}

/// An expression of any type, with its type.
fn any_expr(exprs: &HashMap<Ty, BoxedStrategy<Expr>>) -> BoxedStrategy<(Ty, Expr)> {
    Union::new(
        TYPES
            .iter()
            .map(|&ty| exprs[&ty].clone().prop_map(move |expr| (ty, expr))),
    )
    .boxed()
}

/// An output that stands for equal values: a group's key, a distinct row,
/// a set operation's row, the least or greatest value, a row under a limit
/// (of rows tied in the order, either may stay). Equal numerics may
/// differ in scale (0 and 0.0) and equal float8 in sign (0 and -0); which
/// of them the output shows is not defined, in the core either (a hash
/// grouping keeps the first one met, a sorted one the first after a sort),
/// so such outputs are normalized: trim_scale, and adding zero.
fn representative(ty: Ty, expr: Expr) -> Expr {
    match ty {
        Ty::Numeric => Expr::Call {
            name: "trim_scale",
            args: vec![expr],
        },
        Ty::Float8 => Expr::Binary {
            op: "+",
            left: boxed(expr),
            right: boxed(Expr::literal("0::float8")),
        },
        _ => expr,
    }
}

/// Whether an expression is put under the nondeterministic collation.
fn nondeterministic(expr: &Expr) -> bool {
    matches!(
        expr,
        Expr::Collate {
            collation: "nd",
            ..
        }
    )
}

/// The budgets of a call of the crate pg-regex drawn besides its default,
/// in thousands of its steps: 1, the least, at which a word of the table
/// of strings takes several calls for most patterns, and its string of
/// about 1 KB, which a whole budget does not finish alone, goes to the
/// core's function for most of them; and 2, at which fewer words take
/// several calls, ending at other rows, and fewer patterns give it up.
const REGEXP_CALL_BUDGETS: [u32; 2] = [1, 2];

/// The settings: serial three times in four, work_mem small enough for the
/// hash tables and sorts to spill now and then, the least one half the
/// time, since a grouping or a sort of these tables spills under it alone,
/// and rarely then (the counts of what ran, oracle::ran), and a small
/// budget of a call of pg-regex half the time.
fn settings() -> impl Strategy<Value = Settings> {
    (
        prop_oneof![3 => Just(0_u8), 1 => Just(2_u8)],
        prop_oneof![1 => Just("4MB"), 1 => Just("256kB"), 2 => Just("64kB")],
        prop_oneof![
            Just(None),
            select(REGEXP_CALL_BUDGETS.to_vec()).prop_map(Some),
        ],
    )
        .prop_map(|(workers, work_mem, regexp_call_budget)| Settings {
            workers,
            work_mem,
            regexp_call_budget,
        })
}

/// How a table joins the ones before it: inner joins most often.
fn join_kind() -> impl Strategy<Value = JoinKind> {
    prop_oneof![
        4 => Just(JoinKind::Inner),
        2 => Just(JoinKind::Left),
        1 => Just(JoinKind::Right),
        1 => Just(JoinKind::Full),
    ]
}

/// The FROM list: a table and up to two more joined to it, one table
/// half the time.
fn from_list() -> impl Strategy<Value = (Table, Vec<(JoinKind, Table)>)> {
    (
        select(TABLES.to_vec()),
        prop_oneof![
            4 => Just(0_usize),
            3 => Just(1_usize),
            1 => Just(2_usize),
        ]
        .prop_flat_map(|joins| vec((join_kind(), select(TABLES.to_vec())), joins)),
    )
}

/// Whether two columns can be a join key or a semi join's pair: integers
/// with integers, text with text.
fn keyed(left: Ty, right: Ty) -> bool {
    (left.is_integer() && right.is_integer()) || (left == Ty::Text && right == Ty::Text)
}

/// The pairs of a column of `table` and a column of `scope` that can be
/// joined.
fn key_pairs(table: Table, scope: &Scope) -> Vec<(&'static str, Expr)> {
    table
        .columns
        .iter()
        .flat_map(|column| {
            scope
                .columns
                .iter()
                .filter(move |(_, other)| keyed(column.ty, other.ty))
                .map(move |(index, other)| {
                    (
                        column.name,
                        Expr::Column {
                            table: *index,
                            name: other.name,
                        },
                    )
                })
        })
        .collect()
}

/// One of `pairs` of a column of `table` and an expression: a key of text
/// compared under a collation now and then, which a join or a lookup by
/// its bytes must not take.
fn key_pair(table: Table, pairs: Vec<(&'static str, Expr)>) -> BoxedStrategy<(&'static str, Expr)> {
    select(pairs)
        .prop_flat_map(move |(column, other)| {
            let text = table
                .columns
                .iter()
                .any(|c| c.name == column && c.ty == Ty::Text);
            let other = Just(other).boxed();
            let other = if text {
                collated(other, &COLLATIONS)
            } else {
                other
            };
            (Just(column), other)
        })
        .boxed()
}

/// The joins of a FROM list: one or two key pairs each, and an extra
/// condition over the tables so far a time in four.
fn joins(first: Table, joined: Vec<(JoinKind, Table)>) -> BoxedStrategy<Vec<Join>> {
    let mut tables = vec![first];
    let mut strategies = Vec::new();
    for (kind, table) in joined {
        let before = Scope::of(&tables);
        tables.push(table);
        let with = expressions(&Scope::of(&tables), 1);
        let pair = key_pair(table, key_pairs(table, &before));
        strategies.push(
            (
                vec(pair, 1..=2),
                proptest::option::weighted(0.25, with[&Ty::Bool].clone()),
            )
                .prop_map(move |(mut keys, extra)| {
                    keys.dedup_by(|a, b| a.0 == b.0);
                    Join {
                        kind,
                        table,
                        keys,
                        extra,
                    }
                })
                .boxed(),
        );
    }
    strategies.boxed()
}

/// A semi or anti join in the condition: `[NOT] EXISTS` over a table on a
/// key pair, with a condition over the inner table now and then.
fn exists(tables: &[Table]) -> BoxedStrategy<Expr> {
    let outer = Scope::of(tables);
    let depth = tables.len();
    select(TABLES.to_vec())
        .prop_flat_map(move |inner| {
            let pairs = key_pairs(inner, &outer);
            let mut all = outer.clone();
            all.columns
                .extend(inner.columns.iter().map(|column| (depth, *column)));
            let with = expressions(&all, 1);
            (
                key_pair(inner, pairs),
                proptest::option::weighted(0.5, with[&Ty::Bool].clone()),
                prop_oneof![2 => Just(false), 1 => Just(true)],
            )
                .prop_map(move |((column, outer), filter, negated)| Expr::Exists {
                    table: inner,
                    inner: column,
                    outer: boxed(outer),
                    filter: filter.map(boxed),
                    negated,
                })
        })
        .boxed()
}

/// The condition of a query: an expression, a semi or anti join, or both.
fn condition(
    tables: &[Table],
    exprs: &HashMap<Ty, BoxedStrategy<Expr>>,
) -> BoxedStrategy<Option<Expr>> {
    let plain = exprs[&Ty::Bool].clone();
    let semi = exists(tables);
    prop_oneof![
        2 => Just(None),
        6 => plain.clone().prop_map(Some),
        1 => semi.clone().prop_map(Some),
        1 => (plain, semi).prop_map(|(plain, semi)| Some(Expr::Binary {
            op: "AND",
            left: boxed(plain),
            right: boxed(semi),
        })),
    ]
    .boxed()
}

/// The condition that splits a query's rows in three (`Query::partitioned`):
/// an expression, or a semi or anti join now and then.
fn partition(tables: &[Table], exprs: &HashMap<Ty, BoxedStrategy<Expr>>) -> BoxedStrategy<Expr> {
    prop_oneof![4 => exprs[&Ty::Bool].clone(), 1 => exists(tables)].boxed()
}

/// An aggregate over the expressions of depth 1: the ones TessAgg takes
/// natively and through the core's transition functions, and none whose
/// result depends on the order rows come in (no sum or avg of float8).
fn aggregate(exprs: &HashMap<Ty, BoxedStrategy<Expr>>) -> BoxedStrategy<Expr> {
    let call = |name: &'static str, types: Vec<Ty>, distinct: bool| {
        let exprs = exprs.clone();
        select(types)
            .prop_flat_map(move |ty| {
                // The least of values under a collation is a value: of
                // equal ones under `nd`, any.
                let arg = match (ty, name) {
                    (Ty::Text, "min" | "max") => collated(exprs[&ty].clone(), &DETERMINISTIC),
                    (Ty::Text, _) => collated(exprs[&ty].clone(), &COLLATIONS),
                    _ => exprs[&ty].clone(),
                };
                (Just(ty), arg)
            })
            .prop_map(move |(ty, arg)| {
                let aggregate = Expr::Aggregate {
                    name,
                    arg: Some(boxed(arg)),
                    distinct,
                    filtered: false,
                };
                // The least or greatest of equal values is any of them.
                if matches!(name, "min" | "max") {
                    representative(ty, aggregate)
                } else {
                    aggregate
                }
            })
            .boxed()
    };
    let exact = vec![Ty::Int2, Ty::Int4, Ty::Int8, Ty::Numeric];
    let ordered = vec![
        Ty::Int4,
        Ty::Int8,
        Ty::Numeric,
        Ty::Float8,
        Ty::Text,
        Ty::Date,
        Ty::Timestamp,
    ];
    Union::new_weighted(vec![
        (
            2,
            Just(Expr::Aggregate {
                name: "count",
                arg: None,
                distinct: false,
                filtered: false,
            })
            .boxed(),
        ),
        (2, call("count", TYPES.to_vec(), false)),
        (1, call("count", vec![Ty::Int4, Ty::Int8, Ty::Text], true)),
        (3, call("sum", exact.clone(), false)),
        (1, call("sum", vec![Ty::Int4, Ty::Int8], true)),
        (2, call("avg", exact, false)),
        (2, call("min", ordered.clone(), false)),
        (2, call("max", ordered, false)),
        (1, call("bool_and", vec![Ty::Bool], false)),
        (1, call("bool_or", vec![Ty::Bool], false)),
    ])
    .boxed()
}

/// The grouping of a query and its outputs: up to two keys (none is a
/// plain aggregate), the keys then one to three aggregates as the outputs,
/// and a condition on the groups' row counts now and then.
fn grouped(exprs: &HashMap<Ty, BoxedStrategy<Expr>>) -> BoxedStrategy<(Vec<Expr>, Grouping)> {
    let key_types = vec![
        Ty::Int4,
        Ty::Int8,
        Ty::Int2,
        Ty::Text,
        Ty::Date,
        Ty::Bool,
        Ty::Numeric,
    ];
    let key = {
        let exprs = exprs.clone();
        select(key_types).prop_flat_map(move |ty| {
            let key = if ty == Ty::Text {
                collated(exprs[&ty].clone(), &COLLATIONS)
            } else {
                exprs[&ty].clone()
            };
            (Just(ty), key)
        })
    };
    let having = (
        select(vec!["=", "<>", "<", ">"]),
        aggregate(exprs).prop_filter("a count", |agg| {
            matches!(agg, Expr::Aggregate { name: "count", .. })
        }),
        0_i64..20,
    )
        .prop_map(|(op, count, limit)| Expr::Binary {
            op,
            left: boxed(count),
            right: boxed(Expr::literal(format!("{limit}"))),
        });
    (
        vec(key, 0..=2),
        vec(aggregate(exprs), 1..=3),
        proptest::option::weighted(0.3, having),
    )
        .prop_map(|(keys, aggregates, having)| {
            // A key under `nd` groups values of other bytes, any of which
            // stands for the group: the groups are compared by the rest.
            let items = keys
                .iter()
                .filter(|(_, key)| !nondeterministic(key))
                .map(|(ty, key)| representative(*ty, key.clone()))
                .chain(aggregates)
                .collect();
            let keys = keys.into_iter().map(|(_, key)| key).collect();
            (items, Grouping { keys, having })
        })
        .boxed()
}

/// A SELECT over a FROM list: expressions or a grouping as its outputs, a
/// condition, DISTINCT now and then, a limit now and then; and, where its
/// rows split by a condition, one to split them by.
fn select_query() -> impl Strategy<Value = (Select, Option<Expr>)> {
    from_list().prop_flat_map(|(first, joined)| {
        let tables: Vec<Table> = std::iter::once(first)
            .chain(joined.iter().map(|(_, table)| *table))
            .collect();
        let exprs = expressions(&Scope::of(&tables), DEPTH);
        let shallow = expressions(&Scope::of(&tables), 1);
        // A plain output keeps its type: under DISTINCT or a limit it is a
        // representative of equal values. A grouping's are already.
        // A text output under a deterministic collation now and then,
        // which an order or a limit then follows.
        // regexp_match's array now and then, as text: it stands for
        // equal values as text does, and takes a collation as text does.
        let array = regexp_match(exprs[&Ty::Text].clone()).prop_map(|array| (Ty::Text, array));
        let output = (
            Union::new_weighted(vec![(18, any_expr(&exprs)), (1, array.boxed())]),
            proptest::option::weighted(0.25, select(DETERMINISTIC.to_vec())),
        )
            .prop_map(|((ty, item), collation)| match (ty, collation) {
                (Ty::Text, Some(collation)) => (
                    ty,
                    Expr::Collate {
                        arg: boxed(item),
                        collation,
                    },
                ),
                _ => (ty, item),
            });
        let plain = (
            vec(output, 1..=4),
            proptest::option::weighted(0.15, Just(())),
        )
            .prop_map(|(items, distinct)| {
                let items = items.into_iter().map(|(ty, item)| (Some(ty), item));
                (items.collect::<Vec<_>>(), None, distinct.is_some())
            });
        // A sum or an average is a numeric, whose equal values may differ
        // in scale: under an order or a limit it stands for them.
        let aggregated = grouped(&shallow).prop_map(|(items, grouping)| {
            let items = items.into_iter().map(|item| {
                let numeric = matches!(
                    item,
                    Expr::Aggregate {
                        name: "sum" | "avg",
                        ..
                    }
                );
                (numeric.then_some(Ty::Numeric), item)
            });
            (items.collect::<Vec<_>>(), Some(grouping), false)
        });
        (
            joins(first, joined),
            prop_oneof![3 => plain, 2 => aggregated],
            condition(&tables, &exprs),
            proptest::option::weighted(0.2, 1_u32..20),
            proptest::option::weighted(0.15, Just(())),
            partition(&tables, &exprs),
            proptest::bool::weighted(0.5),
        )
            .prop_map(
                move |(
                    joins,
                    (items, grouping, distinct),
                    filter,
                    limit,
                    ordered,
                    partition,
                    by_count,
                )| {
                    let ordered = limit.is_none() && ordered.is_some();
                    // A grouping under a limit sorted by a count first,
                    // descending, half the time: the largest groups, as a
                    // top-N by count takes them (agg-count-floor).
                    let first_desc = (grouping.is_some() && limit.is_some() && by_count)
                        .then(|| {
                            items.iter().position(|(_, item)| {
                                matches!(item, Expr::Aggregate { name: "count", .. })
                            })
                        })
                        .flatten();
                    let select = Select {
                        distinct,
                        items: items
                            .into_iter()
                            .map(|(ty, item)| match ty {
                                Some(ty) if distinct || ordered || limit.is_some() => {
                                    representative(ty, item)
                                }
                                _ => item,
                            })
                            .collect(),
                        from: first,
                        joins,
                        filter,
                        grouping,
                        limit,
                        ordered,
                        first_desc,
                    };
                    let partition = select.splits().then_some(partition);
                    (select, partition)
                },
            )
    })
}

/// A SELECT whose outputs have the given types, for a set operation.
fn typed_select(
    types: Vec<Ty>,
    collations: Vec<Option<&'static str>>,
) -> impl Strategy<Value = Select> {
    from_list().prop_flat_map(move |(first, joined)| {
        let tables: Vec<Table> = std::iter::once(first)
            .chain(joined.iter().map(|(_, table)| *table))
            .collect();
        let exprs = expressions(&Scope::of(&tables), DEPTH);
        // A set operation matches rows by equality: its outputs stand for
        // equal values.
        let items: Vec<BoxedStrategy<Expr>> = types
            .iter()
            .zip(collations.clone())
            .map(|(&ty, collation)| {
                exprs[&ty]
                    .clone()
                    // C where none is drawn: a branch's text may hold a
                    // collation of its own, as lower's argument does, and
                    // the two branches' must not meet.
                    .prop_map(move |expr| match ty {
                        Ty::Text => Expr::Collate {
                            arg: boxed(expr),
                            collation: collation.unwrap_or("C"),
                        },
                        _ => representative(ty, expr),
                    })
                    .boxed()
            })
            .collect();
        (
            joins(first, joined),
            items,
            condition(&tables, &exprs),
            proptest::option::weighted(0.15, Just(())),
        )
            .prop_map(move |(joins, items, filter, distinct)| Select {
                distinct: distinct.is_some(),
                items,
                from: first,
                joins,
                filter,
                grouping: None,
                limit: None,
                ordered: false,
                first_desc: None,
            })
    })
}

/// Two SELECTs of one row type and how they combine.
fn set_operation() -> impl Strategy<Value = (Select, SetOp, Select)> {
    let types = vec(
        select(vec![
            Ty::Int4,
            Ty::Int8,
            Ty::Text,
            Ty::Numeric,
            Ty::Date,
            Ty::Bool,
        ]),
        1..=3,
    );
    // UNION three times as often as each other one: it takes Tessera's
    // Append most often, the node the queries ran the least (of 3000
    // queries of one seed, in the plans of 24 then against 9 with the six
    // alike, and ran in 12 of them).
    let op = prop_oneof![
        3 => Just(SetOp::Union),
        1 => Just(SetOp::UnionAll),
        1 => Just(SetOp::Intersect),
        1 => Just(SetOp::IntersectAll),
        1 => Just(SetOp::Except),
        1 => Just(SetOp::ExceptAll),
    ];
    // A text column of both under one deterministic collation now and then,
    // by which their rows match.
    (types, op)
        .prop_flat_map(|(types, op)| {
            let collations = vec(
                proptest::option::weighted(0.3, select(DETERMINISTIC.to_vec())),
                types.len(),
            );
            (Just(types), Just(op), collations)
        })
        .prop_flat_map(|(types, op, collations)| {
            (
                typed_select(types.clone(), collations.clone()),
                Just(op),
                typed_select(types, collations),
            )
        })
}

/// A query and its settings: a SELECT, or a set operation of two, one
/// time in eight.
pub fn query() -> impl Strategy<Value = Query> {
    let single = select_query().prop_map(|(select, partition)| (select, None, partition));
    let combined = set_operation().prop_map(|(left, op, right)| (left, Some((op, right)), None));
    (prop_oneof![7 => single, 1 => combined], settings()).prop_map(
        |((select, set, partition), settings)| Query {
            select,
            set,
            settings,
            partition,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::strategy::ValueTree;
    use proptest::test_runner::{Config, RngAlgorithm, TestRng, TestRunner};

    fn runner(seed: u8) -> TestRunner {
        TestRunner::new_with_rng(
            Config::default(),
            TestRng::from_seed(RngAlgorithm::ChaCha, &[seed; 32]),
        )
    }

    #[test]
    fn one_seed_gives_one_query() {
        let first = query().new_tree(&mut runner(7)).unwrap().current();
        let again = query().new_tree(&mut runner(7)).unwrap().current();
        assert_eq!(first, again);
        assert!(first.sql().starts_with("SELECT "));
    }

    /// Under `nd` equal values differ in their bytes: no output stands for
    /// them, neither a group's key nor the least or greatest of them.
    #[test]
    fn no_output_stands_for_values_equal_under_nd() {
        fn stands_under_nd(item: &Expr) -> bool {
            match item {
                Expr::Collate {
                    collation: "nd", ..
                } => true,
                Expr::Aggregate {
                    name: "min" | "max",
                    arg: Some(arg),
                    ..
                } => matches!(
                    **arg,
                    Expr::Collate {
                        collation: "nd",
                        ..
                    }
                ),
                Expr::Call { args, .. } => args.iter().any(stands_under_nd),
                _ => false,
            }
        }
        let mut runner = runner(3);
        let (mut grouped_nd, mut exists_collated) = (0, 0);
        for _ in 0..1000 {
            let query = query().new_tree(&mut runner).unwrap().current();
            let select = &query.select;
            assert!(!select.items.iter().any(stands_under_nd), "{}", query.sql());
            if let Some(grouping) = &select.grouping {
                grouped_nd += grouping.keys.iter().filter(|k| nondeterministic(k)).count();
            }
            // A lookup stands alone, or after AND, in the condition.
            let lookup = match &select.filter {
                Some(Expr::Binary {
                    op: "AND", right, ..
                }) => Some(&**right),
                other => other.as_ref(),
            };
            exists_collated += usize::from(matches!(
                lookup,
                Some(Expr::Exists { outer, .. }) if matches!(**outer, Expr::Collate { .. })
            ));
        }
        assert!(grouped_nd > 0, "no key was put under nd");
        assert!(
            exists_collated > 0,
            "no key of text was put under a collation"
        );
    }

    /// The two sides of a set operation put each text column under one
    /// collation, so that the collations their text holds never meet.
    #[test]
    fn set_operations_share_their_collations() {
        let mut runner = runner(9);
        let mut seen = 0;
        for _ in 0..500 {
            let query = query().new_tree(&mut runner).unwrap().current();
            let Some((_, other)) = &query.set else {
                continue;
            };
            let collation = |item: &Expr| match item {
                Expr::Collate { collation, .. } => Some(*collation),
                _ => None,
            };
            for (left, right) in query.select.items.iter().zip(&other.items) {
                assert_eq!(collation(left), collation(right), "{}", query.sql());
                seen += usize::from(collation(left).is_some());
            }
        }
        assert!(seen > 0, "no set operation of text was drawn");
    }

    /// Equal sums and averages may differ in scale: under an order or a
    /// limit each is an output that stands for them.
    #[test]
    fn ordered_sums_stand_for_equal_values() {
        let mut runner = runner(5);
        let mut seen = 0;
        for _ in 0..500 {
            let query = query().new_tree(&mut runner).unwrap().current();
            let select = &query.select;
            if select.grouping.is_none() || !(select.ordered || select.limit.is_some()) {
                continue;
            }
            for item in &select.items {
                let bare = matches!(
                    item,
                    Expr::Aggregate {
                        name: "sum" | "avg",
                        ..
                    }
                );
                assert!(!bare, "{}", query.sql());
                seen += usize::from(matches!(
                    item,
                    Expr::Call {
                        name: "trim_scale",
                        ..
                    }
                ));
            }
        }
        assert!(seen > 0, "no ordered sum was drawn");
    }

    /// Each call of a regular expression in the outputs, the conditions
    /// and the partitions of `queries`, as a filter, a match of
    /// `regexp_match`, a `substring` by a pattern or a replacement: its
    /// kind, its argument and its pattern.
    fn regexp_calls(queries: &[Query]) -> Vec<(&'static str, &Expr, &Expr)> {
        fn calls<'e>(expr: &'e Expr, out: &mut Vec<(&'static str, &'e Expr, &'e Expr)>) {
            let call = match expr {
                Expr::Call {
                    name: "regexp_replace",
                    args,
                } => Some(("replace", &args[0], &args[1])),
                Expr::Call {
                    name: "regexp_match",
                    args,
                } => Some(("match", &args[0], &args[1])),
                Expr::Call {
                    name: "substring",
                    args,
                } if args.len() == 2 => Some(("substring", &args[0], &args[1])),
                Expr::Call {
                    name: "regexp_like",
                    args,
                } => Some(("filter", &args[0], &args[1])),
                Expr::Binary { op, left, right } if op.contains('~') => {
                    Some(("filter", &**left, &**right))
                }
                _ => None,
            };
            out.extend(call);
            for child in expr.children() {
                calls(child, out);
            }
        }
        let mut drawn = Vec::new();
        for query in queries {
            for select in std::iter::once(&query.select).chain(query.set.iter().map(|(_, s)| s)) {
                select.items.iter().for_each(|item| calls(item, &mut drawn));
                select
                    .filter
                    .iter()
                    .for_each(|filter| calls(filter, &mut drawn));
            }
            query.partition.iter().for_each(|p| calls(p, &mut drawn));
        }
        drawn
    }

    /// `regexp_replace` is drawn, with the pattern the crate refuses as its
    /// own pattern and a reference to a group among the others.
    #[test]
    fn regexp_replace_is_drawn() {
        let mut runner = runner(11);
        let queries: Vec<Query> = (0..500)
            .map(|_| query().new_tree(&mut runner).unwrap().current())
            .collect();
        let refused = Expr::literal(quote(r"***:\d+"));
        assert!(
            regexp_calls(&queries)
                .iter()
                .any(|(kind, _, pattern)| *kind == "replace" && **pattern == refused),
            "regexp_replace of the pattern the crate refuses"
        );
        assert!(queries.iter().any(|query| query.sql().contains(r"'\1'")));
    }

    /// Every single SELECT whose rows split gets a partition, a semi or
    /// anti join now and then, and no other query gets one.
    #[test]
    fn partitions_are_drawn_where_the_rows_split() {
        let mut runner = runner(12);
        let queries: Vec<Query> = (0..500)
            .map(|_| query().new_tree(&mut runner).unwrap().current())
            .collect();
        let mut split = 0;
        let mut exists = 0;
        for query in &queries {
            let splits = query.set.is_none() && query.select.splits();
            assert_eq!(query.partition.is_some(), splits, "{query}");
            assert_eq!(query.partitioned().is_some(), splits, "{query}");
            split += usize::from(splits);
            exists += usize::from(matches!(query.partition, Some(Expr::Exists { .. })));
        }
        assert!(split > 100, "{split}");
        assert!(exists > 0);
    }

    /// `regexp_replace` is drawn in its forms of four, five and six
    /// arguments, in outputs and in conditions: with each of its flags;
    /// with a start past every string; with an `N` of 0 and above
    /// it. A call over the bare column `u`, which reaches the batch step
    /// with the string of about 1 KB, is drawn in sessions at the budgets
    /// of a call 1 and 2; other sessions reset the budget to its default.
    #[test]
    fn regexp_replace_forms_and_budgets_are_drawn() {
        /// Each call of regexp_replace in an expression, its arguments.
        fn calls<'e>(expr: &'e Expr, out: &mut Vec<&'e [Expr]>) {
            if let Expr::Call {
                name: "regexp_replace",
                args,
            } = expr
            {
                out.push(args);
            }
            for child in expr.children() {
                calls(child, out);
            }
        }
        let mut runner = runner(17);
        let queries: Vec<Query> = (0..2000)
            .map(|_| query().new_tree(&mut runner).unwrap().current())
            .collect();
        let (mut outputs, mut conditions, mut over_u) = (Vec::new(), Vec::new(), Vec::new());
        for query in &queries {
            let selects = std::iter::once(&query.select).chain(query.set.iter().map(|(_, s)| s));
            let (before_out, before_cond) = (outputs.len(), conditions.len());
            for select in selects {
                for item in &select.items {
                    calls(item, &mut outputs);
                }
                if let Some(filter) = &select.filter {
                    calls(filter, &mut conditions);
                }
            }
            let mut new = outputs[before_out..]
                .iter()
                .chain(&conditions[before_cond..]);
            if new.any(|args| matches!(args[0], Expr::Column { name: "u", .. })) {
                over_u.push(query.settings.regexp_call_budget);
            }
        }
        let literal = Expr::literal;
        let with =
            |calls: &[&[Expr]], test: &dyn Fn(&[Expr]) -> bool| calls.iter().any(|a| test(a));
        assert!(with(&outputs, &|a| a.len() > 3), "no form in an output");
        assert!(
            with(&conditions, &|a| a.len() > 3),
            "no form in a condition"
        );
        let all: Vec<&[Expr]> = outputs.iter().chain(&conditions).copied().collect();
        for arguments in [4, 5, 6] {
            assert!(
                with(&all, &|a| a.len() == arguments),
                "{arguments} arguments"
            );
        }
        for flags in ["''", "'g'", "'i'", "'gi'", "'ig'", "'c'", "'gx'"].map(Expr::literal) {
            assert!(with(&all, &|a| a.len() == 4 && a[3] == flags), "{flags:?}");
        }
        assert!(
            with(&all, &|a| a.len() >= 4 && a[3] == literal("2147483647")),
            "a start past every string"
        );
        assert!(
            with(&all, &|a| a.len() >= 5 && a[4] == literal("0")),
            "an N of 0"
        );
        assert!(
            with(&all, &|a| a.len() >= 5
                && ["1", "2", "3"].map(literal).contains(&a[4])),
            "an N above 0"
        );
        for budget in [Some(1), Some(2)] {
            assert!(over_u.contains(&budget), "a call over u at {budget:?}");
        }
        assert!(
            queries
                .iter()
                .any(|q| q.settings.regexp_call_budget.is_none())
        );
        let written = |budget| {
            Settings {
                workers: 0,
                work_mem: "4MB",
                regexp_call_budget: budget,
            }
            .statements()
        };
        assert!(written(Some(1)).ends_with(" SET tessera.regexp_call_budget = 1;"));
        assert!(written(Some(2)).ends_with(" SET tessera.regexp_call_budget = 2;"));
        assert!(written(None).ends_with(" RESET tessera.regexp_call_budget;"));
    }

    /// The filters and the matches are drawn: with a pattern a filter alone
    /// takes, the subscripts that are no element, SIMILAR's form of the
    /// standard, and a match under IS NULL.
    #[test]
    fn regexp_matches_are_drawn() {
        let mut runner = runner(13);
        let queries: Vec<String> = (0..500)
            .map(|_| query().new_tree(&mut runner).unwrap().current().sql())
            .collect();
        for wanted in [
            " ~ '",
            " !~ '",
            "regexp_like(",
            " SIMILAR TO '",
            " NOT SIMILAR TO '",
            "' ESCAPE '#'",
            "regexp_match(",
            ")[0]",
            ")[-1]",
            ")[3]",
            "substring(",
            "'(caf)?\u{e9}'",
            "') IS NULL)",
        ] {
            assert!(queries.iter().any(|sql| sql.contains(wanted)), "{wanted}");
        }
    }

    /// Asserts that each of `patterns` is drawn among 8000 queries of
    /// `seed` in `regexp_replace`, in `regexp_match`, in `substring` and
    /// in a filter, and that each of the four takes one of `patterns`
    /// under each collation of the regular expressions. A `substring` of
    /// the patterns under one collation comes about once in a thousand
    /// queries: at 4000 the classes drew none under one collation. The
    /// pattern and the collation are drawn apart, so their pairs are not
    /// asserted.
    /// The patterns and the collations are written by the callers and
    /// here, not read from the lists they guard.
    fn assert_drawn(seed: u8, patterns: &[&str], what: &str) {
        let mut runner = runner(seed);
        let queries: Vec<Query> = (0..8000)
            .map(|_| query().new_tree(&mut runner).unwrap().current())
            .collect();
        let drawn = regexp_calls(&queries);
        let patterns: Vec<Expr> = patterns.iter().map(|p| Expr::literal(quote(p))).collect();
        for kind in ["replace", "match", "substring", "filter"] {
            let of_kind = || drawn.iter().filter(|(k, ..)| *k == kind);
            for wanted in &patterns {
                assert!(
                    of_kind().any(|(_, _, pattern)| *pattern == wanted),
                    "{wanted:?} in a {kind}"
                );
            }
            for collation in ["C", "pg_c_utf8", "lc", "und-x-icu", "tr"] {
                assert!(
                    of_kind().any(|(_, arg, pattern)| patterns.contains(pattern)
                        && matches!(arg, Expr::Collate { collation: c, .. } if *c == collation)),
                    "{what} in a {kind} under {collation}"
                );
            }
        }
    }

    /// Each pattern of classes is drawn in `regexp_replace`, in
    /// `regexp_match`, in `substring` and in a filter, each of the four
    /// under each collation of the regular expressions.
    #[test]
    fn class_patterns_are_drawn() {
        let classes = [
            r"\s+",
            r"\w+",
            r"\D",
            "[[:alpha:]]+",
            "[^[:alnum:]]",
            r"[\w.-]+",
            "[[:upper:]]",
        ];
        assert_drawn(23, &classes, "a class");
    }

    /// Each pattern of constraints, anchors and bounds of a word, is drawn
    /// in `regexp_replace`, in `regexp_match`, in `substring` and in a
    /// filter, each of the four under each collation of the regular
    /// expressions.
    #[test]
    fn constraint_patterns_are_drawn() {
        let constraints = [
            "^ +| +$",
            "(^|p)p",
            "e(,|$)",
            "^a|e$",
            r"\yapp",
            r"\m[a-z]+\M",
            "(?:^a)*p",
        ];
        assert_drawn(29, &constraints, "a constraint");
    }

    /// The calls of regular expressions whose case may not matter are
    /// drawn: `~*` and `!~*`, `regexp_like` and `regexp_match` with each of
    /// their flags, and `regexp_replace` with each of its own; each kind
    /// without regard to case in outputs and in conditions, and with a
    /// pattern in capitals and each letter of the worlds of case. The
    /// argument of each family of regular expressions is drawn under each
    /// of their five collations and under no other, while LIKE and the
    /// comparisons keep their own, `nd` among them.
    #[test]
    fn calls_without_regard_to_case_are_drawn() {
        /// A call of a regular expression: its family, the call as its
        /// operator or as its name and its flags, quoted, its argument and
        /// its pattern.
        struct Form<'e> {
            family: &'static str,
            call: String,
            arg: &'e Expr,
            pattern: &'e Expr,
        }
        fn form(expr: &Expr) -> Option<Form<'_>> {
            let (family, call, arg, pattern) = match expr {
                Expr::Binary { op, left, right } if op.contains('~') => {
                    ("~", op.to_string(), &**left, &**right)
                }
                Expr::Binary { op, left, right } if op.ends_with("SIMILAR TO") => {
                    ("SIMILAR TO", op.to_string(), &**left, &**right)
                }
                Expr::Call {
                    name: "substring",
                    args,
                } => ("substring", String::new(), &args[0], &args[1]),
                Expr::Call { name, args } if name.starts_with("regexp_") => {
                    let first_flags = if *name == "regexp_replace" { 3 } else { 2 };
                    let flags = match args.last() {
                        Some(Expr::Literal(flags))
                            if args.len() > first_flags && flags.starts_with('\'') =>
                        {
                            flags.as_str()
                        }
                        _ => "",
                    };
                    (*name, format!("{name} {flags}"), &args[0], &args[1])
                }
                _ => return None,
            };
            Some(Form {
                family,
                call,
                arg,
                pattern,
            })
        }
        /// Whether case does not matter: `~*` and `!~*`, or flags whose
        /// last of `i` and `c` is `i`.
        fn ignored(form: &Form) -> bool {
            match form.family {
                "~" => form.call.ends_with('*'),
                "regexp_like" | "regexp_match" | "regexp_replace" => {
                    form.call
                        .chars()
                        .rev()
                        .find(|c| matches!(c, 'i' | 'c' | ' '))
                        == Some('i')
                }
                _ => false,
            }
        }
        fn walk<'e>(expr: &'e Expr, out: &mut Vec<&'e Expr>) {
            out.push(expr);
            for child in expr.children() {
                walk(child, out);
            }
        }
        let mut runner = runner(19);
        let queries: Vec<Query> = (0..2000)
            .map(|_| query().new_tree(&mut runner).unwrap().current())
            .collect();
        let (mut outputs, mut conditions) = (Vec::new(), Vec::new());
        for query in &queries {
            for select in std::iter::once(&query.select).chain(query.set.iter().map(|(_, s)| s)) {
                for item in &select.items {
                    walk(item, &mut outputs);
                }
                if let Some(filter) = &select.filter {
                    walk(filter, &mut conditions);
                }
            }
            if let Some(partition) = &query.partition {
                walk(partition, &mut conditions);
            }
        }
        let (in_outputs, in_conditions): (Vec<Form>, Vec<Form>) = (
            outputs.iter().filter_map(|e| form(e)).collect(),
            conditions.iter().filter_map(|e| form(e)).collect(),
        );
        let all: Vec<&Form> = in_outputs.iter().chain(&in_conditions).collect();
        let mut wanted = vec!["~*".to_string(), "!~*".to_string()];
        for name in ["regexp_like", "regexp_match"] {
            wanted.extend(
                ["'i'", "'c'", "'ic'", "'ci'", "'g'"].map(|flags| format!("{name} {flags}")),
            );
        }
        wanted.extend(
            ["''", "'g'", "'i'", "'gi'", "'ig'", "'c'", "'gx'"]
                .map(|flags| format!("regexp_replace {flags}")),
        );
        for call in &wanted {
            assert!(all.iter().any(|form| &form.call == call), "{call}");
        }
        for family in ["~", "regexp_like", "regexp_match", "regexp_replace"] {
            let drawn = |forms: &[Form]| forms.iter().any(|f| f.family == family && ignored(f));
            assert!(
                drawn(&in_outputs),
                "{family} without regard to case in an output"
            );
            assert!(
                drawn(&in_conditions),
                "{family} without regard to case in a condition"
            );
        }
        for pattern in [
            "APPLE",
            "CAF\u{c9}",
            "i",
            "I",
            "\u{131}",
            "\u{130}",
            "\u{17f}",
        ] {
            let pattern = Expr::literal(quote(pattern));
            assert!(
                all.iter().any(|f| ignored(f) && *f.pattern == pattern),
                "{pattern:?} without regard to case"
            );
        }
        let collation = |arg: &Expr| match arg {
            Expr::Collate { collation, .. } => Some(*collation),
            _ => None,
        };
        let five = ["C", "pg_c_utf8", "lc", "und-x-icu", "tr"];
        for family in [
            "~",
            "SIMILAR TO",
            "regexp_like",
            "regexp_match",
            "regexp_replace",
            "substring",
        ] {
            let drawn: Vec<&str> = all
                .iter()
                .filter(|f| f.family == family)
                .filter_map(|f| collation(f.arg))
                .collect();
            for wanted in five {
                assert!(drawn.contains(&wanted), "{family} under {wanted}");
            }
            assert!(
                drawn.iter().all(|c| five.contains(c)),
                "{family}: {drawn:?}"
            );
        }
        let all: Vec<&Expr> = outputs.iter().chain(&conditions).copied().collect();
        let others: Vec<&str> = all
            .iter()
            .filter_map(|e| match e {
                Expr::Like { arg, .. } => collation(arg),
                Expr::Binary { op, left, .. } if ["=", "<>", "<", "<=", ">", ">="].contains(op) => {
                    collation(left)
                }
                _ => None,
            })
            .collect();
        assert!(others.contains(&"nd"), "LIKE or a comparison under nd");
        let theirs = ["C", "pg_c_utf8", "lc", "nd"];
        assert!(others.iter().all(|c| theirs.contains(c)), "{others:?}");
    }

    #[test]
    fn integer_literals_keep_their_sign_inside_the_cast() {
        let mut runner = runner(1);
        for _ in 0..200 {
            let Expr::Literal(sql) = literal(Ty::Int4).new_tree(&mut runner).unwrap().current()
            else {
                panic!("a literal");
            };
            assert!(sql.starts_with('\'') || sql.starts_with("NULL"), "{sql}");
        }
    }
}

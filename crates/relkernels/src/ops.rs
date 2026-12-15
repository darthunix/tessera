//! The vocabulary every integer kernel family shares: the comparison and
//! arithmetic operations and the arithmetic failure.
//!
//! The families ([`crate::int32`] and [`crate::int64`]) keep their own
//! vector code, whose lanes differ, and share the drivers around it; what
//! they share here is the meaning of an operation and its error, whose type
//! tells it from a misuse of a call.

use std::fmt;

/// A comparison of the value on the left with the one on the right.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CompareOp {
    /// Equal (`=`).
    Eq,
    /// Not equal (`!=`).
    Ne,
    /// Less than (`<`).
    Lt,
    /// Less than or equal (`<=`).
    Le,
    /// Greater than (`>`).
    Gt,
    /// Greater than or equal (`>=`).
    Ge,
}

/// A binary integer operation, by PostgreSQL's rules.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ArithOp {
    /// `+`
    Add,
    /// `-`
    Sub,
    /// `*`
    Mul,
    /// `/`, truncating toward zero.
    Div,
    /// `%`, with the dividend's sign.
    Mod,
}

/// A result that integer arithmetic does not have, with the text
/// PostgreSQL gives it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ArithmeticError {
    /// An int4 result does not fit.
    IntegerOutOfRange,
    /// An int8 result does not fit.
    BigintOutOfRange,
    /// A zero divisor.
    DivisionByZero,
    /// A smallint result does not fit. Last, so that the
    /// earlier variants keep their values in the code that returns them.
    SmallintOutOfRange,
}

impl fmt::Display for ArithmeticError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::IntegerOutOfRange => "integer out of range",
            Self::BigintOutOfRange => "bigint out of range",
            Self::SmallintOutOfRange => "smallint out of range",
            Self::DivisionByZero => "division by zero",
        })
    }
}

impl std::error::Error for ArithmeticError {}

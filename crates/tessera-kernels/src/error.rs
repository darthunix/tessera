//! The errors a kernel reports with an SQLSTATE of their own, and the one
//! place that tells them from the rest: a value of the data, as the
//! function a kernel implements raises it, or spilled bytes read back
//! damaged ([`relspill::Kind::Damaged`]). Any other error is a misuse of a
//! call, which the C boundary reports as an internal error.

use crate::calendar::CalendarError;
use crate::float::FloatError;
use crate::ops::ArithmeticError;
use crate::text::TextError;

/// How the C boundary reports a classified error (`TessStatusCode`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ErrorKind {
    /// An integer result does not fit its type (SQLSTATE 22003).
    IntegerOutOfRange,
    /// A zero divisor (22012).
    DivisionByZero,
    /// Another error of the data, with the function's SQLSTATE.
    Data,
    /// Spilled bytes read back that fail their checks (XX001).
    Damaged,
}

/// An error with an SQLSTATE of its own.
pub trait SqlError: std::error::Error + Send + Sync + 'static {
    /// The five-character SQLSTATE.
    fn sqlstate(&self) -> &'static str;
    /// How the C boundary reports it.
    fn kind(&self) -> ErrorKind;
}

impl SqlError for ArithmeticError {
    fn sqlstate(&self) -> &'static str {
        match self {
            Self::IntegerOutOfRange | Self::BigintOutOfRange | Self::SmallintOutOfRange => "22003",
            Self::DivisionByZero => "22012",
        }
    }

    fn kind(&self) -> ErrorKind {
        match self {
            Self::IntegerOutOfRange | Self::BigintOutOfRange | Self::SmallintOutOfRange => {
                ErrorKind::IntegerOutOfRange
            }
            Self::DivisionByZero => ErrorKind::DivisionByZero,
        }
    }
}

impl SqlError for CalendarError {
    fn sqlstate(&self) -> &'static str {
        CalendarError::sqlstate(*self)
    }

    fn kind(&self) -> ErrorKind {
        ErrorKind::Data
    }
}

impl SqlError for FloatError {
    fn sqlstate(&self) -> &'static str {
        FloatError::sqlstate(*self)
    }

    fn kind(&self) -> ErrorKind {
        ErrorKind::Data
    }
}

impl SqlError for TextError {
    fn sqlstate(&self) -> &'static str {
        "22011"
    }

    fn kind(&self) -> ErrorKind {
        ErrorKind::Data
    }
}

/// An error of the spill: damaged data when spilled bytes read back fail
/// their checks; a wrong call is a misuse, which [`classify`] leaves out.
impl SqlError for relspill::Error {
    fn sqlstate(&self) -> &'static str {
        "XX001"
    }

    fn kind(&self) -> ErrorKind {
        ErrorKind::Damaged
    }
}

/// The error with an SQLSTATE behind `error`, through any context added
/// to it, or `None` for a misuse of a call.
pub fn classify(error: &anyhow::Error) -> Option<&dyn SqlError> {
    if let Some(arithmetic) = error.downcast_ref::<ArithmeticError>() {
        return Some(arithmetic);
    }
    if let Some(calendar) = error.downcast_ref::<CalendarError>() {
        return Some(calendar);
    }
    if let Some(float) = error.downcast_ref::<FloatError>() {
        return Some(float);
    }
    if let Some(text) = error.downcast_ref::<TextError>() {
        return Some(text);
    }
    error
        .downcast_ref::<relspill::Error>()
        .filter(|spill| relspill::Error::kind(**spill) == relspill::Kind::Damaged)
        .map(|damaged| damaged as &dyn SqlError)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_of_the_kernels_have_the_core_s_sqlstate() {
        let of = |error: anyhow::Error| {
            let wrapped = error.context("a call");
            classify(&wrapped).map(|error| (error.sqlstate(), error.kind()))
        };
        for (error, expected) in [
            (
                ArithmeticError::IntegerOutOfRange,
                ("22003", ErrorKind::IntegerOutOfRange),
            ),
            (
                ArithmeticError::BigintOutOfRange,
                ("22003", ErrorKind::IntegerOutOfRange),
            ),
            (
                ArithmeticError::SmallintOutOfRange,
                ("22003", ErrorKind::IntegerOutOfRange),
            ),
            (
                ArithmeticError::DivisionByZero,
                ("22012", ErrorKind::DivisionByZero),
            ),
        ] {
            assert_eq!(of(error.into()), Some(expected), "{error}");
        }
        assert_eq!(
            of(TextError::NegativeSubstringLength.into()),
            Some(("22011", ErrorKind::Data))
        );
        assert_eq!(of(anyhow::anyhow!("a misuse")), None);
    }
}

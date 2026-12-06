//! The refusal of a pattern.

use core::fmt;

/// Why a pattern was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum RefusalKind {
    /// The pattern holds a form the crate does not take, or is not a
    /// pattern PostgreSQL compiles, or, read without regard to case, holds
    /// a character whose cases its caller did not give, or reads a class
    /// whose characters its caller did not give (see
    /// [`Regex::with_options`](crate::Regex::with_options)); the caller
    /// leaves it to PostgreSQL, which answers it or raises its own error.
    Form,
    /// The pattern passes one of the crate's limits (see
    /// [`Regex::new`](crate::Regex::new)). A limit of a count, of
    /// characters, depth, groups or ranges, is met while reading, so the
    /// rest of the pattern was not read and may hold forms the crate does
    /// not take as well; the limits of size and of memory are checked
    /// last, on a pattern wholly of the forms.
    Limit,
}

/// A pattern the crate does not compile, and why.
///
/// A refusal is a small value that owns no memory: a [`RefusalKind`], a
/// static text for people, and the place in the pattern, in bytes from
/// its start, where the reason was met (see
/// [`Regex::new`](crate::Regex::new) for which place each reason names).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Refusal {
    kind: RefusalKind,
    place: usize,
    reason: &'static str,
}

impl Refusal {
    pub(crate) const fn new(kind: RefusalKind, place: usize, reason: &'static str) -> Refusal {
        Refusal {
            kind,
            place,
            reason,
        }
    }

    /// Whether the pattern holds a form not taken or passes a limit.
    #[must_use]
    pub const fn kind(&self) -> RefusalKind {
        self.kind
    }

    /// The byte of the pattern where the reason was met, from 0 to the
    /// pattern's length (see [`Regex::new`](crate::Regex::new)): where
    /// the form not taken was read, or where a limit of a count is
    /// passed; 0 for the limits of size and of memory, which measure the
    /// whole pattern.
    #[must_use]
    pub const fn place(&self) -> usize {
        self.place
    }

    /// The reason, for people, such as `"a | over a group that captures"`.
    #[must_use]
    pub const fn reason(&self) -> &'static str {
        self.reason
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} at byte {} of the pattern", self.reason, self.place)
    }
}

impl std::error::Error for Refusal {}

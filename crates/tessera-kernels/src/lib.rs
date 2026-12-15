//! The kernels of Tessera over borrowed columns and row masks.
//!
//! Kernels do not depend on PostgreSQL or call it. Column storage stays owned
//! by the caller; kernels neither copy columns nor retain their borrows after
//! returning. Successful operations do not allocate; constructing an error may.
//! Mutating a row mask requires exclusive access. Concurrent calls must use
//! disjoint mutable masks and respect the chosen reader's sharing guarantees.
//!
//! Those of any engine are the crate [`relkernels`]'s, re-exported: the
//! integers, the sets, [`count`], [`cast`], the decimals and the strings.
//! Here is what knows PostgreSQL or Tessera's nodes. [`numeric`] reads
//! decimals from the bytes of PostgreSQL's numeric and writes them back,
//! and [`decimal`] adds to their arithmetic the states a record keeps.
//! [`calendar`]
//! is PostgreSQL's calendar of dates and timestamps: its Julian day
//! routines, the truncations, intervals and fields of the date functions.
//! [`float`] holds the comparisons, arithmetic and casts of float4 and
//! float8 with the core's checks. [`varlena`] makes and reads the headers
//! of PostgreSQL's values, and [`error`] gives the errors their SQLSTATEs.
//! Errors do not roll back previously completed words; callers must discard a
//! partial selection after failure. This crate does not introduce a C entry
//! point or catch panics: the C boundary, `tessera-capi`, does.
//!
//! [`table`] is a hash table in a region of memory the caller owns, for
//! joins and grouping, addressed by offsets so that the same bytes serve
//! local and shared memory, and [`sort`] orders a table's records by their
//! integer keys. `unsafe` is denied crate-wide; [`table`] keeps its own in
//! its crate, as [`relkernels`] does. [`phases`], [`shared_spill`] and
//! [`spill_columns`] are the spill's crate's, re-exported as [`table`] is.
//!
//! The `inline` attributes of a hot path are decisions, as the root file of
//! [`relkernels`] explains ("Code shape").

#![deny(unsafe_code)]

pub mod accumulate;
pub mod calendar;
pub mod column_keys;
mod decimal_state;
pub mod error;
pub mod float;
pub mod numeric;
pub mod order;
pub mod sort;
pub use relhash as table;
pub use relspill::{phases, shared_spill, spill_columns};
pub mod varlena;

pub use relkernels::{cast, count, int32, int64, ops, set, smallint, source, text};

/// Decimals: the arithmetic of [`relkernels::decimal`], and the states of
/// it that a record of a grouping keeps.
pub mod decimal {
    pub use crate::decimal_state::*;
    pub use relkernels::decimal::*;
}

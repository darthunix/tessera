//! Safe data structures and algorithms for Tessera.
//!
//! This crate has no PostgreSQL dependency and makes no PostgreSQL calls.
//! [`pieces`] holds the driver of a call in pieces, which does work that
//! grows with a whole input in pieces of a fixed size, so that its caller
//! can check for interrupts between them. The columns of a batch and the
//! masks of its rows are the crate [`relkernels`]'s, re-exported.

#![forbid(unsafe_code)]

pub mod pieces;

pub use relkernels::{
    ColumnReader, ColumnView, RowMask, RowMaskView, WordBlock, WordValues, check_rows, ones,
};

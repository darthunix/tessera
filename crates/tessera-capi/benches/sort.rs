//! Sorts of items and the items of a sort's table, against
//! `sort_unstable` and a plain loop over the keys.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "a benchmark program stops on a broken fixture by panicking"
)]
#[path = "support/sorting.rs"]
mod sorting;
mod support;

fn main() -> anyhow::Result<()> {
    support::runner::main(sorting::bench)
}

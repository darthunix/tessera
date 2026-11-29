//! Passes over a whole hash table in one call, against plain loops over
//! a chained table.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "a benchmark program stops on a broken fixture by panicking"
)]
#[path = "support/passes.rs"]
mod passes;
mod support;

fn main() -> anyhow::Result<()> {
    support::runner::main(passes::bench)
}

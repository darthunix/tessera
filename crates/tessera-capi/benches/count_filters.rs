//! Adds and probes of the filters of counts at the sizes of ClickBench's
//! groupings, far larger than the caches.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "a benchmark program stops on a broken fixture by panicking"
)]
#[path = "support/counting.rs"]
mod counting;
mod support;

fn main() -> anyhow::Result<()> {
    support::runner::main(counting::bench)
}

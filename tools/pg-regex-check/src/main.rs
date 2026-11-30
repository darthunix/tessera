//! PostgreSQL's answers for the crate pg-regex.
//!
//! `cargo pg-regex-check corpus` starts a cluster of its own on the build
//! that `PG_CONFIG` names, in UTF-8 with the C locale, asks it about the
//! small worlds of patterns and strings and the list written by hand, and
//! writes its answers into `crates/pg-regex/tests/corpus/`, which the
//! crate's tests read with no server. Run it again when
//! `.github/postgres.env` moves.

mod corpus;
mod forms;
mod hand;

use std::path::{Path, PathBuf};

use anyhow::Result;
use clap::{Parser, Subcommand};
use tessera_pgtool::{Cluster, ClusterSpec, Pg};

#[derive(Parser)]
#[command(about = "PostgreSQL's answers for pg-regex")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Write the corpus of PostgreSQL's answers the crate's tests read.
    Corpus {
        /// The port of the tool's own server.
        #[arg(long, default_value_t = 5473)]
        port: u16,
        /// Where the files go.
        #[arg(long)]
        out: Option<PathBuf>,
    },
}

/// The root of the repository.
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn cluster(port: u16) -> Result<Cluster> {
    let pg = Pg::discover()?;
    let spec = ClusterSpec {
        // A data directory for each major version, as a cluster holds one.
        name: format!("pg-regex-{}", pg.major()),
        database: "pg_regex".into(),
        application: "pg-regex-check".into(),
        conf_name: "pg-regex-check.conf".into(),
        conf: format!("port = {port}\nunix_socket_directories = '/tmp'\nfsync = off\n"),
        port,
        socket_dir: "/tmp".into(),
        // UTF-8 and the C locale: the server whose answers the crate gives.
        initdb_args: vec!["--no-locale".into()],
        extensions: Vec::new(),
        stop_hint: "pg_ctl stop on the tool's data directory".into(),
    };
    Ok(Cluster::new(
        pg,
        &root().join("target/pg-regex-check"),
        spec,
    ))
}

fn main() -> Result<()> {
    match Cli::parse().command {
        Command::Corpus { port, out } => {
            let cluster = cluster(port)?;
            let out = out.unwrap_or_else(|| root().join("crates/pg-regex/tests/corpus"));
            let result = cluster
                .start()
                .and_then(|_| cluster.connect())
                .and_then(|mut client| corpus::write(&mut client, &out));
            // The cluster is the tool's alone: it stops after every run,
            // one left by an interrupted run too, also after an error,
            // which is the one reported.
            result.and(cluster.stop().map(|_| ()))
        }
    }
}

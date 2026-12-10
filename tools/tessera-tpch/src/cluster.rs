//! The cluster of one scale factor: tessera-pgtool's cluster with the
//! settings, the database and the contrib modules of TPC-H, a data
//! directory per scale factor under `target/bench-runs/`; or a server
//! that runs already, attached to, with the tool's database in it.

use std::ops::Deref;
use std::path::Path;

use anyhow::Result;

pub use tessera_pgtool::{Pg, install_tessera};

use crate::config::{Scale, ServerSettings};

/// The contrib modules the tool needs: `pg_prewarm` reads the tables into
/// shared buffers before a timed run, `pg_buffercache` checks that they
/// stayed there.
pub const CONTRIB: [&str; 2] = ["pg_prewarm", "pg_buffercache"];

/// The database the data is loaded into.
pub const DATABASE: &str = "tpch";

/// The cluster of one scale factor.
pub struct Cluster {
    cluster: tessera_pgtool::Cluster,
    pub settings: ServerSettings,
    /// The primary segments of Greengage, none on PostgreSQL.
    pub segments: u32,
}

impl Cluster {
    pub fn new(pg: Pg, runs: &Path, scale: &Scale, settings: ServerSettings) -> Cluster {
        Cluster {
            cluster: tessera_pgtool::Cluster::new(pg, runs, spec(scale, &settings)),
            settings,
            segments: 0,
        }
    }

    /// The server on the settings' port, whose `shared_buffers` the
    /// settings take. Greengage has no pg_prewarm nor pg_buffercache: its
    /// append-optimized tables are read past shared buffers.
    pub fn attach(scale: &Scale, mut settings: ServerSettings) -> Result<Cluster> {
        let mut cluster = tessera_pgtool::Cluster::attach(spec(scale, &settings))?;
        let mut client = cluster.connect_to("postgres")?;
        settings.shared_buffers = client
            .query_one("SELECT current_setting('shared_buffers')", &[])?
            .get(0);
        let mut segments = 0;
        if cluster.greengage {
            segments = client
                .query_one(
                    "SELECT count(*)::int4 FROM gp_segment_configuration
                      WHERE role = 'p' AND content >= 0",
                    &[],
                )?
                .get::<_, i32>(0) as u32;
            cluster.spec.extensions.retain(|name| name == "tessera");
        }
        Ok(Cluster {
            cluster,
            settings,
            segments,
        })
    }
}

fn spec(scale: &Scale, settings: &ServerSettings) -> tessera_pgtool::ClusterSpec {
    tessera_pgtool::ClusterSpec {
        name: format!("tpch-sf{scale}"),
        database: DATABASE.into(),
        application: "tessera-tpch".into(),
        conf_name: "tessera-tpch.conf".into(),
        conf: settings.conf(),
        port: settings.port,
        socket_dir: settings.socket_dir.clone(),
        // The C locale: the answers of TPC-H sort strings by their
        // bytes, and both modes compare them under one collation.
        initdb_args: vec!["--no-locale".into()],
        extensions: std::iter::once("tessera")
            .chain(CONTRIB)
            .map(String::from)
            .collect(),
        stop_hint: "cargo tpch stop --sf <its scale>".into(),
    }
}

impl Deref for Cluster {
    type Target = tessera_pgtool::Cluster;

    fn deref(&self) -> &tessera_pgtool::Cluster {
        &self.cluster
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pg(version: &str) -> Pg {
        Pg {
            pg_config: "/pg/bin/pg_config".into(),
            bindir: "/pg/bin".into(),
            pkglibdir: "/pg/lib".into(),
            sharedir: "/pg/share".into(),
            version: version.into(),
        }
    }

    #[test]
    fn clusters_are_per_scale() {
        let settings = ServerSettings {
            port: 5434,
            socket_dir: "/tmp".into(),
            shared_buffers: "2GB".into(),
        };
        let scale = Scale::parse("0.01").unwrap();
        let cluster = Cluster::new(
            pg("PostgreSQL 20devel"),
            Path::new("/runs"),
            &scale,
            settings,
        );
        assert_eq!(cluster.data, Path::new("/runs/pgdata-tpch-sf0.01"));
        assert_eq!(cluster.log, Path::new("/runs/tpch-sf0.01-server.log"));
    }
}

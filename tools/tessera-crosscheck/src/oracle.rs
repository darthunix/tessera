//! The oracle: the same query with Tessera on and off, in one connection,
//! as the SQL suites' `agg_same` runs it. The rows are compared as a
//! multiset (aggregated in a sorted array of their text), and those of a
//! query ordered by every output column in their order. When both modes
//! fail with SQLSTATEs of one class, they agree, unless one is an internal
//! error (class XX): a batch evaluates a condition for its 64 rows before
//! it computes their outputs, so of two rows that would each raise an
//! error the batch can meet the other first. Errors of two classes, such
//! as an overflow (22003) and a NaN cast to an integer (0A000), agree only
//! when the error with Tessera is the data's too: the core raises one of
//! its class on the relaxed query or a probe (below). A lost connection is
//! a crash of the backend; the server restarts every backend after one,
//! and the oracle connects again.
//!
//! A data exception (class 22: an overflow, a division by zero) in one
//! mode only is a row that mode's plan evaluates and the other's does not:
//! rows past a LIMIT in a batch of 64 or in a parallel worker, a group the
//! core's sorted grouping never reaches under a limit, a join condition
//! one plan hashes on and the other checks after a match, a condition over
//! two tables that one join order tests at their join and the other after
//! a third table. Expressions carry no promise of which rows they are
//! evaluated for, in the core either, so that is agreement when the error
//! is the data's: the mode that returned rows raises a data exception too
//! on the relaxed query (no LIMIT, no DISTINCT, joins that read every
//! row), on a probe of one table (every row of it, through each largest
//! part of the query's expressions that reads it alone), or on a probe of
//! a condition, an output or a grouping key over several tables (every
//! row of their join by the query's other conditions over them, where
//! the core's plan keeps all its joins as inner, semi and anti joins).
//! Otherwise the error is one mode's own, an overflow that is none, or
//! one missed.
//!
//! The table of strings has a Parquet twin, `words_pq`: its rows, read
//! back from the heap table, written by the reader's crate in three
//! files, of chunks through a dictionary, of plain chunks, and of chunks
//! whose dictionary fills up and falls back to plain pages. A query that
//! reads the table of strings, and whose modes agree, runs once more over
//! the twin with Tessera on, against the heap table with it off: a fault
//! of the reader, which both modes over the twin would share, shows there.
//!
//! A query whose modes return the same rows, and whose rows split by a
//! condition (`Query::partitioned`), runs once more with Tessera on as
//! the union of three parts: its rows for which the condition is true,
//! false and unknown. Each row is in one part, so the union has the
//! query's rows. Tessera evaluates `IS TRUE`, `IS FALSE` and `IS
//! UNKNOWN` of the condition in its own batches, under a plan of its own,
//! and a row lost or doubled between the parts shows against the rows the
//! core gave. An error or a timeout of the union decides nothing: the
//! condition runs over rows the query never evaluated it for.

use std::fmt::Write;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use parquet::basic::{Encoding, LogicalType};
use parquet::file::reader::{FileReader, SerializedFileReader};
use postgres::SimpleQueryMessage;
use postgres::error::SqlState;
use tessera_parquet::testing::{self, Column, Options, Values};
use tessera_pgtool::Cluster;

use crate::ast::{JoinKind, Query, quote};
use crate::schema::WORDS_ROWS;

/// How the table of strings is written in its query's SQL, and its twin.
const TWINNED: &str = " words AS ";
const TWIN: &str = " words_pq AS ";

/// Whether the SQL of a query reads the table of strings.
pub fn reads_twinned(sql: &str) -> bool {
    sql.contains(TWINNED)
}

/// The SQL with the table of strings read from its Parquet twin: the
/// generator writes a table as `name AS alias`, and no literal holds that.
pub fn twinned(sql: &str) -> String {
    sql.replace(TWINNED, TWIN)
}

/// The SQL that makes the Parquet twin over `files`.
pub fn twin_table(files: &[PathBuf]) -> String {
    let files: Vec<String> = files
        .iter()
        .map(|path| path.display().to_string())
        .collect();
    format!(
        "CREATE SERVER IF NOT EXISTS twin FOREIGN DATA WRAPPER tessera_parquet; \
         DROP FOREIGN TABLE IF EXISTS words_pq; \
         CREATE FOREIGN TABLE words_pq (id int4, a int4, t text, u text) \
         SERVER twin OPTIONS (files {}); ANALYZE words_pq;",
        quote(&files.join(","))
    )
}

/// Whether every string chunk of a group of the file has a dictionary
/// page and data pages both through it and plain, as a writer falls back
/// when its dictionary fills up: the footer's mask of the data pages'
/// encodings, which the reader reads too.
fn falls_back(path: &Path) -> Result<bool> {
    let reader = SerializedFileReader::new(File::open(path)?)?;
    Ok(reader.metadata().row_groups().iter().any(|group| {
        group.columns()[2..].iter().all(|chunk| {
            let dictionary =
                |e: &Encoding| matches!(e, Encoding::PLAIN_DICTIONARY | Encoding::RLE_DICTIONARY);
            chunk.dictionary_page_offset().is_some()
                && chunk.page_encoding_stats_mask().is_some_and(|mask| {
                    mask.encodings().any(|e| dictionary(&e))
                        && mask.encodings().any(|e| !dictionary(&e))
                })
        })
    }))
}

/// Whether a verdict met while shrinking stands for `original`: the same
/// class of finding, by the same comparison, of two modes or over the
/// twin.
pub fn same_finding(original: &Verdict, verdict: &Verdict) -> bool {
    original.class().is_some()
        && verdict.class() == original.class()
        && verdict.twin == original.twin
}

/// How long one mode of a query may run by default (`--statement-timeout`).
/// Only the query runs under it, and after a query that failed in the
/// relaxed query's transaction, the ROLLBACK of that transaction: the
/// oracle's own statements, its settings, transactions and the data's
/// setup, can stall on a slow machine too, and that is no finding.
pub const STATEMENT_TIMEOUT: Duration = Duration::from_secs(5);

/// The outcomes of two modes under the limit `limit`. When one ran out of
/// time and the other returned its rows or raised a data exception
/// (class 22) after half of it, both ran near the limit, and which of
/// them ends first is the machine's: the rows or the error count as timed
/// out too. A data exception ends a query at the row that raises it,
/// which the two modes meet in their own orders of the rows. A crash or
/// another error stays what it was.
fn near_limit(
    a: &(Outcome, Duration),
    b: &(Outcome, Duration),
    limit: Duration,
) -> (Outcome, Outcome) {
    let near = |(outcome, time): &(Outcome, Duration), other: &Outcome| {
        let late = *other == Outcome::Timeout && *time > limit / 2;
        let ended = matches!(outcome, Outcome::Rows(_)) || outcome.error_class() == Some("22");
        if late && ended {
            Outcome::Timeout
        } else {
            outcome.clone()
        }
    };
    (near(a, &b.0), near(b, &a.0))
}

/// Whether a plan in EXPLAIN's JSON has `joins` joins or more, and inner
/// and semi joins alone: no outer join, and no anti join, which the
/// planner also makes of an outer join whose nullable side a condition
/// above tests for NULL, unless `anti` says the query has no outer join,
/// so that each anti join is one of a NOT EXISTS: that removes rows of
/// its outer side only, after or before the joins of the query. A semi
/// or anti join of an EXISTS adds to the count.
fn joins_inner(plan: &str, joins: usize, anti: bool) -> bool {
    const KEY: &str = "\"Join Type\": \"";
    let mut kinds = plan
        .match_indices(KEY)
        .map(|(at, _)| &plan[at + KEY.len()..]);
    let inner = |kind: &&str| {
        let anti_kinds: &[&str] = if anti {
            &["Anti\"", "Right Anti\""]
        } else {
            &[]
        };
        ["Inner\"", "Semi\"", "Right Semi\""]
            .iter()
            .chain(anti_kinds)
            .any(|inner| kind.starts_with(inner))
    };
    plan.matches(KEY).count() >= joins && kinds.all(|kind| inner(&kind))
}

/// The nodes of Tessera that ran in a plan of EXPLAIN ANALYZE in JSON, each
/// by its name, and again with each way it ran: "spilled", its Disk Usage
/// shown; "past a floor", its Count Floor shown (a top-N by count read
/// twice); "in workers", below a Gather that launched any; and "rescanned",
/// more loops than the processes that ran it. A node of no loop never ran
/// and counts for nothing, though those below it may have: a gather that
/// launched no worker reads the plan below its send itself. A plan
/// without ANALYZE shows no loop.
fn ran(plan: &str) -> Vec<String> {
    fn walk(node: &serde_json::Value, processes: u64, ran: &mut Vec<String>) {
        let loops = node["Actual Loops"].as_u64().unwrap_or(0);
        let name = node["Custom Plan Provider"].as_str().filter(|_| loops > 0);
        if let Some(name) = name {
            ran.push(name.to_string());
            if node.get("Disk Usage").is_some() {
                ran.push(format!("{name} spilled"));
            }
            if node.get("Count Floor").is_some() {
                ran.push(format!("{name} past a floor"));
            }
            if processes > 1 {
                ran.push(format!("{name} in workers"));
            }
            if loops > processes {
                ran.push(format!("{name} rescanned"));
            }
        }
        // The leader runs the plan below a Gather too.
        let processes = match node["Workers Launched"].as_u64() {
            Some(launched) if launched > 0 => launched + 1,
            _ => processes,
        };
        for child in node["Plans"].as_array().into_iter().flatten() {
            walk(child, processes, ran);
        }
    }
    let mut ran = Vec::new();
    if let Ok(plans) = serde_json::from_str::<serde_json::Value>(plan) {
        for plan in plans.as_array().into_iter().flatten() {
            walk(&plan["Plan"], 1, &mut ran);
        }
    }
    ran
}

/// The analysis of a query's plan as it runs, before the query (`Oracle::ran`).
pub const ANALYZE: &str = "EXPLAIN (ANALYZE, TIMING OFF, SUMMARY OFF, BUFFERS OFF, FORMAT JSON)";

/// What ran of the plan of a query with Tessera on (`Oracle::ran`).
#[derive(Debug, Default)]
pub struct Ran {
    /// Whether the plan has a node of Tessera.
    pub planned: bool,
    /// The nodes of Tessera that ran and the ways they ran (`ran`), from
    /// EXPLAIN ANALYZE; none without it.
    pub nodes: Vec<String>,
    /// EXPLAIN ANALYZE's outcome when it lost the connection: a crash in a
    /// third run of the query, which its two runs before did not have.
    pub lost: Option<Outcome>,
}

/// How one mode of a query ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The first column of the first row: the rows' text, sorted, in one
    /// array, or a probe's sum of their lengths; `None` without rows.
    Rows(Option<String>),
    /// An error: its SQLSTATE and message.
    Error { code: String, message: String },
    /// statement_timeout cancelled it.
    Timeout,
    /// The connection was lost: the backend crashed.
    Lost(String),
}

impl Outcome {
    fn short(&self) -> String {
        let text = match self {
            Outcome::Rows(None) => "no rows".to_string(),
            Outcome::Rows(Some(rows)) => format!("rows {rows}"),
            Outcome::Error { code, message } => format!("ERROR {code}: {message}"),
            Outcome::Timeout => "timeout".to_string(),
            Outcome::Lost(message) => format!("connection lost: {message}"),
        };
        let mut short: String = text.chars().take(400).collect();
        if short.len() < text.len() {
            short.push('…');
        }
        short
    }
}

impl Outcome {
    fn is_data_exception(&self) -> bool {
        self.error_class() == Some("22")
    }

    /// The class of an error's SQLSTATE, its first two characters.
    fn error_class(&self) -> Option<&str> {
        match self {
            Outcome::Error { code, .. } => code.get(..2),
            _ => None,
        }
    }
}

/// What the two modes of a query did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Verdict {
    pub on: Outcome,
    pub off: Outcome,
    /// After a data exception in one mode only: the relaxed query in the
    /// mode that returned rows. After errors of two classes: the relaxed
    /// query without Tessera, seeking an error of the class with it.
    pub relaxed: Option<Outcome>,
    /// Whether `on` is the query over the Parquet twin of the table of
    /// strings with Tessera on, and `off` the query over the heap table
    /// with it off.
    pub twin: bool,
    /// After the same rows in both modes: the query's rows split by its
    /// partition, with Tessera on (`Query::partitioned`).
    pub partitions: Option<Outcome>,
}

impl Verdict {
    /// The mode that returned rows where the other raised a data
    /// exception: true for on.
    fn one_sided(&self) -> Option<bool> {
        match (&self.on, &self.off) {
            (Outcome::Rows(_), off) if off.is_data_exception() => Some(true),
            (on, Outcome::Rows(_)) if on.is_data_exception() => Some(false),
            _ => None,
        }
    }

    /// Whether the modes disagree, or one crashed: a finding.
    pub fn is_finding(&self) -> bool {
        self.class().is_some()
    }

    /// What kind of finding this is, if it is one; shrinking keeps it.
    pub fn class(&self) -> Option<&'static str> {
        self.modes_class().or_else(|| self.partitions_class())
    }

    /// Whether the finding is in the rows split by the partition, the two
    /// modes agreeing.
    pub fn in_partitions(&self) -> bool {
        self.modes_class().is_none() && self.partitions_class().is_some()
    }

    /// The finding of the split rows against the rows of both modes.
    fn partitions_class(&self) -> Option<&'static str> {
        match (&self.on, &self.partitions) {
            (Outcome::Rows(on), Some(Outcome::Rows(split))) => {
                (on != split).then_some("rows of the partitions differ")
            }
            (_, Some(Outcome::Lost(_))) => Some("crash in the partitions"),
            (_, Some(Outcome::Error { code, .. })) if code.starts_with("XX") => {
                Some("internal error in the partitions")
            }
            _ => None,
        }
    }

    /// The class of the error with Tessera where both modes failed with
    /// errors of two classes, neither internal: the class the relaxed
    /// query and the probes without Tessera seek.
    fn classes_apart(&self) -> Option<String> {
        let on = self.on.error_class()?;
        let off = self.off.error_class()?;
        (on != off && on != "XX" && off != "XX").then(|| on.to_string())
    }

    /// The finding of the two modes alone.
    fn modes_class(&self) -> Option<&'static str> {
        match (&self.on, &self.off) {
            (Outcome::Lost(_), _) | (_, Outcome::Lost(_)) => Some("crash"),
            (Outcome::Rows(on), Outcome::Rows(off)) => (on != off).then_some("rows differ"),
            (Outcome::Error { code: on, .. }, Outcome::Error { code: off, .. })
                if on.starts_with("XX") || off.starts_with("XX") =>
            {
                Some("internal error")
            }
            // The core raised no error of the class Tessera did.
            (Outcome::Error { .. }, Outcome::Error { .. }) => {
                let class = self.classes_apart();
                let found = self.relaxed.as_ref().and_then(Outcome::error_class);
                class
                    .filter(|class| found != Some(class))
                    .map(|_| "error of another class with Tessera")
            }
            (Outcome::Timeout, Outcome::Timeout) => None,
            (Outcome::Timeout, _) => Some("timeout with Tessera only"),
            // Without Tessera the core is the oracle: when it runs out of
            // time there is no answer to judge Tessera's by, but an
            // internal error needs none.
            (Outcome::Error { code, .. }, Outcome::Timeout) if code.starts_with("XX") => {
                Some("internal error")
            }
            (_, Outcome::Timeout) => None,
            (Outcome::Error { code, .. }, _) | (_, Outcome::Error { code, .. })
                if code.starts_with("XX") =>
            {
                Some("internal error")
            }
            _ if self.skipped() => None,
            (Outcome::Error { .. }, _) => Some("error with Tessera only"),
            _ => Some("error without Tessera only"),
        }
    }

    /// A data exception in one mode only, which the relaxed query in the
    /// other raises too: rows one plan skips.
    fn skipped(&self) -> bool {
        self.one_sided().is_some()
            && self
                .relaxed
                .as_ref()
                .is_some_and(Outcome::is_data_exception)
    }

    /// The kind of the outcome, for the counts of a run.
    pub fn kind(&self) -> &'static str {
        if let Some(class) = self.class() {
            return class;
        }
        match (&self.on, &self.off) {
            _ if self.skipped() => "error of a row one plan skips",
            (Outcome::Rows(_) | Outcome::Error { .. }, Outcome::Timeout) => {
                "timeout without Tessera only"
            }
            (Outcome::Rows(_), _) => "same rows",
            (Outcome::Error { code: on, .. }, Outcome::Error { code: off, .. }) if on == off => {
                "same error"
            }
            _ if self.classes_apart().is_some() => "errors of two classes, both the data's",
            (Outcome::Error { .. }, _) => "both failed",
            _ => "both timed out",
        }
    }

    pub fn describe(&self) -> String {
        let mut text = String::new();
        if self.twin {
            text.push_str(
                "on: over the Parquet twin, with Tessera; off: over the heap table, without\n",
            );
        }
        let _ = write!(text, "on: {}\noff: {}", self.on.short(), self.off.short());
        // The relaxed query runs in the mode that returned rows, and after
        // errors of two classes without Tessera.
        let probed = self.one_sided().or(self.classes_apart().map(|_| false));
        if let (Some(on), Some(relaxed)) = (probed, &self.relaxed) {
            let mode = if on { "on" } else { "off" };
            let _ = write!(text, "\nrelaxed, {mode}: {}", relaxed.short());
        }
        if let Some(partitions) = &self.partitions {
            let _ = write!(text, "\npartitions, on: {}", partitions.short());
        }
        text
    }
}

/// The settings of a run with Tessera on. Besides `tessera.enable`,
/// `tessera.regexp_compile_rows` at 1: the crate pg-regex compiles a drawn
/// pattern of `regexp_replace` once the core's function has computed its
/// first call, and computes its rows from the second, where the default
/// of 1 024 rows would leave most of them to the core. A run with Tessera
/// off reads no such setting.
pub const ON: &str = "SET tessera.enable = on; SET tessera.regexp_compile_rows = 1;";

pub struct Oracle<'c> {
    cluster: &'c Cluster,
    client: postgres::Client,
    /// The limit of a query in one mode.
    timeout: Duration,
}

impl<'c> Oracle<'c> {
    pub fn connect(cluster: &'c Cluster, timeout: Duration) -> Result<Oracle<'c>> {
        Ok(Oracle {
            cluster,
            client: cluster.connect()?,
            timeout,
        })
    }

    /// Runs the SQL that creates and fills the tables, in one piece.
    pub fn load(&mut self, setup: &str) -> Result<()> {
        self.reconnect()?;
        self.client
            .batch_execute(setup)
            .context("cannot create the tables")?;
        self.write_twin().context("cannot write the Parquet twin")
    }

    /// Writes the Parquet twin of the table of strings from its rows, in a
    /// file of chunks through a dictionary, one of plain chunks, and one
    /// of chunks whose dictionary falls back to plain pages, and makes the
    /// foreign table over them.
    pub fn twin_files(&self) -> Vec<PathBuf> {
        let directory = self.cluster.data.with_file_name("crosscheck-twin");
        (0..3)
            .map(|index| directory.join(format!("words-{index}.parquet")))
            .collect()
    }

    fn write_twin(&mut self) -> Result<()> {
        let directory = self.cluster.data.with_file_name("crosscheck-twin");
        fs::create_dir_all(&directory)?;
        let rows = self
            .client
            .query("SELECT id, a, t, u FROM words ORDER BY id", &[])?;
        let ints = |at: usize| -> Vec<Option<i32>> { rows.iter().map(|row| row.get(at)).collect() };
        let strings = |at: usize| -> Vec<Option<Vec<u8>>> {
            rows.iter()
                .map(|row| row.get::<_, Option<String>>(at).map(String::into_bytes))
                .collect()
        };
        let (id, a, t, u) = (ints(0), ints(1), strings(2), strings(3));
        // A group of the first and of the last file is longer than a
        // window of the reader, 1024 rows: the reader carries its forward
        // read from one window to the next, and windows share a dictionary.
        let (first, second) = (1300, 1800);
        anyhow::ensure!(rows.len() == WORDS_ROWS as usize, "words holds other rows");
        let paged = |group, dictionary| Options {
            page_rows: Some(64),
            ..Options::new(group, dictionary)
        };
        let mixed = Options {
            page_rows: Some(32),
            dictionary_bytes: Some(64),
            ..Options::new(rows.len() - second, true)
        };
        let parts = [
            (0..first, paged(first, true)),
            (first..second, paged(128, false)),
            (second..rows.len(), mixed),
        ];
        let files = self.twin_files();
        for ((range, options), path) in parts.into_iter().zip(&files) {
            let string = |name: &str, values: &[Option<Vec<u8>>]| {
                Column::new(name, Values::Bytes(values.to_vec())).logical(LogicalType::String)
            };
            let columns = [
                Column::new("id", Values::Int32(id[range.clone()].to_vec())),
                Column::new("a", Values::Int32(a[range.clone()].to_vec())),
                string("t", &t[range.clone()]),
                string("u", &u[range]),
            ];
            testing::write_with(path, &columns, options)?;
        }
        anyhow::ensure!(
            falls_back(&files[2])?,
            "the twin's last file has no chunk whose dictionary falls back to plain pages"
        );
        self.client.batch_execute(&twin_table(&files))?;
        Ok(())
    }

    /// Runs `query` in both modes under its settings.
    pub fn check(&mut self, query: &Query) -> Result<Verdict> {
        let sql = query.sql();
        // The subquery's order holds: a subquery with ORDER BY is not
        // pulled up, and the aggregate over it is not parallel.
        let aggregated = |sql: &str| {
            if query.ordered() {
                format!("SELECT array_agg(q::text) FROM ({sql}) AS q")
            } else {
                format!("SELECT array_agg(q::text ORDER BY q::text) FROM ({sql}) AS q")
            }
        };
        let wrapped = aggregated(&sql);
        let prelude = query.settings.statements();
        let mut run = |mode: &str, sql: &str| -> Result<(Outcome, Duration)> {
            self.reconnect()?;
            self.client.batch_execute(&format!("{prelude} {mode}"))?;
            let start = Instant::now();
            let outcome = self.run(sql);
            Ok((outcome, start.elapsed()))
        };
        let on = run(ON, &wrapped)?;
        let off = run("SET tessera.enable = off;", &wrapped)?;
        // The rows split by the partition, only where both modes gave the
        // same: they are the oracle the parts are held to.
        let partitions = match (query.partitioned(), &on.0, &off.0) {
            (Some(split), Outcome::Rows(on), Outcome::Rows(off)) if on == off => {
                Some(run(ON, &aggregated(&split))?.0)
            }
            _ => None,
        };
        let twin = (reads_twinned(&sql))
            .then(|| run(ON, &twinned(&wrapped)))
            .transpose()?;
        let (on_outcome, off_outcome) = near_limit(&on, &off, self.timeout);
        let mut verdict = Verdict {
            on: on_outcome,
            off: off_outcome,
            relaxed: None,
            twin: false,
            partitions,
        };
        if let Some(on) = verdict.one_sided() {
            verdict.relaxed = Some(self.relaxed(query, &prelude, on, false, "22")?);
        } else if let Some(class) = verdict.classes_apart() {
            verdict.relaxed = Some(self.relaxed(query, &prelude, false, false, &class)?);
        }
        let Some(twin) = twin else {
            return Ok(verdict);
        };
        if verdict.is_finding() {
            return Ok(verdict);
        }
        let (twin, off) = near_limit(&twin, &off, self.timeout);
        let mut over_twin = Verdict {
            on: twin,
            off,
            relaxed: None,
            twin: true,
            partitions: None,
        };
        if let Some(on) = over_twin.one_sided() {
            over_twin.relaxed = Some(self.relaxed(query, &prelude, on, on, "22")?);
        } else if let Some(class) = over_twin.classes_apart() {
            over_twin.relaxed = Some(self.relaxed(query, &prelude, false, false, &class)?);
        }
        Ok(if over_twin.is_finding() {
            over_twin
        } else {
            verdict
        })
    }

    /// The relaxed query in one mode, then its probes, in a transaction
    /// whose settings make joins read every row of both sides: no nested
    /// loop or merge join, no index, and with Tessera on the core's hash
    /// join over Tessera's scans and filters (the least join cost unit
    /// makes the node's join cost thousands of times the core's). A hash
    /// join still skips its inner side after an empty outer one, in the
    /// core and in Tessera alike; the probes do not.
    /// With `twin`, all of them over the Parquet twin. The outcome is the
    /// first error of `class` (22, a data exception, after an error in
    /// one mode only), internal error or crash among them, or else the
    /// relaxed query's.
    fn relaxed(
        &mut self,
        query: &Query,
        prelude: &str,
        on: bool,
        twin: bool,
        class: &str,
    ) -> Result<Outcome> {
        let over = |sql: String| if twin { twinned(&sql) } else { sql };
        let sql = over(query.relaxed().sql());
        let wrapped = format!("SELECT array_agg(q::text ORDER BY q::text) FROM ({sql}) AS q");
        let mut joint = Vec::new();
        for (branch, joins) in query.branches() {
            if self.inner_joins_only(&branch, joins)? {
                joint.extend(branch.joint_probes());
            }
        }
        let mode = if on {
            "SET LOCAL tessera.enable = on; SET LOCAL tessera.join_cost_unit = 0.001; \
             SET LOCAL tessera.regexp_compile_rows = 1;"
        } else {
            "SET LOCAL tessera.enable = off;"
        };
        self.reconnect()?;
        let settings = self.client.batch_execute(&format!(
            "{prelude} BEGIN; {mode} SET LOCAL enable_nestloop = off; \
             SET LOCAL enable_mergejoin = off; SET LOCAL enable_indexscan = off; \
             SET LOCAL enable_indexonlyscan = off; SET LOCAL enable_bitmapscan = off;"
        ));
        // Then each probe, those of one table first, which are small, until
        // one raises an error of the class. One that times out or fails
        // otherwise tells nothing, and a savepoint lets the next one run; an
        // internal error or a crash is a finding of its own and ends them.
        let probes = query.probes().into_iter().chain(joint).map(over);
        let outcome = settings.map_err(anyhow::Error::from).and_then(|()| {
            let mut outcome = None;
            for sql in std::iter::once(wrapped).chain(probes) {
                self.client.batch_execute("SAVEPOINT probe")?;
                let probed = self.run(&sql);
                let internal =
                    matches!(&probed, Outcome::Error { code, .. } if code.starts_with("XX"));
                let sought = probed.error_class() == Some(class);
                if internal || sought || matches!(probed, Outcome::Lost(_)) {
                    return Ok(probed);
                }
                if !matches!(probed, Outcome::Rows(_)) {
                    self.client.batch_execute("ROLLBACK TO SAVEPOINT probe")?;
                }
                outcome.get_or_insert(probed);
            }
            Ok(outcome.unwrap_or(Outcome::Rows(None)))
        });
        // The transaction ends whatever happened in it, the session's
        // settings with it.
        if !self.client.is_closed() {
            self.client.batch_execute("ROLLBACK")?;
        }
        outcome
    }

    /// Whether the core's plan of `query`, one SELECT of `joins` joins,
    /// has every one of them, and inner and semi joins alone, or anti joins
    /// of NOT EXISTS beside them: the planner made its outer joins inner
    /// where a condition above rejects their NULLs, and may then join any
    /// of its tables first. A plan short of a join is one the planner
    /// proved empty, and tests no condition.
    fn inner_joins_only(&mut self, query: &Query, joins: usize) -> Result<bool> {
        self.reconnect()?;
        self.client.batch_execute(&format!(
            "{} SET tessera.enable = off;",
            query.settings.statements()
        ))?;
        let Outcome::Rows(Some(plan)) = self.run(&format!("EXPLAIN (FORMAT JSON) {}", query.sql()))
        else {
            return Ok(false);
        };
        let anti = query
            .select
            .joins
            .iter()
            .all(|join| join.kind == JoinKind::Inner);
        Ok(joins_inner(&plan, joins, anti))
    }

    /// What ran of the plan of `query` with Tessera on: with `analyze`, the
    /// nodes of the plan EXPLAIN ANALYZE gives, or its crash; when that
    /// does not finish or without `analyze`, whether the plan alone has a
    /// node of Tessera.
    pub fn ran(&mut self, query: &Query, analyze: bool) -> Result<Ran> {
        const TESSERA: &str = "\"Custom Plan Provider\": \"Tess";
        self.reconnect()?;
        self.client
            .batch_execute(&format!("{} {ON}", query.settings.statements()))?;
        let sql = query.sql();
        if analyze {
            match self.run(&format!("{ANALYZE} {sql}")) {
                Outcome::Rows(Some(plan)) => {
                    return Ok(Ran {
                        planned: plan.contains(TESSERA),
                        nodes: ran(&plan),
                        lost: None,
                    });
                }
                lost @ Outcome::Lost(_) => {
                    return Ok(Ran {
                        lost: Some(lost),
                        ..Ran::default()
                    });
                }
                _ => {}
            }
        }
        let Outcome::Rows(Some(plan)) = self.run(&format!("EXPLAIN (FORMAT JSON) {sql}")) else {
            return Ok(Ran::default());
        };
        Ok(Ran {
            planned: plan.contains(TESSERA),
            ..Ran::default()
        })
    }

    /// Runs one query of a mode under the limit, set in the query's own
    /// message and reset at its end. The message is a transaction of its
    /// own, or a part of the relaxed query's, which keeps the limit to its
    /// ROLLBACK only after a query that failed and skipped the reset.
    fn run(&mut self, sql: &str) -> Outcome {
        // The reset also takes a cancel that the limit leaves pending when
        // it fires after the query's last check for interrupts, while its
        // rows go out: the query ran to the limit, and the message fails.
        // Without it the cancel would fail the session's next statement,
        // one of the oracle's own, before that statement runs.
        let sql = format!(
            "SET LOCAL statement_timeout = {}; {sql}; SET LOCAL statement_timeout = 0",
            self.timeout.as_millis()
        );
        match self.client.simple_query(&sql) {
            Ok(messages) => Outcome::Rows(
                messages
                    .into_iter()
                    .find_map(|message| match message {
                        SimpleQueryMessage::Row(row) => Some(row.get(0).map(str::to_string)),
                        _ => None,
                    })
                    .flatten(),
            ),
            Err(error) if error.code() == Some(&SqlState::QUERY_CANCELED) => Outcome::Timeout,
            Err(error) => match error.as_db_error() {
                Some(db) if !self.client.is_closed() => Outcome::Error {
                    code: db.code().code().to_string(),
                    message: db.message().to_string(),
                },
                _ => Outcome::Lost(tessera_pgtool::message(&error)),
            },
        }
    }

    /// Connects again after a crash, as the server restarts its backends,
    /// within a minute.
    fn reconnect(&mut self) -> Result<()> {
        if !self.client.is_closed() {
            return Ok(());
        }
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            match self.cluster.connect() {
                Ok(client) => {
                    self.client = client;
                    return Ok(());
                }
                Err(error) if Instant::now() > deadline => return Err(error),
                Err(_) => std::thread::sleep(Duration::from_millis(500)),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(text: &str) -> Outcome {
        Outcome::Rows(Some(text.into()))
    }

    /// The finding of seed 20261209 over the Parquet twin: the core's anti
    /// join of a NOT EXISTS removed the rows of t0 whose t0.a + t1.id
    /// overflows before it joined t1, Tessera's join of t0 and t1 tested
    /// the sum first. A query without outer joins takes its anti joins as
    /// those of NOT EXISTS, and gets its joint probes.
    #[test]
    fn a_joint_probe_stands_for_inner_and_semi_joins_and_anti_joins_of_not_exists() {
        assert!(joins_inner(
            r#"[{"Plan": {"Node Type": "Seq Scan"}}]"#,
            0,
            false
        ));
        let inner = r#"{"Join Type": "Inner", "Plans": [{"Join Type": "Semi"}, {"Join Type": "Right Semi"}]}"#;
        assert!(joins_inner(inner, 2, false));
        for outer in ["Left", "Right", "Full", "Anti", "Right Anti"] {
            let plan =
                format!(r#"{{"Join Type": "Inner", "Plans": [{{"Join Type": "{outer}"}}]}}"#);
            assert!(!joins_inner(&plan, 1, false), "{plan}");
            let anti = outer.contains("Anti");
            assert_eq!(joins_inner(&plan, 1, true), anti, "{plan}");
        }
        // A SELECT the planner proved empty keeps none of its joins.
        let empty = r#"[{"Plan": {"Node Type": "Result", "One-Time Filter": "false"}}]"#;
        assert!(!joins_inner(empty, 2, true));
    }

    fn error(code: &str) -> Outcome {
        Outcome::Error {
            code: code.into(),
            message: "m".into(),
        }
    }

    #[test]
    fn what_ran_is_each_node_of_tessera_and_the_ways_it_ran() {
        let plan = r#"[{"Plan": {"Custom Plan Provider": "TessAgg", "Actual Loops": 1, "Count Floor": 3,
            "Plans": [{"Node Type": "Gather", "Workers Launched": 2, "Actual Loops": 1, "Plans": [
                {"Custom Plan Provider": "TessHashJoin", "Disk Usage": 64, "Actual Loops": 3,
                 "Plans": [{"Node Type": "Nested Loop", "Actual Loops": 3, "Plans": [
                     {"Custom Plan Provider": "TessHeapScan", "Actual Loops": 30}]}]}]},
            {"Custom Plan Provider": "TessSort", "Actual Loops": 4},
            {"Node Type": "Nested Loop", "Actual Loops": 0, "Plans": [
                {"Custom Plan Provider": "TessAppend", "Actual Loops": 0}]},
            {"Custom Plan Provider": "TessLimit", "Actual Loops": 0}]}}]"#;
        assert_eq!(
            ran(plan),
            [
                "TessAgg",
                "TessAgg past a floor",
                "TessHashJoin",
                "TessHashJoin spilled",
                "TessHashJoin in workers",
                "TessHeapScan",
                "TessHeapScan in workers",
                "TessHeapScan rescanned",
                "TessSort",
                "TessSort rescanned",
            ]
        );
        // Below a send that never ran, a gather that launched no worker ran
        // the plan itself.
        let plan = r#"[{"Plan": {"Custom Plan Provider": "TessGather", "Workers Launched": 0,
            "Actual Loops": 1, "Plans": [{"Custom Plan Provider": "TessSend", "Actual Loops": 0,
                "Plans": [{"Custom Plan Provider": "TessFilter", "Actual Loops": 1}]}]}}]"#;
        assert_eq!(ran(plan), ["TessGather", "TessFilter"]);
        // A node that never ran counts for nothing, nor does the plan alone.
        let plan = r#"[{"Plan": {"Node Type": "Gather", "Workers Planned": 2,
            "Plans": [{"Custom Plan Provider": "TessAgg"}]}}]"#;
        assert!(ran(plan).is_empty());
        assert!(ran("not a plan").is_empty());
    }

    #[test]
    fn a_finding_over_the_twin_stands_only_for_one_over_the_twin() {
        let verdict = |twin| Verdict {
            on: rows("{1}"),
            off: rows("{2}"),
            relaxed: None,
            twin,
            partitions: None,
        };
        assert!(same_finding(&verdict(true), &verdict(true)));
        assert!(!same_finding(&verdict(true), &verdict(false)));
        assert!(!same_finding(&verdict(false), &verdict(true)));
        let agree = Verdict {
            off: rows("{1}"),
            ..verdict(true)
        };
        assert!(!same_finding(&agree, &agree));
    }

    #[test]
    fn the_twin_takes_the_place_of_the_table_of_strings() {
        let sql = "SELECT t0.t AS c0 FROM words AS t0 JOIN fact AS t1 ON t1.t = t0.t \
                   WHERE (EXISTS (SELECT 1 FROM words AS t2 WHERE t2.id = t0.a))";
        assert!(reads_twinned(sql));
        assert_eq!(
            twinned(sql),
            "SELECT t0.t AS c0 FROM words_pq AS t0 JOIN fact AS t1 ON t1.t = t0.t \
             WHERE (EXISTS (SELECT 1 FROM words_pq AS t2 WHERE t2.id = t0.a))"
        );
        assert!(!reads_twinned("SELECT t0.a AS c0 FROM fact AS t0"));
    }

    #[test]
    fn findings_are_disagreements_and_crashes() {
        let verdict = |on, off| Verdict {
            on,
            off,
            relaxed: None,
            twin: false,
            partitions: None,
        };
        assert!(!verdict(rows("{1}"), rows("{1}")).is_finding());
        assert!(verdict(rows("{1}"), rows("{2}")).is_finding());
        assert!(!verdict(error("22012"), error("22012")).is_finding());
        assert!(!verdict(error("22012"), error("22003")).is_finding());
        assert!(verdict(error("XX000"), error("22003")).is_finding());
        assert_eq!(
            verdict(error("22012"), error("22003")).kind(),
            "both failed"
        );
        assert!(verdict(rows("{1}"), error("22012")).is_finding());
        assert!(!verdict(Outcome::Timeout, Outcome::Timeout).is_finding());
        assert!(verdict(Outcome::Timeout, rows("{1}")).is_finding());
        assert!(verdict(Outcome::Timeout, error("22012")).is_finding());
        // The core without Tessera, the oracle, gave no answer.
        assert!(!verdict(rows("{1}"), Outcome::Timeout).is_finding());
        assert!(!verdict(error("22012"), Outcome::Timeout).is_finding());
        assert_eq!(
            verdict(rows("{1}"), Outcome::Timeout).kind(),
            "timeout without Tessera only"
        );
        for code in ["22012", "53200"] {
            assert_eq!(
                verdict(error(code), Outcome::Timeout).kind(),
                "timeout without Tessera only"
            );
        }
        assert_eq!(
            verdict(Outcome::Timeout, error("22012")).kind(),
            "timeout with Tessera only"
        );
        assert_eq!(
            verdict(error("XX000"), Outcome::Timeout).kind(),
            "internal error"
        );
        assert_eq!(
            verdict(Outcome::Lost("x".into()), Outcome::Timeout).kind(),
            "crash"
        );
        assert_eq!(
            verdict(Outcome::Timeout, Outcome::Timeout).kind(),
            "both timed out"
        );
        assert!(verdict(Outcome::Lost("x".into()), rows("{1}")).is_finding());
        assert_eq!(
            verdict(Outcome::Lost("x".into()), rows("{1}")).kind(),
            "crash"
        );
        assert_eq!(verdict(error("22012"), error("22012")).kind(), "same error");
        assert_eq!(
            verdict(Outcome::Timeout, rows("{1}")).kind(),
            "timeout with Tessera only"
        );
        assert_eq!(
            verdict(rows("{1}"), error("XX000")).kind(),
            "internal error"
        );
    }

    /// The finding of seed 20261209: both modes ran near the limit; the
    /// core raised its overflow before it, and Tessera, which raises the
    /// same, ran out of time first.
    #[test]
    fn rows_or_a_data_exception_after_half_the_limit_beside_a_timeout_timed_out_too() {
        let half = STATEMENT_TIMEOUT / 2;
        let late = (rows("{1}"), half + Duration::from_millis(1));
        let early = (rows("{1}"), half);
        let out = (Outcome::Timeout, STATEMENT_TIMEOUT);
        let both = (Outcome::Timeout, Outcome::Timeout);
        assert_eq!(near_limit(&late, &out, STATEMENT_TIMEOUT), both);
        assert_eq!(near_limit(&out, &late, STATEMENT_TIMEOUT), both);
        assert_eq!(
            near_limit(&early, &out, STATEMENT_TIMEOUT),
            (rows("{1}"), Outcome::Timeout)
        );
        assert_eq!(
            near_limit(&out, &early, STATEMENT_TIMEOUT),
            (Outcome::Timeout, rows("{1}"))
        );
        // Without a timeout the times decide nothing.
        let slow = (rows("{2}"), STATEMENT_TIMEOUT);
        assert_eq!(
            near_limit(&late, &slow, STATEMENT_TIMEOUT),
            (rows("{1}"), rows("{2}"))
        );
        let overflow = (error("22003"), half + Duration::from_millis(1));
        assert_eq!(near_limit(&out, &overflow, STATEMENT_TIMEOUT), both);
        let early = (error("22003"), half);
        assert_eq!(
            near_limit(&out, &early, STATEMENT_TIMEOUT),
            (Outcome::Timeout, error("22003"))
        );
        // Half of a longer limit is later.
        let longer = Duration::from_secs(30);
        let out_later = (Outcome::Timeout, longer);
        assert_eq!(
            near_limit(&late, &out_later, longer),
            (rows("{1}"), Outcome::Timeout)
        );
        // A crash or another error near the limit stays a finding.
        for outcome in [Outcome::Lost("x".into()), error("XX000"), error("53200")] {
            let late = (outcome.clone(), STATEMENT_TIMEOUT);
            assert_eq!(
                near_limit(&late, &out, STATEMENT_TIMEOUT),
                (outcome, Outcome::Timeout)
            );
        }
    }

    #[test]
    fn a_data_exception_in_one_mode_is_the_datas_when_the_relaxed_query_raises_one() {
        let verdict = |on, off, relaxed| Verdict {
            on,
            off,
            relaxed,
            twin: false,
            partitions: None,
        };
        let skipped = verdict(error("22012"), rows("{1}"), Some(error("22003")));
        assert!(!skipped.is_finding());
        assert_eq!(skipped.kind(), "error of a row one plan skips");
        assert!(skipped.describe().ends_with("relaxed, off: ERROR 22003: m"));
        let own = verdict(error("22003"), rows("{1}"), Some(rows("{1,2}")));
        assert_eq!(own.class(), Some("error with Tessera only"));
        let missed = verdict(rows("{1}"), error("22003"), Some(rows("{1}")));
        assert_eq!(missed.class(), Some("error without Tessera only"));
        assert!(skipped.describe().contains("on: ERROR 22012"));
        assert!(!verdict(rows("{1}"), error("22003"), Some(error("22003"))).is_finding());
        // Not a data exception: no relaxed run decides it.
        assert!(verdict(error("42883"), rows("{1}"), Some(error("22003"))).is_finding());
        assert!(verdict(error("22012"), rows("{1}"), Some(Outcome::Timeout)).is_finding());
    }

    #[test]
    fn errors_of_two_classes_agree_when_the_core_raises_the_class_of_tesseras() {
        let verdict = |on, off, relaxed| Verdict {
            on,
            off,
            relaxed,
            twin: false,
            partitions: None,
        };
        // Of one class the order of the rows decides, as before.
        let same = verdict(error("22012"), error("22003"), None);
        assert!(same.classes_apart().is_none());
        assert_eq!(same.kind(), "both failed");
        // A NaN cast to an integer before an overflow, by the data.
        let data = verdict(error("0A000"), error("22003"), Some(error("0A000")));
        assert_eq!(data.classes_apart().as_deref(), Some("0A"));
        assert!(!data.is_finding());
        assert_eq!(data.kind(), "errors of two classes, both the data's");
        assert!(data.describe().ends_with("relaxed, off: ERROR 0A000: m"));
        // An error the core never raises on the data is Tessera's own.
        for relaxed in [None, Some(error("22003")), Some(rows("{1}"))] {
            let own = verdict(error("53200"), error("22003"), relaxed);
            assert_eq!(own.class(), Some("error of another class with Tessera"));
        }
        // A data exception with Tessera where the core raises another class.
        let other = verdict(error("22003"), error("0A000"), Some(error("0A000")));
        assert_eq!(other.class(), Some("error of another class with Tessera"));
        // An internal error stays one, whatever the classes.
        assert!(
            verdict(error("XX000"), error("22003"), None)
                .classes_apart()
                .is_none()
        );
        assert_eq!(
            verdict(error("22003"), error("XX000"), None).class(),
            Some("internal error")
        );
    }

    #[test]
    fn the_split_rows_are_held_to_the_rows_of_both_modes() {
        let verdict = |partitions| Verdict {
            on: rows("{1,2}"),
            off: rows("{1,2}"),
            relaxed: None,
            twin: false,
            partitions,
        };
        assert!(!verdict(None).is_finding());
        assert!(!verdict(Some(rows("{1,2}"))).is_finding());
        let lost = verdict(Some(rows("{1}")));
        assert_eq!(lost.class(), Some("rows of the partitions differ"));
        assert!(lost.in_partitions());
        assert!(lost.describe().ends_with("partitions, on: rows {1}"));
        assert_eq!(
            verdict(Some(rows("{1,1,2}"))).class(),
            Some("rows of the partitions differ")
        );
        // The condition runs over rows the query never evaluated it for.
        for decides_nothing in [error("22012"), error("0A000"), Outcome::Timeout] {
            assert!(!verdict(Some(decides_nothing)).is_finding());
        }
        assert_eq!(
            verdict(Some(error("XX000"))).class(),
            Some("internal error in the partitions")
        );
        assert_eq!(
            verdict(Some(Outcome::Lost("x".into()))).class(),
            Some("crash in the partitions")
        );
        // The modes' own finding comes first.
        let differ = Verdict {
            off: rows("{1}"),
            ..verdict(Some(rows("{1}")))
        };
        assert_eq!(differ.class(), Some("rows differ"));
        assert!(!differ.in_partitions());
    }
}

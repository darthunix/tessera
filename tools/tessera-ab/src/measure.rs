//! An A/B of two revisions on bench/pg families: each built in release
//! from its snapshot, installed in turn into the PostgreSQL build
//! `PG_CONFIG` names, and measured by `bench/pg/run.sh measure` of the
//! checkout the tool runs from, base and candidate alternating.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs::{self, File};
use std::num::{NonZeroU64, NonZeroUsize};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail, ensure};
use tessera_pgtool::snapshot::{Snapshot, digest, text};
use tessera_pgtool::{Pg, install_tessera_with, run_until};

use crate::stats::{self, Verdict};

/// What to compare and how.
#[derive(clap::Args, Debug)]
pub struct Options {
    /// The base revision: a Git revision.
    #[arg(long, value_name = "REF")]
    pub base: String,
    /// The candidate revision: a Git revision or WORKTREE, the files as
    /// they are.
    #[arg(long, value_name = "REF", default_value = "WORKTREE")]
    pub candidate: String,
    /// A family of bench/pg (anyagg, join, sort, ...); several are measured
    /// one after the other.
    #[arg(long, value_name = "FAMILY", required = true)]
    pub family: Vec<String>,
    /// A regular expression of the case names to time (run.sh's CASES).
    #[arg(long, value_name = "REGEX")]
    pub cases: Option<String>,
    /// The runs of each case in each mode (run.sh's REPETITIONS); the
    /// family's own by default.
    #[arg(long, value_name = "N")]
    pub repetitions: Option<NonZeroUsize>,
    /// Parallel workers for both modes (run.sh's workers).
    #[arg(long, value_name = "N", default_value = "0")]
    pub workers: usize,
    /// Runs of each side per family, alternating base and candidate: 2 by
    /// default, 1 with --counters.
    #[arg(long, value_name = "N")]
    pub rounds: Option<NonZeroUsize>,
    /// COPT for both builds, such as -falign-functions=64: does a change
    /// in time go with the code's place?
    #[arg(long, value_name = "FLAGS")]
    pub copt: Option<String>,
    /// The move, in percent, a case must make by its minimum and by its
    /// median beyond the control's to be flagged: 2 by default, 1 with
    /// --counters.
    #[arg(long, value_name = "PERCENT")]
    pub threshold: Option<f64>,
    /// Compare the instructions pg_pmu counts in each case instead of its
    /// time (run.sh's METRIC=instructions): pg_pmu must be installed in
    /// the PostgreSQL build.
    #[arg(long)]
    pub counters: bool,
    /// With --counters, compare the cycles pg_pmu counts in each case
    /// instead of its instructions (run.sh's METRIC=cycles): unlike
    /// instructions they move with memory and the machine, as a time does.
    #[arg(long, requires = "counters")]
    pub cycles: bool,
    /// Seconds for the run's steps, its builds included: the tool checks
    /// the deadline before each step and between its phases, and stops the
    /// step under way, a make or a run.sh, with every process it started,
    /// its psql among them; the run then fails. The server's restart
    /// before each run and the work between steps are outside it (README).
    #[arg(long, value_name = "SECONDS")]
    pub deadline: Option<NonZeroU64>,
}

impl Options {
    /// The rounds a side: counts repeat, so one round is enough for them.
    #[must_use]
    pub fn rounds(&self) -> NonZeroUsize {
        self.rounds.unwrap_or(if self.counters {
            NonZeroUsize::MIN
        } else {
            NonZeroUsize::MIN.saturating_add(1)
        })
    }

    /// The threshold in percent: a count moves less than a time.
    #[must_use]
    pub fn threshold(&self) -> f64 {
        self.threshold
            .unwrap_or(if self.counters { 1. } else { 2. })
    }

    /// What pg_pmu counts with --counters (run.sh's METRIC), or None for
    /// times.
    #[must_use]
    pub fn metric(&self) -> Option<&'static str> {
        self.counters.then_some(if self.cycles {
            "cycles"
        } else {
            "instructions"
        })
    }
}

/// Fail when the deadline, if any, has passed.
fn within(deadline: Option<Instant>, what: &str) -> Result<()> {
    if let Some(deadline) = deadline {
        ensure!(Instant::now() < deadline, "the deadline passed {what}");
    }
    Ok(())
}

/// The installed libraries a run must have taken from the side's build.
const LIBRARIES: [(&str, &str); 3] = [
    ("bridge", "tessera"),
    ("nodes", "tessera_nodes"),
    ("kernels", "tessera_kernels"),
];

pub fn run(repo: &Path, options: &Options) -> Result<u8> {
    ensure!(
        options.threshold() > 0. && options.threshold() < 100.,
        "--threshold is a percent between 0 and 100"
    );
    let deadline = options
        .deadline
        .map(|seconds| Instant::now() + Duration::from_secs(seconds.get()));
    let pg = Pg::discover()?;
    within(deadline, "while PostgreSQL's build was read")?;
    let runs = repo.join("target/bench-runs");
    ensure!(
        runs.join("pgdata-bench/PG_VERSION").is_file(),
        "no bench cluster in {}: create it with `bench/pg/run.sh setup` (same PG_CONFIG) first",
        runs.display()
    );
    for family in &options.family {
        ensure!(
            repo.join("bench/pg")
                .join(format!("{family}.sql"))
                .is_file(),
            "bench/pg has no family {family}"
        );
    }
    let root = tempfile::Builder::new()
        .prefix("ab-")
        .tempdir_in(&runs)?
        .keep();
    println!("Artifacts: {}", root.display());
    let variables = make_variables(
        options.copt.as_deref(),
        std::env::var("PG_SYSROOT").ok().as_deref(),
    );
    let builds = runs.join("ab-builds");
    let base = cached(
        Snapshot::capture(repo, &options.base, root.join("base"))?,
        &builds,
        &variables,
    )?;
    let candidate = if options.base == options.candidate {
        base.duplicate(root.join("candidate"))?
    } else {
        cached(
            Snapshot::capture(repo, &options.candidate, root.join("candidate"))?,
            &builds,
            &variables,
        )?
    };
    for (side, snapshot) in [("base", &base), ("candidate", &candidate)] {
        println!(
            "{side}: {} in {}",
            snapshot.revision,
            snapshot.directory.display()
        );
    }
    within(deadline, "while the sides were taken")?;
    let sides = [("base", &base), ("candidate", &candidate)];
    let mut measured: BTreeMap<&str, [Vec<PathBuf>; 2]> = BTreeMap::new();
    for family in &options.family {
        for round in 1..=options.rounds().get() {
            for (index, (side, snapshot)) in sides.iter().enumerate() {
                println!("{family}: {side}, round {round} of {}", options.rounds());
                install_tessera_with(
                    &snapshot.directory,
                    &pg,
                    &root.join(format!("install-{side}.log")),
                    &variables,
                    deadline,
                )?;
                let log = root.join(format!("measure-{family}-{side}-{round}"));
                let directory = measure(repo, &pg, family, options, &log, deadline)?;
                check_installed(&directory, &snapshot.directory)?;
                fs::write(
                    directory.join("build.txt"),
                    format!("{side} {}\n", snapshot.revision),
                )?;
                println!("  {}", directory.display());
                measured.entry(family).or_default()[index].push(directory);
            }
        }
    }
    within(deadline, "before the report")?;
    let report = report(&pg, &base, &candidate, options, &measured)?;
    fs::write(root.join("report.md"), &report.text)?;
    within(deadline, "while the report was written")?;
    println!("\n{}", report.text);
    println!(
        "The candidate stays installed. Report: {}",
        root.join("report.md").display()
    );
    Ok(u8::from(report.flagged))
}

/// The variables of both sides' make, on its command line: COPT, and
/// PG_SYSROOT where the environment names one, since the SDK a build of
/// PostgreSQL recorded in its Makefile.global may be gone after an update
/// of Xcode, and a variable of that file overrides one of the environment.
fn make_variables(copt: Option<&str>, sysroot: Option<&str>) -> Vec<String> {
    let copt = copt.map(|copt| format!("COPT={copt}"));
    let sysroot = sysroot
        .filter(|sysroot| !sysroot.is_empty())
        .map(|sysroot| format!("PG_SYSROOT={sysroot}"));
    copt.into_iter().chain(sysroot).collect()
}

/// A snapshot's build, kept between runs under `builds`, by its sources'
/// hash and its make variables: a later run of the same sources with the
/// same COPT and PG_SYSROOT takes the directory already built, and make
/// only installs. The variables are part of the key, since make does not
/// rebuild objects for flags that changed.
fn cached(snapshot: Snapshot, builds: &Path, variables: &[String]) -> Result<Snapshot> {
    let flags = digest(variables.join("\n").as_bytes());
    let key = format!(
        "{}-{}",
        snapshot
            .source_sha256
            .get(..16)
            .unwrap_or(&snapshot.source_sha256),
        flags.get(..8).unwrap_or(&flags)
    );
    let directory = builds.join(key);
    let archive = snapshot.directory.with_extension("tar");
    if archive.is_file() {
        fs::remove_file(&archive)?;
    }
    if directory.is_dir() {
        fs::remove_dir_all(&snapshot.directory)?;
    } else {
        fs::create_dir_all(builds)?;
        fs::rename(&snapshot.directory, &directory)
            .with_context(|| format!("cannot keep the build in {}", directory.display()))?;
    }
    Ok(Snapshot {
        directory,
        ..snapshot
    })
}

/// A call of run.sh with the variables the options set, and only those:
/// one the tool's own environment holds, such as an exported METRIC,
/// would change what is measured behind the report's back.
fn run_sh(repo: &Path, pg: &Pg, options: &Options) -> Command {
    let mut command = Command::new(repo.join("bench/pg/run.sh"));
    command.current_dir(repo).env("PG_CONFIG", &pg.pg_config);
    // ATTACH would point run.sh at another server than the one it builds.
    for (name, value) in [
        ("CASES", options.cases.clone()),
        ("REPETITIONS", options.repetitions.map(|n| n.to_string())),
        ("METRIC", options.metric().map(str::to_owned)),
        ("ATTACH", None),
    ] {
        match value {
            Some(value) => command.env(name, value),
            None => command.env_remove(name),
        };
    }
    command
}

/// One run of a family: run.sh's results directory. Its output goes to
/// `log` with the extensions `out` and `err`.
fn measure(
    repo: &Path,
    pg: &Pg,
    family: &str,
    options: &Options,
    log: &Path,
    deadline: Option<Instant>,
) -> Result<PathBuf> {
    let mut command = run_sh(repo, pg, options);
    command.args(["measure", family, &options.workers.to_string()]);
    let (out, err) = (log.with_extension("out"), log.with_extension("err"));
    // The server restarts outside the deadline, so that a deadline never
    // stops it halfway, stopped; a restart starts only within it, and
    // pg_ctl waits half a minute at most for the stop and for the start.
    within(deadline, "before the server's restart")?;
    let restart = run_sh(repo, pg, options)
        .arg("restart")
        .stdout(File::create(log.with_extension("restart"))?)
        .stderr(File::create(log.with_extension("restart-err"))?)
        .status()
        .context("cannot start bench/pg/run.sh restart")?;
    ensure!(restart.success(), "bench/pg/run.sh restart failed");
    command
        .env("BENCH_RESTARTED", "1")
        .stdout(File::create(&out)?)
        .stderr(File::create(&err)?);
    let status = run_until(&mut command, deadline).context("bench/pg/run.sh measure")?;
    let stdout = fs::read_to_string(&out).unwrap_or_default();
    let directory = stdout
        .lines()
        .rev()
        .find_map(|line| line.strip_prefix("results: "))
        .map(PathBuf::from);
    match directory {
        Some(directory) if status.success() && directory.join("timings.csv").is_file() => {
            Ok(directory)
        }
        _ => bail!(
            "bench/pg/run.sh measure {family} failed:\n{}\n{}",
            stdout.lines().rev().take(10).collect::<Vec<_>>().join("\n"),
            fs::read_to_string(&err).unwrap_or_default()
        ),
    }
}

/// The run measured the side's own libraries: run.sh lists the installed
/// ones' SHA-256 in source.txt, which must be those the side built.
fn check_installed(run: &Path, build: &Path) -> Result<()> {
    let source = fs::read_to_string(run.join("source.txt"))?;
    for (directory, library) in LIBRARIES {
        let file = format!("{library}{}", Pg::dlsuffix());
        let built = digest(&fs::read(build.join(directory).join(&file))?);
        let installed = source
            .lines()
            .filter_map(|line| line.split_once("  "))
            .find(|(_, path)| path.ends_with(&format!("/{file}")))
            .map(|(hash, _)| hash)
            .with_context(|| format!("{} lists no {file}", run.join("source.txt").display()))?;
        ensure!(
            installed == built,
            "{} measured another {file} than the side built",
            run.display()
        );
    }
    Ok(())
}

struct Report {
    text: String,
    /// A case is slower, writes more to disk, or ran another plan.
    flagged: bool,
}

fn report(
    pg: &Pg,
    base: &Snapshot,
    candidate: &Snapshot,
    options: &Options,
    measured: &BTreeMap<&str, [Vec<PathBuf>; 2]>,
) -> Result<Report> {
    let mut text = String::new();
    let threshold = options.threshold() / 100.;
    let power = if cfg!(target_os = "macos") {
        let batt = tessera_pgtool::snapshot::output(Command::new("pmset").args(["-g", "batt"]))
            .map(|out| {
                String::from_utf8_lossy(&out)
                    .lines()
                    .next()
                    .unwrap_or("")
                    .to_owned()
            })
            .unwrap_or_default();
        format!("; {}", batt.trim())
    } else {
        String::new()
    };
    writeln!(
        text,
        "# A/B: {} against {}\n",
        candidate.revision, base.revision
    )?;
    writeln!(
        text,
        "PostgreSQL {} ({}); {}; {} round(s) a side, base and candidate alternating; \
         cases {}; repetitions {}; workers {}; COPT {}{power}.\n",
        pg.major(),
        pg.pg_config.display(),
        match options.metric() {
            Some("cycles") => "cycles counted by pg_pmu",
            Some(_) => "instructions counted by pg_pmu",
            None => "times",
        },
        options.rounds(),
        options.cases.as_deref().unwrap_or("all"),
        options.repetitions.map_or_else(
            || if options.counters {
                "3"
            } else {
                "the family's"
            }
            .to_owned(),
            |n| n.to_string()
        ),
        options.workers,
        options.copt.as_deref().unwrap_or("none"),
    )?;
    let what = match options.metric() {
        Some("cycles") => "count of cycles",
        Some(_) => "count of instructions",
        None => "time",
    };
    writeln!(
        text,
        "Each ratio is the candidate's {what} over the base's; below 1 is less. `min` \
         compares the least {what} of any run, `median` the mean of the runs' medians, \
         `control` the medians of mode off, without Tessera, which move with the machine, \
         not with the change. A case is flagged when it moves past {}% by its minimum \
         and by its median beyond the control.\n",
        options.threshold()
    )?;
    if options.counters {
        writeln!(
            text,
            "`disk` compares the kB the plan's nodes report written to disk (Disk Usage, \
             which the core's sort and hash join do not print), where either side wrote \
             any, and is flagged past the same threshold where every count of a side wrote \
             the same; with parallel workers it varies and is not judged. A case is counted \
             fairly only where all its counts on both sides ran one plan shape: EXPLAIN \
             ANALYZE counts the rows of a row-wise node one by one and of a batch node batch \
             by batch. A case whose plans differ has no ratio and is marked `plan differs`, \
             and one whose control's plans differ has no control.\n"
        )?;
    }
    let unit = match options.metric() {
        Some("cycles") => stats::Unit::Cycles,
        Some(_) => stats::Unit::Instructions,
        None => stats::Unit::Milliseconds,
    };
    let (mut slower, mut replanned, mut more_disk) = (false, false, false);
    for (family, [base_runs, candidate_runs]) in measured {
        let read = |runs: &[PathBuf]| -> Result<Vec<stats::Run>> {
            runs.iter()
                .map(|run| stats::parse(&fs::read_to_string(run.join("timings.csv"))?))
                .collect()
        };
        let (base, candidate) = (read(base_runs)?, read(candidate_runs)?);
        let rows = stats::compare(&base, &candidate, threshold);
        slower |= rows.iter().any(|row| row.verdict == Verdict::Slower);
        replanned |= rows
            .iter()
            .any(|row| matches!(row.verdict, Verdict::Replanned { .. }));
        more_disk |= rows
            .iter()
            .any(|row| row.disk.is_some_and(|disk| disk.verdict == Verdict::Slower));
        writeln!(text, "## {family}\n\n{}", stats::table(&rows, unit))?;
        let dropped: usize = base.iter().chain(&candidate).map(|run| run.dropped).sum();
        if dropped > 0 {
            writeln!(
                text,
                "{dropped} reading(s) left out, not above zero: the wall clock the family \
                 reads stepped back during them.\n"
            )?;
        }
        let names = |runs: &[PathBuf]| {
            runs.iter()
                .filter_map(|run| run.file_name()?.to_str().map(str::to_owned))
                .collect::<Vec<_>>()
                .join(", ")
        };
        writeln!(
            text,
            "Runs: base {}; candidate {}.\n",
            names(base_runs),
            names(candidate_runs)
        )?;
    }
    if slower {
        let hint = if options.cycles {
            "Cycles move with memory, the processor's state and the code's place, as a \
             time does: count the instructions of the case too (--counters without \
             --cycles), and where they did not move, compare the machine code's places \
             (tessera-bench --disasm --module nodes --function NAME)."
        } else if options.counters {
            "A count does not move with the code's place: a flagged case runs more \
             instructions. Compare the machine code of the functions it runs \
             (tessera-bench --disasm --module nodes --function NAME); a change that trades \
             instructions for memory is judged by time."
        } else if options.copt.is_some() {
            "Both sides were built with the same COPT: if it aligns the functions \
             (-falign-functions=64), a flagged case is the change rather than the code's \
             place; look at the machine code of the functions it runs."
        } else if options.repetitions.is_some_and(|n| n.get() >= 101) {
            "If a flagged case is not the change, it may be the code's place: measure it again \
             with --copt=-falign-functions=64, and look where its functions lie with \
             tessera-bench --disasm --module nodes --function NAME."
        } else {
            "Measure a flagged case again alone and longer (--cases, --repetitions 101); if it \
             stays, --copt=-falign-functions=64 tells whether it is the code's place."
        };
        writeln!(text, "{hint}\n")?;
    }
    if more_disk {
        writeln!(
            text,
            "A case flagged `more disk` spills more in the candidate: each run's timings.csv \
             has the disk of every count, and plans.txt the Disk Usage and the spilled \
             chunks of each node.\n"
        )?;
    }
    if replanned {
        writeln!(
            text,
            "A case marked `plan differs` ran another plan in the candidate, or more than one, \
             so its count compares other nodes, not the change: the column plan of each \
             run's timings.csv has the shape of every count. Time it (the same command \
             without --counters, --cases for the case).\n"
        )?;
    }
    Ok(Report {
        text,
        flagged: slower || more_disk || replanned,
    })
}

/// The repository the tool runs in.
pub fn repository() -> Result<PathBuf> {
    Ok(PathBuf::from(text(
        Command::new("git").args(["rev-parse", "--show-toplevel"]),
    )?))
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt as _;

    use clap::Parser;

    use super::*;

    /// The tests that write a script or start a process run one at a time.
    /// A child forked while a script is open for writing holds it until its
    /// own exec, and the script's exec then fails with ETXTBSY: a restart
    /// that never ran, now and then, on Linux.
    static PROCESSES: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn processes() -> std::sync::MutexGuard<'static, ()> {
        PROCESSES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    #[derive(Parser)]
    struct Cli {
        #[command(flatten)]
        options: Options,
    }

    /// An executable script at `path`.
    fn script(path: &Path, text: &str) -> Result<()> {
        fs::create_dir_all(path.parent().context("a script's directory")?)?;
        fs::write(path, text)?;
        fs::set_permissions(path, fs::Permissions::from_mode(0o755))?;
        Ok(())
    }

    fn pg() -> Pg {
        Pg {
            pg_config: "/pg/bin/pg_config".into(),
            bindir: "/pg/bin".into(),
            pkglibdir: "/pg/lib".into(),
            sharedir: "/pg/share".into(),
            version: "PostgreSQL 20devel".into(),
        }
    }

    /// A repository whose run.sh notes each of its calls once done, and
    /// whether the caller says it restarted the server; a restart takes
    /// `restart` seconds. The file of the calls.
    fn repository(restart: &str) -> Result<(tempfile::TempDir, PathBuf)> {
        let repo = tempfile::tempdir()?;
        let run = repo.path().join("bench/pg/run.sh");
        script(
            &run,
            &format!(
                "#!/bin/sh\n[ \"$1\" = restart ] && sleep {restart}\n\
                 echo \"$1${{BENCH_RESTARTED:+ restarted}}${{METRIC:+ $METRIC}}\" >> \"$0.calls\"\n"
            ),
        )?;
        Ok((repo, run.with_extension("sh.calls")))
    }

    #[test]
    fn make_gets_copt_and_the_environments_sysroot() {
        assert!(make_variables(None, None).is_empty());
        assert!(make_variables(None, Some("")).is_empty());
        assert_eq!(
            make_variables(Some("-O3"), Some("/sdk")),
            ["COPT=-O3", "PG_SYSROOT=/sdk"]
        );
        assert_eq!(make_variables(None, Some("/sdk")), ["PG_SYSROOT=/sdk"]);
    }

    #[test]
    fn the_server_restarts_only_within_the_deadline() -> Result<()> {
        let _processes = processes();
        let (repo, calls) = repository("0")?;
        let pg = pg();
        let options = Cli::try_parse_from(["ab", "--base", "HEAD", "--family", "win"])?.options;
        let log = repo.path().join("log");
        let past = Instant::now() - Duration::from_millis(1);
        assert!(measure(repo.path(), &pg, "win", &options, &log, Some(past)).is_err());
        assert!(!calls.exists(), "the server restarted past the deadline");
        // Within the deadline the restart runs, then the measurement, which
        // fails for want of results.
        let ahead = Instant::now() + Duration::from_secs(30);
        assert!(measure(repo.path(), &pg, "win", &options, &log, Some(ahead)).is_err());
        assert_eq!(fs::read_to_string(&calls)?, "restart\nmeasure restarted\n");
        Ok(())
    }

    #[test]
    fn counters_ask_run_sh_for_counts_in_one_round_at_one_percent() -> Result<()> {
        let _processes = processes();
        let times = Cli::try_parse_from(["ab", "--base", "HEAD", "--family", "win"])?.options;
        assert_eq!((times.rounds().get(), times.threshold()), (2, 2.));
        let counts =
            Cli::try_parse_from(["ab", "--base", "HEAD", "--family", "win", "--counters"])?.options;
        assert_eq!((counts.rounds().get(), counts.threshold()), (1, 1.));
        let given = Cli::try_parse_from([
            "ab",
            "--base",
            "HEAD",
            "--family",
            "win",
            "--counters",
            "--rounds",
            "3",
            "--threshold",
            "0.5",
        ])?
        .options;
        assert_eq!((given.rounds().get(), given.threshold()), (3, 0.5));
        // The restart and the measurement both count.
        let (repo, calls) = repository("0")?;
        let log = repo.path().join("log");
        let ahead = Instant::now() + Duration::from_secs(30);
        assert!(measure(repo.path(), &pg(), "win", &counts, &log, Some(ahead)).is_err());
        assert_eq!(
            fs::read_to_string(&calls)?,
            "restart instructions\nmeasure restarted instructions\n"
        );
        Ok(())
    }

    #[test]
    fn run_sh_gets_only_the_variables_the_options_set() -> Result<()> {
        let envs = |args: &[&str]| -> Result<Vec<(String, Option<String>)>> {
            let options = Cli::try_parse_from(
                ["ab", "--base", "HEAD", "--family", "win"]
                    .iter()
                    .chain(args),
            )?
            .options;
            let command = run_sh(Path::new("/repo"), &pg(), &options);
            Ok(command
                .get_envs()
                .filter(|(name, _)| *name != "PG_CONFIG")
                .map(|(name, value)| {
                    (
                        name.to_string_lossy().into_owned(),
                        value.map(|value| value.to_string_lossy().into_owned()),
                    )
                })
                .collect())
        };
        // Unset whatever the tool's environment holds.
        let none = [
            ("ATTACH", None),
            ("CASES", None),
            ("METRIC", None),
            ("REPETITIONS", None),
        ]
        .map(|(name, value): (&str, Option<String>)| (name.to_owned(), value));
        assert_eq!(envs(&[])?, none);
        assert_eq!(
            envs(&["--counters", "--cases", "^a$", "--repetitions", "5"])?,
            [
                ("ATTACH".to_owned(), None),
                ("CASES".to_owned(), Some("^a$".to_owned())),
                ("METRIC".to_owned(), Some("instructions".to_owned())),
                ("REPETITIONS".to_owned(), Some("5".to_owned())),
            ]
        );
        // Cycles in place of instructions, and only with counts.
        assert_eq!(
            envs(&["--counters", "--cycles"])?,
            [
                ("ATTACH".to_owned(), None),
                ("CASES".to_owned(), None),
                ("METRIC".to_owned(), Some("cycles".to_owned())),
                ("REPETITIONS".to_owned(), None),
            ]
        );
        assert!(envs(&["--cycles"]).is_err(), "--cycles without --counters");
        Ok(())
    }

    #[test]
    fn a_restart_for_counts_preloads_pg_pmu() -> Result<()> {
        let _processes = processes();
        let directory = tempfile::tempdir()?;
        let bin = directory.path();
        script(
            &bin.join("pg_config"),
            &format!("#!/bin/sh\necho '{}'\n", bin.display()),
        )?;
        script(
            &bin.join("pg_ctl"),
            "#!/bin/sh\necho \"$@\" > \"$0.args\"\n",
        )?;
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let restart = |metric: &str| {
            Command::new(repo.join("bench/pg/run.sh"))
                .arg("restart")
                .env("PG_CONFIG", bin.join("pg_config"))
                .env("METRIC", metric)
                .env_remove("ATTACH")
                .status()
        };
        assert!(
            !restart("instructions")?.success(),
            "a restart without pg_pmu installed"
        );
        fs::write(bin.join(format!("pg_pmu{}", Pg::dlsuffix())), "")?;
        for metric in ["instructions", "cycles"] {
            assert!(restart(metric)?.success(), "{metric}");
            let args = fs::read_to_string(bin.join("pg_ctl.args"))?;
            assert!(
                args.contains(
                    "-c shared_preload_libraries='tessera, tessera_nodes, tessera_kernels, pg_pmu'"
                ),
                "{metric}: {args}"
            );
        }
        assert!(
            !restart("branches")?.success(),
            "a metric run.sh does not count"
        );
        Ok(())
    }

    #[test]
    fn a_restart_the_deadline_passes_ends_and_nothing_follows() -> Result<()> {
        let _processes = processes();
        let (repo, calls) = repository("0.5")?;
        let pg = pg();
        let options = Cli::try_parse_from(["ab", "--base", "HEAD", "--family", "win"])?.options;
        let log = repo.path().join("log");
        let soon = Instant::now() + Duration::from_millis(100);
        assert!(measure(repo.path(), &pg, "win", &options, &log, Some(soon)).is_err());
        assert_eq!(fs::read_to_string(&calls)?, "restart\n");
        Ok(())
    }

    #[test]
    fn the_restart_of_run_sh_bounds_the_waits_of_pg_ctl() -> Result<()> {
        let _processes = processes();
        // The repository's run.sh, over a pg_config and a pg_ctl that note
        // their arguments.
        let directory = tempfile::tempdir()?;
        let bin = directory.path();
        script(
            &bin.join("pg_config"),
            &format!("#!/bin/sh\necho '{}'\n", bin.display()),
        )?;
        script(
            &bin.join("pg_ctl"),
            "#!/bin/sh\necho \"$@\" > \"$0.args\"\n",
        )?;
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let status = Command::new(repo.join("bench/pg/run.sh"))
            .env_remove("ATTACH")
            .arg("restart")
            .env("PG_CONFIG", bin.join("pg_config"))
            .env("PGCTLTIMEOUT", "600")
            .status()?;
        assert!(status.success());
        let args = fs::read_to_string(bin.join("pg_ctl.args"))?;
        assert!(args.contains(" -t 30 restart"), "{args}");
        Ok(())
    }
}

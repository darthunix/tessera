//! PostgreSQL's answers for the crate pg-regex.
//!
//! `cargo pg-regex-check corpus` starts a cluster of its own on the build
//! that `PG_CONFIG` names, in UTF-8 with the C locale, asks it about the
//! small worlds of patterns and strings and the list written by hand, and
//! writes its answers into `crates/pg-regex/tests/corpus/`, which the
//! crate's tests read with no server. Run it again when
//! `.github/postgres.env` moves. The worlds of case and the list without
//! regard to case are asked with the flag `i` under the collations `C`,
//! `pg_c_utf8` and `und-x-icu`, whose cases do not depend on the machine,
//! and their files hold the cases the crate's tests give the crate,
//! derived from the server by the quoted probe `regexp_like(d COLLATE x,
//! c, 'iq')` among their characters and those of ASCII but U+0000; a
//! character found with no case among them is given U+E000 of the
//! Private Use Area twice, which no string holds. The worlds of classes
//! and the list with classes are asked under `C`, `pg_c_utf8`,
//! `pg_unicode_fast` and `und-x-icu`, the worlds with the flag `i` and
//! without it; their files hold the classes the crate's tests give the
//! crate, derived from the server by the probe
//! `regexp_like(d COLLATE x, '[[:name:]]')` among their characters and
//! those of ASCII but U+0000, as ranges of code points that follow one
//! another among them. The worlds of refusals judge each pattern twice, by
//! the recognizer of the forms with no class given and with the classes of
//! the collation given, which the crate's tests compile by `Regex::new`
//! and by `Regex::with_options` with the classes of `C` from the world of
//! classes under `C`. The world of constraints, and the list written by
//! hand of every match, are asked under the database's collation, `C`, and
//! compiled by the crate's tests with the classes of `C`. Each file of a
//! world of classes stays under 1.5 MB,
//! which `cargo publish --dry-run -p pg-regex` shows among the package's
//! files.
//!
//! `cargo pg-regex-check compare` starts the same cluster and compares the
//! crate with it, with no file, over patterns and strings drawn past the
//! small worlds by a seed, each string searched for every match from a
//! drawn start too, and over patterns at the crate's limits; half the
//! patterns drawn, and the list written by hand without regard to case,
//! are compiled without regard to case by the cases derived as the
//! corpus derives them, among the characters compared. Half the patterns
//! drawn draw classes among their atoms and characters the classes tell
//! apart among those of their strings, and they and the list written by
//! hand with classes are compiled with the classes derived as the corpus
//! derives them, among the characters compared, under the run's
//! collation. The patterns drawn hold the anchors and the bounds of a
//! word as parts of their own, never quantified; a pattern with a bound,
//! drawn or of the list written by hand with its bounds, is compiled with
//! those classes and judged by their `alnum`: taken, a drawn one but for
//! a limit, and every string of ASCII compared where its characters of
//! ASCII are the letters and digits; an answer given up only for a
//! string with a character past ASCII where it holds more; and refused as
//! a form, for that reason, where its characters of ASCII differ. A
//! search of every match may also give a string up past its own budget,
//! but only after a match. Any other answer given up, a fixed pattern
//! refused, a drawn one refused as a form, or a pattern with a bound read
//! otherwise than its `alnum` asks, fails the run. The run's line counts
//! the patterns, fixed and drawn, and those refused, drawn ones for a
//! limit and those whose bounds their `alnum` refuses; among those taken,
//! those drawn with classes among their atoms, whether a class came among
//! them or not, and apart those that name a class of the collation, by an
//! escape or a name other than the four PostgreSQL fixes, the list with
//! classes among them, and those that read a bound; the strings compared,
//! those given up among them; and the answers given up past ASCII, apart
//! from the searches of every match given up past their own budget, the
//! replacements of every match among both. `--icu-locale` asks in a
//! database whose collation
//! is that locale's; `--libc-locale`
//! asks under a collation of libc made for that locale, as `tr_TR.UTF-8`,
//! whose data differ between machines, and skips the run where the
//! machine lacks the locale, but fails where `GITHUB_ACTIONS` is set, so
//! that CI always compares under it. Before its draws it checks the table
//! of `cases`: under ICU's root and `pg_unicode_fast` the row of `ᾳ` is
//! `ᾳ` and `ᾼ`, which only `initcap` brings among its candidates; under
//! the corpus's collations the table for the characters of the worlds of
//! case is the cases the corpus derives; and a collation of ICU but the
//! root is refused, the default of a database of ICU's `lt` among them.
//! Then it keeps the gate of the crate's classes of Unicode, its test
//! `the_classes_of_unicode`. It writes to `target/pg-regex-check/`, as
//! `classes` does, the classes of `C`, `pg_c_utf8`, `pg_unicode_fast`, of
//! `und-x-icu` where the server has ICU, and of the collation of libc it
//! is given, each file of the collation asked; under the first four, the
//! corpus's, those classes among the characters of the worlds of classes
//! must be the classes the corpus derives among them. It compiles the
//! test's patterns by the classes of each but `C`, with their groups and
//! as filters, but the class of words cut in seven, which no pattern
//! writes. Under `pg_c_utf8`, `pg_unicode_fast` and `und-x-icu`, against
//! the test's file of the collation in `crates/pg-regex/tests/data/`: a
//! pattern taken or refused otherwise than the test pins fails the run
//! where the server's classes are the file's; classes other than the
//! file's fail it where the server's version of Unicode is the file's,
//! the builtin provider's for its two and ICU's for `und-x-icu`; and
//! where the versions differ the run only reports the patterns taken or
//! refused otherwise than pinned. Under the collation of libc it only
//! reports those taken or refused otherwise than under the builtin
//! provider. Where it only reports and `GITHUB_ACTIONS` is set, it also
//! prints its line as a warning of CI, `::warning::`, a line a collation.
//!
//! `cargo pg-regex-check cases <file> --collation <name>` starts the same
//! cluster and writes to the file the lower and the upper case of the
//! characters of each `--pattern` and of ASCII but U+0000 under the
//! collation, for a count without regard to case with no server. As the
//! count's strings are not the server's, the table is complete: for each
//! character the quoted probe asks the character, those of its `lower`,
//! `upper` and `initcap` under the collation, and ASCII. It refuses every
//! collation of ICU but the root, `default` too where the database's is
//! such, whose tailored full mappings may leave the simple one out. `cargo pg-regex-check cases c.txt --collation C
//! --pattern '/(?:PHOTO|VIDEO)/'`.
//!
//! `cargo pg-regex-check classes <file> --collation <name>` starts the
//! same cluster and writes to the file the nine classes whose characters
//! PostgreSQL takes from the collation, `alnum`, `alpha`, `digit`,
//! `graph`, `lower`, `print`, `punct`, `space` and `upper`, each the
//! core's whole class by one query: the characters `regexp_replace` with
//! `g` keeps of a string of every scalar value but U+0000, by
//! `[^[:name:]]+` replaced by nothing, as ranges, ascending and apart. The
//! file opens with lines of comments, each after `#`, the last naming the
//! server's version and its versions of Unicode, which the classes
//! follow; then a line `collation` and the collation's name; then a line
//! for each range, a class's name and the first and the last character
//! of the range, as code points in hex. A class with no character is
//! refused, as the file would not tell it from a missing one. The crate's
//! test `the_classes_of_unicode` reads the files of `pg_c_utf8`,
//! `pg_unicode_fast` and `und-x-icu` in `crates/pg-regex/tests/data/`,
//! written on PostgreSQL master: `cargo pg-regex-check classes
//! crates/pg-regex/tests/data/classes-pg_c_utf8.txt --collation
//! pg_c_utf8`.
//!
//! `cargo pg-regex-check count <hits.parquet>` counts the cycles and
//! instructions of the crate's calls over values of a column of a Parquet
//! file, by the processor's counters, with no server, as
//! docs/measuring.md asks: on an idle machine on mains
//! power, after the maintainer's word, with no other program counting.
//! The counters need root on macOS: build the tool with `cargo build
//! --release -p pg-regex-check`, then run `sudo -n
//! target/release/pg-regex-check count <file>`. A run stops past five
//! minutes. `cargo run --release -p pg-regex-check --features steps --
//! count --steps <file>` gives the crate's own count of steps instead,
//! with no counters, of a filter's match alone too with `--filter`; a
//! build with that feature counts no cycles, as the count of steps would
//! slow its walks. Its steps of a replacement are those of one sizing and
//! one write, the bytes of the results counted in both: twice what runs
//! before the crate's budget of a call counted.
//!
//! `count --cases <file>`, beside each mode of `count`, compiles the
//! patterns without regard to case by `Regex::with_options` and the table
//! a run of `cases` wrote to the file, which is read before any count;
//! a pattern with a character the table lacks is refused.
//!
//! `count --classes <file>`, beside each mode of `count` and beside
//! `--cases`, compiles the patterns by `Regex::with_options` and the
//! classes of a collation that a run of `classes` wrote to the file,
//! which is read before any count; where the file's `alnum` holds
//! characters past ASCII, a pattern whose bounds of a word alone read it
//! is compiled with `alnum` over ASCII alone, by `Classes::with_ascii`, as
//! Tessera's step gives it; the count picks it by a try and the step by a
//! scan, which gives `alnum` whole to a pattern it over-reads, as
//! `\ya[:alnum:]`, so `--compile` reads a little less of the class there.
//! A file in any form but the one
//! `classes` writes, its nine classes in their order, each ascending and
//! apart, is refused, and so are `--cases` and `--classes` of two
//! collations. `cargo pg-regex-check classes k.txt --collation
//! pg_unicode_fast`, then `sudo -n target/release/pg-regex-check count
//! --lines --classes k.txt --pattern '\w+' u.txt`.
//!
//! `count --lines <file>` reads the strings from a file, one a line,
//! instead of a Parquet column. A line is its bytes up to `\n`, as they
//! are, with no unescaping; an empty line is skipped, as an empty value
//! is, and a line that holds a backslash is refused, as the text format
//! of `\copy ... TO` writes one only for a byte it escapes. The columns
//! of the family `regexp` of `bench/pg` hold no such byte, and psql
//! writes one to a file so: `\copy (SELECT u FROM bench_regexp) TO
//! 'u.txt'`. `count --filter` compiles the patterns as a filter does,
//! `~`, `!~` or `regexp_like`, without their groups, and counts the match
//! alone, with no replacement.
//!
//! Every count of calls is also split by the match. The strings are
//! first divided by the answer of `find_batch`; then the match alone is
//! counted over the batches of each part apart, the strings that match
//! and the others, each part's line a byte and a string of its own. The
//! line `bound` spreads the cycles of the part that matches over all
//! the strings: a bound from above of what a call that answers only
//! "matches" could save a string, since it saves nothing on a string
//! without a match. For the family's filters, `sudo -n
//! target/release/pg-regex-check count --lines --filter --pattern
//! '/(?:photo|video)/' u.txt`, a `--pattern` for each pattern.
//!
//! `count --every` counts every match of each string from a start
//! instead of the first, as `regexp_replace` with the flag `g` replaces
//! them: two passes of `Replacement::replace_every` over each string, one
//! that sizes its result and one that writes it into a buffer, named
//! `sizing` and `write` in place of `match` and `replacement`. `--start`
//! gives the start, a character from 1 as `regexp_replace`'s, 1 without
//! it. Without `--every`, `--start` counts the first match from it, as
//! `regexp_replace` with a start and without `g` replaces it: the calls
//! of `Regex::find_batch_from` and `Replacement::length` as Tessera makes
//! them, over the strings of a call in parts of 1, 1, 2, 4 and on, each
//! searched and then sized, and one `write`. Neither count is split by
//! the match, as a string's answer depends on its start.
//!
//! `count --budget <steps>` gives each call over a batch of 64 strings a
//! budget of the crate's steps, new for each call and for each of its
//! passes, the search and its write; without it the calls take no budget.
//! As Tessera does, a call that runs out is followed by one from the first
//! string it did not finish; a call of the first match over several
//! strings that finishes none is followed by one over its first string
//! alone, as its sizing comes after the batch's searches, but from a
//! start past the first character, where the first string is searched
//! and sized alone first; and a string that a whole budget does not
//! finish alone is given up, as one past its own budget is. Every count
//! says how many strings were given up and how many calls a batch took;
//! a count of steps adds the steps and words of the calls in all, which
//! the budget is charged. The budget is in the tool's unit, a step, where
//! the setting `tessera.regexp_call_budget` counts thousands of steps: its
//! default of 125 506 is `--budget 125506000`.
//!
//! `count --compile` counts instead the cycles and instructions of
//! compiling each pattern with the replacement as Tessera compiles them,
//! `Regex::with_options` with the groups and `Replacement::new`, or with
//! `--filter` the pattern alone without its groups, the medians of 21
//! compilings after one, with no file: the default set, with the pattern
//! of the family `regexp` of `bench/pg` whose forms take turns, or the
//! patterns of `--pattern`. Each says what compiling gives: the memory
//! the compiled pattern holds, by `Regex::memory_usage`, or the crate's
//! refusal, whose compiling is counted too. With `--classes`, each
//! pattern's lines come after those of the step's first try before it,
//! with no class given, which takes a pattern that names no class of the
//! collation and refuses at once one that does. Run it as the count of
//! calls, `sudo -n target/release/pg-regex-check count --compile`.
//!
//! `count --copy <bytes>` counts the cycles and instructions of zeroing a
//! buffer of that many bytes allocated anew, as Tessera zeroes the buffer
//! of a write, and of copying as many bytes into it, the medians of five
//! readings after one, with no file, and gives their times, which hold
//! the kernel's work on the new pages that the counters leave out: `sudo
//! -n target/release/pg-regex-check count --copy 1073741823`.

mod cases;
mod classes;
mod compare;
mod corpus;
mod count;
mod forms;
// The gate's pins, which the crate's test keeps.
#[path = "../../../crates/pg-regex/tests/support/gate.rs"]
mod gate;
mod hand;

use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use clap::{Parser, Subcommand};
use postgres::error::SqlState;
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
    /// Compare the crate with a running server, past the small worlds.
    Compare {
        /// The port of the tool's own server.
        #[arg(long, default_value_t = 5473)]
        port: u16,
        /// An ICU locale: the answers are asked in a database of its own
        /// whose collation is that locale's, not C.
        #[arg(long)]
        icu_locale: Option<String>,
        /// A locale of libc: the answers are asked under a collation of
        /// libc made for it, not C.
        #[arg(long, conflicts_with = "icu_locale")]
        libc_locale: Option<String>,
        #[command(flatten)]
        bounds: compare::Bounds,
    },
    /// Write the cases of the characters of patterns and of ASCII under
    /// a collation, for a count without regard to case.
    Cases {
        /// The file the table goes to.
        file: PathBuf,
        /// The collation, by its name: `C`, `POSIX`, `ucs_basic`, one of
        /// the builtin provider or of libc, or ICU's root `und-x-icu`.
        #[arg(long)]
        collation: String,
        /// A pattern whose characters the table holds, beside ASCII.
        #[arg(long = "pattern")]
        patterns: Vec<String>,
        /// The port of the tool's own server.
        #[arg(long, default_value_t = 5473)]
        port: u16,
    },
    /// Write the nine classes of a collation, each the core's whole class.
    Classes {
        /// The file the classes go to.
        file: PathBuf,
        /// The collation, by its name.
        #[arg(long)]
        collation: String,
        /// The port of the tool's own server.
        #[arg(long, default_value_t = 5473)]
        port: u16,
    },
    /// Count the crate's calls over values of a Parquet file or lines of
    /// a file, or its compiling of each pattern, by the counters; or the
    /// zeroing and the copy of a buffer.
    Count {
        /// The Parquet file, ClickBench's `hits.parquet` for Q29's values,
        /// or with `--lines` a file of strings; none with `--compile` or
        /// `--copy`.
        #[arg(required_unless_present_any = ["compile", "copy"])]
        file: Option<PathBuf>,
        /// The column of strings.
        #[arg(long, default_value = "Referer")]
        column: String,
        /// The file holds the strings one a line, as `\copy ... TO` writes
        /// a column in the text format, not as a Parquet file's column.
        #[arg(long, conflicts_with = "column")]
        lines: bool,
        /// How many of its first values that are not empty.
        #[arg(long, default_value_t = 1_000_000)]
        rows: usize,
        /// A pattern counted, the default set when none is given.
        #[arg(long = "pattern")]
        patterns: Vec<String>,
        /// The replacement.
        #[arg(long, default_value = r"\1")]
        replacement: String,
        /// Compile the patterns as a filter does, without their groups,
        /// and count the match alone.
        #[arg(long, conflicts_with = "replacement")]
        filter: bool,
        /// Compile the patterns without regard to case by the table of
        /// cases in this file, which `cases` wrote.
        #[arg(long, value_name = "FILE", conflicts_with = "copy")]
        cases: Option<PathBuf>,
        /// Compile the patterns by the classes of a collation in this
        /// file, which `classes` wrote.
        #[arg(long, value_name = "FILE", conflicts_with = "copy")]
        classes: Option<PathBuf>,
        /// The crate's own count of steps instead of the counters, in a
        /// build with `--features steps`.
        #[arg(long)]
        steps: bool,
        /// The cycles and instructions of compiling each pattern with the
        /// replacement, or alone with `--filter`, instead, with no file.
        #[arg(long, conflicts_with_all = ["file", "lines", "steps"])]
        compile: bool,
        /// Every match of each string, from `--start`, by the two passes
        /// of `Replacement::replace_every`, instead of the first match.
        #[arg(long, conflicts_with_all = ["filter", "compile"])]
        every: bool,
        /// The character the matches are searched from, 1 the first, as
        /// `regexp_replace`'s start; 1 without it. Without `--every`, the
        /// first match from it, by `Regex::find_batch_from`.
        #[arg(long, conflicts_with_all = ["filter", "compile", "copy"])]
        start: Option<NonZeroUsize>,
        /// The budget of a call in the crate's steps, new for each call
        /// over a batch and for each of its passes; none without it.
        #[arg(long, value_name = "STEPS", conflicts_with = "compile",
              value_parser = clap::value_parser!(u64).range(1..))]
        budget: Option<u64>,
        /// The cycles and instructions of zeroing a buffer of this many
        /// bytes, allocated anew, and of copying as many into it, instead,
        /// with no file.
        #[arg(long, value_name = "BYTES",
              conflicts_with_all = ["file", "lines", "steps", "compile", "filter", "every", "budget"])]
        copy: Option<NonZeroUsize>,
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

/// Runs `work` on the tool's own cluster. The cluster is the tool's
/// alone: it stops after every run, one left by an interrupted run too,
/// also after an error, which is the one reported.
fn with_cluster(port: u16, work: impl FnOnce(&Cluster) -> Result<()>) -> Result<()> {
    let cluster = cluster(port)?;
    let result = cluster.start().and_then(|_| work(&cluster));
    result.and(cluster.stop().map(|_| ()))
}

/// A connection to the database `name` of the cluster, made again for
/// every run, whose collation is the ICU locale `locale`.
fn collated(cluster: &Cluster, name: &str, locale: &str) -> Result<postgres::Client> {
    let mut admin = cluster.connect_to("postgres")?;
    // Each alone: neither runs in a string of several commands.
    admin.batch_execute(&format!("DROP DATABASE IF EXISTS {name}"))?;
    admin.batch_execute(&format!(
        "CREATE DATABASE {name} TEMPLATE template0 LOCALE_PROVIDER icu ICU_LOCALE '{}'",
        locale.replace('\'', "''")
    ))?;
    let mut client = cluster.connect_to(name)?;
    // Under C `a` sorts after `B`, the byte being larger; under a
    // locale's collation, before.
    let sorted: bool = client.query_one("SELECT 'a' < 'B'", &[])?.get(0);
    if !sorted {
        bail!("the database of the locale {locale:?} sorts as C");
    }
    Ok(client)
}

/// The collation of libc that the comparison under `locale` asks under,
/// made again in the tool's database; an error where the machine lacks
/// the locale, as PostgreSQL loads a collation's locale when it makes it.
fn libc_collation(
    client: &mut postgres::Client,
    locale: &str,
) -> Result<&'static str, postgres::Error> {
    const NAME: &str = "pg_regex_libc";
    client.batch_execute(&format!(
        "DROP COLLATION IF EXISTS {NAME}; CREATE COLLATION {NAME} (provider = libc, locale = '{}')",
        locale.replace('\'', "''")
    ))?;
    Ok(NAME)
}

/// Whether `error` is PostgreSQL's for a locale of libc it cannot load:
/// 22023 and "could not create locale", not the same code for a locale
/// that does not fit the database's encoding, as `tr_TR.ISO8859-9`. The
/// tool's cluster has no locale, so its messages are not translated.
fn missing_locale(error: &postgres::Error) -> bool {
    error.as_db_error().is_some_and(|error| {
        *error.code() == SqlState::INVALID_PARAMETER_VALUE
            && error.message().starts_with("could not create locale")
    })
}

fn main() -> Result<()> {
    match Cli::parse().command {
        Command::Corpus { port, out } => {
            let out = out.unwrap_or_else(|| root().join("crates/pg-regex/tests/corpus"));
            with_cluster(port, |cluster| corpus::write(&mut cluster.connect()?, &out))
        }
        Command::Compare {
            port,
            icu_locale,
            libc_locale,
            bounds,
        } => with_cluster(port, |cluster| {
            // The table of `cases` first, as a count reads one with no
            // server.
            cases::regression(
                &mut cluster.connect()?,
                &mut collated(cluster, "pg_regex_lt", "lt")?,
            )?;
            let mut client = match &icu_locale {
                None => cluster.connect()?,
                Some(locale) => collated(cluster, "pg_regex_icu", locale)?,
            };
            let Some(locale) = &libc_locale else {
                // The cluster's own database has no locale: C.
                let label = icu_locale
                    .as_ref()
                    .map_or("C".into(), |icu| format!("ICU {icu}"));
                compare::gate(&mut client, None, &label)?;
                return compare::run(&mut client, &bounds, "default", &label);
            };
            let label = format!("libc {locale}");
            match libc_collation(&mut client, locale) {
                Ok(collation) => {
                    compare::gate(&mut client, Some(collation), &label)?;
                    compare::run(&mut client, &bounds, collation, &label)
                }
                Err(error)
                    if missing_locale(&error) && std::env::var_os("GITHUB_ACTIONS").is_none() =>
                {
                    println!("the locale {locale:?} of libc is missing, the run skipped: {error}");
                    Ok(())
                }
                Err(error) => Err(error.into()),
            }
        }),
        Command::Cases {
            file,
            collation,
            patterns,
            port,
        } => with_cluster(port, |cluster| {
            cases::write(&mut cluster.connect()?, &collation, &patterns, &file)
        }),
        Command::Classes {
            file,
            collation,
            port,
        } => with_cluster(port, |cluster| {
            classes::write(&mut cluster.connect()?, &collation, &file)
        }),
        Command::Count {
            file,
            column,
            lines,
            rows,
            mut patterns,
            replacement,
            filter,
            cases,
            classes,
            steps,
            compile,
            every,
            start,
            budget,
            copy,
        } => {
            // Read before any count.
            let table = cases.as_deref().map(cases::read).transpose()?;
            let cases = match &table {
                Some((collation, rows)) => Some((collation.as_str(), cases::cases(rows)?)),
                None => None,
            };
            let named = classes.as_deref().map(classes::read).transpose()?;
            let alnum = named
                .as_ref()
                .and_then(|file| classes::alnum_over_ascii(&file.classes));
            let classes = match &named {
                Some(file) => Some((file.collation.as_str(), classes::given(&file.classes)?)),
                None => None,
            };
            let ascii = classes
                .zip(alnum.as_deref())
                .and_then(|((_, given), alnum)| given.with_ascii(pg_regex::Class::Alnum, alnum));
            if let (Some((cased, _)), Some((classed, _))) = (cases, classes)
                && cased != classed
            {
                bail!("the cases are of the collation {cased}, the classes of {classed}");
            }
            if patterns.is_empty() {
                patterns = count::PATTERNS
                    .iter()
                    .chain(compile.then_some(&count::TURNS))
                    .map(|&pattern| pattern.into())
                    .collect();
            }
            let calls = count::Calls {
                replacement: (!filter).then_some(replacement.as_str()),
                // The crate counts the characters from 0.
                start: start.map_or(0, |start| start.get() - 1),
                every,
                budget,
                cases,
                classes,
                ascii,
            };
            // The file is there unless `--compile` or `--copy` is, which
            // take none.
            match (file, copy) {
                (Some(file), _) => count::run(
                    &file,
                    (!lines).then_some(column.as_str()),
                    rows,
                    &patterns,
                    &calls,
                    steps,
                ),
                (None, Some(size)) => count::copy(size.get()),
                (None, None) => count::compile(&patterns, &calls),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Cli, clap::Error> {
        Cli::try_parse_from(std::iter::once("pg-regex-check").chain(args.iter().copied()))
    }

    /// The new combinations parse, into what they say: `cases` with its
    /// collation, `--cases` beside each mode of `count`, and `--filter`
    /// with `--steps` and with `--compile`; `cases` without a collation,
    /// and `--cases` with `--copy`, do not.
    #[test]
    fn the_combinations_of_cases_and_filters() {
        let Command::Cases {
            file,
            collation,
            patterns,
            ..
        } = parse(&[
            "cases",
            "c.txt",
            "--collation",
            "pg_c_utf8",
            "--pattern",
            "ſite1",
        ])
        .unwrap()
        .command
        else {
            panic!("not cases");
        };
        assert_eq!(
            (file, collation.as_str(), &patterns[..]),
            (
                PathBuf::from("c.txt"),
                "pg_c_utf8",
                &["ſite1".to_string()][..]
            )
        );
        for args in [
            &["cases", "c.txt", "--collation", "C"][..],
            &["count", "--cases", "c.txt", "--lines", "u.txt"],
            &["count", "--cases", "c.txt", "--filter", "--lines", "u.txt"],
            &[
                "count",
                "--cases",
                "c.txt",
                "--every",
                "--start",
                "3",
                "u.parquet",
            ],
            &[
                "count", "--cases", "c.txt", "--start", "3", "--lines", "u.txt",
            ],
            &["count", "--cases", "c.txt", "--compile"],
            &["count", "--cases", "c.txt", "--filter", "--compile"],
            &[
                "count",
                "--filter",
                "--steps",
                "--budget",
                "125506000",
                "--lines",
                "u.txt",
            ],
        ] {
            assert!(parse(args).is_ok(), "{args:?}");
        }
        let Command::Count {
            filter,
            steps,
            cases,
            budget,
            ..
        } = parse(&[
            "count", "--filter", "--steps", "--cases", "c.txt", "--budget", "7", "u.txt",
        ])
        .unwrap()
        .command
        else {
            panic!("not count");
        };
        assert_eq!(
            (filter, steps, cases, budget),
            (true, true, Some(PathBuf::from("c.txt")), Some(7))
        );
        for args in [
            &["cases", "c.txt"][..],
            &["cases", "--collation", "C"],
            &["count", "--cases", "c.txt", "--copy", "10"],
            &["count", "--cases"],
            &["count", "--filter", "--every", "u.txt"],
            &["count", "--filter", "--replacement", "x", "u.txt"],
            &["count", "--compile", "--steps"],
        ] {
            assert!(parse(args).is_err(), "{args:?}");
        }
    }

    /// `classes` takes its file, its collation and a port; it takes no
    /// pattern, and neither a file nor a collation is optional.
    #[test]
    fn the_arguments_of_classes() {
        let Command::Classes {
            file,
            collation,
            port,
        } = parse(&[
            "classes",
            "classes-und-x-icu.txt",
            "--collation",
            "und-x-icu",
            "--port",
            "5480",
        ])
        .unwrap()
        .command
        else {
            panic!("not classes");
        };
        assert_eq!(
            (file, collation.as_str(), port),
            (PathBuf::from("classes-und-x-icu.txt"), "und-x-icu", 5480)
        );
        for args in [
            &["classes", "c.txt"][..],
            &["classes", "--collation", "C"],
            &["classes", "c.txt", "--collation", "C", "--pattern", "a"],
        ] {
            assert!(parse(args).is_err(), "{args:?}");
        }
    }

    /// `--classes` parses beside each mode of `count`, the calls, `--lines`,
    /// `--filter`, `--every`, `--start`, `--steps` and `--compile`, and
    /// beside `--cases`, into the file it names; not with `--copy`, nor
    /// without its file.
    #[test]
    fn the_combinations_of_classes() {
        for args in [
            &["count", "--classes", "k.txt", "u.parquet"][..],
            &["count", "--classes", "k.txt", "--lines", "u.txt"],
            &[
                "count",
                "--classes",
                "k.txt",
                "--filter",
                "--lines",
                "u.txt",
            ],
            &[
                "count",
                "--classes",
                "k.txt",
                "--every",
                "--start",
                "3",
                "u.parquet",
            ],
            &[
                "count",
                "--classes",
                "k.txt",
                "--start",
                "3",
                "--lines",
                "u.txt",
            ],
            &[
                "count",
                "--classes",
                "k.txt",
                "--steps",
                "--budget",
                "125506000",
                "--lines",
                "u.txt",
            ],
            &["count", "--classes", "k.txt", "--compile"],
            &["count", "--classes", "k.txt", "--filter", "--compile"],
        ] {
            assert!(parse(args).is_ok(), "{args:?}");
        }
        let Command::Count {
            classes,
            cases,
            compile,
            filter,
            ..
        } = parse(&[
            "count",
            "--classes",
            "k.txt",
            "--cases",
            "c.txt",
            "--filter",
            "--compile",
        ])
        .unwrap()
        .command
        else {
            panic!("not count");
        };
        assert_eq!(
            (classes, cases, compile, filter),
            (
                Some(PathBuf::from("k.txt")),
                Some(PathBuf::from("c.txt")),
                true,
                true
            )
        );
        for args in [
            &["count", "--classes", "k.txt", "--copy", "10"][..],
            &["count", "--classes"],
            &["count", "--compile", "--classes"],
        ] {
            assert!(parse(args).is_err(), "{args:?}");
        }
    }
}

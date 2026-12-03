//! The count: the cycles and instructions of the
//! crate's calls over batches of strings, the match and the replacement
//! apart, by the counters of `pmu`, over the first values of a column of
//! a Parquet file that are not empty, as Q29's clause leaves them: by
//! default those of `Referer` in ClickBench's `hits.parquet`, which the
//! repository does not keep. With `--lines`, over the first lines of a
//! file that are not empty instead. With `--filter`, the patterns are
//! compiled as a filter's, without their groups, and the match is
//! counted alone. The match is also counted split by its answer: over
//! the strings it finds a match in, then over the others, each part in
//! batches of its own. With `--steps`, in a build with the feature
//! `steps`, it gives the crate's own count of steps instead, which needs
//! no counters. With `--compile`, the cycles and instructions of
//! compiling each pattern and the replacement as Tessera compiles them,
//! which needs no file.

use std::fs::File;
use std::hint::black_box;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use arrow_array::Array;
use arrow_array::cast::AsArray;
use parquet::arrow::ProjectionMask;
use parquet::arrow::arrow_reader::{ArrowReaderOptions, ParquetRecordBatchReaderBuilder};
use pg_regex::{Captures, Regex, Replacement};
use pmu::{Counters, Reading};

/// The patterns counted by default: Q29's; its start alone; a class
/// without a literal; a literal without an anchor; a literal that is
/// rare; several groups; a tail `.*` without `$`; a match from a literal
/// to the end; a literal after `^` and further in;
/// and three built to reach a budget, candidates that fail, a division
/// whose right part fails from many candidates, and candidates every few
/// bytes whose walks stop at once.
pub const PATTERNS: &[&str] = &[
    r"^https?://(?:www\.)?([^/]+)/.*$",
    r"^https?://([^/]+)",
    "[0-9]+",
    "google",
    "wikipedia",
    r"^(https?)://([^/]+)(/[^?]*)",
    "http.*",
    "google[^?]*",
    "^http.*yandex",
    "a.*[@#]",
    "^(.*)a*ba*$",
    "[./][a-z]+[0-9]",
];
/// The pattern of the family `regexp` of `bench/pg` whose 40 forms take
/// turns, at its longest number: `--compile` counts it besides the
/// patterns above, so that every pattern of the family is counted.
pub const TURNS: &str = r"^https?://(?:www\.)?site40([0-9]*)\.ru/";
/// The strings of a batch, as Tessera's batches hold rows.
const BATCH: usize = 64;
/// The readings kept, after one to warm up.
const READINGS: usize = 5;
/// The compilings of a pattern kept, after one to warm up.
const COMPILINGS: usize = 21;
/// The tries of a batch whose block of counts reads zero, which Apple's
/// counters give now and then although the code ran.
const TRIES: usize = 5;
/// The longest a run may take, by the rules of measuring.
const LIMIT: Duration = Duration::from_secs(300);

/// The strings, their bytes one after another, as the bytes form of a
/// batch holds them, and the end of each.
struct Strings {
    bytes: Vec<u8>,
    ends: Vec<usize>,
}

impl Strings {
    /// Takes `value` after the others unless it is empty. A value a `text`
    /// cannot hold, not of UTF-8 or with U+0000, is an error.
    fn push(&mut self, value: &[u8]) -> Result<()> {
        if value.is_empty() {
            return Ok(());
        }
        std::str::from_utf8(value)?;
        if value.contains(&0) {
            bail!("it holds U+0000, which a text cannot");
        }
        self.bytes.extend_from_slice(value);
        self.ends.push(self.bytes.len());
        Ok(())
    }

    fn slices(&self) -> Vec<&[u8]> {
        let mut start = 0;
        self.ends
            .iter()
            .map(|&end| {
                let slice = &self.bytes[start..end];
                start = end;
                slice
            })
            .collect()
    }
}

/// The first `rows` values of `column` in the Parquet file `path` that
/// are neither null nor empty, in the file's order. A value a `text`
/// cannot hold, not of UTF-8 or with U+0000, is an error, and so is a
/// reading past the longest a run may take from `started`.
fn strings(path: &Path, column: &str, rows: usize, started: Instant) -> Result<Strings> {
    let file = File::open(path).with_context(|| format!("{}", path.display()))?;
    // The column's own type of bytes, not one an Arrow writer kept in
    // the file's metadata.
    let options = ArrowReaderOptions::new().with_skip_arrow_metadata(true);
    let builder = ParquetRecordBatchReaderBuilder::try_new_with_options(file, options)?;
    // By its place among the file's own columns, as a name with a dot
    // would be taken for a path, and the Arrow schema leaves empty groups
    // out of its count.
    let index = builder
        .parquet_schema()
        .root_schema()
        .get_fields()
        .iter()
        .position(|field| field.name() == column)
        .with_context(|| format!("{} has no column {column}", path.display()))?;
    let mask = ProjectionMask::roots(builder.parquet_schema(), [index]);
    let mut out = Strings {
        bytes: Vec::new(),
        ends: Vec::new(),
    };
    for batch in builder.with_projection(mask).build()? {
        within(started)?;
        let batch = batch?;
        // A group with no column of its own reads as no column.
        let Some(array) = batch.columns().first() else {
            bail!("{column} is not a column of bytes");
        };
        let values: Vec<Option<&[u8]>> = if let Some(array) = array.as_binary_opt::<i32>() {
            array.iter().collect()
        } else if let Some(array) = array.as_string_opt::<i32>() {
            array.iter().map(|value| value.map(str::as_bytes)).collect()
        } else if let Some(array) = array.as_fixed_size_binary_opt() {
            array.iter().collect()
        } else {
            bail!("{column} is not a column of bytes: {}", array.data_type());
        };
        for value in values.into_iter().flatten() {
            let at = out.ends.len();
            out.push(value)
                .with_context(|| format!("value {at} of {column} that is not empty"))?;
            if out.ends.len() == rows {
                return Ok(out);
            }
        }
    }
    Ok(out)
}

/// The first `rows` lines of the file `path` that are not empty, in the
/// file's order. A line is its bytes up to `\n`, or up to the file's end
/// for a last line without one, as they are, with no unescaping: so a
/// line that holds a backslash is an error, as `\copy ... TO` in the text
/// format writes one only for a byte it escapes or for a null, and the
/// line would not be the value. A line a `text` cannot hold is an error,
/// and so is a reading past the longest a run may take from `started`.
fn lines(path: &Path, rows: usize, started: Instant) -> Result<Strings> {
    let file = File::open(path).with_context(|| format!("{}", path.display()))?;
    let mut out = Strings {
        bytes: Vec::new(),
        ends: Vec::new(),
    };
    for (at, line) in BufReader::new(file).split(b'\n').enumerate() {
        within(started)?;
        let line = line?;
        let place = || format!("line {} of {}", at + 1, path.display());
        if line.contains(&b'\\') {
            bail!(
                "{} holds a backslash, which the text format of \\copy writes for an escape",
                place()
            );
        }
        out.push(&line).with_context(place)?;
        if out.ends.len() == rows {
            break;
        }
    }
    Ok(out)
}

/// `pattern` compiled as Tessera compiles it for `regexp_replace`, with
/// `Regex::new`, or with `filter` as for a filter, `~` or `regexp_like`,
/// with `Regex::new_without_groups`. A pattern the crate refuses so is an
/// error.
fn regex(pattern: &str, filter: bool) -> Result<Regex> {
    let compiled = if filter {
        Regex::new_without_groups(pattern)
    } else {
        Regex::new(pattern)
    };
    compiled.with_context(|| format!("the crate refuses {pattern:?}"))
}

/// The strings of a part of the split.
type Part<'a> = Vec<&'a [u8]>;

/// The strings divided by the answer of `find_batch` over them in
/// batches as the count takes them: those it finds a match in, and the
/// others, each part in the order of `haystacks`.
fn split<'a>(
    regex: &Regex,
    haystacks: &[&'a [u8]],
    started: Instant,
) -> Result<(Part<'a>, Part<'a>)> {
    let longest = haystacks.iter().map(|hay| hay.len()).max().unwrap_or(0);
    let mut scratch = vec![0; Regex::scratch_words(longest)];
    let mut answers = [Captures::default(); BATCH];
    let (mut matching, mut others) = (Vec::new(), Vec::new());
    for chunk in haystacks.chunks(BATCH) {
        let answers = &mut answers[..chunk.len()];
        regex.find_batch(chunk, &mut scratch, answers, &mut { u64::MAX })?;
        for (&hay, answer) in chunk.iter().zip(answers.iter()) {
            if answer.matched() {
                matching.push(hay);
            } else {
                others.push(hay);
            }
        }
        within(started)?;
    }
    Ok((matching, others))
}

/// The median of `values`, which is not empty.
fn median(mut values: Vec<u64>) -> u64 {
    values.sort_unstable();
    values[values.len() / 2]
}

/// The memory of the calls, made once for every batch.
struct Room {
    scratch: Vec<u64>,
    answers: [Captures; BATCH],
    buffer: Vec<u8>,
    ends: [usize; BATCH],
}

/// The counts of one pass over every batch.
#[derive(Clone, Copy)]
struct Pass {
    found: Reading,
    replaced: Reading,
    /// Three reads of the counters a batch with nothing between them: the
    /// part of the lines above that is the reads'.
    reads: Reading,
    /// The blocks run again after one read zero.
    retries: usize,
    /// The cores the pass began and ended on.
    cores: (Option<usize>, Option<usize>),
}

/// Whether every block of counts read something: Apple's counters now
/// and then read zero although the code ran.
fn read(blocks: &[Reading]) -> bool {
    blocks
        .iter()
        .all(|block| block.instructions > 0 && block.cycles > 0)
}

/// Fails once the run is past the longest it may take.
fn within(started: Instant) -> Result<()> {
    if started.elapsed() > LIMIT {
        bail!("past {} s, the longest a run may take", LIMIT.as_secs());
    }
    Ok(())
}

/// The reads of `blocks` blocks with nothing in them, as a batch's
/// blocks are read, the blocks together, read until none reads zero, and
/// the tries that read zero.
fn reads(counters: &Counters, blocks: usize) -> Result<(Reading, usize)> {
    for retries in 0..TRIES {
        let mut last = counters.read()?;
        let (mut sum, mut each) = (Reading::default(), true);
        for _ in 0..blocks {
            let next = counters.read()?;
            let block = next.since(last);
            each &= read(&[block]);
            sum += block;
            last = next;
        }
        if each {
            return Ok((sum, retries));
        }
    }
    bail!("the counters read zero {TRIES} times running")
}

/// The counts of one batch, the match and the replacement, or the match
/// alone without `replacing`, read until no block reads zero, and the
/// tries that read zero.
fn batch(
    counters: &Counters,
    regex: &Regex,
    replacing: Option<&Replacement>,
    strings: &[&[u8]],
    room: &mut Room,
) -> Result<(Reading, Reading, usize)> {
    let answers = &mut room.answers[..strings.len()];
    let ends = &mut room.ends[..strings.len()];
    for retries in 0..TRIES {
        let start = counters.read()?;
        regex.find_batch(strings, &mut room.scratch, answers, &mut { u64::MAX })?;
        let middle = counters.read()?;
        let found = middle.since(start);
        let Some(replacing) = replacing else {
            if read(&[found]) {
                return Ok((found, Reading::default(), retries));
            }
            continue;
        };
        let (length, _) = replacing.length(strings, answers, &mut { u64::MAX })?;
        replacing.write(
            strings,
            answers,
            length,
            &mut room.buffer[..length],
            ends,
            &mut { u64::MAX },
        )?;
        let end = counters.read()?;
        let replaced = end.since(middle);
        if read(&[found, replaced]) {
            return Ok((found, replaced, retries));
        }
    }
    bail!("the counters read zero {TRIES} times running")
}

/// The passes of a compiled pattern over `haystacks`, the match and
/// the replacement, or the match alone without `replacing`, after one to
/// warm up.
fn passes(
    counters: &Counters,
    regex: &Regex,
    replacing: Option<&Replacement>,
    haystacks: &[&[u8]],
    started: Instant,
) -> Result<Vec<Pass>> {
    let longest = haystacks.iter().map(|hay| hay.len()).max().unwrap_or(0);
    let mut room = Room {
        scratch: vec![0; Regex::scratch_words(longest)],
        answers: [Captures::default(); BATCH],
        buffer: Vec::new(),
        ends: [0; BATCH],
    };
    // The longest replaced batch, so that no block of counts allocates.
    let mut most = 0;
    if let Some(replacing) = replacing {
        for chunk in haystacks.chunks(BATCH) {
            let answers = &mut room.answers[..chunk.len()];
            regex.find_batch(chunk, &mut room.scratch, answers, &mut { u64::MAX })?;
            most = most.max(replacing.length(chunk, answers, &mut { u64::MAX })?.0);
            within(started)?;
        }
    }
    room.buffer = vec![0; most];
    // A block a batch without the replacement, two with it.
    let blocks = 1 + usize::from(replacing.is_some());
    let mut all = Vec::with_capacity(READINGS + 1);
    for _ in 0..=READINGS {
        let begin = pmu::cpu_number();
        let mut pass = Pass {
            found: Reading::default(),
            replaced: Reading::default(),
            reads: Reading::default(),
            retries: 0,
            cores: (begin, None),
        };
        for chunk in haystacks.chunks(BATCH) {
            let (found, replaced, retries) = batch(counters, regex, replacing, chunk, &mut room)?;
            pass.found += found;
            pass.replaced += replaced;
            let (reads, retried) = reads(counters, blocks)?;
            pass.reads += reads;
            pass.retries += retries + retried;
            within(started)?;
        }
        pass.cores.1 = pmu::cpu_number();
        all.push(pass);
    }
    // The first warms the caches and the predictors up.
    all.remove(0);
    Ok(all)
}

/// A line of the medians of `readings` a byte and a string.
fn line(what: &str, readings: &[Reading], bytes: usize, strings: usize) -> String {
    let cycles = median(readings.iter().map(|reading| reading.cycles).collect()) as f64;
    let instructions = median(
        readings
            .iter()
            .map(|reading| reading.instructions)
            .collect(),
    ) as f64;
    let (bytes, strings) = (bytes as f64, strings as f64);
    format!(
        "  {what:<12} {:6.2} cycles and {:6.2} instructions a byte, {:7.1} cycles and {:7.1} instructions a string",
        cycles / bytes,
        instructions / bytes,
        cycles / strings,
        instructions / strings
    )
}

/// The crate's own count of the steps of a pattern's calls over the
/// strings, in batches as the count of cycles takes them: the match's
/// and the replacement's. The replacement's are those of one sizing and
/// one write, each byte of the results a step in both: since the crate's
/// calls take a budget, its bytes count twice, and its parts twice where
/// runs before counted them three times.
#[cfg(feature = "steps")]
fn steps(
    pattern: &str,
    replacement: &str,
    strings: &Strings,
    started: Instant,
) -> Result<(pg_regex::count::Count, pg_regex::count::Count)> {
    use pg_regex::count::{Count, counted};

    let regex = Regex::new(pattern).with_context(|| format!("the crate refuses {pattern:?}"))?;
    let replacing = Replacement::new(replacement);
    let haystacks = strings.slices();
    let longest = haystacks.iter().map(|hay| hay.len()).max().unwrap_or(0);
    let mut scratch = vec![0; Regex::scratch_words(longest)];
    let mut answers = [Captures::default(); BATCH];
    let mut ends = [0; BATCH];
    let mut buffer = Vec::new();
    let (mut found, mut replaced) = (Count::default(), Count::default());
    for chunk in haystacks.chunks(BATCH) {
        let answers = &mut answers[..chunk.len()];
        let (done, one) =
            counted(|| regex.find_batch(chunk, &mut scratch, answers, &mut { u64::MAX }));
        done?;
        let (most, _) = replacing.length(chunk, answers, &mut { u64::MAX })?;
        buffer.resize(buffer.len().max(most), 0);
        let (done, two) = counted(|| {
            let (length, _) = replacing.length(chunk, answers, &mut { u64::MAX })?;
            replacing.write(
                chunk,
                answers,
                length,
                &mut buffer[..length],
                &mut ends[..chunk.len()],
                &mut { u64::MAX },
            )
        });
        done?;
        found.steps += one.steps;
        found.words += one.words;
        replaced.steps += two.steps;
        within(started)?;
    }
    Ok((found, replaced))
}

/// Counts each pattern with `replacement` over the first `rows` values of
/// `column` in the Parquet file `file` that are not empty, or over its
/// first lines that are not empty without `column`: its cycles and
/// instructions, or with `steps` the crate's own count of steps. Without
/// `replacement` each pattern is compiled as a filter's and its match is
/// counted alone. The match is also counted split by its answer.
pub fn run(
    file: &Path,
    column: Option<&str>,
    rows: usize,
    patterns: &[String],
    replacement: Option<&str>,
    steps: bool,
) -> Result<()> {
    let started = Instant::now();
    if rows == 0 {
        bail!("no rows to count");
    }
    let strings = match column {
        Some(column) => strings(file, column, rows, started)?,
        None => lines(file, rows, started)?,
    };
    within(started)?;
    let (bytes, count) = (strings.bytes.len(), strings.ends.len());
    if count == 0 {
        bail!("{} holds no value that is not empty", file.display());
    }
    if steps {
        #[cfg(not(feature = "steps"))]
        bail!("--steps needs the build with --features steps");
        #[cfg(feature = "steps")]
        {
            let Some(replacement) = replacement else {
                bail!("--steps counts a replacement, not a filter");
            };
            println!(
                "{count} strings of {bytes} bytes, {:.1} on average, in batches of {BATCH}: the crate's steps",
                bytes as f64 / count as f64
            );
            for pattern in patterns {
                let (found, replaced) = self::steps(pattern, replacement, &strings, started)?;
                let a = |steps: u64| (steps as f64 / bytes as f64, steps as f64 / count as f64);
                let (byte, string) = a(found.steps);
                let (replaced_byte, replaced_string) = a(replaced.steps);
                println!(
                    "{pattern:?} by {replacement:?}: match {byte:.3} steps a byte, {string:.1} a string, {} words; replacement {replaced_byte:.3} a byte, {replaced_string:.1} a string",
                    found.words
                );
            }
            return Ok(());
        }
    }
    // The crate's count of steps rides in this build's walks.
    if cfg!(feature = "steps") {
        bail!("this build counts steps: build without --features steps to count cycles");
    }
    let counters = Counters::open()?;
    println!(
        "{count} strings of {bytes} bytes, {:.1} on average, in batches of {BATCH}; the medians of {READINGS} readings after one",
        bytes as f64 / count as f64
    );
    let haystacks = strings.slices();
    let pick =
        |passes: &[Pass], part: fn(&Pass) -> Reading| passes.iter().map(part).collect::<Vec<_>>();
    let size = |part: &[&[u8]]| part.iter().map(|hay| hay.len()).sum::<usize>();
    for pattern in patterns {
        let regex = regex(pattern, replacement.is_none())?;
        let replacing = replacement.map(Replacement::new);
        let all = passes(&counters, &regex, replacing.as_ref(), &haystacks, started)?;
        let calls = pick(&all, |pass| pass.found + pass.replaced);
        match replacement {
            Some(replacement) => println!("{pattern:?} by {replacement:?}:"),
            None => println!("{pattern:?} as a filter:"),
        }
        println!(
            "{}",
            line("match", &pick(&all, |pass| pass.found), bytes, count)
        );
        if replacing.is_some() {
            println!(
                "{}",
                line(
                    "replacement",
                    &pick(&all, |pass| pass.replaced),
                    bytes,
                    count
                )
            );
            println!("{}", line("the call", &calls, bytes, count));
        }
        println!(
            "{}",
            line("the reads", &pick(&all, |pass| pass.reads), bytes, count)
        );
        let mut retries: usize = all.iter().map(|pass| pass.retries).sum();
        // The match alone over the strings it finds a match in, then over
        // the others, each part in batches of its own.
        let (matching, others) = split(&regex, &haystacks, started)?;
        println!(
            "  split by the match: {} strings of {} bytes match, {} of {} do not",
            matching.len(),
            size(&matching),
            others.len(),
            size(&others)
        );
        for (what, part, bound) in [
            ("matching", &matching, true),
            ("not matching", &others, false),
        ] {
            // A part without strings has nothing to count.
            if part.is_empty() {
                continue;
            }
            let passes = passes(&counters, &regex, None, part, started)?;
            retries += passes.iter().map(|pass| pass.retries).sum::<usize>();
            let found = pick(&passes, |pass| pass.found);
            println!("{}", line(what, &found, size(part), part.len()));
            if bound {
                // The part's match over all the strings: a bound from above
                // of what a call that answers only "matches" saves.
                println!("{}", line("bound", &found, bytes, count));
            }
        }
        let each: Vec<String> = all
            .iter()
            .zip(&calls)
            .map(|(pass, call)| {
                format!(
                    "{:.2} (cores {:?} to {:?})",
                    call.cycles as f64 / bytes as f64,
                    pass.cores.0,
                    pass.cores.1
                )
            })
            .collect();
        println!(
            "  the call's readings, cycles a byte: {}; {retries} blocks run again",
            each.join(", ")
        );
    }
    Ok(())
}

/// The counts of a compiling and the core it began on.
type Compiling = (Reading, Option<usize>);

/// One compiling of `pattern` and `replacement`, `Regex::new` and
/// `Replacement::new` as Tessera compiles them, read until its block of
/// counts reads something, and the core it began on; `retries` counts
/// the tries that read zero.
fn compiling(
    counters: &Counters,
    pattern: &str,
    replacement: &str,
    retries: &mut usize,
) -> Result<Compiling> {
    for _ in 0..TRIES {
        let core = pmu::cpu_number();
        let start = counters.read()?;
        let compiled = black_box((
            Regex::new(black_box(pattern)),
            Replacement::new(black_box(replacement)),
        ));
        let end = counters.read()?;
        // Freed past the block: the count is of compiling alone.
        drop(compiled);
        let reading = end.since(start);
        if read(&[reading]) {
            return Ok((reading, core));
        }
        *retries += 1;
    }
    bail!("the counters read zero {TRIES} times running")
}

/// The compiling of `pattern` and `replacement` that warms up, the
/// compilings after it, each with the core it began on, and the tries
/// that read zero.
fn compilings(
    counters: &Counters,
    pattern: &str,
    replacement: &str,
    started: Instant,
) -> Result<(Compiling, Vec<Compiling>, usize)> {
    Regex::new(pattern).with_context(|| format!("the crate refuses {pattern:?}"))?;
    let mut retries = 0;
    let mut all = Vec::with_capacity(COMPILINGS + 1);
    for _ in 0..=COMPILINGS {
        all.push(compiling(counters, pattern, replacement, &mut retries)?);
        within(started)?;
    }
    // The first warms the caches and the predictors up. It is printed
    // apart: a pattern compiles once in a process, without a warm-up.
    let first = all.remove(0);
    Ok((first, all, retries))
}

/// The lines of a pattern's compilings, `readings` not empty: the medians
/// of a compiling's cycles and instructions, the least and the most
/// cycles, and each reading's cycles with the core it began on, after
/// those of the `first`, which warmed up.
fn compiled(
    pattern: &str,
    replacement: &str,
    first: &Compiling,
    readings: &[Compiling],
    retries: usize,
) -> String {
    let cycles: Vec<u64> = readings.iter().map(|(reading, _)| reading.cycles).collect();
    let instructions = readings.iter().map(|(reading, _)| reading.instructions);
    let (least, most) = (cycles.iter().min(), cycles.iter().max());
    let each: Vec<String> = readings
        .iter()
        .map(|(reading, core)| format!("{} (core {core:?})", reading.cycles))
        .collect();
    format!(
        "{pattern:?} by {replacement:?}:\n  \
         compiling    {} cycles and {} instructions, the medians; cycles from {} to {}\n  \
         the readings, cycles: {} (core {:?}) to warm up, then {}; {retries} blocks run again",
        median(cycles.clone()),
        median(instructions.collect()),
        least.copied().unwrap_or_default(),
        most.copied().unwrap_or_default(),
        first.0.cycles,
        first.1,
        each.join(", ")
    )
}

/// Counts the cycles and instructions of compiling each pattern with
/// `replacement` as Tessera compiles them, with no file.
pub fn compile(patterns: &[String], replacement: &str) -> Result<()> {
    let started = Instant::now();
    // The crate's count of steps rides in this build's code.
    if cfg!(feature = "steps") {
        bail!("this build counts steps: build without --features steps to count cycles");
    }
    let counters = Counters::open()?;
    println!(
        "Regex::new and Replacement::new as Tessera compiles them; the medians of {COMPILINGS} readings after one"
    );
    for pattern in patterns {
        let (first, readings, retries) = compilings(&counters, pattern, replacement, started)?;
        println!(
            "{}",
            compiled(pattern, replacement, &first, &readings, retries)
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use arrow_array::{ArrayRef, BinaryArray, FixedSizeBinaryArray, LargeStringArray, RecordBatch};
    use parquet::arrow::ArrowWriter;

    use super::*;

    /// The values taken are the first that are neither null nor empty, of
    /// the column named, in the file's order; a column not there is an
    /// error.
    #[test]
    fn the_strings_are_the_first_values_not_empty() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("hits.parquet");
        let other: ArrayRef = Arc::new(BinaryArray::from(vec![Some(&b"x"[..]); 5]));
        let referer: ArrayRef = Arc::new(BinaryArray::from(vec![
            Some(&b""[..]),
            Some("http://é.рф/".as_bytes()),
            None,
            Some(&b"https://x/"[..]),
            Some(&b"ftp://y"[..]),
        ]));
        let batch = RecordBatch::try_from_iter([("Other", other), ("Referer", referer)]).unwrap();
        let mut writer =
            ArrowWriter::try_new(File::create(&path).unwrap(), batch.schema(), None).unwrap();
        writer.write(&batch).unwrap();
        writer.close().unwrap();
        let two = strings(&path, "Referer", 2, Instant::now()).unwrap();
        assert_eq!(two.slices(), ["http://é.рф/".as_bytes(), b"https://x/"]);
        assert_eq!(
            strings(&path, "Referer", 10, Instant::now())
                .unwrap()
                .ends
                .len(),
            3
        );
        assert!(strings(&path, "Missing", 1, Instant::now()).is_err());
    }

    /// A column an Arrow writer wrote as large strings reads as the
    /// column of bytes it is, and so does one of fixed width, here with a
    /// dot in its name; a value with U+0000 is an error.
    #[test]
    fn columns_of_other_types_and_a_nul() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("large.parquet");
        let referer: ArrayRef = Arc::new(LargeStringArray::from(vec!["http://x/", "a\u{0}b"]));
        let fixed: ArrayRef = Arc::new(FixedSizeBinaryArray::from(vec![&b"ab"[..], b"cd"]));
        let batch =
            RecordBatch::try_from_iter([("Referer", referer), ("Fixed.url", fixed)]).unwrap();
        let mut writer =
            ArrowWriter::try_new(File::create(&path).unwrap(), batch.schema(), None).unwrap();
        writer.write(&batch).unwrap();
        writer.close().unwrap();
        assert_eq!(
            strings(&path, "Referer", 1, Instant::now())
                .unwrap()
                .slices(),
            [b"http://x/"]
        );
        assert!(strings(&path, "Referer", 2, Instant::now()).is_err());
        assert_eq!(
            strings(&path, "Fixed.url", 2, Instant::now())
                .unwrap()
                .slices(),
            [b"ab", b"cd"]
        );
    }

    /// A line is its bytes up to `\n`, a carriage return among them, the
    /// last one with or without it; an empty line is skipped, and a
    /// trailing `\n` makes none. A line with a backslash, one not of UTF-8
    /// or with U+0000, and a file not there are errors.
    #[test]
    fn the_strings_are_the_lines_not_empty() {
        let dir = tempfile::tempdir().unwrap();
        let read = |name: &str, content: &[u8], rows| {
            let path = dir.path().join(name);
            std::fs::write(&path, content).unwrap();
            lines(&path, rows, Instant::now())
        };
        let file = "http://é.рф/\n\nab\r\n\ncd".as_bytes();
        assert_eq!(
            read("u.txt", file, 10).unwrap().slices(),
            ["http://é.рф/".as_bytes(), b"ab\r", b"cd"]
        );
        assert_eq!(
            read("u.txt", file, 2).unwrap().slices(),
            ["http://é.рф/".as_bytes(), b"ab\r"]
        );
        assert_eq!(read("x.txt", b"a\nb\n", 10).unwrap().slices(), [b"a", b"b"]);
        assert!(read("empty.txt", b"\n\n", 10).unwrap().ends.is_empty());
        // `\copy` writes a backslash as `\\` and a null as `\N`.
        assert!(read("escaped.txt", b"a\\\\b\n", 10).is_err());
        assert!(read("null.txt", b"a\n\\N\n", 10).is_err());
        assert!(read("nul.txt", b"a\0b\n", 10).is_err());
        assert!(read("latin1.txt", b"caf\xe9\n", 10).is_err());
        assert!(lines(&dir.path().join("missing.txt"), 10, Instant::now()).is_err());
    }

    /// The patterns of the family's filters compile as a filter's; the one
    /// whose quantified group captures is refused as `regexp_replace`'s,
    /// and a back reference either way.
    #[test]
    fn a_filter_takes_what_only_a_filter_takes() {
        let capture = r"^https?://(www\.)?site1[0-9]{2}\.ru/";
        for pattern in [
            r"^https?://(?:www\.)?site1[0-9]{2}\.ru/",
            capture,
            "/(?:photo|video)/",
            "[0-9]{3}",
            r"^https?://(?:www\.)?([^/]+)/.*$",
        ] {
            assert_eq!(regex(pattern, true).unwrap().groups(), 0, "{pattern:?}");
        }
        assert!(regex(capture, false).is_err());
        assert!(regex(r"(a)\1", true).is_err());
    }

    /// The parts are the strings with a match and the others, each in the
    /// order of the strings, over several batches; together they are all
    /// the strings and all their bytes.
    #[test]
    fn the_split_divides_the_strings_by_the_match() {
        let values: Vec<String> = (0..150)
            .map(|at| {
                if at % 3 == 0 {
                    format!("x{at}a")
                } else {
                    format!("y{at}")
                }
            })
            .collect();
        let haystacks: Vec<&[u8]> = values.iter().map(String::as_bytes).collect();
        let (matching, others) =
            split(&regex("a", true).unwrap(), &haystacks, Instant::now()).unwrap();
        let with = |a: bool| -> Vec<&[u8]> {
            haystacks
                .iter()
                .copied()
                .filter(|hay| hay.contains(&b'a') == a)
                .collect()
        };
        assert_eq!((matching.len(), others.len()), (50, 100));
        assert_eq!(matching, with(true));
        assert_eq!(others, with(false));
        let size = |part: &[&[u8]]| part.iter().map(|hay| hay.len()).sum::<usize>();
        assert_eq!(size(&matching) + size(&others), size(&haystacks));
    }

    /// The steps of a set of strings are those the crate counts for the
    /// same calls over the same batch.
    #[cfg(feature = "steps")]
    #[test]
    fn the_steps_are_the_crates_count() {
        use pg_regex::count::counted;

        let values: [&[u8]; 3] = [b"http://www.example.com/a", b"ftp://x/", b""];
        let mut strings = Strings {
            bytes: Vec::new(),
            ends: Vec::new(),
        };
        for value in values {
            strings.bytes.extend_from_slice(value);
            strings.ends.push(strings.bytes.len());
        }
        let pattern = PATTERNS[0];
        let (found, replaced) = steps(pattern, r"\1", &strings, Instant::now()).unwrap();

        let regex = Regex::new(pattern).unwrap();
        let replacing = Replacement::new(r"\1");
        let mut scratch = vec![0; Regex::scratch_words(24)];
        let mut answers = [Captures::default(); 3];
        let (done, one) =
            counted(|| regex.find_batch(&values, &mut scratch, &mut answers, &mut { u64::MAX }));
        done.unwrap();
        let (length, _) = replacing
            .length(&values, &answers, &mut { u64::MAX })
            .unwrap();
        let mut buffer = vec![0; length];
        let mut ends = [0; 3];
        let (done, two) = counted(|| {
            let (length, _) = replacing.length(&values, &answers, &mut { u64::MAX })?;
            replacing.write(
                &values,
                &answers,
                length,
                &mut buffer[..length],
                &mut ends,
                &mut { u64::MAX },
            )
        });
        done.unwrap();
        assert_eq!((found, replaced.steps), (one, two.steps));
        assert!(found.steps > 0 && replaced.steps > 0);
    }

    #[test]
    fn the_median_is_the_middle_reading() {
        assert_eq!(median(vec![5, 1, 4, 2, 3]), 3);
    }

    /// The lines of a pattern's compilings: the medians of the readings
    /// after the first, the least and the most cycles, and each reading
    /// with its core.
    #[test]
    fn the_lines_of_compiling() {
        let reading = |cycles, instructions, core| {
            let reading = Reading {
                cycles,
                instructions,
                ..Reading::default()
            };
            (reading, core)
        };
        let readings = [
            reading(300, 70, Some(4)),
            reading(100, 90, Some(5)),
            reading(200, 80, None),
        ];
        assert_eq!(
            compiled("a+", r"\1", &reading(900, 99, Some(1)), &readings, 2),
            r#""a+" by "\\1":
  compiling    200 cycles and 80 instructions, the medians; cycles from 100 to 300
  the readings, cycles: 900 (core Some(1)) to warm up, then 300 (core Some(4)), 100 (core Some(5)), 200 (core None); 2 blocks run again"#
        );
    }

    #[test]
    fn the_crate_takes_the_patterns_of_the_plan() {
        for pattern in PATTERNS.iter().chain([&TURNS]) {
            assert!(Regex::new(pattern).is_ok(), "{pattern:?}");
        }
    }
}

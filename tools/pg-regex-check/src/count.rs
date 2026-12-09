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
//! no counters, of a filter's match alone too. With `--cases`, the
//! patterns are compiled without regard to case by a file of cases that
//! `cases` wrote, and with `--classes` by a file of classes that
//! `classes` wrote. With `--every`, every match of each string from a start
//! is counted instead of the first, by the two passes of
//! `Replacement::replace_every`, one that sizes and one that writes. With
//! `--budget`, each call over a batch takes a budget of the crate's
//! steps, new for each call and for each pass, and calls again as Tessera
//! does; the count says how many strings were given up and how many calls
//! a batch took. With `--compile`, the cycles and instructions of
//! compiling each pattern and the replacement as Tessera compiles them,
//! or with `--filter` the pattern alone without its groups, which needs
//! no file, with the memory the compiled pattern holds or the crate's
//! refusal, and with `--classes` the step's first try before it, with no
//! class given; with `--copy`, those of zeroing a buffer and of
//! copying one, which needs none either.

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
use pg_regex::{CallError, Captures, Cases, Classes, Options, Regex, Replacement};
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

/// How Tessera compiles a pattern for `regexp_replace`, with its groups,
/// or with `filter` for a filter, `~` or `regexp_like`, without them;
/// with `cases` without regard to case by them; and with `classes` by
/// the classes of a collation.
fn options<'a>(
    filter: bool,
    cases: Option<Cases<'a>>,
    classes: Option<Classes<'a>>,
) -> Options<'a> {
    let options = Options::new().without_groups(filter);
    let options = match cases {
        Some(cases) => options.case_insensitive(cases),
        None => options,
    };
    match classes {
        Some(classes) => options.classes(classes),
        None => options,
    }
}

/// `pattern` compiled as `options` say. A pattern the crate refuses so
/// is an error.
fn regex(pattern: &str, options: Options<'_>) -> Result<Regex> {
    Regex::with_options(pattern, options).with_context(|| format!("the crate refuses {pattern:?}"))
}

/// The strings of a part of the split.
type Part<'a> = Vec<&'a [u8]>;

/// The strings divided by the answer of `find_batch` over them in
/// batches as the count takes them: those it finds a match in, the others
/// it answers, and those it gives up, each part in the order of
/// `haystacks`.
fn split<'a>(
    regex: &Regex,
    haystacks: &[&'a [u8]],
    started: Instant,
) -> Result<(Part<'a>, Part<'a>, Part<'a>)> {
    let longest = haystacks.iter().map(|hay| hay.len()).max().unwrap_or(0);
    let mut scratch = vec![0; Regex::scratch_words(longest)];
    let mut answers = [Captures::default(); BATCH];
    let (mut matching, mut others, mut given_up) = (Vec::new(), Vec::new(), Vec::new());
    for chunk in haystacks.chunks(BATCH) {
        let answers = &mut answers[..chunk.len()];
        regex.find_batch(chunk, &mut scratch, answers, &mut { u64::MAX })?;
        for (&hay, answer) in chunk.iter().zip(answers.iter()) {
            match answer.matched() {
                Ok(true) => matching.push(hay),
                Ok(false) => others.push(hay),
                Err(_) => given_up.push(hay),
            }
        }
        within(started)?;
    }
    Ok((matching, others, given_up))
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

impl Room {
    /// The memory of the calls over `haystacks`; the buffer of the writes
    /// grows as they need it.
    fn new(haystacks: &[&[u8]]) -> Room {
        let longest = haystacks.iter().map(|hay| hay.len()).max().unwrap_or(0);
        Room {
            scratch: vec![0; Regex::scratch_words(longest)],
            answers: [Captures::default(); BATCH],
            buffer: Vec::new(),
            ends: [0; BATCH],
        }
    }
}

/// How the calls are made, as `count` is asked.
pub struct Calls<'a> {
    /// The replacement; none for a filter, whose match is counted alone.
    pub replacement: Option<&'a str>,
    /// The character the search begins at, 0 the first.
    pub start: usize,
    /// Every match from the start instead of the first.
    pub every: bool,
    /// The budget of a call in the crate's steps; none without it.
    pub budget: Option<u64>,
    /// Without regard to case: the collation and its cases, by which the
    /// patterns are compiled; with regard to case without them.
    pub cases: Option<(&'a str, Cases<'a>)>,
    /// The collation and its classes, by which the patterns are compiled;
    /// with no class given without them.
    pub classes: Option<(&'a str, Classes<'a>)>,
    /// The same classes but `alnum` over ASCII alone, by
    /// `Classes::with_ascii`, as the step gives it for a bound of a word
    /// outside the C character type, by which a pattern whose bounds alone
    /// read `alnum` is compiled; none where the classes' `alnum` holds no
    /// character past ASCII, as under the C character type, where the
    /// step gives it whole.
    pub ascii: Option<Classes<'a>>,
}

impl Calls<'_> {
    /// The words of a count's first line that say how its calls are made.
    fn said(&self) -> String {
        let every = match (self.every, self.start) {
            (true, start) => format!(", every match from the character {}", start + 1),
            (false, 0) => String::new(),
            (false, start) => format!(", the first match from the character {}", start + 1),
        };
        let budget = self.budget.map_or(", no budget".into(), |budget| {
            format!(", a call's budget of {budget} steps")
        });
        format!("{every}{budget}{}", self.reading())
    }

    /// The words that say how the patterns are read: without regard to
    /// case, and by the classes of a collation, `alnum` over ASCII alone
    /// for the bounds alone where it is given so.
    fn reading(&self) -> String {
        let case = self.cases.map_or(String::new(), |(collation, _)| {
            format!(", without regard to case under {collation}")
        });
        let classes = self.classes.map_or(String::new(), |(collation, _)| {
            format!(", by the classes of {collation}")
        });
        let ascii = if self.ascii.is_some() {
            ", alnum over ASCII alone where a pattern's bounds alone read it"
        } else {
            ""
        };
        format!("{case}{classes}{ascii}")
    }

    /// The cases the patterns are compiled by, none with regard to case.
    fn cases(&self) -> Option<Cases<'_>> {
        self.cases.map(|(_, cases)| cases)
    }

    /// How `pattern` is compiled: as a filter's where no replacement is,
    /// by the cases and the classes given, `alnum` over ASCII alone where
    /// it is given so and the pattern reads it by no form but its bounds.
    /// A pattern that reads it by another form, as `\w`, is refused so,
    /// and the step names `alnum` whole for it; the others read it by
    /// their bounds alone, or not at all, which is the same either way.
    fn options(&self, pattern: &str) -> Options<'_> {
        let options = options(
            self.replacement.is_none(),
            self.cases(),
            self.classes.map(|(_, classes)| classes),
        );
        let over_ascii = self.ascii.map(|ascii| options.classes(ascii));
        over_ascii
            .filter(|&over_ascii| Regex::with_options(pattern, over_ascii).is_ok())
            .unwrap_or(options)
    }

    /// The tries of compiling `pattern` as the step makes them, each with
    /// the words that name it: with classes, its first try with no class
    /// given, then the try with them; without, the one try.
    fn tries(&self, pattern: &str) -> Vec<(Options<'_>, &'static str)> {
        let mut tries = vec![(self.options(pattern), "")];
        if self.classes.is_some() {
            let first = options(self.replacement.is_none(), self.cases(), None);
            tries.insert(0, (first, ", the step's first try, with no class given"));
        }
        tries
    }
}

/// A compiled pattern's calls: its first match from a start, replaced
/// unless a filter's, or every match from it, replaced in two passes.
struct Form<'a> {
    regex: &'a Regex,
    replacing: Option<&'a Replacement>,
    /// The character the search begins at, 0 the first.
    start: usize,
    every: bool,
}

impl Form<'_> {
    /// The names of the two blocks of a call: the search and the
    /// replacement, or for every match the pass that sizes and the one
    /// that writes.
    fn names(&self) -> (&'static str, &'static str) {
        if self.every {
            ("sizing", "write")
        } else {
            ("match", "replacement")
        }
    }
}

/// What the calls over batches took.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Tally {
    batches: usize,
    /// The calls over all the batches, a search and its write one call.
    calls: usize,
    /// The most calls over one batch.
    most: usize,
    /// The strings every match gave up, past their own budget or past
    /// ASCII, which its one error tells no further.
    past_own: usize,
    /// The strings the first match gave up past ASCII, as a first match
    /// never passes its own budget.
    past_ascii: usize,
    /// The strings given up as a whole budget of a call did not finish
    /// them alone.
    past_call: usize,
}

impl Tally {
    fn add(&mut self, other: Tally) {
        self.batches += other.batches;
        self.calls += other.calls;
        self.most = self.most.max(other.most);
        self.past_own += other.past_own;
        self.past_ascii += other.past_ascii;
        self.past_call += other.past_call;
    }

    fn line(&self) -> String {
        format!(
            "  given up {} strings, {} past their own budget or past ASCII by every match, {} past ASCII by the first and {} past a call's; {} calls over {} batches of {BATCH}, {} at most a batch",
            self.past_own + self.past_ascii + self.past_call,
            self.past_own,
            self.past_ascii,
            self.past_call,
            self.calls,
            self.batches,
            self.most
        )
    }
}

/// Where a call's work is counted, a block at a time.
trait Meter {
    /// Runs `block`, the replacement's work when `replacing`, else the
    /// search's.
    fn block<T>(&mut self, replacing: bool, block: impl FnOnce() -> Result<T>) -> Result<T>;
}

/// No count: the calls alone.
struct Plain;

impl Meter for Plain {
    fn block<T>(&mut self, _: bool, block: impl FnOnce() -> Result<T>) -> Result<T> {
        block()
    }
}

/// The counters' readings of the blocks of one batch.
struct Cycles<'a> {
    counters: &'a Counters,
    found: Reading,
    replaced: Reading,
    blocks: usize,
    /// Whether a block read zero.
    zero: bool,
}

impl Meter for Cycles<'_> {
    fn block<T>(&mut self, replacing: bool, block: impl FnOnce() -> Result<T>) -> Result<T> {
        let start = self.counters.read()?;
        let out = block();
        let reading = self.counters.read()?.since(start);
        self.zero |= !read(&[reading]);
        self.blocks += 1;
        if replacing {
            self.replaced += reading;
        } else {
            self.found += reading;
        }
        out
    }
}

/// The crate's own count of the steps of the blocks.
#[cfg(feature = "steps")]
#[derive(Default)]
struct Steps {
    found: pg_regex::count::Count,
    replaced: pg_regex::count::Count,
}

#[cfg(feature = "steps")]
impl Meter for Steps {
    fn block<T>(&mut self, replacing: bool, block: impl FnOnce() -> Result<T>) -> Result<T> {
        let (out, count) = pg_regex::count::counted(block);
        let sum = if replacing {
            &mut self.replaced
        } else {
            &mut self.found
        };
        sum.steps += count.steps;
        sum.words += count.words;
        out
    }
}

/// The calls over the batch `strings` as Tessera makes them, each block
/// counted by `meter`, in the order of `crate_word` of
/// `kernels/regexp.c`. Each call takes `budget` anew, none without it, for
/// its search and again for its write, and the next call begins at the
/// first string it did not finish. A string is given up past its own
/// budget, past ASCII, or where a whole budget does not finish it alone.
/// The find of
/// today, of a filter or of the first match from the first character,
/// searches a call's strings before it sizes any: once a call of it has
/// finished none of its strings, every later call of the batch is over
/// its first string alone, so that no call spends a budget again on
/// searches it cannot size, and a string such a call does not finish is
/// given up. Every match, and the first match from a character past the
/// first, search and size each string in turn, so a call of theirs that
/// finished none spent a whole budget on its first string alone, which is
/// given up with no call over it alone.
fn calls(
    meter: &mut impl Meter,
    form: &Form,
    strings: &[&[u8]],
    room: &mut Room,
    budget: Option<u64>,
) -> Result<Tally> {
    let budget = budget.unwrap_or(u64::MAX);
    let mut tally = Tally {
        batches: 1,
        ..Tally::default()
    };
    let today = !form.every && form.start == 0;
    let (mut from, mut alone) = (0, false);
    while from < strings.len() {
        let call = &strings[from..if alone { from + 1 } else { strings.len() }];
        tally.calls += 1;
        let finished = match (form.every, form.start) {
            (true, _) => every(meter, form, call, room, budget, &mut tally)?,
            (false, 0) => first(meter, form, call, room, budget, &mut tally)?,
            (false, _) => first_from(meter, form, call, room, budget, &mut tally)?,
        };
        if finished > 0 {
            from += finished;
            continue;
        }
        if !today || call.len() == 1 {
            tally.past_call += 1;
            from += 1;
        }
        // Sticky for the rest of the batch, as Tessera's `alone`.
        alone = today;
    }
    tally.most = tally.calls;
    Ok(tally)
}

/// The answers of `strings[..answered]` kept, packed with their strings
/// and their places as the C entry points pack them: the answers given up
/// and their strings left out, the k-th answer kept that of the k-th
/// string answered and not given up. The count kept, the strings given up
/// and the place of each string kept.
fn packed(
    strings: &mut [&[u8]],
    answers: &mut [Captures],
    answered: usize,
) -> (usize, usize, [usize; BATCH]) {
    let (mut kept, mut places) = (0, [0; BATCH]);
    for index in 0..answered {
        if answers[index].matched().is_ok() {
            strings[kept] = strings[index];
            answers[kept] = answers[index];
            places[kept] = index;
            kept += 1;
        }
    }
    (kept, answered - kept, places)
}

/// One call of the first match over `call`: `find_batch` and `length`
/// within `budget`, the answers kept packed before the sizing, then
/// `write` within a new one, over the strings sized; the count of the
/// strings finished or given up, from the first, those given up before
/// the first string not finished counted past ASCII.
fn first(
    meter: &mut impl Meter,
    form: &Form,
    call: &[&[u8]],
    room: &mut Room,
    budget: u64,
    tally: &mut Tally,
) -> Result<usize> {
    let Room {
        scratch,
        answers,
        buffer,
        ends,
    } = room;
    let answers = &mut answers[..call.len()];
    let mut left = budget;
    let answered = meter.block(false, || {
        Ok(form.regex.find_batch(call, scratch, answers, &mut left)?)
    })?;
    let mut strings = [&b""[..]; BATCH];
    strings[..call.len()].copy_from_slice(call);
    let (kept, given_up, places) = packed(&mut strings, answers, answered);
    let Some(replacing) = form.replacing else {
        tally.past_ascii += given_up;
        return Ok(answered);
    };
    let (strings, answers) = (&strings[..kept], &answers[..kept]);
    let sized = meter.block(true, || {
        let (length, sized) = replacing.length(strings, answers, &mut left)?;
        // Grown in the calls made before the counted ones.
        if buffer.len() < length {
            buffer.resize(length, 0);
        }
        replacing.write(
            &strings[..sized],
            &answers[..sized],
            length,
            &mut buffer[..length],
            &mut ends[..sized],
            &mut { budget },
        )?;
        Ok(sized)
    })?;
    // The strings up to the first kept and not sized, else all answered;
    // those given up among them.
    let done = if sized < kept {
        places[sized]
    } else {
        answered
    };
    tally.past_ascii += done - places[..sized].len();
    Ok(done)
}

/// One call of the first match from the form's character past the first
/// over `call`, as Tessera makes it: the strings in parts of 1, 1, 2, 4
/// and on, each as many as those before it, each searched by
/// `find_batch_from` after the answers kept of the parts before it, its
/// answers kept packed, and then sized by `length`, within `budget`,
/// until a part is not finished; and `write` within a new one, over the
/// strings sized; the count of the strings finished or given up, from the
/// first, those given up before the first string not finished counted
/// past ASCII.
fn first_from(
    meter: &mut impl Meter,
    form: &Form,
    call: &[&[u8]],
    room: &mut Room,
    budget: u64,
    tally: &mut Tally,
) -> Result<usize> {
    let Some(replacing) = form.replacing else {
        bail!("the first match from a start is counted with a replacement");
    };
    let Room {
        scratch,
        answers,
        buffer,
        ends,
    } = room;
    let mut left = budget;
    let mut strings = [&b""[..]; BATCH];
    strings[..call.len()].copy_from_slice(call);
    // The strings of the parts searched, and of their answers kept.
    let (mut length, mut searched, mut kept) = (0, 0, 0);
    let mut done = call.len();
    for shift in 0..=BATCH.trailing_zeros() {
        let end = call.len().min(1 << shift);
        if searched == end {
            break;
        }
        // Nothing left after a part not finished.
        if left == 0 {
            done = searched;
            break;
        }
        let part = &call[searched..end];
        let slots = &mut answers[kept..kept + part.len()];
        let answered = meter.block(false, || {
            Ok(form
                .regex
                .find_batch_from(part, form.start, scratch, slots, &mut left)?)
        })?;
        let mut part_strings = [&b""[..]; BATCH];
        part_strings[..part.len()].copy_from_slice(part);
        let (part_kept, given_up, places) = packed(&mut part_strings, slots, answered);
        strings[kept..kept + part_kept].copy_from_slice(&part_strings[..part_kept]);
        let (bytes, sized) = meter.block(true, || {
            Ok(replacing.length(&part_strings[..part_kept], &slots[..part_kept], &mut left)?)
        })?;
        length += bytes;
        kept += sized;
        if sized < part_kept || answered < part.len() {
            // The first string of the part not finished.
            let first = if sized < part_kept {
                places[sized]
            } else {
                answered
            };
            done = searched + first;
            tally.past_ascii += first - sized;
            break;
        }
        tally.past_ascii += given_up;
        searched = end;
    }
    meter.block(true, || {
        // Grown in the calls made before the counted ones.
        if buffer.len() < length {
            buffer.resize(length, 0);
        }
        replacing.write(
            &strings[..kept],
            &answers[..kept],
            length,
            &mut buffer[..length],
            &mut ends[..kept],
            &mut { budget },
        )?;
        Ok(done)
    })
}

/// One call of every match from the form's character over `call`: each
/// string's matches replaced by `replace_every` within `budget`, the
/// bytes counted, then within a new one written into the buffer; the
/// count of the strings answered or given up, from the first.
fn every(
    meter: &mut impl Meter,
    form: &Form,
    call: &[&[u8]],
    room: &mut Room,
    budget: u64,
    tally: &mut Tally,
) -> Result<usize> {
    let Some(replacing) = form.replacing else {
        bail!("every match is counted with a replacement");
    };
    let Room {
        scratch, buffer, ..
    } = room;
    // The length of each string's result; none for a string given up.
    let mut lengths = [None; BATCH];
    let mut left = budget;
    let finished = meter.block(false, || {
        for (at, &hay) in call.iter().enumerate() {
            let mut length = 0;
            let sized =
                replacing.replace_every(form.regex, hay, form.start, scratch, &mut left, |piece| {
                    length += piece.len();
                });
            match sized {
                Ok(()) => lengths[at] = Some(length),
                Err(CallError::GaveUp) => {}
                Err(CallError::BudgetSpent) => return Ok(at),
                Err(error) => return Err(error.into()),
            }
        }
        Ok(call.len())
    })?;
    let lengths = &lengths[..finished];
    // Past their own budget or past ASCII: the one error tells no further.
    tally.past_own += lengths.iter().filter(|length| length.is_none()).count();
    let total = lengths.iter().flatten().sum();
    // Grown in the calls made before the counted ones.
    if buffer.len() < total {
        buffer.resize(total, 0);
    }
    meter.block(true, || {
        let (mut left, mut at) = (budget, 0);
        for (&hay, _) in call
            .iter()
            .zip(lengths)
            .filter(|(_, length)| length.is_some())
        {
            replacing.replace_every(form.regex, hay, form.start, scratch, &mut left, |piece| {
                buffer[at..at + piece.len()].copy_from_slice(piece);
                at += piece.len();
            })?;
        }
        Ok(())
    })?;
    Ok(finished)
}

/// The calls over every batch of `haystacks`, each block counted by
/// `meter`.
fn tally(
    meter: &mut impl Meter,
    form: &Form,
    haystacks: &[&[u8]],
    room: &mut Room,
    budget: Option<u64>,
    started: Instant,
) -> Result<Tally> {
    let mut all = Tally::default();
    for chunk in haystacks.chunks(BATCH) {
        all.add(calls(meter, form, chunk, room, budget)?);
        within(started)?;
    }
    Ok(all)
}

/// The counts of one pass over every batch.
#[derive(Clone, Copy)]
struct Pass {
    found: Reading,
    replaced: Reading,
    /// The reads of the counters around each block of the calls, with
    /// nothing between them: the part of the lines above that is the
    /// reads'.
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

/// The counts of the calls over one batch, of the search and of the
/// replacement, read until no block reads zero, with the blocks read and
/// the tries that read zero.
fn batch(
    counters: &Counters,
    form: &Form,
    strings: &[&[u8]],
    room: &mut Room,
    budget: Option<u64>,
) -> Result<(Reading, Reading, usize, usize)> {
    for retries in 0..TRIES {
        let mut meter = Cycles {
            counters,
            found: Reading::default(),
            replaced: Reading::default(),
            blocks: 0,
            zero: false,
        };
        calls(&mut meter, form, strings, room, budget)?;
        if !meter.zero {
            return Ok((meter.found, meter.replaced, meter.blocks, retries));
        }
    }
    bail!("the counters read zero {TRIES} times running")
}

/// The passes of a pattern's calls over `haystacks`, after one to warm
/// up, and what the calls took.
fn passes(
    counters: &Counters,
    form: &Form,
    haystacks: &[&[u8]],
    budget: Option<u64>,
    started: Instant,
) -> Result<(Vec<Pass>, Tally)> {
    let mut room = Room::new(haystacks);
    // Once uncounted, so that the buffer grows to the longest write and
    // no block of counts allocates.
    let tally = tally(&mut Plain, form, haystacks, &mut room, budget, started)?;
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
            let (found, replaced, blocks, retries) =
                batch(counters, form, chunk, &mut room, budget)?;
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
    Ok((all, tally))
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
/// strings, in batches as the count of cycles takes them, of the search
/// and of the replacement, and what the calls took. For the first match,
/// the replacement's steps are those of one sizing and one write, each
/// byte of the results a step in both: since the crate's calls take a
/// budget, its bytes count twice, and its parts twice where runs before
/// counted them three times.
#[cfg(feature = "steps")]
fn steps(
    form: &Form,
    haystacks: &[&[u8]],
    budget: Option<u64>,
    started: Instant,
) -> Result<(Steps, Tally)> {
    let mut meter = Steps::default();
    let mut room = Room::new(haystacks);
    let tally = tally(&mut meter, form, haystacks, &mut room, budget, started)?;
    Ok((meter, tally))
}

/// Counts each pattern's calls, made as `calls` says, over the first
/// `rows` values of `column` in the Parquet file `file` that are not
/// empty, or over its first lines that are not empty without `column`:
/// its cycles and instructions, or with `steps` the crate's own count of
/// steps. Without a replacement each pattern is compiled as a filter's
/// and its match is counted alone. The first match is also counted split
/// by its answer.
pub fn run(
    file: &Path,
    column: Option<&str>,
    rows: usize,
    patterns: &[String],
    calls: &Calls,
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
    let replacement = calls.replacement;
    let haystacks = strings.slices();
    if steps {
        #[cfg(not(feature = "steps"))]
        bail!("--steps needs the build with --features steps");
        #[cfg(feature = "steps")]
        {
            println!(
                "{count} strings of {bytes} bytes, {:.1} on average, in batches of {BATCH}{}: the crate's steps",
                bytes as f64 / count as f64,
                calls.said()
            );
            let replacing = replacement.map(Replacement::new);
            for pattern in patterns {
                let regex = regex(pattern, calls.options(pattern))?;
                let form = Form {
                    regex: &regex,
                    replacing: replacing.as_ref(),
                    start: calls.start,
                    every: calls.every,
                };
                let (meter, tally) = self::steps(&form, &haystacks, calls.budget, started)?;
                let (found, replaced) = (meter.found, meter.replaced);
                let a = |steps: u64| (steps as f64 / bytes as f64, steps as f64 / count as f64);
                let (byte, string) = a(found.steps);
                let (replaced_byte, replaced_string) = a(replaced.steps);
                let (search, replace) = form.names();
                match replacement {
                    Some(replacement) => println!(
                        "{pattern:?} by {replacement:?}: {search} {byte:.3} steps a byte, {string:.1} a string, {} words; {replace} {replaced_byte:.3} a byte, {replaced_string:.1} a string, {} words",
                        found.words, replaced.words
                    ),
                    None => println!(
                        "{pattern:?} as a filter: {search} {byte:.3} steps a byte, {string:.1} a string, {} words",
                        found.words
                    ),
                }
                // The budget of a call is charged the steps and the words.
                let all = found.steps + found.words + replaced.steps + replaced.words;
                println!(
                    "  in all {all} steps and words, {:.3} a byte",
                    all as f64 / bytes as f64
                );
                println!("{}", tally.line());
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
        "{count} strings of {bytes} bytes, {:.1} on average, in batches of {BATCH}{}; the medians of {READINGS} readings after one",
        bytes as f64 / count as f64,
        calls.said()
    );
    let pick =
        |passes: &[Pass], part: fn(&Pass) -> Reading| passes.iter().map(part).collect::<Vec<_>>();
    let size = |part: &[&[u8]]| part.iter().map(|hay| hay.len()).sum::<usize>();
    let replacing = replacement.map(Replacement::new);
    for pattern in patterns {
        let regex = regex(pattern, calls.options(pattern))?;
        let form = Form {
            regex: &regex,
            replacing: replacing.as_ref(),
            start: calls.start,
            every: calls.every,
        };
        let (all, tally) = passes(&counters, &form, &haystacks, calls.budget, started)?;
        let both = pick(&all, |pass| pass.found + pass.replaced);
        match replacement {
            Some(replacement) => println!("{pattern:?} by {replacement:?}:"),
            None => println!("{pattern:?} as a filter:"),
        }
        let (search, replace) = form.names();
        println!(
            "{}",
            line(search, &pick(&all, |pass| pass.found), bytes, count)
        );
        if replacing.is_some() {
            println!(
                "{}",
                line(replace, &pick(&all, |pass| pass.replaced), bytes, count)
            );
            println!("{}", line("the call", &both, bytes, count));
        }
        println!(
            "{}",
            line("the reads", &pick(&all, |pass| pass.reads), bytes, count)
        );
        println!("{}", tally.line());
        let mut retries: usize = all.iter().map(|pass| pass.retries).sum();
        let each: Vec<String> = all
            .iter()
            .zip(&both)
            .map(|(pass, call)| {
                format!(
                    "{:.2} (cores {:?} to {:?})",
                    call.cycles as f64 / bytes as f64,
                    pass.cores.0,
                    pass.cores.1
                )
            })
            .collect();
        // Every match, and the first from a start, are not split: a
        // string's answer depends on its start.
        if form.every || form.start > 0 {
            println!(
                "  the call's readings, cycles a byte: {}; {retries} blocks run again",
                each.join(", ")
            );
            continue;
        }
        // The match alone over the strings it finds a match in, then over
        // the others it answers, and over those it gives up, each part in
        // batches of its own.
        let (matching, others, given_up) = split(&regex, &haystacks, started)?;
        println!(
            "  split by the match: {} strings of {} bytes match, {} of {} do not, {} of {} given up",
            matching.len(),
            size(&matching),
            others.len(),
            size(&others),
            given_up.len(),
            size(&given_up)
        );
        let alone = Form {
            replacing: None,
            ..form
        };
        for (what, part, bound) in [
            ("matching", &matching, true),
            ("not matching", &others, false),
            ("given up", &given_up, false),
        ] {
            // A part without strings has nothing to count.
            if part.is_empty() {
                continue;
            }
            let (passes, _) = passes(&counters, &alone, part, calls.budget, started)?;
            retries += passes.iter().map(|pass| pass.retries).sum::<usize>();
            let found = pick(&passes, |pass| pass.found);
            println!("{}", line(what, &found, size(part), part.len()));
            if bound {
                // The part's match over all the strings: a bound from above
                // of what a call that answers only "matches" saves.
                println!("{}", line("bound", &found, bytes, count));
            }
        }
        println!(
            "  the call's readings, cycles a byte: {}; {retries} blocks run again",
            each.join(", ")
        );
    }
    Ok(())
}

/// The counts of `work`, read until they read something, its time and
/// what it gives.
fn timed<T>(counters: &Counters, mut work: impl FnMut() -> T) -> Result<(Reading, Duration, T)> {
    for _ in 0..TRIES {
        let (start, begun) = (counters.read()?, Instant::now());
        let out = black_box(work());
        let (reading, took) = (counters.read()?.since(start), begun.elapsed());
        if read(&[reading]) {
            return Ok((reading, took, out));
        }
    }
    bail!("the counters read zero {TRIES} times running")
}

/// Counts the cycles and instructions of zeroing a buffer of `size`
/// bytes allocated anew, as the step zeroes the buffer of a write, and of
/// copying as many bytes into it, with no file: the medians of
/// `READINGS` readings after one, with their times, which hold what the
/// counters leave out, the kernel's work on the new pages.
pub fn copy(size: usize) -> Result<()> {
    let started = Instant::now();
    if cfg!(feature = "steps") {
        bail!("this build counts steps: build without --features steps to count cycles");
    }
    let counters = Counters::open()?;
    let source = vec![b'x'; size];
    let (mut zeroing, mut copying) = (Vec::new(), Vec::new());
    for _ in 0..=READINGS {
        let (zeroed, zero_time, mut buffer) = timed(&counters, || {
            // Opaque, so that the allocation and its zeroing are not
            // folded into an allocation of pages the system zeroes.
            let mut buffer: Vec<u8> = black_box(Vec::with_capacity(size));
            buffer.resize(size, 0);
            buffer
        })?;
        let (copied, copy_time, ()) = timed(&counters, || buffer.copy_from_slice(&source))?;
        black_box(&buffer);
        zeroing.push((zeroed, zero_time));
        copying.push((copied, copy_time));
        within(started)?;
    }
    println!(
        "a buffer of {size} bytes, zeroed anew and copied into; the medians of {READINGS} readings after one"
    );
    for (what, mut all) in [("zeroing", zeroing), ("copying", copying)] {
        // The first warms the caches and the predictors up.
        all.remove(0);
        let cycles = median(all.iter().map(|(reading, _)| reading.cycles).collect());
        let instructions = median(
            all.iter()
                .map(|(reading, _)| reading.instructions)
                .collect(),
        );
        let time = median(all.iter().map(|(_, took)| took.as_nanos() as u64).collect());
        println!(
            "  {what:<12} {cycles} cycles and {instructions} instructions, {:.3} cycles a byte; {:.3} ms",
            cycles as f64 / size as f64,
            time as f64 / 1e6
        );
    }
    Ok(())
}

/// The counts of a compiling and the core it began on.
type Compiling = (Reading, Option<usize>);

/// One compiling of `pattern` read as `options` say, by
/// `Regex::with_options`, and of `replacement`, none for a filter, by
/// `Replacement::new` where the pattern is taken, as Tessera compiles
/// them, read until its block of
/// counts reads something, and the core it began on; `retries` counts the
/// tries that read zero.
fn compiling(
    counters: &Counters,
    pattern: &str,
    options: Options,
    replacement: Option<&str>,
    retries: &mut usize,
) -> Result<Compiling> {
    for _ in 0..TRIES {
        let core = pmu::cpu_number();
        let start = counters.read()?;
        let compiled = black_box(
            Regex::with_options(black_box(pattern), options).map(|regex| {
                let replacing =
                    replacement.map(|replacement| Replacement::new(black_box(replacement)));
                (regex, replacing)
            }),
        );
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

/// What compiling `pattern`, read as `options` say, gives: the memory
/// the compiled pattern holds, or the crate's refusal.
fn outcome(pattern: &str, options: Options<'_>) -> String {
    match Regex::with_options(pattern, options) {
        Ok(regex) => format!("taken, holding {} bytes", regex.memory_usage()),
        Err(refusal) => format!("refused: {refusal}"),
    }
}

/// The compiling of `pattern`, read as `options` say, and `replacement`
/// that warms up, the compilings after it, each with the core it began
/// on, and the tries that read zero.
fn compilings(
    counters: &Counters,
    pattern: &str,
    options: Options,
    replacement: Option<&str>,
    started: Instant,
) -> Result<(Compiling, Vec<Compiling>, usize)> {
    let mut retries = 0;
    let mut all = Vec::with_capacity(COMPILINGS + 1);
    for _ in 0..=COMPILINGS {
        all.push(compiling(
            counters,
            pattern,
            options,
            replacement,
            &mut retries,
        )?);
        within(started)?;
    }
    // The first warms the caches and the predictors up. It is printed
    // apart: a pattern compiles once in a process, without a warm-up.
    let first = all.remove(0);
    Ok((first, all, retries))
}

/// The lines of a pattern's compilings, `readings` not empty, after
/// `what` they were and gave: the medians of a compiling's cycles and
/// instructions, the least and the most cycles, and each reading's cycles
/// with the core it began on, after those of the `first`, which warmed
/// up.
fn compiled(
    pattern: &str,
    what: &str,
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
        "{pattern:?} {what}:\n  \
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

/// Counts the cycles and instructions of compiling each pattern with the
/// replacement of `calls` as Tessera compiles them, or without one as a
/// filter's, without its groups, by the cases and the classes of `calls`,
/// with no file; each says the memory the compiled pattern holds or the
/// crate's refusal. With classes, the step's first try comes first, with
/// no class given, which takes a pattern that names none of the
/// collation's classes and refuses one that does.
pub fn compile(patterns: &[String], calls: &Calls) -> Result<()> {
    let started = Instant::now();
    // The crate's count of steps rides in this build's code.
    if cfg!(feature = "steps") {
        bail!("this build counts steps: build without --features steps to count cycles");
    }
    let counters = Counters::open()?;
    let replacement = calls.replacement;
    let how = if replacement.is_some() {
        "Regex::with_options with the groups and Replacement::new"
    } else {
        "Regex::with_options without the groups"
    };
    println!(
        "{how} as Tessera compiles them{}; the medians of {COMPILINGS} readings after one",
        calls.reading()
    );
    let by = replacement.map_or("as a filter".into(), |replacement| {
        format!("by {replacement:?}")
    });
    for pattern in patterns {
        for (options, which) in calls.tries(pattern) {
            let (first, readings, retries) =
                compilings(&counters, pattern, options, replacement, started)?;
            let what = format!("{by}{which}, {}", outcome(pattern, options));
            println!("{}", compiled(pattern, &what, &first, &readings, retries));
        }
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
            assert_eq!(
                regex(pattern, options(true, None, None)).unwrap().groups(),
                0,
                "{pattern:?}"
            );
        }
        assert!(regex(capture, options(false, None, None)).is_err());
        assert!(regex(r"(a)\1", options(true, None, None)).is_err());
    }

    /// The classes of `C` but an `alnum` that holds `é`, as a collation of
    /// Unicode's classes holds it, over `ranges`.
    fn with_e_acute(ranges: &mut Vec<(char, char)>) -> Classes<'_> {
        ranges.extend([('0', '9'), ('A', 'Z'), ('a', 'z'), ('\u{e9}', '\u{e9}')]);
        Classes::new().with(pg_regex::Class::Alnum, ranges).unwrap()
    }

    /// The parts are the strings with a match, the others answered and
    /// those given up, each in the order of the strings, over several
    /// batches; together they are all the strings and all their bytes. By
    /// `\y\w+a` and an `alnum` that holds `é`, the strings with `é` and an
    /// `a` are given up, among strings answered.
    #[test]
    fn the_split_divides_the_strings_by_the_match() {
        let values: Vec<String> = (0..150)
            .map(|at| match at % 3 {
                0 => format!("x{at}a"),
                1 => format!("\u{e9} {at}a"),
                _ => format!("y{at}"),
            })
            .collect();
        let haystacks: Vec<&[u8]> = values.iter().map(String::as_bytes).collect();
        let size = |part: &[&[u8]]| part.iter().map(|hay| hay.len()).sum::<usize>();
        let (matching, others, given_up) = split(
            &regex("a", options(true, None, None)).unwrap(),
            &haystacks,
            Instant::now(),
        )
        .unwrap();
        let with = |a: bool| -> Vec<&[u8]> {
            haystacks
                .iter()
                .copied()
                .filter(|hay| hay.contains(&b'a') == a)
                .collect()
        };
        assert_eq!((matching.len(), others.len(), given_up.len()), (100, 50, 0));
        assert_eq!(matching, with(true));
        assert_eq!(others, with(false));
        assert_eq!(size(&matching) + size(&others), size(&haystacks));
        let mut alnum = Vec::new();
        let words = with_e_acute(&mut alnum);
        let bounded = regex(r"\y\w+a", options(true, None, Some(words))).unwrap();
        let (matching, others, given_up) = split(&bounded, &haystacks, Instant::now()).unwrap();
        let by = |at: usize| -> Vec<&[u8]> {
            haystacks
                .iter()
                .enumerate()
                .filter(|&(index, _)| index % 3 == at)
                .map(|(_, &hay)| hay)
                .collect()
        };
        assert_eq!((matching, others, given_up.clone()), (by(0), by(2), by(1)));
        assert_eq!(size(&by(0)) + size(&by(1)) + size(&by(2)), size(&haystacks));
    }

    /// The steps of a set of strings are those the crate counts for the
    /// same calls over the same batch.
    #[cfg(feature = "steps")]
    #[test]
    fn the_steps_are_the_crates_count() {
        use pg_regex::count::counted;

        let values: [&[u8]; 3] = [b"http://www.example.com/a", b"ftp://x/", b""];
        let regex = Regex::new(PATTERNS[0]).unwrap();
        let replacing = Replacement::new(r"\1");
        let form = Form {
            regex: &regex,
            replacing: Some(&replacing),
            start: 0,
            every: false,
        };
        let (meter, tally) = steps(&form, &values, None, Instant::now()).unwrap();
        let (found, replaced) = (meter.found, meter.replaced);
        assert_eq!((tally.calls, tally.past_call), (1, 0));
        assert_eq!(replaced.words, 0);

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

    /// A batch's tally of `calls` calls and of strings given up.
    fn took(calls: usize, past_own: usize, past_call: usize) -> Tally {
        Tally {
            batches: 1,
            calls,
            most: calls,
            past_own,
            past_ascii: 0,
            past_call,
        }
    }

    /// The word of `photo` of the tests of the C entry points: strings
    /// with `é` that the search walks, given up, among strings answered.
    const PHOTOS: [&str; 5] = [
        "a photo",
        "\u{e9} photo",
        "x photo",
        "\u{e9} photo \u{e9}",
        "an photo",
    ];

    /// A filter's steps over a file of a few lines, with regard to case
    /// and without it by the rules of `C`: those the crate counts for the
    /// same `find_batch`, the same strings matched, none of a replacement;
    /// and at a budget of half the batch's work, two calls; at one step,
    /// after the call over all four, a call over each string alone, the two
    /// that match given up and the two others finished, the search of the
    /// literals refusing them at once: five calls; and over three strings
    /// that match, each given up after the first call: four.
    #[cfg(feature = "steps")]
    #[test]
    fn the_steps_of_a_filter_with_and_without_case() {
        use pg_regex::count::{Count, counted};

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("u.txt");
        std::fs::write(
            &path,
            "https://www.site1.ru/photo/news-item/x.html\nhttp://site2.ru/video/a\n\
             https://site3.ru/blog/b\nhttp://www.site4.ru/shop/photos\n",
        )
        .unwrap();
        let strings = lines(&path, 10, Instant::now()).unwrap();
        let haystacks = strings.slices();
        let rows: Vec<_> = ('\u{1}'..='\u{7f}')
            .map(|c| (c, c.to_ascii_lowercase(), c.to_ascii_uppercase()))
            .collect();
        let c = Cases::new(&rows).unwrap();
        let mut matched = Vec::new();
        for (pattern, cases) in [("/(?:photo|video)/", None), ("/(?:PHOTO|VIDEO)/", Some(c))] {
            let regex = regex(pattern, options(true, cases, None)).unwrap();
            let form = Form {
                regex: &regex,
                replacing: None,
                start: 0,
                every: false,
            };
            let (meter, tally) = steps(&form, &haystacks, None, Instant::now()).unwrap();
            assert_eq!(tally, took(1, 0, 0), "{pattern:?}");
            assert_eq!(meter.replaced, Count::default(), "{pattern:?}");
            let mut scratch = vec![0; Regex::scratch_words(64)];
            let mut answers = [Captures::default(); 4];
            let (done, count) = counted(|| {
                regex.find_batch(&haystacks, &mut scratch, &mut answers, &mut { u64::MAX })
            });
            assert_eq!(done.unwrap(), 4);
            assert_eq!(meter.found, count, "{pattern:?}");
            assert!(count.steps > 0);
            matched.push(answers.map(|answer| answer.matched() == Ok(true)));
            let all = count.steps + count.words;
            let mut room = Room::new(&haystacks);
            let mut by = |budget| calls(&mut Plain, &form, &haystacks, &mut room, budget).unwrap();
            assert_eq!(by(Some(all)), took(1, 0, 0), "{pattern:?}");
            assert_eq!(by(Some(all / 2)), took(2, 0, 0), "{pattern:?}");
            assert_eq!(by(Some(1)), took(5, 0, 2), "{pattern:?}");
            let three = [haystacks[0]; 3];
            let mut room = Room::new(&three);
            assert_eq!(
                calls(&mut Plain, &form, &three, &mut room, Some(1)).unwrap(),
                took(4, 0, 3),
                "{pattern:?}"
            );
        }
        assert_eq!(matched, [[true, true, false, false]; 2]);
    }

    /// The first match by a budget of a call. Without one, or with the
    /// steps of the whole batch, one call. With the steps of one string's
    /// search and sizing, every string answered: the search of the second
    /// string spends the rest, so the call over all five finishes none,
    /// and each string then takes a call over it alone, six calls. With
    /// one step, every string given up after the call over it alone.
    #[test]
    fn a_budget_of_the_first_match() {
        let regex = Regex::new(PATTERNS[0]).unwrap();
        let replacing = Replacement::new(r"\1");
        let form = Form {
            regex: &regex,
            replacing: Some(&replacing),
            start: 0,
            every: false,
        };
        let strings: [&[u8]; 5] = [b"http://www.example.com/a"; 5];
        let mut room = Room::new(&strings);
        let mut left = u64::MAX;
        let mut answers = [Captures::default(); 1];
        let one = &strings[..1];
        regex
            .find_batch(one, &mut room.scratch, &mut answers, &mut left)
            .unwrap();
        replacing.length(one, &answers, &mut left).unwrap();
        let one = u64::MAX - left;
        let mut by = |budget| calls(&mut Plain, &form, &strings, &mut room, budget).unwrap();
        assert_eq!(by(None), took(1, 0, 0));
        assert_eq!(by(Some(5 * one)), took(1, 0, 0));
        assert_eq!(by(Some(one)), took(6, 0, 0));
        assert_eq!(by(Some(1)), took(6, 0, 5));
        given_up_among_answered(0);
    }

    /// The first match from `start` of `\y(ph)oto\y` by `<\1>` and an
    /// `alnum` that holds `é` over [`PHOTOS`]: with no budget, one call,
    /// the two strings with `é` given up past ASCII and the others written
    /// from their answers, packed; with one that ends in the sizing of the
    /// third string, after the searches of its part, two calls or more,
    /// the string given up after the third counted once, by a later call.
    fn given_up_among_answered(start: usize) {
        let mut alnum = Vec::new();
        let words = with_e_acute(&mut alnum);
        let regex = regex(r"\y(ph)oto\y", options(false, None, Some(words))).unwrap();
        let replacing = Replacement::new(r"<\1>");
        let form = Form {
            regex: &regex,
            replacing: Some(&replacing),
            start,
            every: false,
        };
        let strings: Vec<&[u8]> = PHOTOS.iter().map(|string| string.as_bytes()).collect();
        let mut room = Room::new(&strings);
        // Each string's search and, kept, its sizing, alone.
        let work: Vec<(u64, Option<u64>)> = strings
            .iter()
            .map(|&string| {
                let mut answer = [Captures::default()];
                let mut left = u64::MAX;
                regex
                    .find_batch_from(&[string], start, &mut room.scratch, &mut answer, &mut left)
                    .unwrap();
                let search = u64::MAX - left;
                let size = answer[0].matched().is_ok().then(|| {
                    let mut left = u64::MAX;
                    replacing.length(&[string], &answer, &mut left).unwrap();
                    u64::MAX - left
                });
                (search, size)
            })
            .collect();
        assert!(work[1].1.is_none() && work[3].1.is_none() && work[2].1.is_some());
        let size = |at: usize| work[at].1.unwrap_or(0);
        // Of the first match from 0 the searches of the five, then the
        // sizings; from a start, the parts of 1, 1, 2 and 1.
        let third = if start == 0 {
            work.iter().map(|work| work.0).sum::<u64>() + size(0) + 1
        } else {
            work[0].0 + work[1].0 + work[2].0 + work[3].0 + size(0) + 1
        };
        let ascii = |calls, past_ascii| Tally {
            past_ascii,
            ..took(calls, 0, 0)
        };
        let all = calls(&mut Plain, &form, &strings, &mut room, None).unwrap();
        assert_eq!(all, ascii(1, 2));
        let written = b"a <ph>x <ph>an <ph>";
        assert_eq!(&room.buffer[..written.len()], written);
        let cut = calls(&mut Plain, &form, &strings, &mut room, Some(third)).unwrap();
        assert_eq!((cut.past_ascii, cut.past_call), (2, 0), "{cut:?}");
        assert!(cut.calls >= 2, "{cut:?}");
    }

    /// The first match from a start by a budget of a call, as Tessera
    /// makes the calls. Without one, or with the steps of the whole batch,
    /// one call. With the steps of one string's search and sizing alone, a
    /// call for each string: the first string, searched and sized before
    /// the others, finishes, and the others find nothing left. With those
    /// of two strings and a step, two strings a call, the third and fourth
    /// a part whose search runs out, and the last alone: three calls. With
    /// one step, every string given up after one call, as the first string
    /// of each spent a whole budget alone; the find of today, after its
    /// call over all five, calls over each string alone.
    #[test]
    fn a_budget_of_the_first_match_from_a_start() {
        let regex = Regex::new("[a-z]+").unwrap();
        let replacing = Replacement::new(r"<\&>");
        let form = Form {
            regex: &regex,
            replacing: Some(&replacing),
            start: 8,
            every: false,
        };
        let strings: [&[u8]; 5] = [b"http://www.example.com/a"; 5];
        let mut room = Room::new(&strings);
        let mut left = u64::MAX;
        let mut answers = [Captures::default(); 1];
        let one = &strings[..1];
        regex
            .find_batch_from(one, 8, &mut room.scratch, &mut answers, &mut left)
            .unwrap();
        replacing.length(one, &answers, &mut left).unwrap();
        let one = u64::MAX - left;
        let mut by = |budget| calls(&mut Plain, &form, &strings, &mut room, budget).unwrap();
        assert_eq!(by(None), took(1, 0, 0));
        assert_eq!(by(Some(5 * one)), took(1, 0, 0));
        assert_eq!(by(Some(one)), took(5, 0, 0));
        assert_eq!(by(Some(2 * one + 1)), took(3, 0, 0));
        assert_eq!(by(Some(1)), took(5, 0, 5));
        by(None);
        let written = b"http://w<ww>.example.com/a".repeat(5);
        assert_eq!(&room.buffer[..written.len()], written);
        let today = Form { start: 0, ..form };
        let mut by = |budget| calls(&mut Plain, &today, &strings, &mut room, budget).unwrap();
        assert_eq!(by(Some(1)), took(6, 0, 5));
        given_up_among_answered(1);
    }

    /// Every match by a budget of a call. Without one, or with the steps
    /// of the whole batch, one call. With the steps of one string's
    /// sizing, a call for each string, each with a new budget and its
    /// write with another, as the sizing leaves none. With one step, every
    /// string given up after one call, as the first string of each spent
    /// a whole budget alone. A string past its own budget is given up and
    /// the others answered; the calls of several batches add up.
    #[test]
    fn a_budget_of_every_match() {
        let regex = Regex::new("[0-9]+").unwrap();
        let replacing = Replacement::new(r"<\&>");
        let form = Form {
            regex: &regex,
            replacing: Some(&replacing),
            start: 3,
            every: true,
        };
        let strings: [&[u8]; 4] = [b"a1b22c333"; 4];
        let mut room = Room::new(&strings);
        let mut left = u64::MAX;
        let mut length = 0;
        replacing
            .replace_every(
                &regex,
                strings[0],
                3,
                &mut room.scratch,
                &mut left,
                |piece| {
                    length += piece.len();
                },
            )
            .unwrap();
        let one = u64::MAX - left;
        let mut by = |budget| calls(&mut Plain, &form, &strings, &mut room, budget).unwrap();
        assert_eq!(by(None), took(1, 0, 0));
        assert_eq!(by(Some(4 * one)), took(1, 0, 0));
        assert_eq!(by(Some(one)), took(4, 0, 0));
        assert_eq!(by(Some(1)), took(4, 0, 4));
        // The last string written, from the fourth character, as
        // `regexp_replace('a1b22c333', '[0-9]+', '<\&>', 4)` with `g`.
        assert_eq!(&room.buffer[..length], b"a1b<22>c<333>");

        let late = Regex::new("x{100}z|x").unwrap();
        let x = vec![b'x'; 1000];
        let strings: Vec<&[u8]> = [&x[..], b"xx", b"y"].repeat(50);
        let form = Form {
            regex: &late,
            replacing: Some(&replacing),
            start: 0,
            every: true,
        };
        let mut room = Room::new(&strings);
        assert_eq!(
            calls(&mut Plain, &form, &strings[..3], &mut room, None).unwrap(),
            took(1, 1, 0)
        );
        let all = tally(
            &mut Plain,
            &form,
            &strings,
            &mut room,
            Some(1),
            Instant::now(),
        )
        .unwrap();
        assert_eq!(
            all,
            Tally {
                batches: 3,
                calls: 150,
                most: 64,
                past_own: 0,
                past_ascii: 0,
                past_call: 150,
            }
        );
    }

    #[test]
    fn the_median_is_the_middle_reading() {
        assert_eq!(median(vec![5, 1, 4, 2, 3]), 3);
    }

    /// The lines of a pattern's compilings: what a real compiling gave,
    /// the memory a taken pattern holds or the crate's refusal; the
    /// medians of the readings after the first, the least and the most
    /// cycles, and each reading with its core.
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
        let memory = Regex::new("a+").unwrap().memory_usage();
        assert!(memory > 0);
        let what = format!(
            "by {:?}, {}",
            r"\1",
            outcome("a+", options(false, None, None))
        );
        assert_eq!(
            compiled("a+", &what, &reading(900, 99, Some(1)), &readings, 2),
            format!(
                r#""a+" by "\\1", taken, holding {memory} bytes:
  compiling    200 cycles and 80 instructions, the medians; cycles from 100 to 300
  the readings, cycles: 900 (core Some(1)) to warm up, then 300 (core Some(4)), 100 (core Some(5)), 200 (core None); 2 blocks run again"#
            )
        );
        assert_eq!(
            outcome(r"a\w", options(true, None, None)),
            "refused: a class whose characters are not given at byte 1 of the pattern"
        );
    }

    /// The classes of `pg_c_utf8`, read from the gate's file as `count
    /// --classes` reads them.
    fn classes_of_pg_c_utf8() -> crate::classes::ClassFile {
        let path = crate::root().join(crate::classes::kept("pg_c_utf8"));
        crate::classes::read(&path).unwrap()
    }

    /// How a count's calls are made, by `classes` and no case.
    fn by_classes<'a>(filter: bool, classes: Option<Classes<'a>>) -> Calls<'a> {
        Calls {
            replacement: (!filter).then_some(r"\1"),
            start: 0,
            every: false,
            budget: None,
            cases: None,
            classes: classes.map(|classes| ("pg_c_utf8", classes)),
            ascii: None,
        }
    }

    /// The classes given reach the compiling of a count, of its calls and
    /// of its steps, with the groups and as a filter: `\w` matches `é` by
    /// those of `pg_c_utf8`, and is refused with no class given.
    #[test]
    fn the_classes_reach_the_compiling() {
        let file = classes_of_pg_c_utf8();
        let given = crate::classes::given(&file.classes).unwrap();
        let mut scratch = vec![0; Regex::scratch_words(8)];
        for filter in [false, true] {
            let word = regex(r"\w", by_classes(filter, Some(given)).options(r"\w")).unwrap();
            let found = word.find("é".as_bytes(), &mut scratch, &mut { u64::MAX });
            assert_eq!(found.unwrap().get(0), Some(0..2), "{filter}");
            assert!(regex(r"\w", by_classes(filter, None).options(r"\w")).is_err());
        }
    }

    /// The readings of a pattern with bounds of a word: `alnum` over ASCII
    /// alone is the letters and digits of ASCII of the file of
    /// `pg_c_utf8`, and none of an `alnum` of ASCII alone, as of `C`. Given
    /// so beside the classes of `C`, with the groups and as a filter,
    /// `\yphoto\y`, whose bounds alone read `alnum`, is compiled by it and
    /// gives up `é photo`, which the classes of `C` alone answer, while
    /// `\y\w+\y`, which reads `alnum` past ASCII, is compiled by the classes
    /// of `C` and answers it; the line of the classes says so.
    #[test]
    fn alnum_over_ascii_for_the_bounds_alone() {
        let file = classes_of_pg_c_utf8();
        let letters = vec![('0', '9'), ('A', 'Z'), ('a', 'z')];
        let alnum = crate::classes::alnum_over_ascii(&file.classes).unwrap();
        assert_eq!(alnum, letters);
        assert_eq!(
            crate::classes::alnum_over_ascii(&[("alnum", letters.clone())]),
            None
        );
        let c = Classes::new()
            .with(pg_regex::Class::Alnum, &letters)
            .unwrap();
        let ascii = Classes::new()
            .with_ascii(pg_regex::Class::Alnum, &alnum)
            .unwrap();
        let mut scratch = vec![0; Regex::scratch_words(16)];
        let hay = "é photo".as_bytes();
        for filter in [false, true] {
            let alone = by_classes(filter, Some(c));
            let calls = Calls {
                ascii: Some(ascii),
                ..by_classes(filter, Some(c))
            };
            let photo = r"\yphoto\y";
            let found = regex(photo, alone.options(photo))
                .unwrap()
                .find(hay, &mut scratch, &mut { u64::MAX });
            assert_eq!(found.unwrap().get(0), Some(3..8), "{filter}");
            let found = regex(photo, calls.options(photo))
                .unwrap()
                .find(hay, &mut scratch, &mut { u64::MAX });
            assert_eq!(found, Err(CallError::GaveUp), "{filter}");
            let words = r"\y\w+\y";
            let found = regex(words, calls.options(words))
                .unwrap()
                .find(hay, &mut scratch, &mut { u64::MAX });
            assert_eq!(found.unwrap().get(0), Some(3..8), "{filter}");
            assert_eq!(
                calls.reading(),
                ", by the classes of pg_c_utf8, alnum over ASCII alone where a pattern's bounds alone read it"
            );
            assert_eq!(alone.reading(), ", by the classes of pg_c_utf8");
        }
    }

    /// The tries of `--compile`: by classes, the step's first try with no
    /// class given, which refuses `\w`, then the try with them, which
    /// takes it; with no class, the one try.
    #[test]
    fn the_first_try_then_the_classes() {
        let file = classes_of_pg_c_utf8();
        let given = crate::classes::given(&file.classes).unwrap();
        let with = by_classes(false, Some(given));
        let tries = with.tries(r"\w");
        let taken: Vec<(bool, &str)> = tries
            .iter()
            .map(|&(options, which)| (Regex::with_options(r"\w", options).is_ok(), which))
            .collect();
        assert_eq!(
            taken,
            [
                (false, ", the step's first try, with no class given"),
                (true, "")
            ]
        );
        let without = by_classes(false, None);
        let tries = without.tries("a+");
        assert_eq!(tries.len(), 1);
        assert!(Regex::with_options("a+", tries[0].0).is_ok());
        assert_eq!(tries[0].1, "");
    }

    #[test]
    fn the_crate_takes_the_patterns_of_the_plan() {
        for pattern in PATTERNS.iter().chain([&TURNS]) {
            assert!(Regex::new(pattern).is_ok(), "{pattern:?}");
        }
    }
}

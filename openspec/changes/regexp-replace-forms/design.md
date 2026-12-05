## Context

The capability regexp-functions computes `regexp_replace(text, text,
text)`, the filters `~`, `!~` and `regexp_like`, `regexp_match`, its
subscript and `substring` by a pattern with the crate `pg-regex`
([its design](../../specs/regexp-functions/design.md)). The pieces this
change builds on:

- the **step** of a replacement in `kernels/regexp.c`, a value
  registered by the OID of its function, which reads the string column
  in the bytes form where the input offers it, and a pattern and a
  replacement that are **scalars**, evaluated again for each batch;
- the **cache** of compiled patterns, whose entry is found by the
  collation, the **use** of the pattern (a filter, a match or a
  replacement), the pattern and the replacement; the core's function
  computes an entry's first `tessera.regexp_compile_rows` rows before
  the crate compiles it, so that the core raises its errors first;
- the **find** and the **write** of `tessera-capi`: the find puts the
  answer of each string of a word of 64 rows into the compiled value's
  room of 64 answers and gives the length of all the results; the write
  writes them into a buffer the step gives of that length;
- the **rows of the core**: the call's own core function, called a row
  at a time through a call frame of the step's own, of three arguments
  at most, in a scratch context reset after each row;
- the crate's `Regex::find_batch`, the first match of each string from
  its start, whose steps stay within the bytes times a constant of the
  pattern, and `Replacement::length` and `write` over those answers.

Tessera's compiler of expressions, `runtime/expr.c`, takes a call of
one to three arguments (`MAX_ARGS`, `docs/expr.md`). A call of more is
not a supported expression: the batch node computes the whole
expression by the core's interpreter, a row at a time.

The core's functions, in `src/backend/utils/adt/regexp.c` and
`varlena.c`:

- `regexp_replace(text, text, text, text)`, OID 2285, is
  `textregexreplace`. Flags that begin with a digit raise
  `invalid_parameter_value`, 22023, with a hint to cast the fourth
  argument to an integer. Then `parse_re_flags` reads them: `g` sets
  `glob` and no flag of compiling; `i`, `n`, `x` and the others set or
  clear flags of compiling; `c`, `s` and `t` clear flags that are clear
  already; any other character raises 22023, "invalid regular
  expression option". It replaces with a start of 0 and `n` of 0 for
  `g`, else of 1.
- `regexp_replace(text, text, text, int4, int4, text)`, OID 6251, is
  `textregexreplace_extended`; without flags, OID 6252, and without `N`
  and flags, OID 6253, run the same C. A start below 1 raises 22023,
  `invalid value for parameter "start"`, and an `N` below 0 the same
  for `n`; then the flags are read. An `N` given wins over `g`;
  without it, `n` is 0 for `g`, else 1. It replaces with `start - 1`.
- All four are strict: a `NULL` argument gives `NULL`, which Tessera's
  consumer folds for a scalar.
- `replace_text_regexp(string, pattern, replacement, cflags,
  collation, search_start, n)` turns the string into 4-byte
  characters, a string past 268 435 454 bytes failing there; compiles
  the pattern with `cflags`, adding `REG_NOSUB` where the replacement
  names no group; then, while `search_start` is not past the string's
  length in characters, searches from it (`pg_regexec`). It counts each
  match; for `n` above 0 it passes the matches before the `n`th, then
  replaces that one and stops; for 0 it replaces each. A replacement
  copies the text before the match and appends the replacement. The
  next search begins at the match's end, one character further after
  an empty match. The text after the last replaced match is copied. It
  checks for interrupts once a match.
- `pg_regexec` from a place finds no match when the place passes the
  string's length, and `^` matches only at the string's start: an
  automaton's start state at a place inside the string is chosen by
  the character before it (`rege_dfa.c`), so a pattern tied by `^`
  matches once at most, at 0.
- `regexp_instr(string, pattern, start, N, endoption, flags,
  subexpr)`, `regexp_count`, `regexp_substr`, `regexp_matches` and the
  splits find the matches after the first by the same loop
  (`setup_regexp_matches`).
- The errors of the start, of `N` and of the flags are raised before
  the pattern is compiled, at each row the core evaluates, so a query
  that evaluates no row raises none.

## Goals / Non-Goals

**Goals:**

- The core's results and errors for the four forms of
  `regexp_replace` with flags that are empty or `g`, a start and `N`,
  computed by the crate where it applies, with the rules of the
  capability: the first rows to the core, the cache's bound, no memory
  taken by a call over a word.
- Every match of a string within the crate's bound of work.
- Fewer cycles than the core's functions for these forms, and no
  change for `regexp_replace(text, text, text)`, counted by the
  measurement plan.

**Non-Goals:**

- Flags other than `g`; `i` is the change `regexp-case-insensitive`.
- `regexp_count`, `regexp_instr`, `regexp_substr`, `regexp_matches` and
  the splits, which `regexp-more-functions` takes; they will read the
  matches after the first as this change reads them.
- A replacement that names no group compiled without the groups (see
  "What we do not do").

## The whole

```
 a batch of the input
   │  the column: bytes form or Datum values; the pattern, the
   │  replacement, the flags, the start and N: scalars, evaluated
   │  for each batch
   ▼
 the step of a replacement (kernels/regexp.c)
   │
   ├─ flags neither empty nor g, a start below 1, ──┐
   │  an N below 0, no collation, not UTF-8         │
   ├─ the cache: (collation, a replacement,         │
   │   pattern, replacement), as for regexp_replace │
   │   of three arguments                           │
   │     the core's first rows, or refused ─────────┼─► the core's
   ├─ the setting tessera.regexp_call_budget, read │   function of
   │   once a call of the step                      │   the call, a
   ├─ for each word of 64 rows, a turn of the loop  │   row at a time
   │   "regexp word" before each call of the crate, │
   │   each call within the budget:                 │
   │   a start of 1 and N of 1: the find and the    │
   │     write, as today                            │
   │   else, one scratch area kept through both:    │
   │   tess_text_regexp_find_from(start - 1, N)     │
   │     N of 1: the first match, the strings in    │
   │       parts of 1, 1, 2, 4 and on, kept in the  │
   │       compiled value                           │
   │     N of 2 or more: the Nth match of each      │
   │       string, kept in the compiled value       │
   │     N of 0: the length of every match replaced │
   │   the rows a call did not finish: the turn,    │
   │     and a new call from the first of them;     │
   │     a string no whole budget finishes alone,   │
   │     or past its own budget ────────────────────┤
   │   tess_text_regexp_write_from(start - 1, N,    │
   │     the budget, the length), over the rows     │
   │     the find answered: from the kept answers,  │
   │     or every match found again as it writes;   │
   │     C makes the text values                    │
   └─ builds with assertions: each row against the core's function

 the crate, for one string
   Regex::matches(string, start, scratch, budget)
     │  the byte where the start's character begins
     ▼
   next_match: the leftmost start at or after the place, from the
     │  literals, or from one walk back from the end, made once,
     │  that marks every start in the scratch area
     ▼
   the longest end: the candidate's own walk, within the one walk
     │  of the string the candidates share, or a walk forward from
     │  the mark, charged to the budget of the walks; and the
     │  division of the match, as for the first match
     ▼
   the next place: the match's end, one character further after an
   empty match, none past the end; the call's budget spent:
   BudgetSpent; the string's own: GaveUp

 the crate, for the first match of a batch from a start
   Regex::find_batch_from(strings, start, scratch, answers, budget)
     │  for each string, the byte where the start's character begins
     ▼
   the search of find_batch from that byte: the first match, as
   next_match gives it, with no marks kept for a next search
```

## Decisions

### The calls taken

Registered as values of `text`, strict, read in the bytes form, under
a deterministic collation (`TESS_FUNCTION_DETERMINISTIC_COLLATION`), a
column first and the other arguments scalars:

- `regexp_replace(text, text, text, text)`, OID 2285;
- `regexp_replace(text, text, text, int4)`, OID 6253;
- `regexp_replace(text, text, text, int4, int4)`, OID 6252;
- `regexp_replace(text, text, text, int4, int4, text)`, OID 6251.

The step turns each call into the crate's start, the characters before
the first search, and `n`, the match to replace or 0 for every one:

- 2285: empty flags, start 0 and `n` 1; `g`, start 0 and `n` 0;
- 6253: `start - 1` and 1;
- 6252: `start - 1` and `N`;
- 6251: `start - 1` and `N`, where the flags are empty or `g`, which
  `N` overrides, as in the core.

Left to the core's function, a row at a time inside the step, with no
entry of the cache, as a call without a collation is: flags of any
other text, `i`, a flag the core refuses, flags that begin with a
digit, the letters the core reads as no change, `c`, `s` and `t`, and
`g` twice among them; a start below 1; an `N` below 0. The core checks
them before it compiles the pattern, so it raises its errors at the
first row it evaluates and none without a row. A flag, a start or an
`N` that is a column makes a call of two columns, which the compiler
leaves to the core, as it leaves a pattern that is a column. A `NULL`
scalar is folded by the consumer, as the forms are strict.

Refused:

- **The letters that change nothing, `c`, `s`, `t` and `g` twice,
  taken.** The step would parse flags, a copy of the core's static
  `parse_re_flags`, for flags few queries write.
- **`i`.** Matching without regard to case needs the crate's folding of
  case; the change `regexp-case-insensitive` brings it.
- **The flags decided by the planner where they are a constant.** The
  flags of a parameter of a generic plan are known only when a batch
  comes. The step reads them for each batch, as it reads the pattern;
  a call with `i` computes its rows inside the batch step, as the rows
  of a refused pattern are.

### The flags, the start and N for each batch

The step reads the flags' bytes, the start and `N` from the call's
scalars before it looks up its entry, a comparison of a few bytes a
batch; `regexp_replace(text, text, text)` has none, and its call goes
to the find of today past them. A start of 1 and an `N` of 1 are the
form without flags: the step calls the find of today, whose call over
a batch keeps its check of a literal every match holds over sixteen
strings. Every other start and `N` go to the find from a start. There
an `N` of 1 is the first match from the start, which the crate finds
for a batch of strings at once, as the find of today does from the
first character; an `N` of 2 or more, and every match, are searched a
string at a time.

### The cache: one use with regexp_replace of three arguments

Was: three uses, a filter, a match and a replacement. Will be: the
same three. The core compiles the pattern of each form with
`REG_ADVANCED` for empty flags and for `g`, as `g` sets no flag of
compiling, and adds `REG_NOSUB` by the same rule of the replacement;
the start and `N` are arguments of the search. So the forms compile the
pattern exactly as `regexp_replace(text, text, text)` does, and share
its use, "a replacement", its entries, their first rows and their
compiled values. A flag that changes the core's compiling, as `i`,
adds a use with the change that takes it.

Refused:

- **A use for each form, or for `g`.** The same compiled value twice
  in the cache's bound, and its first rows by the core twice, for
  calls the core compiles alike.
- **The start and `N` in the key.** They change no compiling.

### The crate: the matches of a string one after another

The crate gains a search from a place inside a string and the step
past a match, as the roadmap's entry asks: `^` still marks the string's
start, an empty match steps one character, and the start counts
characters. The rules live in the crate's documentation; the API:

```rust
impl Regex {
    /// PostgreSQL's matches of `haystack` one after another, from
    /// its character `start` on, 0 for the first.
    pub fn matches<'a>(
        &'a self,
        haystack: &'a [u8],
        start: usize,
        scratch: &'a mut [u64],
        budget: &'a mut u64,
    ) -> Matches<'a>;

    /// As today, within `budget` steps, which it lessens: the count
    /// of strings answered, from the first; the rest not finished.
    pub fn find_batch(
        &self,
        haystacks: &[&[u8]],
        scratch: &mut [u64],
        answers: &mut [Captures],
        budget: &mut u64,
    ) -> Result<usize, CallError>;

    /// The first match of each string from its character `start` on,
    /// as `matches` gives it, within `budget` steps as `find_batch`.
    pub fn find_batch_from(
        &self,
        haystacks: &[&[u8]],
        start: usize,
        scratch: &mut [u64],
        answers: &mut [Captures],
        budget: &mut u64,
    ) -> Result<usize, CallError>;
}

/// The state of a string's search: its place, its own budget, the
/// call's budget it lessens, the marks of the starts in the scratch
/// area. Owns no memory.
pub struct Matches<'a> { /* private */ }

impl Matches<'_> {
    /// The next match with its groups; `None` after the last;
    /// `CallError::ScratchTooSmall` before any walk,
    /// `CallError::BudgetSpent` when the call's budget runs out, or
    /// `CallError::GaveUp` past the string's own budget, and then the
    /// same at every later call.
    pub fn next_match(&mut self) -> Result<Option<Captures>, CallError>;
}

#[non_exhaustive]
pub enum CallError { /* as today */, BudgetSpent, GaveUp }
```

- The start counts characters: the first search begins at the byte
  where the character `start` begins, counted as UTF-8 is read, a byte
  that does not continue a character beginning one. A start at the
  string's count of characters searches once, at its end; past it,
  there is no match.
- Each match is the leftmost start at or after the place and the
  longest match there, divided among the groups as `find_batch` divides
  the first match. `^` ties a match to the string's start alone, `$`
  to its end.
- The next place is the match's end; after an empty match, the byte
  past the character there, one to four bytes, one byte where the bytes
  are not UTF-8; no place past the string's end.

How a search from a place works, in `search.rs`:

- The literals a match begins with are searched from the place, as
  they are from 0 today, and the walks from their possible starts
  share, over all the searches of the string, the budget one search has
  today, one walk of the string. A literal every match holds is checked
  once, from the start's byte, for the string.
- Where the walk back from the string's end would give the start, or
  that budget is spent, the walk back is made once for the string, down
  to the place of the search that needs it, and marks every position
  where a match starts in the scratch area; that search and every later
  one take the first mark at or after their place. A division clears
  and marks the bits of its own piece, its end among them: the search
  saves the word of that end before the division, and puts it back
  after, as the marks at and past the end lie in it and no search reads
  its bits below the end. An empty match may be marked inside a
  character, but an empty match then starts at the place too, which
  comes first.
- The end comes, as today, from the candidate's own walk where that
  walk reached it, within the one walk of the string the candidates
  share, or from a walk forward from the start the marks gave, charged
  to the budget of the walks (see "The bound of every match").

Why a call that gives `Result<Option<Captures>, CallError>` and not an
`Iterator` of results: an iterator that repeats its error after a
string is given up makes `flatten`, `filter_map(Result::ok)` and
`count` never end, and `map_while(Result::ok)` or `take_while` end
silently, as if the string had no more matches; one that gives its
error once and ends lets `nth` or `skip` pass over it the same way. A
hang or a wrong answer that no type shows. Here the caller meets the
error at each step and has no adapter to lose it in.

Why one string at a time and not a batch: a string of `n` bytes has up
to `n + 1` matches, so a call over a batch would need room for an
unbounded number of answers, which a call cannot take; the state of
one string's search lies on the caller's stack. The cost is a call a
match, which needs no setup but the walk's start state. `find_batch`
stays for the first match of a batch, and `find_batch_from` gives the
first match of a batch from a start.

Why a search of the first match from a start apart from `matches`:
`regexp_replace` with a start and without `g` asks the first match
alone. Through `matches` each string paid the setup of a search of
every match: the walk back that marks every start, the clearing of
the words of the marks and the look up them, a check of the budget
before each unit, a call a string and a sizing a string. Over the
family's addresses that was some 1 250 instructions a row more than
the first match of `find_batch` over the same strings, which brought a
start of 9 to the core's cycles. `find_batch_from` is the search of
`find_batch` from the byte of the start: for each string, the count of
the characters before the start, a step a byte it passes, then the
same units from that byte, the leftmost start found by the walk back
down to it, with no mark. Its first match is the first `next_match`
gives, as the property tests and the corpus check. Its bound is
`find_batch`'s grown by a step a byte of the strings, and it checks
the budget once where what is left covers that, as `find_batch` does.
`^` has no match from a start past 0, and from 0 the call is
`find_batch` itself.

The place of a search is a type of its own, the first byte or a
character, so that the search of the first byte keeps its code: the
place there is a constant, and `find_batch`'s walks are those of
before, instruction for instruction. The search from a character is a
call a string, also where the budget covers the batch: inlined into
the loop over the strings, which then holds the character, its walks
kept four of their values on the stack, a load each a byte. Out of
line its walks are as short as `find_batch`'s.

Why the start in characters: PostgreSQL counts every start so, in
`regexp_replace`, `regexp_instr`, `regexp_count` and `regexp_substr`;
the crate tells characters from bytes as it reads UTF-8, and a start in
bytes could fall inside a character.

The same call serves the functions that read the matches after the
first: `regexp_count` counts them, `regexp_instr` and `regexp_substr`
take the `N`th, the splits and `regexp_matches` take every one.

Refused:

- **`find_batch` widened with a start and `N`.** It gives the `N`th
  match, not every match, and each later function would need a call of
  its own.
- **A search from a byte place, the loop left to the caller.** The
  bound over every match needs the steps of the walks counted across
  the searches, which only the crate sees, and the marks of the starts
  kept between them.
- **An `Iterator` of results**, as above.
- **`find_batch` given a start.** Each caller of the first match from
  the first character would pass a start of 0 and pay its branch; a
  method of its own leaves `find_batch`'s code as it is.
- **The first match from a start by `matches`, a string at a time**,
  as above: the marks and a check before each unit, for an answer that
  needs neither.

### The bound of every match: budgets for each string

Was: a call's work grows at most as the bytes and the strings times a
constant of the pattern, for the first match. Will be: for every match
of a string of `n` bytes, at most `n + 1` times a constant of the
pattern, and of the replacement for `replace_every`; two budgets keep
it, past which the call gives the string up. The crate's documentation
states the bound and the budgets; this section is where the design
fixes them. They give the shape of a string's work; the budget of a
call, a setting, bounds the work of all the strings of a word ("The
budget of a call: a setting").

Every match is a sequence of up to `n + 1` searches. Its work has four
parts:

- **The starts**: the literals' scans over parts of the string that do
  not overlap, the walks from their possible starts within one walk of
  the string over all the searches, and the marks made once: a few
  walks of the string.
- **The divisions**: each match pays a whole division. Over a piece of
  `b` bytes, each concatenation of the tree clears the words of the
  piece, `b / 64` and one or two, and walks it two or three times, each
  walk `b` steps and two at most; the concatenations inside take
  smaller pieces of it. The matches do not overlap, so over a string of
  `k` matches a concatenation costs at most some `3 * n + 6 * k` steps
  and `n / 32 + 4 * k` words: a constant times the bytes the matches
  consume, and a constant times the matches, `k` at most `n + 1`. The
  second part is the larger where the matches are short: 32 groups
  `y?(y?)` before an `x`, some 64 concatenations, cost some 5 steps and
  words each over a match of one `x`, some 320 a match and a byte of a
  string of `x`; over empty matches a little less.
- **The walks to the ends**, which can overlap: a walk forward from a
  match's start goes on past the match's end while a longer match may
  still follow, and can pass the starts of the next matches.
  `x[^y]*z|x` over `n` letters `x` has `n` matches of one `x`, and each
  walk reads to the string's end: `n * n / 2` steps. We know of no way
  that gives the longest end of every start in linear work with walks
  of a fixed number of automata. The core's engine does the same work
  there, and checks for interrupts once a match.
- **The replacement**, for `replace_every`: a step a match and one for
  each part of the replacement, its runs of text and its references to
  groups, whatever the parts give. A replacement of 4 000 bytes holds
  up to 2 000 references: `(x)(y*)` over a string of `x` with 2 000
  `\2` visits 2 001 parts a match and writes nothing.

The first two parts are bounded by `n + 1` times a constant of the
pattern, and get no budget of a string: the budget of a call bounds
them with the rest ("The budget of a call: a setting"). The last two
get a budget each:

- **The budget of the walks**: the walks forward from a start to its
  match's end, where the marks gave the start or a candidate's walk ran
  out before the end, share `(n + 1) * (4 * min(s, 16) + 4)` steps, `s`
  the pattern's size as the limits of `Regex::new` measure it: a
  character, a `.` or a bracket expression one, a quantified part its
  size times its upper count, or one more than its lower count without
  one, a group, a concatenation and a `|` the sum of their parts. A walk
  is charged its steps, the bytes it reads and the step at its end, and
  nothing for its start: the fixed part of a match is in the bound, not
  in the budget, so `n + 1` empty matches of `x*`, a step each, stay far
  within it. Why this formula: a pattern without `*`, `+` or `{m,}` has
  matches of at most `s` characters, at most `4 * s` bytes. A walk reads
  them, then a byte more, where the automaton shows the match a byte
  late, and a last one, where it meets the dead state, or the step at
  the string's end: `4 * s + 2` steps at most, which the allowance of a
  match, `4 * min(s, 16) + 4`, covers for `s` up to 16, and a match of
  each byte at most `n + 1` times. So any such pattern up to a size of
  16 stays within the budget whatever its overlaps; over ASCII, where a
  walk takes `s + 2` steps at most, any such pattern up to a size of 66,
  a bound that suffices, not the largest. A pattern with `*`, `+` or
  `{m,}`, or a bounded one larger than that, gives a string up only
  where its walks overlap past that allowance, that is where a long
  branch keeps a walk alive past a short match and fails late:
  `x[^y]*z|x` over some 40 `x` and more, or `x{100}z|x` over a long
  string of `x`, whose walks read 101 bytes for a match of one.
  `x{67}z|x` over a long string of `x` is the costliest walk the budget
  keeps: each reads 67 `x` and the one where `z` fails, 68 steps a match
  of one byte, within `68 * (n + 1)`. `.{100}|.` is not given up: its
  matches take 100 characters each, and only a tail shorter than that
  gives matches of one. The examples repeat a literal: a repeated `.`
  before a `z`, as `.{100}z`, is refused when it is compiled, as the
  automaton that finds the leftmost start must remember the places of
  every earlier `z` among the dots. The cap of 16 keeps the budget
  within 68 steps a byte; without it, a size of 10 000 would allow
  40 004. The walks of the candidates, from the literals a match begins
  with, are not charged to it, also where one reaches its match's end:
  they share one walk of the string over all its searches, so they add
  at most `n + 1` steps, which the bound counts among the starts, and
  cannot overlap past that. Nor is the one match of a pattern tied by
  `^`, whose walk is one walk of the string. So the budget charges the
  walks that can overlap without a limit: the bound holds, no string
  kept above is given up, and a pattern a step past its allowance is
  given up a little later than its walks alone would say: `x{68}z|x`,
  which reads 69 bytes a match of one, is kept over 1 000 `x`, the walks
  from its literals and the short walks of the tail making up for the
  step, and given up over 10 000.
- **The budget of the replacement**: `replace_every` charges each
  match its step and one for each part, and a string's matches share
  `64 * (n + 1) + p` of them, `p` the replacement's parts, 4 000 at
  most in Tessera, so that the replacement of one match always fits: a
  replacement of up to 63 parts never passes it, and one of more gives
  a string up only where its matches are many, those after the first
  taking more than `64 * n + 63` steps. 2 000 `\2` replace the one
  match of any string, and give up `(x)(y*)` over 1 000 `x` after 33
  matches.

Past either budget, the call gives `CallError::GaveUp` and the caller
leaves the string to PostgreSQL, where the same work can be cancelled.
So all the matches of a string stay within `n + 1` times a constant of
the pattern and of the replacement, and the contract's rule
"PostgreSQL's answer or a refusal" holds: a string given up gets no
answer of the crate. The count of steps over the corpus and the family
checks that none of their strings is given up, and the count tests
hold the patterns above to it.

The maintainer chose this way for back references on 2026-12-03: a
budget of work for each string, past which the string goes to the
core. This change makes the giving up of a string first, in the new
calls; back references will give strings up in `find_batch` too.

Refused:

- **A bound that grows with the matches, documented as such.** Work
  that grows as the square of a string: a value of 256 MB would hold a
  query for days, which the accepted bound A4 does not cover.
- **A budget of the walks that does not depend on the pattern**, as
  four times the string's length and one: `.{10}|.` over `abcdefghi`
  needs 54 steps where it would allow 40, so ordinary bounded
  repetitions beside a shorter branch would be given up.
- **The pattern's size without a cap.** It would keep every bounded
  pattern within the budget, but let a call walk up to 40 004 steps a
  byte that cannot be cancelled.
- **The divisions in a budget of a string too.** It would give up
  strings of many short matches of a pattern of many groups, whose work
  is linear; the budget of a call bounds them already.
- **A budget in `tessera-capi`.** It does not see the crate's steps;
  a count of the bytes past each search's place would give up common
  strings, as `[0-9]+` over digits among letters.
- **The states of the walks kept at each position**, so that the
  searches share them: memory a byte times the automaton's states.

### The budget of a call: a setting

The budgets of a string bound its work by its length, but a value of
256 MB can still hold a call for minutes ("Bounds and interrupts"), and
the first match of a pattern of 32 groups some 50 s, during which a
cancel waits. The maintainer asked on 2026-12-03 that a cancel take
effect within seconds, by a setting of a conservative budget, enough
for most queries, which the rare queries over huge strings with complex
patterns raise as they want. So every call of the crate over a word,
of every function of regular expressions, takes a budget of the
crate's steps from a setting; the budgets of a string stay as the shape
of its work.

- **The setting.** `tessera.regexp_call_budget`, an integer of at least
  1, in thousands of the crate's steps, so that a budget past the
  2 147 483 647 of an integer setting can be given; `PGC_USERSET`,
  defined in `nodes/module.c` beside `tessera.regexp_compile_rows`,
  before the prefix `tessera` is reserved, and named in the table of
  settings of `docs/nodes.md` as a second one that changes no plan. The
  step reads its value once a call of the step, through the address of
  the integer the nodes' module defines, which it finds by the name once
  a backend, by `find_option` of the core's `utils/guc_tables.h`: a
  `SET` takes effect at the next call, and a call reads a word of
  memory, where a lookup by the name and a parse of the value cost some
  40 instructions a row. Without the nodes' module, or while the name is
  a placeholder that a `SET` made before the module loaded, the step
  takes the default and looks again at the next call. Its default is
  125 506, some 125 million steps: a call over a word should end within
  about a second on the target machine, so the default is a second's
  cycles on that machine divided by the most cycles a step that the
  count finds on the costliest kinds of steps, the walks over pieces of
  a byte of the divisions, the parts of a replacement and the bytes of a
  walk, rounded down. The target platform is Linux on x86-64 (the
  roadmap's entry `linux-x86-support`), where nothing counts yet: the
  count is of the M5 Pro, and the default takes half of its second, a
  margin that the count on x86-64 of that entry checks. The count found
  at most 17.17 cycles a step, over 32 groups that may be empty matching
  at every byte, 17.1664 unrounded, with the M5 Pro's clock at 4.309
  GHz: 0.5 × 4.309 × 10⁹ / 17.1664 / 1000 gives 125 506. The comment of
  the setting in `nodes/module.c` turns the formula round for another
  clock, with the rounded 17.17: the budget takes the budget times a
  thousand times the cycles a step, over the clock, and a call adds at
  most one unit of work past it, the larger of a walk of its longest
  string and the replacement's longest literal piece; a walk costs some
  2 cycles a byte, some 0.12 s on the M5 Pro for the longest string the
  core takes. So a core of 3.0 GHz takes 0.72 s for the budget at the
  default, and its last unit up to some 0.18 s more, and half a second
  there is a budget of 87 361.
- **The steps and the units.** The units the budgets of a string already
  count: a byte a walk reads and the step at its end, a word of the
  scratch area a division clears or passes, a part of a replacement; and
  one more, a byte of a replaced string, which the sizing counts and the
  write copies, a step a byte in both, so that the copy of a string that
  does not match, as four of 240 MiB under `^x`, is charged as a walk of
  its bytes would be, and the write never needs more than its sizing
  took. The crate counts them in every build, as its tests count them
  today; the count under the feature `model` stays for the tests'
  bounds. A call's work is a sequence of **units**: a count of the
  characters before a start; a scan of the literals, or a check of a
  held literal or of the common start; a walk; the clearing of a
  division's words and its look down them; the clearing of the words of
  the marks of the starts and a look up them; the step of a string or of
  a match a replacement replaces, and the step of each part of the
  replacement, one step each; and the sizing, the copy or the giving of
  one piece of a replaced string, a step a byte. A unit is at most the
  larger of `n + 1` steps of one string of `n` bytes, 268 435 455 for
  the longest string the core takes, and the replacement's longest
  literal piece, 4 000 bytes at most in Tessera, whose replacement is
  4 000 bytes at most, and the replacement's length in the crate. The
  budget is checked before each unit and charged with its steps after
  it, so a unit starts only while some budget is left, and a call does
  at most its budget and one unit. A unit is charged what it did, not
  what it might have done: `^ab` over `axxx` costs the two steps of its
  walk, and a budget above a call's work answers all its strings. No
  check comes after a call's last step: a unit that may end a string's
  work without a step, a scan of nothing left of the string, a piece of
  no bytes or a look down with no word to pass, is not checked, so that
  a budget of exactly a call's work answers all its strings too.
- **One check where the budget covers the work.** A check before each
  unit is a load and a branch, and a way out of each walk and division;
  over short strings of many units it cost some 50 instructions a row
  of a match with two groups. Where what is left covers the most steps
  the units can take, known before they start, no unit could find the
  budget spent, so the crate checks once before them and charges each
  unit as before: `find_batch` before a batch of strings of at most 4
  KiB whose bound of work, which their lengths give (for each walk of
  the pattern a step a byte and one a string, and for each pass over the
  words a word for each 64 bytes of the strings together and one a
  string, the bound the crate documents and its tests hold), the budget
  covers, and `find_batch_from` before one whose bound, so grown by a
  step a byte of the strings for the count of the characters before
  the start, the budget covers;
  `Replacement::length` before a string, whose most steps it knows
  before it visits a part (its step and its parts, its bytes, the
  replacement's text, and the string again for each reference to a
  group), so that a string not covered is sized once, its units checked;
  and `write` before the call, its most steps a step a string and a part
  of each and a step a byte of its buffer. A piece past the buffer,
  which only a length other than the sizing's brings, ends the write
  there with no copy made again: the covered pass counts the steps of
  its units in a checked write's order, so it charges the steps before
  that piece and gives a checked write's error, the budget spent where
  they reach it, else the buffer too small. The bounds are counted past
  `usize`, a string's in `u128` and a batch's in `u64`, one past it
  covering nothing, so that a target of 32 bits gets no false cover. The
  answers, the steps and the strings finished are those of a check
  before each unit, and the bound of a call, its budget and one unit,
  holds as it was. The 4 KiB keep the bound's own error small: a search
  left unchecked over a string longer than its bound says, were the
  bound ever wrong, would pass the budget by some milliseconds at most.
  The search of a covered batch is a copy of its own with no check, out
  of line, and the checked search of a string is out of line too, a call
  a string only where the budget does not cover the batch: inlined
  together, or the checked one in the loop over the strings, the copies
  kept a walk's values on the stack, a load a byte more. The walk back
  that finds the leftmost start, whose values both copies held on the
  stack, two loads a byte more, is a function of its own too.
  Two walks, `forward_to_end` and `forward_within`, charge their steps
  from a plain start, where the others take it through `black_box`: in
  those two loops the compiler keeps no second index, and the start
  stays out of memory.
- **The crate.** `find_batch` takes the budget, `&mut u64`, which it
  lessens, and returns the count of strings it answered, from the
  first; `find` takes it too and gives `CallError::BudgetSpent` when it
  runs out, keeping `Result<Captures, CallError>`. `matches` takes the
  same budget and shares it among the strings of a call: when it runs
  out, `next_match` gives `CallError::BudgetSpent`, which says that a
  new budget may take the string again from its start, apart from
  `CallError::GaveUp`, a string past its own budget, which no budget of
  a call changes. `replace_every` takes it too, a part of a
  replacement a unit, so that a short string with a replacement of many
  parts is bounded as any other. `Replacement::length` and `write` take
  it too and charge a step a part the same way: `length` gives the
  length of the strings it measured and their count, from the first,
  the rest not finished; `write` takes the length found as an argument,
  as `write_from` does, in place of the `length` it calls today, checks
  the buffer against it before a byte, and each piece against the
  buffer as it copies it, so that it visits each part once and charges
  what the sizing before it charged, its parts and the bytes of its
  results, the sizing charging each byte it counts as the write charges
  each byte it copies. So the rows a find and its sizing accept always
  fit the write's budget, for the first match and for the `N`th.
  Given the length its sizing found, a buffer shorter than it is left
  untouched, as the crate's rule of errors asks; given another length,
  a part of the answer may be written before the error, never past the
  buffer. Its documentation says both, and the rule of errors in the
  spec of pg-regex gains the second case.
- **A row alone before the core.** The find of today searches the
  strings of a call by `find_batch`, which keeps its check of a held
  literal over the batch, and then sizes them by `length`; so the first
  row a call leaves unfinished may not have spent a budget alone, as
  `^x{15}` with ten `\&` over 64 strings of 15 `x`, whose sizing runs
  out after the batch's searches. A row goes to the core's function
  only when a call over that row alone leaves it unfinished: a call
  over several rows that leaves its first row unfinished is followed by
  a call over that row alone, and so is every later call of the word.
  A find whose searches spend the budget before it sizes any answers
  none, and a call over the rest after it would spend a whole budget on
  the same searches again, as 64 strings of 4 MB would some 30 times;
  one row a call from there wastes no budget. The find from a start
  searches and sizes its first string before any other, so a call that
  leaves its own first row unfinished has spent its whole budget on
  that row alone: that call is the call over the row alone, and the row
  goes to the core with no second call. For the first match it takes
  the strings in parts of 1, 1, 2, 4 and on, each part as many strings
  as those before it, searched and then sized: a call that runs out in
  a part throws away the searches of that part alone, at most as many
  strings as it finished. Each part is a search of its own, which drops
  the check of a held literal after 16 strings it refused none of, so a
  word of 64 strings may make that check on 48 of them, not 16.
- **A word in several calls.** When a call's budget runs out, the rest
  of the word does not go to the core. The entry point says which rows
  it did not finish, none at once where it answered every row, with no
  look over them; the step turns its loop, where a cancel takes
  effect, and calls the crate again from the first row it did not
  finish, with a new budget. Only a string that a whole budget does not
  finish alone, in a call over it alone, goes to the core's function,
  as a string past its own budget does. A call over several rows
  finishes a string, or is the last of the word over several rows:
  every call after it is over a row alone, which it finishes or gives
  to the core, so a word ends after as many calls as it has strings
  and one more at most. A find and its write are a pair over the rows
  of one call: the find's answers lie in the compiled value's room
  until its write, which takes as its rows the rows the find answered,
  and the next call of the word is a new pair. A find that answered no
  row has no write, as there is nothing to write, and so no turn
  before one.
- **A word's results within one allocation.** The bytes of the results
  of a word of `regexp_replace` are summed over its calls. When a
  call's results would bring the word's past the gigabyte one
  allocation holds, the rows of that call and the word's rows after it
  go to the core's function, and the rows of its earlier calls keep the
  crate's results, which are made. So the crate makes at most a
  gigabyte of results of a word's strings in place however many calls
  it takes, as when a word took one call and its results one buffer;
  a compressed or external value is a word of its own, as it was. A
  word whose strings each give a little but which gives more than a
  gigabyte in all, as nine strings of 115 MiB that do not match in
  calls of their own, still leaves its rows past the gigabyte to the
  core, which makes each in an allocation of its own. A limit checked
  a call at a time would keep such a word with the crate, its results
  past what one word's results could take before; the whole word to
  the core would throw away results already made.
- **Both passes of every match.** The find from a start and its write
  each take a new budget. The write redoes the find's work over the
  strings the find answered, so it does no more than the find did and
  stays within the same budget; were it to pass it, as it can only with
  arguments other than the find's, it fails with a status.
- **A check before each row of the core.** The loop of the rows of the
  core turns "regexp core row" before each row, so that a cancel waits
  for one row of the core's function, as it would in the core without
  Tessera, not for 64.
- **A check for interrupts before each call.** The step turns the loop
  "regexp word", `tess_loop_turn` of `tessera/runtime_loop.h`, before
  each call of the crate over a word, a resumed call, a write and a
  value unpacked as a column of one row among them, so that a cancel
  waits for one call at most, not for the words of a whole batch. The
  turn checks before it calls its injection point, so a cancel marked
  at one turn takes effect at the next: a cancel marked at the turn
  before a find ends the query at the turn before its write. The rules
  of bounded calls ask no turn of a loop bounded by a batch; this one is
  there for the budget's promise, and the suite `interrupt_loops`
  reaches it by its name.
- **A string past a whole budget.** A string goes to the core's
  function only where a whole new budget does not finish it alone: at
  the default of some 125 million steps, never one of up to some 25 MB
  under an everyday pattern of 2 to 5 steps a byte; a longer one may,
  as a replacement over 240 MiB whose search spends the budget before
  its sizing.
- **The work between two checks.** Tessera checks for interrupts
  before each call of the crate, before each row it gives to the core's
  function, before it unpacks each compressed or external value, and
  before it makes each row's result. Between two checks it does one of
  these at most:
  - (a) one call of the crate within its budget and one unit, its
    copies charged among its steps, with the zeroing of the write's
    buffer before it, a gigabyte at most;
  - (b) one row's work in the core's own function, which PostgreSQL
    does without a check the same way without Tessera: a
    `regexp_replace` with a start past the end turns the whole string
    into 4-byte characters with no check (`replace_text_regexp` in
    `varlena.c`); and, as the core's own work too, the unpacking of one
    compressed or external value, a gigabyte at most, whose
    decompressor checks nothing, as PostgreSQL unpacks it without
    Tessera;
  - (c) the making of one row's result: a text value, or the array of
    `regexp_match`, whose path copies each piece into a text value,
    then zeroes the array and copies the pieces again
    (`construct_md_array`), a gigabyte at most by the preflight below.

  (b) and (c) are bounded by the core's limits, not by the setting.
  Task 2.7 measures the longest of each at full size on the target
  machine, with the margin of a half, not scaled from a smaller string:
  for (a), a call at the default over the costliest kinds of steps, one
  walk and one copy over the longest string the core takes, and the
  zeroing of a gigabyte, by the mode `--copy` of `pg-regex-check
  count`; for (b), a row of the core's function over that string and
  the unpacking of a compressed value of a gigabyte, one statement each
  counted by pg_pmu on the bench cluster, as the family's cases are; for
  (c), the real path of the largest array the preflight lets pass, its
  pieces copied, the array zeroed and the pieces copied again, a query
  of `regexp_match` with 16 nested groups over a value just below 64
  MiB with Tessera on, counted the same way, whose cycles bound (c) from
  above as they hold the call of the crate too. The gate
  of about a second applies to (a) and (c); past it, the work stops for
  the maintainer. (b) is recorded as the core's own. The plan says
  "about a second" only as that count shows it.
- **The results made in C.** After a call of the crate the step makes
  each row's result: a text value of its replacement or its piece, or
  the array of `regexp_match`, which copies each group's piece, as the
  three full-length pieces of `^(((.*)))`. The step turns the loop
  "regexp results" before each row's result, so that a cancel waits at
  most for the making of one row's result, its text or its array. Before
  it makes the elements of an array, the step sums the size of the row's
  pieces as `construct_md_array` sums its elements, each piece with its
  header of 4 bytes and aligned as `text` is, then the array's header:
  past the gigabyte one allocation holds, the step raises the error the
  core would raise there, before a piece is copied: that of
  `construct_md_array`, `program_limit_exceeded` and "array size exceeds
  the maximum allowed", where the elements' sum passes it, and that of
  the allocation where only the header takes the whole past it. So a 128
  MiB string with 16 nested groups never copies 2 GiB first, as the
  core's own function would, and no row goes to the core for it: the
  result of one row is a gigabyte at most, some tenths of a second to
  copy.
- **The subscript too.** The core computes `(regexp_match(s, p))[n]` by
  building the whole array first, so it raises the array's error for
  every `n`, an `n` outside the array among them. The step of a
  subscript gives the piece from the bounds alone, so today it returns
  the piece, or `NULL` for `[0]`, where the core raises: over a string
  of 64 MiB of `x`, `^` and sixteen nested groups around `x*` then
  `y?$` give `NULL` by the crate and the core's error by the core. The
  difference is in the code since the subscript came; this change found
  it and fixes it, in a task of its own that needs no budget: the step
  of a subscript sums the size of the whole array as above, for every
  `n`, before it gives the piece, and raises the same error.
  `substring` keeps its path: `textregexsubstr` builds no array.
- **The size once a word.** No piece is longer than its string, so
  where an array of the word's longest string, each piece as long as
  that string, fits the limit, no row's array can pass it: the step
  checks that once for the word and sums no row's pieces, of an array
  or of a subscript, where the sum of each row cost some 47
  instructions a row of a subscript. A word where one could pass it
  sums each row's pieces as above, in the same order and with the same
  errors.

Refused:

- **The rest of a word to the core when a call's budget runs out.** A
  word of 64 strings of middle length, or the strings of the bytes form
  in place, which share one budget, would lose their last strings to
  the core's function at some twenty times the crate's cost, where the
  maintainer wants the core only for rare heavy cases; a new call costs
  a turn of the loop.
- **The setting for the new forms alone.** The maintainer's rule is
  general, and the first match of 32 groups over 256 MB holds a cancel
  some 50 s today.
- **A budget a batch, not a call.** A batch holds up to 16 words: a
  cancel would wait for sixteen budgets.
- **A check of the budget at each byte of a walk.** The walks are the
  crate's hot loops; a check before each unit costs an addition and a
  comparison a unit.
- **A unit admitted only where its upper cost fits the budget left.** A
  walk's upper cost is its piece and a step, so every string longer
  than the budget would go to the core even for `^x`, a cliff at the
  default, and a budget above the work done would not answer all:
  `^ab` over `axxx` takes 2 steps and would need 5.
- **Walks resumable in chunks**, which stop at each megabyte for the
  budget and continue in the next call: a state of a walk kept between
  calls, where the next call takes a string again from its start. If
  the count shows one unit past the threshold, the maintainer decides
  then.
- **A limit of time.** A clock read in the crate's calls, and strings
  given to the core by the load of the machine, which the tests could
  not hold.
- **PostgreSQL's flag of a pending interrupt passed to the crate**, as
  the calls in pieces of `tessera-core` read it. The crate is free of
  PostgreSQL and of Tessera; a budget of steps serves any caller and
  keeps its calls whole.
- **A budget in the step by the bytes of a word.** The step does not
  see the crate's steps; a pattern of many groups costs many steps a
  byte.
- **Coarser units, the work of a string charged as one unit.** A unit
  could then pass the bound of A4 over a long string with a long
  replacement; a check skipped only where the budget covers the work
  keeps the units and their bound.
- **The check made once a string of the search.** The bound of each
  string and the call of a copy out of line cost the short strings of a
  filter more than their checks, some 11 instructions a row.
- **The start of every walk charged without `black_box`.** The walks
  forward and back then keep a second index, an instruction more a
  byte.

### The replacement of every match

```rust
impl Replacement {
    /// The string `regexp_replace` returns for `haystack` with every
    /// match of `regex` from its character `start` on replaced,
    /// given to `emit` a piece at a time, in order.
    pub fn replace_every(
        &self,
        regex: &Regex,
        haystack: &[u8],
        start: usize,
        scratch: &mut [u64],
        budget: &mut u64,
        emit: impl FnMut(&[u8]),
    ) -> Result<(), CallError>;
}
```

The pieces are the bytes before the first match, those before the
start among them, the replacement of each match as `Replacement` reads
it for one match, the bytes between the matches, and those after the
last. The call charges the budget of the walks as `Matches` does, the
budget of the replacement (see "The bound of every match") and the
budget of the call, checked before each match's replacement is given;
after `CallError::GaveUp` or `CallError::BudgetSpent` the pieces given
have no meaning. A caller that
writes the string into memory of its own does it in two passes, one
that counts the bytes and one that copies them, each searching the
matches over the same scratch area. The crate writes no buffer of its
own here, so its rule that a call without room for its answer writes
nothing holds unchanged.

The `N`th match is one answer: the caller takes it by `next_match`,
`N` times, and replaces it by `Replacement::length` and `write`, as the
first match: the text before it kept, the earlier matches among it, the
replacement, the text after. That is PostgreSQL's rule for `N`.

Refused:

- **Room for every match of a word, searched once.** A string has up
  to a match a byte and one, and an answer takes some 530 bytes, or 16
  for the bounds of a match alone: room that grows with the bytes,
  needing a bound and a way for a word past it. The second search shows
  in the count first.
- **A buffer sized by a bound of the results, written in one pass.**
  The bound, the string, its length and one times the replacement's
  text, and its references to groups times the length, passes a
  gigabyte on long strings whose results do not.
- **`length_every` and `write_every` over the caller's buffer.** A
  write that finds too little room only once it has written part
  breaks the rule that it writes nothing, or searches three times.

### The entry points of a find from a start and of its write

```c
/*
 * As tess_text_regexp_find, for the matches searched from `start`,
 * the characters of each string before its first search, and of
 * them for match `n`, or for every match for 0, within `budget`
 * steps of the crate. The rows the call did not finish within the
 * budget go to word `word` of unfinished, and the rows whose string
 * passed its own budget to that of given_up; the results of neither
 * are counted, nor kept for the write.
 */
extern TessStatusCode tess_text_regexp_find_from(TessRegex *regex,
                                                 const TessTextArg *column,
                                                 const TessRowMask *rows,
                                                 uint32 word,
                                                 Size start,
                                                 Size n,
                                                 uint64 *scratch,
                                                 Size scratch_words,
                                                 Size budget,
                                                 Size *length,
                                                 TessRowMask *non_nulls,
                                                 TessRowMask *rest,
                                                 TessRowMask *unfinished,
                                                 TessRowMask *given_up,
                                                 TessStatus *status);
/*
 * The results of the rows the last tess_text_regexp_find_from of
 * regex answered, given as `rows` with the same column and word,
 * the same start, n and budget, a scratch area as the find's, and
 * the length it found, written as tess_text_regexp_write writes
 * them. A buffer shorter than `length`, or a short scratch area,
 * fails before a byte is written. The arguments are trusted to be
 * the find's: each piece is checked against buffer_len as it is
 * copied, so the call never writes past the buffer; with other
 * arguments it fails with a status where its results do not fit,
 * the buffer then undefined, and gives results of no meaning where
 * they do.
 */
extern TessStatusCode tess_text_regexp_write_from(const TessRegex *regex,
                                                  const TessTextArg *column,
                                                  const TessRowMask *rows,
                                                  uint32 word,
                                                  Size start,
                                                  Size n,
                                                  uint64 *scratch,
                                                  Size scratch_words,
                                                  Size budget,
                                                  Size length,
                                                  char *buffer,
                                                  Size buffer_len,
                                                  Size *ends,
                                                  TessStatus *status);
```

- For `n` of 1, the find takes the strings in parts of 1, 1, 2, 4 and
  on, each part as many strings as those before it: the first matches
  of a part by one `find_batch_from`, then their lengths by one
  `Replacement::length`, as the find of today does for the whole word,
  and the next part while the budget lasts. So a call that does not
  finish its first string has spent its whole budget on it alone, which
  the step reads so (see "The step"), and a call that runs out in a
  part throws away the searches of that part alone, no more than the
  strings it finished. A batch of every string at once could spend the
  budget on the searches of the others before the first is sized, and
  the first string alone, then all the others, could spend each later
  call's budget on searches it throws away, a row a call. A first match
  is never given up: its walk to the end is one walk of the string,
  within the string's own budget of walks.
- For `n` of 2 or more, the find takes each string's `n`th match by
  `next_match`, a string at a time.
- For `n` of 1 or more, the find keeps the answers of the strings it
  answered, in their order, in the compiled value's room of 64
  answers, as the find of today keeps its answers, and counts the
  length by `Replacement::length` over them. The write, given those
  rows, writes them from that room.
- For `n` of 0, the find counts each string's length by
  `replace_every`. The write checks the buffer against the length it is
  given before it writes a byte, then runs `replace_every` again over
  the strings of its rows, copying each piece where it fits within the
  buffer and failing where one does not.
- The rows the find answered are
  `selected & non_nulls & ~(rest | unfinished | given_up)`, word
  `word` of each mask: the step gives them to the write as its rows, so
  the write needs no mask of its own; for the find of today, without
  `given_up`, the same less that term.
  A word in several calls is several pairs of a find and its write,
  each over the rows of its own call ("The budget of a call").
- The length is the write's early check, so that a short buffer from
  the find's own length writes nothing, as the spec of the entry points
  asks; the check of each piece is what keeps the buffer, whatever the
  arguments. Neither the start nor `n` can be checked against the
  find's without state kept between the calls.
- Everything the write needs but the answers is an argument: the start,
  `n`, the budget, its rows, the length and the scratch area, which the
  step keeps alive from the find to the write. `TessRegex` keeps its
  room of 64 answers between the two calls, as today, and gains nothing.
- The room does not grow with the matches: the write of every match
  searches again. A call takes no memory: the state of a string's
  search lies on the stack, the answers in the compiled value's room,
  and the scratch area is the caller's, a bit a byte of the longest
  string, which the marks of the starts share with the divisions.
- `.github/entry-points.txt` gives both the class `batch`, one word of
  at most 64 strings, on the accepted bound A4, whose sentence names
  their work (see "Bounds and interrupts").
- `tess_text_regexp_find`, `tess_text_regexp_filter` and
  `tess_text_regexp_match` gain the budget and the mask `unfinished`
  the same way ("The budget of a call: a setting"); their one caller,
  the step, changes with them. `tess_text_regexp_write` gains a budget
  and the length the find found, which it checks against the buffer
  before a byte, writing each piece where it fits, as
  `tess_text_regexp_write_from` does; and its rows are the rows the
  last find answered, which the step passes, not the find's rows.

Refused:

- **`tess_text_regexp_find` and `tess_text_regexp_write` widened** with
  a start, `n` and a scratch area for the write as well. Every call of
  them changes, and the form without flags keeps `find_batch` with its
  check of a held literal over a batch; the maintainer chose the two
  new entry points on 2026-12-03.
- **The start, `n`, the rows answered and the length kept in
  `TessRegex`** for the write: hidden state between two calls, which a
  write with another scratch area would read wrong, and four words more
  in every compiled value.
- **A scratch area kept by the compiled value**: memory allocated
  outside a compiling, or a pointer to the step's scratch area, which
  the step frees after the find today.
- **Searching and sizing each string in turn in the find of today**,
  `find` and `length` a string at a time: the batch would lose
  `find_batch`'s check of a held literal dropped after sixteen strings,
  a scan of every string that query 29's pattern pays, for a rule that
  a call over the row alone keeps at the cost of a call in a rare case.
- **The rows given up or not finished in `rest`.** The step unpacks
  each row of `rest` and gives it to the crate again as a column of one
  row; a row not finished goes to a new call over the word, and a row
  given up to the core's function.
- **One mask for the rows not finished and the rows given up.** The
  step must tell a string a new budget may finish from one past its own
  budget, which no budget finishes.

### The step

`regexp_replace_evaluate` takes the five registered forms, the count of
a call's arguments checked by its function's OID. It reads the flags,
the start and `N`, and the setting of a call's budget; leaves the call
to the core where the crate does not apply; else, for each word, runs
pairs of a find and its write, the find and the write of today or the
find from a start and its write, each call after a turn of the loop
"regexp word" and within a new budget. After each find the step takes
the rows it did not finish and calls again from the first of them, over
that row alone, and each later row alone, once a call over several rows
has left its own first row unfinished; a row that a call over it alone
leaves unfinished, which a whole budget did not finish, and the rows
given up past their own budget go to the core's function. For the find
from a start the word's scratch area is taken before the find and freed
after its write, where today's step frees it after the find. A word with
a string longer than the core takes is computed by the rows of the core,
as today, and so are the rows of a replacement's word from the call
whose results bring the word's past a gigabyte on ("A word's results
within one allocation"). The rows of the core leave the word's other
rows as the crate set them, and turn the loop "regexp core row" before
each row they give to the core's function: the first rows of a pattern,
the rows given up, and the fallbacks, none of which checks for
interrupts today between rows. A compressed or external value is
unpacked and found as a column of one row, as today, by pairs of calls
of its own, each after a turn of the loop; the loop of such values turns
"regexp unpack" before it unpacks each, as PostgreSQL's decompressor
checks nothing, so that the making of one row's result and the unpacking
of the next value never fall between the same two checks. The steps of a
filter and of a match read the setting, turn the loop, call again for
the rows not finished and compute the rows a whole budget does not
finish the same way.

The rows of the core take up to six arguments: the frame's size, the
most arguments of a call the step computes. The core's function is the
call's own, `textregexreplace`, `textregexreplace_extended` or one of
its two other entries, with every argument. In builds with assertions
each row the crate computes is checked against it, so the check covers
the flags, the start and `N`; a row given up is the core's. The cache's
counts gain the rows given up, past a string's own budget or a whole
budget of a call, and the calls a word took, which the kernels' test
module reads; the two whole-word fallbacks of today keep no count.

### The compiler: calls of six arguments

Was: `MAX_ARGS` 3, so a call of more arguments goes whole to the
core's interpreter. Will be: 6, the most arguments of the forms. Each
step of a chain keeps a slot a scalar argument, and each evaluation a
slot an argument on its stack: three more of each. `docs/expr.md` says
one to six. The rule of `TESS_FUNCTION_SUBSCRIPT`, at most two
arguments of a flagged function's own, is a promise of the function's
description, which `regexp_match`, the one flagged function, keeps; the
limit of three also kept it, and no longer does. The compiler gains no
check of it: a check that no registered function can reach would have
no test.

Refused:

- **The core's limit, `FUNC_MAX_ARGS`.** Slots on the stack of every
  evaluation for no function that takes them.
- **Seven, for `regexp_instr`.** No call of this change takes seven;
  the change that takes `regexp_instr` raises it, which the corrected
  forecast names.
- **A list of arguments allocated for a call.** An allocation for each
  evaluation.

### The corpus, the model and the other checks of the crate

- A **world of every match**, made by `pg-regex-check`: the patterns of
  the world of replacements, one or two parts of `a` and `b` with `?`,
  `*` or none and groups that capture, with both anchors and without,
  over every string of up to three characters of `a`, `b` and `é`, from
  every start from 1 to two past the string's characters. For each, the
  bounds of every match and of its groups, asked of `regexp_instr(s, p,
  start, N, endoption, '', group)` for `N` from 1 until it gives 0, in
  bytes; and the strings `regexp_replace(s, p, r, start, 0)` returns
  for `[\&]` and `<\1>` from the starts 1 and 2. A file of its own, of
  some two megabytes, which CI makes again on each supported release
  and compares, as the others; the corpus grows from some 6.7 to some 9
  megabytes.
- The **list written by hand** gains lines of every match: starts on
  characters of two to four bytes, a start at the end and past it,
  empty matches between characters of several bytes and at the end,
  `^` and `$`, Q29's pattern over two addresses, digits among letters,
  each with `[\&]` replaced too.
- The **live comparison** searches its drawn patterns and strings for
  every match from drawn starts.
- The **model** gains every match: PostgreSQL's loop over its match
  from a place, `^` at the string's start, from the same parsed
  pattern; a property test compares the crate's matches and
  `replace_every` with it over drawn patterns, strings and starts.
- The **count of steps** gains the bound of every match and tests of
  it, with the strings the budgets keep and give up that "Tests"
  lists.
- The **test of allocations** searches every match and replaces every
  match, a string given up among them; the **fuzz target** searches
  every match from a drawn start over any bytes; the **snapshot** of
  the public API is made again.

### Bounds and interrupts

Without the budget of a call, the work of the crate on a value grows
with its length, and a value of up to 268 435 454 bytes, some 256 MB,
holds a call long. A4 states that a pattern of 32 groups walks such a
value up to some 190 times for its first match: some 5 * 10^10 steps,
50 s at a nanosecond a step. Every match costs more. Computed by the
crate's rules of counting, for such a value, per search:

- the budget of the walks, at most 68 steps a byte: some 1.8 * 10^10;
- the budget of the replacement, at most 64 steps a match and the
  4 000 parts of one replacement: some 1.7 * 10^10; without it, the
  example of `(x)(y*)` with 2 000 `\2` visits some 5.4 * 10^11 parts;
- the divisions, for each concatenation at most some 3 steps a byte
  and 6 a match, with their words: the costliest found, 32 groups
  `y?(y?)` before an `x` over a value of `x`, a match a byte, some 320
  steps and words a byte: some 8.6 * 10^10;
- the starts, a few walks of the value: some 10^9.

They meet in one pattern: the 32 groups `y?(y?)` before an `x`, then
a tail that may be absent and fails late, as `(?:x{60}z)?`, which keeps
each walk within its allowance, with a replacement of 63 `\1`: some 455
counted steps and words a byte, some 2.4 * 10^11 over the two searches,
some 4 minutes at a nanosecond a step. The maintainer refused minutes
on 2026-12-03: a cancel should take effect within seconds.

With the budget of a call, Tessera checks for interrupts before each
call of the crate over a word, before each row it gives to the core's
function, before it unpacks each compressed or external value, and
before it makes each row's result; between two checks it
does at most (a) one call of the crate within the setting's steps and
one unit, a unit at most the larger of 268 435 455 steps of the longest
string the core takes and the replacement's longest literal piece, its
copies charged among its steps, with the zeroing of the write's buffer
before it; (b) one row's work in the core's own function, or the
unpacking of one compressed or external value, as PostgreSQL does
both without a check without Tessera; or (c) the making
of one row's result, a gigabyte at most ("The work between two
checks"). The compiling of a pattern stays as A4 accepts it, a tenth of
a second. A string that a whole budget does not finish goes to the
core's function, a row of (b). The count of task 2.7 measures the
longest of each at full size on the target machine; the gate of about
a second applies to (a) and (c), and the plan says "about a second at
the default" only as the count shows it. The sentence of A4 in the
design of the open change `bounded-rust-calls`, or of the capability
bounded-calls if it is closed first, says so in place of its 50 s:
every call of `pg-regex` over a word within
`tessera.regexp_call_budget` and one unit, its copies counted, and the
zeroing of a write's buffer; one row of the core's function, or the
unpacking of one compressed or external value, as the core does both,
their times recorded without a gate; the making of one row's result
within a gigabyte; with the counted times; and the compiling within the
crate's limits.

The count of task 2.7 fixes the default ("The budget of a call: a
setting"): it counts the cycles a step of the costliest kinds over a
string of a million bytes, the cases above among them, with no budget,
and then checks the default it sets over the same strings and the
family's. A pattern the
crate refuses is replaced in the count by the largest of its shape that
it takes, as the 32 groups may be refused for the memory of building,
each of the 64 concatenations taking a share of it.

### The forecasts and the rules of the contracts

The forecast of `pg-regex`'s contract names "Flags such as `i`, `g` or
`n`. ... for `g` the call over a string", and for other functions "Its
new call, for the matches after the first ..., touches the search of the
match; not the parser, the automata, the tree or the division".
`Regex::matches`, `Matches::next_match` and `replace_every` are that
call; the search from a place is in the search of the match; the
parser and the tree do not change, and the rules by which the automata
and the division match do not change either. The budget of a call does
change their interfaces: the walkers of `automata.rs` take the budget
left and give its error, and `divide`, `in_order` and `below` in
`search.rs` check it before each unit and pass the error up, as
`find_batch`, `Replacement::length` and `write` do. The forecast does
not name a budget of work for each string, past which a call gives the
string up, nor its error, nor the budget of a call that `find_batch`,
the replacement and the new calls take, with the count of the strings
`find_batch` answered, nor that change of the walks' and the division's
interfaces.
That is a departure, the third over the boundary of the roadmap's entry
`pg-regex-boundary`, the third change of the crate's API that Tessera's
needs bring, which the entry says calls for the diagnosis again. So the
crate's task begins with it: each public item of the crate, the new ones
among them, whether a caller other than Tessera needs it, and whether
its rules name a caller's use rather than a rule of PostgreSQL or a call
shaped by Tessera's word of 64 rows. The start in characters, the next
search's place and `N` are PostgreSQL's rules; the budgets are the
crate's own bound, which any caller in a database needs; none names a
concept of Tessera. If the boundary has worn, the task stops for the
maintainer before anything is added; if not, the forecast is corrected
with the evidence to name a budget of work, for each string and for a
call, past which a call gives strings up, in the search of the match,
the interfaces of the walks and of the division, not their rules, the
replacement and the errors of a call, and the entry records the
departure and the diagnosis. The crate's rules keep their words:
"PostgreSQL's answer or a refusal" asks no answer of a string given up,
and "No memory in a call" holds for the new calls, whose test of
allocations joins its checks.

The forecast of regexp-functions names, for "the flags and the other
functions ..., such as `g` and the forms with a start and a count":
"answers the crate does not give yet, as every match of a string, its
API and corpus; the steps and the entry points; the cache's key ...;
not the bound of the cache's memory or the rows of the core". The
crate's API and corpus, the steps and the entry points hold; the
cache's key does not even change. Three things depart:

- The compiler of expressions, `runtime/expr.c`, takes more
  arguments: a part the forecast does not name, the second departure
  over the boundary of the entry `regexp-functions-boundary`, whose
  diagnosis comes first in the compiler's task: what the compiler knows
  of batch functions, the flags of a description and the count of a
  call's arguments, and whether anything there names regular
  expressions. If the boundary has worn, a stop for the maintainer; if
  not, the forecast is corrected to name the count of arguments the
  compiler takes for a function of more, and the entry records it.
- The rows of the core, which the forecast says the flags do not
  touch: their call frame takes six arguments, and strings given up
  join the rows they compute. The rows themselves, their scratch
  context and their check do not change. Recorded under the pull
  request's Architecture and, as the maintainer chose on 2026-12-03,
  in the entry `regexp-functions-boundary` with the compiler's.
- A setting of the work of a call, in `nodes/module.c`, and a turn of a
  loop in the step before each call of the crate: a bound of the calls
  the forecast does not name, which the maintainer asked for on
  2026-12-03. Recorded the same way, and the forecast corrected to name
  the bound of a call's work by a setting: the setting, the steps, the
  entry points and the turn of the step's loop; not the cache.

One rule of regexp-functions breaks: "The crate computes a taken
pattern" says that once a pattern the crate takes has passed the rows
the core computes first, the crate computes its rows, not the core's
function. A string the crate gives up, past its own budget or as one
that a whole budget of a call does not finish alone, is such a row
computed by the core's function. Two fallbacks of today are such rows
too, which the rule's words pass over: a word whose results pass a
gigabyte together, the most one allocation holds, whose rows the core's
function computes one at a time; and a word with a string longer than
the core takes, whose rows go to the core's function, which raises its
error on that string, so the query gets no result of it. No rework
keeps the rule and the bound both: the bound is what A4 accepts, and
the rule's purpose, that a fault cannot leave a taken pattern's rows to
the core unseen, holds if every row the core computes for a taken
pattern is one of these, each named. By the rules of contracts the rule
changes only in a pull request of its own that changes nothing but
contracts and designs, which the maintainer decides by its merge: task
1.2. It narrows the rule to "the crate computes the rows of a taken
pattern, but the strings it gives up, past their own budget of work or
as strings that a whole budget of a call, which a setting gives, does
not finish alone; the words whose results pass one allocation; and the
words with a string longer than the core takes", says what the rule
costs and the ways weighed, and keeps checks that see an unintended
fallback. The strings given up are counted: the kernels' test module
counts them beside the rows the crate computed, so that a row of a
taken pattern that reaches the core by another way fails a test. The
two whole-word fallbacks of today call the rows of the core directly
and keep no count; no suite reaches them, as none holds a string past
268 435 454 bytes or a word of results past a gigabyte. So their
checks are review only: the rule's "Checked by" names a review of the
two conditions in `kernels/regexp.c` that send a word to the core's
function, and says they are not counted. The code that gives strings
up, tasks 2.9 and 2.11, waits for the merge.

The other rules of regexp-functions hold: "No memory in a call over a
batch" gains the test of allocations of the find from a start and its
write; "Kept memory within a bound" is not touched, as the compiled
value gains nothing; "The automata in one library" is not touched. No
part gains a rule that a test cannot show, so the change has no
`contract.md`.

### Where the code lives

The crate's search from a place, its marks, its budget of the walks and
the count of a call's steps in `search.rs` and `automata.rs`, with
`CallError::BudgetSpent` and `CallError::GaveUp`; `Regex::matches`,
`Matches` and the budget of `find_batch` in `lib.rs`; `replace_every`
and its budget in `replace.rs`. The entry points in
`crates/tessera-capi/src/c/regex.rs` and `include/tessera/text.h`; the
steps in `kernels/regexp.c`; the setting in `nodes/module.c`; the count
of arguments in `runtime/expr.c`. No crate gains a dependency.

## Was and will be

- **The functions registered.** Was: `regexp_replace(text, text,
  text)` among the forms of `regexp_replace`. Will be: also the forms
  of OIDs 2285, 6253, 6252 and 6251.
- **The compiler of expressions.** Was: calls of one to three
  arguments. Will be: one to six.
- **The crate.** Was: the first match of a string, from its start, its
  steps counted in its tests alone. Will be: also the matches one after
  another from a start counted in characters, within two budgets for
  each string, and the replacement of every match; every call that
  searches within a budget of the call, its steps counted in every
  build.
- **The entry points.** Was: seven. Will be: nine, with
  `tess_text_regexp_find_from` and `tess_text_regexp_write_from`; the
  find, the filter and the match take a budget and give a mask of the
  rows given up.
- **The settings.** Was: `tessera.regexp_compile_rows`. Will be: also
  `tessera.regexp_call_budget`.
- **The compiled value and the cache.** Unchanged: the room of 64
  answers serves the `N`th match as it serves the first.
- **The step.** Was: a word's scratch area freed after the find, and
  no check for interrupts inside a batch. Will be: for the find from a
  start, kept until its write; a turn of the loop "regexp word" before
  each call of the crate.
- **The rows of the core.** Was: up to three arguments. Will be: up to
  six; they also compute the strings the crate gave up.
- **The contract of regexp-functions.** Was: the crate computes every
  row of a taken pattern. Will be, by a pull request of its own: every
  row but the strings it gives up, past their own budget or as strings
  a whole budget of a call does not finish alone, counted, and the two
  whole-word fallbacks of today, named and reviewed.
- **A4.** Was: up to some 50 s on a value of 256 MB, uninterrupted.
  Will be: a call over a word within the setting's budget,
  a word going on in new calls, its time at the default as the count
  shows it.
- **The subscript of `regexp_match`.** Was: its piece given without the
  array's size, so a row whose array passes a gigabyte gets a piece or
  `NULL` where the core raises its error. Will be: the size checked
  first and the core's error raised, as for the array.
- **The tools.** Was: the random queries and the family `regexp` draw
  `regexp_replace` without flags; the corpus holds the first match of a
  string. Will be: also the forms with flags, a start and `N`; the
  corpus every match from a start; the count every match and the
  strings given up.

## What we do not do

- **Flags other than `g`.** `i` is the next change; `c`, `s`, `t` and
  the others stay with the core.
- **A replacement that names no group compiled without its groups**, as
  the core compiles it: it would take `(ab)+` in `regexp_replace(s,
  '(ab)+', '', 'g')`, which `Regex::new` refuses. It changes the forms
  every `regexp_replace` takes, `g` or not, and the cache's use of a
  replacement; a finding for the roadmap.
- **One search for every match**, with room for the matches: the
  count of the second search comes first.
- **`regexp_count`, `regexp_instr`, `regexp_substr`, `regexp_matches`
  and the splits**: the change `regexp-more-functions`.
- **A check for interrupts inside a value**: the crate's calls have no
  place to stop and resume, and the budget bounds them.
- **A count on x86-64**: the counts are of the M5 Pro, as before.

## Risks / Trade-offs

- [Every match is searched twice, to count and to write] → Counted by
  the measurement plan and by `pg-regex-check count`; room for the
  matches follows a count that shows its worth.
- [The budgets give up an everyday string] → A pattern whose matches
  are bounded stays within the budget of the walks up to a size of 16,
  of 66 over ASCII at least, and a replacement up to 63 parts, or one
  of any length over a string of one match, within its own; the count
  tests hold `x*` over long strings, `.{10}|.`, `.{100}|.`, `.{16}|.`
  over characters of four bytes, `x{67}z|x` over `x`, `[0-9]{1,3}` and
  Q29's addresses within them, and the count over
  the family's strings shows none given up, at the default budget of a
  call too. The strings given up on purpose, `x{100}z|x` over `x` among
  them, were disclosed to the maintainer, who approved them.
- [A string given up costs a budget and then the core's function] →
  Only strings whose work passes a budget, where the core's own work
  grows as fast; the core checks for interrupts once a match.
- [The fixed work of many short matches has no budget of a string] →
  The budget of a call bounds it with the rest; the count of task 2.7
  gives its cycles a step, which set the default.
- [The default gives up strings of everyday queries] → The count over
  the family's strings at the default shows none given up; a query over
  huge strings raises the setting, as the maintainer asked.
- [Counting steps in every build costs the hot loops] → An addition a
  walk and a comparison before each; the family's controls,
  `regexp_q29`, `regexp_digits` and the filters' cases, show it, with
  a threshold of their spread.
- [A check for interrupts before each call of a word] → Some tens of
  cycles a word of 64 strings, against the thousands of their search.
- [The contract's rule changes] → By a pull request of contracts and
  designs alone, decided by the maintainer, before the code that gives
  strings up; the kernels' test module counts the strings given up
  beside the rows the crate computed, and the two whole-word fallbacks
  of today are checked by review, not counted.
- [Flags given by a parameter that changes between executions] → Read
  for each batch, as the pattern is; the suites check `g` then `i`.
- [The limit of three arguments no longer keeps the rule of a
  subscript] → The rule is the description's promise, and the one
  flagged function keeps it; a function flagged later with more
  arguments of its own is a change of the flag's spec.
- [The corpus grows by some two megabytes] → The crate's package stays
  well within the limits of a registry of crates; CI makes the files
  again on each release, a minute or so more.
- [Strings that are not valid UTF-8 or hold a zero byte] → As before:
  the crate promises the core's answer for neither, its bounds stay
  within the string, and the check of builds with assertions skips
  them.

## Measurement plan

- What:
  - The family `regexp` of `bench/pg` gains six cases over its table
    `bench_regexp`, in a commit of their own that changes no code, the
    base of the count; the commit adds them to the two lists of cases
    whose plans the family writes to `plans.txt`:
    - `regexp_g_digits`: `max(regexp_replace(x, '[0-9]+', '#', 'g'))`
      over the short strings, several matches a string, no literal;
    - `regexp_g_path`: `max(regexp_replace(u, '[^a-z]+', ' ', 'g'))`
      over the URLs, a dozen matches and more a string;
    - `regexp_g_word`: `max(regexp_replace(u, '/photo/', '/p/', 'g'))`,
      a literal that one string in twenty holds, so that most strings
      are searched twice for nothing;
    - `regexp_start`: `max(regexp_replace(u, '[a-z]+', 'w', 9))`, the
      first word after the scheme, by a start;
    - `regexp_nth`: `max(regexp_replace(u, '[0-9]+', '#', 1, 2))`, the
      second run of digits;
    - `guard_flags_refused`: `max(regexp_replace(x, '[0-9]+', '#',
      'gi'))`, flags left to the core, which computes it in both.
  - The controls among the family's cases, which are computed in
    batches at the base already, by the same path at the end but for
    the count of their steps, the budget and a turn of the loop before
    each word: `regexp_q29` and `regexp_digits`, whose step gains the
    dispatch of the forms, and `guard_refused`, whose rows of the core
    gain a frame of six arguments, by the batch projection;
    `regexp_filter_host` and `regexp_filter_not_digits` by TessFilter's
    batch filter, not a projection; `regexp_match_piece` and
    `regexp_match_host` by the batch projection, the second making each
    row's array through the sum of its pieces' size before they are
    copied. The six new cases are the core's interpreter's a row at
    the base and the step's at the end.
  - First, a run that builds both sides and makes the family's tables
    outside the deadline of a count, and measures nothing: `cargo ab
    measure --base <that commit> --family regexp --cases '^nothing$'
    --deadline 300`. No case matches, so the tool ends with its error
    "timings.csv has no timings", which is expected and recorded; only
    the build and the tables are its work, and its log shows both done.
  - Then four counts of three or four cases each, so that each fits its
    deadline: `--cases '^regexp_g_'`, `--cases
    '^(regexp_(start|nth)|guard_flags_refused)$'`, `--cases
    '^(regexp_(q29|digits)|guard_refused)$'` and `--cases
    '^regexp_(filter_(host|not_digits)|match_(piece|host))$'`. Each is
    `cargo ab measure --base <that commit> --family regexp --counters
    --cycles --rounds 2 --deadline 300`, then the same with `--counters`
    alone for the instructions, also with `--deadline 300`. The core
    computes the six new cases at the base, and with `g` over the URLs
    it searches a dozen times a row; a run the deadline stops is kept
    and explained in the record, and not run again. Every count runs at
    the default of `tessera.regexp_call_budget` that task 2.7 set.
  - The crate alone, by `pg-regex-check count --every` of task 2.7,
    which counts the matches of each string from a start and the two
    passes of `replace_every`, and says how many strings were given up
    and how many calls a batch of 64 took. Its `--budget` gives the
    budget of a call in the crate's steps, new for each call over 64
    strings and for each pass, none without it. Two kinds of run, kept
    apart in the record: the runs of calibration, with no budget, for
    the cycles a step that set the default; and the runs of validation,
    at the default chosen, which task 3.1 uses; and, at full size, the
    time of one unit, a walk forward and back, a scan of literals, a
    count of characters and a copy, over a string as long as the core
    takes, not scaled from a smaller one. Over the patterns of the
    three cases of `g` over the family's columns `u` and `x`, written to
    files by `\copy` from the bench cluster, beside the first match of
    the same patterns; and the worst cases of "Bounds and interrupts"
    over a string of a million bytes: 32 groups `y?(y?)` before an `x`
    over `x`, with 63 `\1`, alone and with a tail `(?:x{60}z)?` that
    fails late; 32 groups that may be empty over empty matches;
    `(x)(y*)` with 63 and with 2 000 references; `x{67}z|x` over `x`,
    the costliest walks the budget keeps, and `x{100}z|x`, which it
    gives up; each compiled first, and a pattern the crate refuses
    replaced by the largest of its shape that it takes; in steps by the
    build with the feature `steps` and in cycles. The most cycles a step
    among them sets the default of `tessera.regexp_call_budget`: half of
    a second of the M5 Pro's cycles divided by it, in thousands, rounded
    down, until the count on x86-64 of the entry `linux-x86-support`
    checks it. The runs of validation at that default give the time
    of a call over the costliest kinds, scaled to the target with the
    margin.
- How: release builds of PostgreSQL 19rc2 without assertions, the build
  of the last counts, with pg_pmu, named with its path in the record of
  the count; on an idle machine, after the maintainer's word
  (`docs/measuring.md`); cycles decide, instructions beside them. Every
  case is counted with Tessera on and off; the runs without Tessera are
  the control, whose move between the sides is the machine's, and a
  case is read against it. Each case's plan is read in `plans.txt`: for
  the six new cases a batch projection computes the call with Tessera
  at the end and the projection's row expression at the base; for the
  controls the same batch node at both sides, TessFilter's batch filter
  for the filters. The tool's counters need
  root on macOS, so the maintainer runs its counts of cycles; its count
  of steps needs no counters. ClickBench and TPC-H call no
  `regexp_replace` with flags and are not run.
- Hypotheses:
  - The cases of `g`, of a start and of `N` in far fewer cycles than at
    the base: the core builds its automata's states again at each row
    and at each search, and turns each string into 4-byte characters.
  - The two searches of every match cost about twice the crate's work
    of one, which `pg-regex-check count` shows: some 1 to 3 cycles a
    byte a search for patterns like these, as the crate took for the
    first match.
  - `regexp_g_word` gains least of the three: most of its strings cost
    the scan of the literal twice, and the core finds them without a
    match as fast.
  - `regexp_start` and `regexp_nth` as the first match of the same
    pattern: one search, the answers kept for the write.
  - `guard_flags_refused` the same: the core's function computes every
    row in both, by the projection's row expression at the base and
    through the step's frame at the end, some 42 cycles a row more.
  - `regexp_q29`, `regexp_digits` and `guard_refused` the same, and
    the controls of a filter and a match the same, within their spread,
    though each gains: a check and a charge of the budget a unit of the
    crate's work, its copies charged a step a byte, the budget in
    `length` and `write` for the replacements, a turn of the loop
    "regexp word" a call and of the loop "regexp results" a row whose
    result is made, and for `regexp_match_host` the pass that sums the
    size of each row's pieces before its array is made.
  - No string of the family is given up, at the default budget of a
    call too; of the worst cases, two are
    given up, `x{100}z|x` over `x` and the replacement of 2 000
    references, and the others are not.
- Threshold: each case of `g`, of a start and of `N` in fewer cycles
  than at the base, beyond the control's move; `guard_flags_refused`
  within 5 per cent of the base's cycles; `regexp_q29`,
  `regexp_digits`, `guard_refused` and the controls of a filter and of
  a match, `regexp_match_host` among them, within their readings' spread
  and the control's move; no string of the family given up, nor a word
  of it taking a second call, at the default; the longest stretch of
  parts (a) and (c) of "The work between two checks", a call of the
  crate with the zeroing of its buffer and the making of one row's
  result, measured at full size, within about a second on the target,
  with the margin. Past any of these, a stop for the maintainer's
  decision. Part (b), a row of the core's own function, is recorded
  apart, as the core's, with no threshold.

## Decisions of the maintainer

- 2026-11-30: the work of a regular expression of `pg-regex` over one
  value is the accepted bound A4, with a check for interrupts once a
  batch.
- 2026-12-02: after `regexp-replace-batch`, in this order,
  `regexp-match-batch`, `regexp-replace-forms` (the flag `g`, a start
  and a count), then `regexp-case-insensitive`.
- 2026-12-02: compiled patterns stay in Rust's memory; a quota of it is
  the later entry `rust-memory-quota`.
- 2026-12-03: regular expressions finished for everyday queries: the
  eight entries the roadmap gained that day, with this change first,
  their implementation in the same pull request, merged by parts.
- 2026-12-03: the classes under every deterministic collation, by sets
  Tessera builds by the core's rules; back references in general, with
  a budget of work for each string past which the string goes to the
  core. This change makes the giving up of a string first, for every
  match.
- 2026-12-03, on the plan's questions: approved as the plan proposed,
  the budgets of a string and the strings given up; the rule "The
  crate computes a taken pattern" narrowed by a pull request of its
  own; the two new entry points, the write trusting the find's
  arguments; empty flags taken with `g`; six arguments in the compiler;
  the rows of the core recorded with the compiler's departure in the
  entry `regexp-functions-boundary`; the finding of a replacement
  without groups to "Not placed".
- 2026-12-03, on A4's size: refused. Some 4 minutes of a call is too
  long: a cancel should take effect within seconds. A setting of a
  conservative budget of the work of a call, enough for most queries,
  which the rare queries over huge strings with complex patterns raise
  as they want ("The budget of a call: a setting").
- 2026-12-03, on the plan's last four questions: approved as the plan
  proposed. The setting is `tessera.regexp_call_budget`, an integer in
  thousands of the crate's counted steps, as an integer setting stops
  at 2 147 483 647 and a budget of a second may pass a billion steps.
  Its default comes by a formula: half of a second of the M5 Pro's
  cycles divided by the most cycles a step of the costliest kinds, in
  thousands, rounded down; the half is a margin for the target, Linux
  on x86-64, until the entry `linux-x86-support` counts there; 1 000 000
  until task 2.7 counts. The existing calls are widened, as the rule is
  general: `find_batch` and `find` take the budget, and `find_batch`
  returns the count of strings it answered, with
  `CallError::BudgetSpent` beside `GaveUp`, a string past its own
  budget, part of the same third change over `pg-regex-boundary`;
  `Replacement::length` and `write` take the budget, a step a part and
  a step a byte copied, and `write` the length found in place of
  calling `length`; `tess_text_regexp_find`, `tess_text_regexp_filter`
  and `tess_text_regexp_match` take the budget and a mask of the rows
  not finished, and `tess_text_regexp_write` a budget and the length
  found, writing the rows the find answered: a change of the C API of
  `tessera/text.h`. The step turns a loop before each call and before
  each row's result, a check for interrupts inside a batch function that
  the rules of bounded calls do not ask. A word goes on in several
  calls: when a call's budget runs out, the step calls the crate again
  from the first string it did not finish; a call that leaves its first
  row unfinished is followed by a call over that row alone, and only a
  string that a whole budget does not finish alone goes to the core.
  The way refused gave the rest of the word to the core.

- 2026-12-04, on the default's number: 125 506 accepted, half a second
  of the M5 Pro at 4.31 GHz over 17.17 cycles a step. The setting's
  comment shows, on a concrete clock, how to estimate the time of a
  call at a budget and the budget of a given time.
- 2026-12-04, on task 2.9: the sentence of A4 accepted, with two ways
  of the step decided: a find that answers no row has no write; and the
  bytes of a word's results of `regexp_replace` are summed over its
  calls, the rows from the call that brings them past a gigabyte on
  going to the core's function and the rows of the earlier calls
  keeping the crate's results ("A word's results within one
  allocation").
- 2026-12-04, on the cost of the budget on the old paths: the units of
  the budget, and where `pg-regex` checks it, may change, as the crate
  is not published yet; the steps charged stay as they are, so the
  default of the setting holds.
- 2026-12-05, on a start past 1 no faster than the core: the first
  match from a start searched by the crate for a batch of strings, as
  the first match from the first character is, with the count of the
  characters before the start as one more unit.
- 2026-12-05, on the count of task 3.1: the old paths stay slower than
  at the base by the cost of the budget's promises, accepted. In
  cycles, against the base: `regexp_digits` 1.024,
  `regexp_filter_host` 1.054, `regexp_filter_not_digits` 1.024 with a
  control of 1.012, `regexp_match_host` 1.045 and
  `regexp_match_piece` 1.043; `regexp_q29` 1.006 and `guard_refused`
  1.001 are within their spread. Most of it is the steps charged
  string by string, the check for interrupts before each row's result
  and the check of the stack's depth; some 9 to 21 instructions a row
  are not explained.

## Accepted after a count

The approval leaves two things to the maintainer once they are counted.
The task that counts each stops for his word.

1. **The default's number.** Task 2.7 counts the most cycles a step and
   fixes the default of `tessera.regexp_call_budget` by the formula
   above. The maintainer accepts the number before it takes the place
   of the provisional 1 000 000 in the delta spec of regexp-functions,
   this design and task 2.9.
   Accepted: 125 506.
2. **A4's sentence.** Task 2.9 writes the sentence of A4 in its three
   parts, with the times task 2.7 counted. The maintainer accepts it
   before the step's pull request is merged.
   Accepted.

## Files

- `crates/pg-regex/src/search.rs`, `crates/pg-regex/src/automata.rs`:
  the search from a place, the marks of the starts, the budget of the
  walks, the count of a call's steps in every build and its check
  before each unit, `CallError::BudgetSpent` and `CallError::GaveUp`.
- `crates/pg-regex/src/lib.rs`, `crates/pg-regex/README.md`:
  `Regex::matches`, `Matches`, `Regex::find_batch_from`, the budget of
  `find_batch`, their documentation, the bound and the budgets, and an
  example of `g`.
- `crates/pg-regex/src/replace.rs`: `replace_every` and the budget of
  the replacement.
- `crates/pg-regex/src/model.rs`, `crates/pg-regex/src/count.rs`,
  `crates/pg-regex/src/properties.rs`, `crates/pg-regex/src/tests.rs`,
  `crates/pg-regex/tests/alloc.rs`, `crates/pg-regex/tests/corpus.rs`,
  `crates/pg-regex/tests/support/corpus.rs`,
  `crates/pg-regex/fuzz/fuzz_targets/pattern.rs`: the model of every
  match, the bound, the tests and the fuzz target.
- `crates/pg-regex/tests/corpus/`: the corpus made again, with the file
  of the world of every match.
- `openspec/specs/pg-regex/public-api.txt`,
  `openspec/specs/pg-regex/contract.md`: the snapshot, the forecast
  corrected.
- `tools/pg-regex-check/src/forms.rs`,
  `tools/pg-regex-check/src/corpus.rs`,
  `tools/pg-regex-check/src/hand.rs`,
  `tools/pg-regex-check/src/compare.rs`: the world of every match, the
  list written by hand, the live comparison.
- `tools/pg-regex-check/src/count.rs`,
  `tools/pg-regex-check/src/main.rs`: the count of every match, and of
  the first match from a start.
- `runtime/expr.c`, `docs/expr.md`: calls of up to six arguments;
  `openspec/specs/regexp-functions/design.md`: its sentence of a
  compiler of three arguments.
- `include/tessera/text.h`, `crates/tessera-capi/src/c/regex.rs`: the
  find from a start and its write, and the budget and the rows given up
  of the find, the filter and the match.
- `kernels/regexp.c`: the four forms, the scratch area kept through the
  find and the write, the setting read, the turn of the loop "regexp
  word", the rows given up, the rows of the core of six arguments.
- `nodes/module.c`, `docs/nodes.md`: the setting
  `tessera.regexp_call_budget`.
- `.github/entry-points.txt`: the two new lines.
- `openspec/changes/bounded-rust-calls/design.md`, or
  `openspec/specs/bounded-calls/design.md` once that change is closed:
  the words and the number of A4.
- `openspec/specs/regexp-functions/contract.md`: the rule "The crate
  computes a taken pattern" narrowed, in a pull request of its own; the
  new checks of its rules; the forecast corrected.
- `docs/kernels.md`, `docs/function.md`, `docs/limitations.md`,
  `docs/parquet.md`: the forms taken and the entry points.
- `tools/tessera-crosscheck/src/generate.rs`: the forms drawn;
  `tools/tessera-crosscheck/src/ast.rs`: the settings of a session, a
  small budget of a call among them;
  `tools/tessera-crosscheck/README.md`: both.
- `bench/pg/regexp.sql`, `bench/pg/README.md`: the family's cases.
- `docs/benchmarks/<date>-regexp-replace-forms/`: the record of the
  count, at the close.

## Tests

- `crates/pg-regex`: the world of every match and the list written by
  hand against the corpus (`tests/corpus.rs`), the live comparison in
  CI, the model of every match and a property test of the crate against
  it; the count of the work of every match against the bound, and of
  the strings the budgets keep and give up: `x*` over a long string, 32
  groups that may be empty over empty matches, 32 groups `y?(y?)`
  before an `x` over a long string of `x`, `.{10}|.` over `abcdefghi`
  and over a long string, `.{100}|.` over a long string, `.{16}|.` over
  characters of four bytes, `x{67}z|x` over a long string of `x`,
  `[0-9]{1,3}` over digits and Q29's addresses kept; `x[^y]*z|x` over
  64 `x`, `x{100}z|x` over a long string of `x` and `(x)(y*)`
  with 2 000 `\2` given up; the budget of a call, from none up to the
  work of a batch, for `find`, `find_batch`, `matches` and
  `replace_every`, `Replacement::length` and `write`, each call
  within its budget and one unit, its strings answered as alone and the
  rest not finished, a budget of its whole work answering all; budgets
  that leave nothing, and then one step, right before each kind of
  unit: the count of the characters before a start, past the end of
  every string of a batch, a scan of literals, a check of a held
  literal, a walk, the clearing of a division's words, and a part of a
  replacement, as a short string with a replacement of many parts, `x`
  by `^x` and ten `\&`; a write at the budget its sizing took, `x` by
  `^x` and 600 `\&`; the test of
  allocations, the fuzz target, unit tests of a start inside a
  character of several bytes, at the end and past it. The first match
  of a batch from a start against the model's first match from it and
  the first of `next_match`, with groups and without, by property
  tests, and against the corpus of every match, a batch for each
  start; starts of 0, 1, on characters of several bytes, at the count
  and past it, `^` and `$`, by hand; its budgets from none up to its
  work, the count of the characters as a unit, a budget that ends inside
  the second string, the bound grown by the count covered with no check
  and a step less checked unit by unit in the same steps; its room too
  short, and no allocation.
- `crates/tessera-capi/tests/text.rs`: the find from a start and its
  write over a word in the bytes form and as `Datum` values, rows not
  selected, `NULL` and compressed values, the second word of a mask,
  starts and counts of 0, 1 and 2, a string of 64 `x` given up, a
  scratch area too short at the find and at the write, a buffer too
  short, and a write given a count other than the find's, which fails
  and writes nothing past the buffer; the find, the filter, the match
  and the find from a start with a budget that ends inside a word's
  third string, their rows not finished in their mask, and a find and
  its write as pairs over a word in two calls, the write given the rows
  each find answered and the length found, one call's budget running out
  in the sizing after the batch's searches; the first match from a
  start with a budget that ends inside the word, and with the first
  string's own steps, which finish it alone; under Miri too, with
  small patterns. `crates/tessera-capi/tests/regexp_alloc.rs`: no
  allocation in the find from a start and its write, for every match,
  the second and the first, under `--cfg count_allocations`.
- `test/tessera_kernels_module_test.c` and
  `test/sql/kernels_module.sql`:
  `tessera_test_kernels_module_regexp_forms()` calls the step of each
  form over the column of 200 rows built in C, until each pattern
  passes the setting's rows, against the core's functions, with a
  string given up in place and one compressed, and checks by the
  cache's counts that the core computed those two rows and the crate
  every other row of a taken pattern;
  `tessera_test_kernels_module_regexp_budget()` calls the step of each
  function at three values of the setting: at 1, where a whole budget
  finishes no long string and the core computes it; at a value where a
  word takes several calls and no string goes to the core; and at its
  default, one call a word and none given up; every row equal to the
  core's, and the cache's counts of the rows given up and of the calls
  a word took read at each; and, with the limit of an array's size
  lowered for the test, the core's error raised before a piece is made
  for `regexp_match`'s array and for its subscripts 0, 1 and one past
  the pieces, at the default and at a value that takes several calls a
  word.
- `test/sql/types.sql`, over a table's `Datum` values, and
  `test/sql/source_scan.sql`, over the test source's bytes form: the
  spec's scenarios, Tessera on against off, with the setting at 1 and
  each pattern computed over a first batch before the rows under test;
  the setting of a call's budget, its values, and every function at 1
  and at the default; `test/sql/parquet.sql`: the forms among the
  functions of a Parquet column; `test/sql/coverage.sql`: a call with
  `g` and a call of six arguments in batches;
  `test/sql/interrupt_loops.sql`: a cancel marked pending at the turn
  before a word's find, which ends the query at the turn before its
  write, so that the write never runs; and the turns of the loop
  "regexp word" a word takes, two for a find and its write, one for a
  filter or a match, and as many again for a value unpacked as a
  column of one row; the loop "regexp results", a turn before each
  row's result, a cancel marked at one ending the query at the next;
  the loop "regexp core row", its turns counted over the first rows of
  `regexp_replace(text, text, text)`, whose core function checks for
  interrupts itself, and a cancel over those of `regexp_replace(s, 'x',
  '-', 2147483647)`, with a start past every string, whose core
  function checks nothing, marked at one row's turn and ending the
  query at the next row's, PostgreSQL's own cache of compiled patterns
  warmed first in the same backend with the same pattern, flags and
  collation, so that its compiling, which checks for interrupts, does
  not run then, and the rows tested kept below the setting's rows
  before the crate compiles; and the loop "regexp unpack", a turn
  before each compressed value unpacked, its turns counted apart, a
  cancel marked at one ending the query at the next turn, the loop
  "regexp word" before that value's call of the crate, which does not
  run.
- `tools/tessera-crosscheck`: the forms with empty flags, `g`, `gi`, a
  start and `N`, in outputs and conditions, and a part of its queries
  with the budget of a call at 1.
- `tools/pg-regex-check`: its tests of the world of every match and of
  the count of every match and of the first match from a start, its
  calls as Tessera makes them within a budget.
- The check of every row in builds with assertions, over all of these.

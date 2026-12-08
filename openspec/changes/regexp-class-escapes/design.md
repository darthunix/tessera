## Context

The capability regexp-functions computes the filters, `regexp_match`,
its subscript, `substring` and `regexp_replace` with the crate
`pg-regex`, with regard to case and without it, under every
deterministic collation
([its design](../../specs/regexp-functions/design.md)). The pieces this
change builds on, all from the change that took matching without regard
to case:

- the **builder** of a collation's facts in `kernels/regexp.c`,
  `regex_cases`, the one place of the part that reaches a collation's
  rules of characters, over the entry's `pg_locale_t`, with its split
  between PostgreSQL 18, where it copies the core's strategies of case
  and leaves ICU to the core, and 19 and later, where it calls
  `pg_towlower` and `pg_towupper`;
- the **description** of a collation's facts in the C API,
  `TessRegexCollation` of `tessera/text.h`, a struct with its size
  first, whose later fields a caller's `struct_size` says it fills, and
  the word of flags of `tess_regex_compile` and
  `tess_regex_compile_filter`, whose one bit today,
  `TESS_REGEX_CASE_INSENSITIVE`, makes them read it;
- the crate's `Options`, which carries the caller's `Cases`, borrowed
  while compiling and kept in no compiled value.

The crate refuses every class today. Its parser takes a `\` before a
letter only for `\n`, `\r` and `\t`, and refuses a `\` or a `[` inside a
bracket expression. A bracket expression is a list of ranges of
characters, `Node::Class`, which the automata take as a class of
`regex-syntax` of any number of ranges, beyond ASCII too, as the
folding of cases already makes.

**How the core builds a class.** The text below is the same on the
three pinned revisions of PostgreSQL, 18, 19 and master, but for the
test of one character (`regc_lex.c`, `regcomp.c`, `regc_locale.c`,
`regc_pg_locale.c`, `regguts.h`):

- `\d`, `\s` and `\w` are the classes `digit`, `space` and `word`, and
  `\D`, `\S` and `\W` their complements, alone and inside a bracket
  expression, where an advanced expression takes these escapes beside
  the escapes of one character. Inside a bracket expression a
  complemented class is added after the other members, so `[a\D]` is
  `a` and every character that is not a digit.
- `[:name:]` inside a bracket expression names a class. PostgreSQL
  knows fourteen names: `alnum`, `alpha`, `ascii`, `blank`, `cntrl`,
  `digit`, `graph`, `lower`, `print`, `punct`, `space`, `upper`,
  `xdigit` and `word`; any other name is an error of syntax, "invalid
  character class". A class at an end of a range, as `[\w-z]` or
  `[a-\d]`, is an error too. `[[:<:]]` and `[[:>:]]` are the bounds of
  a word, read before any bracket expression.
- Four classes are fixed whatever the collation (`cclasscvec`): `ascii`
  is `U+0000` to `U+007F`; `blank` a tab and a space; `cntrl` `U+0000`
  to `U+001F` and `U+007F` to `U+009F`; `xdigit` `0-9a-fA-F`.
- The nine others are the characters for which a **test of one
  character** under the collation says yes: `alnum`, `alpha`, `digit`,
  `graph`, `lower`, `print`, `punct`, `space` and `upper`. `word` is
  `_` and the class `alnum`.
- Read without regard to case, with `REG_ICASE`, `upper` and `lower`
  are read as `alpha`. The members of a class are not folded: the arcs
  of a class come from its characters as they are (`charclass`), so
  `\d` with `i` is `\d`, and `[[:upper:]a]` with `i` is `alpha`, `a`
  and `A`.
- The core asks the test of every character up to `MAX_SIMPLE_CHR`,
  `U+07FF`, once a collation for the backend, and asks it again at match
  time for a character above it (the high colormap,
  `cclass_column_index`). So a class holds exactly the characters its
  test accepts, over all of Unicode. Under a collation of the **C
  character type**, `ctype_is_c`, the test accepts no character past
  `U+007F`, and the core stops its probe there.

The test of one character, by the collation's provider:

- the C character type (`C`, `POSIX`, `ucs_basic`, a libc collation
  whose `LC_CTYPE` is `C` or `POSIX`): a fixed table of ASCII,
  `pg_char_properties`;
- the builtin provider's `C.UTF-8` and `PG_UNICODE_FAST`: the functions
  of `common/unicode_category.h`, `pg_u_isalpha` and its siblings, by
  Unicode's properties; `digit`, `alnum` and `punct` in their POSIX
  form under `C.UTF-8`, whose `digit` is `0-9` alone, and in Unicode's
  under `PG_UNICODE_FAST` (`casemap_full`);
- ICU: `u_isdigit`, `u_isalpha` and their siblings of ICU's library;
- libc in UTF-8: `iswdigit_l` and its siblings of the locale; the
  default collation has no rule of its own for classes, as it has for
  cases.

PostgreSQL 19 and master export the test: `pg_iswalnum`,
`pg_iswalpha`, `pg_iswdigit`, `pg_iswgraph`, `pg_iswlower`,
`pg_iswprint`, `pg_iswpunct`, `pg_iswspace` and `pg_iswupper` of
`utils/pg_locale.h`. Each calls the collation's `ctype` methods, the
ones the engine's `regc_wc_isdigit` and its siblings call, or the table
of ASCII where the collation has none, which every provider leaves out
exactly when it sets `ctype_is_c`. PostgreSQL 18 exports none of them:
its engine chooses a static strategy by the collation's provider,
over the same functions, `pg_char_properties` being static there too.

## Goals / Non-Goals

**Goals:**

- The core's results and errors for patterns with the class escapes
  and the named classes, computed by the crate under every
  deterministic collation, in every call the capability computes,
  with its rules: the first rows to the core, the cache's bound, no
  memory taken by a call over a word, the budget of a call.
- A way of the crate to compile a class by the characters its caller
  gives for the collation, checked against PostgreSQL's answers under
  several collations, as its other ways are, within the crate's bounds
  of automata and A4's tenth of a second for a compiling.
- The sets built by the core's own test of one character where the core
  exports it, and by a copy of its strategies on PostgreSQL 18.
- Fewer cycles than the core's functions for these patterns, and no
  change for the patterns without classes, counted by the measurement
  plan.

**Non-Goals:**

- The bounds of a word, `\y`, `\m`, `[[:<:]]` and their kin:
  `regexp-constraints`, which reads the class `word` this change gives
  the crate.
- Other escapes inside a bracket expression, as `[\n]` or `[\]]`, and
  ranges beyond ASCII letters and digits:
  `regexp-brackets-and-escapes`.
- Collating elements and equivalence classes, `[[.a.]]` and
  `[[=a=]]`, and a `[` as a plain member: refused, as today.
- PostgreSQL 18 under ICU: left to the core, as for the cases.

## The whole

```
 a batch of the input
   │  the column: bytes form or Datum values; the pattern and the
   │  other arguments: scalars, each batch
   ▼
 the step of a filter, a match or a replacement (kernels/regexp.c)
   │
   ├─ the flags, the collation, the key, the core's first rows:
   │  as today ─────────────────────────────────────────────────┐
   ├─ the entry compiles: the classes its pattern names, from    │
   │  a scan of its bytes (\d \D → digit, \w \W → alnum,         │
   │  [:upper:] → upper, or alpha without regard to case, ...)   │
   │     each class's characters under the entry's collation,    │
   │     by the core's test of one character over every scalar   │
   │     value (pg_iswdigit ... on 19 and master; a copy of      │
   │     18's strategies on 18; none under ICU on 18), as        │
   │     ranges, a turn of the loop "regexp class" every         │
   │     65 536 code points; for the entry while it compiles     │
   │  tess_regex_compile(_filter)(..., flags | CLASSES, &facts)  │
   │     a class not given, past its most ranges or on 18 under  │
   │     ICU, or automata past the crate's bounds: refused ──────┼─► the
   ├─ for each word, within the budget of a call, as today      │   core's
   └─ builds with assertions: each row against the core's       │   function,
      function                                                   ┘   a row at
                                                                     a time
 tessera-capi
   the description's table of classes checked, the count first,
   turned into the crate's Classes

 the crate, once a pattern
   Regex::with_options(pattern, Options::new()
                                  .without_groups(filter)
                                  .case_insensitive(cases)
                                  .classes(classes))
     │   classes: a Classes, the caller's ranges of each Class given
     ▼
   the parser: \d \s \w and their complements, alone and inside a
   bracket expression, and [:name:] inside one, read as the ranges
   of their class; ascii, blank, cntrl and xdigit by PostgreSQL's
   own rules, word as alnum and _; with i, upper and lower read as
   alpha; a class not given refuses the pattern
     │
     ▼
   the tree, the literals, the automata and the division of today,
   over bracket expressions of more ranges, within the crate's
   bounds (decision 1)
```

## Decisions

### The forms taken

The crate takes, in every reading, with its groups and without them,
with regard to case and without it:

- `\d`, `\s`, `\w`, `\D`, `\S` and `\W` as atoms, which a quantifier
  may follow as any atom;
- the same escapes inside a bracket expression, also one with `^`, as
  `[\w.-]`, `[^\s]` and `[a\D]`;
- `[:name:]` inside a bracket expression, for the fourteen names
  PostgreSQL knows, also several and beside other members, as
  `[[:alpha:][:digit:]_]` and `[^[:alnum:]]`.

It still refuses: a class at an end of a range, PostgreSQL's error;
any other name, also `[[:<:]]` and `[[:>:]]`; `[.` and `[=` inside a
bracket expression; and any other `\` inside one, as today. The nine
classes of the collation need their characters given, and `word`,
which is `alnum` and `_`, needs those of `alnum`; the four PostgreSQL
fixes the crate builds itself (see "The crate: classes given by its
caller"). So `Regex::new` and `Regex::new_without_groups`, which give
no classes, take `[[:xdigit:]]` and refuse `\d`. A pattern of these
forms is still refused past the crate's bounds of automata, which
classes as large as Unicode's reach (see "The automata of a class of
many ranges: a first measure").

Refused: **the escapes inside a bracket expression left for later**.
`[\w.-]` is the everyday form of a class in a bracket expression, and
its escape is lexed as the one outside; the other escapes inside, as
`[\]]`, are characters, the work of `regexp-brackets-and-escapes`.

### The sets of a collation's classes: built by Tessera

As the maintainer chose on 2026-12-03, Tessera builds the characters of
each class by the core's own test of one character under the entry's
collation, and gives them to the crate with the pattern.

**Which characters.** Every Unicode scalar value from `U+0001` to
`U+10FFFF` but the surrogates: a string of a `text` holds any of them,
and the core's class holds exactly those its test accepts. Under the C
character type, `U+0001` to `U+007F` alone, as the core's own probe
stops there and its test accepts nothing past it. `U+0000` is no
character of a `text`, and is not asked.

**Its shape.** A set is the runs of consecutive characters the test
accepts, as ranges, ascending: one pass over the code points, a range
closed where the test says no. By Unicode's tables, real sets hold
under a thousand ranges: its alphabetic characters, among the largest,
757 by Unicode 16. The builder stops a set past 4 096 ranges and does
not give it, so that the crate refuses a pattern that names it: a test
of an unusual library gives no unbounded table, and the description's
count has a fixed most, 9 times 4 096, 36 864 rows of 12 bytes, some
430 KB.

**Its cost.** One call of the test a code point, 1 112 063 for a class
outside the C character type. By estimate a few milliseconds where the
test is a lookup in a table, as ICU's and glibc's, and some tens where
it is a search, as the builtin provider's binary search of Unicode's
ranges, some 10 steps a call; the measurement plan counts it, for one
class and for the nine at once. The loop turns the loop "regexp class"
every 65 536 code points, so a cancel waits for one block, as the rule
"A turn at every turn" of the contract of bounded-calls asks of a loop
that can run past its threshold.

**Which classes.** Only those the pattern names, as the entry reads
them. The builder scans the pattern's bytes for `\d` or `\D` (`digit`),
`\s` or `\S` (`space`), `\w` or `\W` (`alnum`), each counted only after
an odd run of backslashes, so that the escaped `\\d` asks for nothing;
and for `[:name:]` of the nine names and `word` (`alnum`), where
`upper` and `lower` ask for themselves with regard to case and for
`alpha` alone without it, as the entry's case says. The scan does not
parse brackets, so `[:alpha:]` written outside a bracket expression, a
bracket expression of the characters `:`, `a`, `l`, `p` and `h`, also
asks for `alpha`. It can miss no class the pattern names, as each is
written out in its bytes; were it ever to miss one, the crate would
refuse the pattern, so a fault of the scan costs speed, never an
answer.

**A probe only where a class can be used.** Where the scan finds a
class, the entry is compiled in two tries. First with no class given:
a pattern taken so names no class of the collation, as `[:alpha:]`
outside a bracket expression or an escaped `\\d`, and that value is
the entry's, as with no class today; a pattern that names a class of
the collation is refused at once by the parser, in microseconds. Then,
where the step can give classes, the probe of the classes the scan
found and the second try with them, whose outcome is the entry's. On
PostgreSQL 18 under ICU, where the step gives no class, the first try
is the only one. A pattern refused for another form, as `(\w)\1` or
`\d+?`, or that names a class beside the one the scan over-asks, as
`[[:alpha:]][:digit:]`, still pays its probe once in each process: at
most the probe's own cost, which the measurement plan counts and the
second stage of decision 2 bounds. A try with the classes given empty,
to tell such a pattern before the probe, was refused: a class given
empty changes the pattern's automata, as `\D*0\D{20}` becomes
`.*0.{20}`, whose automata pass the crate's bounds where the real
digits keep them small, and the C API does not tell a refusal of a form
from one of a limit.

**The entry while it compiles.** The entry gains its value only at the
last try, compiled first and stored after with no call between that
can fail, as today: the first try's refusal is neither stored nor
counted, and a value the first try takes is stored as the entry's at
once, with no probe after it. The probe runs with the entry still
without a value, its sets in the call's memory; a cancel at a turn of
its loop, or an error of the locale's lookup, leaves the entry so, its
counts unchanged and nothing kept outside the memory contexts, and the
next call compiles it again. Only the last try's outcome counts, as
compiled or refused.

**Where they are kept**, by decision 2, in two stages:

- **First, for an entry while it compiles**, in the call's memory,
  freed once the pattern is compiled, as the table of cases is. No rule
  changes and the forecast holds. Each entry with a class pays the
  probe of each class it names, once in each process that compiles it:
  a backend, and each worker of a parallel query, whose cache starts
  empty, as the cache of compiled patterns is the process's own. By
  estimate a few to some tens of milliseconds a class, past the
  compiling of the family's patterns of today, 0.16 ms at most; under
  the C character type, 127 calls.
- **Then, only if the count asks**, for the collation, as entries of a
  second kind of the one cache, keyed by the collation and the class,
  counted in its bound: each class probed once a collation in each
  process, a worker of a parallel query still paying it once. That
  needs the words of the rule "Kept memory within a bound" changed,
  which name "their compiled values", in a pull request of contracts
  and designs alone, and touches the cache, which the forecast of "More
  facts of a collation" does not name: a departure, opening an entry of
  the roadmap. The count that asks it: the probe of the classes a
  pattern names past a tenth of the compiling and the core's first rows
  of the measured cases, or the probe of one class past 20 ms, under a
  provider of the stand. The entry being compiled must then stay in the
  cache while its sets are inserted and while the step uses it after:
  the sets enter behind it in the order of use, or it moves to the head
  again after them, and the eviction keeps it, so that no bound, also
  one lowered for a test that holds the pattern alone and not its sets,
  frees it; the sets count in a count of their own, so that the count
  of entries the suites read stays the patterns'.

The core keeps its own probe for the process too, but of 2 048
characters, those up to `U+07FF`, testing the others at match time: the
crate cannot test at match time, so its probe is of every character.

Refused:

- **A callback across the C boundary**, the crate asking Tessera's C
  for each character while it compiles: an error raised there would
  jump across Rust's frames, the entry points promise not to call
  PostgreSQL, and a million calls cost as much as the probe.
- **The crate's own tables of Unicode**, `regex-syntax`'s classes: not
  the collation's under libc and differing from each provider's
  definition (the builtin provider's POSIX `digit`, ICU's `alpha`
  without the letter numbers), and the workspace builds `regex-syntax`
  without its tables.
- **The probe up to `U+07FF` alone**, as the core caches: the core
  tests the characters above at match time, which the crate cannot.
- **A set as a bitmap of every code point**, 139 KB a class: the crate
  reads ranges, and the probe finds them in the same pass.
- **The nine classes always**, without the scan: up to nine probes for a
  pattern that names one.
- **A scan that tracks bracket expressions**, so that `[:alpha:]`
  outside one asks for nothing: a second lexer of the syntax outside the
  crate, which the first try with no class makes needless.
- **The crate saying why it refused**, or which classes a pattern
  needs, so that a pattern refused for another form pays no probe: an
  item of the API for a caller's use, for a probe once a process.
- **The sets for the collation from the first**: a rule changed and a
  forecast left on an estimate, where the count of the first stage
  tells whether the probe matters.

### PostgreSQL 18

PostgreSQL 18 exports no test of one character's class. Its engine
chooses a strategy when it sets its collation
(`pg_set_regex_collation`) and tests by it (`pg_wc_isdigit` and its
siblings):

- the C character type: the static table `pg_char_properties`, ASCII
  alone;
- the builtin provider: `pg_u_isdigit`, `pg_u_isalpha`, `pg_u_isalnum`,
  `pg_u_isupper`, `pg_u_islower`, `pg_u_isgraph`, `pg_u_isprint`,
  `pg_u_ispunct` and `pg_u_isspace`, which 18 exports from
  `common/unicode_category.h`, POSIX's form where `casemap_full` is not
  set, chosen by `info.builtin.casemap_full` of its `pg_locale_t`;
- libc in UTF-8: `iswdigit_l` and its siblings over `info.lt`; where
  `wchar_t` is narrower than 4 bytes, a character past `U+FFFF` falls
  through to the one-byte functions, which take only a character up to
  255, so it is in no class, and the copy must say no for it rather than
  cast it, which would read `U+10041` as `A`;
- ICU: `u_isdigit` and its siblings, which need ICU linked.

So, as the step does for the cases, it copies these strategies on 18
for the C character type, by the table's nine classes written as
ranges of ASCII, the builtin provider and libc, over 18's exports and
its `pg_locale_t`, chosen by `ctype_is_c` and `provider` as the engine
chooses, and gives no class under ICU there. The crate then refuses a
pattern that names a class of the collation, and the core computes its
rows: ICU's test needs ICU linked into the kernels' module, which the
rule "No collation library of Tessera's own" of string-bytes' contract
forbids. The roadmap's entry says a class's test under ICU on 18 meets
the same limit as its cases, as the maintainer chose for the cases on
2026-12-05, and he confirmed it for the classes, decision 5. The
copy is checked on 18 by the kernels' test of the sets against the
core's answers and by the check of builds with assertions in CI.

### The crate: classes given by its caller

The API, as the maintainer's decision 4 took it, beside `Cases`:

```rust
/// A class whose characters PostgreSQL takes from the collation, by
/// its test of one character.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Class {
    Alnum, Alpha, Digit, Graph, Lower, Print, Punct, Space, Upper,
}

/// The characters of classes under a collation, as its caller read
/// them: for each class given, ranges ascending and apart. Borrowed:
/// it owns no memory, and a pattern compiled by it keeps nothing of
/// it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Classes<'a> { /* private */ }

impl<'a> Classes<'a> {
    /// No class given.
    pub const fn new() -> Classes<'a>;
    /// These classes with `class` given as the characters of `ranges`,
    /// or none where a range ends before it starts or does not begin
    /// after the one before it.
    pub fn with(self, class: Class, ranges: &'a [(char, char)])
        -> Option<Classes<'a>>;
}

impl<'a> Options<'a> {
    /// By the characters of the classes `classes` gives.
    pub const fn classes(self, classes: Classes<'a>) -> Options<'a>;
}
```

The documentation of `Regex::with_options`, of `Class` and of `Classes`
holds the classes, the rules of the reading, its forms and limits, the
refusal of a class not given, and the collation under which the answers
are PostgreSQL's; the spec promises them by a link there.

The parser reads a class into the ranges it holds, a bracket
expression of the ranges of its members, the class's among them:

- `\d`, `\s` and `\w` alone are a bracket expression of the class's
  ranges, `\w` with `_`; `\D`, `\S` and `\W` the same with `^`.
- Inside a bracket expression a class adds its ranges to the members,
  and `\D`, `\S` and `\W` the ranges between those of their class; `^`
  complements the whole after, as PostgreSQL does.
- `ascii`, `blank`, `cntrl` and `xdigit` the parser writes by
  PostgreSQL's fixed rules, which no collation changes; `word` is
  `alnum` and `_`.
- Without regard to case, `upper` and `lower` read as `alpha`, and the
  ranges of a class are not folded; the other members fold by `Cases`
  as today.
- Whether a `]` or a `-` is the first member, and so a member, is told
  by its place after `[` or `[^`, not by the ranges read so far: a class
  given with no character adds none, and the `]` after `[[:upper:]` must
  still close the bracket expression, as the `-` of `[[:upper:]-a]` must
  still be refused, PostgreSQL's error of a range.
- A class of the nine that `Classes` does not give refuses the pattern,
  `RefusalKind::Form`, at the `\` of its escape or the `[` of its
  name.

A folded pattern is an ordinary parsed pattern, so the tree, the
literals, the automata and the division take it with no change of their
code, as they took the folding of cases. A class counts one in the
size, as a bracket expression does. The model, the reference of the
property tests, reads the parsed pattern, as it does for the cases; the
classes in the parser it shares are checked by PostgreSQL's answers
under several collations.

**A new limit.** A compiled pattern keeps its parsed form, and its tree
copies the plain parts, so a class of some 760 ranges kept 333 times, as
`(?:\w|\w|...)` of 1 000 characters, whose automaton `regex-syntax`
keeps small by joining the classes, would hold some 4 MB, past the some
hundreds of kilobytes of a parsed pattern within the 5 MiB that
`Regex::memory_usage` documents. So the bracket expressions and classes
of a pattern hold at most 16 384 ranges in all, as the parser keeps
them, 128 KB, or the pattern is refused as past a limit, at the place of
the class or bracket expression that passes it. No pattern of today
comes near: a pattern of 1 000 characters holds at most some 2 000
ranges, folded.

**A second new limit**, the cheap refusal of (b4), decision 1: a
pattern that names a class is refused as past a limit, at place 0, as
the size is, where its measure passes a limit, before any automaton is
built. The measure is the size with each class weighed by what its
automaton holds, the sequences of UTF-8 bytes it compiles to, and each
loop by the copies its automaton holds, as the gate set it (see "The
automata of a class of many ranges: a first measure"); `Regex::new`
documents its rule and its limit, with the other limits.

Refused:

- **A function of the caller**, `&dyn Fn(Class, char) -> bool`: the
  caller's code would run inside the crate's compiling, where a panic
  breaks the promise that no call panics, a million times a class.
- **One table of rows of a class and a range**, as `Cases`'s rows:
  shorter, but a class given with no character and a class not given
  would read alike without a second argument.
- **Nine slices by position**, `Classes::new(alnum, alpha, ...)`: a
  slice put in the wrong place compiles.
- **The four classes PostgreSQL fixes given by the caller too**: they
  are PostgreSQL's rules, as the folding by `allcases` is, and the
  caller would write them alike for every collation.
- **The parsed classes shared among their uses**, by a count of
  references: less memory for a pattern that repeats a class, more code,
  where a limit of ranges keeps the documented bound.

### The automata of a class of many ranges: a first measure

A class beyond ASCII becomes, in `regex-automata`, an automaton over
the bytes of UTF-8: a range of characters is a few sequences of byte
ranges, so a class of hundreds of ranges is some hundreds of states,
and its byte ranges split the alphabet into a hundred classes of bytes
and more. Two of the crate's bounds then bite (see "Limits" in the
crate's design): the memory of all the automata of a pattern, 4 MiB,
and the building of each, 16 MiB shared out among the automata a
pattern needs and divided by a quarter of the classes of bytes.

A throwaway test, kept out of the repository, built the crate's engine
as `Regex::new` and `Regex::new_without_groups` do, from parsed
patterns made by hand, and logged for each automaton its role, its
nondeterministic automaton, its classes of bytes, its share of building
and what it kept or the bound that refused it. Its classes come from
Unicode 16's tables in `regex-syntax`, standing in for three readings
of a provider: like `pg_c_utf8`, Unicode's alphabetic characters, 757
ranges, `0-9`, white space, 10 ranges, the properties of upper and
lower case, 656 and 675, and POSIX's punctuation, 352; like
`pg_unicode_fast`, the same with Unicode's decimal digits, 71 ranges,
and Unicode's punctuation, 198; and like ICU, the general categories,
letters, 677 ranges, their upper and lower case. `alnum` and `word`
hold 728 to 803 ranges, `graph` and `print` some 735. Thirty patterns
were built with their groups and as a filter, under the four readings,
`C` among them, by four ways of building: the crate's of today, (a),
and three with the option `shrink`, which `regex-automata` documents
for a large class of Unicode read backward: (b1) on every backward
automaton, (b2) on the automaton that finds the leftmost start alone,
(b3) as a second try of a backward automaton the share of building
refused. A second test built bounded repetitions of large classes,
`{1,n}` and `{n}` for n of 2 to 6, 8, 10, 12, 16 and 20, by (a) and
(b1). Built or refused, by which bound, and the memory kept, depend on
no load of the machine, and were read with the machine loaded, at a
load of 99 to 175.
The times were read once more on a quiet machine, the medians of nine,
the worst of the three readings of Unicode.

What the logs show, the same under the three readings of Unicode but
where noted, the memory differing between readings by up to some
tenths, as `[[:punct:]]+`, 354 KiB with POSIX's punctuation and 210
with Unicode's:

- Under `C` every pattern is taken by every way, within 34 KiB and
  0.22 ms.
- Taken by (a): `\s+`, `\S+`, `\d+` and `\D+`, 0 to 110 KiB, within
  20 ms; `[[:upper:]]+`, `[[:lower:]]+` and `[[:punct:]]+`, 160 to
  360 KiB, in 55, 63 and 91 ms; and the patterns tied by an anchor
  that were tried: `^\w+$` and `^[[:alpha:]]+` in 1 ms, `\w+$` in 22,
  `^[^[:alpha:]]*([[:upper:]][[:lower:]]+)` in 8, `^\W*(\w+)` in 26,
  `^(\w+)://(?:www\.)?[^/]+/(\w+)` in 43 with its groups and 2 as a
  filter, folded or not, `^\s*(\d+)\s+(\w+)` in 62 with its groups,
  170 KiB to 1.7 MiB; and `^(\w+)\s+(\w+)\s+(\w+)` as a filter, 3 ms.
- Refused by (a), each within 45 ms: `\w`, `\w+`, `\W+`,
  `[[:alpha:]]+`, `[^[:alpha:]]+`, `[[:alnum:]]+`, `[^[:alnum:]]+`,
  `[[:print:]]+`, `[[:graph:]]+`, `x\w+`, `[\w.-]+@[\w.-]+` and
  `(\w+)@(\w+)\.(\w+)`, both ways, each by the share of building of the
  automaton that finds the leftmost start, read backward over the
  pattern and any bytes after it: its nondeterministic automaton is 32
  to 111 KiB, but its determinization passes the share, some 280 to
  330 KiB for a pattern of two automata and 56 KiB for the e-mail with
  groups, of ten; `^(\w+)\s+(\w+)\s+(\w+)` with groups, by the share of
  62 KiB of the automaton of a right side read backward; every bounded
  repetition tried of `\w`, `[[:alpha:]]` and `[^[:alnum:]]` without
  `$`, `\D{1,n}` with Unicode's digits from 6, and `\w{1,n}$` from 12,
  by the share. `\w{1,20}` is refused by the leftmost start's automaton
  under the reading like `pg_c_utf8`, and by the automaton of the whole
  pattern read forward under the two others, before any backward one.
- (b1) takes everything (a) does, and also the patterns (a) refuses but
  `\w{1,20}` and `(\w+)@(\w+)\.(\w+)` with its groups, still past their
  share or memory; of the bounded repetitions, `\w{1,n}` and
  `[[:alpha:]]{1,n}` up to 5, `\w{n}` up to 4 (5 like ICU),
  `[^[:alnum:]]{1,n}` up to 3, `\w{1,n}$` up to 12 (16 like
  `pg_c_utf8`), 2.5 to 4 MiB, and `\D{1,n}` with Unicode's digits up to
  20. It builds each of the thirty patterns it takes within 59 ms,
  most within 35:
  the patterns of one class of letters in 16 to 23 ms, 640 to 880 KiB,
  `[\w.-]+@[\w.-]+` in 34, 1.3 MiB, the e-mail as a filter in 50, 2 MiB,
  `^(\w+)\s+(\w+)\s+(\w+)` with groups in 59, 3.5 MiB; and it makes
  today's slow builds fast, `[[:punct:]]+` 91 to 5 ms, `[[:lower:]]+`
  63 to 2, `[[:upper:]]+` 55 to 2, `\D+` 20 to 2, and the anchored
  patterns with groups about twice as fast. Its refusals: the e-mail
  with groups in 29 ms, but `\w{1,20}` in 133 and `\w{1,20}$` in 127,
  past A4's tenth: shrinking their large backward automaton costs more
  than the refusal it ends in. The patterns (a) takes keep their memory
  within a few KiB.
- (b2) takes what (b1) does but `^(\w+)\s+(\w+)\s+(\w+)` with groups,
  refused in 20 ms by the automaton of its right side, which it does
  not shrink; its anchored patterns with groups build as slowly as
  today's; it refuses `\w{1,20}` in 133 ms and `\w{1,20}$` in 129.
- (b3) takes what (b1) does. It retries only a backward automaton the
  share refused, with the automata built before it kept; a refusal by
  memory, or by a forward automaton, is not retried. So a pattern taken
  today keeps today's automata, `[[:punct:]]+` its 91 ms;
  `^(\w+)\s+(\w+)\s+(\w+)` with groups takes 121 ms, past the tenth;
  `\w{1,20}` is refused in 138 ms and `\w{1,20}$` in 172.

So the premise, that every class fits the crate's automata under every
deterministic collation within A4's tenth, holds under the C character
type and for the patterns listed as taken by (a); it fails under the
other collations for the patterns (a) refuses, the everyday `\w+` and
`[\w.-]+` among them. No rule follows for anchors: `\w{1,20}$` and
`^(\w+)\s+(\w+)\s+(\w+)` with groups are refused with an anchor. No way
measured keeps every compiling and every refusal within the tenth: (a)
builds `[[:punct:]]+` in 91 ms, near it, and the ways (b) refuse
`\w{1,20}` past it.

A fifth way answers (b1)'s one excess: **(b4) `shrink` only for a
backward automaton whose nondeterministic automaton, built first
without it, stays within a bound**, 192 KiB in the test, so that a large
one is refused by the share as fast as today rather than shrunk first.
Built unshrunk, a backward automaton's nondeterministic automaton is
small for one class of letters, 32 to 111 KiB, and large for a bounded
repetition, 134 to 738 KiB. A second quiet run timed (b4) over the
thirty patterns, and (a), (b1) and (b4) over the bounded repetitions of
a second test, `{1,n}`, `{n}` and `{1,n}$` for n of 2 to 6, 8, 10, 12,
16 and 20, of `\w`, `[[:alpha:]]`, `[^[:alnum:]]`, `\d` and `\D`, and
`\w{2,}`:

- Over the thirty patterns (b4) takes what (b1) takes, builds each
  within 64 ms, the three groups, and refuses each within 48 ms,
  `\w{1,20}` in 25 and `\w{1,20}$` in 48.
- Over the bounded repetitions, counting a pattern under each reading
  of Unicode apart: (a) passes the tenth 13 times, building `\w{1,8}$`
  in 106 to 121 ms, `\w{1,10}$` in 134 to 152 and `\D{1,5}` with
  Unicode's digits in 106, and refusing `\w{1,12}$` in 148 to 153 and
  `\D{1,6}` in 118 to 119; (b1) 68 times, 67 refusals in 101 to 165
  ms, of the repetitions without `$` it shrinks and of `\w{1,16}$` and
  `\w{1,20}$`, and one build, `\w{1,16}$` like `pg_c_utf8` in 108 ms,
  4 033 KiB; (b4) 9 times, `\w{1,8}$`, `\w{1,10}$` and
  `\w{1,12}$` under the three readings, each built or refused by
  today's unshrunk automaton, as its large one is not shrunk.
- (b4) takes `\w{1,n}` and `[[:alpha:]]{1,n}` up to 4, `\w{n}` up to 4,
  `[^[:alnum:]]{1,n}` up to 3, `\w{1,n}$` up to 10, and `\D{1,n}` with
  Unicode's digits up to 12; of what (b1) takes within the tenth, it
  leaves to the core `\w{1,5}` and `[[:alpha:]]{1,5}`, taken by (b1) in
  80 to 89 ms, and `\w{5}` like ICU, refusing them in 8 or 9 ms,
  `\D{1,16}` and `\D{1,20}`, refusing them in 28 or 29, and
  `\w{1,12}$`, taken by (b1) in 81 to 83 ms and refused by (b4) in 148
  to 153.

So no way keeps every compiling and refusal within the tenth: the
bounded repetitions of a large class tied by `$` pass it under (a) too,
the crate of today included once it is given such classes. The bound of
(b4) the numbers support is the one tested: raised to shrink
`\w{1,5}`, whose unshrunk automaton is 178 to 184 KiB, it would also
shrink `[^[:alnum:]]{1,5}`, 168 to 173 KiB, which (b1) refuses in 96 to
102 ms; lowered under 134 KiB to refuse `[^[:alnum:]]{1,4}` before
shrinking it, which (b4) refuses in 90 to 92 ms, it would lose
`\w{1,4}` and `[[:alpha:]]{1,4}`, taken in 62 to 71 ms. `regex-automata`
measures that bound while it builds, so 192 KiB refused automata that
reported 169 to 184 KiB once built: the crate sets the number as the
test did, not as a size read off a built automaton.

**A cheap refusal by the size of the whole pattern in ranges.** What
(b4) still passes the tenth with, `\w{1,8}$` to `\w{1,12}$`, is many
copies of a large class written out. So the crate measures them before
it builds any automaton. The measure is the size of the pattern as the
crate's limit of size counts it, each quantifier written out, a count
its largest number or, where it has none, its least plus one; but a
class or a bracket expression counts its ranges, as the parser keeps
them sorted and joined, not one. A character and `.` count one, and a
class of no character one, as in the size. A bracket expression with
`^` counts the ranges it names: its complement's differ by one at most.
A pattern that names a class, an escape or a name, and whose measure
passes 5 000, is refused as past a limit, at place 0, as the size is.
A pattern that names none keeps today's limit of size alone, so the
measure refuses nothing taken today; a letter read without regard to
case, a class of two ranges, would count two there. The measure is a
walk of the parsed pattern, as the size is, some microseconds.

The measure counts the copies wherever they stand, so the shapes that a
count by class missed are caught: `\w{1,4}\w{0,4}$`,
`\w\w?\w?\w?\w?\w?\w?\w?$` and `\w\w\w\w\w\w\w\w$` measure eight copies
of `\w`, as `\w{1,8}$` does, and `\w{1,6}\w{1,6}$` twelve. Branches of
`|` add their ranges up. `regex-syntax` joins branches that are all
classes into one class, whose ranges are at most their sum, so a large
class cut into small ones joined by `|` measures at least what the
class measures. The sum counts twice the ranges of branches that
overlap, as in `(?:\w|\d)`; joining them first would take more code for
patterns no log or corpus holds.

Over the logs of the first two quiet runs (b4) takes, within the tenth,
patterns of a measure up to 4 858: `^(\w+)\s+(\w+)\s+(\w+)` with its
groups, 6 × 803 + 40 like `pg_unicode_fast`, in 64 ms; the e-mail as a
filter, 4 820; `\w{1,6}$`, 4 818, in 88 ms. The least measure past the
tenth is 5 832, `\w{1,8}$` like ICU, built in 106 ms. A limit between
them refuses every case the logs show past the tenth and nothing they
show taken within it. It was set at 5 000, near the side taken, as
the starting point of the gate: a unit of the measure costs from some
18 µs in `\w{1,n}$` to some 50 in `[^[:punct:]]{1,4}`, so one weight a
range does not fit every shape, and the gate calibrated it (see "The
measure's calibration, at the gate" below).

By those logs it refuses `\w{1,20}` and `\w{1,20}$` of the thirty, which
(b4) refused in 25 and 48 ms; and `\w{1,n}`, `\w{n}`, `\w{1,n}$`,
`[[:alpha:]]{1,n}` and `[^[:alnum:]]{1,n}` for n of 8 and more, under
every reading of Unicode: the nine past the tenth, `\w{1,8}$` and
`\w{1,10}$` built in 106 to 153 ms and `\w{1,12}$` refused in 148 to
153, and the others, which (b4) refused in 11 to 99 ms. Under `C` it
refuses none: `\w{1,20}$` measures 80. By reasoning it refuses the
shapes above, `\w{1,7}` and `\w{1,7}$`, 5 103 to 5 621,
`[[:upper:]]{1,8}` and `[[:lower:]]{1,8}`, 5 208 to 5 400, four fields
of `\w+` apart by `\s+`, 5 892 to 6 484, `[[:punct:]]` repeated 15
times or more with POSIX's punctuation and 26 with Unicode's, and `\D`
of Unicode's digits 71 times or more.

A third quiet run built, by (b4) behind the measure, the thirty
patterns again; the shapes above, the class of words cut in seven
under `{1,8}$` and under `+`, and `\w{1,4}\w{0,4}` without `$`; four
fields of `\w+`, anchored and not, and `(?:\w+\s+){3}`, anchored and
not; `[[:punct:]]{1,n}`, `[[:upper:]]{1,n}` and `[[:lower:]]{1,n}` for
n from 4 to 8, with `$` and without, `[[:punct:]]{1,12}$` and
`{1,16}$`, and `\D{1,n}$` for n of 8, 16, 32 and 64; `\w{1,7}`, `\w{7}`
and `\w{1,7}$`; and the negated brackets `[^[:alpha:]]{1,4}`,
`[^[:alpha:]]{1,6}$`, `[^[:punct:]]{1,4}`, `[^[:punct:]]{1,6}$`,
`[^[:upper:]]+`, `[^[:lower:]]{1,6}$`, `\W{1,6}$` and `[^\w.-]+`. It
printed for each, by reading and mode, the measure, whether the refusal
fired and in how long, and the time of the pattern let through or,
where the measure is within twice the limit, of the pattern past it.
Of 484 cases, the measure fired on 67, each within half a microsecond,
and let 417 through. None of these passes the tenth:

- The slowest refusal is `[^[:alpha:]]{1,4}`, refused once shrunk in
  91 ms under the three readings, measure 2 708 to 3 028; then
  `[[:lower:]]{1,7}`, refused in 52 ms under two readings and built
  in 12 under the third.
- The slowest build is `[^[:punct:]]{1,4}` in 62 ms, then the three
  groups in 58 to 60, 3.5 MiB, the most memory of the run; `\W{1,6}$`
  and `[^[:alpha:]]{1,6}$` in 51 to 54.
- The forms never timed before: `(?:\w+\s+){3}` built in 32 ms, in 3
  with `^`, measure 4 434 to 4 878; `[[:upper:]]{1,7}` in 11 to 12 and
  `[[:lower:]]{1,7}$` in 3 to 11; `\D{1,64}$` in 48 with Unicode's
  digits; `[[:punct:]]{1,12}$` within 22; the class cut in seven
  under `+` in 16 to 17, as `\w+`, since `regex-syntax` joins it.
- Past the measure, the shapes it fires on would cost: the class cut
  in seven under `{1,8}$` and `\w\w\w\w\w\w\w\w$` built and
  `\w\w?\w?\w?\w?\w?\w?\w?$` refused in 98 to 113 ms, past the tenth
  under the readings like `pg_c_utf8` and `pg_unicode_fast`, as
  `\w{1,8}$`; the other shapes refused in 46 to 69, and
  `\w{1,4}\w{0,4}` without `$` in 12 to 13; `\w{1,7}` and `\w{7}`
  refused in 10 to 11; four fields refused with their groups in 3 ms,
  and as a filter built in 4 with `^` and in 70 without, but refused in
  8 under the reading like `pg_unicode_fast`.

So past the measure nothing these logs hold passes the tenth. The
slowest refusal over the three runs is `[^[:alnum:]]{1,4}`, 91.64 ms
in the second, measure 3 032, then `[^[:alpha:]]{1,4}`, 91.41 in the
third; the slowest build `\w{1,6}$`, 88 ms in the second, and 62 in
the third. Those are margins of 8 and 12 % on one machine, where the
same automaton, `\w` under `{1,8}$`, took 106 and 121 ms in the second
run and 100 and 113 in the third: 6 % from run to run. The limit, 5 000,
stands 2.5 % above the largest measure taken, 4 878, `(?:\w+\s+){3}`
like `pg_unicode_fast`, and 14 % below the least measure past the
tenth, 5 832, `\w{1,8}$` like ICU. It costs patterns (b4) alone builds
within the tenth: `\w{1,7}$` in 87 to 98 ms, measure 5 103 to 5 621;
`[[:upper:]]{1,8}$` and `[[:lower:]]{1,8}$` in 10 to 13, 5 208 to
5 400; `[[:punct:]]{1,16}$` with POSIX's punctuation in 30, 5 632; and
four fields as a filter, which cost little but measure much because
`+` counts two copies. A limit raised to keep `\w{1,7}$` is not
offered: its 98 ms is within the 6 % a run moves.

These numbers are of stand-in classes on one machine, the repetitions
as filters alone, the negated classes of middle size at one count
each. PostgreSQL's own classes hold other counts of ranges, and the
target, Linux on x86-64, may build slower; either can move a case
across the tenth or a measure across the limit.

**The measure's calibration, at the gate.** The measure above was the
starting point. The gate of task 2.4 set its final form: through
`Regex::with_options`, on a quiet machine, with the classes PostgreSQL
gives under `pg_c_utf8`, `pg_unicode_fast` and `und-x-icu`, with
groups and as a filter, it timed by (b4) the patterns of the runs and
the shapes they left untimed: the negated classes of middle size in
series, `[^[:punct:]]{1,n}`, `[^[:upper:]]{1,n}`, `[^[:lower:]]{1,n}`
and `\W{1,n}` for n of 2 to 8, with `$` and without; fields of `\w`
with `+`, `*` and `?`, three to six, anchored and not; the copies of
`\w` written out seven times, as `\w{7}$`, `\w\w?\w?\w?\w?\w?\w?$` and
`\w{1,4}\w{0,3}$`; and, as evidence only, patterns of `.`, which name
no class. 1 182 cases, each the median of nine, a pattern refused by
the measure also timed past it. It printed each case's measure under
four weights: a class by its ranges or by the sequences of UTF-8 bytes
it compiles to, and `+`, `*` and `{n,}` as the size counts them or as
the copies their automaton holds. A case is a pattern under one
collation in one mode.

- **The starting setting failed.** By ranges at 5 000, twelve cases
  passed 90 ms: `[^[:upper:]]{1,7}` and `[^[:lower:]]{1,7}` without
  `$`, under the three collations and both modes, refused by their
  share of building, unshrunk, in 108 to 118 ms, at measures of 4 585
  to 4 739. A class of letters weighs too little by its ranges beside
  a negated class of middle size.
- **Each weight at the highest limit that leaves nothing past 90 ms**,
  counting the fast cases that (b4) takes and the measure refuses, a
  loop counted by the copies its automaton holds where named so: by
  ranges at 4 584, 114, among them `^(\w+)\s+(\w+)\s+(\w+)` under two
  collations; by sequences of UTF-8 at 5 060, 121; by ranges with
  loops so at 4 584, 90; by sequences of UTF-8 with loops so at 5 060,
  89, and at 5 000, 91; the starting setting refused 55, with its
  twelve slow ones. The least slow measure by sequences of UTF-8 with
  loops so is 5 061, `[^[:upper:]]{1,7}` by ICU's classes.
- **The setting, the maintainer's of 2026-12-07:** the last of the
  four, a class by its sequences of UTF-8 and a loop by the copies its
  automaton holds, with the limit kept at 5 000, below the least slow
  measure; `Regex::new` documents the rule. (b4)'s bound stays 192
  KiB.
- **What it costs against the start.** It refuses `\w{1,6}$`,
  `\W{1,6}$`, `[^[:alpha:]]{1,6}$`, `[^[:upper:]]{1,7}$`,
  `[^[:lower:]]{1,7}$`, `\D{1,32}$` and `\D{1,64}$` under the readings
  of Unicode, and six fields of `\w*` and of `\w?` as filters. It
  keeps what the start refused: four fields of `\w+`, anchored and
  not, and five anchored, as filters.
- **The slowest case left is 89.5 ms.** `[^[:alpha:]]{1,4}`,
  `[^[:alnum:]]{1,4}` and `\W{1,4}` are refused once shrunk in 87 to
  89.5 ms under every setting, unless the limit falls near 3 200,
  which refuses 257 fast cases. The earlier runs saw them at 91 to 92
  ms, and a run moves some 6 %. This is a residual risk: on another
  run, or on Linux x86-64, they may pass 90 ms, though not A4's tenth
  of a second.
- **The patterns that name no class stay fast.** A later run under
  `pg_c_utf8` alone, with the setting above, timed the patterns at the
  edges of the tests of limits, which (b4) now takes: 24 to 32 groups
  of `(.+)` joined by `/` in 17 to 31 ms with their groups, 20 and 21
  of `(.+.)` in 26 and 29 ms, and the others within 8 ms, but
  `^(.*)a(?:a|b){20}$` refused as a filter in 17 ms. That run was some
  4 % slower than the calibration's, and the three slow refusals took
  89.9 to 92.0 ms in it, as the risk above says.
- **The bound stays.** By the classes PostgreSQL gives, 192 KiB
  shrinks the backward automata that report up to 147 KiB unshrunk
  once built, and leaves unshrunk those from 149 KiB. Lowered below the
  three slow refusals, 130 to 140 KiB, it would lose `\w{1,4}`, 137 to
  143 KiB, `[^[:upper:]]{1,6}`, 138 to 141, and `[^[:punct:]]{1,8}`,
  138. Raised to shrink `[^[:lower:]]{1,7}`, 170 KiB, it would also
  shrink `\W{1,5}`, 169 to 175, and `[^[:alnum:]]{1,5}`, 168 to 173,
  which are refused slowly once shrunk. No bound parts them.

The gate's test keeps this setting's pins, and for each pattern
whether the measure fires. The limit the specs pin, their scenarios'
lists of taken and refused patterns, the proposal and the crate's
documentation follow the values and the outcomes the gate set. A
pattern PostgreSQL's classes move from the runs above is written down
there: `\w{1,4}` by `pg_unicode_fast`'s class of words, of 808 ranges,
is past the bound unshrunk, 149 KiB, and refused by its share, where
the stand-ins of the runs, of 803, built it.

Refused for this refusal:

- **A count by class**, the product of the counts over one class of
  more than 128 ranges: it misses the shapes above, the classes after
  one another and the branches joined.
- **Joining the branches as `regex-syntax` joins them**: an exact count
  where a bound serves, for patterns no log holds.
- **The measure over every pattern**: it would refuse patterns of today
  whose size is between 5 000 and 10 000, and some read without regard
  to case, whose letters count two.
- **A bound of the unshrunk nondeterministic automaton alone**: it is
  built in milliseconds, not microseconds, and does not part
  `[^[:alnum:]]{1,5}`, 168 to 173 KiB, refused slowly once shrunk, from
  `\w{1,5}`, 178 to 184.
- **A bound of (b4) moved by the gate**, lower or higher than 192 KiB:
  no bound parts the slow refusals once shrunk from the cases it must
  shrink, as the calibration above shows.
- **(b1) behind the measure**: to keep (b1)'s refusals within the tenth
  the limit must be under 3 790, where (b1) refuses `[^[:alnum:]]{1,5}`
  in 102 ms, and so refuse the three fields, with groups and as a
  filter, the e-mail as a filter and `\w{1,6}$`, which (b4) keeps at
  5 000; of what (b4) refuses it would keep `\w{1,5}` like ICU, 85.65
  ms, measure 3 645.

Two more ways were weighed and refused:

- (c) **A larger share of building**: it would let every pattern's
  building run longer, a bound kept for time, to take what (b1) and
  (b4) take in 2 to 23 ms; and, with no bound, the determinization of
  the backward automaton of `\w+` alone took 0.8 to 2.5 s in the loaded
  readings, which no quiet run was asked to confirm.
- (d) **The classes under the C character type alone**: narrower than
  the decision of 2026-12-03, `\s` and `\d` under `pg_c_utf8` and libc
  left to the core too.

The first code task, the gate (task 2.1), builds these patterns again
with a test kept in the crate, over the classes PostgreSQL itself gives
under `pg_c_utf8`, `pg_unicode_fast` and `und-x-icu`, kept as files of
the test, pins which the crate of today takes and records the times of
each compiling and refusal, stopping only where an outcome differs from
the runs'; task 2.4, of (b4) and the measure, after the parser takes
classes in task 2.3, calibrates the measure, sets the pins from its
own outcomes and holds the stop on the tenth.

### The rule "PostgreSQL's answer or a refusal" of pg-regex

The rule promises PostgreSQL's answers under a deterministic
collation, and, for a pattern compiled without regard to case, under
the collation whose cases its caller gave. A pattern with a class of
the collation answers as PostgreSQL only under the collation whose
classes its caller gave: `\w` matches `é` under `pg_c_utf8`, not
under `C`. So the pull request of task 1.2, of contracts and designs
alone, changes its words, which the maintainer decides by its merge.
The words, as decision 3 took them and its review made exact, "each
class of the collation it reads" for "each class it names":

> No pattern the crate takes that PostgreSQL compiles has, for a string
> of valid UTF-8 without U+0000, a match or a group other than
> PostgreSQL's in a server in UTF-8 under a deterministic collation, or,
> for a pattern compiled by the facts of a collation its caller gives,
> the lower and upper case of each character the pattern folds and the
> characters of each class of the collation it reads, under a
> deterministic collation whose facts are those its caller gives, so
> that a caller that leaves every refused pattern to PostgreSQL and
> gives each pattern its collation's facts gives PostgreSQL's answers
> everywhere.

A pattern reads a class of the collation where its meaning takes that
class's characters: `\w` reads `alnum`, and `[[:upper:]]` and
`[[:lower:]]` read `alpha` without regard to case; the four fixed
classes are no fact of a collation, so a pattern that names only them
keeps the first promise. "Each class it names" would hold the crate to
classes its caller never gives.

Its checks keep their items and gain the test of the worlds of
classes, `the_worlds_of_classes`, in task 2.5.

### The rules of regexp-functions

"The crate computes a taken pattern" does not change. Where the step
gives no class, on 18 under ICU or past a set's most ranges, and where
a class's automata pass the crate's bounds, the crate refuses the
pattern, and the step leaves the rows of a refused pattern to the core,
as it leaves any: no row of a taken pattern goes to the core for its
classes, and no condition the rule's review must name is added. Unlike
an entry without regard to case on 18 under ICU, which the step marks
left to the core before it compiles, an entry with classes gets no
mark: the crate's refusal says the same with no new path.

"Kept memory within a bound" does not change at the first stage of
decision 2: the sets live in the call's memory while an entry compiles,
and the compiled value keeps nothing of them. Should the count ask the
second stage, a pull request of contracts and designs alone would first
change its words, as proposed here, before the code of the stage:

> The memory this part keeps past a call is only the entries of one
> cache, within a bound of memory that counts their keys and their
> values, the compiled patterns and the characters of a collation's
> classes, so that what it keeps outside the memory contexts has a
> bound that no query can raise.

and its check, `tessera_test_kernels_module_regexp_bound()`, would gain
a bound that holds a pattern's entry and not its sets.

"No memory in a call over a batch" and "The automata in one library"
hold: the calls over a word are those of today, and no crate gains a
dependency.

### The cache's key

Unchanged. The key holds the collation, the use, the case, the pattern
and the replacement; the sets a pattern compiles by are its collation's
and its pattern's, so an entry's key decides them. At the second stage
of decision 2 the entries of the sets would have keys of their own, the
collation and the class, with a use of their own that no step looks up
for a pattern.

### The entry points

`tess_regex_compile` and `tess_regex_compile_filter` take a second bit
of their word of flags, `TESS_REGEX_CLASSES`, `0x2`, which says that
the description holds the classes, as `TESS_REGEX_CASE_INSENSITIVE`
says it holds the cases. `TessRegexCollation` gains, after `ncases`, a
pointer to a table of the classes' ranges, `classes`, its count of
rows, `nclasses`, and a word of the classes given, `given`, a bit a
class; a row is three `uint32`, the class, the first and the last
character of a range, as a row of cases is three. The spec draws them,
with the class's codes `TESS_REGEX_CLASS_ALNUM` to
`TESS_REGEX_CLASS_UPPER`, `TESS_REGEX_CLASS_ROWS_MAX` and
`TESS_REGEX_COLLATION_CLASSES_SIZE`, 44: the size through `given`,
which a caller may allocate exactly, though `sizeof` gives 48 with the
padding. `tessera-capi` checks them in the spec's order, the count
before any row, and turns each class given into its ranges for
`Classes::with`. It reads each field through its own pointer, the size
first, as it reads the cases, so that a description of 44 bytes is read
within its bytes; it checks a row's class against the nine before it
shifts a bit by it or indexes by it, so that a class of 9, 32 or
`UINT32_MAX` fails with a status and no shift or index past the nine;
and a table not aligned to 4 bytes fails, as a table of cases does.
Their one caller, `regex_compile` of the step, sets the bit and gives
the classes its pattern names. The class of both in
`.github/entry-points.txt` stays `constant` on A4: the check reads at
most 36 864 rows.

Refused:

- **The classes read wherever `struct_size` covers them, with no bit**:
  today a call reads the description only for a bit, and a caller that
  sets none may give none; a bit says what its caller filled, as the
  bit of the cases does.
- **Nine pairs of a pointer and a count inside the description**, 144
  bytes: a second shape beside the table of cases, and nine pointers to
  check.
- **A parameter of its own for the classes**: each later fact would
  change both signatures again, as the maintainer refused for the cases
  on 2026-12-05.

### The guards of the family

`guard_refused` and `guard_filter_refused` of `bench/pg/regexp.sql`
use `\d+` and `\d{3}` because the crate refuses them; this change takes
them. Their new patterns are `***:[0-9]+` and `***:[0-9]{3}`: the
director `***:`, which says the rest is an advanced expression, as it
is by default, so PostgreSQL reads the same `[0-9]+` and does the same
work. The crate refuses a director, and no entry of the roadmap takes
one, so the guards stay guards through the track. Their comments, the
README of `bench/pg` and the record name the change of their SQL.

Refused: **a back reference or a look ahead**, which
`regexp-back-references` and `regexp-lookaround` would take; **flags
the step leaves to the core**, which `guard_flags_refused` already
guards.

### Correctness

- **The probe of a class.** The corpus, the live comparison and the
  kernels' test ask the core the same question: is the character `d` in
  the class `name` under the collation `x`, by
  `regexp_like(d COLLATE x, '[[:name:]]')`. `d` is one character, so a
  match is `d` in the core's class.
- **Classes derived among some characters.** The tools derive each
  class's characters by the probe among the characters they ask about:
  those of the strings compared and ASCII but `U+0000`, as ranges. A
  character outside them changes no answer, as no string holds it.
- **The core's whole class.** One call of the core's
  `regexp_replace`, with `g`, over a string of every scalar value but
  `U+0000` and the surrogates in order, some 4.4 MB, by
  `[^[:name:]]+` replaced by nothing, keeps the characters of the class
  `name` under the collation of the call, as the core's engine tests
  them, the high colormap's test at match time among them: the whole
  class in one call of a fraction of a second, where a probe a
  character takes a million calls.
- **Complete classes**, for counts with no server. `pg-regex-check
  classes <file> --collation <name>` writes the nine classes of a
  collation by the core's whole class of each, in one query a class.
- **The corpus.** `pg-regex-check corpus` asks its cluster, in UTF-8,
  **worlds of classes** under four collations whose classes do not
  depend on the machine: `C`, `pg_c_utf8`, `pg_unicode_fast` and ICU's
  `und-x-icu`, a file each with the classes derived among their
  characters. ICU's classes follow its version of Unicode, so every
  character of the world is an old one, whose class every ICU of Unicode
  10 or later gives alike. The atoms: `\d`, `\D`, `\s`, `\S`, `\w`,
  `\W`, `[[:alpha:]]`, `[[:upper:]]`, `[[:lower:]]`, `[[:punct:]]`,
  `[[:print:]]`, `[^[:alnum:]]`, `[\w.-]`, `[[:space:][:digit:]]`,
  `[^\D]` and `[[:xdigit:]]`, each alone with `+`, `*` or none, inside a
  group that captures or not, with both anchors and without; and two
  atoms of `\d`, `\w` and `[[:upper:]]`, each with `+` or none; each
  compiled with its groups and without them, with regard to case and
  without it. The strings: the empty one; each of `a`, `Z`, `5`, `_`, a
  space, a tab, `.`, `-`, `é`, `ǅ`, `ª`, `٣`, `²`, `Ⅷ`, `U+00A0`, `€`,
  `U+0085`, `中`, `U+3000` and `𝟘`, which the classes and the providers
  tell apart: `ǅ` a letter of title case, neither upper nor lower; `ª`
  lower by the builtin provider's property, not by ICU's category; `٣` a
  digit, but not among `pg_c_utf8`'s POSIX digits; `Ⅷ` alpha and upper
  by the builtin provider's properties, not by ICU's categories;
  `U+00A0` space under the builtin provider and ICU; `中`, `U+3000` and
  `𝟘`, of three and four bytes, past `U+07FF`, where the core tests at
  match time; and every pair of `a`, `5`, a space, `é`, `٣` and `中`. For
  each pattern and string, the bounds of the match and of its groups,
  asked of `regexp_instr`, and the string `regexp_replace` returns with
  `g` and `[\&]`, with `i` too for the reading without regard to case.
  Each file stays under a megabyte and a half, checked by `cargo publish
  --dry-run`, its pairs narrowed where it passes. CI makes them again on
  each supported release and compares, as the others.
- **The worlds of refusals** gain the tokens `\d` and `[[:alpha:]]`, and
  each pattern of both worlds is compiled twice: by `Regex::new`, and
  by `Regex::with_options` with the classes of `C`, the recognizer of
  the forms told which reading it judges, so that each pattern taken
  with classes is one it calls a form and each PostgreSQL rejects is
  refused. The world of tokens grows from some 590 KB to some 1.2 MB.
- **The list written by hand** gains, under `C`, `pg_c_utf8`,
  `pg_unicode_fast` and `und-x-icu`, the lines the spec's scenario
  "Classes written by hand, and past the corpus" names, and the
  patterns it refuses; with them a few edges of a bracket expression
  with a class, `[^\d]`, `[]\d]`, `[-\w]`, `[\s-]` and `[^[:alpha:]-]`,
  which the worlds of classes do not reach.
- **The live comparison** draws classes among the atoms of half its
  patterns, with the classes derived among the characters it compares,
  under the C locale, and every night under ICU's `en-US` and libc's
  `en_US.UTF-8` and `tr_TR.UTF-8`. Before its draws it writes the
  complete classes of `C`, `pg_c_utf8` and `pg_unicode_fast`, of
  `und-x-icu` where the server has ICU, and of the libc collation it is
  given, the classes of each release where the gate's test keeps those
  of master. Those of the corpus's four collations, among the
  characters of the worlds of classes, must be the classes the corpus
  derives. It compiles the patterns of the gate by the classes of each
  but `C`. Under the three collations the test pins, it fails where one
  is taken or refused otherwise than pinned and the server's classes
  are those of the test's files, and where the classes differ from the
  files' under the files' version of Unicode, the builtin provider's or
  ICU's. So the pins are enforced where the core's Unicode, or ICU's,
  equals the files'; elsewhere it reports, as under another version of
  Unicode. A libc collation's outcome is reported beside the builtin
  provider's. A run of CI shows each report as a warning: the gate kept
  as a check on each release and every night.
- **The model and the property tests** draw patterns with classes,
  with the classes of `C` and with classes drawn as ranges over the
  characters of the drawn strings, with regard to case and without it.
- **The fuzz target** compiles any text with the classes of `C` and with
  drawn classes, both ways, and builds `Classes` of drawn ranges, which
  it refuses out of order.
- **The suites**: `test/sql/types.sql` and `test/sql/source_scan.sql`,
  Tessera on against off, under `"C"`, `"POSIX"`, `ucs_basic`,
  `pg_c_utf8`, `pg_unicode_fast`, `"und-x-icu"`, the database's default
  collation and the collation of libc for a language the suite makes,
  with the fallback the cases' scenarios use; the counts of the crate's
  rows read under `"C"` and `pg_c_utf8` alone. The suites use `\d` in
  patterns compared on and off; the crate now computes them, so the
  diff of each expected file is read before it is copied.
- **The kernels' test module**,
  `tessera_test_kernels_module_regexp_classes()`, calls each step with
  classes over real collations, each row against the core's function,
  and the rows the crate computed, by release; and checks the sets the
  builder makes, through a function of the kernels' module it reaches
  with `load_external_function`, as for the cases, against the core's
  whole class, by the core's `regexp_replace` called directly under the
  collation, with no step of Tessera between: every character of each
  of the nine classes, so that a range left out, however short, fails
  it. On 19 and later the builder calls the core's own test, so the
  check finds a mix-up of classes or of bounds; on 18 it checks the
  copy. A function of the test module calls the builder alone, for one
  class or the nine, which the measurement plan counts under pg_pmu.
- **`tessera-crosscheck`** draws `\s+`, `\w+`, `\D`, `[[:alpha:]]+`,
  `[^[:alnum:]]`, `[\w.-]+` and `[[:upper:]]` in its patterns of
  `regexp_replace`, the matches and the filters, under its collations,
  `REGEXP_COLLATIONS`, and `***:\d+` in place of `\d+` as the pattern
  left to the core; its edges of text gain `U+00A0`, `٣`, `Ⅷ`, `U+3000`
  and `𝟘`. The new choices change the random stream, so a kept seed
  draws other queries after the task, as after any change of the
  generator.
- **The check of builds with assertions** compares each row the crate
  computes with the core's function under the call's collation, so the
  sets Tessera built and the crate's reading of them are checked row by
  row, in every suite and in the crosscheck.

### Bounded calls

The units of the crate's budget do not change: a pattern with a class
walks the same automata, a byte a step, and its literals as any. But a
step may cost more cycles: the table of a class of Unicode is larger,
some hundreds of kilobytes where a pattern of ASCII keeps a few, and a
string of many scripts visits more of its states, so a walk may miss
the processor's caches where one over ASCII does not. The default of
`tessera.regexp_call_budget`, 125 506 thousand steps, was set so that
the costliest steps counted, some 17 cycles a step, keep a call within
about half a second. So the measurement plan counts the cycles a step
of the patterns with classes the crate takes under Unicode's classes,
over strings of many scripts and of ASCII, and compares them with that
calibration: past it, a stop for the maintainer, as the default would
then need a count again.

Compiling grows by the parse of the ranges, at most 16 384, and by the
building of larger automata, within the bounds of building. A compiling
is one call of the crate, with no check for interrupts inside, so a
compiling and a refusal each stay within A4's tenth of a second; the
gate counts both on a quiet machine, the times of the first measure
being of a loaded one (see "The automata of a class of many ranges: a
first measure"). The probe of a class, at most some tens of milliseconds
by estimate, turns the loop "regexp class" every 65 536 code points, so
a cancel ends it at its next turn, and A4 does not bound it; its
threshold is the second stage's of decision 2. The classes of
`.github/entry-points.txt` and the sentence of A4 stay; the rule "A turn
at every turn" of bounded-calls gets its report of the new loop in the
pull request of the task of the step.

### The stack the crate takes

A compiling and every call of the crate run on the backend's own stack,
below the frames of the executor and of Tessera's nodes, and an
overflow there is a crash of the backend, after which the postmaster
restarts every backend. Two recursions of the crate stack. Its
compiling walks PostgreSQL's tree of the pattern, two levels for each
group side by side and three for each group nested, some 80 levels at
most; and, at the bottom of that tree, the compiler of the automata
walks the expression of a part nested up to 16 deep, which groups side
by side leave free. A call that divides a match walks the same tree.
Each level of the tree held the automata of its concatenation in its
frame, some 18 KB in a build that optimizes and 41 KB in one that does
not, so 32 groups 16 deep, compiled and called through the entry
points, took some 1.5 MiB of the stack in a release build and 3.3 MiB
in a build that optimizes nothing; and the entry point built its
compiled value's 64 answers, 34 KB, on the stack before boxing them.

PostgreSQL bounds its own depth by `max_stack_depth`, 2 MB by default,
checked where it calls `check_stack_depth()`, as at each executor
node's first call, and keeps `max_stack_depth` at least 512 KiB
(`STACK_DEPTH_SLOP`) below the system's limit where it knows that limit
(`check_max_stack_depth` and `InitializeGUCOptions`): the daylight the
calls below its last check count on. Where it does not know the limit,
the stack has no limit to pass.

So, as the maintainer chose, the frames are cut and the rest is a bound
and the core's check:

- the engine keeps the walkers of each concatenation in boxes, built in
  a function of their own, so that the recursion holds pointers;
  `tessera-capi` keeps a compiled value's answers on the heap. No
  outcome changes: the gate keeps its pins;
- the crate documents at
  [`Regex::new`](../../../crates/pg-regex/src/lib.rs) the bound of the
  stack that compiling and each call take in a build that optimizes the
  crate and its dependencies, as a release build does, and promises
  none for a build that optimizes nothing. Its test runs the deepest
  shapes a search found, one of them refused by a limit, with their
  groups and as filters, with regard to case and without it, and
  patterns of PostgreSQL's classes of Unicode, each on a thread of its
  own named after the shape. In a release build the thread is 32 KiB
  below that bound, as a platform gives a thread more than it asks.
  Where `cfg(debug_assertions)` is on, the crate tested alone builds its
  dependencies unoptimized, so the thread is 1 MiB, at least one and a
  half times the most the shapes took with nothing optimized, and the
  test checks that they compile and are called, not a bound. A test of
  `tessera-capi` runs the same shapes through the entry points, as the
  kernels call them, with the flag of case and without it, 32 KiB below
  a bound: the crate's in a release build; where `cfg(debug_assertions)`
  is on, standing for the workspace's dev profile, which builds
  Tessera's debug kernels with the automata crates optimized, 384 KiB,
  the smaller of 320 and 384 KiB that is at least one and a half times
  the most measured there through the entry points. The rule "No more
  of the caller's stack than documented" of pg-regex's contract keeps
  the crate's;
- `kernels/regexp.c` calls `check_stack_depth()` before it compiles an
  entry. A stack already past `max_stack_depth` raises the core's own
  error, "stack depth limit exceeded", as the core's next check would,
  the entry left without a value for a later call. Below it a release
  build relies on the crate's bound, which leaves most of the 512 KiB
  of daylight to the frames below the check, and debug kernels on the
  bound of the test of `tessera-capi` for their profile, 384 KiB, which
  leaves 128 KiB. The calls over a word are not checked: the executor's
  checks stand above them, and the bounds cover them.

The shapes in the tests are the deepest a search found, not the deepest
the limits allow: the search is evidence, not a proof. It painted the
stack and read how deep compiling and the calls went, through the crate
and through the entry points, in a release build, in the workspace's dev
profile and with nothing optimized, over some thousand patterns: groups
nested against groups side by side; a part nested 16 deep by `?`, `*`,
`+` and counts such as `{2}`, `{1,2}` and `{2,}`, mixed by level, with
an alternation and without one; its leaf a letter, a class such as
`[^a]` or `.`, or a repeated one such as `.*`; outer groups that capture
and that do not; the part inside a group or after the groups; with
regard to case and without it, with groups and as filters; and patterns
refused by a limit deep in the tree. The deepest it found put 32 groups
`x(a)` side by side, between an `x` and a `y`, before a part nested 16
deep, or inside 15 levels `(?:x…y)` that do not capture. Measured on one
machine, the most they took, and the shape that took it:

- in a release build, to compile: 5 levels `(?:x…|b){2}` inside 11 of
  `(?:x…|b)?` after the 32 groups, without regard to case, some 102 KiB
  through the crate and 107 KiB through the entry points; in a call:
  the 15 levels not capturing around the 32 groups, some 33 KiB through
  the crate and 32 KiB through the entry points;
- in the workspace's dev profile, to compile: a part nested 16 deep as
  `(?:x…|b)*` over `.*` after the 32 groups, some 202 KiB through the
  crate and 213 KiB through the entry points; in a call: the 15 levels
  not capturing, some 84 KiB both ways;
- with every crate unoptimized, to compile: the same part over `.*`,
  some 560 KiB through the crate and 572 KiB through the entry points.

The depth a usual plan reaches at the step, measured at a call of a
function in plans of the core and inside Tessera's nodes, a scan, a
filter, joins, and a filter under an aggregate, a sort and a limit, is
some 6 to 8 KB, and some 10 to 12 KB at the crate's entry by the frames
of the kernels' path; a Gather's leader adds the 36.7 KB frame of its
node.

Refused:

- **A bound alone, the frames kept**: 32 groups 16 deep took some 1.5
  MiB through the entry points in a release build, past the 512 KiB of
  daylight, so the crate could pass the system's limit within
  `max_stack_depth`.
- **The room left under `max_stack_depth`, read before each compiling,
  with the rows given to the core where it is short**: it needs a
  constant of the bound in the crate's public API and an entry point
  that gives it to C, and makes a new kind of rows left to the core, a
  change of the words of the rule "The crate computes a taken pattern"
  of regexp-functions, for a room the core itself is near its own limit
  at.
- **The room under the system's limit** (`get_stack_depth_rlimit`): it
  ignores a `max_stack_depth` a session lowers, and no test can lower
  the system's limit of a running backend.
- **A check before each call over a word**: the executor's checks stand
  above the calls, and the bounds cover them.

### The forecasts and the rules of the contracts

`pg-regex`'s forecast names, for "Flags such as `n` or `x`, and more
facts of a collation a caller gives": the parser, and the public API,
whose `Options` carries, beside `Cases`, the facts of the call's
collation, as the characters of each class, borrowed while compiling and
kept in no compiled value; not the tree, the division or the search. The
change touches the parser and the public API, and the recognizer and the
corpus that check them, as the cases did. So far within the forecast.
(b4), decision 1, also changes how the crate builds every backward
automaton, which the forecast names only where a flag changes what a
form matches: a departure over the boundary of `pg-regex-boundary`,
which task 2.4 explains under Architecture and records in that
entry. The roadmap's entry asks the
diagnosis of `pg-regex-boundary` first, as for any change of the crate's
API that Tessera's needs bring; the crate's task makes it and writes it
into its pull request: each new item, whether a caller other than
Tessera needs it, a database in Rust with its own collations, which must
give PostgreSQL's classes; whether any names a caller's use; and the
entry's three signs. No function of a caller runs while compiling, as
`Classes` is a type. No bound of a caller's is in the crate's types: the
limit of ranges is the crate's own, from its documented memory, and the
most rows of the C API stay in `tessera-capi`. A compiled pattern keeps
the ranges of the classes it names, the meaning of its pattern under the
collation, as a pattern folded by `Cases` keeps `[aA]`, and nothing of
`Classes`: the diagnosis says so, and a stop for the maintainer if he
reads it as a fact of a collation kept.

regexp-functions' forecast names, for "More facts of a collation, as
the characters of each class of `\w` or `[[:alpha:]]`": the one builder
of a collation's facts in the step, with its split by release;
`TessRegexCollation`, which gains fields after its size; the marks of
an entry whose facts Tessera does not give; the crate's `Options`; not
the cache's bound, the calls over a word or the compiler. The change
touches the builder, the description and its bit, and `Options`; it
makes no mark, the crate refusing. The second stage of decision 2, if
the count asks it, would also touch the cache, a part the item does not
name: a departure, which its pull request would explain under
Architecture and which would open the roadmap's entry
`regexp-cache-boundary` for that boundary, as the rules of contracts ask
of a first departure over a boundary. The first stage touches none.

No part gains a rule that a test cannot show, so the change has no
`contract.md`.

### Where the code lives

The classes in `crates/pg-regex/src/parse.rs`; `Class`, `Classes` and
`Options::classes` in `crates/pg-regex/src/lib.rs`; the worlds of
classes, the command `classes` and the count by classes in
`tools/pg-regex-check`. The bit and the later fields of
`TessRegexCollation` in `crates/tessera-capi/src/c/regex.rs` and
`include/tessera/text.h`; the builder of the sets by release, the scan
of a pattern's classes and the sets kept in `kernels/regexp.c`. No
crate gains a dependency, and no module links a library of collations.

## Was and will be

- **The crate's forms.** Was: no class; `\` before a letter only for
  `\n`, `\r` and `\t`; no `\` or `[` inside a bracket expression. Will
  be: the class escapes alone and inside a bracket expression, and
  `[:name:]` inside one, the four classes PostgreSQL fixes in every
  reading, the nine of the collation and `word` by the caller's
  `Classes`.
- **The crate's API.** Was: `Options` with `without_groups` and
  `case_insensitive`. Will be: also `classes`, with `Class` and
  `Classes`; a limit of 16 384 ranges a pattern, and a limit of the
  measure of a pattern that names a class, as the gate set it and
  `Regex::new` documents it.
- **The crate's automata.** Was: each backward automaton built from its
  nondeterministic automaton as it is. Will be, by (b4), decision 1:
  built from it shrunk where, built first unshrunk, it stays within
  192 KiB, the bound the gate kept.
- **The builder of a collation's facts.** Was: the table of cases.
  Will be: also the characters of each class a pattern names, by the
  core's test, over every scalar value.
- **The entry points.** Was: the bit `TESS_REGEX_CASE_INSENSITIVE` and
  a description of three fields. Will be: also `TESS_REGEX_CLASSES`
  and three fields more, a table of classes.
- **The cache.** Was: entries of compiled patterns. Will be: the same;
  the sets of a collation's classes beside them only at the second
  stage of decision 2, within the same bound.
- **The contracts.** Was: PostgreSQL's answers under a deterministic
  collation, or the one of the caller's cases. Will be: under the one
  of the caller's facts, its cases and its classes.
- **The family `regexp`.** Was: guards on `\d`. Will be: guards on the
  director `***:`, and twelve cases of classes and their twins.
- **The tools.** Was: the corpus, the comparison, the crosscheck and
  the counts without classes. Will be: with them, under several
  collations.

## What we do not do

- **The bounds of a word**, `\y`, `\m`, `\M`, `\Y`, `[[:<:]]` and
  `[[:>:]]`: `regexp-constraints`, which reads the class `alnum` and
  `_` given here for a collation's characters of a word.
- **Other escapes inside a bracket expression and ranges beyond
  ASCII**: `regexp-brackets-and-escapes`.
- **Collating elements and equivalence classes**, `[[.a.]]` and
  `[[=a=]]`, and a `[` as a plain member of a bracket expression: no
  entry of the roadmap takes them; a finding for "Not placed".
- **PostgreSQL 18 under ICU**: the core's, as for the cases; the item
  of "Not placed" on the cases is widened to the classes.
- **A count on x86-64**: the counts are of the M5 Pro, as before.

## Risks / Trade-offs

- [A set is wrong for some collation] → On 19 and master it comes from
  the core's own test, the one the engine calls; on 18 from a copy of
  its strategies; the kernels' test compares every character of each
  class with the core's whole class, and the check of builds with
  assertions on 18 in CI compares row by row.
- [The automata of a Unicode class pass the crate's bounds] → Measured
  first (see "The automata of a class of many ranges: a first
  measure"): with the bounds of today, the patterns it lists as refused,
  `\w+` and `[\w.-]+` among them, are refused under such a collation;
  (b4) takes them, and leaves to the core the e-mail with its groups
  and the bounded repetitions of a class of letters past a few; the
  gate, the first code task, pins the patterns taken and refused with
  PostgreSQL's own classes.
- [A compiling or a refusal passes A4's tenth of a second] → By the
  quiet runs, no way keeps every case within it alone; (b4) behind the
  measure keeps every case of the three runs within it, the slowest a
  build of 88 ms and a refusal of 92, with stand-in classes on one
  machine, margins of 12 and 8 % where a run moves 6 %. PostgreSQL's
  classes or the target machine may move them: task 2.4 calibrates the
  measure with PostgreSQL's classes on a quiet machine to 90 ms, and
  stops where no setting holds it.
- [A step over a Unicode class costs more cycles] → Its tables are
  larger: the measurement plan counts the cycles a step over strings of
  many scripts against the budget's calibration.
- [The probe of a class costs more than its estimate] → Counted by the
  measurement plan, for one class and for the nine, against the trigger
  of the second stage of decision 2, paid in each worker of a parallel
  query, whose cache starts empty. The loop turns, so a cancel is not
  held, and A4 does not bound it.
- [The scan of a pattern asks a probe for no class] → `[:alpha:]`
  outside a bracket expression: the first try, with no class, takes it
  before any probe. A pattern refused for another form pays one probe a
  process, counted by the measurement plan.
- [The scan of a pattern misses a class it names] → The crate refuses
  the pattern for the class not given, and the core computes it.
- [A library's test gives a set of many thousands of ranges] → Past
  4 096 ranges the class is not given, and the crate refuses the
  pattern.
- [A release changes the exported tests or 18's fields] → The suites
  and the nightly build on master fail to compile or to match; 18 and
  19 are pinned.
- [ICU's classes change with its version of Unicode] → The corpus
  holds old characters under `und-x-icu`, classed alike by every ICU of
  Unicode 10 or later; the live comparison every night compares any
  character with the machine's ICU.
- [Results differ between releases in who computes them] → The results
  are the core's on all; only the counts of the crate's rows differ,
  which the suites read under `"C"` and `pg_c_utf8` alone and the
  kernels' test reads by release.
- [The corpus grows by four files and a world of tokens twice its size]
  → Each file is kept under a megabyte and a half and the package within
  a registry's limits, checked by `cargo publish --dry-run`.

## Measurement plan

The plan follows (b4) behind the measure, decision 1, and the first
stage of decision 2; the case another way would change is named.

- What:
  - The stand's locale first, the family's database's `datlocprovider`,
    `datcollate` and `datctype`, written into the record before the
    runs. No case depends on it: every case names its collation.
  - The family `regexp` of `bench/pg` gains twelve cases, in a commit of
    their own that changes no code, the base of the count; the commit
    adds them to the two lists of cases whose plans the family writes to
    `plans.txt`, and makes once two tables of 200 000 rows:
    `bench_regexp_spaces`, `bench_regexp`'s `u` with each `/` written as
    two spaces and each `-` as three, so that runs of white space occur,
    some five a string, and `\copy` in its text format writes the
    strings as they are, with no escape, which `count --lines` reads;
    and `bench_regexp_scripts`, strings of five to eight words drawn
    from a list of words of Latin with accents, Greek, Cyrillic, Arabic,
    Devanagari and Han, and numbers in the digits of several scripts,
    between spaces and signs, so that a walk visits the states of
    Unicode's classes. The cases:
    - `regexp_class_digits`: `max(regexp_replace(x COLLATE "C", '\d+',
      '#'))`, its twin `regexp_digits`, `[0-9]+`;
    - `regexp_class_not_digits`: `count(*) WHERE x COLLATE "C" !~
      '[[:digit:]]{3}'`, its twin `regexp_filter_not_digits`,
      `[0-9]{3}`;
    - `regexp_class_space_g`: `max(regexp_replace(w COLLATE "C",
      '\s+', ' ', 'g'))` over `bench_regexp_spaces`, its twin
      `regexp_space_g`;
    - `regexp_space_g`: the same with `E'[ \t\n\x0B\f\r]+'`, the six
      characters of `\s` under `C` written out, a bracket expression the
      crate takes at the base;
    - `regexp_class_space_utf8_g`: `regexp_class_space_g` under
      `pg_c_utf8`, whose `\s` holds Unicode's white space, its twin
      `regexp_class_space_g`;
    - `regexp_class_word_piece`: the group 2 of `regexp_match(u COLLATE
      "C", '^(\w+)://(?:www\.)?[^/]+/(\w+)')` as a grouping's key, its
      twin `regexp_match_piece`, `^(https?)://(?:www\.)?[^/]+/([a-z]+)`,
      which gives the same pieces over the family's URLs;
    - `regexp_class_word_utf8`: `regexp_class_word_piece` under
      `pg_c_utf8`, a `\w` of Unicode's letters, its twin
      `regexp_class_word_piece`;
    - `regexp_class_word_icu`: the same under `"und-x-icu"`, its twin
      `regexp_class_word_piece`;
    - `regexp_class_alpha_g`: `max(regexp_replace(u COLLATE "C",
      '[^[:alpha:]]+', ' ', 'g'))`, its twin `regexp_g_path`,
      `[^a-z]+`, the same over URLs without capitals;
    - `regexp_class_alpha_utf8_g`: `regexp_class_alpha_g` under
      `pg_c_utf8`, a pattern without an anchor of a class of letters,
      which (b4) gives the crate, where (a) would leave it to the core
      at both sides; its twin `regexp_class_alpha_g`;
    - `regexp_class_word_scripts`: `count(*)` of the groups by the first
      word of each string, `substring(s COLLATE "pg_c_utf8" FROM
      '^\W*(\w+)')`, over `bench_regexp_scripts`, a pattern with `^`
      whose walks cross Unicode's letters; its twin
      `regexp_class_word_scripts_c`;
    - `regexp_class_word_scripts_c`: the same under `"C"`, whose `\w` is
      of ASCII, the same strings walked by small tables.

    The same commit reads the column of the twins `regexp_digits` and
    `regexp_filter_not_digits` under `COLLATE "C"`, as their new cases
    do, and changes the patterns of `guard_refused` and
    `guard_filter_refused` to `***:[0-9]+` and `***:[0-9]{3}`, with
    their comments there and in `bench/pg/README.md`: changes of
    existing cases' SQL that the record names.
  - The new cases of classes are the core's at the base, by the step's
    rows of the core; `regexp_space_g` is the crate's at both sides.
  - The controls, computed in batches at the base already by the same
    path at the end but for the flags and the description read:
    `regexp_digits`, `regexp_filter_not_digits`, `regexp_g_path`,
    `regexp_match_piece` and `regexp_space_g`; and the guards
    `guard_refused` and `guard_filter_refused`, the core's at both.
  - The machine code before the counters: `tessera-bench --base <that
    commit> --disasm --module kernels`, with `--function` for the walks
    of `find_batch` and of the division and the step's loops, as
    `docs/measuring.md` asks: no loop longer than the base's without a
    reason written down, the output kept in the record.
  - First, a run that builds both sides and makes the family's tables
    and measures nothing: `cargo ab measure --base <that commit>
    --family regexp --cases '^nothing$' --deadline 300`, which ends with
    its error "timings.csv has no timings", expected and recorded.
  - Then six counts of two to four cases each, so that each fits its
    deadline and each case runs beside its twin, by these values of
    `--cases`:
    - `'^regexp_(class_digits|digits|class_not_digits|filter_not_digits)$'`;
    - `'^regexp_(class_space_g|space_g|class_space_utf8_g)$'`;
    - `'^regexp_(class_word_(piece|utf8|icu)|match_piece)$'`;
    - `'^regexp_(class_alpha_g|g_path|class_alpha_utf8_g)$'`;
    - `'^regexp_class_word_scripts(_c)?$'`;
    - `'^guard_(filter_)?refused$'`.

    Each is `cargo ab measure --base <that commit> --family regexp
    --counters --cycles --rounds 2 --deadline 300`, then the same with
    `--counters` alone for the instructions. A run the deadline stops is
    kept and explained, and not run again.
  - The crate alone: `pg-regex-check classes` writes the classes of
    `C`, `pg_c_utf8`, `pg_unicode_fast` and `und-x-icu` from the bench
    cluster; the columns `u`, `x`, `w` and the strings of
    `bench_regexp_scripts` are written to files by `\copy`; and `count
    --classes <file>` counts the patterns of the new cases and of their
    twins: the filter by `--filter`, the replacements with `g` by
    `--every`, the others by the default mode; in cycles by the
    maintainer, and in steps with `--budget 125506000`, the setting's
    default in the tool's unit, which says how many strings were given
    up and how many calls a batch of 64 took; their quotient, the cycles
    a step, of each pattern the crate takes under Unicode's classes over
    the strings of many scripts and over the URLs, set beside the 17
    cycles a step the budget's default was set by; and `--compile`, the
    cycles of compiling each pattern under each collation's classes,
    taken or refused, and of the step's first try before it, with no
    class, and the memory the compiled pattern holds.
  - The probe of the classes, directly: the function of the kernels'
    test module that builds a class's characters, called in a statement
    counted by pg_pmu's `EXPLAIN (ANALYZE, PMU)`, for `alnum`, the
    largest, and for the nine at once, under `C`, `pg_c_utf8`,
    `pg_unicode_fast`, `"und-x-icu"` and the stand's default collation
    of libc. And, end to end only, with no threshold of its own: the
    first and the second execution of `regexp_class_word_utf8` in a new
    session, under the same counter, which hold the probe, the
    compiling, the core's first rows and the warming of the executor;
    and the same pair for a pattern with `[:alpha:]` outside a bracket
    expression under `pg_c_utf8`, which names no class and so is taken
    at the first try, beside the same pattern with `[:alph]`.
  - After the counts, one timed run, as `docs/measuring.md` asks a time
    where tables of automata grow: `cargo ab measure --base <that
    commit> --family regexp --cases
    '^regexp_class_(word_(piece|utf8|icu|scripts|scripts_c)|alpha_g|space_g|space_utf8_g)$'
    --deadline 300`, without `--counters`, its repetitions lowered to
    fit the deadline, read beside the cycles with no threshold of its
    own: where it contradicts them, a stop for the maintainer.
- How: release builds of PostgreSQL 19rc2 without assertions, with ICU
  and pg_pmu, the build of the last counts, named with its path in the
  record; on an idle machine, after the maintainer's word
  (`docs/measuring.md`); cycles decide, instructions beside them. Every
  case is counted with Tessera on and off; the runs without Tessera are
  the control, whose move between the sides is the machine's. Each
  case's plan is read in `plans.txt`: the new cases by a batch filter or
  a batch projection at both sides, their call by the step's rows of
  the core at the base and by the crate at the end. The
  counters need root on macOS, so the maintainer runs the counts of
  cycles of the tool; its count of steps needs no counters. ClickBench
  and TPC-H match no class and are not run.
- Hypotheses:
  - Each new case the crate computes in at most half of the base's
    cycles: its twins took 0.26 to 0.45 of the core's over the short
    strings and some 0.05 over the URLs.
  - Each case under `C` within a twentieth of its twin's cycles a row:
    `\d` is `[0-9]` there, `\s` its six characters; `\w` holds 63
    characters where `[a-z]` holds 26, and `[^[:alpha:]]` 52 where
    `[^a-z]` 26, other classes of bytes but the same walk, a byte a
    step.
  - Each case under `pg_c_utf8` or `"und-x-icu"` the crate computes
    within a quarter of the same case under `C` over ASCII, and
    `regexp_class_word_scripts` within a half of its twin under `C`:
    larger tables, the same steps.
  - The guards as at the base, the core's at both.
  - The controls within their spread; the disassembly's walks as at the
    base.
  - No string of the family given up, nor a batch in a second call.
  - Under 17 cycles a step for the patterns the crate takes under
    Unicode's classes, over the strings of many scripts too.
  - The probe of `alnum` under `pg_c_utf8` under 50 ms and under ICU and
    libc under 20 ms, of the nine together under ten times that, so the
    second stage of decision 2 asked under the builtin provider; the
    compilings and refusals of the measured patterns within 90 ms, as
    the gate of task 2.4 calibrated them; the pair with
    `[:alpha:]` outside a bracket expression as its twin with `[:alph]`.
- Threshold: each new case the crate computes in fewer cycles than at
  the base, beyond the control's move; each case under `C` at most 1.1
  times its twin's cycles a row, and under `pg_c_utf8` or `"und-x-icu"`
  at most 1.5 times the case under `C`, `regexp_class_word_scripts` at
  most twice its twin, a loose bound, as the twin's `\w` of ASCII walks
  past the words of other scripts to the first letter of ASCII, some
  three times as far, so that the cycles a step below hold the walk of
  Unicode's classes; the guards within 5 per cent of the base's
  cycles; the controls within
  their readings' spread and the control's move; no loop of the
  disassembly longer without a reason; no string given up and no second
  call at the default; at most 17 cycles a step under Unicode's classes;
  the compiling of each pattern, taken or refused, with the step's try
  before it, within a tenth of a second, A4's bound of a compiling;
  the first execution of the pattern with `[:alpha:]` outside a bracket
  expression within 5 per cent of its twin's; the timed run not against
  the cycles. Past any of these, a
  stop for the maintainer's decision, with the crate's count of the
  case that passed it. And the second stage of decision 2 asked of the
  maintainer where the probe of one class passes 20 ms, or a pattern's
  probe a tenth of its compiling and the core's first rows, under a
  provider of the stand.

## Questions for the maintainer

None open: the maintainer answered every question of the plan on
2026-12-06, as "Decisions of the maintainer" records.

## Decisions of the maintainer

`openspec/config.yaml` asks a change's design for the maintainer's
decisions with their dates; the close leaves them out of the
capability's design.

- 2026-11-30: the work of a regular expression of `pg-regex` over one
  value is the accepted bound A4.
- 2026-12-03: regular expressions of everyday queries, by eight entries
  of the roadmap, this one among them; the classes taken under every
  deterministic collation, not under `C` and `POSIX` alone: Tessera
  builds once for a collation, by the core's own test of a character's
  class, the set of characters of each class, and gives the sets to the
  crate with the pattern; the place that reaches a collation's rules
  made by whichever of this change and `regexp-case-insensitive` came
  first, which was the second.
- 2026-12-04: the units of the crate's budget may change while the
  crate is not published.
- 2026-12-05, for `regexp-case-insensitive`, whose shapes this change
  extends: `TessRegexCollation`, a description with its size first,
  which the classes extend by later fields; the crate's `Options`,
  which carries the caller's facts as types, not functions; on
  PostgreSQL 18 a copy of the core's strategies for the C character
  type, the builtin provider and libc, and ICU left to the core.
- 2026-12-06, on the plan's questions, each as proposed:
  1. The classes of letters under the usual collations by (b4): a
     backward automaton built shrunk only where, built first unshrunk,
     it stays within a bound; behind a measure of the whole pattern,
     its size with each class counted as its ranges, refused before
     any automaton past a limit. The measure's weights, its limit and
     the bound are a starting point that the gate of task 2.4
     calibrates on PostgreSQL's own classes, so that nothing taken or
     refused passes 90 ms and nothing within that is refused without
     need; where no setting holds that, a stop for him. Refused: (a),
     the crate's automata as they are, past the tenth 13 times in the
     runs; (b1), every backward automaton shrunk, past it 68 times, and
     within it behind the measure only at a limit that loses the three
     fields; (b2), (b3) and a larger share of building; and the
     narrowings, (n2), no class of more than 128 ranges given, and (d),
     the C character type alone, kept as his choices at a stop.
  2. The sets in stages: first built for an entry while it compiles and
     freed after; then, only where the count asks, kept for the
     collation as entries of the cache, with the words of the rule
     "Kept memory within a bound" changed first by a pull request of
     contracts and designs alone. Refused: per entry alone; per
     collation from the first.
  3. The words of the rule "PostgreSQL's answer or a refusal" of
     pg-regex, as "The rule ... of pg-regex" proposes, by the pull
     request of contracts and designs alone of task 1.2, before the
     crate's code; the same day its review made the words exact, "each
     class of the collation it reads" for "each class it names", which
     is no new decision.
  4. The shape of the classes, as proposed: `Class`, `Classes` with
     `new` and `with`, and `Options::classes`; `ascii`, `blank`,
     `cntrl`, `xdigit` and `word` built by the crate in every reading;
     a class of the nine not given refusing the pattern; a limit of
     16 384 ranges in a pattern's classes; the bit `TESS_REGEX_CLASSES`
     and three fields after `ncases`, 44 bytes through them, at most
     36 864 rows, a class given within 4 096 ranges. Refused: one table
     of rows, nine slices or a function of the caller in the crate; the
     caller giving the four fixed classes; the rules of `C` for a class
     not given; the parsed classes shared among their uses; the classes
     read by `struct_size` alone, nine pairs of a pointer and a count,
     or a parameter of their own in the C API.
  5. PostgreSQL 18: a copy of its tests of a class for the C character
     type, the builtin provider and libc; no class given under ICU,
     whose patterns the core computes. Refused: the C character type
     alone on 18; ICU linked, which the rule "No collation library of
     Tessera's own" forbids.
- 2026-12-06, at the stop of the gate of task 2.1:
  `^\s*(\d+)\s+(\w+)` with its groups under `pg_unicode_fast`, built
  in the design's runs by the stand-in classes, is refused by the
  crate of today with PostgreSQL's own. The backward automaton of
  `(\w+)` needs 85.0 KiB to be built against a share of 83.6 KiB, where
  the stand-ins needed 83.2: PostgreSQL master's classes are of
  Unicode 17, the stand-ins of 16, and `\w` holds 808 ranges against
  803. Pinned as the outcome of the crate of today; (b4) builds it, its
  backward automata needing 25 to 29 KiB, and task 2.4 moves the pin.
  The gate's pins hold for the classes they were set with: a server of
  another version of Unicode may move a pattern near a bound, which
  task 2.6's `compare` reports without failing.
- 2026-12-06, after task 2.3, on the diagnosis of `pg-regex-boundary`:
  the ranges of the classes a pattern names, which a compiled pattern
  keeps in its parsed pattern and its automata, are the meaning of the
  pattern, as a folded `[aA]` is, not a fact of a collation the crate
  keeps. So the third sign does not show, and the boundary has not
  worn by it. He confirms the correction of the forecast of pg-regex's
  contract that task 2.3 made: a compiled value keeps the ranges of
  the classes its pattern names, as its meaning, and nothing of them
  as facts of a collation.
- 2026-12-07, on the gate's timed run of task 2.4: the measure weighs a
  class by the sequences of UTF-8 bytes it compiles to and counts `+`,
  `*` and `{n,}` as the copies their automaton holds, its limit stays
  5 000, and (b4)'s bound stays 192 KiB (see "The measure's
  calibration, at the gate"). The three negated classes refused once
  shrunk in 87 to 89.5 ms are left as a residual risk, short of a limit
  near 3 200 that would refuse 257 fast cases.
- 2026-12-07, on the stack the crate takes: Tessera checks the stack
  before it calls the crate, by way 1 of the plan put to him: the
  frames cut, the walkers of the engine's tree and a compiled value's
  answers boxed; a bound of the stack that compiling and each call take
  documented by the crate for a build that optimizes it, held by tests
  of the crate and of the entry points, the latter holding a bound of
  its own for the workspace's dev profile of debug kernels, and by a
  rule of pg-regex's contract; and the core's `check_stack_depth()`
  before compiling. Refused: the room under `max_stack_depth` with a
  fallback to the core, a public constant, an entry point, and a change
  of the rule of regexp-functions (see "The stack the crate takes").
- At the count of task 3.1, on the pair of the measurement plan: the
  first execution of a pattern with `[:alpha:]` outside a bracket
  expression under `pg_c_utf8` read 1.085 of the cycles of its twin
  with `[:alph]`, in one reading, past the threshold of 5 per cent.
  He had the pair repeated five times in turn, each pattern in a new
  session: the ratio of the first executions has a median of 0.998 and
  runs from 0.974 to 1.023, within the threshold, which the repeat
  meets.
- At the count of task 3.1, on the probe of the classes: in the first
  execution of `regexp_class_word_utf8` the probe of `alnum` took
  28.2 M cycles, 0.23 of the 124.5 M of the pattern's compiling, the
  core's first rows and the warming of the executor, past the tenth
  that asks the second stage of decision 2; no probe of one class
  passed 20 ms, the most `alnum` under libc, 18.7 ms. He kept the
  first stage, the sets built for an entry while it compiles and freed
  after, and sent the second stage to the roadmap with these numbers,
  which the close writes.

## Files

- `crates/pg-regex/src/tests.rs`, `crates/pg-regex/tests/data/`: the
  gate, the patterns of classes of Unicode taken or refused by the
  classes PostgreSQL master gives under `pg_c_utf8`, `pg_unicode_fast`
  and `und-x-icu`, kept as files, their memory, and their times in a
  release build; and the unit tests of the classes. Its pins, in
  `crates/pg-regex/tests/support/gate.rs`, which the live comparison
  reads too.
- `crates/pg-regex/src/automata.rs`: the backward automata built with
  `shrink` within the bound of (b4).
- `crates/pg-regex/src/search.rs`: the walkers of the engine's tree in
  boxes, built in a function of their own.
- `crates/pg-regex/tests/stack.rs`,
  `crates/tessera-capi/tests/regexp_stack.rs`: the bound of the stack,
  in the crate and through the entry points.
- `crates/pg-regex/src/parse.rs`: the classes, their reading without
  regard to case, the first member of a bracket expression told by its
  place, the limit of ranges, and the measure of a pattern that names
  a class with its weights and its limit.
- `crates/pg-regex/src/lib.rs`, `crates/pg-regex/README.md`: `Class`,
  `Classes`, `Options::classes`, their documentation and an example.
- `crates/pg-regex/src/properties.rs`, `crates/pg-regex/src/tests.rs`,
  `crates/pg-regex/tests/corpus.rs`,
  `crates/pg-regex/tests/support/corpus.rs`,
  `crates/pg-regex/tests/alloc.rs`,
  `crates/pg-regex/fuzz/fuzz_targets/pattern.rs`: the tests of the
  classes.
- `crates/pg-regex/tests/corpus/`: the corpus made again, with a file
  of classes for each of `C`, `pg_c_utf8`, `pg_unicode_fast` and
  `und-x-icu`.
- `openspec/specs/pg-regex/public-api.txt`,
  `openspec/specs/pg-regex/contract.md`,
  `openspec/specs/regexp-functions/contract.md`: the snapshot; the
  rules' words, by task 1.2; the rule of the stack of pg-regex.
- `tools/pg-regex-check/src/forms.rs`,
  `tools/pg-regex-check/src/corpus.rs`,
  `tools/pg-regex-check/src/hand.rs`,
  `tools/pg-regex-check/src/compare.rs`,
  `tools/pg-regex-check/src/count.rs`,
  `tools/pg-regex-check/src/main.rs`, and a module of the command
  `classes`: the recognizer, the worlds of classes and of refusals, the
  list written by hand, the comparison and its gate, the command
  `classes`, and the count by classes.
- `include/tessera/text.h`, `crates/tessera-capi/src/c/regex.rs`,
  `crates/tessera-capi/tests/text.rs`,
  `crates/tessera-capi/tests/regexp_alloc.rs`,
  `test/installed/layouts.c`: the bit and the later fields of
  `TessRegexCollation`; a compiled value's answers on the heap.
- `kernels/regexp.c`: the builder of the sets by release, the scan of a
  pattern's classes, the function that gives the builder to the test
  module; the check of the stack before compiling.
- `test/tessera_kernels_module_test.c`, `test/sql/kernels_module.sql`,
  `test/sql/types.sql`, `test/sql/source_scan.sql`,
  `test/sql/parquet.sql`: the tests.
- `tools/tessera-crosscheck/src/generate.rs`,
  `tools/tessera-crosscheck/src/schema.rs`,
  `tools/tessera-crosscheck/README.md`: the patterns and the characters
  drawn.
- `bench/pg/regexp.sql`, `bench/pg/README.md`: the family's cases,
  its tables `bench_regexp_spaces` and `bench_regexp_scripts`, and its
  guards.
- `docs/kernels.md`, `docs/limitations.md`, `docs/parquet.md`: the
  forms taken and the C API of the entry points.
- `docs/benchmarks/<date>-regexp-class-escapes/`: the record of the
  count, at the close.

## Tests

- `crates/pg-regex`: the gate of the automata over classes of Unicode;
  the worlds of classes and the list written by hand against the
  corpus, `tests/corpus.rs`; the worlds of refusals by both readings;
  the live comparison in CI and every night, with the gate's patterns
  under the server's classes; a property test of the classes against
  the model, for the first match and every match; unit tests of each
  escape, alone, negated and in a bracket expression, of each name, of
  `word`, of the four classes the crate builds, of `upper` and `lower`
  without regard to case, of a class not given, of a class given empty
  first in a bracket expression, of `Classes::with` over ranges out of
  order and overlapping, of the places of refusals, of the limit of
  ranges and of the measure, its shapes among them; the test of
  allocations and the fuzz target with classes; the
  snapshot of the public API; `tests/stack.rs`, the deepest shapes a
  search found, each on a thread of the bound of the stack.
- `crates/tessera-capi/tests/text.rs`: the scenarios "A word with
  classes", "Classes refused" and "Without the bit", under Miri too with
  small tables, a description allocated to 24 and to 44 bytes, a table
  not aligned and classes of 9, 32 and `UINT32_MAX`;
  `crates/tessera-capi/tests/regexp_alloc.rs`: no allocation in the
  calls over a word; `crates/tessera-capi/tests/regexp_stack.rs`: the
  same shapes through the entry points, with the flag of case and
  without it, within the bound of the stack.
- `test/tessera_kernels_module_test.c` and
  `test/sql/kernels_module.sql`:
  `tessera_test_kernels_module_regexp_stack()`, the check of the stack
  before compiling, with the stack's base put past `max_stack_depth`.
- `test/tessera_kernels_module_test.c` and
  `test/sql/kernels_module.sql`:
  `tessera_test_kernels_module_regexp_classes()`, the steps with classes
  under real collations by release, and every character of each set
  against the core's whole class.
- `test/sql/types.sql`, over a table's `Datum` values, and
  `test/sql/source_scan.sql`, over the test source's bytes form: the
  spec's scenarios, Tessera on against off; `test/sql/parquet.sql`: the
  forms among the functions of a Parquet column.
- `tools/tessera-crosscheck`: the patterns and the characters drawn.
- `tools/pg-regex-check`: its tests of the worlds of classes, of the
  derived classes, of the command `classes` and of the count by
  classes.
- The check of every row in builds with assertions, over all of these.

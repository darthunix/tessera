## Context

The capability regexp-functions computes `regexp_replace` without flags
and with the flags `g`, a start and a count, the filters `~`, `!~` and
`regexp_like(text, text)`, `regexp_match(text, text)`, its subscript and
`substring` by a pattern with the crate `pg-regex`
([its design](../../specs/regexp-functions/design.md)). The pieces this
change builds on:

- the **step** of each function in `kernels/regexp.c`, which reads the
  pattern and the other scalars for each batch, looks up the **entry**
  of the pattern in the **cache** of compiled patterns by the collation,
  the **use** (a filter, a match or a replacement) and the bytes of the
  pattern and of the replacement, and leaves to the core's function, a
  row at a time inside the step, every row the crate does not apply to;
- `replace_form`, which reads the flags of `regexp_replace` for each
  batch, takes empty flags and `g`, and leaves every other flag, `i`
  among them, to the core's function;
- the crate's two ways to compile, `Regex::new` with the pattern's
  groups and `Regex::new_without_groups` for a filter, which read a
  pattern as PostgreSQL reads it without flags: case matters.

PostgreSQL reads the flags with `parse_re_flags` (`regexp.c`): `i` sets
`REG_ICASE`, `c` clears it, `g` asks for every match and sets no flag of
compiling; the letters are read in order, so the last of `i` and `c`
wins, and any letter outside the core's list raises 22023, "invalid
regular expression option". `regexp_like` and `regexp_match` raise
22023 for `g`. `~*` and `!~*` compile with `REG_ADVANCED | REG_ICASE`
(`texticregexeq`, `texticregexne`; `char(n)` runs the same C), and add
`REG_NOSUB`, as a filter asks for no group.

With `REG_ICASE`, the core's compiler (`regcomp.c`, `regc_locale.c`)
gives each plain character of the pattern, and each single member of a
bracket expression (`brackpart` reads it as a plain character), the set
`allcases(c)`, the character's lower and upper case by the collation's
mapping of one character, `tolower(c)` and `toupper(c)`; each range of a
bracket expression written with `-`, `range(a, b, cases)`, the range
itself and the lower and upper case of each of its characters; and
complements a bracket expression with `^` after that. The string's
characters are not folded: a character of the string matches where it
is in the pattern's set. `allcases` holds the lower and the upper case
alone, not always the character itself: under `pg_c_utf8` a letter of
title case, as `ǅ`, gives `ǆ` and `Ǆ`, so neither the pattern `ǅ` nor
`[ǅ]` with `i` matches the string `ǅ`, where `[ǅ-ǅ]`, a written range,
does. The mapping is the collation's (`regc_pg_locale.c`):

- a collation of the **C character type**, `ctype_is_c` in
  `pg_locale_t` (`C`, `POSIX`, the builtin provider's `C`, as
  `ucs_basic`, and a libc collation whose `LC_CTYPE` is `C` or
  `POSIX`): `pg_ascii_tolower` and `pg_ascii_toupper` for a character
  up to 127, and the character itself beyond;
- the builtin provider's `C.UTF-8` and `PG_UNICODE_FAST`
  (`pg_c_utf8`, `pg_unicode_fast`): Unicode's simple mappings,
  `unicode_lowercase_simple` and `unicode_uppercase_simple`, `é` with
  `É`, `ı` with `I`, the Kelvin sign with `k`, `ſ` with `S`, `ς` with
  `Σ`;
- ICU: `u_tolower` and `u_toupper`, Unicode's simple mappings too,
  whatever the locale;
- libc for a language, `C.UTF-8` of libc among them: `towlower_l` and
  `towupper_l` of the locale, whatever its data say, a Turkish locale
  mapping `i` to `İ` and `I` to `ı`; but the database's default
  collation keeps the rules of `C` for the characters up to 127
  (`is_default`).

PostgreSQL 19 and master export that mapping of one character,
`pg_towlower` and `pg_towupper` of `utils/pg_locale.h`: the collation's
own methods, or the rules of `C` up to 127 where it has none
(`ctype_is_c`). PostgreSQL 18 keeps it static in `regc_pg_locale.c`, a
choice among five strategies by the collation's provider (`C`, the
builtin provider, libc's wide and one-byte functions, ICU); it exports
the case of whole strings, `pg_strlower`, `pg_strupper`, `pg_strtitle`
and `pg_strfold`, whose rules, as the full mappings of Unicode, are not
the engine's.

## Goals / Non-Goals

**Goals:**

- The core's results and errors for `~*`, `!~*`, `regexp_like` and
  `regexp_match` with flags and the subscript of the latter, and
  `regexp_replace` with `i`, computed by the crate under every
  deterministic collation, with the rules of the capability: the first
  rows to the core, the cache's bound, no memory taken by a call over a
  word, the budget of a call.
- A way of the crate to compile without regard to case by the mapping of
  one character its caller gives, as the core folds a pattern by its
  collation's, checked against PostgreSQL's answers under several
  collations as its other ways are.
- A shape that `regexp-class-escapes` builds its sets of characters on:
  the facts of a collation that Tessera builds by the core's rules and
  gives the crate when it compiles.
- Fewer cycles than the core's functions for these calls, and no change
  for the calls with regard to case, counted by the measurement plan.

**Non-Goals:**

- The classes of characters, `\w` and `[[:alpha:]]`: the change
  `regexp-class-escapes`, on the shape this change sets.
- Ranges beyond ASCII letters and digits: `regexp-brackets-and-escapes`.
- `ILIKE`, a pattern of LIKE, which is not a regular expression.
- Embedded options, as `(?i)` at a pattern's start, and the flags other
  than `g`, `i` and `c`.
- `~*` of `name`, as `~` of `name` is not taken.

## The whole

```
 a batch of the input
   │  the column: bytes form or Datum values; the pattern, the
   │  replacement, the flags, the start and N: scalars, each batch
   ▼
 the step of a filter, a match or a replacement (kernels/regexp.c)
   │
   ├─ the flags read: g (regexp_replace alone), i and c,
   │  the last of i and c deciding; ~* and !~* are i
   │     any other letter, g of regexp_like or regexp_match ──┐
   ├─ no collation, not UTF-8, a key too long ────────────────┤
   ├─ the cache: (collation, use, case, pattern, replacement) │
   │     on PostgreSQL 18, a collation whose mapping Tessera  │
   │       does not build there: the entry left to the core ──┤
   │     the core's first rows, or refused ───────────────────┼─► the
   │     the setting's rows reached, without regard to case:  │   core's
   │       the cases of the pattern's characters and of all   │   function
   │       of ASCII, by the collation's mapping of one        │   of the
   │       character (pg_towlower, pg_towupper on 19 and      │   call, a
   │       master), a table freed after compiling             │   row at a
   │       tess_regex_compile(_filter)(..., flags, &facts)    │   time
   ├─ for each word, within the budget of a call, as today    │
   └─ builds with assertions: each row against the core's     │
      function of the call, with its flags                    ┘

 the crate, once a pattern
   Regex::with_options(pattern, Options::new()
                                  .without_groups(filter)
                                  .case_insensitive(cases))
     │   cases: a Cases, the caller's rows (character, lower,
     │   upper), checked ascending when it is made
     ▼
   the parser folds by the rows, as allcases: a plain character
   or a single member, its lower and upper case; a written range,
   itself and the cases of each character; a bracket expression
   with ^ complemented after; a character the rows lack refuses
   the pattern
     │
     ▼
   the tree, the literals, the automata and the division of today,
   over the folded pattern
```

## Decisions

### The calls taken

Registered under a deterministic collation
(`TESS_FUNCTION_DETERMINISTIC_COLLATION`), strict, read in the bytes
form, a column first and the other arguments scalars:

- as predicates: `~*` of `text`, `texticregexeq`, OID 1238, and `!~*`,
  `texticregexne`, 1239; of `char(n)`, `bpcharicregexeq`, 1656, and
  `bpcharicregexne`, 1657, the string with its trailing spaces as for
  `~`; `regexp_like(text, text, text)`, 6264;
- as a value of `text[]`, with `TESS_FUNCTION_SUBSCRIPT`:
  `regexp_match(text, text, text)`, 3397 (see "A subscript of a function
  of three arguments");
- `regexp_replace(text, text, text, text)`, 2285, and
  `regexp_replace(text, text, text, int4, int4, text)`, 6251, already
  registered, take `i`.

Left to the core, as today: a collation that is not deterministic, for
which the core raises its error; `~*` and `!~*` of `name`
(`nameicregexeq`, 1240, and `nameicregexne`, 1241), as `~` of `name`
is; a pattern, flags, a start or a count that is a column, which make
a call of two columns; `ILIKE`.

Refused: **only `~*` and `!~*`, the functions with flags left to the
core.** The same compiled value serves them, and
`regexp_like(s, p, 'i')` and `(regexp_match(s, p, 'i'))[1]` are the
everyday forms that `~*` does not write.

### The flags of a call

The step reads the bytes of the flags, a scalar, for each batch, before
it looks up its entry, as `replace_form` reads them today: `g`, for
`regexp_replace` alone, asks for every match; `i` makes case not matter
and `c` makes it matter, the last of the two deciding; any number of
each, in any order, as the core reads them. Any other byte leaves the
call's rows to the core's function, which raises the core's error where
it has one: a letter outside the core's list, flags that begin with a
digit for 2285, and `g` for `regexp_like` and `regexp_match`. A letter
the core takes but the step does not, as `x`, `n`, `s` or `t`, is the
core's too. `~*` and `!~*` are calls whose case does not matter.

Empty flags and flags whose last of `i` and `c` is `c` compile as the
call without flags: `regexp_like(s, p, 'c')` shares the entry of
`regexp_like(s, p)` and `s ~ p`, and `regexp_match(s, p, '')` that of
`regexp_match(s, p)` and `substring(s FROM p)`, as the core compiles
them alike.

Refused:

- **A list of whole flags**, as `""`, `g`, `i`, `gi` and `ig`. It
  leaves `c` after `i` and the letters written twice to the core for no
  rule, where a loop over the letters is as short.
- **The core's `parse_re_flags` copied in full.** The letters the crate
  does not follow, as `n` and `x`, would still go to the core; `s` and
  `t`, which change nothing, few queries write.
- **The flags decided by the planner where they are a constant.** A
  parameter of a generic plan gives them for each batch, as it gives
  the pattern.

### The cases of a collation: built by Tessera, followed by the crate

The maintainer chose on 2026-12-05 that the crate follows every
deterministic collation: Tessera gives it the core's mapping of one
character under the call's collation, and the crate folds the pattern
by it as `allcases` and `range` do. So no collation is left to the core
for its cases, but on PostgreSQL 18 where Tessera cannot build the
mapping (see "PostgreSQL 18").

**What the crate needs.** The core folds the pattern's characters, not
the string's, and only by `tolower` and `toupper` of one character. So
the crate needs, for each character it folds, its lower and its upper
case: the characters of the pattern, and the characters of each range
it takes. The crate's ranges are of ASCII letters of one case or of
digits. So the cases of every character of the pattern and of all of
ASCII cover every character the crate folds today.

**The table.** When an entry without regard to case is compiled, once,
the step builds a **table of cases**: the pattern's code points, read
from its UTF-8, and the 128 ASCII characters, each with its lower and
its upper case by the collation's mapping, sorted by the character, no
repeats. A pattern of at most 4 000 bytes, the longest the cache keeps,
gives at most 4 128 rows of 12 bytes, some 50 KB at most and a few
hundred bytes for most patterns; two calls of the mapping a row. The
builder checks each case it gets: one that is not a character of
Unicode, a surrogate or a value past U+10FFFF, which a library of the
system could give though none known does, marks the entry left to the
core's function, which answers by its own sets, as a refused pattern
is; the C API never receives such a row. The table lives in the call's
memory for the compiling alone: the crate's
parser folds the pattern into its parsed form and keeps nothing of it,
so the compiled value is what it was. `tess_regex_compile` and
`tess_regex_compile_filter` take it beside their word of flags (see
"The entry points").

**The mapping**, on PostgreSQL 19 and master:
`pg_newlocale_from_collation` of the entry's collation, then
`pg_towlower` and `pg_towupper`, the functions `allcases` and `range`
call, for every provider. A collation of the C character type gives the
rules of `C`; the builtin provider and ICU give Unicode's simple
mappings; libc gives its locale's, a Turkish one `İ` for `i`. Exact by
construction: the same function the engine calls.

**The crate's side.** The crate takes the table as a type of its own,
`Cases`, a view of the caller's rows of a character, its lower case and
its upper case, checked ascending by the character when it is made, in
its `Options`, and reads it only while it compiles. A character it must
fold and the rows lack refuses the pattern, so that its caller leaves
it to PostgreSQL; `tessera-capi` turns the C table into such rows,
checking each value, so a character outside the table, as one of a
range beyond ASCII once `regexp-brackets-and-escapes` takes such
ranges, refuses until that change widens the table. A type, not a
function of the caller, so that no code of the caller runs inside the
crate's compiling: the crate promises that no call panics, whatever its
input, and a function could panic there.

**What `regexp-class-escapes` builds on.** That change gives the crate,
by the maintainer's decision of 2026-12-03, sets of characters of each
class that Tessera builds once for a collation by the core's rules. It
reuses this change's three pieces: the one place in `kernels/regexp.c`
that reaches a collation's rules of characters, with its split between
PostgreSQL 18 and 19; the C API's description of a collation's facts,
`TessRegexCollation`, a struct with its size first, which gains the sets
beside the table of cases without a new parameter; and the crate's
`Options`, which gains a type of the sets beside `Cases`, both borrowed
while compiling. The sets differ in shape, ranges over all the
characters a class holds, not rows for the pattern's characters, so they
are built and bounded by that change.

Refused:

- **A callback across the C boundary**, the crate calling Tessera's C,
  which calls `pg_towlower`, while it compiles. The entry points promise
  not to call PostgreSQL, an error raised there would jump across the
  frames of Rust, which is undefined, and PostgreSQL 18 has no such
  function to call.
- **A table of a collation kept for the process**, every character's
  cases or those met so far. Memory outside the cache's bound or a
  second kind of entry, against the contract's rule "Kept memory within
  a bound", and 1.1 million rows for a whole table; a table a compiling
  costs a few microseconds.
- **The cases the crate takes from Unicode's tables**, `regex-syntax`'s
  `case_fold_simple`: not the collation's under libc, a Turkish locale
  among them, and the workspace builds `regex-syntax` without its
  tables.
- **The C character type alone, or patterns of ASCII alone under a
  collation that maps ASCII as `C`** (the plan's first ways): the
  maintainer chose every deterministic collation.

### PostgreSQL 18

PostgreSQL 18 does not export the mapping of one character. Its regex
engine chooses a strategy when it sets its collation
(`pg_set_regex_collation`), and maps a character by it
(`pg_wc_tolower`, `pg_wc_toupper`):

- the C character type, `ctype_is_c`: `pg_ascii_tolower` and
  `pg_ascii_toupper` up to 127;
- the builtin provider: `unicode_lowercase_simple` and
  `unicode_uppercase_simple`, which 18 exports from
  `common/unicode_case.h`;
- libc in UTF-8: `pg_ascii_*` up to 127 for the default collation
  (`is_default`), else `towlower_l` and `towupper_l` of the locale's
  `info.lt`, both in `pg_locale_t`;
- ICU: `u_tolower` and `u_toupper` of ICU's library, which the backend
  links but an extension reaches only by linking ICU itself;
- libc in another encoding: not reached, as the crate needs UTF-8.

So Tessera can build the same table on 18 for the C character type,
the builtin provider and libc by a copy of those few lines over 18's
exports and the fields of its `pg_locale_t`, chosen by `provider`,
`ctype_is_c` and `is_default` as the engine chooses. ICU stays the
core's on 18: its mapping needs ICU linked into the kernels' module,
which the rule "No collation library of Tessera's own" of string-bytes'
contract forbids, and `check-collation.sh` checks, so that every
comparison under a collation is made by the one library the server
loaded. The copy is a second writing of the core's choice, for one
release; the check of builds with assertions on 18 in CI compares every
row the crate computes there with the core's function, under the
collations its suites name. This is a trade-off no rule settled; the
maintainer chose on 2026-12-05 the copy for `C`, the builtin provider
and libc, and ICU left to the core on 18, the entry left to the core
when it is made.

### The crate: a pattern compiled without regard to case

The API, as the maintainer chose on 2026-12-05, `Options` with the
table of cases the crate follows every collation by, `Cases`:

```rust
/// The lower and upper case of characters under a collation, as its
/// caller read them: rows of a character, its lower case and its upper
/// case, borrowed, ascending by the character. Owns no memory.
#[derive(Clone, Copy, Debug)]
pub struct Cases<'a> { /* private */ }

impl<'a> Cases<'a> {
    /// The rows, or `None` where they do not ascend strictly.
    pub fn new(rows: &'a [(char, char, char)]) -> Option<Cases<'a>>;
}

/// How a pattern is read: with its groups or without them, as
/// PostgreSQL compiles for a caller that asks for no group, and with
/// regard to case or without it, by the cases its caller gives, as
/// PostgreSQL compiles with the flag `i` under the collation they come
/// from. `Options::new()` is `Regex::new`'s reading.
#[derive(Clone, Copy, Debug, Default)]
pub struct Options<'a> { /* private */ }

impl<'a> Options<'a> {
    pub const fn new() -> Options<'a>;
    pub const fn without_groups(self, yes: bool) -> Options<'a>;
    /// Without regard to case, by `cases`.
    pub const fn case_insensitive(self, cases: Cases<'a>) -> Options<'a>;
}

impl Regex {
    /// Compiles `pattern` read as `options` say, or refuses it.
    pub fn with_options(pattern: &str, options: Options<'_>)
        -> Result<Regex, Refusal>;
}
```

`Regex::new` and `Regex::new_without_groups` stay, the first two
readings. The documentation of `with_options` and of `Cases` holds the
rules of the reading, its forms and limits, the refusal of a character
whose cases the rows lack, and the collation under which its answers
are PostgreSQL's; the spec promises them by a link there, and this
section gives the idea.

The parser folds, as `allcases` and `range` fold: a plain character and
a single member of a bracket expression become the class of its lower
and upper case, which may leave the character itself out, as `ǅ`
does; a written range keeps itself and gains the cases of each of its
characters; a bracket expression with `^` is complemented after. A
character whose cases are itself alone, as a digit or a sign, stays a
plain character, so the runs of literals keep it. The folded pattern is
an ordinary parsed pattern: the tree, the literals, the automata and
the division take it as they take any bracket expression, with no change
of their code. A class counts one in the size, as the character did, and
a refusal keeps its place, so the forms and limits are those of the same
way with regard to case. The automata may differ in memory near a bound,
as the folded pattern has other states: `aA` reads as `[aA][aA]`, whose
walks from overlapping starts go on where those of `aA` stop.

What the folding changes downstream, with no code of their own:

- **The literals a match begins with.** `regex-syntax` reads them from
  the expression, a class of two characters as two literals, of
  different lengths where the cases differ in bytes, as `ſ` of two bytes
  and `S` of one, or the Kelvin sign of three and `k` of one: `google`
  has 64, from `google` to `GOOGLE`, within the crate's bound of 64
  literals of up to 16 bytes, and a longer run is cut shorter, as
  `regex-syntax` cuts any set past it. Their search is one of many
  literals, `Teddy` of `aho-corasick` through `regex-automata`, fast
  where the shortest is of 3 bytes or more, in place of `memchr`'s
  search of one.
- **A literal every match holds.** A run of characters breaks at a
  class, so only the runs of characters without other cases remain, as
  `/` and `://`. Where no such run is worth a search, the check is not
  made, and a batch drops a check that refused none of its first
  sixteen strings, as today.
- **The common start of the literals**, compared at `^`: only the bytes
  before the first character with other cases, often none, as `http`
  is lost to `^HTTPS?://`.
- **Ranges and bracket expressions**: classes of more ranges, of
  characters of several lengths in bytes, the same automata otherwise.

All of these stay within the bounds of today: the literals within their
count and length, the automata within their memory and building.

The model, the reference of the property tests, reads the parsed pattern
as it does today, so it checks the tree, the automata and the division
over the folded pattern; the folding itself, in the parser the model
shares, is checked by PostgreSQL's answers under several collations: the
worlds of case of the corpus, the list written by hand and the live
comparison.

Refused:

- **A function of the caller**, `&dyn Fn(char) -> Option<(char,
  char)>`, in place of `Cases`: no type to add, but the caller's code
  would run inside the crate's compiling, where a panic breaks the
  crate's promise that no call panics; catching it needs the unwinding
  of panics, which a caller built with `panic = "abort"` does not have
  (refused on 2026-12-05).
- **Two constructors**, and **a flag argument of `Regex::new`**: refused
  by the maintainer on 2026-12-05.
- **The folding in `automata.rs`, apart from the parser**, so that the
  model would fold by its own comparison: it would touch the building of
  the expressions, the literals and the model; PostgreSQL's answers
  check the parser.
- **A pattern folded by Tessera**, each letter written as a bracket
  expression of its cases before `Regex::new`: a second parser of the
  syntax outside the crate whose corpus checks it, as the capability
  refused for `(` read as `(?:`.
- **A search of literals without regard to case of its own**, or
  `aho-corasick`'s `ascii_case_insensitive` called by the crate: ASCII
  only, and a direct dependency that the contract's rule "Free of
  Tessera and of PostgreSQL" does not allow.

### The rule "PostgreSQL's answer or a refusal" of pg-regex

The rule says that no pattern the crate takes has a match or a group
other than PostgreSQL's "in a server in UTF-8 under a deterministic
collation". A pattern compiled without regard to case cannot keep these
words as they stand: its answers are PostgreSQL's under the collation
whose cases its caller gave, and differ under another, as `i` under a
Turkish collation and under `pg_c_utf8`. So the pull request of task
1.2, of contracts and designs alone, changes its words, which the
maintainer decides by its merge, in the words he confirmed on
2026-12-05:

> No pattern the crate takes that PostgreSQL compiles has, for a string
> of valid UTF-8 without U+0000, a match or a group other than
> PostgreSQL's in a server in UTF-8 under a deterministic collation, or,
> for a pattern compiled without regard to case, under a deterministic
> collation whose lower and upper case of each character the pattern
> folds are those its caller gives, so that a caller that leaves every
> refused pattern to PostgreSQL and gives each pattern without regard to
> case its collation's cases gives PostgreSQL's answers everywhere.

Its checks keep their items and gain the tests of the worlds of case.

### The rule "The crate computes a taken pattern" of regexp-functions

The rule lists the kinds of rows of a pattern the crate takes that the
step leaves to the core's function, and its review fails any condition
of `kernels/regexp.c` it does not name. Two marks of an entry without
regard to case send every row of a pattern the crate takes to the
core's function: on PostgreSQL 18, a collation whose mapping Tessera
does not build there; and on every release, a mapping that gives a case
that is not a character of Unicode, which the builder finds when the
entry compiles. So the same pull request of
task 1.2 adds that kind to the rule's list, as `regexp-replace-forms`
named its kinds, and its condition to the review; the maintainer
decides it by its merge. The words he confirmed on 2026-12-05:

> - the patterns read without regard to case whose cases Tessera does
>   not give the crate: on PostgreSQL 18 under a collation of ICU,
>   whose mapping of one character it does not build there, and on
>   every release where the mapping gives a case that is not a
>   character of Unicode; every row of them;

and in its review: "the marks of an entry without regard to case left to
the core for its collation's provider on 18 and for a case not of
Unicode, in the filter, the match and the replacement"; on 19 and
master the item keeps its part of a case not of Unicode. The kind is
counted: the kernels'
test module reads the rows the crate computed under each collation, so
a row that reaches the core another way fails it. Its test,
`tessera_test_kernels_module_regexp_case()`, joins the rule's checks in
task 2.7, once it exists, as a check in CI may gain items.

### The cache's key

Was: the collation, the use, the pattern and the replacement. Will be:
also whether case matters. The core compiles a pattern without regard to
case with `REG_ICASE`, so its "too complex" and its errors may differ,
and the crate compiles it another way: an entry shared with the same
pattern with regard to case could lose an error of the core, as the
capability's design says of the use. The case is a field of the key
beside the use, hashed and compared with it; the uses stay three. The
collation is in the key already, so an entry's table of cases is the
collation's: it is built when the entry is compiled, not kept.

Refused:

- **Three more uses**, a filter, a match and a replacement without
  regard to case. Six values where two fields say the same.
- **The core's flags in the key in place of the use**, refused by the
  capability's design, as before.

### The entry points

`tess_regex_compile` and `tess_regex_compile_filter` gain a word of
flags, `uint32 flags`, whose one bit now, `TESS_REGEX_CASE_INSENSITIVE`,
`0x1`, `tessera-capi` passes to the crate's options, and a pointer to a
description of the collation's facts, `const TessRegexCollation *`:
its size first, then a pointer to the table of cases and its count of
rows, at most 4 128, the most a pattern the cache keeps can need; the
spec draws the description and the table, with the rules of the
pointer, the count and the size. With the bit set the description is
required, its table read only while compiling; a description missing
or shorter than its fields, a count past the most, a table out of order
or a row that is not of characters of Unicode, and a bit not defined,
fail the call with a status before a row is read past the count's
check, so that a later flag cannot be given to a library that does not
know it and the check stays within the bound of a pattern. Their one
caller, `regex_compile` of the step, passes the entry's case and the
table it built. The values compiled are `TessRegex` as before, and the
calls over a word read them as any other. `.github/entry-points.txt`
keeps their class, `constant` on A4: the table's check reads at most
4 128 rows.

Refused:

- **A parameter `bool case_insensitive`, and the table as two loose
  parameters**: each later flag and each later fact, as the classes,
  would change both signatures and their callers again (the
  maintainer's decisions 3 and 6).
- **Two more entry points**, as `tess_regex_compile_filter` was added
  beside `tess_regex_compile`: four ways to compile for two readings.

### A subscript of a function of three arguments

`(regexp_match(s, p, 'i'))[n]` is the way to read one group without
regard to case, as `substring` takes no flags. `TESS_FUNCTION_SUBSCRIPT`
promises "at most two arguments of its own", the compiler's three less
the subscript when the flag came. The compiler takes six since the
forms of `regexp_replace` with flags came, and reads no count of the
flag. So the promise becomes "at most five arguments of its own, one
fewer than the calls the compiler takes", in the comment of
`tessera/function.h`, `docs/function.md` and the requirement "A
subscript computed by a batch function", and `regexp_match(text, text,
text)` is registered with the flag, as the maintainer chose (decision
4). Its step tells the subscript by the count of arguments, its
function's own and one; its core's function is called with the
arguments but the subscript, as today.

Refused: `regexp_match` with flags registered without the flag, and a
promise of three; by the maintainer's decision 4.

### The rows of the core, and the check of builds with assertions

The rows of the core call the call's own function with every argument:
`texticregexeq` and `texticregexne` (`char(n)` runs the same C),
`regexp_like` and `regexp_match` of three arguments, the latter with
`array_get_element` for a subscript, and the functions of
`regexp_replace`. The frame takes six arguments already. In builds with
assertions each row the crate computes is checked against that function
under the call's collation, as before: under every collation the suites
and the crosscheck name, the table Tessera built and the crate's folding
by it are checked against the core's own compiling, row by row.

### Correctness

- **The probe of a case.** The corpus, the live comparison and the
  kernels' test ask the core the same question: does the character `d`
  match the pattern of the one character `c` without regard to case, by
  `regexp_like(d COLLATE x, c, 'iq')`, `q` reading the pattern as a
  quoted literal, so that a sign of ASCII, as `.`, `[` or `(`, is the
  character itself and not syntax. `d` is one character, so a match is
  `d` in the core's `allcases(c)`. U+0000, which no `text` holds, is
  neither asked nor folded; the crate's rows of ASCII hold the other
  127.
- **Cases derived among some characters.** The tools have no PostgreSQL
  function of the mapping to call, so they derive a character's cases
  from the probe among the characters they ask about: those of the
  strings compared and of ASCII. A pattern's character whose cases the
  probe finds two of gets them as its lower and upper case; one, that
  one twice; none, as `ǅ` when neither `ǆ` nor `Ǆ` is among them, a
  character of the Private Use Area that no string holds, twice, so
  that its class matches no character of the strings, as the core's
  does not. A case outside the characters asked about changes no
  answer, as no string holds it.
- **Cases for strings the tool does not hold.** `pg-regex-check cases`
  writes a table for counting the crate over a file of strings it reads
  without a server, so its table must be complete, not complete among
  some strings: a pattern `é` under `pg_c_utf8` needs `É` though no
  string of ASCII asks about it. So for each character `c` it probes
  the candidates `c`, the characters of `lower(c)`, `upper(c)` and
  `initcap(c)` under the collation, and the 127 of ASCII. It takes only
  the collations whose engine's mapping lies among them: `C`, `POSIX`
  and `ucs_basic`, whose mapping is ASCII's; the builtin provider, whose
  `lower`, `upper` and `initcap` of `C.UTF-8` are the simple mappings
  the engine uses, and those of `PG_UNICODE_FAST` its full mappings,
  which hold the simple ones among their characters, as Unicode's
  special cases keep the simple mapping in the character itself, its
  full lower or upper case, or its title case, as `ᾳ` keeps `ᾼ`; ICU's
  root, `und-x-icu`, whose full mappings are Unicode's; and libc, whose
  `lower` and `upper` map each character by the `towlower_l` and
  `towupper_l` the engine calls, ASCII covering the default collation's
  rules of `C`. It refuses every ICU collation but the root, whose
  tailored full mappings, as Lithuanian's `Ì` to `i̇̀`, may leave the
  simple one out. The tool's test checks the table it writes for the
  characters of the worlds of case against the derived cases of the
  corpus under the three collations of the corpus.
- **The corpus.** `pg-regex-check corpus` asks its cluster, in UTF-8,
  **worlds of case** under three collations whose cases do not depend on
  the machine: `C`, `pg_c_utf8` and ICU's `und-x-icu`, a file each with
  the derived cases of its characters. Each world's patterns are of the
  atoms `a`, `A`, `é`, `ſ`, the Kelvin sign, `ǅ`, `σ`, `ς`, `.`,
  `[a-c]`, `[ǅ]` and `[^A]`: every atom alone, with `?`, `*` or none,
  inside a group that captures or not, with both anchors and without,
  144 patterns; and two atoms of `a`, `ſ` and `ǅ`, each with `*` or
  none, a group that captures around one or none, with both anchors and
  without, 216 patterns; each compiled with its groups and without
  them. The strings are the empty one, each of the fifteen characters
  `a`, `A`, `é`, `É`, `s`, `S`, `ſ`, `k`, the Kelvin sign, `ǅ`, `ǆ`,
  `Ǆ`, `σ`, `ς` and `Σ`, and every pair of `a`, `A`, `ſ`, `S`, `ǅ` and
  `ǆ`: 52. For each pattern and string, the bounds of the match and of
  its groups, asked of `regexp_instr(s COLLATE x, p, 1, 1, end, 'i',
  group)`, the match alone with the group 0, which the core compiles
  without its groups, and the string `regexp_replace` returns with `gi`
  and `[\&]`: some 56 000 answers and as many strings for the three,
  after the rows of the cases a line of answers and a line of strings
  for each pattern, 861 lines and about 170 KB a file, half a megabyte
  for the three. The task checks the files' sizes and the package's by
  `cargo publish --dry-run`, and narrows the pairs where a file passes a
  megabyte. CI makes them again on each supported release and compares,
  as the others. A written range beyond ASCII, as `[ǅ-ǅ]`, is not of
  the crate's forms, whose ranges are of ASCII letters and digits until
  `regexp-brackets-and-escapes`: the list written by hand holds it with
  PostgreSQL's answer as the reference of that change, refused by the
  crate.
- **The list written by hand** gains lines without regard to case
  under each of the three collations: Q29's pattern in capitals over
  addresses of both cases, `google` over words of mixed case, `[a-f]`,
  `[A-F]` and `[^a]` against both cases, `k` and the Kelvin sign, `s`
  and `ſ`, `i`, `I`, `ı` and `İ`, `é` and `É`, `ǅ` and `[ǅ]` against
  `ǅ`, `σ`, `ς` and `Σ`, a pattern whose literals pass the crate's 64,
  compiled both ways; and `[ǅ-ǅ]`, refused.
- **The live comparison** compiles half its drawn patterns without
  regard to case, both ways, its strings with capitals and with the
  characters above, the cases derived among the characters of the
  strings it compares and of ASCII; under the C locale, and every night
  also under ICU's `en-US` and, with a new `--libc-locale`, under libc's
  `en_US.UTF-8` and `tr_TR.UTF-8`, which the night's job makes, whose
  data differ between machines and so are not kept in the corpus.
- **The model and the property tests** draw the reading without regard
  to case beside the others, with tables drawn from those of `C`, of
  Unicode's simple mappings over the characters above, and of a Turkish
  `i`, and strings with capitals.
- **The fuzz target** compiles any text the four ways, the table of `C`
  and a drawn one, and builds `Cases` of drawn rows, which it refuses
  out of order.
- **The locales in CI.** No job makes a locale today, and a runner of
  Ubuntu has `C.UTF-8` alone. Every job that runs the suites, the
  crosscheck or the live comparison under libc's collations gains a step
  that makes `en_US.UTF-8` and `tr_TR.UTF-8` by `locale-gen` before its
  clusters are made, so that `initdb` imports them: in `ci.yml`, the job
  `postgres`, whose suites run on PostgreSQL 18, 19 and master and whose
  crosscheck follows them, and the job `sanitizers`, whose suites run
  under the sanitizers; in `nightly.yml`, the job `postgres`, its
  suites, its crosscheck and its live comparison, and the job
  `sanitizers`, its crosscheck. The runner of macOS has both. Where
  `GITHUB_ACTIONS` is set and a locale is missing, the kernels' test and
  the crosscheck's setup fail rather than fall back, so that CI always
  tests libc's branch.
- **The suites**: `test/sql/types.sql` and `test/sql/source_scan.sql`,
  Tessera on against off, under `"C"`, `"POSIX"`, `ucs_basic`, the
  database's default collation (`C.UTF-8` of glibc in CI), `pg_c_utf8`,
  ICU's `"und-x-icu"`, and the collations of libc for a language and
  Turkish that the suite makes, `en_US.UTF-8` and `tr_TR.UTF-8`, or
  `C.UTF-8` where a machine lacks one, as `tessera-crosscheck` makes its
  `lc`: the names of libc's locales differ between macOS and Linux;
  each query's output says only that both modes agree, so the expected
  files do not depend on which was made. The counts of the crate's rows
  are read only under `"C"` and `pg_c_utf8`, the same on every machine.
- **The kernels' test module** calls each step without regard to case
  over real collations, those the scenario "The rows the crate computes
  under a collation" names, resolved by name: each row against the
  core's function, and the rows the crate computed, by release. It also
  checks the table of cases alone: under each of those collations and a
  Turkish one, for the characters of the worlds of case, `i`, `I`, `ı`,
  `İ` and the 127 of ASCII, each row of the table Tessera builds against
  the probe of the core, on 19 and master by `pg_towlower` and on 18 by
  the copy of its strategies; it reaches the builder by a function of
  the kernels' module through `load_external_function`, as it lowers
  the cache's bound. Where `GITHUB_ACTIONS` is set and a locale of the
  test is missing, the test fails rather than fall back, so that CI
  always tests libc's branch.
- **A Turkish default.** On 18 the builder must follow `is_default`:
  the default collation of libc keeps the rules of `C` up to 127, so
  `i` upper-cases to `I` in a database whose locale is Turkish, and to
  `İ` under an explicit Turkish collation, by glibc's data, which CI
  has; macOS's locale of that name may map ASCII as `C`, and the test
  then compares the same answers. A collation of the suites
  cannot show it, as none of them is a default but CI's `C.UTF-8`, whose
  rules of ASCII are `C`'s either way. So `test/sql/kernels_module.sql`
  makes a database whose locale is libc's `tr_TR.UTF-8`, connects to it,
  creates the extension and the test's function, runs there the table's
  test and `~*` of `i` and `I`, Tessera on against off, under its
  default collation and an explicit Turkish one, and drops it. The block
  prints nothing when it passes, so its expected output is the same on
  a machine without the locale, where it is skipped, but in CI, where
  its absence fails as above.
- **`tessera-crosscheck`** draws `~*`, `!~*`, `regexp_like` and
  `regexp_match` with the flags `i`, `c`, `ic`, `ci` and `g`, and
  `regexp_replace` with `i`, `gi`, `ig`, `c` and `gx`, under a list of
  collations of their own: `C`, `pg_c_utf8`, `lc`, ICU's `und-x-icu`,
  and `tr`, a Turkish collation of libc that its setup makes, as it
  makes `lc`; with patterns in capitals and with the characters above,
  the letters `i`, `I`, `ı` and `İ` among them, of which its table of
  strings gains a word each, so that a pattern of one meets the others.
  The direct draws of the others, as LIKE, the comparisons and the
  keys, keep their collations; a result of a regular expression carries
  the collation of its argument into what uses it, as `upper`, a
  grouping, an order or LIKE over it, which the tool keeps as more
  cover. The new choices change the random stream of the one tree
  of strategies, so a kept seed draws other queries after this task, as
  after any change of the generator. Its cluster is made with
  `--no-locale`, so its default collation is `C` and not a collation of
  its own. In CI and every night, under the sanitizers too.

### Bounded calls

Unchanged. A pattern without regard to case walks the same kind of
automata, a byte a step; a search of many literals is a scan of the
literals, a unit of the budget of a call as a scan of one literal is,
its steps the bytes it passes. The default of
`tessera.regexp_call_budget` was set by the costliest steps, the walks
over pieces of the divisions of 32 groups, which the folding does not
make costlier. The table of cases is built once a compiling, at most
4 128 rows of two calls of the mapping, part of compiling, which A4
accepts within a tenth of a second. The classes of
`.github/entry-points.txt` and the sentence of A4 stay. The runs of
validation of the measurement plan count the strings of the family's
patterns without regard to case under the default budget: none given
up, no batch in a second call.

### The forecasts and the rules of the contracts

`pg-regex`'s forecast names "Flags such as `i` or `n`. The parser and
the automata it builds; not the tree, the division, or the search from
a place and the replacement of every match, which `g` reads." The change
touches the parser, which folds, and the public API, `Options` and
`Regex::with_options`, which carries the flag and the caller's mapping
of cases. The automata are built from the folded pattern by the code of
today, and the literals, the tree, the division and the search do not
change. The forecast does not name an input of a collation's rules that
a caller gives: a departure, the fourth over the boundary of the
roadmap's entry `pg-regex-boundary`, which calls for the diagnosis
again. So the crate's task makes it first: each new item, whether a
caller other than Tessera needs it, and whether it names a caller's
use. A mapping of one character's cases is PostgreSQL's rule under a
collation, which any caller in a database needs to give its answers; it
names no word of 64 rows, mask, cache or step. If the boundary has
worn, a stop for the maintainer before anything is added; if not, the
forecast is corrected to name the facts of a collation a caller gives,
the cases of characters and later the sets of the classes, in the
parser and the public API, and the entry records the departure and the
diagnosis. One rule changes its words: "PostgreSQL's answer or a
refusal", in task 1.2.

regexp-functions' forecast names, for "the flags ..., such as `i` with
`~*` and `!~*`, the flags of `regexp_match` and `regexp_like`": the
crate's API and corpus, the steps, which read the flags as the forms of
`regexp_replace` read them, and the entry points; the cache's key by a
use for each set of flags; and the rows of the core. The building of the
table of cases is in the step, and its passing in the entry points. The
promise of `TESS_FUNCTION_SUBSCRIPT` is the C API of batch functions,
which the forecast names under "A subscript or another form of a call's
result": a flag of the description in `tessera/function.h`. The filter
of the compiler of expressions took a predicate of exactly two
arguments, a value and a scalar or an operand, so `regexp_like(text,
text, text)` registered as a predicate stayed a row at a time; the
filter now takes a predicate of one value and scalars after it, up to
the six arguments any call takes, its rules for two arguments kept, in
`runtime/expr.c`, with no name of a function of regular expressions
there. The forecast names that change: "the count of arguments the
compiler of expressions, `runtime/expr.c`, takes, for a function of
more". That is the boundary of the roadmap's entry
`regexp-functions-boundary`, which asks its diagnosis before the next
change adds to it: the task that changes the promise and the filter
makes it first. The boundary has not worn: the compiler reads no count
of a flagged function's own arguments, as it bounds every call by the
same six, and names no function of regular expressions; the fact the
diagnosis found is the filter of two arguments.
The rules hold: "No memory in a call over a batch", as the calls are
those of today; "Kept memory within a bound", as the table lives for a
compiling and the compiled value gains nothing; "The automata in one
library". "The crate computes a taken pattern" gains a kind for
PostgreSQL 18, by the pull request of task 1.2. No part gains a rule
that a test cannot show, so the change has no `contract.md`.

### Where the code lives

The folding in `crates/pg-regex/src/parse.rs`; `Options` and
`Regex::with_options` in `crates/pg-regex/src/lib.rs`; the worlds of
case and the count without regard to case in `tools/pg-regex-check`.
The word of flags and `TessRegexCollation` of the entry points in
`crates/tessera-capi/src/c/regex.rs` and `include/tessera/text.h`; the
steps, the flags, the key's case and the table of cases, with its
builder by release, in `kernels/regexp.c`; the promise of the flag in
`include/tessera/function.h`; the filter of a predicate of more than two
arguments in `runtime/expr.c`. No crate gains a dependency, and no
module links a library of collations.

## Was and will be

- **The functions registered.** Was: `regexp_replace` and its forms,
  `regexp_match(text, text)`, `substring(text, text)`, `~` and `!~` of
  `text` and `char(n)`, `regexp_like(text, text)`. Will be: also `~*`
  and `!~*` of `text` and `char(n)`, `regexp_like(text, text, text)` and
  `regexp_match(text, text, text)`.
- **The flags read.** Was: empty or `g`, of `regexp_replace`. Will be:
  the letters `g`, `i` and `c`, of `regexp_replace`, `regexp_like` and
  `regexp_match`, `g` of the first alone.
- **The crate.** Was: two readings, with groups and without, case
  mattering. Will be: also each without regard to case, by the cases of
  each character its caller gives, by `Regex::with_options`.
- **The cache's key.** Was: collation, use, pattern, replacement. Will
  be: also the case; the table of cases built when an entry compiles.
- **The entry points.** Was: `tess_regex_compile` and
  `tess_regex_compile_filter` without flags. Will be: with a word of
  flags and a description of the collation's facts, its table of cases.
- **`TESS_FUNCTION_SUBSCRIPT`.** Was: at most two arguments of a
  function's own. Will be: at most five.
- **The filter of the compiler.** Was: a predicate of two arguments.
  Will be: also a predicate of one value and scalars after it, up to
  six arguments.
- **The contracts.** Was: PostgreSQL's answers under every deterministic
  collation; every row of a taken pattern the crate's but the kinds
  named. Will be: for a pattern without regard to case, under the
  collation whose cases its caller gives; and a kind more, the
  patterns whose cases Tessera does not give the crate.
- **The tools.** Was: the corpus, the comparison, the crosscheck and
  the family read case. Will be: also without regard to case, under
  several collations.

## What we do not do

- **The classes of characters** and **ranges beyond ASCII letters and
  digits**: `regexp-class-escapes` and `regexp-brackets-and-escapes`,
  on the shape this change sets; the second widens the table of cases to
  the characters of its ranges, which `range` folds one by one.
- **PostgreSQL 18 under ICU**, as the maintainer chose: a finding for
  "Not placed".
- **Embedded options**, as `(?i)` at a pattern's start, and the flags
  `n`, `x`, `s`, `t` and the others: the core's.
- **`ILIKE`**: LIKE's track, not the crate's.
- **A count on x86-64**: the counts are of the M5 Pro, as before.

## Risks / Trade-offs

- [The table is wrong for some collation] → On 19 and master it comes
  from `pg_towlower` and `pg_towupper`, the mapping `allcases` and
  `range` use; on 18 from a copy of the engine's strategies, which the
  kernels' test module checks against the core's own matches for the
  characters of the worlds of case, and the check of builds with
  assertions on 18 in CI row by row.
- [A release changes the mapping's exported functions or 18's fields] →
  The suites and the nightly build on master fail to compile or to
  match; 18 and 19 are pinned.
- [A character the crate must fold is missing from the table] → The
  crate refuses the pattern, and the core computes it.
- [The search of many literals is slower than `memchr`'s] → Counted by
  the family's cases against their twins with regard to case and by
  `pg-regex-check count`, timed once after the counts; past the
  threshold, a stop.
- [A literal every match holds is lost to cased characters] → The
  search of the literals a match begins with remains; the count shows
  the cost.
- [The automata of a folded pattern pass a bound that the same pattern
  with case does not] → Refused, the core computes it; the count of
  compiling with `pg-regex-check count --compile` shows the change.
- [Results differ between releases in who computes them] → The results
  are the core's on all; only the counts of the crate's rows differ,
  which the suites read under `"C"` and `pg_c_utf8` alone and the
  kernels' test module reads by release.
- [A stand's default collation decides a case] → It comes from the
  environment of `initdb`: CI's suites are in `C.UTF-8` of glibc, the
  clusters of the tools in `C`, a bench cluster in whatever its shell
  had. Every case of the family names its collation, and the record
  keeps the stand's.
- [The corpus grows by up to three files of a megabyte and a half] →
  The crate's package stays well within a registry's limits; CI makes
  the files again on each release.

## Measurement plan

- What:
  - The stand's locale first: the family's database's
    `datlocprovider`, `datcollate` and `datctype`, by `SELECT
    datlocprovider, datcollate, datctype FROM pg_database WHERE datname
    = current_database()`, written into the record before the runs. A
    cluster takes its locale from the environment of its `initdb`, and
    `bench/pg/run.sh` names none. No case depends on it: every case
    whose way through the step matters names its collation.
  - The family `regexp` of `bench/pg` gains ten cases, in a commit of
    their own that changes no code, the base of the count; the commit
    adds them to the two lists of cases whose plans the family writes to
    `plans.txt`. Eight read its table `bench_regexp`, all of ASCII; two
    read a table of their own, `bench_regexp_cases`, 200 000 rows made
    once from `bench_regexp`'s `u` with its host's `site` written in
    turn as `ſite`, `Site`, `SITE` and `site`, so that letters whose
    cases differ in length in UTF-8 occur in the data and match:
    - `regexp_ci_filter_path`: `count(*) WHERE u COLLATE "C" ~*
      '/(?:PHOTO|VIDEO)/'`, its twin with case `regexp_filter_path`;
    - `regexp_ci_like_q29`: `regexp_like(u COLLATE "C",
      '^HTTPS?://(?:WWW\.)?([^/]+)/.*$', 'i')`, its twin
      `regexp_like_q29`;
    - `regexp_ci_g_path`: `max(regexp_replace(u COLLATE "C", '[^A-Z]+',
      ' ', 'gi'))`, its twin `regexp_g_path`;
    - `regexp_ci_match_piece`: the group 2 of `regexp_match(u COLLATE
      "C", '^(HTTPS?)://(?:WWW\.)?[^/]+/([A-Z]+)', 'i')` as a grouping's
      key, its twin `regexp_match_piece`;
    - `regexp_ci_word`: `count(*) WHERE u COLLATE "C" ~* 'PHOTO'`, a
      literal of five letters, 32 literals to search, its twin
      `regexp_word`;
    - `regexp_word`: `count(*) WHERE u COLLATE "C" ~ 'photo'`, one
      literal, under the collation of its twin;
    - `regexp_ci_c_utf8`: `count(*) WHERE u COLLATE "pg_c_utf8" ~*
      '/(?:PHOTO|VIDEO)/'`, the same pattern under the builtin
      provider's `C.UTF-8`, its twin `regexp_ci_filter_path`;
    - `regexp_ci_beyond_ascii`: `count(*) FROM bench_regexp_cases WHERE
      v COLLATE "pg_c_utf8" ~* 'ſite1'`, a pattern beyond ASCII that the
      crate now computes: `ſ` folds to `ſ` and `S`, of two bytes and
      one, and each other letter to its two cases, 16 literals within
      the crate's 64; no word of the family's paths holds `site`, nor
      its hashes, so it matches the hosts `ſite1`, `Site1` and `SITE1`,
      three rows of four of the hosts that begin so; its twin
      `regexp_ci_cases_ascii`;
    - `regexp_ci_cases_ascii`: the same with `Site1`, `S` folding to `s`
      and `S`, 16 literals of one length, which matches `site1`, `Site1`
      and `SITE1`, as many rows;
    - `guard_ci_flags`: `count(*) WHERE regexp_like(u COLLATE "C",
      '/(?:photo|video)/', 'ix')`, flags with `x`, which the step leaves
      to the core's function in both, the pattern holding no space so
      that `x` changes nothing of it.

    The same commit reads the column of the four twins
    `regexp_filter_path`, `regexp_like_q29`, `regexp_g_path` and
    `regexp_match_piece` under `COLLATE "C"`, as their cases do, so that
    each pair differs by case alone and the two of `regexp_g_path` take
    `max` of `text` by the same comparison: changes of existing cases'
    SQL that the record names.

    The same commit changes the flags of `guard_flags_refused` from `gi`
    to `gx`, with its comment in `bench/pg/regexp.sql` and in
    `bench/pg/README.md`: `x` is a letter Tessera leaves to the core,
    where `gi` becomes the crate's under every deterministic collation,
    so that the case would stop being a guard. `x` reads `[0-9]+` alike.
    A collation that is not deterministic cannot guard: the core raises
    its error in both modes.
  - The new cases are the core's at the base, by its interpreter or the
    step's rows of the core, but `regexp_word`, a twin with case, which
    is computed in batches at both sides.
  - The controls, computed in batches at the base already by the same
    path at the end but for the flags read and the key's case:
    `regexp_q29`, `regexp_filter_path`, `regexp_like_q29`,
    `regexp_g_path`, `regexp_match_piece`, `regexp_word`; and the guards
    `guard_filter_refused`, a filter's pattern the crate refuses,
    `guard_flags_refused` and `guard_ci_flags`, flags the step leaves to
    the core.
  - The machine code before the counters: `tessera-bench --base <that
    commit> --disasm --module kernels`, with `--function` for the walks
    of `find_batch` and of the division, the search of the literals and
    the step's loops, as `docs/measuring.md` asks before a run under
    `sudo`: no loop longer than the base's without a reason written
    down, and the output kept in the record.
  - First, a run that builds both sides and makes the family's tables
    outside the deadline of a count, and measures nothing: `cargo ab
    measure --base <that commit> --family regexp --cases '^nothing$'
    --deadline 300`, which ends with its error "timings.csv has no
    timings", expected and recorded.
  - Then six counts of two to four cases each, so that each fits its
    deadline, by these values of `--cases`:
    - `'^(regexp_ci_(filter_path|like_q29|word)|guard_ci_flags)$'`;
    - `'^regexp_ci_(g_path|match_piece|c_utf8)$'`;
    - `'^regexp_ci_(beyond_ascii|cases_ascii)$'`;
    - `'^regexp_(q29|filter_path|like_q29|word)$'`;
    - `'^regexp_(g_path|match_piece)$'`;
    - `'^guard_(filter|flags)_refused$'`.

    Each is `cargo ab measure --base <that commit> --family regexp
    --counters --cycles --rounds 2 --deadline 300`, then the same with
    `--counters` alone for the instructions. The core computes the new
    cases at the base, a run the deadline stops is kept and explained,
    and not run again.
  - The crate alone, by the modes of `pg-regex-check` that task 2.4
    adds: `cases`, which writes to a file the cases of the characters of
    given patterns and of ASCII under a named collation, by the probe of
    "Correctness" over the candidates its bullet "Cases for strings the
    tool does not hold" names, against a running server, outside any
    count; and
    `count --cases <file>`, which compiles the patterns without regard
    to case by that file, beside each mode, with `--filter` taken with
    `--steps` and with `--compile`, which the tool refuses today. Over
    the family's columns `u`, `x` and `v`, written to files by `\copy`
    from the bench cluster, the cases under `C` and `pg_c_utf8` written
    there too, the patterns of the new cases and of their twins, each
    with regard to case and without, so that the search of many literals
    is seen beside `memchr`'s: the filters by `--filter`, the
    replacement with `gi` by `--every`, the match by the default mode
    with an empty replacement; in cycles by the maintainer, and in steps
    with `--budget 125506000`, the setting's default of 125 506
    thousands in the tool's unit, a step, which says how many strings
    were given up and how many calls a batch of 64 took; and `--compile`
    for the cycles of compiling each pattern both ways.
  - After the counts, one timed run, as `docs/measuring.md` asks a
    time for vector code and branches, here the search of many literals
    and its prefilters: `cargo ab measure --base <that commit> --family
    regexp --cases
    '^regexp_(ci_(filter_path|like_q29|word|c_utf8|beyond_ascii|cases_ascii|match_piece)|filter_path|like_q29|word|match_piece)$'
    --deadline 300`, without `--counters`, its repetitions lowered to
    fit the deadline. It is read beside the cycles, with no threshold of
    its own: where it contradicts them, a stop for the maintainer.
    `regexp_ci_match_piece` is among them, as its pattern keeps the
    literal every match holds, `://`, while folding takes from it the
    common start `http` that its twin compares at `^`, both checked over
    the first sixteen strings of each batch. `regexp_ci_g_path` is not:
    `[^A-Z]+` has no literal, and its walks are the automata of today,
    which the disassembly shows.
- How: release builds of PostgreSQL 19rc2 without assertions, the
  build of the last counts, with pg_pmu, named with its path in the
  record of the count; on an idle machine, after the maintainer's word
  (`docs/measuring.md`); cycles decide, instructions beside them. Every
  case is counted with Tessera on and off; the runs without Tessera are
  the control, whose move between the sides is the machine's. Each
  case's plan is read in `plans.txt`: the new cases' filters by
  TessFilter's batch filter at the end and the core's interpreter inside
  it at the base; the values by a batch projection at both, the call by
  the projection's row expression at the base where it is not
  registered, `regexp_match` with flags, and by the step's rows of the
  core for `regexp_replace` with `gi`. The tool's counters need root on
  macOS, so the maintainer runs its counts of cycles; its count of
  steps needs no counters. ClickBench and TPC-H match no pattern
  without regard to case and are not run.
- Hypotheses:
  - Each new case without regard to case but the guard in far fewer
    cycles than at the base, some tenth or less, as for the twins
    against the core's function: the core builds its automata's states
    again at each row and turns each string into 4-byte characters,
    with or without `REG_ICASE`.
  - Each case without regard to case within a tenth of its twin's
    cycles a row: the same automata a byte a step, and for
    `regexp_ci_filter_path` a search of many literals in place of a few.
  - `regexp_ci_word` within a half of the cycles of `regexp_word` a
    row, as counted by the crate alone: 32 literals by `Teddy` against
    one by `memchr`.
  - `regexp_ci_c_utf8` as `regexp_ci_filter_path`: the same folding
    for the same pattern; `regexp_ci_beyond_ascii` within a tenth of
    `regexp_ci_cases_ascii`, the same count of literals, of several
    lengths in bytes.
  - The guards as at the base: the core's function computes their rows
    in both, through the step's frame at the end, some 67 instructions a
    row more for a filter's `bool`.
  - The controls within their spread: a few bytes of flags read and a
    field of the key a batch.
  - The disassembly: the walks and the search of literals as at the
    base, the folding being in the parser alone.
  - No string of the family given up, nor a batch in a second call, at
    the default budget.
- Threshold: each new case without regard to case but the guard in
  fewer cycles than at the base, beyond the control's move; each such
  case at most one and a half times its twin's cycles a row at the end;
  the guards within 5 per cent of the base's cycles; the controls within
  their readings' spread and the control's move; no loop of the
  disassembly longer without a reason; no string given up and no second
  call at the default; the timed run not against the cycles. Past any of
  these, a stop for the maintainer's decision, with the crate's count
  of the case that passed it.

## Questions for the maintainer

None open: the maintainer answered every question of the plan on
2026-12-05, as "Decisions of the maintainer" records.

## Decisions of the maintainer

- 2026-11-30: the work of a regular expression of `pg-regex` over one
  value is the accepted bound A4.
- 2026-12-02: `regexp-case-insensitive` after `regexp-replace-forms`.
- 2026-12-03: the classes of characters taken under every deterministic
  collation, by sets Tessera builds by the core's rules, not under `C`
  and `POSIX` alone; the test of the call's collation made by whichever
  of `regexp-class-escapes` and this change comes first.
- 2026-12-05: `regexp-case-insensitive` confirmed as the next change.
- 2026-12-05, on the plan's questions:
  1. The collations, at once: the crate is given the cases of any
     deterministic collation by the core's rules, not the C character
     type and ASCII patterns alone. The ways refused: the C
     character type alone; patterns of ASCII alone under a collation
     that maps ASCII as `C`.
  2. The words of two rules in one pull request of contracts and
     designs alone, task 1.2, before the crate's code: for pg-regex,
     the core's answer under the collation whose cases of the pattern's
     characters the caller gives; for regexp-functions, a kind of rows
     left to the core, the patterns for which Tessera gives the crate
     no cases: under ICU on PostgreSQL 18, and on every release where
     the mapping gives a case that is not a character of Unicode. The
     plan first proposed the C character type for pg-regex, which
     decision 1 made one collation among all; confirmed so
     the same day. Refused: no way of compiling without regard to case
     in the crate; no entry made for a pattern left to the core.
  3. `Regex::with_options` and `Options`, and a word `uint32 flags` in
     the C API; `Options` carries the caller's cases in place of
     `ascii_case_insensitive(bool)`, and the entry points a description
     of the collation's facts beside the word, in the shapes of
     decision 6. Refused: two constructors; a parameter
     `bool`.
  4. `TESS_FUNCTION_SUBSCRIPT` widened to five arguments of a
     function's own. Refused: `regexp_match` with flags without the
     flag; leaving the forms with flags to the core.
  5. PostgreSQL 18, which does not export the mapping of one character:
     a copy of 18's strategies for the C character type, the builtin
     provider and libc, over its exports and the fields of its
     `pg_locale_t`, checked on 18 in CI by the table's test and the
     check of builds with assertions; ICU left to the core on 18.
     Refused: the C character type alone on 18; ICU by linking ICU into
     the kernels' module, which the rule "No collation library of
     Tessera's own" of string-bytes' contract forbids.
  6. The shape of the cases: in the crate, `Cases`, a type of its own
     over the caller's rows, checked ascending when it is made, so that
     no code of the caller runs inside the crate's compiling; in the C
     API, `TessRegexCollation`, a description with its size first, a
     pointer to the rows and their count, at most 4 128, which the
     classes extend by later fields. Refused: a function of the caller
     in `Options`, whose panic would break the crate's promise that no
     call panics; two loose parameters, which the classes would widen
     again.
- 2026-12-05, on a finding of the task of the forms with flags: the
  filter of the compiler of expressions widened to a predicate of one
  value and scalars after it, up to the six arguments of any call, so
  that `regexp_like(text, text, text)` runs in batches. Refused:
  `regexp_like` with flags left to the core, and `regexp_match` with
  flags alone taken.
- 2026-12-06, on the count: the guard `guard_ci_flags` took 1.071 of
  the base's cycles and 1.087 of its instructions, past its threshold
  of 5 per cent: `regexp_like` with `ix`, which the core's interpreter
  computed at the base, goes through the step's call frame, whose
  scratch context was reset after each row. A predicate's rows reset it
  after the rows of a word computed together, up to 64, and after a
  row that leaves it holding more than 1 MiB, task 2.9. Refused: the
  cost accepted as the guard's. Counted again after it, the guard took
  0.998 of the base's cycles and 1.000 of its instructions.

## Files

- `crates/pg-regex/src/parse.rs`: the folding by the caller's `Cases`.
- `crates/pg-regex/src/lib.rs`, `crates/pg-regex/README.md`: `Cases`,
  `Options`, `Regex::with_options`, their documentation and an example.
- `crates/pg-regex/src/properties.rs`, `crates/pg-regex/src/tests.rs`,
  `crates/pg-regex/tests/corpus.rs`,
  `crates/pg-regex/tests/support/corpus.rs`,
  `crates/pg-regex/tests/alloc.rs`,
  `crates/pg-regex/fuzz/fuzz_targets/pattern.rs`: the tests of the
  reading without regard to case.
- `crates/pg-regex/tests/corpus/`: the corpus made again, with a file
  of case for each of `C`, `pg_c_utf8` and `und-x-icu`.
- `openspec/specs/pg-regex/public-api.txt`,
  `openspec/specs/pg-regex/contract.md`,
  `openspec/specs/regexp-functions/contract.md`: the snapshot; the
  rules' words, by task 1.2.
- `tools/pg-regex-check/src/forms.rs`,
  `tools/pg-regex-check/src/corpus.rs`,
  `tools/pg-regex-check/src/hand.rs`,
  `tools/pg-regex-check/src/compare.rs`,
  `tools/pg-regex-check/src/count.rs`,
  `tools/pg-regex-check/src/main.rs`: the worlds of case and their
  derived cases, the list written by hand, the comparison under more
  collations, the command `cases`, and the count by a file of cases,
  with `--filter` counted in steps and compiled.
- `.github/workflows/ci.yml`, `.github/workflows/nightly.yml`: the
  locales `en_US.UTF-8` and `tr_TR.UTF-8` made before the clusters of
  the suites, of the crosscheck and of the nights, and the live
  comparison under libc's collations every night.
- `include/tessera/text.h`, `crates/tessera-capi/src/c/regex.rs`,
  `crates/tessera-capi/tests/text.rs`,
  `crates/tessera-capi/tests/regexp_alloc.rs`: the word of flags and
  `TessRegexCollation` of the compiling entry points.
- `include/tessera/function.h`, `docs/function.md`: the promise of
  `TESS_FUNCTION_SUBSCRIPT`.
- `runtime/expr.c`, `include/tessera/expr.h`, `docs/expr.md`,
  `test/tessera_expr_test.c`: the filter of a predicate of one value and
  scalars after it, and its tests.
- `kernels/regexp.c`: the functions registered, the flags, the key's
  case, the table of cases and its builder by release, the function
  that gives the builder to the test module, the rows of the core.
- `test/tessera_kernels_module_test.c`, `test/sql/kernels_module.sql`,
  `test/sql/types.sql`, `test/sql/source_scan.sql`,
  `test/sql/parquet.sql`, `test/sql/coverage.sql`,
  `test/expected/coverage.out`: the tests.
- `tools/tessera-crosscheck/src/generate.rs`,
  `tools/tessera-crosscheck/src/schema.rs`,
  `tools/tessera-crosscheck/README.md`: the forms drawn, the flags of
  `regexp_replace` and their test, the collations of the forms, and the
  Turkish collation and words of the setup.
- `bench/pg/regexp.sql`, `bench/pg/README.md`: the family's cases, and
  the flags of `guard_flags_refused`.
- `docs/kernels.md`, `docs/limitations.md`, `docs/parquet.md`: the forms
  taken and the C API of the entry points.
- `docs/benchmarks/<date>-regexp-case-insensitive/`: the record of the
  count, at the close.

## Tests

- `crates/pg-regex`: the worlds of case and the list written by hand
  against the corpus, `tests/corpus.rs`; the live comparison in CI and
  every night, under ICU's `en-US` and libc's collations where the
  machine has them; a property test of the reading without regard to
  case against the model, for the first match and every match, with
  drawn tables; unit tests of the folding of a character, a single
  member, a written range, a bracket expression with `^`, a character
  whose cases leave it out, a character the rows lack, rows out of
  order refused by `Cases::new`, and
  of the places of refusals and the limits, the same as with case; the
  test of allocations and the fuzz target the four ways; the snapshot of
  the public API.
- `crates/tessera-capi/tests/text.rs`: the scenarios "A word without
  regard to case" and "A flag or a table refused", an oversized table
  among them, under Miri too with
  small patterns; `crates/tessera-capi/tests/regexp_alloc.rs`: no
  allocation in the calls over a word.
- `test/tessera_kernels_module_test.c` and
  `test/sql/kernels_module.sql`:
  `tessera_test_kernels_module_regexp_case()`, the steps without regard
  to case over the column of 200 rows under real collations, by
  release; the table of cases against the probe of the core under each
  of them and a Turkish one; and, in a database whose locale is
  Turkish, made and dropped by the suite, the table and `~*` under its
  default collation against an explicit Turkish one.
- `test/sql/types.sql`, over a table's `Datum` values, and
  `test/sql/source_scan.sql`, over the test source's bytes form: the
  spec's scenarios, Tessera on against off, the setting of compiled rows
  at 1 and each pattern computed over a first batch before the rows
  under test, the libc collations made with their fallback;
  `test/sql/parquet.sql`: the forms among the functions of a Parquet
  column; `test/sql/coverage.sql`: `~*`, `regexp_like` with flags and
  `(regexp_match(t, p, 'i'))[1]` in batches.
- `test/tessera_expr_test.c`, through `test/sql/expr.sql`: the filter
  of a predicate of three arguments, alone, with a `NULL` scalar, under
  `OR` and `NOT`, and the shapes it refuses, also of a predicate of any
  shape: a column after a scalar, a second column, more than six
  arguments.
- `test/tessera_kernels_module_test.c`: the steps of `regexp_like` and
  `regexp_match` with flags, the subscript among them, against the
  core's functions of three arguments, and the counts of arguments they
  refuse.
- `tools/tessera-crosscheck`: the forms and the collations drawn.
- `tools/pg-regex-check`: its tests of the worlds of case, of the cases
  derived from the server and of the count without regard to case.
- The check of every row in builds with assertions, over all of these.

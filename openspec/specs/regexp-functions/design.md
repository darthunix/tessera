# regexp-functions: how it is built

The functions of regular expressions look for a match of a regular
expression, the **pattern**, in a string. This part computes five kinds
of them a batch of rows at a time with the crate `pg-regex`:

- `regexp_replace(text, text, text)`, which replaces the first match
  with a **replacement**;
- the **filters** `~` and `!~`, of `text` and of `char(n)`, and
  `regexp_like(text, text)`, which keep the rows whose string holds a
  match, or, for `!~`, holds none; `SIMILAR TO` comes with them;
- `regexp_match(text, text)`, which gives the pieces of the match as an
  array of `text`;
- its subscript by a constant, `(regexp_match(s, p))[n]`, one piece;
- `substring(text, text)`, written `substring(s FROM p)`, the piece of
  the first group.

The crate gives the core's answers for the patterns it takes, and every
other case is left to the core's own function. This page explains how
the part is built and why. What it promises is in its spec,
[spec.md](spec.md), and the rules of its build in its contract,
[contract.md](contract.md).

## Background

A **batch function** of Tessera computes a SQL function over a batch
of rows in one call of a kernel. It is registered by the OID of the
function in `pg_proc`, as a **value**, which writes a result for each
selected row, or as a **predicate**, which narrows the mask of the
selected rows in place and serves in a filter only
(`docs/function.md`). At the executor's start, an expression whose
function is registered, whose first argument is a column and whose
other arguments are not, becomes a **step** of a chain; every other
expression is computed a row at a time by the core's interpreter
(`runtime/expr.c`, `runtime/project.c`). The arguments that are not
columns, **scalars**, are evaluated again for each batch. A string
column comes to the kernel as `Datum` values, or in the **bytes form**,
the strings' bytes without headers, where the input offers it, as the
Parquet source does (spec of string-bytes). A batch holds any number
of rows; the kernels take them 64 at a time, a **word** of the batch's
mask. Each call of a step has a memory context, the **call's memory**.
A value's is cleared when the next batch comes, so its results live for
a batch. A predicate's lives for the whole query.

The core's functions, in `src/backend/utils/adt/regexp.c` and
`varlena.c`:

- `regexp_replace(text, text, text)` is `textregexreplace_noopt`. It
  compiles the pattern as an advanced regular expression, case
  sensitive, under the call's collation, and replaces the first match
  (`replace_text_regexp` in `varlena.c`). It compiles the pattern
  without its groups where the replacement names none.
- `~` and `!~` of `text` are `textregexeq` and `textregexne`; those of
  `char(n)`, `bpcharregexeq` and `bpcharregexne`, run the same C
  functions over the string with its trailing spaces.
  `regexp_like(text, text)` is `regexp_like_no_flags`. All three ask
  for no piece of the match, so the core compiles the pattern with the
  flag `REG_NOSUB`, **without its groups**: `removecaptures` in
  `regcomp.c` turns every group that captures into one that does not,
  but those a back reference names.
- `regexp_match(text, text)` is `regexp_match_no_flags`. It compiles
  the pattern with its groups. It returns SQL `NULL` without a match.
  With a match it returns an array of `text`, of one dimension, lower
  bound 1: the piece of each group, or the match alone for a pattern
  without groups. A group that takes no part in the match is a `NULL`
  element. The array is made by `construct_md_array` from text values
  (`build_regexp_match_result`). The function leaves its work in the
  current memory context: the 4-byte characters, a buffer to turn
  pieces back into UTF-8, the places of the pieces and the text values,
  some eight times the string.
- `(regexp_match(s, p))[n]` is the executor's subscript of that array
  (`array_get_element`): the element `n`, `NULL` outside the bounds.
- `substring(text, text)`, OID 2073, is `textregexsubstr`. It compiles
  the pattern with its groups, as `regexp_match` does, and returns
  `NULL` without a match; else the piece of group 1, `NULL` where group
  1 takes no part, or the match for a pattern without groups. So it is
  `(regexp_match(s, p))[1]` by another path.
- `SIMILAR TO` is not a function of its own. The parser makes
  `x SIMILAR TO p` into `x ~ similar_to_escape(p)`, and
  `NOT SIMILAR TO` into `!~`. The translation is immutable, so the
  planner folds it with a constant pattern into a constant: `^(?:` and
  `)$` around the pattern, `%` as `.*`, `_` as `.`, `(` as `(?:`, the
  characters `.`, `^`, `$` and `\` escaped, an escaped character as `\`
  before it, and the escape before a double quote as `){1,1}?(` or
  `){1,1}(?:`. `substring(s SIMILAR p ESCAPE e)` is a function of SQL
  whose body is `substring($1, similar_to_escape($2, $3))`; the planner
  puts that body in its place.

Each of them turns the string into 4-byte characters in one allocation
first, so a string longer than 268 435 454 bytes, some 256 MB, fails
there; and it stops at a zero byte. The core keeps the 32 patterns it
compiled last in each process, most recently used first
(`RE_compile_and_cache`), and looks a pattern up by its bytes and its
flags at every row. It raises an error for a pattern it cannot compile,
invalid or too complex, at the first row it evaluates, and for a call
with no collation or with a collation that is not deterministic.

The crate `pg-regex` (spec and design of pg-regex) compiles a pattern
of the forms it takes and refuses every other. It compiles in two ways:
`Regex::new`, with the pattern's groups, and
`Regex::new_without_groups`, which reads every group as one that does
not capture, as the core compiles a filter's pattern. Its call over a
batch gives each string the match and the groups the core gives, for
valid UTF-8 with no zero byte, and its replacement writes the strings
`regexp_replace` returns. Only compiling takes memory: the automata
within 4 MiB and their building within some 21 MiB, through Rust's
allocator, in a tenth of a second at most. A call over a batch takes a
**scratch area** the caller gives, a bit for each byte of the longest
string, and a slot of some 530 bytes for each string's answer, and
nothing else.

## The problem

ClickBench's query 29 groups the 81 million values of `Referer` that
are not empty by
`REGEXP_REPLACE(Referer, '^https?://(?:www\.)?([^/]+)/.*$', '\1')`.
Before this part the projection of a batch node computed that key a row
at a time through the core's function, over `Referer` read as `Datum`
values. The query ran past the timeout of 60 s with Tessera on, some
800 billion cycles, against pg_duckdb's 156.5 billion. A profile
put 87 per cent of it in the core's function, some 8 600 cycles a row,
and 3.3 per cent more in making the `Datum` values it read. The rest of
the query was about 75 billion cycles, so the function had about 1 000
cycles a row to bring the query level with pg_duckdb. The crate took
2.77 cycles a byte for that pattern over those values, the match and
the replacement together, some 240 cycles a string.

The same engine computed every other function of regular expressions a
row at a time: a filter by `~` inside Tessera's filter node, and
`regexp_match` and `substring` in a projection. Over the 200 000 rows of
the family `regexp` of `bench/pg`, a filter of URLs took some 1 600 to
2 800 cycles a row for the whole query, and `regexp_match` as a
grouping's key some 13 300: the core makes the array of every row to
read one piece of it, and leaves eight times the string in memory a
row. A filter's common pattern, as `^https?://(www\.)?`, has a group
that captures under a quantifier, which `Regex::new` refuses, as it
cannot divide a match among such groups; the core itself compiles a
filter without its groups.

## Goals and what they cost

- **The core's results and the core's errors** for every call taken.
  The cost: the core's function runs inside the step for what the
  crate does not take, computes the first rows of every pattern for
  each of its uses, and checks every row in builds with assertions.
- **Query 29 in no more cycles with Tessera than with pg_duckdb**, and
  every function taken in fewer cycles than the core's. The cost:
  compiled patterns kept for the process, outside PostgreSQL's memory
  contexts.
- **A filter takes the patterns the core compiles without groups.** The
  cost: a second way to compile in the crate, with its corpus of the
  core's answers, and an entry of the cache for each use of a pattern.
- **No array made where one piece is read**, for a subscript and for
  `substring`. The cost: a flag of the C API of batch functions, and a
  lookup of a call in the compiler of expressions that sees a
  subscript.
- **No memory taken by a call over a batch** beyond what the step gives
  it; compiling, once a pattern, is the only allocation of Rust. The
  cost: the step gives the scratch area, the room of a match's bounds
  and the buffer of the replacements, and `regexp_replace` takes two
  calls of Rust a word, one that finds the matches and the length of
  the results, one that writes them.
- **The query keeps its batch nodes** whatever the pattern: the core's
  function runs inside the batch function, never in place of it. The
  cost: the rows the core computes go through a call frame of the
  step's own, some 42 cycles a row more than a direct call.

## The whole

```
 a batch of the input
   │  the column: bytes form or Datum values; the pattern, the
   │  replacement, the subscript: scalars, evaluated for each batch
   ▼
 the step of a filter, a match or a replacement (kernels/regexp.c)
   │
   ├─ server not in UTF-8, or no collation ─┐
   ├─ the cache: (collation, use, pattern, replacement)
   │     missing: a new entry ──────────────┤
   │     fewer rows by the core than the    │
   │       setting says ────────────────────┤
   │     the crate refused it ──────────────┼─► the core's function
   │                                        │   of the call, a row
   │     the setting's rows reached: ───────┘   at a time, in a
   │       a filter: tess_regex_compile_filter  scratch context
   │       else: tess_regex_compile             reset after each row
   ├─ for each word of 64 rows of the mask, a scratch area:
   │     a filter: tess_text_regexp_filter ──► the word narrowed
   │     a match:  tess_text_regexp_match ──► the rows that match
   │                 and the bounds of their pieces; C makes each
   │                 row's array of text, or the text of piece n
   │     a replacement: tess_text_regexp_find ──► the length of
   │                 the results; tess_text_regexp_write ──► the
   │                 results; C makes a text value of each
   ├─ compressed or external values: unpacked, then a column of one
   └─ builds with assertions: each row against the core's function
```

The pattern and the replacement are scalars, so a step finds its entry
in the cache at each batch, by the collation, the use and the bytes of
both, as the core finds its compiled pattern at each row. The entry's
**use** says which way its pattern is compiled and which calls it
serves: a filter; a match, for `regexp_match`, its subscript and
`substring`; or a replacement. A batch then costs the lookup and one
call of Rust a word for a filter or a match, two for a replacement.

## The functions registered

Registered as values, strict, read in the bytes form, under a
deterministic collation (`TESS_FUNCTION_DETERMINISTIC_COLLATION`), a
column first and the other arguments scalars:

- `regexp_replace(text, text, text)`, OID 2284, a value of `text`;
- `regexp_match(text, text)`, OID 3396, a value of `text[]`, with the
  flag `TESS_FUNCTION_SUBSCRIPT`: its subscript by a constant is a value
  of `text` (see "A subscript of the array, with no array made");
- `substring(text, text)`, OID 2073, a value of `text`.

Registered as predicates on the same terms:

- `~` of `text`, `textregexeq`, OID 1254, and `!~`, `textregexne`,
  OID 1256;
- `~` and `!~` of `char(n)`, `bpcharregexeq`, OID 1658, and
  `bpcharregexne`, OID 1659: the string with its trailing spaces, as
  the core reads it and as LIKE of `char(n)` is taken; `varchar` comes
  through its binary cast to `text`;
- `regexp_like(text, text)`, OID 6263.

A pattern or a replacement that is a column leaves the expression to
the core, as for LIKE. A collation that is not deterministic leaves it
to the core too, which raises its error at the first row.

The crate's answers do not depend on the collation, as long as it is
deterministic. Its forms hold no class of characters and no rule of
case, which a collation's rules of characters would change, and its
ranges are of ASCII letters of one case or of digits, which a regular
expression compares by their codes under every collation. The cache's
key holds the collation only so that the core's compiling, below, has
been done under it.

Refused, each left to the core's function:

- **`TESS_FUNCTION_COLLATION_INSENSITIVE`**, which the functions of the
  pieces of strings take. It would give a batch step to a collation
  that is not deterministic, where the core raises an error.
- **The forms with flags**, `regexp_like(text, text, text)` and
  `regexp_match(text, text, text)`, also with empty flags, and the forms
  of `regexp_replace` with flags, a start or a count. Each needs answers
  the crate does not give yet, such as every match of a string for the
  flag `g`.
- **`~*` and `!~*`**: matching without regard to case, which the crate
  does not do.
- **`~` of `name`**, `nameregexeq`: `name` is the type of the catalogs,
  a value of fixed length, not a string the text kernels read.
- **A filter as a value**, `SELECT s ~ p`: Tessera's predicates are
  filters, as LIKE is.

## SIMILAR TO

`SIMILAR TO` comes with `~` at no cost. The planner folds the
translated pattern into a constant, or, for a parameter of a generic
plan, Tessera evaluates `similar_to_escape($1)` as a scalar for each
batch. The crate's forms take most translations: the anchors around a
group that does not capture, `.*`, `.`, `|` inside the group, brackets,
quantifiers, an escaped character that is neither a letter nor a
digit, and `\n`, `\r` and `\t`. It refuses any other escaped letter,
such as `\d`, and the escape before a double quote, whose `{1,1}?`
prefers the shortest; the core's function computes those.

`substring(s SIMILAR p ESCAPE e)` comes with `substring(text, text)` on
the same terms, once the planner has put the body of its function of
SQL in its place: a pattern without the escape before a double quote
is taken, and gives the whole string where it matches; the form of the
standard, with two such escapes around the piece to return, holds
`{1,1}?` and goes to the core's function.

## Compiled patterns kept for the process

The kernels' C module keeps a hash table of **entries** in the
process's memory (`TopMemoryContext`), bounded by the memory of its
entries, 64 MiB, and not by their count. An entry's key is the
collation, the use of the pattern, and copies of the pattern's and the
replacement's bytes, the replacement empty but for `regexp_replace`.
The entry holds the count of rows the core's function has computed of
it, and the compiled value, or a mark that the crate refused the
pattern. A step looks its pattern up at each call. A pattern or a
replacement longer than 4 000 bytes gets no entry, and the core's
function computes its rows: the crate refuses a pattern past 1 000
characters anyway. A pattern not there gets a new entry.

The uses are three, by the flags with which the core compiles the
pattern:

- **a filter**: `~`, `!~` and `regexp_like`, compiled by the core
  without the groups, by the crate with `Regex::new_without_groups`;
- **a match**: `regexp_match`, its subscript and `substring`, compiled
  by the core with the groups, by the crate with `Regex::new`; they
  share an entry, as the core compiles them alike;
- **a replacement**: `regexp_replace`, with its replacement, compiled
  by the crate with `Regex::new`.

The use is in the key because the core compiles a pattern with the
flags of the call, and the crate compiles a filter's otherwise than a
match's. The core's "too complex" follows the automata it builds, and
it builds fewer without the groups. An entry shared by every use would
let the crate compute the rows of one use after the core compiled the
pattern only under another's flags, and an error of the core could be
lost. With the use in the key, the core has compiled each entry's
pattern with the call's own flags before the crate computes a row of
it. A pattern used two ways is compiled twice and counted twice in the
bound; few queries do that.

Entries leave at two moments only, both at the start of a call: when
an entry is made, and when it gains its compiled value. Then the least
recently used entries other than that one leave while the entries'
memory, their keys and their compiled values together, passes the
bound. So the entry a step uses never leaves under it. An entry lives
until it leaves or the process ends: what a result depends on is all
in its key. Neither moment leaks on an error. When an entry is made,
the copies of its key come first and the entry is filled after them;
when it gains its compiled value, the value is compiled first and its
pointer is stored after, with no call that can fail between.

A compiled value, `TessRegex`, holds the crate's compiled pattern, its
replacement, and room for the answers of 64 strings, some 34 kB. It is
the same for every use: a filter and a match compile an empty
replacement, which nothing reads, and their calls fill the room of
answers as the find does. Its automata take at most 4 MiB, and the
crate says how much the compiled pattern and the replacement hold
(`Regex::memory_usage` and `Replacement::memory_usage`). Query 29's
value takes some tens of kilobytes, so the cache holds a thousand such
patterns, and fewer than twenty of the largest. An entry that has no
compiled value yet holds its key alone. The bound counts an entry's own
fields, its key's bytes and its compiled value. The blocks of the hash
table and of the key's copy, which the table keeps for later entries,
are not counted, so a stream of patterns that never compile holds
somewhat more than the bound. The bound is a constant; a setting for it
belongs with a quota of all the memory Rust holds in a process, which
would bound the Parquet reader's cache of footers too.

Refused:

- **An array of 32 entries, as the core keeps.** The core's entry is
  small, ours can hold megabytes, and more than 32 patterns that take
  turns would never reach the crate.
- **A compiled value kept in the step of the expression**, a field of
  the batch function's call: a change of the C API
  (`tessera/function.h`). The lookup costs some tens of cycles a batch
  against some 15 000 for the 64 strings of a word, so the change is not
  worth it here. LIKE's parsed patterns could share such a field, and
  it would pay for both.
- **A cache inside the Rust library**, as the Parquet reader keeps its
  files' footers. Compiling would happen inside a call over a batch,
  which would then take memory, and the library of the kernels keeps
  nothing from one call to the next.
- **One entry for a pattern, whatever its use**: an error of the core
  under one use's flags could be lost under another's, as above.
- **The core's flags in the key in place of the use.** It would share
  an entry between `~` and a `regexp_replace` whose replacement names
  no group, which the core compiles alike but the crate does not, and
  the step would copy the core's rule of when it drops the groups.
- **A compiled value shared by the entries of one pattern**, counted
  once: a count of references between entries, to spare a compiling of
  a pattern used two ways.
- **A compiled value without the replacement for a filter or a
  match**: a second kind of value, to spare a replacement of no bytes.
  The room of answers is needed: the calls write their answers there.

## A pattern's first rows go to the core

The crate compiles a pattern once the core's function has computed as
many rows of its entry as the setting `tessera.regexp_compile_rows`
says, 1 024 by default, some 8.8 million cycles of the core's work.
Until then the step computes the entry's rows with the core's function.
The rows are counted for each entry, so for each use of a pattern
apart. The setting is at least 1, so that the core computes a row of
every pattern first, and any session may change it. The nodes' module
defines it with Tessera's other settings, before it reserves the prefix
`tessera`, so that a value of the configuration file or of
`ALTER SYSTEM` is kept, as for the others; the kernels' module, which
loads after it, could not. The step reads it by its name, and only for
an entry that has no compiled value yet, so the hot path does not read
it; without the nodes' module, the step takes 1 024. It changes no
plan, so it is not marked for `EXPLAIN (SETTINGS)`, and the table of
settings in `docs/nodes.md` names it as the one parameter that changes
no plan.

So:

- The core compiles every pattern first, with the flags of the use
  under the call's collation, and raises its errors, "too complex"
  among them, at the first row it would evaluate; a query that
  evaluates no row raises none. Within the worlds of the crate's corpus
  of the core's answers the crate takes no pattern that the core
  refuses, but it cannot foresee "too complex", which follows a measure
  of the core's own automata. The spec promises what a query sees: the
  core's errors at the first row the core would evaluate, and the same
  results at any value of the setting. The count for each use is how
  the step keeps the first; the kernels' test module shows it with a
  pattern filtered past the setting's rows, whose `regexp_match` then
  starts with the core's function.
- A compiling is paid only by a pattern that has already cost the core
  about as much: the rule of renting before buying, since what a
  compiling costs is known only after it. Compiling may take up to a
  tenth of a second, some 400 million cycles, at the crate's limits. The
  core's own compiling builds no whole automaton, since its engine
  builds states as it walks, and costs less.
- A pattern used on few rows, a step whose pattern changes from one call
  to the next, as a parameter of a nested loop's inner side, and
  patterns that take turns past the cache's memory push their entries
  out before they reach the setting's rows: the core computes them, and
  the crate compiles nothing. Patterns that take turns past the cache's
  memory, each over the setting's rows or more, pay a compiling at each
  turn, and a pattern the crate refuses by a limit of building pays the
  failed building again when it comes back.

The count of compiling, `pg-regex-check count --compile`, measured the
patterns of the tool's list and of the family `regexp` of `bench/pg` on
an Apple M5 Pro, the median of 21 compilings each: from 49 251 cycles
for `[./][a-z]+[0-9]` to 1 029 459 for a pattern of three groups, and
506 051 for query 29's, 594 825 the first time. Each is some 6 to 120
rows of the core's function at 8 600 cycles a row, well under the 8.8
million cycles of 1 024 rows: the default leaves a wide margin over the
patterns counted. The price is the first 1 024 rows of each pattern each
time it enters the cache, some 8.8 million cycles, a ten-thousandth of
query 29. The suites set the setting to 1, so that the crate computes a
pattern's rows from its second call.

Refused:

- **Compiling in the core**, through `RE_compile_and_cache`, an export
  of `regex/regex.h`, at the entry's first row, then the crate at once.
  It needs the core's flags, which depend on the function and the
  replacement, and it would compile in the crate a pattern used once.
- **Compiling at a pattern's second call.** A pattern used on two
  batches a turn would pay it at every turn, for one batch of the
  crate's work.

## A filter compiled without its groups

The core compiles a filter's pattern without its groups: its
`REG_NOSUB` turns every group that captures into one that does not,
but those a back reference names. So a filter's answer does not depend
on the groups, and the forms the crate refuses only to divide a match
among them, a quantified group that captures, as `(www\.)?`, and `|`
over a group that captures, as `(a|b)c|d`, can be taken for a filter.
Such patterns are common in filters, written with groups for grouping
alone.

The crate's second way to compile, `Regex::new_without_groups`, reads
`(` as `(?:`, so the pattern has no group that captures; its forms are
those of `Regex::new` with every group not capturing, and its limits
those of `Regex::new` but the count of groups (design of pg-regex). The
value is an ordinary `Regex` with no group. On the C side,
`tess_regex_compile_filter` compiles a pattern this way into a
`TessRegex` with an empty replacement, the value that
`tess_text_regexp_filter` reads.

Near a limit of memory the two ways may part, as they build other
automata: a pattern that `Regex::new` takes may be refused without its
groups. A filter with such a pattern goes to the core's function, as
any pattern the crate refuses for a filter.

Refused:

- **A filter compiled with `Regex::new`**, the patterns with groups
  refused: the common `(www\.)?` would go to the core's function a row,
  which the core itself compiles without the groups.
- **A flag of `tess_regex_compile`**, a parameter that says "for a
  filter": the change of an entry point's signature and of every call
  of it, for a value that has no replacement. A second entry point
  keeps the first as it is.
- **A pattern rewritten by Tessera**, `(` made `(?:` before
  `Regex::new`: a second parser of the syntax, outside the crate whose
  corpus checks it, and a `\(` or a `[(]` it would have to know.

## The crate's answer for a filter

A filter asks only whether a string holds a match. Its call uses the
crate's `Regex::find_batch` over the word, on a pattern compiled
without its groups, and reads whether each answer matched
(`Captures::matched`).

Over a string without a match, the find does what a call that answers
only "matches" would do: the checks of the literals and the walks that
look for a start, which end with no match. Over a string with a match,
the find does more than a filter needs, in two places:

- Without `^`, where the literals a match begins with give no start,
  its walk back from the string's end goes on to the leftmost start,
  where a filter could stop at the first start it meets.
- From the start, it walks on to the last end of the match, where a
  filter could stop at the first end.

It divides nothing, as the pattern has no group.

The count of the family `regexp` bounded what a call that answers only
"matches" could save. It saves nothing on a string without a match,
and on a string with one at most the find's whole work, so the find's
cycles over the strings that match, spread over all the strings, bound
the saving from above. Against the cycles a row of each filter's case
the bound was 2.1 per cent for the host with `^` and 2.3 for the same
with `(www\.)?`, where 2 per cent of the strings match; 9.8 for a word
of the path, where a tenth match; 61.3 for query 29's pattern by
`regexp_like`, where every string matches; and 69.1 for three digits
over short strings, where four fifths match. So such a call could pay
only where many strings of a filter match, and the bound does not say
how much: only the call's own count would.

Refused, for now: **a call of the crate that answers only "matches"**,
such as `Regex::is_match_batch`. It is one more item of the crate's
public API, with its requirement, its documentation and its tests
against the corpus and the model, whose saving no count shows yet.

## The calls of a word

Seven entry points of `tessera-capi`, declared in `tessera/text.h`,
whose rules `docs/kernels.md` states; the spec draws the layout of a
match's bounds:

```c
typedef struct TessRegex TessRegex;

/* *regex is NULL, and *memory 0, when the crate refuses the pattern. */
extern TessStatusCode tess_regex_compile(const char *pattern,
                                         Size pattern_len,
                                         const char *replacement,
                                         Size replacement_len,
                                         TessRegex **regex,
                                         Size *memory,
                                         TessStatus *status);
/* The pattern compiled for a filter, without its groups. */
extern TessStatusCode tess_regex_compile_filter(const char *pattern,
                                                Size pattern_len,
                                                TessRegex **regex,
                                                Size *memory,
                                                TessStatus *status);
extern void tess_regex_free(TessRegex *regex);
/* The rows of word `word` of the mask, at most 64. */
extern TessStatusCode tess_text_regexp_find(TessRegex *regex,
                                            const TessTextArg *column,
                                            const TessRowMask *rows,
                                            uint32 word,
                                            uint64 *scratch,
                                            Size scratch_words,
                                            Size *length,
                                            TessRowMask *non_nulls,
                                            TessRowMask *rest,
                                            TessStatus *status);
extern TessStatusCode tess_text_regexp_write(const TessRegex *regex,
                                             const TessTextArg *column,
                                             const TessRowMask *rows,
                                             uint32 word,
                                             char *buffer,
                                             Size buffer_len,
                                             Size *ends,
                                             TessStatus *status);
extern TessStatusCode tess_text_regexp_filter(TessRegex *regex,
                                              const TessTextArg *column,
                                              bool negate,
                                              TessRowMask *rows,
                                              uint32 word,
                                              uint64 *scratch,
                                              Size scratch_words,
                                              TessRowMask *rest,
                                              TessStatus *status);
extern TessStatusCode tess_text_regexp_match(TessRegex *regex,
                                             const TessTextArg *column,
                                             const TessRowMask *rows,
                                             uint32 word,
                                             uint64 *scratch,
                                             Size scratch_words,
                                             Size *bounds,
                                             Size bounds_len,
                                             uint32 *pieces,
                                             TessRowMask *matched,
                                             TessRowMask *rest,
                                             TessStatus *status);
```

`tess_regex_compile` and `tess_regex_compile_filter` read the pattern
and the replacement as UTF-8, and report a pattern refused when either
is longer than 4 000 bytes or is not UTF-8. Into `*memory` they give the
bytes the compiled value holds: the crate's numbers for the pattern and
the replacement, and the size of the value itself, its room of answers
among them. The cache adds them to its entries' memory, which its bound
counts. A match compiles with `tess_regex_compile` and an empty
replacement.

Each call over a word reads the selected strings of the word in place,
as the other text kernels do, gathers them in an array of 64 on its
stack, and calls `find_batch` into the compiled value's room. Then:

- `tess_text_regexp_find` returns the length of all the results of
  `regexp_replace`, and `tess_text_regexp_write` writes them one after
  another into the buffer, and the end of each into `ends` at the row's
  place in the word. The answers stay in the compiled value between the
  two calls: a process runs one call at a time, and nothing else uses
  the value between them. The step makes a text value of each result,
  copying it, as it makes the values of the pieces of strings.
- `tess_text_regexp_filter` narrows the word to the rows whose string
  holds a match, or, negated, holds none. The negation of `!~` is
  applied in Rust, as `tess_text_like` applies NOT LIKE's, so that the
  step handles both the same way.
- `tess_text_regexp_match` gives the rows that matched, the pattern's
  pieces, its groups or 1 without groups, and the bounds of each piece
  of each such row, at the slots the spec draws: the stride is the
  pattern's own pieces, which keeps them together for the few groups
  most patterns have. A group that takes no part has no piece in the
  crate's answer; the crate's forms never give one today, and the call
  marks it, so that the step makes a `NULL` element, as the core does.

A compressed or external value is left in `rest`. The step unpacks it
and computes it as a column of one row, as the other text kernels do.

Refused:

- **Rust writing the values' headers too**, which would save the copy
  of each result, some 80 bytes for query 29. The header is
  PostgreSQL's format, kept on the C side, and the count below shows
  the step at some 400 cycles a row with the copy.
- **One call writing into a buffer sized by a bound of the results.**
  The bound needs the count of the replacement's references to groups,
  which the crate's API does not give.
- **The answers in memory the C step gives.** Rust would read C memory
  as the crate's type.
- **The filter through `tess_text_regexp_find`**, with a mask of the
  rows matched added to it. The find also sums the length of the
  replaced strings, work a filter does not need, and its signature
  would change for the function that does not use the mask.
- **The match through the find and a second call that reads the
  bounds out of the compiled value**: two calls a word where one does.
- **The whole mask in one call**, as `tess_text_like` takes it. The
  scratch area would follow the longest string of the batch, and the
  strings and answers of one word are what the call keeps on its stack
  and in the room of 64.
- **The bounds by a stride of 32 pieces for every pattern**: the
  pattern's own stride costs the caller one multiplication.

## regexp_match's array, made on the C side

For each row that matches, the step of `regexp_match` without a
subscript makes a text value of each piece, copying its bytes from the
string, a `NULL` element for a piece that takes no part, and gives them
to `construct_md_array` with the type `text`, one dimension of the
pattern's pieces and a lower bound of 1, as the core's
`build_regexp_match_result` does. A row without a match is `NULL`. The
core makes its elements from its 4-byte characters turned back into
UTF-8, which are the string's own bytes for valid UTF-8, and
`construct_md_array` stores every element with a header of 4 bytes. So
the arrays are the core's to the byte. An array past 1 GB fails in
`construct_md_array` with the core's error, as the core's does, since
the same function makes both; a string longer than the core takes goes
to the core's function.

Refused:

- **Rust writing the array**, its header, its dimension, its bitmap of
  `NULL` elements and its aligned elements: PostgreSQL's format, which
  the C side keeps, as it keeps the headers of text values.
- **The array's bytes written by the C step itself**, without the text
  values and their copy: the core's layout written a second time. The
  count showed the array at some 320 cycles a row over a single piece
  of the same pattern; a writer of the array's bytes comes only with a
  case that shows its worth.

## A subscript of the array, with no array made

`(regexp_match(s, p))[n]` is the usual way to read one group, and
`substring(s FROM p)` is the same with `n` of 1. Both are computed by
the step of a match, which gives each row the text of piece `n` from
the bounds the crate found, copied once from its string into the
call's memory, and makes no array. A row gets `NULL` without a match,
for an `n` outside 1 to the pattern's pieces, and for a group that
takes no part.

The subscript reaches Tessera's expressions as a `SubscriptingRef`
over the call. The compiler's lookup of a call, `call_of` in
`runtime/expr.c`, the one place that finds a call's implementation,
takes such a node as a call of the function under it, with the
subscript as one more argument, where:

- the function under it is registered as a value with the flag
  `TESS_FUNCTION_SUBSCRIPT`;
- the node reads, not assigns, an element: no `refassgnexpr`;
- it has one subscript and no lower bound, so not a slice;
- the subscript is a constant of `int4` that is not `NULL`. The parser
  casts a subscript of `int2` or `int8` to `int4`, and the planner
  folds the cast of a constant.

Every other subscript is left to the core, its call with it: a slice,
more than one subscript, a `NULL` subscript, and one that is not a
constant, such as a column or a parameter of a generic plan. The call
then has the type of the element, `text`, the collation of the call
under it, and the arguments `s`, `p` and `n`, the last a scalar.

`call_of` builds a new list of arguments for a subscript, the call's
arguments and then the constant, the same way at each lookup, since its
callers each look the call up again and index the list by the argument
that holds the column. A flagged function takes at most two arguments
of its own: the comment of the flag in `tessera/function.h` says so.
That promise of the function's description is the whole rule. The
compiler takes calls of up to six arguments, so its limit does not
keep the rule, and it does not check it: a check that no registered
function can reach would have no test. `regexp_match`, the one flagged
function, takes two of its own, and its step refuses a call of any
other count but three, the two and the subscript. A subscript whose
call holds no column is a scalar, which the core evaluates once a
batch, as any scalar.

The flag, `0x40`, is part of the C API of batch functions,
`tessera/function.h`, which `docs/function.md` states; its spec is the
requirement "A subscript computed by a batch function". An
implementation tells the call of a subscript by its count of
arguments, one more than the function's own. The compiler knows
nothing of regular expressions; it reads a flag of the description, as
it reads the others.

Refused:

- **A step of a subscript for any array**, a step of the compiler that
  takes element `n` of each row's array, a row at a time: it would make
  the array and then read one element, the work this form avoids; it
  stays possible for other arrays, which no batch function makes yet.
- **The subscript rewritten as a call of `regexp_match` with three
  arguments**, a node of the planner whose function takes two: any code
  that met it, the core's executor among them, would call the function
  with an argument it does not take.
- **A function of Tessera's own in the catalog**, such as
  `regexp_match_piece(text, text, int4)`, to rewrite the subscript as:
  a function of the bridge's SQL and a version of the extension for a
  form the planner gives anyway.
- **`regexp_substr(s, p, 1, 1, '', n)` as the subscript's
  equivalent**: for `n` of 0 it gives the match, where the subscript
  gives `NULL`, and below 0 it raises an error; and the expressions
  would still have to build a call of six arguments from the node.

## The core's function where the crate does not apply

The step computes rows a row at a time with its call's own core
function under the call's collation: `textregexreplace_noopt`,
`textregexeq`, `textregexne`, `regexp_like_no_flags`,
`regexp_match_no_flags`, the same and `array_get_element` for a
subscript, or `textregexsubstr`. It does so for:

- all the rows of a call, when the server's encoding is not UTF-8,
  where the crate's answers are not the core's; when the call has no
  collation, where the core raises its error; when the pattern or the
  replacement is longer than 4 000 bytes; while the core's function has
  computed fewer rows of the entry than the setting says; and when the
  crate refused the pattern;
- a word with a string longer than 268 435 454 bytes, which the core
  refuses with its error, as above;
- a word of 64 rows of `regexp_replace` whose results pass a gigabyte
  together, the most one allocation holds; a filter makes no result,
  and a match makes each row's result apart.

A filter keeps a row where the core's function returns true. The step
stays in the batch node, so the rest of the query keeps its batches.

These **rows of the core**, which the three uses share, call the core's
function through a call frame of the step's own, which reads whether
the result is `NULL`, in the step's **scratch context**, a memory
context reset after each row. A value's result by reference is copied
into the call's memory first; a subscript reads its element out of the
core's array before the reset, so only the element is copied.
`regexp_match_no_flags` and `textregexsubstr` need both: they return
SQL `NULL` without a match, which `DirectFunctionCall` takes for a fault
and raises an error on, and `regexp_match_no_flags` leaves some eight
times the string in the current context, which a batch of long strings
would pile up in the call's memory, and a filter's over the whole
query.

What it costs: the frame filled a row, the copy of each result, and the
reset of the scratch context after each row. The family's case of a
pattern the crate refuses, `regexp_replace(x, '\d+', '#')` over strings
of some 12 bytes, all its rows the core's, took some 42 cycles and 229
instructions a row more than a call by `DirectFunctionCall` in the
call's memory: 3.8 per cent of its row of 1 116 cycles, and under 1 per
cent of a row of URLs, where the core's function takes some 8 600. A
filter's pattern the crate refuses, whose rows the core's interpreter
computed before a row at a time, kept its cycles within their spread
and took some 67 instructions a row more: its result is a `bool` and is
not copied. That cost is accepted for the rows the core computes, which
are the rare ones once a pattern is the crate's.

Refused: **`DirectFunctionCall` in the call's memory**: it fails on a
`NULL` result, and it keeps each row's work until the call's memory is
freed, at the next batch for a value and at the query's end for a
filter.

## The memory of a call

A call of a step takes its memory from the call's memory, which lives
for a batch for a value and for the whole query for a filter. So every
step frees what it takes there before the call returns, and a filter's
step keeps nothing past its call:

- **The scratch area** of a word is sized by the longest selected
  string of the word in place, a bit a byte, taken from the call's
  memory and freed when the word is done, for every use.
- **The buffer of the replacements** of a word is sized by the length
  the find gave, and freed when the step has made the text values of
  the results, which live in the call's memory for the batch.
- **The bounds of a match** are sized for 32 pieces, the most a
  pattern has: 64 rows, two slots a piece, 32 KiB. They are taken once a
  call, at its first word, and freed when the call ends. 32 KiB is past
  the largest piece the call's memory hands out from its blocks, so each
  word would allocate them anew, and a match's call memory lives for a
  batch anyway.
- **The scratch context** is a child of the call's memory, made at the
  first row of a call that needs it, a row of the core or a row whose
  array `regexp_match` makes, reset after each row, and deleted before
  the call returns. An error raised inside the call frees it with the
  expression's memory, its parent. The text values of an array's pieces
  are made there, and the array itself in the call's memory, so a batch
  keeps its arrays alone.
- **The value of a compressed or external row** is unpacked into the
  call's memory for its row and freed after it.

## The check of builds with assertions

In a build with assertions, the step computes each row the crate
decided again with the core's function, through the same call frame and
scratch context as the rows of the core, and compares: for a filter,
whether the row stays; for a value, whether it is `NULL`, and the bytes
of its text or its array. A difference raises an internal error that
names the function and the row. A string that is not valid UTF-8 or
holds a zero byte, which a Parquet column that trusts its bytes can
give, is not compared: the core stops at a zero byte, and the crate
promises the core's answer for neither. The check works as the sort's
and the key dictionary's do (`nodes/sort_topn.c`,
`nodes/agg_keydict.c`). CI builds PostgreSQL with assertions, so every
suite and every random query of `tessera-crosscheck` checks each row
the crate computes.

## Bounds and interrupts

Under the rules of bounded calls, `.github/entry-points.txt` gives
`tess_regex_compile`, `tess_regex_compile_filter` and `tess_regex_free`
the class `constant`, one pattern a call, and `tess_text_regexp_find`,
`tess_text_regexp_write`, `tess_text_regexp_filter` and
`tess_text_regexp_match` the class `batch`, one word of at most 64
strings. The work on each value rests on the accepted bound A4, one
value of a row, which covers a regular expression of `pg-regex` over
it, as the batch functions of regular expressions compute it, the
string that replaces its match, and the compiling of its pattern within
the crate's limits. The work of a filter and of a match on a value is a
subset of the find's, and compiling without groups builds fewer
automata than with them. The node checks for interrupts once a batch,
as for LIKE.

The reason of A4 for comparisons and LIKE does not carry over: the
core's comparison and its LIKE check nothing inside a value, while its
engine of regular expressions checks while it compiles and while it
walks. The crate's calls have no place to stop and resume, so the
bound is accepted as a cost. Its size: a value of up to 256 MB, longer
ones going to the core. Query 29's pattern walks such a value about
twice where its host is the whole of it, half a second; a pattern of 32
groups walks it up to some 190 times, some 50 s at a nanosecond a step.
Compiling takes up to a tenth of a second, some 400 million cycles,
past the 40 million that the rules call long; it happens at most once
a pattern and a use each time it enters the cache. A backend that
cannot be stopped while a pattern compiles is accepted for that tenth
of a second.

## The rows the core computes for a taken pattern

A pattern is **taken** when the crate has compiled it, after the
core's function computed its first rows. The contract's rule "The
crate computes a taken pattern" names each kind of row of a taken
pattern that the core's function may still compute. Every other row is
the crate's, so a fault that sends other rows to the core fails a
check.

It was: the crate computes every row of a taken pattern. The rule's
words passed over two fallbacks of the step that send a whole word, up
to 64 rows or one unpacked value, to the core's function ("The core's
function where the crate does not apply"):

- a word with a string longer than 268 435 454 bytes: the core's
  function raises its error on that string, so the query ends in that
  error and gets no result of the word;
- a word of `regexp_replace` whose results pass a gigabyte together,
  the most one allocation holds: the core's function computes its rows
  one at a time.

Once the step bounds the work of each call of the crate, and the crate
finds every match of a string, it will be: the crate computes every
row of a taken pattern but these:

- the strings the crate gives up. A string is given up past its own
  budget of work, or when a whole budget of a call does not finish it
  in a call over it alone. The setting `tessera.regexp_call_budget`
  gives the budget of a call;
- the words whose results pass one allocation;
- the words with a string longer than the core takes, which end in the
  core's error.

The strings given up will be counted: the kernels' test module will
count them beside the rows the crate computes, so a row that reaches
the core in another way fails a test. The two whole-word fallbacks
call the core's function directly and keep no count, and no suite
reaches them, as none holds a string of 256 MB or a word of results
past a gigabyte. So the rule's check names a review of the two
conditions in `kernels/regexp.c` that send a word to the core's
function, and says that they are not counted. Until the crate gives
strings up, the kernels' tests show the rule as before, and "Bounds
and interrupts" and "What we decided not to do" describe the code: a
call of the crate has no budget, the crate gives no string up, and the
forms that need every match are left to the core's function.

Why: a cancel should take effect within seconds, so the work of each
call of the crate needs a bound. A bound of a string's work cannot keep
every row with the crate once the crate finds every match of a string.
For each match, the crate walks forward from its start to its end, and
a walk goes on past the end while a longer match may still follow.
These walks can overlap: `x[^y]*z|x` over `n` letters `x` has `n`
matches of one `x`, and each walk reads to the string's end, some
`n * n / 2` steps. No way is known that gives the longest end of every
start in linear work with walks of a fixed number of automata. So a
budget for each string bounds its walks, and a string past it must go
somewhere. A budget of a call, which the setting gives, will bound the
rest of the crate's work: a call that runs out of it will go on in a
new call from the first string it did not finish, and only a string
that a whole budget does not finish alone will be given up. The core's
function will compute the strings given up. The core's engine checks
for interrupts while it compiles and while it walks a string, so a
cancel takes effect there, as it would without Tessera.

What it costs: a string given up is computed by the core's function,
some 2 to 26 times dearer than by the crate by the counts of the
patterns measured, after the crate has spent its budget on it. Only a
string whose work passes a budget is given up, and there the core's own
work grows as fast.

What is kept: the rule's purpose. Every row the core computes for a
taken pattern is of a kind the rule names, and each kind will be
counted by a test or is read by the review. The rule's three tests
stay its checks.

Refused:

- **A bound that grows as the square of a string, documented as
  such.** It keeps every row with the crate, but a string of 256 MB
  would hold a call for days, and no cancel could stop it.
- **No budget of a call, and minutes before a cancel.** Only strings
  past their own budget would be given up. But a string of 256 MB with
  a pattern of 32 groups and a replacement of 63 parts stays within
  those budgets and would hold a call for some 4 minutes, during which
  a cancel waits.
- **The forms that need every match left to the core's function for
  good**, as the flag `g`, a start and a count. Common queries would
  pay the core's price. And the rule would still break: the first match
  of a pattern of 32 groups over 256 MB takes some 50 s, past a cancel
  within seconds, so a budget of a call would give strings up anyway.

## Where the code lives

`tessera-capi` depends on `pg-regex`; `tessera-kernels` does not. The
Parquet reader depends on `tessera-kernels` for LIKE, so its build does
not take the crate's automata. The C side is a file of its own,
`kernels/regexp.c`: the registration, the cache, the steps of a
filter, a match, a piece and a replacement, the core's function where
the crate does not apply, and the check of builds with assertions. The
steps share the lookup of their entry, the rows of the core, the
unpacking of a compressed value and the loop of a value's words;
`kernels/text.c` keeps the other text functions, and the string helpers
both use are shared through `kernels/internal.h`. The entry points live
in `crates/tessera-capi/src/c/regex.rs`.

The crate's own forecast named this use: entry points of Tessera's C
API over its calls. The crate gained two things for it, each one a
caller of the crate other than Tessera would need too: the memory a
compiled pattern and a replacement hold, which a cache bounded by
memory needs and only the crate can tell; and the second way to
compile, which PostgreSQL itself uses for every call that asks for no
piece of the match.

The subscript reaches two parts outside this one: the C API of batch
functions, `tessera/function.h`, by a flag, and the compiler of
expressions, `runtime/expr.c`, by the lookup of a call that sees the
subscript. The flag keeps the compiler free of regular expressions:
any function whose result is an array can take it.

The batch functions are a capability of their own, `regexp-functions`,
named for the functions of regular expressions: their results, their
errors, their entry points and a cache that outlives a query are more
than the bytes of a string column that `string-bytes` describes, which
gains only the functions in its list of functions over the bytes form.

## Memory

The compiled patterns are memory of Rust's allocator, kept for the
process outside PostgreSQL's memory contexts, as the Parquet reader
keeps its files' footers: bounded by the cache's 64 MiB, and each by
the crate's limit of 4 MiB of automata. `tess_regex_compile` and
`tess_regex_compile_filter` return a value the caller owns until it
frees it with `tess_regex_free`. That departs from the rule of
`docs/kernels.md` that an entry point owns nothing and allocates
nothing and that the library keeps nothing between calls; the document
states the exception.

Compiling allocates through Rust's allocator, which aborts the process
when memory runs out, where PostgreSQL's raises an error; PostgreSQL
then restarts every process of the cluster. The crate's limits bound
what it asks, some 21 MiB at most while it builds, and it happens once a
pattern and a use each time it enters the cache. The calls over a batch
take nothing, which a test of allocations shows, as the crate's own
does.

Refused: a global allocator of the library over PostgreSQL's `palloc`.
Rust's allocator must serve any thread and `palloc` serves one, so the
library would rest on a rule that nothing checks, that no code of Rust
allocates off the backend's thread; and an object of Rust could
outlive the memory context it came from.

## What it gained

Counted on an Apple M5 Pro with PostgreSQL 19 built for release,
cycles deciding, instructions beside them; the runs are kept under
`docs/benchmarks/`, which lists them.

- `regexp_replace` over the family `regexp` of `bench/pg`, 200 000
  strings, against the same family before its batch function, the
  medians of two rounds: query 29's key took 0.038 of the cycles, some
  400 a row for the whole case against 10 500; the host by
  `^https?://([^/]+)` 0.102; `[0-9]+` by `#` over short strings 0.445;
  40 patterns that take turns, given by a nested loop, 0.069. A pattern
  the crate refuses, which the core's function computes in both, took
  0.997 against its control's 0.992.
- Query 29 over `hits.parquet`, 100 million rows, serial: 103.8
  billion cycles and 411.6 billion instructions with Tessera, 23.1 s;
  pg_duckdb 157.0 billion cycles and 1 038.7 billion instructions,
  35.9 s. Tessera takes 0.66 of pg_duckdb's cycles, where the query ran
  past the timeout of 60 s before. Over the whole file, query 29 gives
  the core's answer with Tessera, and pg_duckdb the same answer under
  its own rule for a newline. Over ten of its partitioned files, a
  build with assertions checked every row the crate computed against
  the core's function.
- The filters of the same family against their computing by the core's
  functions a row inside Tessera's filter node: the host by `^` and a
  literal start 0.044 of the cycles, some 103 a row for the whole case
  against 2 326; the same with `(www\.)?` 0.044; a word of the path
  without an anchor 0.076; query 29's pattern by `regexp_like`, which
  keeps every row, 0.057; three digits by `!~` over short strings
  0.263. A filter's pattern the crate refuses took 1.004 of the cycles
  by the median, against its control's 0.991.
- The matches as a grouping's key: `regexp_match` with two groups 0.069
  of the cycles, some 917 a row against 13 292; its piece 2 by a
  subscript 0.045, some 594; the host by `substring` 0.058. Query 29's
  key by `regexp_replace` took 0.993 of the cycles and 40 patterns in
  turns 1.004, against their controls' 0.984 and 0.997; the pattern
  the crate refuses, all its rows the core's, 1.038, as "The core's
  function where the crate does not apply" says.

## What we decided not to do

- **The other forms and functions of regular expressions**: the flags,
  among them `g` and `i`, the forms with a start and a count, `~*` and
  `!~*`, and `regexp_count`, `regexp_instr`, `regexp_substr`,
  `regexp_matches`, `regexp_split_to_table` and
  `regexp_split_to_array`. Each needs answers or forms the crate does
  not give yet, and its own corpus of the core's answers.
- **A call of the crate that answers only "matches"**, as above.
- **A subscript of an array that no batch function makes**, a slice,
  and a subscript that is not a constant, as above.
- **A clause of a regular expression checked by the Parquet source.**
  The reader would depend on `pg-regex`, which the contract's rule "The
  automata in one library" forbids.
- **A handle kept in the call of a batch function**, as above.
- **A check for interrupts inside a value**: the crate's call has no
  place to stop and resume, and the bound is accepted.
- **A count on x86-64**: the counts are of the M5 Pro, as the crate's
  were.

## Files

- `kernels/regexp.c`: the batch functions, their cache, the steps of
  a filter, a match, a piece and a replacement, the rows of the core in
  a scratch context, and the check of builds with assertions.
- `kernels/internal.h`, `kernels/text.c`: the string helpers the text
  functions share.
- `kernels/int.c`, `kernels/Makefile`: the functions registered at the
  module's start, and the file built.
- `include/tessera/text.h`: the declarations of the entry points.
- `include/tessera/function.h`, `runtime/expr.c`: the flag of a
  subscript, and the lookup of a call that takes a subscript of a
  flagged function's call.
- `crates/tessera-capi/src/c/regex.rs`,
  `crates/tessera-capi/Cargo.toml`: the entry points and the dependency
  on the crate.
- `nodes/module.c`: the setting of the rows before a pattern is
  compiled.
- `.github/entry-points.txt`: the classes of the entry points and the
  bound they rest on.
- `.github/workflows/ci.yml`: the test of allocations and the check of
  the crates that depend on the crate.
- `docs/kernels.md`, `docs/function.md`, `docs/expr.md`,
  `docs/nodes.md`, `docs/limitations.md`, `docs/parquet.md`: the guides
  that name the functions, the flag of a subscript and the subscripts
  the compiler takes, the exception of memory and the setting.
- `tools/pg-regex-check/src/count.rs`,
  `tools/pg-regex-check/src/main.rs`: the count of compiling, and the
  count of a filter's match split by the strings that match, over the
  strings of a file.
- `bench/pg/regexp.sql`, `bench/pg/README.md`: the family of the
  counts.
- `docs/benchmarks/README.md`: the list of the kept counts, those of
  this part among them.
- `openspec/specs/regexp-functions/contract.md`: the rules of the
  part's build.

## Tests

- `crates/tessera-capi/tests/text.rs`: the seven entry points over a
  word in the bytes form and as `Datum` values, rows not selected,
  `NULL` and compressed values, the second word of a mask, a filter
  negated, a filter's pattern with `(www\.)?`, patterns with three
  groups and without groups, the bounds at their slots, refused
  patterns, a pattern that is not UTF-8, and a scratch area, a buffer
  and an array of bounds too short; under Miri too, with small
  patterns, as CI runs every test of the crate under Miri.
- `crates/tessera-capi/tests/regexp_alloc.rs`: no allocation in a find
  and a write, nor in a filter and a match, under `--cfg
  count_allocations`, as the crate's own test.
- `test/tessera_kernels_module_test.c` and
  `test/sql/kernels_module.sql`: the steps over a column of 200 rows,
  four words, until each pattern passes the setting's rows, against the
  core's functions: of `regexp_replace`; of the five filters; of
  `regexp_match`, bare, with subscripts and as `substring`, with a
  pattern filtered past the setting's rows whose `regexp_match` then
  starts with the core's function; then, with the bound lowered for the
  test, entries of every use made first and gaining their compiled
  values after, past the bound; and the counts of the cache: its memory
  within the bound, the patterns compiled and refused, and the rows the
  crate computed. The kernels' module keeps these counts in its
  production code and gives them, and lowers its bound, by functions of
  its library that the test module reaches with
  `load_external_function`, as no module of Tessera links another. So a
  fault that leaves every row to the core's function fails a test,
  which a comparison of results alone would not show.
- `test/sql/types.sql`, over a table's `Datum` values, and
  `test/sql/source_scan.sql`, over the test source's bytes form: the
  spec's scenarios, Tessera on against off; many patterns in turns in a
  session; a pattern given by a parameter that changes between
  executions; a long compressed value; `char(n)`, `SIMILAR TO`,
  `~ ANY`, and filters under `NOT`, `OR` and `CASE`; subscripts left to
  the core. The suites set the setting to 1 and compute each pattern
  over a first batch before the rows under test, so that the crate
  computes those rows and the check of builds with assertions compares
  them, and they show that the crate computed rows; some cases keep the
  default and show the core's function computing the first rows.
- `test/sql/parquet.sql`: the functions among those of a Parquet
  column; `test/sql/coverage.sql`: `t ~ '^name 1'`, a subscript and
  `substring` in batches, and a slice and a subscript of an array that
  no batch function makes by the core.
- `tools/tessera-crosscheck`: its runs with Tessera on set the setting
  to 1 and draw `regexp_replace` with patterns of the crate's forms,
  one it refuses, and replacements with and without references to
  groups; the filters, `SIMILAR TO` and `NOT SIMILAR TO` in conditions;
  and `regexp_match`, its subscripts and `substring` in outputs and
  under `IS NULL`, with patterns only a filter takes among them, in the
  random queries of CI and of the nights.
- `tools/pg-regex-check`: its own tests of the count over the strings
  of a file and of the count split by the match.
- The check of every row in builds with assertions, over all of these.

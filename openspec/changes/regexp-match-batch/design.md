## Context

The capability regexp-functions computes `regexp_replace(text, text,
text)` a batch of rows at a time with the crate `pg-regex`
([its design](../../specs/regexp-functions/design.md)). Its pieces are
the ones this change builds on:

- a **step** of Tessera's expressions in `kernels/regexp.c`, registered
  by the OID of the function, under a deterministic collation, reading
  the string column in the bytes form where the input offers it;
- a **cache** of compiled patterns kept for the process, in
  `TopMemoryContext`, bounded by 64 MiB of its entries' memory. An
  **entry** is found by the collation and the bytes of the pattern and
  of the replacement. It holds the rows the core's function has computed
  of it, and the **compiled value**, `TessRegex`: the crate's pattern,
  its replacement and room for the answers of 64 strings;
- the rule that a pattern's first rows go to the core: the core's
  function computes the first `tessera.regexp_compile_rows` rows of an
  entry, 1 024 by default, so that it compiles the pattern first and
  raises its errors; the crate compiles the pattern after them;
- four entry points of `tessera-capi`, `tess_regex_compile`,
  `tess_regex_free`, `tess_text_regexp_find` and
  `tess_text_regexp_write`. The find calls the crate's
  [`Regex::find_batch`](../../../crates/pg-regex/src/lib.rs) over the
  strings of one word of 64 rows, with a **scratch area**, a bit for
  each byte of the longest string, which the C step gives;
- the core's function inside the step where the crate does not apply,
  and the check of every row the crate computes in builds with
  assertions.

The core's functions this change takes, in
`src/backend/utils/adt/regexp.c`:

- `~` and `!~` of `text` are `textregexeq` and `textregexne`; those of
  `char(n)`, `bpcharregexeq` and `bpcharregexne`, run the same C
  functions over the string with its trailing spaces.
  `regexp_like(text, text)` is `regexp_like_no_flags`. All three ask
  `RE_compile_and_execute` for no piece of the match, so the core
  compiles the pattern with `REG_ADVANCED | REG_NOSUB`: without its
  groups, which `removecaptures` in `regcomp.c` turns into groups that
  do not capture, back references aside. They compile first, then turn
  the string into 4-byte characters, free them, and return whether a
  match exists.
- `regexp_match(text, text)` is `regexp_match_no_flags`. It turns the
  string into 4-byte characters first, then compiles the pattern with
  `REG_ADVANCED` and its groups (`setup_regexp_matches`). It returns
  SQL `NULL` without a match. With a match it returns an array of
  `text`, of one dimension, lower bound 1: the piece of each group, or
  the match alone for a pattern without groups. A group that takes no
  part is a `NULL` element. The array is made by `construct_md_array`
  from text values (`build_regexp_match_result`). The function leaves
  its work in the current memory context: the 4-byte characters, a
  buffer to turn pieces back into UTF-8, the places of the pieces and
  the text values, some eight times the string.
- `(regexp_match(s, p))[n]` is the executor's subscript of that array
  (`array_get_element`): the element `n`, `NULL` outside the bounds.
- `substring(text, text)`, OID 2073, written `substring(s FROM p)`, is
  `textregexsubstr`. It compiles the pattern with `REG_ADVANCED` and
  its groups, then asks for the match and group 1. It returns `NULL`
  without a match; else the piece of group 1 for a pattern with groups,
  `NULL` where group 1 takes no part, and the match for a pattern
  without groups. So it is `(regexp_match(s, p))[1]`, by another path.
- `substring(s SIMILAR p ESCAPE e)` is `substring(text, text, text)`, a
  function of SQL whose body is `substring($1, similar_to_escape($2,
  $3))`; the planner puts that body in its place, and folds the
  translation of a constant pattern into a constant.
- Each call raises the core's errors of compiling, invalid pattern or
  too complex, at its first row, and those of a call with no collation
  or with a collation that is not deterministic. A string longer than
  268 435 454 bytes fails where it is turned into 4-byte characters.
- `SIMILAR TO` is not a function of its own. The parser makes
  `x SIMILAR TO p` into `x ~ similar_to_escape(p)`, and
  `NOT SIMILAR TO` into `!~`. The translation is immutable, so the
  planner folds it with a constant pattern into a constant:
  `^(?:` and `)$` around the pattern, `%` as `.*`, `_` as `.`, `(` as
  `(?:`, the characters `.`, `^`, `$` and `\` escaped, an escaped
  character as `\` before it, and the escape before a double quote as
  `){1,1}?(` or `){1,1}(?:`.

Tessera's expressions (`runtime/expr.c`) take a **predicate**, a
function of kind `TESS_FUNCTION_PREDICATE`, in a filter only: the step
narrows the mask of selected rows in place (`docs/function.md`). This
design calls `~`, `!~` and `regexp_like` the **filters**. A condition
may hold predicates under `AND`, `OR`, `NOT`, `IS TRUE` and the like,
and `x op ANY` of a short constant array becomes an `OR` of calls. A
**value**, of kind `TESS_FUNCTION_VALUE`, writes a result for each
selected row; `IS NULL` over a value is a condition. The compiler finds
a call's implementation by the OID of its function (`call_of`), and
takes a call that is a `FuncExpr` or an `OpExpr`; it takes no
subscript of an array, a `SubscriptingRef`, so today
`(regexp_match(s, p))[1]` goes whole to the core's interpreter. A call
gets a memory context, `call->context`. A value's is the expression's
context of values, reset when the next batch comes, so its results live
for a batch. A filter's is the expression's own context, which lives
for the whole query, so a filter's step frees what it takes there, as
the step of `regexp_replace` frees its scratch area and its buffer after
each word today. An argument that holds no column and calls nothing
volatile is a **scalar**, evaluated again for each batch.

## Goals / Non-Goals

**Goals:**

- The core's results and errors for `~`, `!~`, `regexp_like`,
  `SIMILAR TO`, `regexp_match`, its subscript by a constant and
  `substring` by a pattern, computed by the crate where it applies,
  with the rules of the capability: the first rows to the core, the
  cache's bound, no memory taken by a call over a batch.
- A filter takes the patterns the crate refuses only for the division
  of their groups, as `(www\.)?`, since the core itself compiles a
  filter without its groups.
- Fewer cycles than the core's functions for these calls, counted by
  the measurement plan.

**Non-Goals:**

- The forms with flags, `~*` and `!~*`, and the other functions of
  regular expressions (see "What we do not do").
- A subscript of an array that no batch function makes, and a slice.
- A clause of a regular expression checked by the Parquet source.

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
   │     a replacement: the find and the write, as before
   ├─ compressed or external values: unpacked, then a column of one
   └─ builds with assertions: each row against the core's function
```

A step finds its entry at each batch, as the step of `regexp_replace`
does. The entry's **use** says which way its pattern is compiled and
which calls it serves: a filter; a match, for `regexp_match`, its
subscript and `substring`; or a replacement. A batch then costs the
lookup and one call of Rust a word for a filter or a match.

## Decisions

### The functions taken

Registered as predicates, strict, read in the bytes form, under a
deterministic collation (`TESS_FUNCTION_DETERMINISTIC_COLLATION`), a
column first and a pattern that is a scalar:

- `~` of `text`, `textregexeq`, OID 1254, and `!~`, `textregexne`,
  OID 1256;
- `~` and `!~` of `char(n)`, `bpcharregexeq`, OID 1658, and
  `bpcharregexne`, OID 1659: the string with its trailing spaces, as
  the core reads it and as LIKE of `char(n)` is taken; `varchar` comes
  through its binary cast to `text`;
- `regexp_like(text, text)`, OID 6263.

Registered as values, strict, read in the bytes form, under a
deterministic collation:

- `regexp_match(text, text)`, OID 3396, a value of `text[]`, with the
  flag `TESS_FUNCTION_SUBSCRIPT`: its subscript by a constant is a value
  of `text` (see "A subscript of the array, with no array made");
- `substring(text, text)`, OID 2073, a value of `text`.

Refused, each left to the core's function:

- **The forms with flags**: `regexp_like(text, text, text)`, OID 6264,
  and `regexp_match(text, text, text)`, OID 3397, also with empty
  flags. The flags are the next changes' work: `g` and the forms of a
  start and a count, then `i`.
- **`~*` and `!~*`**: matching without regard to case, which the crate
  does not do; a later change takes them under `C` and `POSIX`.
- **`~` of `name`**, `nameregexeq`: `name` is the type of the catalogs,
  a value of fixed length, not a string the text kernels read.
- **A pattern that is a column**, as for `regexp_replace` and LIKE.
- **A filter as a value**, `SELECT s ~ p`: Tessera's predicates are
  filters, as LIKE is.

### SIMILAR TO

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
`{1,1}?` and goes to the core's function. The suites check each kind.

### A filter compiled without its groups

The core compiles a filter's pattern without its groups: its
`REG_NOSUB` turns every group that captures into one that does not,
but those a back reference names. So a filter's answer does not depend
on the groups, and the forms the crate refuses only to divide a match
among them, a quantified group that captures, as `(www\.)?`, and `|`
over a group that captures, as `(a|b)c|d`, can be taken for a filter.
Such patterns are common in filters, written with groups for grouping
alone.

The crate gains a second way to compile, a constructor of
[`Regex`](../../../crates/pg-regex/src/lib.rs), `new_without_groups`,
whose documentation holds its rules. Its parser reads `(` as `(?:`, so
the pattern has no group that captures; the forms are then those of
`Regex::new` with every group not capturing, and the limits those of
`Regex::new` but the count of groups. A back reference is refused, as
by `Regex::new`. A pattern so compiled has no group, so its tree has no
concatenation and a call divides nothing: the automata of the whole
pattern answer it. The value is an ordinary `Regex`: `groups` gives 0,
`find_batch` fills `Captures::get(0)` with the bounds of the match and
gives no bounds for a group, and a `Replacement` may read it as it
reads any pattern without groups. The contract's rule "PostgreSQL's
answer or a refusal" holds for it in its own words: its match is the
one PostgreSQL gives for the pattern compiled without its groups, and
it reports no group, as PostgreSQL reports none for such a pattern.

The checks are the crate's, as for its other forms:

- The tool `pg-regex-check` gains, in its recognizer of the forms, a
  reading of a pattern whose groups do not capture. The worlds of
  refusals record its verdict beside the other, and the crate's test of
  them checks `Regex::new_without_groups` against it as it checks
  `Regex::new`.
- A **world of tests**: the generator of the world of answers, with its
  groups that capture quantified or under `|`, over the same strings;
  for each, PostgreSQL's bounds of the match, which the tool asks of
  `regexp_instr` with the subexpression 0, as it asks the other worlds'
  matches, so that PostgreSQL compiles the pattern without its groups as
  a filter does; in a file of the corpus that CI makes again on each
  supported release and compares, as the others. The crate's test
  compares whether each string matches and `get(0)`.
- The patterns of the world of answers and of the list written by hand
  that `Regex::new` takes are compiled the second way too, and their
  matches compared with the same corpus: the second way takes every
  form the first does. Near a limit of memory the two may part, as the
  second way checks a match with both anchors by the automaton of the
  whole pattern where the first walks the two sides of its first
  division: `^(.*)a(?:a|b){20}$` is taken the first way and refused the
  second, and the crate's documentation says so.
- The list written by hand gains such patterns, as
  `^https?://(www\.)?([^/]+)/`, with strings chosen for each.
- The model, the reference apart from the engine, decides a test and
  gives the match's bounds by trying every piece of the string, from
  the same parsed pattern; a property test compares the crate with it.
  The fuzz target compiles every text both ways; the test of allocations
  and the count of steps take a pattern so compiled. The crate has no
  unsafe code and no proof by Kani, so neither Miri nor Kani has more
  to check here.

On the C side, `tess_regex_compile_filter` compiles a pattern this way
into a `TessRegex` with an empty replacement, the value
`tess_text_regexp_filter` reads. It is of the class `constant`, one
pattern a call, on the accepted bound A4, as `tess_regex_compile`.

Refused:

- **A filter with `Regex::new`**, the patterns with groups refused:
  the common `(www\.)?` would go to the core's function a row, which
  the core itself compiles without the groups.
- **A flag of `tess_regex_compile`**, a parameter that says "for a
  filter": the change of an entry point's signature and of every call
  of it, for a value that has no replacement. A second entry point
  keeps the first as it is.
- **A pattern rewritten by Tessera**, `(` made `(?:` before
  `Regex::new`: a second parser of the syntax, outside the crate whose
  corpus checks it, and a `\(` or a `[(]` it would have to know.

### The crate's answer for a filter

A filter asks only whether a string holds a match. The step's call
uses `find_batch` over the word, on a pattern compiled without its
groups, and reads
[`Captures::matched`](../../../crates/pg-regex/src/search.rs) of
each answer. No call of the crate answers only "matches".

What it costs. Over a string without a match, the find does what a call
that answers only "matches" would do: the checks of the literals and
the walks that look for a start, which end with no match. Over a string
with a match, the find does more than a filter needs, in two places:

- Without `^`, where the literals a match begins with give no start,
  its walk back from the string's end goes on to the leftmost start,
  where a filter could stop at the first start it meets.
- From the start, it walks on to the last end of the match, where a
  filter could stop at the first end.

It divides nothing, as the pattern has no group. For the family's
filters below, the last end is a few bytes on, where the automaton dies
or settles, and only `[0-9]{3}`, over strings of some 12 bytes, is
found by the walk back. Q29's pattern as a filter walks the host once
and stops where every rest matches. A filter mostly refuses strings,
which cost the same either way.

Refused, for now: **a call of the crate that answers only "matches"**,
such as `Regex::is_match_batch`. It would stop at the first proof of a
match: the first start found walking back from the end, or the first
end walking forward. It is one more change of the crate's public API: a
requirement of its spec, its documentation, the snapshot of its API,
and tests against its corpus and its model, whose answers the corpus
already holds. The rules of measuring ask evidence before an
optimization is proposed, and none counts this one yet.

The measurement plan bounds what such a call could save. It saves
nothing on a string without a match, and on a string with one at most
the find's whole work. So the find's cycles over the strings of a case
that match, counted over the family's own strings, bound the saving
from above; the count does not measure the saving itself, which only
the call would show. Where that bound stays under 5 per cent of each
filter case's cycles, the call cannot pay, as the rules of measuring
drop an item below a few per cent. Where it passes, the call becomes an
entry of the roadmap with those numbers.

### The cache: an entry for each use of a pattern

Was: an entry is found by the collation, the pattern and the
replacement. Will be: by the collation, the use, the pattern and the
replacement, empty for a filter and a match. The uses are three, by the
flags with which the core compiles the pattern:

- **a filter**: `~`, `!~` and `regexp_like`, compiled by the core
  without the groups, by the crate with `Regex::new_without_groups`;
- **a match**: `regexp_match`, its subscript and `substring`, compiled
  by the core with the groups (`REG_ADVANCED`), by the crate with
  `Regex::new`; they share an entry, as the core compiles them alike;
- **a replacement**: `regexp_replace`, with its replacement, as today.

The compiled value is a `TessRegex` for every use: a filter and a
match compile an empty replacement, which nothing reads, and their
calls fill the room of answers as the find does. The bound of 64 MiB,
the order of eviction and the rule that a failure leaks nothing do not
change. The setting `tessera.regexp_compile_rows` keeps its name and
its values; its rows are counted for each entry, so for each use of a
pattern apart.

Why the use is in the key: the core compiles a pattern with the flags
of the call, and the crate compiles a filter's otherwise than a
match's. The core's "too complex" follows the automata it builds, and
it builds fewer without the groups. An entry shared by every use would
let the crate compute the rows of one use after the core compiled the
pattern only under another's flags, and an error of the core could be
lost. With the use in the key, the core has compiled each entry's
pattern with the call's own flags before the crate computes a row of
it.

The spec promises what a query sees: the core's errors at the first
row the core would evaluate, and the same results at any value of the
setting. The count for each use is how the step keeps the first, an
internal rule; the kernels' test module shows it: a pattern filtered
past the setting's rows, whose `regexp_match` then starts with the
core's function.

Refused:

- **One entry for a pattern, whatever its use**: an error of the core
  under one use's flags could be lost under another's, as above.
- **The core's flags in the key in place of the use.** It would share
  an entry between `~` and `regexp_replace` with a replacement that
  names no group, which the core compiles alike but the crate does not,
  and the step would copy the core's rule of when it drops the groups.
- **A compiled value shared by the entries of one pattern**, counted
  once: a count of references between entries, to spare a compiling of
  a pattern used two ways, which few queries do.
- **A compiled value without the replacement for a filter or a
  match**: a second kind of value, to spare a replacement of no bytes.
  The room of answers is needed: the find writes its answers there.

### A subscript of the array, with no array made

`(regexp_match(s, p))[n]` is the usual way to read one group, and
`substring(s FROM p)` is the same with `n` of 1. Both are computed by
the step of a match, which gives each row the text of piece `n` from
the bounds the crate found, and makes no array.

The subscript reaches Tessera's expressions as a `SubscriptingRef`
over the call. The compiler's lookup of a call, `call_of`, the one place
that finds a call's implementation, takes such a node as a call of the
function under it, with the subscript as one more argument, where:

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
that holds the column: `analyze_value`, `analyze_filter`,
`numeric_scale`, `init_step`, `compile_value`,
`tess_expr_compile_filter` and the array clauses of `compile_cond`;
`expand` calls it too. The compiler
takes at most three arguments (`MAX_ARGS` of `runtime/expr.c`), so a
flagged function with three arguments of its own is refused, and the
comment of the flag in `tessera/function.h` says a flagged function
takes at most two. A subscript whose call holds no column is a scalar:
`scalar_leaf` sees it before `call_of`, and the core evaluates it once a
batch, as any scalar.

The flag, `0x40`, is a change of the C API of batch functions,
`tessera/function.h`, which `docs/function.md` states; its spec is the
requirement "A subscript computed by a batch function". An
implementation tells the call of a subscript by its count of arguments,
one more than the function's own. The compiler knows nothing of regular
expressions; it knows the flag.

The step of a match, called with three arguments, gives each row that
matched the text of piece `n` for `n` from 1 to the pattern's pieces,
copied from its string into the call's memory, and `NULL` for a row
without a match, for another `n`, and for a group that takes no part.
`substring(text, text)` is registered with a step that does the same
with `n` of 1. Where the crate does not apply, the core's function of
the subscript is `regexp_match_no_flags` and the executor's fetch of an
element, `array_get_element`; that of `substring` is `textregexsubstr`.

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

### The calls of a word

Three entry points of `tessera-capi`, declared in `tessera/text.h`;
the spec draws the layout of the bounds:

```c
/*
 * Compile pattern_len bytes of pattern for a filter, its groups read
 * as groups that do not capture, into *regex, which the caller owns
 * until it gives it to tess_regex_free, and the bytes it holds into
 * *memory; a NULL *regex and a *memory of 0 as for tess_regex_compile.
 */
extern TessStatusCode tess_regex_compile_filter(const char *pattern,
                                                Size pattern_len,
                                                TessRegex **regex,
                                                Size *memory,
                                                TessStatus *status);

/*
 * Whether the strings of word `word` of rows hold a match of regex,
 * a value of tess_regex_compile_filter: the word keeps the rows whose
 * string holds one, or, negate, holds none; a row with NULL leaves,
 * and a row whose string is not in place leaves and is set in word
 * `word` of rest. scratch as for tess_text_regexp_find.
 */
extern TessStatusCode tess_text_regexp_filter(TessRegex *regex,
                                              const TessTextArg *column,
                                              bool negate,
                                              TessRowMask *rows,
                                              uint32 word,
                                              uint64 *scratch,
                                              Size scratch_words,
                                              TessRowMask *rest,
                                              TessStatus *status);

/*
 * The pieces regexp_match returns for the strings of word `word` of
 * rows, regex a value of tess_regex_compile with an empty replacement:
 * *pieces gets the pattern's groups, or 1 without groups; word `word`
 * of matched gets the selected rows whose string holds a match, and
 * that of rest those whose string is not in place; the bounds of each
 * matched row's pieces go to bounds as the spec draws them, which
 * needs 128 * *pieces slots.
 */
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

The filter and the match gather the selected strings of the word in
place, as the find does, call `find_batch` into the compiled value's
room, and write only what the caller gave. The C step sizes the
scratch area by the longest selected string of the word in place, a
bit a byte, takes it from the call's memory and frees it when the word
is done, as the step of `regexp_replace` frees its own: a filter's call
memory lives for the whole query. It sizes the bounds of a match for 32
pieces, the most a pattern has, and takes them from the call's memory
once a call, at its first word, and frees them when the call ends:
32 KiB is past the largest piece the call's memory hands out from its
blocks, so each word would allocate them anew, and a match's call
memory lives for a batch anyway. The negation of `!~` is applied in
Rust, as `tess_text_like` applies NOT LIKE's, so that the C step
handles both the same way. A group that takes no part has no piece in
the crate's answer; the crate's forms never give one today, and the
call marks it so that the C step makes a `NULL` element, as the core
does.

Refused:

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
  stride of the pattern's own pieces keeps them together for the few
  groups most patterns have, and costs the caller one multiplication.
- **The name `tess_text_regexp_test`**: it reads like the kernels'
  functions for the test module, `tess_regexp_test_counts` and
  `tess_regexp_test_bound`.

### regexp_match's array, made on the C side

For each row that matches, the step of `regexp_match` without a
subscript makes a text value of each piece, copying its bytes from the
string, a `NULL` element for a piece of `SIZE_MAX`, and gives them to
`construct_md_array` with the type `text`, one dimension of the
pattern's pieces and a lower bound of 1, as the core's
`build_regexp_match_result` does. The text values are made in the
step's scratch context (below), the array in the call's memory, and the
scratch context is reset after each row's array, so a batch keeps its
arrays alone. A row without a match is `NULL`. The core makes its
elements from its 4-byte characters turned back into UTF-8, which are
the string's own bytes for valid UTF-8, and `construct_md_array` stores
every element with a header of 4 bytes. So the arrays are the core's to
the byte. An array past 1 GB fails in `construct_md_array` with the
core's error, as the core's does, since the same function makes both;
a string longer than the core takes goes to the core's function, as
below.

Refused:

- **Rust writing the array**, its header, its dimension, its bitmap of
  `NULL` elements and its aligned elements: PostgreSQL's format, which
  the C side keeps, as it keeps the headers of text values.
- **The array's bytes written by the C step itself**, without the text
  values and their copy: the core's layout written a second time. The
  copy of each piece is counted by the measurement plan; a writer of
  the array's bytes comes only with a count that shows its worth.

### The core's function where the crate does not apply

As for `regexp_replace`: all the rows of a call when the server's
encoding is not UTF-8, when the call has no collation, when the pattern
is longer than 4 000 bytes, while the core's function has computed
fewer rows of the entry than the setting says, and when the crate
refused the pattern; and a word with a string longer than 268 435 454
bytes, which the core refuses. Each call's step uses its own core
function under the call's collation: `textregexeq`, `textregexne`,
`regexp_like_no_flags`, `regexp_match_no_flags`, the same and
`array_get_element` for a subscript, `textregexsubstr`, or
`textregexreplace_noopt`. A filter keeps a row where the core's
function returns true. The rule of a word whose results pass 1 GB
belongs to `regexp_replace` alone: a filter makes no result, and a
match makes each row's result apart.

The rows of the core, which the three uses share, call the core's
function a row at a time through a call frame of their own, which reads
whether the result is `NULL`, in the step's **scratch context**, reset
after each row; a result by reference is copied into the call's memory.
The scratch context is a child of the call's memory, made on the first
row of a call that needs it, a row of the core or a row that
`regexp_match` matched, and deleted before the call returns. So a
filter, whose call memory lives for the whole query, keeps nothing past
its call, and an error raised inside the call frees the scratch context
with the expression's memory, its parent. `regexp_match_no_flags` and
`textregexsubstr` need both: they return SQL `NULL` without a match,
which `DirectFunctionCall` takes for a fault and raises an error on,
and `regexp_match_no_flags` leaves some eight times the string in the
current context, which a batch of long strings would pile up in the
call's memory. The step of `regexp_replace` calls its function so too,
at the cost of one copy of each result it computes this way.

Refused: **`DirectFunctionCall` in the call's memory**, as the step of
`regexp_replace` calls its function today: it fails on a `NULL`
result, and it keeps each row's work until the call's memory is freed,
at the next batch for a value and at the query's end for a filter.

### The check of builds with assertions

In a build with assertions, the step computes each row the crate
decided again with the core's function, through the same call frame and
scratch context as the rows of the core: for a filter, whether the row
stays; for a match, whether it is `NULL`, and the bytes of the array or
of the text. A difference raises an internal error that names the row.
A string that is not valid UTF-8 or holds a zero byte is not compared,
as for `regexp_replace`.

### Bounds and interrupts

`.github/entry-points.txt` gives `tess_regex_compile_filter` the class
`constant`, one pattern a call, and `tess_text_regexp_filter` and
`tess_text_regexp_match` the class `batch`, one word of at most 64
strings, all on the accepted bound A4, one value of a row, which covers
a regular expression of `pg-regex` over it and the compiling of its
pattern within the crate's limits. The work on a value is a subset of
the find's, which A4 holds already, and compiling without groups builds
fewer automata than with them. The design of the open change
`bounded-rust-calls` says A4 holds such an expression "as the batch
function of `regexp_replace` computes it"; the sentence will name the
batch functions of regular expressions, a change of words only, as its
spec already covers any regular expression of the crate over one value.
If that change closes first, the sentence is in
`openspec/specs/bounded-calls/design.md`. The node checks for
interrupts once a batch.

### The crate and its forecast

The forecast of `pg-regex`'s contract named "other functions: `~`,
`regexp_match`, `regexp_like`, `substring` by a pattern: new calls over
the same compiled pattern; the match without the division where no
group is asked for". This change gives the match without the division
for a filter, but by a second way to compile, which touches the parser
and its forms, the recognizer of the tool and the corpus, which that
item did not name; its item of flags names the parser, as
`REG_NOSUB` is a flag of the core's compiling. So it departs from the
forecast over the boundary between the crate and its callers in
Tessera, the boundary of the roadmap's entry `pg-regex-boundary`,
opened by the first departure, when the crate came to say the memory
of its compiled values. By the rules of contracts, a second departure
over one boundary calls for a diagnosis first: the crate's task begins
by finding whether that boundary has worn, listing each public item of
the crate and whether a caller other than Tessera needs it. If it has
worn, the task simplifies before it adds, after the maintainer's word;
if not, it corrects the forecast, with the evidence, to name a second
way to compile for a test of a match: the parser and its forms, the
recognizer and the corpus; not the automata, the tree or the division.
The roadmap's entry records the departure and the diagnosis.

The contract's rule "PostgreSQL's answer or a refusal" gains the test
of the world of tests among its checks, as a check in CI may.

### Where the code lives

The steps live in `kernels/regexp.c`, which the three uses share with
their lookup, their rows of the core and their unpacking of compressed
values; the entry points in `crates/tessera-capi/src/c/regex.rs`; the
second way to compile in `pg-regex`'s parser and API. No crate gains a
dependency.

The subscript touches two parts that the contract of regexp-functions
did not name in its forecast: the C API of batch functions,
`tessera/function.h`, by a flag, and the compiler of expressions,
`runtime/expr.c`, by the lookup of a call that sees the subscript. The
flag keeps the compiler free of regular expressions: it reads a flag of
the description, as it reads the others. Each departure goes into an
entry of the roadmap for simplifying the part, as the rules ask:
`regexp-functions-boundary`, which names the boundary between the batch
functions of regular expressions and the compiler of expressions. The
rest of the forecast holds: the crate's API and corpus, the steps, the
entry points, the cache's key and compiled value for a call without a
replacement, not the bound of its memory.

The contract's rules gain checks, as a check in CI may: "No memory in a
call over a batch" the test of allocations of a filter and a match;
"The crate computes a taken pattern" the kernels' test module's
functions of a filter and of a match,
`tessera_test_kernels_module_regexp_filter()` and
`tessera_test_kernels_module_regexp_match()`. "Kept memory within a
bound" keeps its check: its function,
`tessera_test_kernels_module_regexp_bound()`, gains entries of a filter
and of a match.

## Was and will be

- **The functions registered.** Was: `regexp_replace(text, text,
  text)`. Will be: also `~` and `!~` of `text` and `char(n)` and
  `regexp_like(text, text)` as predicates, and `regexp_match(text,
  text)`, with the flag of a subscript, and `substring(text, text)` as
  values.
- **The crate.** Was: one way to compile, which refuses a quantified
  group that captures and `|` over one. Will be: also
  `Regex::new_without_groups`, for a test of a match, which takes them;
  the recognizer, the corpus and the model with it.
- **The cache's key.** Was: the collation, the pattern and the
  replacement. Will be: the collation, the use, the pattern and the
  replacement, empty but for `regexp_replace`.
- **The setting's rows.** Was: counted for each pattern and
  replacement. Will be: for each entry, so for each use of a pattern.
- **The entry points.** Was: four. Will be: seven, with
  `tess_regex_compile_filter`, `tess_text_regexp_filter` and
  `tess_text_regexp_match`.
- **The C API of batch functions.** Was: no subscript. Will be: the
  flag `TESS_FUNCTION_SUBSCRIPT`, and the compiler of expressions
  computes a subscript by a constant of a flagged function's call.
- **The step.** Was: one for `regexp_replace`, which calls the core's
  function by `DirectFunctionCall` in the call's memory. Will be: one
  for each use, sharing the lookup, the unpacking and the rows of the
  core, which call through a frame of their own in a scratch context.
- **`SIMILAR TO` and `substring` by `SIMILAR`.** Was: the core's
  interpreter a row. Will be: in batches where the translation is of
  the crate's forms.
- **The contract's checks.** Was: of `regexp_replace`'s calls and
  step. Will be: also of a filter's and a match's.
- **The tools.** Was: the random queries and the family `regexp` draw
  `regexp_replace`, and `pg-regex-check count` reads a Parquet column
  and counts the match of every string together. Will be: also the new
  functions; the count reads strings from a file too, compiles them as
  a filter does where asked, divides them by the answer of the match,
  and counts the batches of each part apart.

## What we do not do

- **A call of the crate that answers only "matches"**: no count shows
  its worth yet (see "The crate's answer for a filter").
- **A subscript of an array no batch function makes**, a slice, and a
  subscript that is not a constant: left to the core (see "A subscript
  of the array, with no array made").
- **The other functions**: `regexp_count`, `regexp_instr`,
  `regexp_substr`, `regexp_matches`, `regexp_split_to_table` and
  `regexp_split_to_array`, each needing answers or forms of its own.
- **The forms with flags, `~*` and `!~*`**: the next changes.
- **A clause of a regular expression checked by the Parquet source**:
  a later entry; the reader would depend on `pg-regex`, across the
  contract's rule "The automata in one library".

## Risks / Trade-offs

- [A pattern used two ways is compiled twice and counted twice in the
  bound] → It is rare. Each compiling is paid only after the core
  computed the use's first rows, and the bound holds the sum.
- [The forms a filter takes are wider than a match's, so one pattern
  can be the crate's in a filter and the core's in `regexp_match`] →
  Each use has its own entry, and the core computes what the crate
  refuses.
- [The find's work past the answer of a filter on rows that match] →
  The measurement plan bounds what a call that answers only "matches"
  could save; the call follows the count, not a guess.
- [Two copies of each piece of a bare match, into a text value and
  into the array] → Counted by the family's case of a match; a direct
  writer of the array follows a count. A subscript and `substring` copy
  their piece once.
- [A copy of each result of `regexp_replace` that the core computes] →
  Only on the rows of the core, some 8 600 cycles each, beside which a
  copy of the result is small.
- [Strings that are not valid UTF-8 or hold a zero byte, which a
  Parquet column that trusts its bytes can give] → As for
  `regexp_replace`: the crate promises the core's answer for neither,
  and the check of builds with assertions skips them.

## Measurement plan

- What:
  - The family `regexp` of `bench/pg` gains nine cases over its table
    `bench_regexp`, in a commit of its own that changes no code, the
    base of the count; the commit also adds them to the two lists of
    cases whose plans the family writes to `plans.txt`:
    - `regexp_filter_host`: `count(*)` of the rows where
      `u ~ '^https?://(?:www\.)?site1[0-9]{2}\.ru/'`, `^` and a literal
      start, some 2 per cent of the rows kept;
    - `regexp_filter_capture`: the same with `(www\.)?`, a quantified
      group that captures, which only a filter's way to compile takes;
    - `regexp_filter_path`: where `u ~ '/(?:photo|video)/'`, no anchor,
      the literals a match begins with, some 10 per cent kept;
    - `regexp_filter_not_digits`: where `x !~ '[0-9]{3}'`, no literal,
      negated, over the short strings;
    - `regexp_like_q29`: where `regexp_like(u,
      '^https?://(?:www\.)?([^/]+)/.*$')`, every row kept;
    - `regexp_match_host`: `regexp_match(u,
      '^(https?)://(?:www\.)?[^/]+/([a-z]+)')`, the array of the scheme
      and the first word of the path, a walk over the host between
      them, as a grouping's key of 40 groups, few enough that neither
      side spills at the default `work_mem`, counted, as query 29's
      case groups its key;
    - `regexp_match_piece`: piece 2 of the same, the first word of the
      path, as a grouping's key;
    - `regexp_substring_host`: `substring(u FROM
      '^https?://(?:www\.)?([^/]+)/')`, the host, as a grouping's key;
    - `guard_filter_refused`: where `x ~ '\d{3}'`, a class escape the
      crate refuses, which the core's function computes in both.
  - First, a run that counts nothing builds both sides and makes the
    family's tables outside the deadline of a count: `cargo ab measure
    --base <that commit> --family regexp --cases '^nothing$'`.
  - Then two counts, their cases split now so that each fits the
    deadline, six cases each: the filters, `--cases
    '^(regexp_filter_|regexp_like_|guard_filter_)'`; and the matches
    with the cases of `regexp_replace` whose rows of the core change
    their call, `--cases
    '^(regexp_(match_|substring_|q29|turns)|guard_refused)'`. Each is
    `cargo ab measure --base <that commit> --family regexp --counters
    --cycles --rounds 2 --deadline 300`, then with `--counters` alone
    for the instructions. `regexp_turns`'s patterns spend their first
    rows in the core's function at every turn, and all of
    `guard_refused`'s rows are the core's. A run the deadline stops is
    kept and explained in the record of the count, and not run again.
  - The bound of a call that answers only "matches": `pg-regex-check
    count` gains, in this change, strings read from a file, one a line;
    a compiling as a filter's, with `Regex::new_without_groups`; and a
    count split by the match: it divides the strings by the answer of
    `find_batch` first, then counts the batches of each part apart. It
    counts the five filters' patterns over the family's own columns,
    `u` and `x`, written to files by `\copy` from the bench cluster.
- How: release builds of PostgreSQL 19rc2 without assertions, the
  build of the last counts, with pg_pmu, named with its path in the
  record of the count; on an idle machine, after the maintainer's word
  (docs/measuring.md); cycles decide, instructions beside them. Every
  case is timed with Tessera on and off; the runs without Tessera are
  the control, whose move between the sides is the machine's, and a
  case is read against it. Each case's plan is read in `plans.txt`:
  TessFilter's batch filter or a batch projection computes the
  function with Tessera; at the base TessFilter's row filter or the
  projection's row expression computes it. A case whose plan at the
  base shows no batch node is changed in the commit of the cases,
  before it becomes the base. The tool's counters need root on macOS,
  so the maintainer runs its count. ClickBench and TPC-H filter by no
  regular expression and are not run.
- Hypotheses:
  - The filters in far fewer cycles than at the base: the core builds
    its automata's states again at each row and turns each string into
    4-byte characters; the crate took 1.0 to 2.8 cycles a byte for
    patterns like these, some 70 to 200 cycles for a URL of 73 bytes,
    with the step's work of a word beside it.
  - `regexp_filter_capture` as `regexp_filter_host`: the same automata,
    as its group does not capture.
  - `!~` over the short strings gains less: the step's work a row
    weighs more beside some 12 bytes.
  - `regexp_like_q29` far fewer than at the base, near
    `regexp_filter_host`: compiled without its group, it walks the host
    once.
  - The bare match fewer than at the base; the arrays and the copies of
    their pieces add some hundreds of cycles a row. The piece and the
    substring fewer than the bare match, with one copy and no array.
  - `guard_filter_refused` the same or fewer: at the base TessFilter
    computes its condition through the core's interpreter a row, after
    the change the step calls the core's function a row inside the
    batch filter; the work of the core is the same.
  - `regexp_q29` the same: its step gains the use in its lookup.
  - `regexp_turns` and `guard_refused` the same: their rows of the core
    go through the new call frame and scratch context, a copy of each
    result and a reset a row, small beside the core's 8 600 cycles a
    row.
  - The bound of a call that answers only "matches" under 5 per cent
    of the cycles of `regexp_filter_host`, `regexp_filter_capture` and
    `regexp_filter_path`, whose rows mostly do not match. Not for
    `regexp_filter_not_digits`, most of whose strings hold three digits
    running, nor for `regexp_like_q29`, whose every row matches: there
    the bound cannot rule the call out, and only the call's own count
    would show its saving.
- Threshold: each case of a filter or a match in fewer cycles than at
  the base, beyond the control's move; `guard_filter_refused` in fewer
  or the same; `regexp_q29`, `regexp_turns` and `guard_refused` within
  their readings' spread and the control's move. Above, a stop for the
  maintainer's decision. A filter case whose bound of a call that
  answers only "matches" passes 5 per cent of its cycles makes that
  call an entry of the roadmap with the numbers; else the description
  of the close says it would not pay.

## Decisions of the maintainer

- 2026-11-30: the work of a regular expression of `pg-regex` over one
  value is the accepted bound A4, with a check for interrupts once a
  batch; this change rests on it.
- 2026-12-02: after `regexp-replace-batch`, in this order,
  `regexp-match-batch`, `regexp-replace-forms` (the flag `g`, a start
  and a count), then `regexp-case-insensitive` (`i`, `~*` and `!~*`
  under `C` and `POSIX`).
- 2026-12-02: compiled patterns stay in Rust's memory; a quota of it by
  a setting is the later entry `rust-memory-quota`.
- 2026-12-02: a clause of a regular expression checked by the Parquet
  source is the later entry `parquet-pattern-clauses`, out of this
  change.
- 2026-12-02: the plan approved. On its questions:
  - the change takes `(regexp_match(s, p))[n]` with a constant `n` as
    a value of `text`, the piece or `NULL`, with no array made;
  - it takes `substring(text FROM pattern)`;
  - a filter takes the patterns refused only for the division of their
    groups, by a way of the crate to compile without groups, in this
    change;
  - `~` and `!~` of `char(n)` are taken;
  - a call of the crate that answers only "matches" is decided by the
    count's bound against 5 per cent of a filter case's cycles.

## Files

- `kernels/regexp.c`: the seven functions registered, the cache's key
  with the use, the steps of a filter and of a match, a piece and an
  array, the rows of the core in a scratch context, the check of builds
  with assertions.
- `include/tessera/text.h`: the three declarations.
- `include/tessera/function.h`, `runtime/expr.c`: the flag of a
  subscript and its compiling.
- `crates/tessera-capi/src/c/regex.rs`: the three entry points.
- `crates/pg-regex/src/lib.rs`, `crates/pg-regex/src/parse.rs`,
  `crates/pg-regex/src/model.rs`, `crates/pg-regex/README.md`:
  `Regex::new_without_groups`, its parser's reading and its model.
- `openspec/specs/pg-regex/public-api.txt`,
  `openspec/specs/pg-regex/contract.md`: the snapshot of the API, the
  forecast corrected, the new check.
- `tools/pg-regex-check/src/forms.rs`,
  `tools/pg-regex-check/src/corpus.rs`,
  `tools/pg-regex-check/src/hand.rs`: the recognizer's reading without
  groups, the world of tests and its file, the list written by hand.
- `crates/pg-regex/tests/corpus/`: the corpus made again.
- `.github/entry-points.txt`: the classes and the bound.
- `openspec/changes/bounded-rust-calls/design.md`, or
  `openspec/specs/bounded-calls/design.md` once that change is closed:
  the words of A4.
- `openspec/specs/regexp-functions/contract.md`: the new checks of its
  rules; the forecast at the close.
- `docs/function.md`, `docs/kernels.md`, `docs/limitations.md`,
  `docs/parquet.md`, `docs/nodes.md`, `docs/expr.md`: the functions
  taken, the flag of a subscript and the subscripts the compiler takes,
  the entry points, the setting's rows for each use.
- `tools/tessera-crosscheck/src/generate.rs`,
  `tools/tessera-crosscheck/README.md`: the new calls drawn.
- `tools/pg-regex-check/src/count.rs`,
  `tools/pg-regex-check/src/main.rs`: strings from a file, a compiling
  as a filter's, and the match's count split by the strings that match.
- `bench/pg/regexp.sql`, `bench/pg/README.md`: the family's cases.
- `docs/benchmarks/<date>-regexp-match-batch/`: the record of the
  count, at the close.

## Tests

- `crates/pg-regex`: the corpus's world of tests and the worlds of
  refusals read without groups (`tests/corpus.rs`), the list written by
  hand, the model and a property test of a test, the fuzz target
  compiling both ways, the test of allocations and the count of steps
  with a pattern compiled without groups.
- `crates/tessera-capi/tests/text.rs`: the three entry points over a
  word in the bytes form and as `Datum` values, rows not selected,
  `NULL` and compressed values, the second word of a mask, a filter
  negated, a filter's pattern with `(www\.)?`, patterns with three
  groups and without groups, the bounds at their slots, patterns
  refused for a filter, a scratch area and an array of bounds too
  short; under Miri too, with small patterns.
- `crates/tessera-capi/tests/regexp_alloc.rs`: no allocation in a
  filter and in a match, under `--cfg count_allocations`.
- `test/tessera_kernels_module_test.c` and
  `test/sql/kernels_module.sql`: the steps of a filter and of a match,
  bare, with a subscript and as `substring`, over the column of 200
  rows built in C, against the core's functions, until each pattern
  passes the setting's rows, and the counts of the cache, by
  `tessera_test_kernels_module_regexp_filter()` and
  `tessera_test_kernels_module_regexp_match()`: the crate's rows of
  each use, and a pattern filtered past the setting's rows whose
  `regexp_match` starts with the core's function;
  `tessera_test_kernels_module_regexp_bound()` with entries of every
  use.
- `test/sql/types.sql`, over a table's `Datum` values, and
  `test/sql/source_scan.sql`, over the test source's bytes form: the
  spec's scenarios, Tessera on against off, with the setting at 1 and
  each pattern computed over a first batch before the rows under test;
  `test/sql/parquet.sql`: the functions among those of a Parquet
  column; `test/sql/coverage.sql`: a subscript and `substring` in
  batches, a slice by the core, and `t ~ '^name 1'` in batches.
- `tools/tessera-crosscheck`: `~`, `!~`, `regexp_like`, `SIMILAR TO`
  and `NOT SIMILAR TO` in conditions, and `regexp_match`, its
  subscripts and `substring` in outputs and under `IS NULL`, with the
  patterns of the crate's forms, patterns only a filter takes, and one
  the crate refuses.
- `tools/pg-regex-check`: its own tests of the recognizer's reading
  without groups, of reading strings from a file and of the split
  count.
- The check of every row in builds with assertions, over all of these.

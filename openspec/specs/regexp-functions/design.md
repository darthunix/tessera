# regexp-functions: how it is built

The functions of regular expressions look for a match of a regular
expression, the **pattern**, in a string. This part computes six kinds
of them a batch of rows at a time with the crate `pg-regex`:

- `regexp_replace(text, text, text)`, which replaces the first match
  with a **replacement**;
- the **forms** of `regexp_replace` with flags, a start and a count,
  which replace every match, with the flag `g`, or the match a count
  names, searched from a start;
- the **filters** `~` and `!~`, of `text` and of `char(n)`, and
  `regexp_like`, which keep the rows whose string holds a match, or,
  for `!~`, holds none; `SIMILAR TO` comes with them;
- `regexp_match`, which gives the pieces of the match as an array of
  `text`;
- its subscript by a constant, `(regexp_match(s, p))[n]`, one piece;
- `substring(text, text)`, written `substring(s FROM p)`, the piece of
  the first group.

Each of them may also match **without regard to case**: `~*` and
`!~*`, and the flag `i` of `regexp_replace`, `regexp_like` and
`regexp_match`. A letter of the pattern then stands for its lower and
its upper case under the call's **collation**, the rules of characters
a column's text is read by. The step gives the crate those cases, which
it takes from the core. And each of them takes patterns with
**classes** of characters, as `\d`, `\w` and `[[:alpha:]]`, whose
characters the call's collation decides: the step gives the crate the
characters of each class a pattern names, which it builds by the
core's own test of one character. And each of them takes patterns with
**constraints**, which match no character but look at a place between
two: `^` and `$` anywhere in a pattern, `\A` and `\Z`, and the **bounds
of a word**, as `\y`, which read whether the characters beside a place
belong to a word. The crate reads a bound on bytes, so where the
collation's words may hold characters past ASCII it gives up a string
with a character past ASCII that its search would walk, and the step
gives that row to the core's function.

The crate gives the core's answers for the patterns it takes, and every
other case is left to the core's own function. Each call of the crate
works within a budget of steps that a setting gives, so that a cancel
takes effect within about a second. This page explains how
the part is built and why. What it promises is in its spec,
[spec.md](spec.md), and the rules of its build in its contract,
[contract.md](contract.md).

## Background

A **batch function** of Tessera computes a SQL function over a batch
of rows in one call of a kernel. It is registered by the OID of the
function in `pg_proc`, as a **value**, which writes a result for each
selected row, or as a **predicate**, which narrows the mask of the
selected rows in place and serves in a filter only
(`docs/function.md`). At the executor's start, a call of one to six
arguments whose function is registered, whose first argument is a
column and whose other arguments are not, becomes a **step** of a
chain; every other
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
- `regexp_replace(text, text, text, text)`, OID 2285, is
  `textregexreplace`, whose fourth argument holds **flags**. Flags that
  begin with a digit raise `invalid_parameter_value`, 22023, with a hint
  to cast the argument to an integer. `parse_re_flags` reads the rest:
  `g` sets no flag of compiling and asks for every match; `i`, `n`, `x`
  and the others change how the pattern is compiled; `c` clears the
  flag of `i`, and `s` and `t` clear flags that are clear by default;
  the letters are read in order, so the last of `i` and `c` wins; any
  other letter raises 22023.
  `regexp_replace(text, text, text, int4, int4, text)`, OID 6251, is
  `textregexreplace_extended`, with a **start**, the character from
  which the search begins, counted from 1, and a count `N`, the number
  of the match to replace, 0 for every one; OID 6252, without flags,
  and OID 6253, without `N` and flags, run the same C. A start below 1
  raises 22023, and so does an `N` below 0; then the flags are read. An
  `N` given wins over `g`; without it, `N` is 0 for `g`, else 1. These
  errors come before the pattern is compiled, at each row the core
  evaluates, so a query that evaluates no row raises none. All four
  forms are strict.
- `replace_text_regexp` searches from the start while it is not past
  the string's length in characters. It counts each match; for an `N`
  above 0 it passes the matches before the `N`th, replaces that one and
  stops; for 0 it replaces each. The next search begins at the match's
  end, one character further after an empty match. It checks for
  interrupts once a match. A search from a place inside the string
  still ties `^` to the string's start: the start state there is chosen
  by the character before the place (`rege_dfa.c`), so a pattern tied
  by `^` matches once at most, at the start.
- `~` and `!~` of `text` are `textregexeq` and `textregexne`; those of
  `char(n)`, `bpcharregexeq` and `bpcharregexne`, run the same C
  functions over the string with its trailing spaces.
  `regexp_like(text, text)` is `regexp_like_no_flags`. All three ask
  for no piece of the match, so the core compiles the pattern with the
  flag `REG_NOSUB`, **without its groups**: `removecaptures` in
  `regcomp.c` turns every group that captures into one that does not,
  but those a back reference names.
- `~*` and `!~*` of `text` are `texticregexeq` and `texticregexne`, OIDs
  1238 and 1239; those of `char(n)`, `bpcharicregexeq` and
  `bpcharicregexne`, 1656 and 1657, run the same C. They compile the
  pattern with `REG_ICASE`, without regard to case, and without its
  groups, as `~` does.
- `regexp_like(text, text, text)`, OID 6264, and
  `regexp_match(text, text, text)`, OID 3397, take flags, read by
  `parse_re_flags` as for `regexp_replace`, and raise 22023 for `g`,
  which asks for every match where they give one.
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

With `REG_ICASE` the core's compiler folds the pattern, not the
string (`regcomp.c`, `regc_locale.c`). A plain character, and a single
member of a bracket expression, stands for the set `allcases(c)`: its
lower and its upper case by the collation's mapping of one character,
which need not hold the character itself. A range written with `-`,
`range(a, b, cases)`, stands for itself and the cases of each of its
characters, and a bracket expression with `^` is complemented after.
So under `pg_c_utf8` the letter of title case `ǅ` gives `ǆ` and `Ǆ`,
and neither `ǅ` nor `[ǅ]` matches the string `ǅ`, where `[ǅ-ǅ]`, a
range, does. The mapping is the collation's (`regc_pg_locale.c`):

- a collation of the **C character type**, `ctype_is_c` of its
  `pg_locale_t` (`C`, `POSIX`, `ucs_basic`, and a collation of libc
  whose `LC_CTYPE` is `C` or `POSIX`), maps the 26 letters of ASCII and
  leaves every other character as it is;
- the builtin provider's `pg_c_utf8` and `pg_unicode_fast`, and ICU,
  give Unicode's simple mappings: `é` with `É`, `ı` with `I`, the
  Kelvin sign with `k`, `ſ` with `S`, `ς` with `Σ`;
- libc for a language gives its locale's, `towlower_l` and
  `towupper_l`, so a Turkish locale maps `i` to `İ` and `I` to `ı`; but
  the database's default collation keeps the rules of `C` for the
  characters up to 127 (`is_default`).

PostgreSQL 19 and later export that mapping, `pg_towlower` and
`pg_towupper` of `utils/pg_locale.h`. PostgreSQL 18 keeps it static in
`regc_pg_locale.c`: a choice among strategies by the collation's
provider, made when the engine sets its collation.

A **class** of characters is named in a pattern by an escape, `\d`,
`\s` and `\w`, the classes `digit`, `space` and `word`, and `\D`,
`\S` and `\W`, their complements, alone or inside a bracket
expression, or inside a bracket expression by `[:name:]`, for fourteen
names (`regc_lex.c`, `regc_locale.c`); inside one a complemented class
is added after the other members, so `[a\D]` is `a` and every
character that is not a digit. Four classes are fixed whatever the
collation (`cclasscvec`): `ascii`, `blank`, `cntrl` and `xdigit`. The
nine others hold the characters for which a **test of one character**
under the collation says yes: `alnum`, `alpha`, `digit`, `graph`,
`lower`, `print`, `punct`, `space` and `upper`; `word` is `_` and
`alnum`. With `REG_ICASE` `upper` and `lower` read as `alpha`, and a
class's characters are not folded, so `\d` with `i` is `\d`. The core
asks the test of every character up to U+07FF once a collation in a
backend, and of a character above it at match time, so a class holds
exactly the characters its test accepts, over all of Unicode. The test
is the collation's (`regc_pg_locale.c`):

- the C character type: a fixed table of ASCII, `pg_char_properties`,
  which accepts no character past U+007F;
- the builtin provider: Unicode's properties, `pg_u_isalpha` and its
  siblings of `common/unicode_category.h`, with `digit`, `alnum` and
  `punct` in their POSIX form under `pg_c_utf8`, whose `digit` is
  `0-9` alone, and in Unicode's under `pg_unicode_fast`;
- ICU: `u_isdigit`, `u_isalpha` and their siblings of its library;
- libc in UTF-8: `iswdigit_l` and its siblings of the locale; the
  database's default collation has no rule of its own for classes, as
  it has for cases.

PostgreSQL 19 and later export the test, `pg_iswalnum`, `pg_iswdigit`
and their siblings of `utils/pg_locale.h`, the functions the engine
calls. PostgreSQL 18 keeps it static: a strategy chosen by the
collation's provider, as for the cases, over the same functions.

A **constraint** makes arcs of the core's automaton and no node of its
tree (`parseqatom` in `regcomp.c`), so it is zero-width and changes no
rule of preference. In an advanced expression `^` and `$` are anchors
anywhere, also after `|` or `(`, and `\A` and `\Z` are the start and the
end of the string (`regc_lex.c`). The SQL functions pass no flag of
execution, so without the flags `n` and `w`, under which `^` and `$`
also match beside a newline, `^` is `\A` and `$` is `\Z`. A **bound of
a word**, `\y`, `\Y`, `\m`, `\M`, `[[:<:]]` or `[[:>:]]`, reads whether
the characters beside its place are characters of a word: the class
`alnum` of the collation and `_` (`wordchrs` in `regcomp.c`), so the
ASCII letters and digits under the C character type, and letters and
digits past ASCII too under the builtin provider, ICU and libc for a
language. The start and the end of the string are no character of a
word. A walk of the core's automaton over a piece starts with the
character before the piece and reads one character past it
(`rege_dfa.c`), and `regexp_replace` with `g`, a start or a count
passes the whole string and the place of a search: so `^` matches in
the first search alone, and a bound reads the character before the
place. A quantifier right after a constraint, as `^*`, is an error of
syntax, "quantifier operand invalid", raised at the first row the core
evaluates, as for any invalid pattern; but a constant pattern of `~`
its planner compiles while it estimates the rows the filter keeps (the
estimate of a pattern's prefix), so that one is raised while planning,
also over a table with no row, with Tessera on and off alike.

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
not capture, as the core compiles a filter's pattern.
`Regex::with_options` reads a pattern either way, and also without
regard to case, by `Cases`, rows of a character, its lower case and
its upper case that its caller gives: it folds the pattern by them as
`allcases` and `range` fold it, and refuses a pattern with a character
the rows lack. It reads a pattern with classes by `Classes`, the ranges
of characters its caller gives for each of the nine classes of the
collation, builds the four fixed ones itself, and refuses a pattern
that names a class its caller does not give. Its call over a
batch gives each string the match and the groups the core gives, for
valid UTF-8 with no zero byte, and its replacement writes the strings
`regexp_replace` returns. It also gives the matches of one string one
after another from a start counted in characters, as `g` reads them,
the string with every match replaced, a piece at a time, and the first
match of each string of a batch from a start. Only compiling takes
memory: the automata within 4 MiB and their building within some 21
MiB, through Rust's allocator, in a tenth of a second at most. A call
over a batch takes a **scratch area** the caller gives, a bit for each
byte of the longest string, and a slot of some 530 bytes for each
string's answer, and nothing else. Every call over strings takes a
**budget** of the crate's **steps**, a byte a walk reads and the like,
which it lessens: it does at most its budget and one **unit** of work,
and says which strings it did not finish. A string whose matches pass
the string's own budget of work is **given up**: the crate gives no
answer for it, and its caller leaves it to the core. The crate takes
the anchors anywhere, and, by the class `alnum` its caller gives, whole
or over ASCII alone (`Classes::with_ascii`), the bounds of a word,
which it reads on bytes: for a pattern whose bounds read an `alnum` that
holds or may hold characters past ASCII, it gives up a string with a
byte past ASCII where its search would walk it, and its first match
says so, as `Captures::matched` gives `CallError::GaveUp` there.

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

The forms of `regexp_replace` with flags, a start and a count take four
to six arguments, and Tessera's compiler of expressions took three at
most, so an expression with such a call went whole to the core's
interpreter. The flag `g` is the common one: a run of spaces collapsed,
a tag removed, the characters past ASCII removed. Over the family
`regexp`, every run of what is not a small letter replaced in a URL
took some 12 900 cycles a row for the whole query, and the second run
of digits some 2 400: the core searches again from the end of each
match, building its automata's states anew.

Matching without regard to case stayed the core's, a row at a time:
`~*` and `!~*` were not registered, so a filter by them ran through the
core's interpreter inside Tessera's filter node; `regexp_like` and
`regexp_match` with flags were not registered either; and the step of
`regexp_replace` left every row of a call with `i` to the core's
function. Over the same family, with each case under the collation
`"C"`, the filter of a word of the path by `~*` took some 1 570 cycles
a row for the whole query, query 29's pattern by `regexp_like` with `i`
some 2 840, `regexp_match`'s piece with `i` some 13 600, and every run
of what is not a letter replaced with `gi` some 13 000. The core folds
a pattern by the call's collation, so the crate could not fold it
alone.

Patterns with classes stayed the core's too: the crate refused every
class, so the step left every row of `\d+`, `\s+` or `[[:alpha:]]` to
the core's function. These are the forms of everyday queries, as
`regexp_replace(s, '\s+', ' ', 'g')` and `substring(s FROM '\d+')`.
Over the family `regexp`, a filter by `x ~ '\d{3}'` over its short
strings took 782.7 cycles a row, all of them the core's, where
`x !~ '[0-9]{3}'`, which reads the same characters under `C`, took
205.8 with the crate; and `\d+` replaced by `#` some 1 100 cycles a
row, where `[0-9]+` took 0.445 of that. The core builds a class from
the call's collation, so the crate could not take a class alone either.

Patterns with constraints stayed the core's as well: the crate took
`^` only as the first character of a pattern with no `|` outside a
group and `$` only as its last, and refused every bound of a word. So
the trim `regexp_replace(s, '^\s+|\s+$', '', 'g')` and a word found by
`s ~ '\yword\y'`, the forms of everyday queries, were the core's a row
at a time. Over the family `regexp`, the trim of short padded strings
took some 1 943 cycles a row for the whole case, the filter by
`\yphoto\y` over URLs some 1 184, and query 29's key written with `\A`
and `\Z` some 10 809, where the same key with `^` and `$` took 396 with
the crate.

And a call of the crate over a word could not be stopped. Its walks
have no place to check for a cancel, and a value of up to 256 MB with a
pattern of 32 groups held one call some 50 s for its first match.
Every match costs more: the walks of a string's matches can overlap,
so that work grew as the square of the string, and the worst patterns
of bounded work still came to some 4 minutes. A cancel should take
effect within seconds.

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
- **Every match of a string within a bound of work**, a constant of the
  pattern and of the replacement times the string's length. The cost:
  two budgets for each string in the crate, and a string past either
  given up to the core's function.
- **A cancel within about a second**, whatever the pattern and the
  string. The cost: a setting of the work of a call, a word of 64 rows
  in several calls where a call's budget runs out, a check for
  interrupts between the calls and before each row's result, and a few
  per cent of the cycles of the first match, the filters and the
  matches, the price of the budget's checks and charges.
- **The forms in fewer cycles than the core's function.** The cost:
  every match searched twice, once to size the results and once to
  write them, since the room for the matches of a word would grow with
  its bytes.
- **Matching without regard to case under every deterministic
  collation**, by the core's own mapping of case. The cost: a table of
  the cases of the pattern's characters built at each compiling, a
  copy of PostgreSQL 18's strategies for the release that does not
  export the mapping, ICU left to the core there, and a word of flags
  and a description of a collation in two entry points.
- **Classes of characters under every deterministic collation**, by
  the core's own test of one character. The cost: a probe of every
  Unicode scalar value for each class a pattern names, at each
  compiling of its entry; a copy of PostgreSQL 18's strategies, ICU
  left to the core there; and a table of classes in the description of
  a collation.
- **Constraints under every deterministic collation.** The cost: the
  crate reads a bound of a word on bytes, so under a collation whose
  `alnum` may hold characters past ASCII the step gives the core's
  function the rows the crate gives up, after a check of their bytes
  and a call of the crate; a mask of the rows given up in every call of
  the first match, whose answers kept are packed; and a class `alnum`
  over ASCII alone for a bound, one turn of the probe, with a bit of
  the word of flags.
- **A compiling within the stack the core keeps.** The crate's
  compiling recurses on the backend's stack, below the executor's last
  check of its depth. The cost: the core's check before each compiling,
  and the crate's documented bound of the stack relied on below it.
- **The everyday forms with flags**, `regexp_like(s, p, 'i')` and
  `(regexp_match(s, p, 'i'))[n]`. The cost: a filter of the compiler of
  expressions that takes a predicate of a column and scalars after it,
  and the promise of a flag of the C API widened to five arguments.

## The whole

```
 a batch of the input
   │  the column: bytes form or Datum values; the pattern, the
   │  replacement, the subscript, the flags, the start and N:
   │  scalars, evaluated for each batch
   ▼
 the step of a filter, a match or a replacement (kernels/regexp.c)
   │
   ├─ the flags read: g of regexp_replace, i and c, the
   │   last of i and c deciding; ~* and !~* are i
   ├─ server not in UTF-8, no collation,  ─┐
   │   another letter of the flags, g of   │
   │   regexp_like or regexp_match, a      │
   │   start below 1, an N below 0         │
   ├─ the cache: (collation, use, case, pattern, replacement)
   │     missing: a new entry ─────────────┤
   │     on PostgreSQL 18 under ICU,       │
   │       without regard to case ─────────┤
   │     fewer rows by the core than       │
   │       the setting says ───────────────┤
   │     the crate refused it, or a        │
   │       case is not of Unicode ─────────┼─► the core's function
   │                                       │   of the call, a row at
   │     the setting's rows reached: ──────┘   a time, in a scratch
   │       the stack checked                   context reset after
   │       without regard to case, the table   each row of a value,
   │         of cases of the collation         after a word's rows of
   │       a filter: tess_regex_compile_filter a predicate; a turn of
   │       else: tess_regex_compile            "regexp core row"
   │       with the flags and the table;       before each row
   │       a pattern that names a class of the       ▲
   │         collation, refused so: the ranges       │
   │         of each class it names, by the          │
   │         core's test of every character, a       │
   │         turn of "regexp class" every 65 536,    │
   │         then a second try with them; the        │
   │         tables freed after compiling            │
   │       a bound of a word outside the C           │
   │         character type: alnum over ASCII        │
   │         alone, one turn, and the bit            │
   │         TESS_REGEX_CLASSES_ASCII                │
   ├─ the budget of a call, the setting              │
   │   tessera.regexp_call_budget                    │
   ├─ for each word of 64 rows of the mask,          │
   │   a scratch area, and a turn of "regexp word"   │
   │   before each call of the crate:                │
   │     a filter: tess_text_regexp_filter           │
   │     a match:  tess_text_regexp_match            │
   │     a replacement: tess_text_regexp_find and    │
   │       tess_text_regexp_write, or, for another   │
   │       start or N, tess_text_regexp_find_from    │
   │       and tess_text_regexp_write_from           │
   │     the rows a call did not finish: a new       │
   │       call from the first of them; a row a      │
   │       whole budget does not finish alone, and   │
   │       a string given up ────────────────────────┘
   ├─ a turn of "regexp results" before each row's result: C makes
   │   a text value, the array of text, or the text of piece n
   ├─ compressed or external values: a turn of "regexp unpack",
   │   unpacked, then a column of one row
   └─ builds with assertions: each row against the core's function
```

The pattern and the replacement are scalars, so a step finds its entry
in the cache at each batch, by the collation, the use, whether case
matters and the bytes of both, as the core finds its compiled pattern
at each row. The entry's
**use** says which way its pattern is compiled and which calls it
serves: a filter; a match, for `regexp_match`, its subscript and
`substring`; or a replacement, for every form of `regexp_replace`. A
batch then costs the lookup and one call of Rust a word for a filter or
a match, two for a replacement, and more only where a call's budget
runs out within a word.

## The functions registered

Registered as values, strict, read in the bytes form, under a
deterministic collation (`TESS_FUNCTION_DETERMINISTIC_COLLATION`), a
column first and the other arguments scalars:

- `regexp_replace(text, text, text)`, OID 2284, a value of `text`;
- its forms, values of `text`: `regexp_replace(text, text, text,
  text)`, OID 2285; `regexp_replace(text, text, text, int4)`, OID 6253;
  `regexp_replace(text, text, text, int4, int4)`, OID 6252; and
  `regexp_replace(text, text, text, int4, int4, text)`, OID 6251 (see
  "The forms of regexp_replace");
- `regexp_match(text, text)`, OID 3396, and `regexp_match(text, text,
  text)`, OID 3397, values of `text[]`, with the flag
  `TESS_FUNCTION_SUBSCRIPT`: their subscript by a constant is a value
  of `text` (see "A subscript of the array, with no array made");
- `substring(text, text)`, OID 2073, a value of `text`.

Registered as predicates on the same terms:

- `~` of `text`, `textregexeq`, OID 1254, and `!~`, `textregexne`,
  OID 1256;
- `~` and `!~` of `char(n)`, `bpcharregexeq`, OID 1658, and
  `bpcharregexne`, OID 1659: the string with its trailing spaces, as
  the core reads it and as LIKE of `char(n)` is taken; `varchar` comes
  through its binary cast to `text`;
- `~*` and `!~*` of `text`, OIDs 1238 and 1239, and of `char(n)`, OIDs
  1656 and 1657, calls without regard to case;
- `regexp_like(text, text)`, OID 6263, and `regexp_like(text, text,
  text)`, OID 6264.

A pattern or a replacement that is a column leaves the expression to
the core, as for LIKE, and so do flags, a start or a count that is a
column: the compiler takes one column a call. A collation that is not
deterministic leaves it to the core too, which raises its error at the
first row.

With regard to case, the crate's answers for a pattern that names no
class of the collation do not depend on the collation, as long as it is
deterministic: its ranges are of ASCII letters of one case or of
digits, which a regular expression compares by their codes under every
collation, and the four fixed classes are the same under all. Without
regard to case they depend on it through the cases the step gives the
crate (see "The cases of a collation"), and with a class of the
collation through the characters of the class (see "The classes of a
collation"). The cache's key holds the collation for all: so that the
core's compiling, below, has been done under it, and so that an
entry's cases and classes are its collation's.

Refused, each left to the core's function:

- **`TESS_FUNCTION_COLLATION_INSENSITIVE`**, which the functions of the
  pieces of strings take. It would give a batch step to a collation
  that is not deterministic, where the core raises an error.
- **`~` and `~*` of `name`**, `nameregexeq` and `nameicregexeq`: `name`
  is the type of the catalogs, a value of fixed length, not a string
  the text kernels read.
- **A filter as a value**, `SELECT s ~ p`: Tessera's predicates are
  filters, as LIKE is.
- **`~*` and `!~*` alone, the functions with flags left to the core.**
  The same compiled value serves them, and `regexp_like(s, p, 'i')` and
  `(regexp_match(s, p, 'i'))[1]` are the everyday forms that `~*` does
  not write.

`ILIKE` is a pattern of LIKE, not a regular expression, and is not
this part's.

## The flags of a call

The step reads the bytes of the flags, a scalar, for each batch, before
it looks up its entry: `g`, for `regexp_replace` alone, asks for every
match; `i` makes case not matter and `c` makes it matter, the last of
the two deciding; any number of each, in any order, as the core's
`parse_re_flags` reads them. One function reads them for the three
functions. Any other byte leaves the call's rows to the core's
function, with no entry of the cache, which raises the core's error
where it has one: a letter outside the core's list, flags that begin
with a digit for OID 2285, and `g` for `regexp_like` and
`regexp_match`. A letter the core takes but the step does not, as `x`,
`n`, `s` or `t`, is the core's too. `~*` and `!~*` are calls whose case
does not matter. A `NULL` scalar is folded by the consumer, as the
functions are strict.

Empty flags, and flags whose last of `i` and `c` is `c`, compile as the
call without flags: `regexp_like(s, p, 'c')` shares the entry of
`regexp_like(s, p)` and `s ~ p`, and `regexp_match(s, p, '')` that of
`regexp_match(s, p)` and `substring(s FROM p)`, as the core compiles
them alike. A call whose last such letter is `i` shares the entry of
the same use without regard to case: `regexp_like(s, p, 'i')` that of
`s ~* p`.

Refused:

- **A list of whole flags**, as `""`, `g`, `i`, `gi` and `ig`. It
  leaves `c` after `i` and the letters written twice to the core for no
  rule, where a loop over the letters is as short.
- **The core's `parse_re_flags` copied in full.** The letters the crate
  does not follow, as `n` and `x`, would still go to the core; `s` and
  `t`, which change nothing, few queries write.
- **The flags decided by the planner where they are a constant.** The
  flags of a parameter of a generic plan are known only when a batch
  comes, so the step reads them for each batch, as it reads the
  pattern: they may be `c` at one execution and `n` at the next.

## A predicate of a column and scalars

The filter of the compiler of expressions, `runtime/expr.c`, took a
predicate of exactly two arguments, a value and a scalar or an operand,
so `regexp_like(text, text, text)` registered as a predicate would
have stayed in the filter node's row filter. It now takes a predicate
of one value and scalars after it, up to the six arguments of any call,
with no operand and no column after a scalar; a predicate of two
arguments keeps every rule it had, the operand of a predicate of any
shape and the commutator. The rest of the filter's path already took a
step of any count of arguments, and the evaluation of `ANY` and `ALL`
over an array, and of the choices, calls operators of two arguments
and does not change. The compiler names no function of regular
expressions: any predicate of a column and scalars can take the rule.

Refused: **`regexp_like` with flags left to the core**, and
**`regexp_match` with flags taken alone**: `regexp_like(s, p, 'i')`,
which many queries write in place of `~*`, would stay a row at a time.

## The forms of regexp_replace

The step turns each call into the crate's **start**, the characters
before the first search, and `n`, the match to replace, 0 for every
one:

- OID 2284, without flags: a start of 0 and `n` of 1, past the reading
  of the other forms' arguments, which it has not;
- OID 2285: a start of 0, and `n` of 0 where the flags hold `g`, else
  1;
- OID 6253: the start less one, and `n` of 1;
- OID 6252: the start less one, and `N`;
- OID 6251: the start less one, and `N`, where the flags are of the
  letters the step takes; `N` overrides `g`, as in the core.

It reads the flags (see "The flags of a call"), the start and `N`
from the call's scalars for each batch, before it looks up its entry.
Flags the step does not take, a start below 1 and an `N` below 0 leave
every row of the call to the core's function, with no entry of the
cache, as a call without a collation does. The core checks them before
it compiles the pattern, so it raises its errors at the first row it
evaluates, and none without a row. A `NULL` scalar is folded by the
consumer, as the forms are strict.

Then the step calls one of two pairs of entry points, a find and its
write:

- A start of 0 and `n` of 1 is the form without flags. The step calls
  the find of the first match, whose call over a word keeps the check
  of a literal every match holds over a batch of strings (design of
  pg-regex).
- Any other start or `n` calls the find from a start:
  - `n` of 1, the first match from the start, is found for a batch of
    strings at once, by `Regex::find_batch_from`, as the first match
    from the first character is;
  - `n` of 2 or more is found a string at a time, by `Regex::matches`
    and `Matches::next_match`, `n` times;
  - `n` of 0, every match, is sized a string at a time by
    `Replacement::replace_every`, and its write runs it again over the
    same strings, copying each piece.

For `n` of 1 or more the find keeps each answer in the compiled value's
room of 64 answers, as the find of the first match does, and the write
replaces that one match, the text before it and after it kept. That is
the core's rule for `N`.

The forms share the cache's use "a replacement", and so its entries,
their first rows and their compiled values, with
`regexp_replace(text, text, text)`, case apart. The core compiles the
pattern of each of them as an advanced regular expression for empty
flags, for `g` and for `c`, as neither sets a flag of compiling, and
drops the groups by the same rule of the replacement; `i` adds
`REG_ICASE`, which the key's case follows. The start and `N` are
arguments of the search, not of compiling.

The compiler of expressions, `runtime/expr.c`, takes calls of one to
six arguments, the most of these forms: each step of a chain keeps a
slot a scalar argument, and each evaluation a slot an argument on its
stack. So the frame of `expr_column` takes 912 bytes in a build for
PostgreSQL 19, where three arguments took 816. The rows of the core
take six arguments too (see "The core's function where the crate does
not apply").

Refused:

- **A use of the cache for each form, or for `g`, and the start and `N`
  in the key.** The same compiled value would count twice in the
  cache's bound, and its first rows go twice to the core, for calls the
  core compiles alike.
- **One search for every match, with room for the matches.** A string
  has up to a match a byte and one, and an answer takes some 530 bytes,
  or 16 for the bounds of a match alone: room that grows with the
  bytes, and needs a bound and a way past it. The second search costs
  what the first does, and the count shows the forms well below the
  core's cycles with it.
- **A buffer sized by a bound of the results, written in one pass.**
  The bound, the string's length and one times the replacement's text,
  and its references to groups times the length, passes a gigabyte on
  long strings whose results do not.
- **The core's limit of arguments, `FUNC_MAX_ARGS`, in the compiler**:
  slots on the stack of every evaluation for no function that takes
  them. **Seven, for `regexp_instr`**: no registered function takes
  seven yet. **A list of arguments allocated for a call**: an
  allocation at each evaluation.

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
collation, the use of the pattern, whether case matters, and copies of
the pattern's and the replacement's bytes, the replacement empty but for
`regexp_replace`.
The entry holds the count of rows the core's function has computed of
it, and the compiled value, or a mark that the crate refused the
pattern. A step looks its pattern up at each call. A pattern or a
replacement longer than 4 000 bytes gets no entry, and the core's
function computes its rows: the crate refuses a pattern past 1 000
characters anyway. A pattern not there gets a new entry.

The uses are three, by the flags with which the core compiles the
pattern:

- **a filter**: `~`, `!~`, `~*`, `!~*` and `regexp_like`, compiled by
  the core without the groups, by the crate without them too;
- **a match**: `regexp_match`, its subscript and `substring`, compiled
  by the core with the groups, by the crate with them; they share an
  entry, as the core compiles them alike;
- **a replacement**: every form of `regexp_replace` the step takes,
  with its replacement, compiled by the crate with the groups.

Each use is compiled with regard to case, by `Regex::new` and
`Regex::new_without_groups`, or without it, by `Regex::with_options`
and the entry's table of cases; a pattern that names a class of the
collation by `Regex::with_options` and the characters of its classes
too (see "The classes of a collation").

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

The case is in the key for the same reason. The core compiles a
pattern without regard to case with `REG_ICASE`, so its "too complex"
and its errors may differ, and the crate compiles it another way. The
case is a field of the key beside the use, hashed and compared with
it, and the uses stay three. The collation is in the key already, so
an entry's table of cases and its classes are its collation's: they
are built when the entry is compiled, not kept. The key needs no field
for the classes: the classes a pattern reads are its pattern's and its
collation's.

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
- **Three more uses**, a filter, a match and a replacement without
  regard to case: six values where two fields say the same.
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
query 29. A pattern with classes of Unicode compiles dearer: the piece
`^(\w+)://(?:www\.)?[^/]+/(\w+)` under `pg_c_utf8` took some 100
million cycles to compile and 28 million to probe `alnum` first, where
its first 1 024 rows cost the core's function some 9.6 million. The
suites set the setting to 1, so that the crate computes a pattern's
rows from its second call.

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
  keeps the first as it is. The word of flags both take now holds the
  case, which both readings need; the reading without groups keeps its
  entry point, which takes no replacement.
- **A pattern rewritten by Tessera**, `(` made `(?:` before
  `Regex::new`: a second parser of the syntax, outside the crate whose
  corpus checks it, and a `\(` or a `[(]` it would have to know.

## The cases of a collation

The crate follows every deterministic collation without regard to
case: the step gives it the core's mapping of one character under the
call's collation, and the crate folds the pattern by it as `allcases`
and `range` do. So no collation is left to the core for its cases, but
on PostgreSQL 18 under ICU (see "PostgreSQL 18" below).

**What the crate needs.** The core folds the pattern's characters, not
the string's, and only by the lower and the upper case of one
character. So the crate needs, for each character it folds, its two
cases: the characters of the pattern, and the characters of each range
it takes. The crate's ranges are of ASCII letters of one case or of
digits, so the cases of every character of the pattern and of all of
ASCII cover every character the crate folds.

**The table.** When an entry without regard to case is compiled, once,
the step builds a **table of cases**: the pattern's code points, read
from its UTF-8, and the 128 ASCII characters, sorted, with no repeat,
each with its lower and its upper case by the collation's mapping. A
pattern of at most 4 000 bytes, the longest the cache keeps, gives at
most 4 128 rows of 12 bytes, some 50 KB, and under 2 KB for most
patterns, the 128 ASCII rows among them; a row costs two calls of the
mapping. The builder checks each case it gets: one that is not a
character of Unicode, a surrogate or a value past U+10FFFF, which a
library of the system could give though none known does, marks the entry
left to the core's function, which answers by its own sets, as for a
refused pattern. The table lives in the call's memory for the compiling
alone: the crate's parser folds the pattern into its parsed form and
keeps nothing of the table, so the compiled value is what it would be
with regard to case, and the table is freed once the pattern is
compiled. One function of `kernels/regexp.c` builds it,
`regex_cases`; it and the builder of the classes, `regex_classes`, are
the only code of the part that reaches a collation's rules of
characters.

**The mapping**, on PostgreSQL 19 and later:
`pg_newlocale_from_collation` of the entry's collation, then
`pg_towlower` and `pg_towupper`, the functions `allcases` and `range`
call, for every provider. A collation
of the C character type gives the rules of `C`, the builtin provider
and ICU give Unicode's simple mappings, and libc gives its locale's.
It is exact by construction: the same function the core's engine calls.
A release that changes these functions, or the fields of 18's
`pg_locale_t` the copy below reads, shows as a failure of the build or
of the suites' comparison with the core: CI runs 18 and 19 at pinned
revisions, and master each night.

**The crate's side.** The crate takes the rows as a type of its own,
`Cases`, a view of the caller's rows of a character, its lower case and
its upper case, checked ascending by the character when it is made, in
its `Options`, and reads it only while it compiles. A character it must
fold that the rows lack refuses the pattern, so that the step leaves it
to the core. `tessera-capi` turns the C table into such rows, checking
each value (see "The calls of a word"). A type, not a function of the
caller, so that no code of the caller runs inside the crate's
compiling: the crate promises that no call panics, whatever its input,
and a function of the caller could panic there.

**What the classes share with the cases.** The classes of a collation
(see "The classes of a collation") take the same three pieces: the
builder of a collation's facts in `kernels/regexp.c`, with its split by
release; the C API's description of a collation's facts,
`TessRegexCollation`, a struct with its size first, whose later fields
hold the classes, with no new parameter; and the crate's `Options`,
which carries `Classes` beside `Cases`, both borrowed while compiling.
A range beyond ASCII would widen the table of cases to each character
of the range, which `range` folds one by one.

Refused:

- **A callback across the C boundary**, the crate calling Tessera's C,
  which calls `pg_towlower`, while it compiles. The entry points
  promise not to call PostgreSQL, an error raised there would jump
  across the frames of Rust, which is undefined, and PostgreSQL 18 has
  no such function to call.
- **A table of a collation kept for the process**, every character's
  cases or those met so far: memory outside the cache's bound, or a
  second kind of entry, against the contract's rule "Kept memory within
  a bound", and 1.1 million rows for a whole table, where a table a
  compiling costs a few microseconds.
- **The cases the crate takes from Unicode's tables**, as
  `regex-syntax`'s `case_fold_simple`: not the collation's under libc,
  a Turkish locale among them, and the workspace builds `regex-syntax`
  without its tables.
- **The C character type alone, or patterns of ASCII alone under a
  collation that maps ASCII as `C`.** Each would serve many queries,
  but not a pattern with a letter beyond ASCII, as `é`, nor a
  collation that maps ASCII otherwise, as a Turkish one maps `i`: short
  of every deterministic collation.
- **A pattern folded by Tessera**, each letter written as a bracket
  expression of its cases before `Regex::new`: a second parser of the
  syntax outside the crate whose corpus checks it.

### PostgreSQL 18

PostgreSQL 18 does not export the mapping of one character. Its engine
chooses a strategy when it sets its collation (`pg_set_regex_collation`)
and maps a character by it (`pg_wc_tolower`, `pg_wc_toupper`):

- the C character type, `ctype_is_c`: `pg_ascii_tolower` and
  `pg_ascii_toupper` up to 127;
- the builtin provider: `unicode_lowercase_simple` and
  `unicode_uppercase_simple`, which 18 exports from
  `common/unicode_case.h`;
- libc in UTF-8: the rules of `C` up to 127 for the default collation
  (`is_default`), else `towlower_l` and `towupper_l` of the locale's
  `info.lt`, both in `pg_locale_t`;
- ICU: `u_tolower` and `u_toupper` of ICU's library, which the backend
  links but an extension reaches only by linking ICU itself.

So on 18 the step builds the same table for the C character type, the
builtin provider and libc by a copy of those few lines over 18's
exports and the fields of its `pg_locale_t`, chosen by `ctype_is_c`,
`provider` and `is_default` as the engine chooses. ICU stays the
core's on 18: its mapping needs ICU linked into the kernels' module,
which the rule "No collation library of Tessera's own" of string-bytes'
contract forbids, so that every comparison under a collation is made
by the one library the server loaded. An entry without regard to case
under ICU is marked left to the core when it is made. The copy is a
second writing of the core's choice, for one release; the kernels'
test module checks its table against the core's own matches, and the
check of builds with assertions on 18 compares every row the crate
computes there with the core's function.

Refused: **the C character type alone on 18**, which leaves the
builtin provider and libc to the core too; and **ICU linked into the
kernels' module**, as above.

## The classes of a collation

The crate takes a pattern with a class of the collation under every
deterministic collation: the step builds the characters of each class
the pattern names, by the core's own test of one character under the
entry's collation, and gives them to the crate with the pattern. No
collation is left to the core for its classes, but on PostgreSQL 18
under ICU (see "The classes on PostgreSQL 18" below).

**Which characters.** Every Unicode scalar value from U+0001 to
U+10FFFF but the surrogates: a string of a `text` holds any of them,
and the core's class holds exactly those its test accepts. Under the C
character type, U+0001 to U+007F alone, as the core's own probe stops
there and its test accepts nothing past it. U+0000 is no character of
a `text`, and is not asked.

**Their shape.** A class is the runs of consecutive characters the
test accepts, as ranges, ascending: one pass over the code points,
which closes a range where the test says no or the surrogates come.
Real classes hold under a thousand ranges: `alnum` held 705 to 807
under the builtin provider, ICU and a collation of libc for English,
and the nine together 4 353 to 4 707. The builder stops a class past
4 096 ranges and does not give it, so that the crate refuses a pattern
that names it: a test of an unusual library gives no unbounded table,
and the description's count has a fixed most, nine times 4 096, 36 864
rows of 12 bytes, some 430 KB.

**Which classes.** Only those the pattern names, as the entry reads
them. The builder scans the pattern's bytes for `\d` or `\D` (`digit`),
`\s` or `\S` (`space`) and `\w` or `\W` (`alnum`), each counted only
after an odd run of backslashes, so that the escaped `\\d` asks for
nothing; and for `[:name:]` of the nine names and of `word` (`alnum`),
where `upper` and `lower` ask for themselves with regard to case and
for `alpha` without it, as the entry's case says. The scan does not
parse brackets, so `[:alpha:]` written outside a bracket expression, a
bracket expression of the characters `:`, `a`, `l`, `p` and `h`, asks
for `alpha` too. It can miss no class the pattern names, as each is
written out in its bytes; were it ever to miss one, the crate would
refuse the pattern, so a fault of the scan costs speed, never an
answer.

**A probe only where a class can be used.** Where the scan finds a
class, the entry is compiled in two tries. First with no class given:
a pattern taken so names no class of the collation, as `[:alpha:]`
outside a bracket expression or an escaped `\\d`, and that value is the
entry's; a pattern that names one is refused at once by the parser, in
about a thousand cycles. Then, where the step can give classes, comes
the **probe** of the classes the scan found, and the second try with
them, whose outcome is the entry's. On PostgreSQL 18 under ICU the
first try is the only one. A pattern refused for another form, as
`(\w)\1` or `\d+?`, still pays its probe once in each process.

**The entry while it compiles.** The probe runs with the entry still
without a value, its classes in the call's memory. A cancel at a turn
of its loop, or an error of the locale's lookup, leaves the entry so,
its counts unchanged and nothing kept outside the memory contexts, and
the next call compiles it again. The step checks for interrupts once
more after the probe, before the second try, so that a cancel marked
at the probe's last turn takes effect before the entry keeps a value.
Only the last try's outcome is stored and counted, as compiled or
refused; its value is compiled first and stored after, with no call
between that can fail, as for any entry.

**The test**, on PostgreSQL 19 and later: `pg_iswalnum`,
`pg_iswalpha`, `pg_iswdigit`, `pg_iswgraph`, `pg_iswlower`,
`pg_iswprint`, `pg_iswpunct`, `pg_iswspace` and `pg_iswupper` of the
entry's `pg_locale_t`, the functions the core's engine calls, for every
provider, so the classes are exact by construction. The kernels' test
module still checks every character of each of the nine classes the
builder makes against the core's **whole class**: one call of the
core's `regexp_replace` with `g`, under the collation, over a string of
every scalar value but U+0000 and the surrogates, by `[^[:name:]]+`
replaced by nothing, keeps the characters of the class as the core's
engine tests them, its test at match time among them. So a mix-up of
classes or of the bounds of a range, however short, fails it.

**Its cost.** One call of the test a code point, 1 112 063 calls for a
class outside the C character type, 127 under it. Counted, the probe of
`alnum` took 6.6 to 7.7 ms under `pg_c_utf8`, 12.6 to 13.3 under
`pg_unicode_fast`, 2.3 to 3.1 under `und-x-icu` and 18.0 to 18.7 under
a collation of libc for English, and of the nine 68.2 to 69.4, 76.5 to
84.5, 24.5 to 30.5 and 158.9 to 161.3 ms; under `C` a few
microseconds. The builtin provider's test is a search of Unicode's
ranges, ICU's a lookup in a table. The loop turns the loop "regexp
class" every 65 536 code points, so a cancel waits for one block, as
the rule "A turn at every turn" of bounded-calls asks of a loop that
can run past its threshold.

**Kept while an entry compiles.** The classes live in the call's
memory while the entry compiles, and are freed once it is compiled, as
the table of cases is. The compiled value keeps the ranges of the
classes its pattern names, as its meaning, joined with its other
members, and nothing of the table, so the cache's bound and its rule
are as they were. Each entry with a class pays the probe of each class
it names once in each process that compiles it: a backend, and each
worker of a parallel query, whose cache starts empty. In the first
execution of a query in a new session, the family's
`regexp_class_word_utf8`, the probe of `alnum` took 28.2 million
cycles, 0.23 of the 124.5 million the pattern's compiling, the core's
first rows and the warming of the executor took, past the tenth of them
set beforehand as the mark at which classes kept for the collation
would be weighed; no probe of one class took 20 ms, the other mark.
Chosen: the classes built for an entry while it compiles. Classes kept
for the collation, as entries of a second kind of the one cache, keyed
by the collation and the class and counted in its bound, would pay a
probe once a collation in each process; they change the words of the
contract's rule "Kept memory within a bound", which name the compiled
patterns alone, and touch the cache, whose entry being compiled must
then stay while its classes are inserted and used. They are not built.

The core keeps its own probe for the process too, but of 2 048
characters, those up to U+07FF, testing the others at match time. The
crate cannot test at match time, so the step's probe is of every
character.

Refused:

- **A callback across the C boundary**, the crate asking Tessera's C
  for each character while it compiles: an error raised there would
  jump across Rust's frames, the entry points promise not to call
  PostgreSQL, and a million calls cost as much as the probe.
- **The crate's own tables of Unicode**, `regex-syntax`'s classes: not
  the collation's under libc, and other than each provider's
  definition, as the builtin provider's POSIX `digit` or ICU's `alpha`
  without the letter numbers; the workspace builds `regex-syntax`
  without them.
- **The probe up to U+07FF alone**, as the core caches it: the core
  tests the characters above at match time, which the crate cannot.
- **A class as a bitmap of every code point**, 139 KB a class: the
  crate reads ranges, and the probe finds them in the same pass.
- **The nine classes always**, without the scan: up to nine probes for
  a pattern that names one.
- **A scan that tracks bracket expressions**, so that `[:alpha:]`
  outside one asks for nothing: a second lexer of the syntax outside
  the crate, which the first try with no class makes needless.
- **A try with the classes given empty**, to tell a pattern refused for
  another form before the probe: a class given empty changes the
  pattern's automata, as `\D*0\D{20}` becomes `.*0.{20}`, whose automata
  pass the crate's bounds where the real digits keep them small, and
  the C API does not tell a refusal of a form from one of a limit.
- **The crate saying why it refused**, or which classes a pattern
  needs, so that a pattern refused for another form pays no probe: an
  item of the crate's API for a caller's use, to spare one probe a
  process.
- **The classes kept for the collation from the first**: a rule
  changed and the cache touched before a count told whether the probe
  matters.
- **A mark of an entry whose classes Tessera does not give**, as an
  entry without regard to case on 18 under ICU is marked: the crate's
  refusal of a class not given says the same, with no new path.

### The classes on PostgreSQL 18

PostgreSQL 18 exports no test of one character's class. Its engine
chooses a strategy when it sets its collation
(`pg_set_regex_collation`) and tests by it (`pg_wc_isdigit` and its
siblings):

- the C character type: the static table `pg_char_properties`, ASCII
  alone;
- the builtin provider: `pg_u_isdigit`, `pg_u_isalpha` and their
  siblings, which 18 exports from `common/unicode_category.h`, POSIX's
  form where `casemap_full` of its `pg_locale_t` is not set;
- libc in UTF-8: `iswdigit_l` and its siblings over the locale; where
  `wchar_t` is narrower than 4 bytes, a character past U+FFFF falls
  through to the one-byte functions, which take only a character up to
  255, so it is in no class;
- ICU: `u_isdigit` and its siblings, which need ICU linked.

So on 18 the step copies these strategies, as it does for the cases:
for the C character type the table's nine classes written as ranges of
ASCII, for the builtin provider and libc the same functions over 18's
exports and its `pg_locale_t`, chosen by `ctype_is_c` and `provider` as
the engine chooses; the copy says no for a character past U+FFFF where
`wchar_t` is narrower, rather than cast it, which would read U+10041 as
`A`. It gives no class under ICU, whose test needs ICU linked into the
kernels' module, which the rule "No collation library of Tessera's own"
of string-bytes' contract forbids: the crate refuses a pattern that
names a class of the collation there, and the core computes its rows.
The copy is checked on 18 by the kernels' test of the classes against
the core's whole class and by the check of builds with assertions.

Refused: **the C character type alone on 18**, which leaves the
builtin provider and libc to the core too; and **ICU linked into the
kernels' module**, as above.

### The class of words of a bound

A bound of a word reads `alnum`, but the crate reads a bound on bytes,
by the class's characters of ASCII alone, and gives up a string with a
byte past ASCII where the class may hold more (see "The strings given
up past ASCII"). So, outside the C character type, a bound needs only
the characters of `alnum` among ASCII's, and the knowledge that the
class may hold more: no probe of every character of Unicode.

The scan names, for a bound, the escapes `y`, `Y`, `m` and `M` after an
odd run of backslashes and the names `<` and `>` of `[[:<:]]` and
`[[:>:]]`: `alnum` over ASCII alone. The builder makes a class so named
over U+0001 to U+007F alone, one turn of the loop "regexp class", as it
does for every class under the C character type, and the compiling
sets the bit `TESS_REGEX_CLASSES_ASCII` beside the class it built.
Under the C character type `alnum` stops at U+007F anyway, so it is
given whole there, without the bit, and the crate gives no string up.
Where the pattern names `\w`, `\W`, `[:alnum:]` or `[:word:]` beside a
bound, `alnum` is probed whole for them, and the bound reads its
characters of ASCII; the crate then gives up the strings with a byte
past ASCII, as the class holds characters past it. The other classes a
pattern names are probed as before. The crate's test of `alnum`, not
the scan, decides which bounds are taken: were the scan to miss a `\w`
beside a bound, the crate would refuse `\w` over a class given over
ASCII alone, so a fault of the scan costs speed, never an answer. On
PostgreSQL 18 under ICU the step gives no class, so the crate refuses a
pattern with a bound there, and the core computes its rows.

Refused:

- **The full probe of `alnum` for a bound** outside the C character
  type: some 2 to 19 ms once an entry in a backend, for characters the
  crate reads on bytes anyway.
- **A class of every character past ASCII added to ASCII's `alnum`**,
  given whole, where the pattern reads `alnum` by its bounds alone: the
  crate would give up the same strings, but get a class that is not
  the collation's, which it cannot tell from one, so a `\w` the scan
  missed would read the class wrong with no check to see it.
- **A flag of the crate's `Options`, "words past ASCII"**, beside an
  `alnum` over ASCII given as a whole class: the same unseen fault.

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

Nine entry points of `tessera-capi`, declared in `tessera/text.h`,
whose rules `docs/kernels.md` states; the spec draws the layout of a
match's bounds:

```c
typedef struct TessRegex TessRegex;

/*
 * The bits of a pattern compiled without regard to case, by classes,
 * and with alnum over ASCII alone.
 */
#define TESS_REGEX_CASE_INSENSITIVE 0x1
#define TESS_REGEX_CLASSES 0x2
#define TESS_REGEX_CLASSES_ASCII 0x4

/* The facts of a collation, borrowed while compiling. */
typedef struct TessRegexCollation
{
    Size struct_size;            /* the bytes the caller fills */
    const uint32 (*cases)[3];    /* a character, its lower, its upper */
    Size ncases;
    const uint32 (*classes)[3];  /* a class, a range's first and last */
    Size nclasses;
    uint32 given;                /* a bit for each class given */
} TessRegexCollation;

/* *regex is NULL, and *memory 0, when the crate refuses the pattern. */
extern TessStatusCode tess_regex_compile(const char *pattern,
                                         Size pattern_len,
                                         const char *replacement,
                                         Size replacement_len,
                                         uint32 flags,
                                         const TessRegexCollation *collation,
                                         TessRegex **regex,
                                         Size *memory,
                                         TessStatus *status);
/* The pattern compiled for a filter, without its groups. */
extern TessStatusCode tess_regex_compile_filter(const char *pattern,
                                                Size pattern_len,
                                                uint32 flags,
                                                const TessRegexCollation *collation,
                                                TessRegex **regex,
                                                Size *memory,
                                                TessStatus *status);
extern void tess_regex_free(TessRegex *regex);
/*
 * The rows of word `word` of the mask, at most 64, within `budget`
 * steps of the crate; the rows not finished go to `unfinished`, and
 * those given up to `given_up`.
 */
extern TessStatusCode tess_text_regexp_find(TessRegex *regex,
                                            const TessTextArg *column,
                                            const TessRowMask *rows,
                                            uint32 word,
                                            uint64 *scratch,
                                            Size scratch_words,
                                            Size budget,
                                            Size *length,
                                            TessRowMask *non_nulls,
                                            TessRowMask *rest,
                                            TessRowMask *unfinished,
                                            TessRowMask *given_up,
                                            TessStatus *status);
/* The rows the last find answered, given as `rows`. */
extern TessStatusCode tess_text_regexp_write(const TessRegex *regex,
                                             const TessTextArg *column,
                                             const TessRowMask *rows,
                                             uint32 word,
                                             Size budget,
                                             Size length,
                                             char *buffer,
                                             Size buffer_len,
                                             Size *ends,
                                             TessStatus *status);
/*
 * From the character `start` of each string, match `n`, or every
 * match for 0; the rows given up go to `given_up`.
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
/* The rows the last find from a start answered, with its arguments. */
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
extern TessStatusCode tess_text_regexp_filter(TessRegex *regex,
                                              const TessTextArg *column,
                                              bool negate,
                                              TessRowMask *rows,
                                              uint32 word,
                                              uint64 *scratch,
                                              Size scratch_words,
                                              Size budget,
                                              TessRowMask *rest,
                                              TessRowMask *unfinished,
                                              TessRowMask *given_up,
                                              TessStatus *status);
extern TessStatusCode tess_text_regexp_match(TessRegex *regex,
                                             const TessTextArg *column,
                                             const TessRowMask *rows,
                                             uint32 word,
                                             uint64 *scratch,
                                             Size scratch_words,
                                             Size budget,
                                             Size *bounds,
                                             Size bounds_len,
                                             uint32 *pieces,
                                             TessRowMask *matched,
                                             TessRowMask *rest,
                                             TessRowMask *unfinished,
                                             TessRowMask *given_up,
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

Both take a word of flags. Its first bit, `TESS_REGEX_CASE_INSENSITIVE`,
compiles the pattern without regard to case by the table of cases of a
`TessRegexCollation`: its size first, then a pointer to the rows and
their count, at most `TESS_REGEX_CASES_MAX`, 4 128, the most a pattern
the cache keeps can need. The spec draws the description and the
table, with the rules of the pointer, the count and the size. With the
bit, the description is required and its table read only while
compiling. A bit not defined, a description missing, not aligned or
shorter than its fields, a count past the most, a table missing or not
aligned for a count above 0, a value that is not a Unicode scalar value
and rows out of order fail the call with a status, in that order, and
the count is checked before any row is read, so the check stays within
the bound of a pattern; a later flag cannot be given to a library that
does not know it. `tessera-capi` copies the rows into the tuples the
crate's `Cases` takes, whose layout is Rust's own, and leaves their
order to `Cases::new`. Without the bit the description is not read.
The step passes the entry's case and the table it built; the values
compiled are `TessRegex` as before, and the calls over a word read them
as any other.

The second bit, `TESS_REGEX_CLASSES`, compiles the pattern by the
classes of the description, its fields after `ncases`: a pointer to a
table of rows of three `uint32`, a class, the first and the last
character of a range of it, as a row of cases is three; their count, at
most `TESS_REGEX_CLASS_ROWS_MAX`, 36 864, nine classes of 4 096 ranges;
and a word `given`, a bit a class given, so that a class given with no
range and a class not given read apart. A caller may allocate the
description to `TESS_REGEX_COLLATION_CLASSES_SIZE`, 44 bytes, its size
through `given`, though `sizeof` gives 48 with the padding. The spec
draws the fields, the codes of the classes and the table, with the
rules of each and the order of the checks. `tessera-capi` reads each
field through its own pointer, the size first, as it reads the cases,
so a description of 44 bytes is read within its bytes; it checks the
count before any row, so the check reads at most 36 864 rows, and a
row's class against the nine before it shifts a bit or indexes by it,
so that a class of 9, 32 or `UINT32_MAX` fails with a status and no
shift or index past the nine; and it turns each class given into its
ranges for `Classes::with`, which checks them ascending and apart.
Without the bit no field after `ncases` is read, and a pattern that
names a class of the collation is refused, as `Regex::new` refuses it.
The two bits combine. The step sets the second where its entry's
second try gives the classes its pattern names.

The third bit, `TESS_REGEX_CLASSES_ASCII`, set beside
`TESS_REGEX_CLASSES`, says that the table gives `alnum` over U+0000 to
U+007F alone, and the entry points read that class with
`Classes::with_ascii`. A class over ASCII alone serves `alnum` alone,
as every form that reads another class reads it past ASCII and is
refused, so one bit says it all. The description gains no field, and no
size or padding is read for it: a caller that passes `sizeof`, 48,
with padding that C does not promise to set, is read as without the
bit. The bit without `TESS_REGEX_CLASSES`, without `alnum` in `given`,
or with a row of `alnum` past U+007F fails the call. The step sets it
where it gives a bound's class over ASCII alone (see "The class of
words of a bound").

Each call over a word reads the selected strings of the word in place,
as the other text kernels do, gathers them in an array of 64 on its
stack, and calls the crate into the compiled value's room, within the
budget it is given (see "The budget of a call: a setting"). The rows it
did not finish within the budget go to the mask `unfinished`, the rows
from the first it did not finish; a call that answered every row gives
the mask at once, with no look over the word. Then:

- `tess_text_regexp_find` calls `find_batch` over the word, and then
  `Replacement::length` over the answers, within the same budget. It
  returns the length of all the results it answered.
  `tess_text_regexp_write` takes those rows as its rows, the budget and
  the length found, which it checks against the buffer before a byte;
  it writes the results one after another into the buffer, and the end
  of each into `ends` at the row's place in the word, each piece
  checked against the buffer as it is copied. The answers stay in the
  compiled value between the two calls: a process runs one call at a
  time, and nothing else uses the value between them. The step makes a
  text value of each result, copying it, as it makes the values of the
  pieces of strings.
- `tess_text_regexp_find_from` does the same from a start, for match
  `n` or for every match. For `n` of 1 it takes the strings in parts of
  1, 1, 2, 4 and on, each part as many strings as those before it: the
  first matches of a part by one `Regex::find_batch_from`, then their
  lengths by one `Replacement::length`, and the next part while the
  budget lasts. For `n` of 2 or more it takes each string's `n`th match
  by `next_match`, a string at a time, and keeps the answers in the
  room. For 0 it counts the length of each string with every match
  replaced by `replace_every`. In each case it searches and sizes its
  first string before any other, so a call that does not finish its
  first string has spent its whole budget on it alone. The rows whose
  string passed its own budget of work, or was given up past ASCII, go
  to the mask `given_up`.
  `tess_text_regexp_write_from` takes the rows the find answered, and
  the find's start, `n`, budget, length and a scratch area as its
  arguments, which the step keeps alive from the find to the write:
  `TessRegex` gains nothing. It writes from the room for `n` of 1 or
  more, and by `replace_every` again for 0. It checks the length
  against the buffer and the scratch area before it writes a byte, and
  each piece against the buffer as it copies it, so it never writes
  past the buffer. It trusts its arguments to be the find's: other ones
  fail it with a status where their results do not fit, and otherwise
  give results of no meaning.
- `tess_text_regexp_filter` narrows the word to the rows whose string
  holds a match, or, negated, holds none. The negation of `!~` is
  applied in Rust, as `tess_text_like` applies NOT LIKE's, so that the
  step handles both the same way. A row not finished leaves the word.
- `tess_text_regexp_match` gives the rows that matched, the pattern's
  pieces, its groups or 1 without groups, and the bounds of each piece
  of each such row, at the slots the spec draws: the stride is the
  pattern's own pieces, which keeps them together for the few groups
  most patterns have. A group that takes no part has no piece in the
  crate's answer; the crate's forms never give one today, and the call
  marks it, so that the step makes a `NULL` element, as the core does.

The rows a find answered are the selected rows that are not `NULL` and
not in `rest`, `unfinished` or `given_up`, so the step gives them to
the write as its rows, and the write needs no mask of its own. A
compressed or external value is left in `rest`. The step unpacks it
and computes it as a column of one row, as the other text kernels do.

**The rows given up.** The find, the find from a start, the filter and
the match set in the mask `given_up` the rows whose string the crate
gave up: past its own budget of work, in the find from a start's every
match and `n`th match, or, in every call, for a byte past ASCII that a
bound of a word cannot read. Such a row is in none of the call's other
answers: not in `unfinished`, not kept by the filter, not in `matched`,
with no bounds written and no result counted. A call's rows in place
fall into three sets apart: the rows answered; the rows given up; and
the rows not finished, every row in place from the first one the call
did not finish on. No row at or after that first row is reported given
up: it is among the rows not finished, and the call over them again
gives it up.

**The answers packed.** The writers zip the strings of the rows they
are given with the compiled value's answers. While a call left out a
suffix of its rows alone, the answers kept were a prefix of the room; a
row given up in the middle of a word would break that. So the find
packs the answers it keeps: after `find_batch` the strings given up and
their answers leave the batch, the k-th answer kept, at `answers[k]`,
belongs to the k-th string answered and not given up, in the order of
their rows, and `Replacement::length` sizes the packed strings and
answers, so that it never meets an answer given up. The count it sized
maps back to rows through the strings kept: where a budget cuts the
sizing, the first row not finished is the row of the first string kept
that it did not size, and only the rows given up before it are
reported given up. The find sizes the strings answered first, as that
sizing fails at an answer given up; only in a word with a row given up
does it then find those rows, in a pass of its own, and size the
strings before the first one given up again. The find from a start
does the same for `n` of 1 within each of its parts, each part's
answers written after those kept of the parts before it; for `n` of 2
and more its answers are packed already, as its loop keeps only the
answers it finished, and for 0 its write searches again. The filter and
the match find the rows given up in the pass they make over the answers
anyway. The writers' code holds as it was, and their comments say why.

**One function of a word's outcomes.** The masks of the four calls and
the map of the packed answers are made by one function of a word's
outcomes: the rows selected and in place, how many strings the call
answered, which of them it gave up, and how many of those it kept it
finished. The masks are written after the work, only word `word` of
each, so a call that fails writes no mask. The function reads no
answer and builds no error, so Kani, a tool that proves properties of
Rust code within bounds, compiles it, where the entry points' own
checks build errors of `anyhow`, which it cannot. Kani proves of it
that the rows answered, given up and not finished lie apart and within
the rows selected and in place; that the rows not finished are every
row in place from the first one on, with no row given up at or after
it; that the k-th answer kept belongs to the k-th row answered and not
given up; and that only word `word` of a mask of two words is written.
Its bounds, written in the file's head, are up to 8 strings at any
rows of the 64: each turn of the loops over the strings grows the
proof, and a whole word of 64 strings passed CBMC's 1 500 s. Tests of
words of 64 strings with rows given up late, under Miri too, cover the
rest, and plain unit tests of the same function judge its mutants,
which the proofs do not.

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
- **A parameter `bool case_insensitive`, and the table as two loose
  parameters**, for the compiling entry points: each later flag and
  each later fact of a collation, as the classes, would change both
  signatures and their callers again. **Two more entry points**, as
  `tess_regex_compile_filter` came beside `tess_regex_compile`: four
  ways to compile for two readings.
- **A parameter of its own for the classes**: both signatures changed
  again, as the table of cases would have changed them. **The classes
  read wherever `struct_size` covers them, with no bit**: a call reads
  the description only for a bit, and a caller that sets none may give
  none; a bit says what its caller filled, as the bit of the cases
  does. **Nine pairs of a pointer and a count inside the
  description**, 144 bytes: a second shape beside the table of cases,
  and nine pointers to check.
- **The whole mask in one call**, as `tess_text_like` takes it. The
  scratch area would follow the longest string of the batch, and the
  strings and answers of one word are what the call keeps on its stack
  and in the room of 64.
- **The bounds by a stride of 32 pieces for every pattern**: the
  pattern's own stride costs the caller one multiplication.
- **`tess_text_regexp_find` and `tess_text_regexp_write` widened** with
  a start, `n` and a scratch area for the write. Every call of them
  would change, and the form without flags keeps `find_batch` with its
  check of a held literal over a batch.
- **The start, `n`, the rows answered and the length kept in
  `TessRegex`** for the write: hidden state between two calls, which a
  write with another scratch area would read wrong, and four words more
  in every compiled value. **A scratch area kept by the compiled
  value**: memory allocated outside a compiling.
- **The find of the first match searching and sizing each string in
  turn**, as the find from a start does: the batch would lose
  `find_batch`'s check of a held literal, dropped after sixteen strings
  it refused none of, a scan of every string that query 29's pattern
  pays. A call over the first row alone keeps the step's rule there
  (see "A word in several calls").
- **A batch of every string at once for the first match from a
  start**, then their lengths. It could spend the budget on the other
  strings' searches before the first is sized; and the first string
  alone, then all the others, could spend each later call's budget on
  searches it throws away, a row a call. In parts, a call that runs out
  throws away the searches of one part, no more strings than it
  finished. The price: each part is a search of its own, so a pattern
  with a literal every match holds checks it on up to 48 strings of a
  word, not 16.
- **The rows given up or not finished in `rest`**, which the step
  unpacks and gives to the crate again as a column of one row; and
  **one mask for both**: the step must tell a string a new budget may
  finish from one past its own budget, which no budget finishes.
- **A mask or a count of each kind of string given up**, past its own
  budget and past ASCII: an argument more in three entry points for a
  difference no caller acts on, as the step gives both to the core's
  function and counts them together.
- **A word `ascii` in the description's padding**, the classes given
  over ASCII alone, read only with the bit: the shape for a second
  class over ASCII alone, which no form can use, at the cost of a
  field, its size and offset, and two more errors with tests of
  garbage and of bytes left unset in the padding.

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
the arrays are the core's to the byte. A string longer than the core
takes goes to the core's function.

**The array's size before its pieces.** The step sums the size of a
row's array before it copies a piece, as `construct_md_array` sums its
elements: each piece with its header of 4 bytes and aligned as `text`
is, then the array's header. Past the gigabyte one allocation holds it
raises the error the core would raise there: that of
`construct_md_array`, `program_limit_exceeded` and "array size exceeds
the maximum allowed", with the core's own message of each version,
where the elements' sum passes it, and that of the allocation where
only the header takes the whole past it. So a string of 128 MiB with
16 nested groups never copies 2 GiB first, as the core's own function
would, and no row goes to the core for it: the result of one row is a
gigabyte at most, some tenths of a second to copy. No piece is longer
than its string, so where an array of the word's longest string, each
piece as long as that string, fits the limit, no row's array can pass
it: the step checks that once a word and sums no row's pieces. A word
where one could pass it sums each row's pieces, in the same order and
with the same errors. The sum of each row cost some 47 instructions a
row of a subscript.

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
takes no part. The core builds the whole array first, so it raises the
array's error for every `n`, an `n` outside the array among them; the
step of a subscript checks the size of the whole array the same way
before it gives the piece, and raises the same error. `substring`
keeps its path, as `textregexsubstr` builds no array.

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
that holds the column. A flagged function takes at most five arguments
of its own, one fewer than the calls the compiler takes: the comment of
the flag in `tessera/function.h` says so. That promise of the
function's description is the whole rule. The compiler bounds every
call by the same six arguments and reads no count of a flagged
function's own, so the promise needs no check there: a check that no
registered function can reach would have no test. `regexp_match` of two
arguments and of three, its flags, are the flagged functions; the step
of each tells the subscript by its count of arguments, its own and one,
calls its core's function with the arguments but the subscript, and
refuses a call of any other count. A subscript whose call holds no
column is a scalar, which the core evaluates once a batch, as any
scalar. `(regexp_match(s, p, 'i'))[n]` is the way to read one group
without regard to case, as `substring` takes no flags.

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
- **`regexp_match` with flags registered without the flag**, and a
  promise of three arguments: the one way to read a group without
  regard to case would make the whole array of every row.

## The core's function where the crate does not apply

The step computes rows a row at a time with its call's own core
function under the call's collation, with every argument of the call:
`textregexreplace_noopt`, `textregexreplace`,
`textregexreplace_extended` under its three names, `textregexeq`,
`textregexne`, `texticregexeq`, `texticregexne`,
`regexp_like_no_flags`, `regexp_like`, `regexp_match_no_flags` and
`regexp_match`, the same and `array_get_element` for a subscript, or
`textregexsubstr`. It does so for:

- all the rows of a call, when the server's encoding is not UTF-8,
  where the crate's answers are not the core's; when the call has no
  collation, where the core raises its error; when the pattern or the
  replacement is longer than 4 000 bytes; for flags the step does not
  take, a start below 1 and a count below 0, whose errors the core
  raises; while the core's function has computed fewer rows of the
  entry than the setting says; when the crate refused the pattern, a
  pattern that names a class whose characters the step does not give,
  on PostgreSQL 18 under ICU or past 4 096 ranges, among them; and,
  without regard to case, on PostgreSQL 18 under ICU and where the
  mapping gives a case that is not a character of Unicode (see "The
  patterns whose cases Tessera does not give");
- a string the crate gives up: past its own budget of work, or one that
  a whole budget of a call does not finish alone (see "The budget of a
  call: a setting"); the word's other rows keep the crate's results;
- a word with a string longer than 268 435 454 bytes, which the core
  refuses with its error, as above;
- the rows of a word of `regexp_replace` from the call whose results
  bring the word's past a gigabyte, the most one allocation holds (see
  "A word's results within one allocation"); a filter makes no result,
  and a match makes each row's result apart.

A filter keeps a row where the core's function returns true. The step
stays in the batch node, so the rest of the query keeps its batches.

These **rows of the core**, which the three uses share, call the core's
function through a call frame of the step's own, of six arguments, the
most of a call the step computes, which reads whether the result is
`NULL`, in the step's **scratch context**, a memory context reset after
each row of a value, and of a predicate after the rows of a word it
computes together. The step turns the loop "regexp core row" before each
row it gives the core's function: the core's `regexp_replace` with a
start past the end turns the whole string into 4-byte characters and
checks for no cancel, so a cancel waits for one such row, as it would
without Tessera, not for 64. A value's result by reference is copied
into the call's memory first; a subscript reads its element out of the
core's array before the reset, so only the element is copied.
`regexp_match_no_flags` and `textregexsubstr` need both: they return
SQL `NULL` without a match, which `DirectFunctionCall` takes for a fault
and raises an error on, and `regexp_match_no_flags` leaves some eight
times the string in the current context, which a batch of long strings
would pile up in the call's memory, and a filter's over the whole
query.

What it costs: the frame filled a row, the copy of each result, and the
reset after each row of a value. The family's case of a pattern the
crate refused before it took classes, `regexp_replace(x, '\d+', '#')`
over strings of some 12 bytes, all its rows then the core's, took some
42 cycles and 229
instructions a row more than a call by `DirectFunctionCall` in the
call's memory: 3.8 per cent of its row of 1 116 cycles, and under 1 per
cent of a row of URLs, where the core's function takes some 8 600. A
filter's pattern the crate refuses, whose rows the core's interpreter
computed before a row at a time, kept its cycles within their spread
and took some 67 instructions a row more: its result is a `bool` and is
not copied. That cost is accepted for the rows the core computes, which
are the rare ones once a pattern is the crate's. Flags of
`regexp_replace` that Tessera leaves to the core took 1.002 of the
cycles they took through the core's interpreter, some 7 cycles and 212
instructions a row more, over strings of some 12 bytes, counted with
`gi` before the step took `i`.

A predicate's rows reset the scratch context after the rows of a word
that the core computes together, up to 64, not after each row. A
predicate's result is a `bool`, so nothing of a row is needed after it.
The core's regular expressions take memory past the context's first
block at each row and free it before they return. A reset each row gave
those blocks back to `malloc`, and the next row took them again.
`regexp_like` with the flags `ix`, which Tessera leaves to the core,
took some 825 instructions and 112 cycles a row more that way than
through the core's interpreter, 8.7 per cent of its instructions. The
core does not free everything: it detoasts a compressed or external
string into the context and keeps the copy. So a row that leaves the
context holding more than 1 MiB resets it at once, and the context keeps
at most 1 MiB and one row's memory. A value's row still resets the
context after it: `regexp_match_no_flags` leaves some eight times the
string there.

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
  memory and freed when the word is done, for every use. The find from
  a start and its write search with it both, so it lives from the find
  to its write.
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
  array `regexp_match` makes, reset after each row of a value, and of a
  predicate after the rows of a word it computes together, and deleted
  before the call returns. An error raised inside the call frees it
  with the expression's memory, its parent. The text values of an
  array's pieces are made there, and the array itself in the call's
  memory, so a batch keeps its arrays alone.
- **The value of a compressed or external row** is unpacked into the
  call's memory for its row and freed after it.
- **The tables of an entry that compiles**, its cases and its classes,
  the latter at most 36 864 rows of 12 bytes, some 430 KB, are taken
  from the call's memory while the entry compiles and freed once it is
  compiled.

## The check of builds with assertions

In a build with assertions, the step computes each row the crate
decided again with the core's function, through the same call frame and
scratch context as the rows of the core, with every argument of the
call, so that the check covers the flags, the start and `N` too, and
compares: for a filter,
whether the row stays; for a value, whether it is `NULL`, and the bytes
of its text or its array. A difference raises an internal error that
names the function and the row. A string that is not valid UTF-8 or
holds a zero byte, which a Parquet column that trusts its bytes can
give, is not compared: the core stops at a zero byte, and the crate
promises the core's answer for neither. The check works as the sort's
and the key dictionary's do (`nodes/sort_topn.c`,
`nodes/agg_keydict.c`). CI builds PostgreSQL with assertions, so every
suite and every random query of `tessera-crosscheck` checks each row
the crate computes. Without regard to case the core's function compiles
the pattern with its own `REG_ICASE` under the call's collation, so
under every collation the suites and the random queries name, on each
supported release, the table the step built and the crate's folding by
it are checked against the core's own compiling, row by row. So are the
classes: the core's function reads each class by its own test under
the call's collation, so the classes the step built and the crate's
reading of them are checked in every row the crate computes.

## The budget of a call: a setting

A call of the crate over a word has no place to check for a cancel. So
every call of the crate over a word, of a filter, a match and a
replacement, with or without flags, takes a budget of the crate's steps
from a setting, and Tessera checks for interrupts between the calls.
The crate checks the budget before each unit of its work and charges
the unit's steps after it, so a call does at most its budget and one
unit (design of pg-regex). A **unit** is at most the larger of one more
step than its string has bytes, 268 435 455 for the longest string the
core takes, and the replacement's longest literal piece, 4 000 bytes at
most.

### The setting

`tessera.regexp_call_budget` is an integer of at least 1, in thousands
of the crate's steps, so that a budget past the 2 147 483 647 of an
integer setting can be given. Any session may change it. The nodes'
module defines it beside `tessera.regexp_compile_rows`, before it
reserves the prefix `tessera`, and the table of settings in
`docs/nodes.md` names it as a second setting that changes no plan. A
query's results never depend on its value: only how soon a cancel
takes effect, and which long rows the core computes.

The step reads its value once a call of the step, through the address
of the integer the nodes' module defines. It finds that address by the
name once a backend, by `find_option` of the core's
`utils/guc_tables.h`, so a `SET` takes effect at the next call, and a
call reads one word of memory. Without the nodes' module, or while the
name is a placeholder that a `SET` made before the module loaded, the
step takes the default and looks again at the next call. The struct of
an integer setting differs before PostgreSQL 19, so its field is read
under a check of the version.

Its default is 125 506. A call over a word should end within about a
second on the target machine. So the default is a second's cycles
divided by the most cycles a step that a count finds on the costliest
kinds of steps, rounded down. The target platform is Linux on x86-64,
where nothing counts yet. The count is of an Apple M5 Pro, and the
default takes half of its second, a margin for the target: the most was
17.1664 cycles a step, over 32 groups that may be empty matching at
every byte, with the clock at 4.309 GHz, and 0.5 × 4.309 × 10⁹ /
17.1664 / 1000 gives 125 506. The comment of the setting in
`nodes/module.c` turns the formula round for another clock, with the
rounded 17.17: a core of 3.0 GHz takes 0.72 s for the budget at the
default, and its last unit up to some 0.18 s more, and half a second
there is a budget of 87 361.

Refused:

- **A budget for the new forms alone.** The rule is general: the first
  match of 32 groups over 256 MB would hold a cancel some 50 s.
- **A budget a batch, not a call.** A batch holds up to 16 words: a
  cancel would wait for sixteen budgets.
- **A limit of time.** A clock read in the crate's calls, and strings
  given to the core by the load of the machine, which no test could
  hold.
- **PostgreSQL's flag of a pending interrupt passed to the crate**, as
  the calls in pieces of `tessera-core` read it. The crate is free of
  PostgreSQL and of Tessera; a budget of steps serves any caller and
  keeps its calls whole.
- **A budget in the step by the bytes of a word.** The step does not
  see the crate's steps, and a pattern of many groups costs many steps
  a byte.
- **The setting read by its name once a call.** A lookup by the name
  and a parse of the value cost some 40 instructions a row. **Read once
  an expression**: a `SET` inside a statement would wait for the next
  statement.

### A word in several calls

When a call's budget runs out, the rest of the word does not go to the
core. The entry point says which rows it did not finish; the step turns
its loop of interrupts and calls the crate again from the first of
them, with a new budget. Only a string that a whole budget does not
finish alone, in a call over it alone, goes to the core's function, as
a string past its own budget does.

The find of the first match searches the strings of its call by
`find_batch`, then sizes them, so the first row a call leaves
unfinished may not have spent a budget alone: `^x{15}` with ten `\&`
over 64 strings of 15 `x` runs out in the sizing, after the batch's
searches. And a find whose searches spend the budget before it sizes
any answers none, so a call over the rest after it would spend a whole
budget on the same searches again, as 64 strings of 4 MB would some 30
times. So once a call over several rows has left its own first row
unfinished, every later call of the word is over a row alone, which it
finishes or gives to the core. The find from a start searches and sizes
its first string before any other, so a call of it that leaves its
first row unfinished has spent its whole budget on that row alone: the
row goes to the core with no second call. Either way a word ends after
as many calls as it has strings and one more at most.

A find and its write are a pair over the rows of one call: the find's
answers lie in the compiled value's room until its write, which takes
as its rows the rows the find answered, and the next call of the word
is a new pair. A find that answered no row has no write, as there is
nothing to write. The write of every match finds the matches again, so
it does no more than its find did and stays within the same budget; it
fails with a status only with arguments other than the find's.

At the default, a string of up to some 25 MB under an everyday pattern
of 2 to 5 steps a byte never goes to the core; a longer one may, as a
replacement over 240 MiB whose search spends the budget before its
sizing. The crate's count over the family `regexp`'s strings at the
default gives none to the core and takes one call a word.

### A word's results within one allocation

The bytes of the results of a word of `regexp_replace` are summed over
its calls. When a call's results would bring the word's past the
gigabyte one allocation holds, the rows of that call and the word's
rows after it go to the core's function, and the rows of its earlier
calls keep the crate's results, which are made. So the crate makes at
most a gigabyte of results of a word in place however many calls it
takes, as when a word took one call and its results one buffer; a
compressed or external value is a word of its own. A word whose strings
each give a little but which gives more than a gigabyte in all, as nine
strings of 115 MiB that do not match in calls of their own, leaves its
rows past the gigabyte to the core, which makes each in an allocation of
its own.

Refused:

- **The rest of a word to the core when a call's budget runs out.** A
  word of 64 strings of middle length, or the strings of the bytes form
  in place, which share one budget, would lose their last strings to
  the core's function at some twenty times the crate's cost; a new call
  costs a turn of the loop.
- **A limit of the results checked a call at a time**: a word in
  several calls would make more results in place than one word could
  before. **The whole word to the core**: it would throw away results
  already made.

### The checks for interrupts

The step turns five loops of `tessera/runtime_loop.h`, each a check for
interrupts:

- "regexp word" before each call of the crate over a word, a resumed
  call, a write, and the call over a value unpacked as a column of one
  row among them;
- "regexp results" before each row's result is made, a text value or
  the array of `regexp_match`;
- "regexp core row" before each row given to the core's function;
- "regexp unpack" before each compressed or external value is
  unpacked, as PostgreSQL's decompressor checks nothing, so that the
  making of one row's result and the unpacking of the next value never
  fall between the same two checks;
- "regexp class" before each 65 536 code points of the probe of a
  class, while an entry compiles (see "The classes of a collation").

A turn checks before it calls its injection point, so a cancel marked at
one turn takes effect at the next: a cancel marked at the turn before a
find ends the query at the turn before its write. The rules of bounded
calls ask no turn of a loop bounded by a batch; the first four are there
for the budget's promise, and the suite `interrupt_loops` reaches each
by its name. "regexp class" turns a loop over a million code points,
which no batch bounds, as the rule "A turn at every turn" asks; the
kernels' test module marks a cancel at the first and at the last turn of
a probe, then makes the same call again. A turn costs some tens of
cycles a word against the thousands of its search, and the turn before
each row's result some 4 to 5 instructions a row.

## Bounds and interrupts

Under the rules of bounded calls, `.github/entry-points.txt` gives
`tess_regex_compile`, `tess_regex_compile_filter` and `tess_regex_free`
the class `constant`, one pattern a call, the check of a table of cases
reading at most 4 128 rows and that of a table of classes at most
36 864, and the six calls over a word the class
`batch`, one word of at most 64 strings. The work on
each value rests on the accepted bound A4, one value of a row, which
covers the batch functions of regular expressions with a reason of
their own. The core's comparison and its LIKE check nothing inside a
value, while its engine of regular expressions checks while it
compiles and while it walks. The crate's calls have no place to stop
and resume, so each works within the budget of a call, and the step
checks between them.

Between two checks the step does one of these at most:

- (a) one call of the crate over a word within the setting's budget
  and one unit, its copies counted among its steps, with the zeroing of
  the write's buffer before it;
- (b) one row of the core's function, a string a whole budget does not
  finish alone among them, with the unpacking of its own value, which
  the core's function does itself; or the unpacking of one compressed
  or external value the crate then computes, a gigabyte at most. Both
  are work that PostgreSQL does with no check without Tessera, so
  their times are recorded, not held to a threshold;
- (c) the making of one row's result, a text value or the array of
  `regexp_match`, a gigabyte at most by the check of the array's size.

Counted on an Apple M5 Pro at 4.31 GHz, at the default: (a) the budget
took at most 2.15 billion cycles, 0.50 s, on the costliest steps
counted, the largest unit past it, a walk of the longest string the
core takes, 0.54 billion, 0.12 s, and the zeroing of a gigabyte 18
million, 4 ms; (b) a row of the core's `regexp_replace` over 268 435 454
bytes with a start past the end 0.74 billion cycles, 0.17 s, and the
unpacking of a gigabyte compressed by pglz 0.41 billion, 0.10 s; (c)
`regexp_match` with 16 nested groups over just below 64 MiB, its call
of the crate included, 1.36 billion, 0.32 s. (a) and (c) stay within
about a second, the gate the count was held to; the default keeps half
of it as the margin for the target. Compiling takes up to a tenth of a
second, some 400 million cycles, past the 40 million that the rules
call long; it happens at most once a pattern and a use each time it
enters the cache, and a backend that cannot be stopped while a pattern
compiles is accepted for that tenth of a second. The table of cases of
a pattern without regard to case is built once a compiling, at most
4 128 rows of two calls of the mapping, a part of compiling.

A pattern without regard to case changes none of this. It walks the
same kind of automata, a byte a step; a search of many literals, the
cases of a word, is a scan of the literals, a unit of the budget as a
scan of one literal is, its steps the bytes it passes. The default of
the budget was set by the costliest steps, the walks over the pieces
of the divisions of 32 groups, which the folding does not make
costlier.

Nor does a pattern with classes. It walks the same automata, a byte a
step, and its literals as any; only its tables are larger where the
classes are Unicode's, some hundreds of kilobytes where a pattern of
ASCII keeps a few. Counted by the crate alone over the family's
strings, a step under Unicode's classes cost at most 13.36 cycles,
every match of `[^[:alpha:]]+` under `pg_c_utf8`, as its twin over
ASCII, and 1.61 over strings of words of many scripts, under the 17
cycles the default of the budget was set by. Compiling a pattern by
classes of Unicode, with the step's first try before it, took at most
some 25 ms, within the tenth of a second. The probe of the classes is
the step's own loop, not the crate's, so A4 does not bound it: it turns
"regexp class" every 65 536 code points, about a millisecond of tests
of one character at most by the counts of its cost, and the step checks
for interrupts once more after it.

Refused:

- **No budget of a call, and minutes before a cancel.** Only strings
  past their own budget would be given up, and the 32 groups `y?(y?)`
  before an `x`, a tail that fails late and a replacement of 63 `\1`
  over 256 MB stay within those budgets and would hold a call for some
  4 minutes.
- **A check of the budget at each byte of a walk.** The walks are the
  crate's hot loops; a check before each unit costs an addition and a
  comparison a unit.
- **A unit admitted only where its upper cost fits the budget left.**
  Every string longer than the budget would go to the core even for
  `^x`, and a budget above the work done would not answer all its
  strings.
- **Walks resumable in chunks**, which stop at each megabyte and go on
  in the next call: the state of a walk kept between calls, where the
  next call now takes a string again from its start. One unit, a walk
  of the longest string, takes 0.12 s.

## The rows the core computes for a taken pattern

A pattern is **taken** when the crate has compiled it, after the core's
function computed its first rows, or, without regard to case, when the
step does not give it to the crate for want of its cases, whatever its
forms (see "The patterns whose cases Tessera does not give" below). The
contract's rule "The crate computes a taken pattern" names each kind of
row of a taken pattern that the core's function may still compute:

- the patterns read without regard to case whose cases Tessera does not
  give the crate, every row of them (see "The patterns whose cases
  Tessera does not give" below);
- the strings the crate gives up, past their own budget of work, as
  strings that a whole budget of a call does not finish alone, or as
  strings that hold a character past ASCII, for a pattern whose bounds
  of a word read a class of words the crate does not know past ASCII
  (see "The strings given up past ASCII" below);
- the words whose results pass one allocation: the rows of a word of
  `regexp_replace` from the call whose results bring the word's past
  it;
- the words with a string longer than the core takes, which end in the
  core's error.

Every other row is the crate's, so a fault that sends other rows to the
core fails a check. The strings given up are counted: the cache counts
them, with the calls a word took, beside the rows the crate computed,
and the kernels' test module reads the counts, so a row that reaches
the core in another way fails a test. The other two fallbacks call the
core's function directly and count no string given up. The word with a
string longer than the core takes is reached by no suite, as none holds
a string of 256 MB. The results past one allocation are reached by the
kernels' test with the limit lowered for it, which checks every row
against the core's function and reads the rows the crate computed and
the calls the word took: the crate keeps the rows of the earlier calls,
and the core's function computes those from the call that brings the
word's results past the limit. So the rule's check names a review of
the conditions in `kernels/regexp.c` that send a word, its rows from a
call on, or rows of it one at a time, to the core's function. It says
that neither keeps a count, that no test reaches the rows sent for a
string too long, and that the kernels' test reaches those sent for
results past one allocation by the fall of the rows the crate computed.

The review's words once said other than the code does. It was: the
review read the conditions that send a whole word to the core's
function, and asked to report that the rows of both fallbacks keep no
count, so no test sees them. Neither keeps a count, but a test sees one
of them. The fallback of results past one allocation sends a word's
rows to the core's function from the call that brings its results past
the limit on, the whole word when no earlier call made a result, and
keeps the results already made. The kernels' test of the budget,
`regexp_word_budget`, reaches it with the limit lowered by
`tess_regexp_test_results_limit`, and sees it by the fall of the rows
the crate computed, beside the results and the calls. Only the rows
sent for a string too long are reached by no test. It is: the review
reads the conditions that send a whole word or its rows from a call
on, and asks to report that neither keeps a count, that no test
reaches the rows sent for a string too long, and that the kernels' test
reaches those sent for results past one allocation by the fall of the
rows the crate computed. Why: a review must ask to report what its
reader finds in the code and the tests; a review that asks for what is
not so fails on a true reading, or hides the test that covers a
fallback.

It was: the crate computes every row of a taken pattern. The rule's
words passed over the two whole-word fallbacks, which were in the code
before: a word with a string longer than 268 435 454 bytes, on which
the core's function raises its error, so the query gets no result of
the word; and a word of `regexp_replace` whose results pass a gigabyte
together, whose rows the core's function computes one at a time.

Why it is narrowed: a cancel should take effect within seconds, so the
work of each call of the crate needs a bound, and a bound of a string's
work cannot keep every row with the crate once the crate finds every
match of a string. For each match, the crate walks forward from its
start to its end, and a walk goes on past the end while a longer match
may still follow. These walks can overlap: `x[^y]*z|x` over `n`
letters `x` has `n` matches of one `x`, and each walk reads to the
string's end, some `n * n / 2` steps. No way is known that gives the
longest end of every start in linear work with walks of a fixed number
of automata. So a budget for each string bounds its walks, and a string
past it must go somewhere. The budget of a call, which the setting
gives, bounds the rest of the crate's work, and only a string that a
whole budget does not finish alone is given up. The core's engine
checks for interrupts while it compiles and while it walks a string, so
a cancel takes effect there, as it would without Tessera.

What it costs: a string given up is computed by the core's function,
some 2 to 26 times dearer than by the crate by the counts of the
patterns measured, after the crate has spent its budget on it. Only a
string whose work passes a budget is given up, and there the core's own
work grows as fast.

What is kept: the rule's purpose. Every row the core computes for a
taken pattern is of a kind the rule names, and each kind is counted by
a test or read by the review.

Refused:

- **A bound that grows as the square of a string, documented as
  such.** It keeps every row with the crate, but a string of 256 MB
  would hold a call for days, and no cancel could stop it.
- **The forms that need every match left to the core's function for
  good.** Common queries would pay the core's price. And the rule would
  still break: the first match of a pattern of 32 groups over 256 MB
  takes some 50 s, past a cancel within seconds, so a budget of a call
  gives strings up anyway.

### The patterns whose cases Tessera does not give

PostgreSQL compiles a pattern **without regard to case** under the flag
`i`, which `~*` and `!~*` and the flags of `regexp_replace`,
`regexp_like` and `regexp_match` give. It folds the pattern by its
collation's mapping of one character: each character the pattern folds
stands for its lower and its upper case. `pg-regex` folds such a
pattern so too, by rows of a character, its lower case and its upper
case, that its caller gives, and gives PostgreSQL's answers under a
collation whose cases are those rows (its contract's rule
"PostgreSQL's answer or a refusal"). So the step that compiles an entry
without regard to case builds those rows from the call's collation
(see "The cases of a collation"). Two marks of such an entry send every
row of its pattern to the core's function, as the rows of a refused
pattern go:

- **PostgreSQL 18 under a collation of ICU**, whose mapping would need
  ICU linked into the kernels' module (see "PostgreSQL 18"). The entry
  is marked left to the core when it is made.
- **A case that is not a character of Unicode**, a surrogate or a value
  past U+10FFFF, which a library of the system could give, though none
  known does. On every release, the builder finds it when the entry
  compiles and marks the entry left to the core, which answers by its
  own sets; the crate never gets such a row.

Such an entry counts as taken, whatever its forms, as the crate never
reads them, so that the rule sees every row it sends to the core. The
review of the rule reads the two marks in the filter, the match and
the replacement; on PostgreSQL 19 and later only the mark of a case
not of Unicode is there. The kind is counted:
`tessera_test_kernels_module_regexp_case()` reads the rows the crate
computed under each collation it names, by release, so a row that
reaches the core in another way fails it, and it is among the rule's
checks.

It was: the crate compiled no pattern without regard to case, and the
step left every call of `i` to the core's function before it looked up
an entry, so no such pattern was taken and the rule named no kind for
it. It is: the crate computes every row of a pattern it takes without
regard to case but the kinds the rule names, and the rule names one
more, the patterns read without regard to case whose cases Tessera
does not give the crate, every row of them. Why: on 18 Tessera cannot
give the crate the cases of a collation of ICU without breaking another
contract's rule, and on any release it cannot give a case that is not
a character, so the crate cannot compute those rows, and the words of
before cannot hold for them.

What it costs: on PostgreSQL 18 under ICU, every row of a pattern
without regard to case is the core's, at the core's price, with the
step's small cost for each row it gives the core's function (see "The
core's function where the crate does not apply"). A case not of
Unicode is reached by no test, as no library known gives one, so the
review alone holds its mark.

What is kept: the rule's purpose. Every row the core computes for a
pattern the crate takes is of a kind the rule names, and the marks are
the entry's, made where the entry is made or compiled, so the review
reads them in one place.

Refused:

- **No way of compiling without regard to case.** The rule would keep
  its words, but every row of `~*`, `!~*` and the forms with `i` would
  stay the core's, at the core's price.
- **ICU linked into the kernels' module** on 18, to call its mapping:
  against string-bytes' rule "No collation library of Tessera's own",
  under which every comparison under a collation in a backend is made
  by the one library the server loaded.
- **No entry made for such a pattern**, its rows sent to the core's
  function before the cache by the collation's provider. The rows of a
  pattern the crate takes would reach the core with no entry to mark or
  count them, out of the rule's sight, which is what the rule exists to
  prevent; and a case not of Unicode is found only when the rows are
  built, as the entry compiles.

### The patterns whose classes Tessera does not give

A pattern with a class of the collation adds no kind to the rule, and
no mark. Where the step gives no class, on PostgreSQL 18 under ICU or
for a class past 4 096 ranges, the crate refuses the pattern for the
class not given; where a class's automata pass the crate's bounds or
its measure, it refuses it as past a limit. Either way the entry is a
refused pattern, whose rows the core's function computes as any
refused pattern's, so no row of a taken pattern goes to the core for
its classes. The rule's check gained the kernels' test of the classes,
`tessera_test_kernels_module_regexp_classes(:'kernels_module')`, which
reads the rows the crate computed under each collation it names, by
release, so a row that reaches the core in another way fails it.

### The strings given up past ASCII

A **bound of a word**, `\y`, `\Y`, `\m`, `\M`, `[[:<:]]` or
`[[:>:]]`, matches the empty place between a character of a word and
one that is not, or the start or the end of the string. PostgreSQL's
characters of a word are the class `alnum` of the call's collation and
`_`. The automata of `regex-automata`, which `pg-regex` builds on, read
a bound on bytes: their characters of a word are the ASCII letters,
digits and `_`, and no setting takes a caller's set. So the crate reads
a bound exactly where every character beside it is of ASCII. Under a
collation of the C character type, whose `alnum` holds no character
past ASCII, that is every bound. Under another collation, whose `alnum`
may hold letters past ASCII, as `é` under `pg_c_utf8`, a bound beside
such a character could be read wrong.

So the crate takes the bounds under every collation, and gives up a
string that holds a byte past ASCII where its search would walk it:
the walks are the first steps that can read a bound, and a string of
ASCII alone has neighbours of ASCII at every bound. A string the
search answers before any walk, by the literals every match needs, has
no match under any class of words, and the crate gives it that answer.
Which strings with a character past ASCII it answers so it does not
promise, as its searches of the literals are not made for every string
of a batch. The step gives the rows given up to the core's function, a
row at a time, and counts them among the strings given up, as it does
for the strings past their own budget: the find, the filter and the
match, as the find from a start does, set them in a mask of rows given
up. A string is given up so wherever such a character stands, also far
from any bound: `фото photo` is given up by `\yphoto\y`, while a string
in another script without `photo` is answered.

It was: the crate gave up a string only past its own budget of work,
or as one that a whole budget of a call did not finish alone, and it
refused every bound of a word, so the rule named those two. It is:
the crate gives up also the strings that hold a character past ASCII,
for a pattern whose bounds of a word read a class of words it does not
know past ASCII, an `alnum` that holds characters past ASCII or that
its caller gives over ASCII alone, and the rule names them. The calls
of the filter and of the match leave those rows out of the rows they
did, as they leave the rows not finished, so that the core's function
computes each such row once.

Why the words change: under a collation whose class of words goes
past ASCII, the step sends to the core's function rows of a pattern
the crate takes, the strings it gives up past ASCII, and the rule's
check by an agent, which reports each condition that sends a taken
pattern's rows to the core and fails on one the rule does not name,
would fail on them. The words of before cannot hold once the crate
takes a bound under such a collation.

What it costs: such a row is computed by the core's function, at the
core's price, after a check of its bytes and a call of the crate. Over
a column in another script, every row that holds the pattern's literals
is given up, and every row of a pattern with no literal the crate
searches, as `\y[0-9]+\y`; the rows without the literals the crate
answers where it makes its search of them. `\yphoto\y` answers every
row without `photo`, as every match begins with `photo` and the crate
searches the literals a match begins with in every string.

What is kept: the rule's purpose, that a fault cannot leave a taken
pattern's rows to the core unseen. The new kind is named, counted by
the step among the strings given up, and read by
`tessera_test_kernels_module_regexp_constraints()` of the kernels'
module, among the rule's checks, which checks every row against the
core's function and counts the rows given up; the review reads the
masks of rows given up in each call that has one.

Refused:

- **The bounds of a word under the C character type alone.** The rule
  would keep its words, but under `pg_c_utf8`, ICU and libc for a
  language every row of a pattern with a bound would stay the core's,
  also the rows of ASCII alone.
- **A kind of its own in the list**, apart from the strings past their
  own budget: more words for the same handling, as the step gives both
  to the core's function and counts them together.
- **The bounds read exactly beside a character past ASCII**, by an
  automaton of the crate's own that removes each bound into the classes
  beside it, as PostgreSQL's compiler does: no string would be given up
  so, but it needs automata of the crate's own in place of
  `regex-automata`'s for every pattern with a bound, far more work than
  the rows it would keep.

## The stack before compiling

A compiling and every call of the crate run on the backend's own
stack, below the frames of the executor and of Tessera's nodes, and an
overflow there is a crash of the backend, after which the postmaster
restarts every backend. PostgreSQL bounds its own depth by
`max_stack_depth`, checked where it calls `check_stack_depth()`, as at
each executor node's first call, and keeps `max_stack_depth` at least
512 KiB below the system's limit where it knows that limit
(`STACK_DEPTH_SLOP`): the daylight the calls below its last check count
on.

So the step calls `check_stack_depth()` before it compiles an entry. A
stack already past `max_stack_depth` raises the core's own error,
"stack depth limit exceeded", SQLSTATE 54001, as the core's next check
would, the entry left without a value for a later call. Below the
check a release build relies on the bound of the stack the crate
documents for a build that optimizes it, at
[`Regex::new`](../../../crates/pg-regex/src/lib.rs), and the entry
points' frames within it, which leaves most of the 512 KiB to the
frames below the check. Debug kernels, built by the workspace's dev
profile with the automata crates optimized, rely on the bound the stack
test of `tessera-capi` holds for that profile, 384 KiB, which leaves
128 KiB. The calls over a word are not checked: the executor's checks
stand above them, and the bounds cover them. A compiled value's room
of 64 answers, some 34 KB, is made on the heap, not on the stack before
it is boxed.

The depth a usual plan reaches at the step, measured at a call of a
function in plans of the core and inside Tessera's nodes, a scan, a
filter, joins, and a filter under an aggregate, a sort and a limit, is
some 6 to 8 KB, and some 10 to 12 KB at the crate's entry by the frames
of the kernels' path; a Gather's leader adds the 36.7 KB frame of its
node.

Refused:

- **A bound alone, the frames of the crate kept**: before the crate
  boxed them, 32 groups 16 deep took some 1.5 MiB through the entry
  points in a release build, past the 512 KiB of daylight, so the crate
  could pass the system's limit within `max_stack_depth`.
- **The room left under `max_stack_depth`, read before each compiling,
  with the rows given to the core where it is short**: a constant of the
  bound in the crate's public API, an entry point that gives it to C,
  and a new kind of rows left to the core, a change of the rule "The
  crate computes a taken pattern", for a room the core itself is near
  its own limit at.
- **The room under the system's limit**, `get_stack_depth_rlimit`: it
  ignores a `max_stack_depth` a session lowers, and no test can lower
  the system's limit of a running backend.
- **A check before each call over a word**: the executor's checks stand
  above the calls, and the bounds cover them.

## Where the code lives

`tessera-capi` depends on `pg-regex`; `tessera-kernels` does not. The
Parquet reader depends on `tessera-kernels` for LIKE, so its build does
not take the crate's automata. The C side is a file of its own,
`kernels/regexp.c`: the registration, the reading of the flags, the
cache, the table of cases with its builder by release, the classes a
pattern names with their scan and their builder by release, the two
tries of an entry with classes, the check of the stack before
compiling, the steps of a
filter, a match, a piece and a replacement, the core's function where
the crate does not apply, and the check of builds with assertions. The
steps share the lookup of their entry, the rows of the core, the
unpacking of a compressed value and the loop of a value's words;
`kernels/text.c` keeps the other text functions, and the string helpers
both use are shared through `kernels/internal.h`. The entry points live
in `crates/tessera-capi/src/c/regex.rs`.

The crate's own forecast named this use: entry points of Tessera's C
API over its calls. The crate gained six things for it, each one a
caller of the crate other than Tessera would need too: the memory a
compiled pattern and a replacement hold, which a cache bounded by
memory needs and only the crate can tell; the second way to compile,
which PostgreSQL itself uses for every call that asks for no piece of
the match; the matches of a string one after another from a start,
with the replacement of every match and the first match of a batch
from a start, by PostgreSQL's rules of a start, of the next search and
of `N`; the budgets of a call and of a string, the crate's own bound of
work, which any engine inside a database needs to stay cancellable, as
PostgreSQL's own engine checks for interrupts inside a search; the
reading without regard to case by the cases its caller gives, which
any caller that wants PostgreSQL's answers for `~*` needs, as the
crate links no library of collations; and the classes of a collation
by the characters its caller gives, `Class`, `Classes` and
`Options::classes`, which any caller that wants PostgreSQL's answers
for `\w` under a collation needs, for the same reason. For the
constraints it changed one item and gained one: the first match's
answer may be given up, which `Captures::matched` gives as
`CallError::GaveUp`, as any caller of a bound under a collation whose
words go past ASCII meets; and `Classes::with_ascii`, a class given
over ASCII alone, for a caller that knows `alnum` only there. Beside
them the crate shrinks some backward automata and measures a pattern
that names a class, within its own bounds, and documents the stack its
calls take, with no item of its API. None names a word of 64 rows, a
mask, a setting or a table of the C API: the setting and its
thousands, the masks of the rows not finished and given up, the answers
kept packed, the turns of the step's loops, the pairs of a find and its
write, the description of a collation and the choice of the rows, the
pattern's characters and ASCII, the most ranges of a class and the scan
of a pattern's classes, stay in `tessera-capi` and the kernels.

The functions reach three parts outside this one. The subscript reaches
the C API of batch functions, `tessera/function.h`, by a flag, whose
promise is five arguments of a function's own, and the compiler of
expressions, `runtime/expr.c`, by the lookup of a call that sees the
subscript. The forms reach the compiler again by the count of a call's
arguments, one number that no flag or function changes and that the C
API, a call's `nargs` and a pointer to its arguments, does not bound;
and `regexp_like` with flags by the filter of a predicate of a column
and scalars. The flag and the count keep the compiler free of regular
expressions: it finds an implementation by the OID of a call's function
and reads its kind, an equivalent's casts and the flags of the C API,
and any function whose result is an array, or that takes six arguments,
can take them. The budget reaches the nodes' module, which defines the
setting beside the other one of this part.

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
- The forms of `regexp_replace` over the same family, against the
  core's interpreter a row at a time, at the default budget of a call:
  every match of `[0-9]+` over the short strings 0.542 of the cycles,
  some 1 765 a row for the whole case against 3 259; of `[^a-z]+` over
  the URLs 0.482, 6 229 against 12 909; of the literal `/photo/`, which
  one URL in twenty holds, 0.325, 483 against 1 487; the first word
  from the ninth character 0.854, 1 031 against 1 207; the second run
  of digits 0.560, 1 353 against 2 417. The flags `gi`, which the
  core's function then computed in both, took 1.002 against a control
  of 0.984. A pass of every match, its sizing or its write, costs the
  crate some 44 cycles a byte of the URLs and some 67 of the short
  strings, some 270 cycles a match beyond its bytes; the whole case is
  still about twice as fast as the core.
- The budget of a call costs the paths that were batch functions
  before it, against the same family before the budget: query 29's key
  1.006 of the cycles, `[0-9]+` over the short strings 1.024, the
  pattern the crate refuses 1.001, the filter of the host 1.054, three
  digits by `!~` 1.024 against a control of 1.012, `regexp_match` with
  two groups 1.045 and its piece 1.043. What it keeps is the steps
  charged string by string, the check for interrupts before each row's
  result, and the check of the stack's depth where an expression is
  evaluated; some 9 to 21 instructions a row are not explained. The
  setting read by its name, the size of each row's array summed, the
  rows not finished found by a walk of the word, and a check of the
  budget before each unit where the budget covers the work were cut;
  with them the same paths took 1.05 to 1.15 of their cycles (see "The
  budget of a call: a setting" and the design of pg-regex).
- Matching without regard to case over the same family, each case
  under a named collation, against the core's function a row at a time,
  at the default budget of a call: the filter of two words of the path
  by `~*` under `"C"` 0.104 of the cycles, some 163 a row for the whole
  case against 1 569, and under `pg_c_utf8` 0.105; query 29's pattern
  by `regexp_like` with `i` 0.057, 163 against 2 838; the word `PHOTO`
  by `~*` 0.117, 127 against 1 085; `regexp_match`'s piece with `i`
  0.045, 610 against 13 629; every run of what is not a letter replaced
  with `gi` 0.475, 6 170 against 12 990; `ſite1` under `pg_c_utf8`,
  whose cases differ in length in UTF-8, 0.151, and `Site1` 0.126.
- Against the same calls with regard to case, at the end: query 29's
  pattern 0.98 of the cycles, the replacement with `gi` 1.01, the piece
  0.99, `ſite1` 1.04 of `Site1`; but the filter of two words 1.32 and
  `PHOTO` 1.17. Folded, a word's literals are those of every case, which
  the crate searches as many literals in place of one or two. Alone,
  over the same strings and in the same steps, the filter of two words
  took 1.54 of the cycles a byte of its search with regard to case, 2.1
  times on the strings that match and 1.4 on the others, and `PHOTO`
  1.35. A pattern without regard
  to case compiles in 1.1 to 3.2 times the cycles of the same pattern
  with it, some 0.2 to 0.7 million cycles, once a pattern in a backend.
- Flags that Tessera leaves to the core, `regexp_like` with `ix`, took
  1.071 of the cycles of the core's interpreter and 1.087 of its
  instructions while a predicate's rows reset the scratch context after
  each row, and 0.998 and 1.000 once they reset it after a word's rows.
  The paths that were batch functions before stayed within their
  spread.
- Classes of characters over the same family, each case under a named
  collation, against the core's function a row at a time, at the
  default budget of a call: `\d+` replaced by `#` under `"C"` 0.411 of
  the cycles; the filter `!~ '[[:digit:]]{3}'` 0.272; every run of white
  space replaced by `\s+` with `g`, 0.469 under `"C"` and 0.473 under
  `pg_c_utf8`, whose `\s` holds Unicode's white space; the piece of
  `^(\w+)://(?:www\.)?[^/]+/(\w+)` as a grouping's key 0.065 under
  `"C"`, `pg_c_utf8` and `"und-x-icu"`; every run of `[^[:alpha:]]+`
  replaced 0.503 under `"C"`, 0.470 by the least counts, and 0.488
  under `pg_c_utf8`; the first word of strings of many scripts by
  `substring` with `^\W*(\w+)` 0.163 under `pg_c_utf8` and 0.250 under
  `"C"`. Against the same calls without a class at the end, their
  twins, the cases under `"C"` took 0.964 to 1.013 of the cycles, and
  those under `pg_c_utf8` or `"und-x-icu"` 0.975 to 1.009 of the same
  case under `"C"`; `^\W*(\w+)` under `pg_c_utf8` 0.630 of it under
  `"C"`, whose `\w` of ASCII walks past the words of other scripts. The
  patterns the crate refuses, all their rows the core's, took 1.001 and
  1.002 of their cycles, and a timed run gave 0.064 to 0.488 of the
  time by the median.
- Constraints over the same family, each case under a named
  collation but query 29's key, against the core's function a row at a
  time, at the default budget of a call, the medians of two rounds: the
  trim `^\s+|\s+$` with `g` over short padded strings 0.450 of the
  cycles, some 874 a row for the whole case against 1 943, and 0.455
  under `pg_c_utf8`; over padded URLs 0.604; the filter by `\yphoto\y`
  over URLs 0.094 under `"C"` and 0.106 under `pg_c_utf8`, which
  checks each URL's bytes; the same over strings of many scripts, none
  of which holds `photo`, 0.072, as the crate answers each by its search
  of `photo`; `(^|/)www\.` replaced 0.122; and query 29's key by `\A`
  and `\Z` 0.037. Against their twins at the end: the trim 2.527 of the
  cycles of `^\s+` then `\s+$` over the short strings and 4.548 over the
  URLs, as the replacement of every match searches each string twice,
  to size and to write, where each twin stops in a few steps;
  `\yphoto\y` 1.025 of `photo`, and under `pg_c_utf8` 1.114 of the same
  under `"C"`; over the strings of many scripts 1.038 of `photo`;
  `(^|/)www\.` 1.323 of `/www\.`; query 29's key 1.008 of the same key
  by `^` and `$`. Over the strings of many scripts `\y[0-9]+\y`, which
  has no literal the crate searches, so that the crate gives every
  string up, took 1.053 of the base's cycles, where the core's function
  computed every row too, some 77 cycles a row for the check and the
  call. The paths every call of the first match
  shares, the masks and the answers packed among them, took 0.990 to
  1.009 of the instructions of the cases the crate computed before, the
  cycles within their spread and the control's move.
- The crate alone, at the default, over the family's strings: no
  string given up, and one call a word of 64 strings, with regard to
  case and without it, and with classes; with constraints, no string
  given up but every one of the strings of many scripts by
  `\y[0-9]+\y` under `pg_c_utf8`.

## What we decided not to do

- **The other forms and functions of regular expressions**: the flags
  other than `g`, `i` and `c`, as `n`, `x`, `s` and `t`, and the
  options embedded in a pattern, as `(?i)`; and `regexp_count`,
  `regexp_instr`, `regexp_substr`, `regexp_matches`,
  `regexp_split_to_table` and `regexp_split_to_array`. Each needs
  answers or forms the crate does not give yet, and its own corpus of
  the core's answers. The functions that read the matches after the
  first can read them as the forms of `regexp_replace` do.
- **Matching without regard to case, and the classes of a collation,
  under ICU on PostgreSQL 18**, as above: its mapping and its test of a
  class need ICU linked into the kernels' module.
- **The classes kept for the collation in the cache**, as "The classes
  of a collation" says.
- **Collating elements and equivalence classes**, `[[.a.]]` and
  `[[=a=]]`, and a `[` as a plain member of a bracket expression: the
  crate refuses them, and the core's function computes their rows.
- **A bound read exactly beside a character past ASCII** under a
  collation whose words go past ASCII: the crate gives such strings up,
  and the core's function computes them, as "The strings given up past
  ASCII" says.
- **The full probe of `alnum` for a bound**, as "The class of words of
  a bound" says.
- **`ILIKE`**, a pattern of LIKE, not of a regular expression.
- **A replacement that names no group compiled without its groups**,
  as the core compiles it. It would take `(ab)+` in
  `regexp_replace(s, '(ab)+', '', 'g')`, which `Regex::new` refuses,
  but it changes the forms every `regexp_replace` takes and the cache's
  use of a replacement.
- **A call of the crate that answers only "matches"**, as above.
- **A subscript of an array that no batch function makes**, a slice,
  and a subscript that is not a constant, as above.
- **A clause of a regular expression checked by the Parquet source.**
  The reader would depend on `pg-regex`, which the contract's rule "The
  automata in one library" forbids.
- **A handle kept in the call of a batch function**, as above.
- **A check for interrupts inside a value**: the crate's calls have no
  place to stop and resume, and the budget of a call bounds them.
- **A count on x86-64**: the counts are of the M5 Pro, as the crate's
  were, and the default of the budget keeps half a second of the M5 Pro
  as the margin until the target is counted.

## Files

- `kernels/regexp.c`: the batch functions, their cache and its key's
  case, the reading of the flags, the table of cases and its builder by
  release, the scan of a pattern's classes and their builder by
  release, the two tries of an entry with classes, the scan of a bound
  and its class over ASCII alone, the check of the stack before
  compiling, the steps of a filter, a match, a piece and a replacement,
  the rows given up of every call given to the core's function,
  the forms of regexp_replace and their reading of the start and N, the
  reading of the budget, the calls of a word, the turns of the loops of
  interrupts, the check of an array's size, the rows of the core in a
  scratch context, and the check of builds with assertions.
- `kernels/internal.h`, `kernels/text.c`: the string helpers the text
  functions share.
- `kernels/int.c`, `kernels/Makefile`: the functions registered at the
  module's start, and the file built.
- `include/tessera/text.h`: the declarations of the entry points, the
  masks of the rows given up, the word of flags and the description of
  a collation with its table of classes.
- `include/tessera/runtime_loop.h`: the turn of a loop that checks for
  interrupts.
- `include/tessera/function.h`, `runtime/expr.c`,
  `include/tessera/expr.h`: the flag of a subscript and its promise of
  five arguments, the lookup of a call that takes a subscript of a
  flagged function's call, the count of a call's arguments, and the
  filter of a predicate of a column and scalars.
- `crates/tessera-capi/src/c/regex.rs`,
  `crates/tessera-capi/Cargo.toml`: the entry points, the check of the
  tables of cases and of classes, a compiled value's answers on the
  heap, the function of a word's outcomes that makes the masks and
  packs the answers kept, and the dependency on the crate.
- `crates/tessera-capi/src/c/regex/proofs.rs`: the proofs by Kani of
  that function, with their bounds.
- `nodes/module.c`: the settings of the rows before a pattern is
  compiled and of the budget of a call.
- `.github/entry-points.txt`: the classes of the entry points and the
  bound they rest on.
- `.github/workflows/ci.yml`, `.github/workflows/nightly.yml`: the test
  of allocations, the check of the crates that depend on the crate, and
  the locales of libc for English and Turkish made before the clusters
  of the suites and of the random queries.
- `docs/kernels.md`, `docs/function.md`, `docs/expr.md`,
  `docs/nodes.md`, `docs/limitations.md`, `docs/parquet.md`: the guides
  that name the functions, the forms and the flags, the entry points,
  the flag of a subscript, the calls and the predicates the compiler
  takes, the exception of memory, the settings, how the crate follows a
  collation's cases and classes, the check of the stack before
  compiling, and what PostgreSQL 18 leaves to the core.
- `tools/pg-regex-check/src/count.rs`,
  `tools/pg-regex-check/src/main.rs`: the count of compiling, the count
  of a filter's match split by the strings that match, and the count of
  every match, of the first match from a start, of a budget of a call
  and of a copy, over the strings of a file, with regard to case and
  without it by a file of cases that its command of cases writes, and
  by a file of classes that its command of classes writes.
- `tools/tessera-crosscheck/src/generate.rs`,
  `tools/tessera-crosscheck/src/ast.rs`,
  `tools/tessera-crosscheck/src/schema.rs`,
  `tools/tessera-crosscheck/README.md`: the functions, the forms and the
  flags in the random queries, the collations of the regular
  expressions and the Turkish one the setup makes, and the budget of a
  call in a session's settings.
- `bench/pg/regexp.sql`, `bench/pg/README.md`: the family of the
  counts, with its tables of runs of white space and of words of many
  scripts for the classes.
- `docs/benchmarks/README.md`: the list of the kept counts, those of
  this part among them.
- `openspec/specs/regexp-functions/contract.md`: the rules of the
  part's build.

## Tests

- `crates/tessera-capi/tests/text.rs`: the nine entry points over a
  word in the bytes form and as `Datum` values, rows not selected,
  `NULL` and compressed values, the second word of a mask, multibyte
  strings, a filter negated, a filter's pattern with `(www\.)?`,
  patterns with three groups and without groups, the bounds at their
  slots, refused patterns, a pattern that is not UTF-8, and a scratch
  area, a buffer and an array of bounds too short. The find from a
  start and its write from starts of 0, 1 and past the strings, for
  counts of 0, 1, 2 and past the count, a string of 64 `x` given up
  before the rows answered, and a write given another count than the
  find's, which fails and writes nothing past the buffer. Every call
  over a word within a budget that ends inside its third string, the
  rows from it not finished and taken again by a second pair of calls;
  a word whose sizing runs out after the batch's searches; the first
  match from a start within a budget that ends inside a later part.
  Without regard to case, `a_word_without_regard_to_case`: a table of
  the rules of `C` and one that pairs `é` with `É` and `i` with `İ`,
  query 29's pattern in capitals with `\1` and filters of capitals over
  strings of both cases; and `a_flag_or_a_table_refused`: a bit not
  defined, a description missing, too short or of a size alone, a
  count past the most, a table missing, out of order or holding a
  surrogate, each alone and two at a time, and a pattern refused for a
  character the table lacks. With classes, `a_word_with_classes`,
  `classes_refused` and `without_the_bit`: descriptions allocated to 24
  and to 44 bytes, the classes of `C` and classes that hold `é`, `٣` and
  U+00A0, a table not aligned, rows of the classes 9, 32 and
  `UINT32_MAX`, and each check of the table alone. With constraints,
  `regexp_calls_within_a_budget` and
  `regexp_from_a_start_given_up_and_not_finished` take a word whose
  rows given up lie before, between and after rows answered, by
  `\y(ph)oto\y` and classes whose `alnum` holds `é`: found and written,
  filtered, also negated, and matched; found from a start for `n` of 0,
  1 and 2; within budgets that end in a sizing, so that a row past the
  first row not finished is not finished and not given up;
  `a_sizing_that_ends_before_a_row_given_up`;
  `a_word_of_64_with_rows_given_up_late`, rows 37 and 62;
  `classes_refused` with the three errors of
  `TESS_REGEX_CLASSES_ASCII`; and the tests of too little room read the
  masks unchanged after a failed call. Under Miri too, with small
  patterns, as CI runs every test of the crate under Miri.
- `crates/tessera-capi/src/c/regex/proofs.rs`: the proofs by Kani of
  the function of a word's outcomes, `the_masks_of_a_word`,
  `the_answers_packed` and `only_its_word_is_written`, as CI runs them.
  The plain unit tests of the same function, `the_outcomes_of_a_word`,
  are in `crates/tessera-capi/src/c/regex.rs`.
- `crates/tessera-capi/tests/regexp_alloc.rs`: no allocation in a find
  and a write, in a find from a start and its write, for every match,
  the second and the first, nor in a filter and a match, with regard to
  case and without it and with classes, under `--cfg count_allocations`,
  as the crate's own test.
- `crates/tessera-capi/tests/regexp_stack.rs`: the deepest shapes a
  search found, compiled and called through the entry points, with the
  flag of case and without it, each on a thread 32 KiB below the
  crate's bound of the stack in a release build, and below 384 KiB
  where `cfg(debug_assertions)` stands for the workspace's dev profile.
- `test/installed/layouts.c`: the offsets and the size of
  `TessRegexCollation`'s fields, the codes of the classes and the bit
  `TESS_REGEX_CLASSES_ASCII`, as the spec draws them.
- `test/tessera_kernels_module_test.c` and
  `test/sql/kernels_module.sql`: the steps over a column of 200 rows,
  four words, until each pattern passes the setting's rows, against the
  core's functions: of `regexp_replace`; of each of its forms, with a
  string of 64 `x` given up in place and a long one given up
  compressed; of the five filters; of `regexp_match`, bare, with
  subscripts and as `substring`, with a pattern filtered past the
  setting's rows whose `regexp_match` then starts with the core's
  function; each function at a budget of 1, at a value that takes
  several calls a word and at the default, with a word whose searches
  spend the budget, a call a string and one more, and a word's results
  past a limit lowered for the test; the array's size past a limit
  lowered for the test, for the array and its subscripts, before a
  piece is made, in a word of one call and of several; then, with the
  bound lowered for the test, entries of every use made first and
  gaining their compiled values after, past the bound; and the counts
  of the cache: its memory within the bound, the patterns compiled and
  refused, the rows the crate computed, the strings given up and the
  calls a word took. The steps of `regexp_like` and `regexp_match` with
  flags that keep case, the subscript among them, and with `i`, against
  the core's functions of three arguments, and the counts of arguments
  they refuse. `tessera_test_kernels_module_regexp_case()`: each step
  without regard to case under `"C"`, `pg_c_utf8`, `"und-x-icu"` and a
  collation of libc for a language, with a pattern of ASCII and one
  holding `é` and `ſ`, each row against the core's function and the
  rows the crate computed by release; and the table of cases under each
  of them and a Turkish collation, for the characters of the crate's
  worlds of case, `i`, `I`, `ı`, `İ` and ASCII but U+0000, against the
  core's probe `regexp_like(d, c, 'iq')`, `q` reading the pattern as a
  quoted literal. `kernels_module.sql` also makes a database whose
  locale is libc's `tr_TR.UTF-8`, where the machine has it, and there
  compares `~*` of `i` and `I`, Tessera on and off, under its default
  collation and an explicit Turkish one, and checks both tables,
  printing nothing when it passes; with glibc's data `i` pairs with `I`
  under the default and with `İ` under the explicit one. Where
  `GITHUB_ACTIONS` is set and a locale is missing, the test fails
  rather than fall back, so that CI always tests libc's branch: a step
  of every job that runs the suites or the random queries makes
  `en_US.UTF-8` and `tr_TR.UTF-8` before its clusters, and the runner of
  macOS has both. The kernels' module keeps these counts in its
  production code and gives them, and lowers its limits, by functions
  of its library that the test module reaches with
  `load_external_function`, as no module of Tessera links another. So a
  fault that leaves rows to the core's function fails a test, which a
  comparison of results alone would not show.
  `tessera_test_kernels_module_regexp_classes()`: each step with
  classes under `"C"`, `pg_c_utf8`, `pg_unicode_fast`, `"und-x-icu"` and
  a collation of libc, the rows of `\d+`, `\s+`,
  `^[^[:alpha:]]*([[:upper:]][[:lower:]]+)` and `\w+` against the
  core's function and the
  rows the crate computed by release; every character of each of the
  nine classes the builder makes against the core's whole class; the
  tries of an entry, `[:alpha:]x` taken at the first try with no probe;
  and a cancel at the first and at the last turn of a probe, then the
  same call, the counts of the cache as after one compiling.
  `tessera_test_kernels_module_regexp_stack()`: a compiling with the
  stack's base put past `max_stack_depth` raises 54001, the entry kept
  without a value, and compiles once the base is restored.
  `tessera_test_kernels_module_regexp_constraints()`: the rows of
  `^\s+|\s+$`, `(^|/)[a-z]+`, `\y\w+\y`, `\y[a-z]+\y` and `\yphoto\y`
  under `"C"` and `pg_c_utf8` against the core's function, the rows the
  crate computed, and the strings given up counted. The probe's tries
  gain a bound alone under `pg_c_utf8` and under `"C"`, one turn each,
  and `\y\d+` under `pg_c_utf8`, the turns of the probe of `digit` and
  one more, each taken, with the rows the crate computed apart from
  those given up.
- `test/sql/types.sql`, over a table's `Datum` values, and
  `test/sql/source_scan.sql`, over the test source's bytes form: the
  spec's scenarios, Tessera on against off; many patterns in turns in a
  session; a pattern given by a parameter that changes between
  executions, and flags given by one, `g` then `i`; a long compressed
  value; `char(n)`, `SIMILAR TO`, `~ ANY`, and filters under `NOT`, `OR`
  and `CASE`; subscripts left to the core; the forms' starts and counts,
  the core's errors of the forms, and strings past the crate's budget of
  work; the setting of a call's budget, its values, and every function
  at 1, at a value that takes several calls a word and at the default.
  The forms with flags of `regexp_like` and `regexp_match`, flags that
  keep case, the core's errors of `g` and `z`, and flags left to the
  core. Matching without regard to case under `"C"`, `"POSIX"`,
  `ucs_basic`, the database's default collation, `pg_c_utf8`,
  `"und-x-icu"` and the collations of libc for a language and Turkish
  that the suite makes, or `C.UTF-8` where a machine lacks one: each
  query's output says only that both modes agree, so the expected files
  do not depend on which was made, and the counts of the crate's rows
  are read under `"C"` and `pg_c_utf8` alone, the same on every machine.
  The classes under the same collations and `pg_unicode_fast`, the
  counts of the crate's rows read under `"C"` and `pg_c_utf8` alone. A
  filter left to the core over compressed strings of more than 1 MiB,
  which resets the scratch context of a predicate at the row. The suites
  set the setting of the rows before compiling to 1 and compute each
  pattern over a first batch before the rows under test, so that the
  crate computes those rows and the check of builds with assertions
  compares them, and they show that the crate computed rows; some cases
  keep the default and show the core's function computing the first
  rows.
- `test/sql/interrupt_loops.sql`: the turns of the four loops counted
  for a replacement, a filter and a match, and for a value unpacked as
  a column of one row; a cancel marked at the turn before a word's
  find, which ends the query before its write; at the turn before a
  row's result, which ends it before the next; at the turn before a
  compressed value is unpacked; and at the turn before a row of the
  core of `regexp_replace(s, 'x', '-', 2147483647)`, whose function
  checks nothing, which ends it before the next row of the core.
- `test/sql/parquet.sql`: the functions, the forms and the classes among
  those of a Parquet column; `test/sql/coverage.sql`: `t ~ '^name 1'`,
  `~*`, a subscript, `substring`, a call with `g`, a call of six
  arguments, `regexp_like` with flags and `(regexp_match(t, p, 'i'))[1]`
  in batches, and a slice and a subscript of an array that no batch
  function makes by the core.
- `test/tessera_expr_test.c`, through `test/sql/expr.sql`: the filter
  of a predicate of three arguments, alone, with a `NULL` scalar, under
  `OR` and `NOT`, and the shapes it refuses: a column after a scalar, a
  second column, a column of another relation and seven arguments.
- `tools/tessera-crosscheck`: its runs with Tessera on set the setting
  of the rows before compiling to 1 and draw `regexp_replace` with
  patterns of the crate's forms, one it refuses, and replacements with
  and without references to groups, also with flags, with a start and
  with a start and `N`; the filters, `SIMILAR
  TO` and `NOT SIMILAR TO` in conditions; and `regexp_match`, its
  subscripts and `substring` in outputs and under `IS NULL`, with
  patterns only a filter takes among them; `~*` and `!~*`,
  `regexp_like` and `regexp_match` with the flags `i`, `c`, `ic`, `ci`
  and `g`, and `regexp_replace` with `i`, `gi`, `ig`, `c` and `gx`,
  with patterns in capitals and with `i`, `I`, `ı`, `İ` and `ſ`, under
  `C`, `pg_c_utf8`, a collation of libc for a language, `und-x-icu` and
  a Turkish collation of libc; patterns with classes, `\s+`, `\w+`,
  `\D`, `[[:alpha:]]+`, `[^[:alnum:]]`, `[\w.-]+` and `[[:upper:]]`, in
  its replacements, matches and filters, `***:\d+` as the pattern left
  to the core, and the characters U+00A0, `٣`, `Ⅷ`, U+3000 and `𝟘`
  among its strings; half of its sessions set the budget of a
  call to 1 or 2, so that strings given up and words in several calls
  meet the core's results, in the random queries of CI and of the
  nights.
- `tools/tessera-crosscheck/src/generate.rs`,
  `constraint_patterns_are_drawn`: seven patterns of constraints,
  `^ +| +$`, `(^|p)p`, `e(,|$)`, `^a|e$`, `\yapp`, `\m[a-z]+\M` and
  `(?:^a)*p`, drawn in `regexp_replace`, the matches and the filters,
  each under each collation of the regular expressions.
- `tools/pg-regex-check`: its own tests of the count over the strings
  of a file, of the count split by the match, of the counts of every
  match and of the first match from a start within a budget, of a
  filter's steps without regard to case by a file of cases, and of a
  compiling by a file of classes after a first try with none.
- The check of every row in builds with assertions, over all of these.

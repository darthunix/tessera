# Kernels from C

The Rust kernels, those of any engine in `relkernels` and PostgreSQL's
in `tessera-kernels`, reach C through `tessera-capi`, a static library
(`target/<profile>/libtessera_capi.a`) declared in
`include/tessera/kernels.h`. An entry point reads a column as the batch
contract's `TessDatumColumn` (Datum values and NULL flags), reads or
narrows `TessRowMask` bitmaps, and returns a `TessStatusCode` that it
also stores in the caller's `TessStatus`. It never raises `ERROR`:
PostgreSQL's error mechanism jumps over stack frames, and Rust frames
must unwind, so the caller reports the status after the call returns.

That holds for these entry points, not for the batch functions of the
registry (`TessFunction.evaluate`, `tessera/function.h`) that the
`tessera_kernels` module builds on them in C. Those raise the errors the
PostgreSQL function they implement raises, as `function.h` promises: the
Rust kernels' errors come back in the status and the wrapper reports them,
and for the rows the kernels leave (a value of a type or size they do not
take) the wrapper calls the core's function, which raises `ERROR` itself.
A consumer treats `evaluate` as a call that may raise. Its scratch, past
a size on its stack that a batch of 64 rows never reaches, is allocated in
the current memory context and goes with it.

The same library exports the hash table of joins and grouping, declared
in `include/tessera/table.h` and described in the capability
[hash-table](../openspec/specs/hash-table/design.md): its calls take a
region of memory the caller owns and follow the same status rules.

## Calling an entry point

```c
#include "tessera/kernels.h"

TessStatus	status = TESS_STRUCT_INITIALIZER(TessStatus);
TessDatumColumn column = TESS_STRUCT_INITIALIZER(TessDatumColumn);

batch->ops->get_datum_column(batch, attno, &batch->rows,
                             TESS_COLUMN_FOR_FILTER, &column);
if (tess_int4_filter(&column, NULL, &batch->rows, TESS_CMP_GT, 0,
                     &status) != TESS_OK)
    ereport(ERROR,
            (errcode(MAKE_SQLSTATE(status.sqlstate[0], status.sqlstate[1],
                                   status.sqlstate[2], status.sqlstate[3],
                                   status.sqlstate[4])),
             errmsg("%s", status.message)));
```

`tess_kernels_abi_version()` must equal `TESS_KERNELS_ABI_VERSION` of the
header the caller was compiled with, and `tess_kernels_probe()` returns the
sizes and offsets the library was built with. `tessera/kernels_layout.h`
compares them, with the table, sort and spill probes, against the headers
in `tess_kernels_layout_matches()`; the `tessera_kernels` module runs it
when it loads and refuses a library built from another source tree with
"incompatible Tessera kernels library layout".

## Readiness: the `prepared` mask

Kernels read whole 64-row words on their vector paths, so they must know
which rows are initialized: `prepared` is the mask of the rows that are, and
`NULL` says the whole column is. Rows a kernel selects must lie within
`prepared`; otherwise the call fails with `TESS_ERROR_INVALID_ARGUMENT`
before reading them. A NULL row within `prepared` holds a placeholder value,
as PostgreSQL slots provide. With a mask, a word is taken by the vector path
only when every one of its 64 rows is prepared; other words go row by row
with a readiness check per row, about three times the instructions. The
batch contract (`tessera/batch.h`) has Tessera's providers initialize whole
columns, so the consumers pass `NULL`; the mask is for a provider that
declares uninitialized rows.

## Ownership and aliasing

Entry points borrow everything and own nothing: no buffer is retained,
freed, or allocated (the table's region is the caller's too, handed to
every call). Within one call, a mutable argument (the mask a filter
narrows, a result array, a result mask) must not overlap `prepared`, the
column's arrays, or another mutable argument, and the column must not
change. Every mask carries the column's row count and has no bits set
beyond it on entry, result masks included (their row bits may hold
anything); a violated rule is an error, not undefined behavior, wherever the
library can detect it (dimensions, null pointers, padding bits), and
undefined behavior where it cannot (overlap, dangling pointers).

Two entry points are exceptions: `tess_regex_compile` and
`tess_regex_compile_filter` (see Text below) return a compiled pattern
that the caller owns until it gives it to `tess_regex_free`. It is
memory of Rust's allocator, outside PostgreSQL's memory contexts, kept
between calls, and Rust's allocator aborts the process when memory runs
out, where `palloc` raises an error; a bound of 4 000 bytes on the
pattern and the replacement and the crate's limits bound what compiling
asks. The calls over a word that use the compiled pattern take no
memory when they succeed.

## Calls in pieces

Most entry points do work that their arguments bound: a batch, a chunk,
a page. A call over a whole input instead, such as the passes over a
hash table of `tessera/table.h`, is a call in pieces, so that a cancel
does not wait for its end. It takes, before its status, a state of the
words its header names, the address of PostgreSQL's
`InterruptPending` (or `NULL` for none) and `done`. A call does bounded
pieces until the work is done, and writes `true` to `done`; or, after a
piece that leaves work, it reads the flag, and if the flag is set it
writes `false` and returns, and the caller checks for interrupts and
calls again. A call with no interrupt pending does all its work at once,
as a call that is not in pieces does.

The state is the caller's memory, like every buffer: zeroed before the
first call, passed unchanged to every call of the work, opaque, and
freed when the work is done or abandoned. A count of words other than
the header's fails before any word is read, and a state that no call
wrote fails or ends the work within a bounded count of pieces. The
kernels read the flag only through the pointer, by a volatile read after
a piece, never write it and never keep it; they still never call
PostgreSQL, so the `ERROR` of a cancel comes from the caller's check.
The caller runs every such call through `tess_loop_pieces`
(`tessera/runtime_loop.h`), which takes a turn of its loop before every
call, the first too, calls again while `done` is false, and checks for
interrupts once more after the last call, so that a cancel that came
during the last piece is raised before the work that follows. After a
call that fails, `done` holds nothing the caller may read, and the work
starts again only from a zeroed state.

## Errors and panics

| Code | SQLSTATE | Meaning |
|---|---|---|
| `TESS_OK` | empty | Success; `message` is empty. |
| `TESS_ERROR_INVALID_ARGUMENT` | `XX000` | Dimensions, pointers, masks or the operation are invalid, or a selected row is unprepared. |
| `TESS_ERROR_INTEGER_OUT_OF_RANGE` | `22003` | An int4 or int8 result does not fit (`integer out of range`, `bigint out of range`). |
| `TESS_ERROR_DIVISION_BY_ZERO` | `22012` | A zero divisor. |
| `TESS_ERROR_PANIC` | `XX000` | A Rust panic was caught; `message` holds its text. |
| `TESS_ERROR_DATA_EXCEPTION` | the function's | Another error of a batch function, as the function it implements raises it (`22011` `negative substring length not allowed`). |
| `TESS_ERROR_DATA_CORRUPTED` | `XX001` | Spilled bytes read back fail their checks (a block's header, a packed body, a chunk of columns): a damaged temporary file. |

One function, `tessera_kernels::error::classify`, tells the errors with an
SQLSTATE of their own (the kernels' arithmetic, calendar and text errors,
which share the trait `SqlError`, and an error of `relspill` of the kind
`relspill::Kind::Damaged`) from every other error, which is a misuse of
the call, the caller's bug, and comes back as `TESS_ERROR_INVALID_ARGUMENT`
with `XX000`.

A `NULL` or undersized status (its `struct_size` below
`TESS_STATUS_MIN_SIZE`) is left alone; the return value still carries the
code. Messages longer than the buffer are cut on a character boundary.

After a failure the mutable outputs of the call are unspecified: a mask
partly narrowed by a filter, a result array partly written. The caller must
not use them; in practice it raises `ERROR`, which discards the batch.
Results returned through plain pointers (an aggregate's value) are written
only on success.

A panic inside a kernel is caught at the entry point and reported as
`TESS_ERROR_PANIC`; the library keeps no state across calls, so later calls
work normally. `tess_kernels_test_panic()` raises one on purpose, and the C
test module `test/tessera_kernels_test.c` calls it with both the debug and
the release library to verify that the linked library unwinds rather than
aborts. The library never calls PostgreSQL, so an `ERROR` cannot arise
inside a kernel.

## Entry points

- `tess_int4_filter(column, prepared, rows, op, scalar, status)`: keep in
  `rows` the selected rows whose non-NULL value satisfies `value op scalar`;
  NULL never satisfies a comparison.
- `tess_int4_compare_columns(left, left_prepared, right, right_prepared,
  rows, op, status)`: keep in `rows` the selected rows where both columns
  are non-NULL and `left op right`, each column read with its own
  readiness; `tess_int8_compare_columns` compares two int8 columns alike.
- `tess_int4_sum(column, prepared, rows, isnull, sum, status)`: the int8
  sum of the selected non-NULL values, NULL without any; one batch's sum
  cannot overflow, the caller checks the running total across batches.
- `tess_int4_min` and `tess_int4_max(column, prepared, rows, isnull, value,
  status)`: the least or greatest selected non-NULL value, NULL without any.
- `tess_int4_arith_scalar(op, column, scalar, prepared, rows, values,
  non_nulls, status)`, `tess_int4_arith_scalar_left(op, scalar, column, …)`
  and `tess_int4_arith_columns(op, left, left_prepared, right,
  right_prepared, rows, values, non_nulls, status)`: `+`, `-`, `*`, `/`
  and `%` with PostgreSQL's semantics into a dense int4 result. For every
  word with selected rows, `non_nulls` receives the selected rows whose
  operands are non-NULL and `values` their results; other rows of `values`,
  the NULL ones too, are unspecified and may keep what they held, and words
  without selected rows get a cleared `non_nulls` word. A kernel that reads
  `values` next loads the slots of NULL rows too, so its buffer is zeroed
  when it is allocated. Overflow reports `22003`, a zero divisor `22012`;
  `MIN / -1` is out of range and `x % -1` is 0. A row with a NULL operand
  never fails, whatever the other operand holds (`2147483647 + NULL` is
  NULL): the row path computes it from the pair (0, 1), the whole-word path
  masks its lanes out of the checks.
- `tess_int2_arith_scalar`, `tess_int2_arith_scalar_left` and
  `tess_int2_arith_columns`, with the arguments of the int4 ones: the
  smallint arithmetic, over int4 lanes that hold smallints, into a dense
  int4 result within the smallint range (`relkernels::smallint`). A
  result past it reports `22003` "smallint out of range"; each row's
  operation and its check are one step, and the vector code of a whole
  word flags a lane past the range as it flags an overflow, so the call
  fails with the error of the first row that fails, a range error or a
  zero divisor, as the core does. The operands must be smallints, but
  for `x + 0`, the cast `int2(int4)`, whose `x` may be any int4.
- `tess_int4_hash(column, prepared, rows, nulls, hashes, valid, status)`
  and `tess_int4_hash_next(column, prepared, nulls, hashes, valid, status)`:
  the 32-bit key hashes of pg_batch (`murmurhash32`, further keys folded in
  with `hash_combine` in call order). The first key takes the selection and
  sets `valid`; each next key takes `valid` as its selection and narrows
  it, never reading a rejected row. `TESS_NULL_KEYS_REJECT` drops a row
  with a NULL key (joins); `TESS_NULL_KEYS_GROUP` hashes NULL as one fixed
  key (grouping). `hashes` has the batch's row count and is initialized, to
  any contents; rows outside `valid` are unspecified.

The int8 family reads a column whose Datums hold an int8, the whole word
as `DatumGetInt64`, with int64 scalars, values and results; an int8 is its
Datum, so an int8 result column is a Datum column. The two families share
every driver in `relkernels::int`, generic over the lane type (the
choice between whole words and rows, the row loops, the loops over whole
words); each keeps its lane: the Datum's reading, the operations with
their error, and the vector code of a whole word, whose lanes and gaps
differ (plan 4.25):

- `tess_int8_filter(column, prepared, rows, op, scalar, status)`: as
  `tess_int4_filter` over int8 values.
- `tess_count(column, prepared, rows, count, status)`: the number of
  selected non-NULL rows of a column of any type, from its NULL flags
  alone; a count needs no width.
- `tess_int8_min` and `tess_int8_max(column, prepared, rows, isnull, value,
  status)`: the least or greatest selected non-NULL int8 value, NULL
  without any. There is no `tess_int8_sum`: PostgreSQL sums bigint into
  numeric.
- `tess_int8_arith_scalar`, `tess_int8_arith_scalar_left` and
  `tess_int8_arith_columns`: as the int4 ones into a dense int8 result,
  overflow reported as `22003` with `bigint out of range`.
- `tess_int8_hash(column, prepared, rows, nulls, hashes, valid, status)`
  and `tess_int8_hash_next(column, prepared, nulls, hashes, valid,
  status)`: as the int4 hashes, with the value folded to 32 bits as
  PostgreSQL's `hashint8` folds it (the low half xor the high half, the
  high half inverted for a negative value) before `murmurhash32`. An int8
  inside the int4 range hashes exactly like the int4 of the same value, so
  the two families chain in any order and an int4 key and an int8 key of
  one join share a table; equal hashes never prove int8 keys equal.
- `tess_int4_to_int8(column, prepared, rows, values, non_nulls, status)`:
  the selected int4 values widened into int8 Datums, with the output
  contract of the arithmetic; the cast `int8(int4)` as a kernel, so that a
  chain over an int4 column continues with the int8 operators.
- `tess_int8_to_int4(column, prepared, rows, values, non_nulls, status)`:
  the selected int8 values narrowed into int32 values, with the same
  output contract; a selected value outside the int4 range fails with
  22003, "integer out of range", as the cast `int4(bigint)` does. It
  serves an explicit cast only, row by row: the functions over an int4 and
  an int8 widen instead ([function.md](function.md)).

## Sets

`x IN (…)` and `x NOT IN (…)` of integer constants
(`relkernels::set`, declared in `kernels.h`) take the constants once
a plan, in the value's width, sorted in increasing order without repeats:

- `tess_int4_in_set(column, prepared, keys, nkeys, rows, found, present,
  status)`: of the selected rows, `found` gets those whose int4 value one
  of the int32 keys equals and `present` those whose value is not NULL;
  every row bit of both is written. int2, date and bool words are read as
  their int4; a key beyond the int4 range equals no value and is left out
  by the caller.
- `tess_int8_in_set(…)`: the same over int8 values with int64 keys, for
  int8, timestamp, timestamptz, time and money words.

The caller makes IN and NOT IN, and their NULLs, of the two masks. A full
word of at least a dozen selected rows is compared with vector code while
the keys are few: a pass of 32 int4 or 16 int8 lanes stays in registers
while each key goes by, up to 64 int4 or 16 int8 keys. A vector holds
four int4 lanes or two int8 ones on NEON, and eight or four on AVX2; a
pass is eight vectors on NEON and four on AVX2, which has half as many
registers. Beyond these bounds halving costs a row less. Every other word
is read at its selected rows: up to 16 keys compared all, without a branch
a key; more searched by halving. A step of halving picks the half as data
on AArch64, so that a row costs the same whatever its value, and is a
branch on x86-64, where a choice made as data cost more cycles in the
benchmark, whose values the predictor learns. Over 2 M rows an int4 `IN`
of 2 to 100 constants costs 1.02 to 1.35 times a single comparison, and
runs 0.20 to 0.28 of the core's time.

## Decimals

`tessera/decimal.h` declares the kernels of decimals: numeric values of at
most 18 digits as an int64 at their display scale
(`relkernels::decimal`). They read a numeric Datum in place, from a
varlena of either header (a compressed or external one is not read), and
refuse what is not a decimal: NaN, an infinity, a display scale past 18, a
value of more than 18 digits; such a row is left to the caller, which
takes it by the core's function. They read the selected rows alone, so a
selected row's NULL flag and non-NULL value must be initialized, and a
column's decimal side (`TessDatumColumn.decimal_rows`, see
[batch.md](batch.md)) is read as decimals. An argument (`TessDecimalArg`)
is a column or, without one, a scalar numeric.

- `tess_decimal_filter(op, left, right, rows, rest, status)`: narrow `rows`
  to the rows where the comparison (`TessCompareOp`) of two decimals holds,
  in `numeric_cmp`'s exact order; a row with a NULL leaves, a row whose
  arguments are not both decimals leaves too and is set in `rest`.
- `tess_decimal_compute(op, left, right, rows, scale, values, scales,
  non_nulls, decimals, rest, status)`: `+`, `-`, `*` (`right` of them),
  negation and `abs`: each row of `non_nulls` not in `rest` gets its exact
  result's value and scale (the larger for `+` and `-`, the sum for `*`, up
  to 36), a result at `scale` also its bit in `decimals`; an argument that
  is not a decimal, or a result past 18 digits, is left in `rest`.
- `tess_decimal_to_int4` and `tess_decimal_to_int8(arg, rows, values,
  non_nulls, rest, status)`: the casts, rounding half away from zero; a
  value outside the int4 range is left in `rest`, where the core raises
  its error.
- `tess_decimal_read(column, rows, scale, values, scales, decimals,
  status)`: a column's decimals into `values` (a Datum holding the int64,
  the other rows' Datums copied) with their bits: of one scale (`*scale`,
  the first decimal's when -1) when `scales` is NULL, else every one with
  its scale in `scales`.
- `tess_decimal_sum(column, rows, sum, rest, status)`: the rows' decimals
  added to a running sum (`TessDecimalSum`: an int128 at the largest scale
  met, below 10^36, and a count), an int4 or int8 column's integers of
  any size among them at scale 0; a row that is neither, or that would
  take the sum to the bound, is left in `rest`.
- `tess_decimal_write(values, scales, scale, rows, space, len, used,
  status)`: each row's decimal replaced by the pointer to its numeric,
  written as `make_result` writes it into `space` at MAXALIGN'd offsets;
  `tess_decimal_read_datum` and `tess_decimal_write_datum` read and write
  one numeric.

The functions of numeric (`kernels/numeric.c`) call them for a batch at a
time and take the rows they leave by the core's functions; the batch of a
heap scan reads a shared column's decimals, the aggregate node sums and
reads its argument's, and the expression compiler reads a constant's scale
and writes the numerics of a chain's decimals, through `TessKernelOps`.
A call costs about 10 ns besides its rows, so the callers make one a batch.

The sums of integers take every value at scale 0, one of 19 digits too.
An int4 or int8 column hands each word's values over in bulk, which add
as an `i128`; a value of 19 digits taken alone, as after a word refused
at the bound or for a group past a word's 16, is a term of its own
kind, `Term::Integer`, so that a grouping whose keys follow one another
does not send its rows to `numeric_add`, while a shorter one stays a
`Decimal` at scale 0. No `Decimal` holds 19 digits: the rescaling, the
comparisons and the writing of numeric rest on 18. Every integer as the
new term was refused: each place that takes a decimal of scale 0 would
need its arm on the path of 18 digits too. The
bound stays 10^36 and the state is the decimals', where the core keeps
a state of its own for bigint: integers reach the bound only after some
10^17 rows of the largest values, and a second range would give the
partial format two meanings. A magnitude is compared with the bound by
`unsigned_abs`, since a bulk sum rescaled to scale 18 can land exactly
on `i128::MIN`. A sum counts its rows within an int64's most
(`SUM_COUNT_MOST`), as C keeps the count: a state past it is refused on
the way in, a term or a sum that would count past it goes to the rest,
and the aggregate node adds its own counts by one function that fails
with 22003 "bigint out of range". Proofs by Kani
(`crates/relkernels/src/decimal/proofs.rs` and
`crates/tessera-kernels/src/decimal_state/proofs.rs`) show the arithmetic
of the integer terms for every state the entry points let in; property
tests compare both loops with a model that adds row by row, and start
from states near the bound, which no query of integers reaches.

## Calendar

`tessera/calendar.h` declares the kernels of dates and timestamps
(`tessera_kernels::calendar`) the date functions of `kernels/date.c` call,
a batch a call: a date is an int4 Datum, a timestamp an int8 Datum, an
interval a pointer to the core's `Interval`, and an argument
(`TessCalendarArg`) a column or a scalar. The Julian day routines are the
core's arithmetic (`date2j`, `j2date`, `j2day`, `date2isoweek`,
`date2isoyear`), tested against another derivation on every day of the
first three million and the last two million and a million between. A
call fails where the core raises, with `TESS_ERROR_DATA_EXCEPTION`,
SQLSTATE 22008 and the core's message, at the first row the core would.

- `tess_date_arith(op, left, right, rows, values, non_nulls, status)`: a
  date plus or minus days, the days between dates.
- `tess_date_to_timestamp` and `tess_timestamp_to_date(arg, rows, values,
  non_nulls, status)`: the casts.
- `tess_date_timestamp_filter(column, prepared, rows, op, timestamp,
  status)`: the selected dates where `date op timestamp`, as
  `date_cmp_timestamp` orders them: the timestamp becomes once an operator
  and a bound in days (`calendar::date_bound`), and the int4 filter
  narrows `rows`. A Kani proof checks the bound against the core's
  comparison for every date, day, time of day and operator.
- `tess_timestamp_trunc(unit, arg, rows, values, non_nulls, status)`:
  `date_trunc` of a timestamp; `tess_timestamp_trunc_local(unit, locals,
  rows, values, days, rest, status)` the same over local times, a unit of a
  day and above giving the Julian day of the period's first day for the
  caller to find its midnight in its zone.
- `tess_timestamp_add_interval` and `tess_date_add_interval(minus, left,
  right, rows, values, non_nulls, status)`: an interval added as
  `timestamp_pl_interval` adds it, months clamped to the month's last day,
  then days, then microseconds.
- `tess_date_extract` and `tess_timestamp_extract(field, arg, rows, values,
  scales, non_nulls, rest, status)`: the fields of `extract`, each a value
  at a scale (6 for seconds, 3 for milliseconds, else 0), an infinite value
  left in `rest`.

The session's time zone stays in C: the local times of a timestamptz, the
midnights of local days (both kept in caches of the process), the unit
names and the rows the kernels leave.

## Text

`tessera/text.h` declares the kernels of strings (`relkernels::text`)
the text functions of `kernels/text.c` call, a batch a call. A string
argument is a `TessTextArg`: a column of `Datum` values, a column in the
bytes form of `tessera/batch.h`, or a scalar. A string is read in place
behind its Datum, a varlena of either header, or from the bytes form,
where every string is in place; a compressed or external value the
kernels leave in `rest`, and the caller detoasts it for its row and calls
again with a column of that one row, so no batch holds more than one
detoasted value. Each entry point has a loop for each form of each
argument, and the logic of a function is the same for all of them.
Characters count as the database encoding counts them (`TessTextChars`: a
byte each, or UTF-8 by its lead bytes).

The text functions read their string columns in the bytes form where the
expression gives it (`TESS_FUNCTION_BYTES`, [function.md](function.md)).
A row of the form they hand to the core's function, for a pattern with
`_`, an escape or more pieces than the matcher holds, or for the
characters of a multibyte encoding other than UTF-8, gets a value made
from its bytes in the call's context, a header and the bytes, which
passed their column's rule; it is freed after the row, as a detoasted
copy is. A Datum goes to the core's function as it is, which detoasts as
much of it as it needs. A row whose other argument is compressed or
stored apart is compared again by the kernels over that one row, the
value detoasted and the other side's made from its bytes.

- `tess_text_compare(equal, bpchar, left, right, rows, rest, status)`:
  equality or inequality of text, or of bpchar without trailing spaces;
  a bpchar scalar is trimmed once a call, and each value compared by
  its first bytes, its rest looked at for spaces only when they match
  (TPC-H Q19 and Q12 take 14 % to 19 % less, see
  [2026-11-02-bpchar-constant-compare](benchmarks/2026-11-02-bpchar-constant-compare/README.md)).
- `tess_text_starts_with(column, prefix, len, rows, rest, status)` and
  `tess_text_like(column, pattern, len, negate, rows, rest, simple,
  status)`: a prefix, and a LIKE pattern of literals and `%` matched by its
  pieces; `*simple` false for a pattern with `_` or an escape, which the
  core's function matches. The pieces at the start and at the end compare
  at one place. Each of the first four non-empty inner pieces is found
  by a searcher of `memchr::memmem` made once a call: over a string long
  enough for its vectors, 17 bytes on AArch64, it looks for a pair of
  the piece's rare bytes and compares the piece only where both are
  found; over a shorter string it takes Rabin-Karp, and a piece of one
  byte `memchr`. The searchers are boxed and made only for a pattern that
  has an inner piece, so that a prefix, a suffix or an exact pattern
  costs no more than without them. A piece past the fourth is found by
  `memchr` of its first byte, which matched the C library's
  `memchr` where the standard library's search was 9 % slower on `LIKE
  '%12%'`. Against that search for every piece, TPC-H query 13's `NOT
  LIKE '%special%requests%'` took 0.42 of the cycles and query 13 itself
  0.69 of its time, ClickBench's Q21, `URL LIKE '%google%'`, 0.70 of its
  cycles; strings of 8 to 16 bytes, by Rabin-Karp, take 25 % fewer cycles
  though 12 % more instructions, a searcher made once a call. The two
  other ways counted,
  `memmem::find` a row, which makes a searcher for each string past 64
  bytes, and `memchr` of a piece's rarest byte, lost on most cases or
  gained on one (see
  [2026-11-28-like-substring-search](benchmarks/2026-11-28-like-substring-search/README.md)).
- `tess_text_lengths(length, chars, column, rows, values, non_nulls, rest,
  status)`: characters, a bpchar's characters, or bytes.
- `tess_text_pieces(piece, first, second, has_second, chars, column, rows,
  starts, lengths, non_nulls, rest, status)`: the bounds of `substring`,
  `left`, `right` and the trims, which the caller copies; a substring of
  negative length fails with 22011 at the first row without NULL.
- `tess_text_sort_words(column, rows, words, non_nulls, rest, status)`:
  a string's sort word, its first eight bytes as a big-endian integer,
  padded with zero bytes, its top bit flipped, so that words compare as
  signed integers as the strings' starts do as unsigned bytes; equal
  words order by the bytes after the eighth and then by length. A proof
  by Kani shows that order is the strings' unsigned bytes', for strings
  of up to 16 bytes (`text/proofs.rs`).

`regexp_replace(text, text, text)`, and the filters and the matches of
regular expressions, are computed by the crate `pg-regex` through nine
more entry points, which `kernels/regexp.c` calls a word of 64 rows at a
time:

- `tess_regex_compile(pattern, pattern_len, replacement,
  replacement_len, flags, collation, regex, memory, status)`: the
  pattern and the replacement compiled into `*regex`, owned by the
  caller, and the bytes it holds into `*memory`; a NULL `*regex` when
  either is longer than 4 000 bytes or is not UTF-8, or the crate
  refuses the pattern. It allocates, as "Ownership and aliasing" says.
  `flags` holds `TESS_REGEX_CASE_INSENSITIVE` to read the pattern
  without regard to case by the table of cases of `collation`, a
  `TessRegexCollation`: rows of a character, its lower case and its
  upper case, at most `TESS_REGEX_CASES_MAX`, ascending strictly by the
  character, and a pattern that needs a character the rows lack
  refused. It holds `TESS_REGEX_CLASSES` to read the pattern's classes,
  as `\d` and `[:alpha:]`, by the table of classes of `collation`:
  rows of a class, `TESS_REGEX_CLASS_ALNUM` to `TESS_REGEX_CLASS_UPPER`,
  and the first and the last character of a range of it, at most
  `TESS_REGEX_CLASS_ROWS_MAX`, ascending by the class and then by the
  first character, the ranges of a class apart, and the word `given`, a
  bit for each class the rows give; a pattern that names a class
  `given` lacks is refused. It holds `TESS_REGEX_CLASSES_ASCII` too
  where the table gives `alnum` over U+0000 to U+007F alone: the crate
  reads it for the bounds of a word alone, and refuses a pattern that
  reads it past ASCII, as `\w` does; the bit without
  `TESS_REGEX_CLASSES`, without `alnum` in `given`, or with a row of
  `alnum` past U+007F fails the call, and the description has no field
  of it. Each table is read only while compiling.
  Without `TESS_REGEX_CLASSES` no field after `ncases` is read, and a
  pattern that names a class whose characters depend on the collation
  is refused; without a bit, `collation` is not read and may be NULL.
  Another bit; with a bit a `collation` that is NULL, not aligned or
  smaller than `TESS_REGEX_COLLATION_MIN_SIZE`, or with
  `TESS_REGEX_CLASSES` than `TESS_REGEX_COLLATION_CLASSES_SIZE`, 44; a
  bit of `given` past the nine classes; a count past its most; a table
  NULL or not aligned for a count above 0; a value that is not a
  Unicode scalar value, a row of a class `given` does not hold or a
  range whose first character is after its last;
  and rows out of order or ranges of a class that overlap fail the
  call, in the order `tessera/text.h` gives, which keeps nothing; a
  count is checked before any row is read. `kernels/regexp.c` passes
  `TESS_REGEX_CASE_INSENSITIVE` for a pattern read without regard to
  case, with a table it builds for that compiling alone, the pattern's
  characters and the 128 of ASCII with their cases under the call's
  collation; and `TESS_REGEX_CLASSES`, at a second try, for a pattern
  that names a class whose characters depend on the collation, with a
  table of the classes it names built for that compiling alone, and
  `TESS_REGEX_CLASSES_ASCII` beside it for a bound of a word outside the
  C character type, as the paragraphs after this list say.
- `tess_regex_compile_filter(pattern, pattern_len, flags, collation,
  regex, memory, status)`: the pattern compiled for a filter, its
  groups read as groups that do not capture, as the core compiles the
  pattern of `~`, `!~` and `regexp_like`, with an empty replacement;
  otherwise as `tess_regex_compile`, its flags and collation among it,
  and it allocates as that one does. A match compiles its pattern by
  `tess_regex_compile` with an empty replacement.
- `tess_regex_free(regex)`: frees a compiled pattern; NULL does nothing.
- `tess_text_regexp_find(regex, column, rows, word, scratch,
  scratch_words, budget, length, non_nulls, rest, unfinished, status)`:
  the answers of the strings of word `word` of `rows`, gathered on the
  stack, found within `budget` steps of the crate and kept in the
  compiled pattern, and the bytes of their results, measured within the
  same budget, in `*length`; `non_nulls` and `rest` as above, in that
  word alone, and `unfinished` the rows whose strings the budget did not
  let the call answer and measure, the strings from the first such on.
  The rows answered, in `non_nulls` but in neither `rest` nor
  `unfinished`, are the write's. The scratch area holds
  `longest / 64 + 1` words, a bit for each byte of the longest string in
  place and one for its end.
- `tess_text_regexp_write(regex, column, rows, word, budget, length,
  buffer, buffer_len, ends, status)`: the results of `rows`, the rows
  the last find answered, written one after another into the buffer
  within `budget` steps, and the end of each into `ends` at the row's
  place in the word. `length` is the length that find gave, which the buffer must
  hold: the call checks it before it writes a byte and each piece as it
  copies it, so it never writes past the buffer. Given the find's rows,
  length and budget, it takes the steps the find's sizing took.
- `tess_text_regexp_find_from(regex, column, rows, word, start, n,
  scratch, scratch_words, budget, length, non_nulls, rest, unfinished,
  given_up, status)`: as the find, for the matches searched from
  `start`, the characters of each string before its first search, and
  of them for match `n`, from 1, or for every match for 0. For `n` of 1
  the strings go in parts of 1, 1, 2, 4 and on, each searched by the
  crate's search of the first match of a batch from a start
  (`Regex::find_batch_from`) and then sized, as the find does from the
  first character, until a part is not finished; for any other `n` each
  string is searched and sized in turn. For `n` of 1 or more the
  answers are kept in the compiled pattern, and for 0 each length is
  counted by replacing every match.
  So a call whose lowest row in `unfinished` is its first string spent
  its whole budget on that string. `given_up` gets the rows whose string
  passed its own budget of work in the crate, which no budget of a call
  finishes; the rows answered are those in `non_nulls` and in none of
  `rest`, `unfinished` and `given_up`.
- `tess_text_regexp_write_from(regex, column, rows, word, start, n,
  scratch, scratch_words, budget, length, buffer, buffer_len, ends,
  status)`: the results of `rows`, the rows the last find from a start
  answered, written as the write writes the find's, given that find's
  start, `n` and budget, a scratch area as its own, and the length it
  found: from the kept answers for `n` of 1 or more, and by replacing
  every match again for 0. The compiled pattern keeps nothing of the
  find's arguments, so the write trusts them: it checks the length
  against the buffer and the scratch area before it writes a byte, and
  each piece against the buffer as it copies it, so it never writes
  past the buffer: other arguments fail it where their results do not
  fit, and give results of no meaning where they fit.
- `tess_text_regexp_filter(regex, column, negate, rows, word, scratch,
  scratch_words, budget, rest, unfinished, status)`: word `word` of
  `rows` narrowed to the rows whose string holds a match, or, `negate`,
  holds none, found within `budget` steps; a NULL row leaves, a string
  not in place leaves and is set in that word of `rest`, and a string
  the budget did not let the call answer, those from the first such on,
  leaves and is set in that word of `unfinished`. The scratch area as
  for the find.
- `tess_text_regexp_match(regex, column, rows, word, scratch,
  scratch_words, budget, bounds, bounds_len, pieces, matched, rest,
  unfinished, status)`: the pieces `regexp_match` returns, found within
  `budget` steps, `*pieces` of them, `p`, the pattern's groups or 1
  without groups; word `word` of `matched` gets the rows that match,
  and `rest` and `unfinished` as for the filter. The start and the end
  of piece `k` of the row at place `i` of the word go to the slots
  `2 * (p * i + k)` and the next of `bounds`, both `SIZE_MAX` for a
  group that takes no part, as the spec of regexp-functions draws them;
  `bounds` holds at least `128 * p` slots, and the slots of the other
  rows are left as they were. A piece is the match for a pattern without
  groups, else the group of its number, from 1.

A call over a word given a scratch area or bounds too short fails and
writes nothing. A call does at most its budget and one unit of the
crate's work, a unit at most one more step than the longest string has
bytes or the replacement's longest run of text, and a budget of at least
a call's steps finishes every row.

The batch functions of `regexp_replace(text, text, text)` and of its
forms with flags, a start and a count, which share its use of a pattern,
of `regexp_match` without flags and with them and their subscript by a
constant, of `substring(text, text)` and of the filters `~`, `!~` and
`regexp_like` without flags and with them
(`kernels/regexp.c`, [function.md](function.md)) keep the compiled
patterns for the process in a cache found by the call's collation, the
use of the pattern, which says how the crate compiles it and which calls
it serves (a filter, a match, which `regexp_match`, its subscript and
`substring` share, or `regexp_replace` with its replacement), whether
case matters, and the
bytes of the pattern and of the replacement, empty but for
`regexp_replace`'s use, looked up at each call, bounded by 64 MiB of its
entries' memory (an entry, its key's bytes and its compiled value's
`*memory`), the least recently used out first, when an entry is made and
when it gains its compiled value, never the entry of the call. An
entry's first rows in a process, so those of each use of a pattern,
`tessera.regexp_compile_rows` of them (1024 by default, a setting of
[nodes.md](nodes.md) the step reads by its name), are computed by the
call's own core function, `textregexreplace_noopt`, `textregexreplace`,
`textregexreplace_extended`, `regexp_match_no_flags` or `regexp_match`,
of whose array a subscript takes its element by `array_get_element`,
copying the element alone, `textregexsubstr`, `textregexeq`,
`textregexne`, `texticregexeq`, `texticregexne`, `regexp_like_no_flags`
or `regexp_like`, a row at a time,
which compiles the pattern and
raises its errors; then the crate compiles it, and computes its rows a
word at a time, in calls of the crate each within a budget of
`tessera.regexp_call_budget` thousand steps (125 506 by default, a
setting of [nodes.md](nodes.md) the step reads once a call, found by its
name once a backend):
a call over the word, then again, with a new budget, from the first row
a call did not finish, each row alone once a call over several rows has
finished none, so that a word ends after a call a string and one more at
most; a row that a call over it alone does not finish, which a whole
budget does not finish, goes to the call's core function, its word's
other rows kept. A form of `regexp_replace` with a start other than 1, a
count other than 1, or the flag `g` without a count (every match) calls
the find from a start and its write, a pair over the rows of one call,
the word's scratch area kept from the find to its write: that find
searches and sizes its first string before any other, so the first
string of a call of it that finished none took a whole budget alone and
goes to the core's function with no call over it alone, and so does a
string it gives up past its own budget of work.
The step checks for interrupts before each
call of the crate, a write among them (the loop "regexp word"), before
each row it gives to the core's function ("regexp core row"), before it
unpacks each compressed or external value ("regexp unpack"), before it
makes each row's result ("regexp results"), and before each 65 536
characters of a class it builds ("regexp class"). Before the crate
compiles an entry, the step calls the core's `check_stack_depth()`: a
stack already past `max_stack_depth` raises the core's own error, "stack
depth limit exceeded", as the core's next check would. Below it,
PostgreSQL keeps 512 KiB between `max_stack_depth` and the system's
limit where it knows that limit; where it does not, the stack has no
limit to pass. A release build relies on the bound of the stack the
crate documents at [`Regex::new`](../crates/pg-regex/src/lib.rs), which
compiling and each call keep, the entry points' frames with them, well
within that daylight. A build of debug kernels, by the workspace's dev
profile, relies on the bound that the stack test of `tessera-capi`
holds for that profile, 384 KiB, which leaves 128 KiB of the 512 KiB
for the frames below the check. The calls over a word are not
checked: the executor checks the stack at each node's first call, and
the same daylight holds them.

The crate takes the anchors `^`, `$`, `\A` and `\Z` anywhere in a
pattern, as `^\s+|\s+$` or `(^|/)x`, and refuses a quantifier right
after one, the core's error. They read no fact of the collation, so the
step gives them nothing: they look at the whole string, also before the
place a search begins, so `^` never matches in a search from a start
past the first character or after a match of `g`, as in the core.

The bounds of a word, `\y`, `\Y`, `\m`, `\M`, `[[:<:]]` and `[[:>:]]`,
read the class `alnum`: a character of a word is one of it or `_`. The
crate reads a bound on the bytes of the string, so it takes one only
where the characters of ASCII of `alnum` are the letters and the digits.
Under a collation of the C character type, as `"C"`, `"POSIX"` and
`ucs_basic`, the step's scan of a pattern finds a bound, an escape
after an odd run of backslashes or `[:<:]` and `[:>:]`, and names
`alnum` for it, which the step builds over ASCII alone, one turn of
its probe, as for any class there; the crate then takes the bound and
reads every row. Under any other collation the scan names `alnum` over
ASCII alone for a bound, with no probe over Unicode: the step builds it
over U+0001 to U+007F, one turn of its probe, and compiles with the bit
`TESS_REGEX_CLASSES_ASCII`, by which the crate reads the class for the
bounds alone and refuses a pattern that reads it past ASCII. A pattern
that names beside a bound a form that reads `alnum` whole, `\w`, `\W`,
`[[:alnum:]]` or `[[:word:]]`, as `\y\w+\y`, gets `alnum` whole, probed
as any class there, which holds characters past ASCII. Either way the
crate takes the bound: it reads every row of ASCII alone, and gives up
a row with a character past ASCII where its search would walk it, as
its bounds cannot read beside such a character. On PostgreSQL 18 under
a collation of ICU, whose classes the step does not build, the crate
refuses a bound, and the core's function computes the rows. The find,
the filter and the match set the rows given up in their mask
`given_up`, which holds only rows before the call's first row not
finished, and the step gives them to the core's function a row at a
time, counted among the strings given up. Which rows with a character
past ASCII the crate answers before a walk, with no match, and which it
gives up, it does not promise: a row that lacks a literal every match
begins with is answered by the search of that literal, as `фото` by
`\yphoto\w*\y`.

The crate reads the classes `\d`, `\s`, `\w` and their complements,
alone and inside a bracket expression, and `[:name:]` inside one.
`ascii`, `blank`, `cntrl` and `xdigit` are fixed, and the crate builds
them itself. Nine take their characters from the collation: `alnum`,
`alpha`, `digit`, `graph`, `lower`, `print`, `punct`, `space` and
`upper`; `word` is `alnum` and `_`. A pattern that names one of these,
as a scan of its bytes finds, is compiled in up to two tries, the
second only when the first is refused. The first gives no class: it
takes a pattern that only seems to name one, as `[:alpha:]x`, a bracket
expression of five characters, and refuses at once one that does. The
second gives the characters of the classes the pattern names under the
call's collation, `upper` and `lower` read as `alpha` without regard to
case. The step builds them for that compiling alone, in the call's
memory, by the core's test of one character: `pg_iswalnum` and its
siblings on PostgreSQL 19 and later, and on 18, which does not export
them, a copy of its strategies for the C character type, the builtin
provider and libc. It tests every Unicode scalar value but U+0000, or
U+0001 to U+007F under the C character type, and keeps the runs of
characters the test holds as ranges. It gives no class on PostgreSQL 18
under ICU, whose test would need ICU linked, nor a class of more than
4 096 ranges: the crate then refuses a pattern that names it, as it
refuses one whose classes take its automata past their bounds, and the
core's function computes the rows. The step checks for interrupts
after the classes are built, before the second try, and the entry gains
its value only at the last try, so a cancel while the classes are
built, at their last turn too, leaves it as it was.

The scratch area is sized
by the word's longest string in place and freed after the word, and, for
`regexp_replace`, each find is followed by its write, of the rows it
answered, into a buffer of the length found, zeroed and freed after the
call, both in the call's context, a text value made of each result as
for the pieces; a filter narrows its word of rows; a match takes the
bounds of 32 pieces from the call's context once a call, and makes each
matched row's array by `construct_md_array` in the call's context, as
the core's `build_regexp_match_result` does, from text values of its
pieces made in a scratch context reset after the row, or, for the
subscript, copies the text of piece `n`, `NULL` outside 1 to the
pattern's pieces, and for `substring` that of its first piece, the group
1 or the match of a pattern without groups, once into the call's
context, with no array. The core's function computes every row of a call
in a server not in UTF-8, of a call without a collation, of a pattern or
a replacement past 4 000 bytes, of a pattern the crate refused, of flags
with a letter other than `g`, `i` and `c`, or with `g` but of
`regexp_replace`, of a form of `regexp_replace` whose start is below 1
or whose count is below 0, and of a pattern read without regard to case
under a collation of ICU on PostgreSQL 18, or whose table of cases holds
a case that is not a Unicode scalar value; and a word with a string
longer than 268 435 454 bytes, which the core refuses, or, of
`regexp_replace`, the rows of a word from the call whose results bring
the word's, summed over its calls, past 1 GB. A compressed or external
value is detoasted for its row and computed as a column of that one row,
in calls of its own. The cache counts, for the kernels' test module, the
rows the crate computed, the strings it gave up to the core's function
and its calls over words. A build with assertions compares each row the
crate computed with the core's function, but a string that is not valid
UTF-8 or holds a zero byte.

## Proofs by Kani

Kani, a model checker for Rust, proves some kernels and their checks
for every input, not for the inputs a test samples. The Kani job of CI
runs each crate's proofs on a runner of its own. A harness that fails,
or that passes its time limit, fails the job, and so does a cover that
no input reaches: a proof around a branch no input reaches holds for
no value at all. Each proof's module says what it proves and its
bounds.

- The two walks over a selection word, which unsafe readers trust to
  read only rows in range, selected and prepared (`relkernels`'
  `reader/proofs.rs`, `tessera-capi`'s `column/proofs.rs`): a word is
  refused exactly when it calls for it, before any read; the rows read
  are the selected, prepared ones, each once, in order; nothing is read
  after a refusal or a failed fold step. The walk of `tessera-capi` is
  proven over one word of any bits, either mask absent; and over two
  words whose first is empty or full, its rows prepared and no mask of
  NULLs: 70 rows with the six rows of the second word any, or 128 with
  the second word wholly selected. Two words of any bits took Kani more
  than half an hour.
- The sort item (`tessera-kernels`' `sort/proofs.rs`): two rows' items
  compare as the rows do by their keys, NULL placed and a descending
  key reversed, then by reference, in six shapes of keys that reach
  each branch of the packing of bits into words; not every layout of
  up to 16 keys.
- The prepared divisors of int4 and int8 by a power of two
  (`relkernels`' `int32/divisor/proofs.rs` and
  `int64/divisor/proofs.rs`): the quotient
  and the remainder of every dividend are the truncating ones. The int4
  proof is of the scalar formula, the specification the vector code
  (NEON, AVX2) is held to by differential tests; the int8 one is of the
  loop that divides a word's lanes on AArch64.
- The bound of a date against a timestamp (`calendar/proofs.rs`) and
  the casts of a float to an integer (`float/proofs.rs`).

Code a proof reaches is kept within Kani's reach. Kani 0.68 cannot
compile a path that builds an `anyhow` error, so the checks a proof
reaches live in a private helper that takes a function making the
error of a refusal from its reason: the code passes one that builds
the `anyhow` error in place, as `ensure!` and `bail!` did, so that its
machine code stays as it was, and a proof passes one that keeps the
reason. The helper also takes the reader, and never calls it before
its checks. A reason as a `&'static str` kept its pointer and length in
two registers across the readers' loops, and a builder out of line
merged the checks into one computed branch; neither was kept.

Left to the tests:

- the prepared divisors by a multiplier, of int4 and int8, and the
  divisions of `Decimal::round` and of the split of a timestamp: Kani
  does not finish a division or a multiplication of two unknowns, and a
  proof of the lines after such a division would restate them;
- around the sort item: the extraction of a batch's keys into slots and
  NULL bits before it is written, the comparison of an item of two
  words as one 128-bit key, and `run_words`;
- around the walks: a caller that passes another word's bits or values
  shorter than its rows, and a walk of `WordValues` that mixes `next`
  and `fold`;
- the vector code, which Kani does not model.

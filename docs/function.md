# Batch functions

A `TessFunction` describes a batch implementation of one PostgreSQL function:
a callback that computes the function over a whole batch, with the same
values and the same errors as the function itself. Consumers such as the
[expression compiler](expr.md) look implementations up by the function's OID, the
`funcid` of a `FuncExpr` or the `opfuncid` of an `OpExpr`, and evaluate
whatever they find over the batch; everything else stays row by row through
`ExecEvalExpr`. The registry is a subsystem of the bridge (`TessApi.functions`,
`include/tessera/function.h`), so implementations from independent modules
meet consumers from other modules.

## Registering and finding

After the bridge is loaded, a provider validates the registry table and
registers descriptions with static storage:

```c
static TessStatusCode int4pl_batch(TessFunctionCall *call);

static const TessFunction int4pl = {
    TESS_ABI_INITIALIZER(TESS_FUNCTION_ABI_VERSION, TessFunction),
    .funcid = F_INT4PL,
    .kind = TESS_FUNCTION_VALUE,
    .result_format = TESS_RESULT_INT32,
    .flags = TESS_FUNCTION_STRICT | TESS_FUNCTION_COLLATION_INSENSITIVE |
             TESS_FUNCTION_ANY_SHAPE,
    .evaluate = int4pl_batch,
};

api->functions->add(&int4pl);
```

`find(funcid)` returns the registered description or `NULL`. As for nodes
and sources, the registry stores the pointer without copying, `add` of the
same pointer again is safe, another description for the same function is an
error, `remove` unregisters only that exact object without waiting for
consumers, and a pointer returned by `find` is borrowed. An invalid
description is rejected: a wrong ABI version or size, an invalid `funcid`, a
missing `evaluate`, an unknown kind or result format, or a non-strict
function; an equivalent (below) shorter than
`TESS_FUNCTION_EQUIVALENT_MIN_SIZE`, without another function to stand for,
or with a callback.

## Equivalents

A function over two types of one family, such as `int48pl(int4, int8)`,
needs no implementation of its own: it returns and raises what `int8pl`
does over its first argument widened. A description of kind
`TESS_FUNCTION_EQUIVALENT` says so as data: `equivalent` is the function to
call instead, and `arg_casts` holds, per argument, a one-argument cast to
apply first, or `InvalidOid`:

```c
static const TessFunction int48pl = {
    TESS_ABI_INITIALIZER(TESS_FUNCTION_ABI_VERSION, TessFunction),
    .funcid = F_INT48PL,
    .kind = TESS_FUNCTION_EQUIVALENT,
    .flags = TESS_FUNCTION_STRICT | TESS_FUNCTION_COLLATION_INSENSITIVE,
    .equivalent = F_INT8PL,
    .arg_casts = {F_INT8_INT4, InvalidOid},
};
```

The consumer compiles the equivalent function over the cast arguments, a
cast of a column being a step of its own and a cast of a constant folded
once; so a family of k types needs k sets of kernels and the casts between
them, and each pair of types only lines of data. The promise is the
provider's: only casts that lose nothing (widenings) keep the results and
the errors the same. The equivalent and the casts are looked up when an
expression is compiled, so they may be registered in any order, and an
expression whose equivalent or casts have no implementation stays row by
row.

Built-in integer functions are registered by the kernels module
`tessera_kernels` (`kernels/`), which links the Rust kernels statically and
registers, when loaded: for int4, `int4eq`, `int4ne`, `int4lt`, `int4le`,
`int4gt`, `int4ge` as predicates of any shape (a column with a scalar on
either side, or two columns), `int4pl`, `int4mi`, `int4mul`, `int4div`,
`int4mod` and the unary `int4um` as values with `TESS_RESULT_INT32`; for
int8, the six comparisons `int8eq` … `int8ge`, `int8pl`, `int8mi`,
`int8mul`, `int8div`, `int8mod` in every shape, the unary `int8um`, and the
cast `int8(int4)`, all as values with `TESS_RESULT_DATUM`, since an int8
is its Datum; the cast `int4(int8)` as a value with `TESS_RESULT_INT32`,
failing with 22003 past the int4 range; the six comparisons of `date`
(`date_eq` … `date_ge`) as those of int4, and of `timestamp` and
`timestamptz` (`timestamp_eq` …, `timestamptz_eq` …), of `time`
(`time_eq` …) and of `money` (`cash_eq` …) as those of int8, in every
shape, since those types are their integers in the integers' order,
infinities being the extremes; the functions over an int4 and an int8 (`int84eq` …
`int84ge`, `int48eq` … `int48ge`, `int84pl`, `int84mi`, `int84mul`,
`int84div`, `int48pl`, `int48mi`, `int48mul`, `int48div`) as equivalents of
the int8 function with the int4 argument cast by `int8(int4)`, since an
int8 kernel must not read an int4 Datum as a whole word; the six
comparisons of `boolean` (`booleq` … `boolge`) and of `smallint` against
smallint and integer (`int2eq` …, `int24eq` …, `int42eq` …) as those of
int4, since a boolean is 0 or 1 in its word and a smallint its value
sign-extended; the smallint arithmetic (`int2pl`, `int2mi`, `int2mul`,
`int2div`, `int2mod`, `int2um`) by the smallint kernels
(`tessera_kernels::smallint`), int4's over those words with each row's
result checked against the smallint range in the same step, 22003
"smallint out of range" past it at the first row that fails, as the core
meets a range error and a division by zero, and with an integer
(`int24pl` …, `int42pl` …) as int4's; the casts `int8(int2)` as
`int8(int4)`, `int4(int2)` as `x + 0` and `int2(int4)` as the smallint
`x + 0`; the functions of a smallint and a
bigint (`int28eq` …, `int82eq` …, `int28pl` …, `int82pl` …) as equivalents
of the int8 function over `int8(int2)`; the six comparisons of a date
against a timestamp (`date_eq_timestamp` … `date_ge_timestamp`, and
`timestamp_lt_date` and its siblings through their commutators) with a
date column and a timestamp scalar, which becomes the date bound the
comparison keeps once a call, as a date is its days since 2000-01-01
(`d < T` keeps `d < ceil(T / day)`, `d = T` none where `T` is past a
midnight), an infinite timestamp the infinite date and a date past the
timestamps' range above every finite bound, as the core orders them,
by the kernels (`tess_date_timestamp_filter`, `calendar::date_bound`,
whose rule a Kani proof checks against the core's comparison);
the string functions of `text` and `bpchar` (`char(n)`, and `varchar`
through its binary cast to text) with `TESS_FUNCTION_DETERMINISTIC_COLLATION`
as predicates: `texteq`, `textne`, `bpchareq` and `bpcharne` in every
shape, comparing bytes and a bpchar without its trailing spaces;
`starts_with`, `textlike`, `textnlike`, `bpcharlike` and `bpcharnlike`
with a column and a pattern constant, a pattern of literals and `%`
matched by its pieces between the `%`s once split a call, one with `_` or
an escape, or in a multibyte encoding other than UTF-8, by the core's
`textlike` a row; and the lengths `length`, `char_length`,
`character_length` and `octet_length` of text and bpchar as values with
`TESS_RESULT_INT32`, characters counted by the database encoding and a
bpchar's without trailing spaces, `octet_length` from the header without
detoasting; and the pieces of a string as text values (`TESS_RESULT_DATUM`,
`TESS_FUNCTION_COLLATION_INSENSITIVE`) of a column by constants:
`substring` and `substr` from a start, for a length or to the end, `left`
and `right` of either sign, counted in characters as the core counts
them, a negative length failing with 22011 as `substring` does, and
`rtrim`, `ltrim` and `btrim` of spaces, `text(bpchar)` being `rtrim`;
their bytes are the Rust kernels' (`tessera/text.h`, [kernels.md](kernels.md)),
a batch a call, a compressed or external string detoasted here for its row
and handed back alone, and the characters of a multibyte encoding other
than UTF-8 counted by the core's functions a row;
`regexp_replace(text, text, text)` with a column and a pattern and a
replacement that are not columns, as a text value under
`TESS_FUNCTION_DETERMINISTIC_COLLATION` (`kernels/regexp.c`): the crate
`pg-regex` computes a pattern's rows a word of 64 at a time once the
core's `textregexreplace_noopt` has computed its first
`tessera.regexp_compile_rows` rows in the process, and the core's
function a row at a time computes what the crate does not take, a
pattern it refuses among them ([kernels.md](kernels.md), "Text"); its
forms with flags, a start and a count, `regexp_replace(text, text, text,
text)`, `(text, text, text, int4)`, `(text, text, text, int4, int4)` and
`(text, text, text, int4, int4, text)`, whose flags, start and count are
not columns either, as text values under the same flag, over the entry
of the pattern and the replacement they share with `regexp_replace(text,
text, text)`, as the core compiles the pattern alike for them: the step
reads the flags, the start and the count for each batch, and the crate
replaces the match the count names, or every match for a count of 0 and
for the flag `g` without a count, searched from the start; the step
reads the letters `g`, `i` and `c` of the flags, any number of each in
any order, the last of `i` and `c` deciding whether case matters, as the
core reads them, and any other letter, such as `x`, a start below 1
and a count below 0 leave every row to the call's core function,
`textregexreplace` or
`textregexreplace_extended`, which raises its errors, and so does a
string whose matches pass its own budget of work in the crate; and
under the same flag, as predicates with a column and a pattern that is
not a column, `textregexeq` and `textregexne` (`~` and `!~` of text, so
`SIMILAR TO` and `NOT SIMILAR TO` too), `bpcharregexeq` and
`bpcharregexne` (of a bpchar with its trailing spaces), `texticregexeq`,
`texticregexne`, `bpcharicregexeq` and `bpcharicregexne` (`~*` and
`!~*`, without regard to case), `regexp_like(text, text)` and
`regexp_like(text, text, text)`, whose
flags are not a column either and are read as those of `regexp_replace`
but `g`, which leaves the rows to the core's `regexp_like` and its
error: the crate compiles the pattern as the core
compiles a filter's, its groups read as groups that do not capture, so
that `(www\.)?` is taken, once the call's own core function has computed
the setting's rows of the pattern as a filter, counted apart from its
rows of `regexp_replace`, and narrows the rows a word at a time;
`regexp_match(text, text)` and `regexp_match(text, text, text)` with a
column, and a pattern and flags that are not columns, the flags read as
those of `regexp_like`, as values of `text[]` under the same flag: the
crate compiles the pattern with its groups once `regexp_match_no_flags`
or `regexp_match` has computed the setting's rows of it as a match,
counted apart from its other uses, and gives a word's bounds of the
pieces, from which the step makes each matched row's array by
`construct_md_array`, as the core makes it, and `NULL` for a row without
a match; with `TESS_FUNCTION_SUBSCRIPT`, their subscript by a constant,
`(regexp_match(s, p))[n]`, as a value of `text`, which the step tells by
its count of arguments, one more than the function's own, and for which
it copies the text of piece `n` of each matched row once into the call's
memory, with no array, and gives `NULL` without a match, for an `n`
outside 1 to the pattern's pieces and where the group takes no part, the
core's `regexp_match_no_flags` or `regexp_match`, called without `n`,
and the element
`array_get_element` takes of its array computing the rows the crate does
not; `substring(text, text)`, written
`substring(s FROM p)`, with a column and a pattern that is not a
column, as a value of `text` under the same flag, over the entry of the
pattern it shares with `regexp_match`, as the core compiles both alike:
the step copies the text of the first piece of each matched row, the
group 1 or the match of a pattern without groups, once into the call's
memory, with no array, and gives `NULL` without a match or where the
group takes no part, the core's `textregexsubstr` computing the rows the
crate does not; `substring(s SIMILAR p ESCAPE e)` is that call once the
planner has put the body of its function of SQL in its place, and the
crate refuses the translation of a double quote after the escape, which
the core's function computes. A pattern read without regard to case,
of `~*`, `!~*` and flags whose last of `i` and `c` is `i`, has an entry
of its own in the cache, and the crate compiles it by the lower and
upper case of its characters and of ASCII under the call's collation,
which the step takes from the core's mapping of one character,
`pg_towlower` and `pg_towupper`, as the core's `REG_ICASE` folds a
pattern, and gives the crate for that compiling alone; PostgreSQL 18,
which does not export that mapping, gets it from a copy of its
strategies for a collation of the C character type, the builtin provider
and libc, and leaves the rows of such a pattern under a collation of ICU
to the core's function, and so does every release where a case is not a
Unicode scalar value;
the date functions in every shape: `date_pli`, `date_mii` (a date plus or
minus days, an infinite date kept, 22008 "date out of range" past the
dates) and `date_mi` (the days between, "cannot subtract infinite dates")
as values with `TESS_RESULT_INT32`, the casts `date(timestamp)` (the day,
rounded down) and `timestamp(date)` ("date out of range for timestamp"
past the timestamps), and `date_trunc(text, timestamp)`, whose constant
unit is parsed once a call and applied by calendar arithmetic (a week to
its Monday, the years of a decade, century and millennium as the core
rounds them, "timestamp out of range" below the first timestamp), a unit
that is a column or one it does not know going to the core's
`timestamp_trunc` a row; and `timestamp_pl_interval`,
`timestamp_mi_interval`, `date_pl_interval` and `date_mi_interval`, a
timestamp: the interval's months through the calendar, clamped to the
month's last day, then its days through the Julian day, then its
microseconds, each step checked as the core checks it ("timestamp out of
range", "interval out of range" negating one, "date out of range for
timestamp"), an infinite interval making its infinity; `extract(text,
date)` and `extract(text, timestamp)`, numeric values: the integer fields
of a finite value (day, month, quarter, week, year, decade, century,
millennium, isoyear, dow, isodow, doy, and a date's julian and epoch, a
timestamp's hour, minute and microseconds) by calendar arithmetic, a
timestamp's seconds and milliseconds with their fraction, anything else
(an infinite value, a unit that is a column or one it does not know, a
timestamp's julian and epoch) by the core's function a row, its NULL
for an oscillating field of infinity kept; extract writes decimals
(`TESS_FUNCTION_DECIMALS`) where the call asks, so `extract(second FROM
ts) > 30` compares scaled integers. Before PostgreSQL 14 `EXTRACT` is
`date_part(text, timestamp)` and `date_part(text, timestamptz)`, float8
values (of a date an SQL function, inlined as the date's timestamp): the
same fields by the kernels, made float8 as `date_part` makes them, the
seconds and the milliseconds from the whole seconds and the microseconds
past them, to the last bit of the core's. The calendar of these functions is
the Rust kernels' (`tessera/calendar.h`, [kernels.md](kernels.md)), a
batch a call, the core's Julian day routines to the integer; the
constant unit names, the session's time zone and the rows the kernels
leave stay in C. The numeric comparisons
`numeric_eq` … `numeric_ge`, `numeric_add`, `numeric_sub`, `numeric_mul`,
`numeric_uminus`, `numeric_abs`, `int4(numeric)` and `int8(numeric)` in
every shape: a value of at most 18 digits (what a column of
`numeric(18, s)` or less holds) is a decimal, an int64 of its display
scale, which the Rust kernels read from the stored header and digits of
base 10000 without detoasting a short varlena, compare exactly, add,
subtract and multiply (+ and - keep the larger scale and * the sum of
scales as the core's `add_var` and `mul_var`) and cast rounding halves
away from zero, a batch a call ([kernels.md](kernels.md)); a result of at
most 18 digits is written as `make_result` writes it into a block of the
call's context; NaN, an infinity, a longer value or result goes to the
core's function a row (`numeric_cmp` keeping its result for pairs where one side
is a cached numeric); and the casts `numeric(int2)`, `numeric(int4)`,
`numeric(int8)`. A
numeric of an integer from -1024 to 4095 comes from a block of the
process made once in `TopMemoryContext`, the same pointer every time, so
years and months neither allocate nor compare twice; the functions of a
timestamp with time zone in the session's zone: `date_trunc(text,
timestamptz)` (and so `date_trunc('month', d)` over a date, which the
parser casts), `extract(text, timestamptz)`, `timestamptz(date)` and
`date(timestamptz)`, reading an instant's local time by the zone's offset
over the span up to its next transition (`pg_next_dst_boundary`, as
`pg_localtime` picks it; 32 spans of the zone kept by the process) and a
local day's midnight by `DetermineTimeZoneOffset` (1024 days kept), and
leaving to the core's function a row with an infinity, an unknown unit, a
day before the Julian day 0 or a result out of range; the float functions
in every shape: the comparisons of float8, float4 and the two
(`float8eq` …, `float4eq` …, `float48eq` …, `float84eq` …) in the core's
NaN-aware order, a float4 widened, the arithmetic `float8pl` … `float8div`,
`float4pl` …, `float48pl` …, `float84pl` …, `float8um`, `float8abs`,
`float4um`, `float4abs` with the checks of the core's `utils/float.h`
(22003 "value out of range: overflow" and "underflow", 22012 at the row
that meets them), and the casts between floats and integers, a float to
an integer rounded to even and checked as `dtoi4` checks it, all
computed a batch at a time by the Rust kernels (`tessera/float.h`,
`tessera_kernels::float`);
and `count(*)`,
`count(any)`, `sum(int4)`, and `min` and `max` of int2, int4, int8,
date, timestamp, timestamptz, time and money, with `bool_and`, `bool_or`
and `every` as the least and the greatest boolean, as aggregates, by the
aggregate's
own OID: the extremes of the types held as int4 with the int4 kernels,
of those held as int8 with the int8 ones. An int4 column
against a bigint constant is therefore widened and compared as int8. The
module also installs the key hashes and the hash table in the bridge's
kernel registry, for nodes that do not link the kernels (see
[bridge.md](bridge.md)). Load the bridge first, then `LOAD 'tessera_kernels'`, or preload both through
`shared_preload_libraries` as [bridge.md](bridge.md) recommends. The
description does not depend on the argument types, so implementations for
other types and from other extensions use the same structure.

## What a description promises

- **Equivalence.** For every input the implementation returns what the
  function with OID `funcid` returns and fails where it fails, reporting the
  function's SQLSTATE in the call's status. The argument and result types
  are the function's own, from `pg_proc`; the description does not repeat
  them, and a consumer checks them against the expression.
- **Strictness.** `TESS_FUNCTION_STRICT` is required in this version: a NULL
  argument makes a NULL result, or a false predicate. The consumer folds NULL
  scalars before calling, so an implementation never sees one.
- **Collation.** `TESS_FUNCTION_COLLATION_INSENSITIVE` says the input
  collation cannot change the result. `TESS_FUNCTION_DETERMINISTIC_COLLATION`
  says the result is the same under every deterministic collation, where
  equal strings are equal bytes, as for equality and LIKE; the consumer
  keeps a call under a nondeterministic collation away from it. Without
  either, the expression compiler leaves a call under a collation row by
  row; the call still carries `inputcollid`, which an implementation used
  by another consumer must honor or fail.
- **Decimals.** `TESS_FUNCTION_DECIMALS` says a numeric function reads the
  decimals of its column arguments (`TessDatumColumn.decimal_rows`) and, a
  value, writes decimals where the call asks: with `decimal_rows` set, a
  row's result of at most 18 digits at `result_scale` goes into `values` as
  its int64 and its bit into `decimal_rows`, any other as a numeric.
- **Bytes.** `TESS_FUNCTION_BYTES` says a function reads its string
  arguments in the bytes form of the batch contract (`TessBytesColumn`,
  `tessera/batch.h`): where a batch offers a column so, the consumer may
  give it with the argument's `column` `NULL` and its pointer in the
  call's `bytes` set (see "Calling"). Without the flag, a function gets
  `Datum`s, whatever the batch offers.
- **Subscript.** `TESS_FUNCTION_SUBSCRIPT` says a value whose result is
  an array of one dimension, and that takes at most five arguments of
  its own, one fewer than the calls the expression compiler takes, also
  computes the subscript `(f(args))[n]`: called with `n` as its last
  argument, after its own, a scalar of `int4`, it writes in its
  `result_format` the element of the array's element type that the
  core's subscript gives, `NULL` outside the array's bounds. It tells
  the two forms by the call's `nargs`. The expression compiler gives it
  so only a fetch of one element by one subscript, not a slice or an
  assignment, of a plain array that is the function's own result, by a
  constant `int4` that is not `NULL`; any other subscript, its call with
  it, stays with the executor.
- **Shape.** With `TESS_FUNCTION_ANY_SHAPE` every combination of column and
  scalar arguments is accepted. Without it, `args[0]` is the only column and
  the others are scalars: the consumer moves the column first through the
  operator's commutator from the catalog (`get_commutator`, then
  `get_opcode` and `find`), so that `7 < x` evaluates as `x > 7`.

## Calling

A `TessFunctionCall` carries the arguments, each a `TessDatumColumn` of the
batch with its readiness mask or a scalar, the selection, and the outputs of
the function's kind:

- `TESS_FUNCTION_PREDICATE` narrows `rows` in place to the selected rows
  where the function is true.
- `TESS_FUNCTION_VALUE` writes the results of the selected non-NULL rows
  into `values`, an array of one slot per batch row in the description's
  `result_format`, and names those rows in `non_nulls`; other slots are
  unspecified and need no initialization. With `TESS_RESULT_DATUM`,
  by-reference values are allocated in the call's `context`, which lives
  until the consumer is done with the results: the expression compiler
  resets it when it binds the expression to the next batch, as long as its
  value arrays live. Scratch memory, such as a detoasted argument, the
  implementation frees itself after the row, wherever it allocated it.
- `TESS_FUNCTION_AGGREGATE` computes a partial aggregate over the selected
  rows of the batch, with no argument for `count(*)` or one column: one
  Datum of the aggregate's transition type into `values`, and the only bit
  of `non_nulls`, a mask of one row, when the partial is not NULL, which
  `sum`, `min` and `max` are without a contributing row. Strict means that
  NULL rows are left out, as with a strict transition function. The
  consumer combines the partials of the batches itself, checking overflow
  where PostgreSQL would.

The columns are the batch contract's mandatory Datum representation; the
kernels read it directly. A function of `TESS_FUNCTION_BYTES` may get a
string column in the bytes form instead, through a field of the call, not
of `TessFunctionArg`, whose array a function indexes by the size its own
header gives. The field `bytes`, which the function finds by the call's
`struct_size` (`tess_function_bytes_arg`), is `NULL` or holds one pointer
an argument: set for an argument whose `column` is `NULL` and that is a
column in the bytes form, `NULL` for every other. The expression compiler
gives the form for a column it reads unchanged from its input, where the
input offers it: the first function of a chain over the column, the
column compared by a predicate, and the column of an `IN` list. The
pointers of the form stay valid while the batch lives, at least for the
call; every row of it is in place, never compressed. Implementations
return the
code they also store in `status`, never raising `ERROR`; the consumer
reports a failure with `ereport` after the call returns (see
[kernels.md](kernels.md)). After a failure the mutable outputs are
unspecified.

## Functions of other extensions

An extension attaches a batch implementation to its own function by
registering it, as above. `find` does not ask a function's planner support
function (`CREATE FUNCTION ... SUPPORT`). A way it could, not implemented:
an `ExtensibleNode` request named `tessera.batch_function`, carrying the
request's ABI version and size, the `funcid` and the input collation,
answered with the same `TessFunction` a registration gives and cached by OID
until the function's catalog entry changes.

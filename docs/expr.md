# Batch expressions

`tessera/expr.h` compiles a PostgreSQL expression over batch columns into
chains of calls of the functions the [function registry](function.md)
implements, and evaluates it over a batch's selected rows. It is the
deliberately small language shared by the batch nodes: `TessFilter`
([nodes.md](nodes.md)) applies the batchable clauses of a relation with it, a projection computes columns with it, an aggregate feeds its
argument through it. There
is no intermediate representation of its own: the expression tree is the
planner's, the operations are the registry's, and the compiler only
arranges the calls in the order the tree dictates.

## The language

An expression is supported when it is built from

- `Var`s (of the current relation: `varlevelsup` 0, an ordinary
  attribute, and, when a relation is given, that relation): one is the
  column the chain starts from, and a call whose implementation accepts
  any shape may take a second value over the batch as its other argument,
  the operand, which is a supported expression of its own: a bare column
  (`a + b`, `(a + 1) * b`, `b - a`) or a computed one (`(a + 1) * (b + 2)`,
  `a - b * 2`, `(a + 1) * (b + a * 2)`), so an expression is a tree;
- scalars: `Const`, `Param` (external or execution parameters), and any
  subexpression without a Var of theirs, a function the registry does not
  know among them, when no function in it is volatile: `current_date -
  30`, `localtimestamp - interval '1 day'`, `abs($1)`, which the executor
  evaluates once a computation, as a stable function returns the same
  within a statement (a placeholder, a subplan, an aggregate or a
  `CaseTestExpr` keeps it from being one);
- calls, `OpExpr` or `FuncExpr`, whose function the registry implements as
  a `TESS_FUNCTION_VALUE` that is strict and either insensitive to the
  input collation, given none, or indifferent among deterministic
  collations and given one (`t = 'x'`, `t LIKE 'x%'` under the default
  collation, but not under a nondeterministic ICU one), with one to six
  arguments that are themselves supported; a by-reference result
  (`substring(t, 1, 2)`, a text) lives in the expression's memory for
  the bound batch, reset at the next;
- a subscript of such a call whose function has
  `TESS_FUNCTION_SUBSCRIPT` ([function.md](function.md)),
  `(regexp_match(t, p))[2]`: a fetch of one element by one subscript,
  not a slice or an assignment, of a plain array that is the function's
  own result, by a constant `int4` that is not `NULL`, compiled as a
  call of the function with the subscript as one more scalar argument
  after its own, a value of the element's type; any other subscript, its
  call with it, stays with the executor;
- numeric chains of decimals: a step of `TESS_FUNCTION_DECIMALS` whose
  result's display scale the plan fixes writes its rows as int64 values of
  that scale, which the next such step reads without a numeric in between:
  a column of `numeric(p, s)` has `s`, a constant its own, `+` and `-` the
  larger of their arguments', `*` their sum up to 18, negation and `abs`
  their argument's, `numeric(integer)` 0, `extract` its field's (6 for
  seconds, 3 for milliseconds, 0 for the others it computes) (`numeric_scale`,
  a constant's read by the kernels); a row past 18 digits, NaN or of another scale
  comes as a numeric among the decimals. A step or a consumer that reads
  no decimals gets numerics made from them by the kernels
  (`tess_decimal_write`) into an array of their own
  (`tess_expr_get_column`), which leaves the
  decimals for a consumer that asks for them (`tess_expr_get_decimal_column`,
  a projection's column with `accept_decimals`): `n * 2 - 1 > 100000` over
  2 M rows of `numeric(15,2)` 62 ms before and 32 after, `sum(n * (1 -
  0.05) * (1 + 0.08))` 73 and 33; the input column of a chain comes as
  its provider's decimals, read once a batch, when another expression of
  the node reads it too (`tess_expr_share_inputs`, a node's projection
  and qual over their expressions), and as numerics otherwise;
- calls of an equivalent ([function.md](function.md)), such as
  `int48pl(a, b8)`: the compiler replaces the call by the function it
  stands for over the cast arguments, `int8pl(int8(a), b8)`, before
  anything else, so the cast of a column is a step of its own and the cast
  of a constant is folded once. The replacement has no operator, so its
  function must accept the column where it lands, as the int8 functions,
  of any shape, do.

The column must be the first argument of every call that takes it unless
the implementation accepts any shape, or the call is an operator whose
commutator's function is implemented: `100 - a` is fine because the int4
and int8 arithmetic accept any shape; `7 < a` becomes `a > 7`. A scalar
argument may be an expression of its own without a Var; the executor
evaluates it whole. An expression with no Var at all is a scalar
broadcast over the rows; a volatile one (`random()`) is not, as the
executor calls it a row. `RelabelType` is transparent. A value may also be conditional,
`CASE`, `COALESCE` or `NULLIF` (below). Everything else in a value, a
function the registry does not know,
anywhere in the tree, is left to the row-wise executor for the whole
expression. `tess_expr_supports_value`
decides this at planning time, without executor state, with the same rules
the compiler enforces.

## Compiling and evaluating

A node compiles its expressions in `BeginCustomScan`, in the query's memory
context, with a callback that maps a Var to a batch column of the node's
layout:

```c
static int
resolve_column(const Var *var, void *context)
{
    return tess_layout_column(layout, var->varattno - 1);
}

expr = tess_expr_compile_value(node, &css->ss.ps, resolve_column, layout);
column = tess_expr_input_column(expr);   /* -1 for a scalar expression */
```

Per batch, the node binds the expression and asks for the results:

```c
tess_expr_bind(expr, batch, econtext, TESS_COLUMN_FOR_PROJECTION);
column = tess_expr_get_column(expr);
non_nulls = tess_expr_non_nulls(expr);
```

The result is the batch contract's Datum column, one slot per batch row
with NULL flags set for the selected rows, and the mask of the selected
rows whose result is not NULL; both are borrowed until the next bind. For
a bare column the mask is built when first asked for, since a filter over
the column never needs it. The results are computed once per bind: scalars are evaluated in the expression
context at that point and broadcast over the batch's rows word by word, so a
Param changed by a rescan takes effect at the next batch. The purpose says whether the input column is read while
filtering or for the output, as the batch contract distinguishes.

Evaluation walks the chain from the column outward; a step with an
operand first computes the operand, a chain of its own with its own
scratch arrays, over the same selected rows (a bare column is read from
the batch without a copy), then calls the implementation over the two
columns. Every call takes the
batch's selected rows; a strict function leaves NULL rows out of its
`non_nulls`, and the compiler turns that mask into the NULL flags of the
next call's column, so NULL flows through the chain as it does through the
row-wise executor. A NULL scalar makes the whole step NULL without a call.
Implementations that return `TESS_RESULT_INT32` write int32 results, which
the compiler widens into the Datum column between steps; that pass goes
word by word over the batch's rows, writing every row of a word with
selected rows, so that it vectorizes, and native column formats would
remove it altogether. The int8 kernels return `TESS_RESULT_DATUM` and write
their int64 results into the Datum column directly, since an int8 is its
Datum; the cast `int8(int4)` is such a step, so `c4::bigint * 3 > 570` is a
chain of the cast, the mixed multiplication and the mixed comparison. A failed call raises its SQLSTATE and message after the call has
returned, as every kernel error is reported.

## Conditional values

`CASE WHEN c THEN v … ELSE d END`, a simple `CASE x WHEN w THEN v …`,
`COALESCE(a, b, …)` and `NULLIF(a, b)` are values when their conditions
are supported conditions (see Conditions) and their parts supported
values. Such a value is the input a chain may start from, as a column or
a scalar is, so `(CASE … END) + 1`, a `CASE` as a step's operand and a
`CASE` as an aggregate's argument need nothing more. A branch is computed
only over the rows that take it, as the executor evaluates only the
branch a row takes: a `CASE` condition where no earlier one was true (a
NULL condition passes the row on), its value where it is true, the ELSE
value over the rest, without ELSE NULL; a `COALESCE` argument where the
earlier ones are NULL. So `CASE WHEN b <> 0 THEN a / b ELSE 0 END`
divides no row by zero. `NULLIF` computes both arguments over every row,
as the executor does, and calls the registered equality, which must take
the second argument in its shape. A simple `CASE` is compiled as the
searched one with its argument in each condition, which costs nothing
for a bare column and recomputes a chain per condition. The branches'
results are copied into the value's column by the rows' mask, a full
word by block and a partial one without a branch per row. Branches may
be of any type the parts support, a text column or constant among them;
a by-reference result points into the batch or the plan, borrowed as any
result is.

`GREATEST(a, b, …)` and `LEAST(a, b, …)` are values too, where the
registry implements the type's `>` and `<` in any shape (integers, dates,
timestamps, booleans): every argument is computed over every row, as the
executor does, and the result starts as the first; an argument replaces
it where it beats it (`>` for `GREATEST`) or where the result is NULL, a
scalar where the result loses to it, so NULLs count only where every
argument is NULL. `abs(x)` of an integer is `GREATEST(x, -x)`, whose
negation of the smallest value fails as `abs` does (22003).

## Filters

A filter is a boolean call of a function the registry implements as a
`TESS_FUNCTION_PREDICATE`, over one supported value with the column and
either one scalar or another value over the batch, the operand: `a > 5`,
`a + 1 > 5`, `7 < a`, `a > b`, `a > b * 20`, `a + 1 > b * 2`. An operand
needs a predicate of any shape, as the built-in comparisons are; the
operand is computed over the same selection and a NULL on either side
clears the row. A predicate of more arguments, up to six as for any
call, takes the value first and only scalars after it,
`regexp_like(t, p, flags)`: no operand and no column after a scalar.
`tess_expr_supports_filter`
recognizes it at planning time; `tess_expr_compile_filter` compiles the
value chain and the predicate; and per batch, after a bind,
`tess_expr_apply_filter` narrows the batch's row mask in place to the
selected rows where the predicate is true:

```c
tess_expr_bind(filter, batch, econtext, TESS_COLUMN_FOR_FILTER);
tess_expr_apply_filter(filter);
```

The value is computed over the selection as it stands, the predicate
clears the rows where it is false or the value is NULL, and a NULL scalar
clears every selected row, as a strict predicate would. Filters compose by
applying one after another to the same batch; each sees the rows the
previous ones kept. A predicate that does not accept any shape takes the
column first, so `7 < a` is compiled through the operator's commutator
from the catalog into `a > 7`; without a commutator whose function is
implemented, the filter is not supported.

## Conditions

A filter may also be a condition of several parts, in SQL's three-valued
logic: `AND`, `OR` and `NOT` over supported conditions; `IS NULL` and `IS
NOT NULL` over a supported value, a bare column of any type among them,
since only its NULL flags are read; `IS [NOT] TRUE`, `IS [NOT] FALSE` and
`IS [NOT] UNKNOWN` over a supported condition; and `x op ANY (array)` or
`x op ALL (array)` over a constant array of at most 32 elements, so `a IN
(1.5, 3)` and `a NOT IN ('x', 'y')` are covered: `x` is computed once over
the selection, as the executor computes it once per row, and the
predicate compared against each element, for `ANY` over the rows no
earlier element matched, for `ALL` over the rows every earlier one did;
a NULL element leaves a row that matches no other unknown for `ANY` and
makes every row that is not false unknown for `ALL`, as the array
operators say. A cross-type operator in the list stands for its
equivalent, the elements cast once. A list of any length, `x IN (…)` or
`x NOT IN (…)`, of integer words (int2, int4, int8, date, timestamp,
timestamptz, time, money, bool, the integers in any combination of
widths) is a set:
the elements' integers sorted without repeats once, in `x`'s width (an
int4 `x` equals no element beyond its range), and one kernel call a
batch finds the rows whose word the set holds ([kernels.md](kernels.md),
Sets), with the same NULL rules (2 to 100 elements over 2 M rows: 0.20
to 0.28 of the core's time). A condition evaluates to
two masks over the selection it is given, the rows where it is true and
those where it is unknown (NULL), the rest being false: a leaf's unknown
rows are those where its value, its operand or a scalar is NULL, and the
connectives combine the masks word by word, with no kernel. A child runs
only over the rows the executor would evaluate it for: the right side of
an `OR` where the left one is not true, of an `AND` where the left one is
not false, so `b = 0 OR 10 / b > 1` divides no row by zero, and `a = 3 AND
10 / (a - 3) > 1` fails on the row where `a` is 3, as in the executor.
The unknown mask is computed only where a `NOT`, a boolean test or an
inner `AND` needs it. `x IS DISTINCT FROM y` is the condition `(x = y)
IS NOT TRUE AND NOT (x IS NULL AND y IS NULL)` of supported parts, true
where exactly one is NULL or both are not and differ, and `IS NOT
DISTINCT FROM` its `NOT`. A boolean column is a condition too (`WHERE
flag`, `flag IS TRUE`): the compiler reads it as `flag = true` through the
registered boolean equality, unknown where it is NULL, and `NOT flag` as
`flag = false`, the same in three-valued logic without the unknown rows a
`NOT` asks its argument for (12.9 ms against 8.2 over 2 M rows).

## Errors

An unsupported expression, a Var the resolver cannot map, a result request
before any bind and a filter applied through a value expression are errors
at compile or first use. A division by zero or an out-of-range result
surfaces as the function's own error, `22012` or `22003`, at evaluation.
The rows that fail are the executor's: a strict function's arguments are
evaluated for every row it sees, here over every selected row. With
failures on different rows the error reported may differ, since the
compiler computes one call over the whole batch before the next, and the
executor one row after another.

## Coverage

An expression of an ordinary query meets one of three levels. In batches,
the compiler takes it and kernels run over a batch's columns. Row by row,
a batch node keeps it and the core's interpreter evaluates it a row: a
condition of TessFilter shown as `Filter` rather than `Batch Filter`, a
target, an aggregate's argument, a generic aggregate. Or a node leaves it
to the core: the whole aggregation, sort or join is the core's over batch
children. The row level still gains on the scan and on the batches
around it; the batch level gains three to four times as much (plan 4.21:
a condition over integers or dates took 0.18 of the core's time, the same
table's `bool`, `int2`, `numeric` and text conditions 0.44 to 0.70; the
text conditions in batches 0.31 to 0.58).

`test/sql/coverage.sql` prints the level of each of about 120 conditions
and query forms of ordinary queries over one table of the common types:
conditions as `batch`, `row`, `both` or `core`, queries as `tess` or the
core's nodes in their plans. A change of the planner or of the compiler
shows there, for better or worse; plan 4.21 takes the gaps it lists in
order.

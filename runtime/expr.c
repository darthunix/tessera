#include "postgres.h"

#include "catalog/pg_operator_d.h"
#include "catalog/pg_type_d.h"
#include "utils/array.h"
#include "utils/datetime.h"
#include "executor/executor.h"
#include "miscadmin.h"
#include "nodes/makefuncs.h"
#include "nodes/nodeFuncs.h"
#include "port/pg_bitutils.h"
#include "optimizer/optimizer.h"
#include "parser/scansup.h"
#include "utils/fmgroids.h"
#include "utils/lsyscache.h"
#include "utils/memutils.h"
#include "utils/typcache.h"

#include "tessera/decimal.h"
#include "tessera/expr.h"
#include "tessera/function.h"
#include "tessera/kernel_ops.h"
#include "tessera/runtime.h"

#include "heap_batch_internal.h"

/* The most arguments of a call compiled; a call of more stays with the core. */
#define MAX_ARGS 6
/* The most elements of an IN list compiled as an OR of comparisons. */
#define MAX_ARRAY_ELEMENTS 32

/* One registered call of the chain; args[column_arg] is the column. */
typedef struct Step
{
	const TessFunction *function;
	Oid			inputcollid;
	int			nargs;
	int			column_arg;
	/*
	 * An argument that is another value over the batch, or -1: a bare
	 * column or an expression of its own, computed over the same rows.
	 */
	int			column_operand;
	TessExpr   *operand;
	/* The other arguments, evaluated per computation. */
	ExprState  *scalars[MAX_ARGS];
	/*
	 * The function reads the decimals of its column arguments
	 * (TESS_FUNCTION_DECIMALS), and the display scale of the decimals it
	 * writes, which the plan fixes (numeric_scale), or -1: numerics only.
	 */
	bool		reads_decimals;
	int			scale;
	/*
	 * The function reads its string arguments in the bytes form
	 * (TESS_FUNCTION_BYTES): a column the batch offers so, read unchanged,
	 * goes to it as bytes.
	 */
	bool		reads_bytes;
} Step;

/* A node of a condition over the batch, in three-valued logic. */
typedef enum CondKind
{
	COND_LEAF,					/* a filter: a predicate over a value */
	COND_AND,
	COND_OR,
	COND_NOT,
	COND_NULL_TEST,				/* IS [NOT] NULL over a value */
	COND_BOOL_TEST,				/* IS [NOT] TRUE, FALSE or UNKNOWN */
	COND_ARRAY,					/* x op ANY or ALL of a constant array */
	COND_SET					/* x IN or NOT IN an array of integer words */
} CondKind;

typedef struct Cond
{
	CondKind	kind;
	/* LEAF: the filter; NULL_TEST: the value tested. */
	TessExpr   *expr;
	bool		is_null;
	BoolTestType test;
	struct Cond **args;
	int			nargs;
	/*
	 * ARRAY: x in expr, computed once, and the predicate called against
	 * each element: ANY or ALL, the elements, whether one is NULL.
	 */
	const TessFunction *function;
	Oid			inputcollid;
	bool		use_or;
	Datum	   *elements;
	bool	   *element_nulls;
	int			nelements;
	bool		has_null;
	/*
	 * SET: the elements' values in x's width, sorted, without repeats:
	 * int64 when x's words are int8 (wide), else int32, those beyond its
	 * range dropped; the kernels that look them up.
	 */
	int64	   *keys;
	int32	   *narrow_keys;
	int			nkeys;
	bool		wide;
	const TessKernelOps *kernels;
	/*
	 * Per evaluation over a selection: the rows where the condition is
	 * true, those where it is unknown (NULL), and scratch for the rows a
	 * child is evaluated over.
	 */
	TessRowMask truth;
	TessRowMask unknown;
	TessRowMask rest;
	TessRowMask all_true;
	TessRowMask work;
	int			capacity;
} Cond;

/* A conditional value: which rows take which branch. */
typedef enum ChoiceKind
{
	CHOICE_CASE,				/* CASE WHEN c THEN v ... ELSE d END */
	CHOICE_COALESCE,			/* the first non-NULL argument */
	CHOICE_NULLIF,				/* the first argument, NULL where it equals the second */
	CHOICE_MINMAX				/* GREATEST or LEAST: the one no other beats, NULLs aside */
} ChoiceKind;

typedef struct Choice
{
	ChoiceKind	kind;
	/*
	 * CASE: a condition per branch and a value per branch, then the ELSE
	 * value; COALESCE: the arguments; NULLIF: the first argument.
	 */
	struct Cond **conds;
	TessExpr  **values;
	int			nvalues;
	/*
	 * NULLIF: the equality and its second argument, a value or a scalar.
	 * MINMAX: the comparison by which an argument beats the result so far
	 * (> for GREATEST), and the one by which the result loses to a scalar.
	 */
	const TessFunction *function;
	const TessFunction *loses;
	Oid			inputcollid;
	TessExpr   *right;
	ExprState  *right_scalar;
	/* Scratch: the rows still to decide, and those a branch computes over. */
	TessRowMask rest;
	TessRowMask part;
	int			capacity;
} Choice;

struct TessExpr
{
	MemoryContext context;
	/*
	 * The steps' by-reference results, made when a step first runs and
	 * reset when the expression is bound to the next batch: they live as
	 * long as the value arrays that point to them.
	 */
	MemoryContext values_context;
	/*
	 * The batch column the chain starts from, or -1 with scalar_value, or
	 * a conditional value whose result the chain starts from.
	 */
	int			column;
	ExprState  *scalar_value;
	Choice	   *choice;
	Step	   *steps;
	int			nsteps;
	/* The predicate over the chain's result, when the expression is a filter. */
	bool		filter;
	Step		predicate;
	/* A filter that is a condition of several parts instead: its root. */
	Cond	   *cond;
	/* The bound batch, and the selection computed over: its rows or a subset. */
	TessBatch  *batch;
	TessRowMask *rows;
	ExprContext *econtext;
	TessColumnPurpose purpose;
	/* Two sets of scratch arrays: the steps alternate between them. */
	int			capacity;
	Datum	   *values[2];
	bool	   *isnull[2];
	int32	   *ints[2];
	uint64	   *bits[2];
	/* The rows of a set whose Datum is a decimal of the step that wrote it. */
	uint64	   *decimals[2];
	/*
	 * The results, valid while ready, with their decimals when a step wrote
	 * them; and, once a consumer of numerics asks, the same values with the
	 * decimals made numerics, which leaves the decimals' own for a consumer
	 * of those.
	 */
	TessDatumColumn result;
	Datum	   *numerics;
	TessDatumColumn result_numerics;
	bool		numerics_ready;
	/*
	 * Another expression of the same node reads the input column too
	 * (tess_expr_share_inputs): its provider's decimals, read once a batch,
	 * serve both, where one reader would decode it cheaper itself.
	 */
	bool		input_shared;
	TessRowMask non_nulls;
	/* The input column in the bytes form, as input_bytes last asked it. */
	TessBytesColumn bytes;
	bool		ready;
	/* A bare column's mask is built when asked for: a filter never asks. */
	bool		non_nulls_pending;
	TessStatus	status;
};

static bool analyze_value(Node *node, Index relid, int *nvars);

static Node *
strip_relabel(Node *node)
{
	while (node != NULL && IsA(node, RelabelType))
		node = (Node *) castNode(RelabelType, node)->arg;
	return node;
}

static bool
valid_var(const Var *var, Index relid)
{
	return var->varattno > 0 && var->varlevelsup == 0 &&
#if TESS_PG_MAJOR >= 18
		var->varreturningtype == VAR_RETURNING_DEFAULT &&
#endif
		(relid == 0 || var->varno == relid);
}

/* A parameter the executor gives an expression: of the query or of a plan's execution. */
static bool
scalar_param(const Node *node)
{
	const Param *param = (const Param *) node;

	return param->paramkind == PARAM_EXTERN || param->paramkind == PARAM_EXEC;
}

/*
 * A node that keeps a subtree from being a scalar: a column, something
 * only a row or a plan evaluates, a parameter of another kind.
 */
static bool
not_scalar(Node *node, void *context)
{
	if (node == NULL)
		return false;
	if (IsA(node, Var) || IsA(node, PlaceHolderVar) || IsA(node, CaseTestExpr) ||
		IsA(node, CoerceToDomainValue) || IsA(node, SubPlan) ||
		IsA(node, AlternativeSubPlan) || IsA(node, SubLink) || IsA(node, Aggref) ||
		IsA(node, WindowFunc) || IsA(node, GroupingFunc) || IsA(node, CurrentOfExpr))
		return true;
#if TESS_MPP
	/*
	 * The family's own nodes without a column that still differ by row: a
	 * number unique to each evaluation, and the ids of the group or the
	 * aggregate an Agg or a TupleSplit is at.
	 */
	if (IsA(node, RowIdExpr) || IsA(node, GroupId) || IsA(node, GroupingSetId) ||
		IsA(node, AggExprId))
		return true;
#endif
	if (IsA(node, Param))
		return !scalar_param(node);
	return expression_tree_walker(node, not_scalar, context);
}

/*
 * A value the same for every row, computed once a computation: a
 * constant, a parameter, or a subexpression of them without a volatile
 * function, which the executor would call a row (current_date - 30,
 * localtimestamp - interval '1 day', abs($1)); a stable function returns
 * the same within a statement.
 */
static bool
scalar_leaf(const Node *node)
{
	if (IsA(node, Const))
		return true;
	if (IsA(node, Param))
		return scalar_param(node);
	return !not_scalar(unconstify(Node *, node), NULL) &&
		!contain_volatile_functions(unconstify(Node *, node));
}

/*
 * The registered implementation behind an operator or function call; or
 * behind a subscript of a call of an implementation with
 * TESS_FUNCTION_SUBSCRIPT, (f(args))[n], taken as a call of f whose
 * arguments are a new list of f's and the subscript after them, made the
 * same way at each lookup, so that every caller finds the column at the
 * same index. The subscript is a fetch, not an assignment, of one element,
 * not a slice, of a plain array that is f's own result, by a constant int4
 * that is not NULL; the call's type is then the node's, the element's.
 * Any other subscript stays with the core, its call with it.
 */
static const TessFunction *
call_of(Node *node, List **args, Oid *opno, Oid *inputcollid)
{
	const TessFunctionRegistryOps *functions = tess_runtime_api()->functions;

	if (IsA(node, SubscriptingRef))
	{
		SubscriptingRef *ref = (SubscriptingRef *) node;
		Const	   *subscript = list_length(ref->refupperindexpr) == 1 ?
			linitial(ref->refupperindexpr) : NULL;
		const TessFunction *function;

		if (ref->refassgnexpr != NULL || ref->reflowerindexpr != NIL || subscript == NULL ||
			!IsA(subscript, Const) || subscript->consttype != INT4OID || subscript->constisnull ||
			exprType((Node *) ref->refexpr) != ref->refcontainertype ||
			!OidIsValid(ref->refelemtype) ||
			get_element_type(ref->refcontainertype) != ref->refelemtype ||
			exprType((Node *) ref) != ref->refelemtype)
			return NULL;
		function = call_of((Node *) ref->refexpr, args, opno, inputcollid);
		if (function == NULL || function->kind != TESS_FUNCTION_VALUE ||
			(function->flags & TESS_FUNCTION_SUBSCRIPT) == 0)
			return NULL;
		*args = lappend(list_copy(*args), subscript);
		/* No commutator moves the column of a call with a subscript. */
		*opno = InvalidOid;
		return function;
	}
	if (IsA(node, OpExpr))
	{
		OpExpr	   *op = (OpExpr *) node;

		set_opfuncid(op);
		*args = op->args;
		*opno = op->opno;
		*inputcollid = op->inputcollid;
		return functions->find(op->opfuncid);
	}
	if (IsA(node, FuncExpr))
	{
		FuncExpr   *func = (FuncExpr *) node;

		*args = func->args;
		*opno = InvalidOid;
		*inputcollid = func->inputcollid;
		return functions->find(func->funcid);
	}
	return NULL;
}

/*
 * x op element for each element of x op ANY (array) or op ALL over a
 * constant array of a few elements, each through expand, so a cross-type
 * operator stands for its equivalent; NIL for anything else: a
 * parameter, a NULL or empty or long array.
 */
static Node *expand(Node *node);

/* The CaseTestExpr of a simple CASE replaced by its argument, context. */
static Node *
replace_case_test(Node *node, void *context)
{
	if (node == NULL)
		return NULL;
	if (IsA(node, CaseTestExpr))
		return copyObject((Node *) context);
	if (IsA(node, CaseExpr))
	{
		/* A nested CASE's own tests refer to its own argument. */
		CaseExpr   *nested = copyObject((CaseExpr *) node);

		nested->arg = (Expr *) replace_case_test((Node *) nested->arg, context);
		return (Node *) nested;
	}
	return expression_tree_mutator(node, replace_case_test, context);
}

/*
 * A simple CASE x WHEN v THEN ... as the searched CASE WHEN x = v THEN
 * ...: x is computed in each condition, which costs nothing for a bare
 * column.
 */
static Node *
searched_case(CaseExpr *simple)
{
	CaseExpr   *searched = copyObject(simple);

	searched->arg = NULL;
	foreach_node(CaseWhen, when, searched->args)
		when->expr = (Expr *) replace_case_test((Node *) when->expr, simple->arg);
	return (Node *) searched;
}

static List *
array_clauses(ScalarArrayOpExpr *array_op)
{
	Const	   *array = (Const *) strip_relabel(lsecond(array_op->args));
	ArrayType  *elements;
	Oid			element_type;
	int16		typlen;
	bool		byval;
	char		align;
	Datum	   *values;
	bool	   *nulls;
	int			count;
	List	   *clauses = NIL;

	if (!IsA(array, Const) || array->constisnull)
		return NIL;
	elements = DatumGetArrayTypeP(array->constvalue);
	element_type = ARR_ELEMTYPE(elements);
	get_typlenbyvalalign(element_type, &typlen, &byval, &align);
	deconstruct_array(elements, element_type, typlen, byval, align, &values,
					  &nulls, &count);
	if (count == 0 || count > MAX_ARRAY_ELEMENTS)
		return NIL;
	for (int index = 0; index < count; index++)
	{
		Expr	   *element = (Expr *) makeConst(element_type, -1,
												 get_typcollation(element_type),
												 typlen, values[index],
												 nulls[index], byval);
		OpExpr	   *clause = (OpExpr *) make_opclause(array_op->opno, BOOLOID,
													  false,
													  (Expr *) linitial(array_op->args),
													  element, InvalidOid,
													  array_op->inputcollid);

		set_opfuncid(clause);
		clauses = lappend(clauses, expand((Node *) clause));
	}
	return clauses;
}

/*
 * A type a set of words holds: its values as int32 (int2, int4, date,
 * bool) or int64 (int8, timestamp, timestamptz, time, money), whose
 * equality is the integers'.
 */
static bool
set_key_kind(Oid type, bool *wide)
{
	switch (type)
	{
		case INT2OID:
		case INT4OID:
		case DATEOID:
		case BOOLOID:
			*wide = false;
			return true;
		case INT8OID:
		case TIMESTAMPOID:
		case TIMESTAMPTZOID:
		case TIMEOID:
		case CASHOID:
			*wide = true;
			return true;
		default:
			return false;
	}
}

/*
 * The comparison of x IN (…) (= ANY) or x NOT IN (…) (<> ALL) of such
 * types, integers of any widths among them, which is their integers'.
 */
static bool
set_function(Oid funcid, bool use_or)
{
	switch (funcid)
	{
		case F_INT2EQ:
		case F_INT4EQ:
		case F_INT8EQ:
		case F_INT24EQ:
		case F_INT42EQ:
		case F_INT28EQ:
		case F_INT82EQ:
		case F_INT48EQ:
		case F_INT84EQ:
		case F_DATE_EQ:
		case F_TIMESTAMP_EQ:
		case F_TIMESTAMPTZ_EQ:
		case F_TIME_EQ:
		case F_CASH_EQ:
		case F_BOOLEQ:
			return use_or;
		case F_INT2NE:
		case F_INT4NE:
		case F_INT8NE:
		case F_INT24NE:
		case F_INT42NE:
		case F_INT28NE:
		case F_INT82NE:
		case F_INT48NE:
		case F_INT84NE:
		case F_DATE_NE:
		case F_TIMESTAMP_NE:
		case F_TIMESTAMPTZ_NE:
		case F_TIME_NE:
		case F_CASH_NE:
		case F_BOOLNE:
			return !use_or;
		default:
			return false;
	}
}

/* A value of a set's word as the int64 of its integer. */
static inline int64
set_key(Datum value, bool wide)
{
	return wide ? DatumGetInt64(value) : (int64) DatumGetInt32(value);
}

/*
 * Whether x IN or NOT IN a constant array is a set, looked up by the
 * kernels: of integer words on both sides, x a supported value, the array
 * not empty. Of no element, = ANY is false and <> ALL true, x NULL too,
 * which the set's masks do not give: the core keeps such a list.
 */
static bool
set_supported(ScalarArrayOpExpr *array_op, Index relid)
{
	Const	   *array = (Const *) strip_relabel(lsecond(array_op->args));
	Node	   *left = linitial(array_op->args);
	ArrayType  *elements;
	bool		wide;
	int			nvars;

	set_opfuncid((OpExpr *) array_op);
	if (tess_runtime_kernels() == NULL || !IsA(array, Const) || array->constisnull)
		return false;
	elements = DatumGetArrayTypeP(array->constvalue);
	return ArrayGetNItems(ARR_NDIM(elements), ARR_DIMS(elements)) > 0 &&
		set_function(array_op->opfuncid, array_op->useOr) &&
		set_key_kind(exprType(left), &wide) &&
		set_key_kind(ARR_ELEMTYPE(elements), &wide) &&
		analyze_value(left, relid, &nvars) && nvars > 0;
}

static int
compare_keys(const void *a, const void *b, void *arg)
{
	int64		left = *(const int64 *) a;
	int64		right = *(const int64 *) b;

	return left < right ? -1 : left > right ? 1 : 0;
}

/*
 * The node with a call of an equivalent (a cross-type function such as
 * int48pl) replaced by the call it stands for: the equivalent function
 * over the arguments cast as the description says, a cast of a constant
 * folded here, once. Any other node as it is, without RelabelType.
 */
static Node *
expand(Node *node)
{
	const TessFunction *function;
	List	   *args;
	List	   *cast_args = NIL;
	Oid			opno;
	Oid			inputcollid;
	int			index = 0;

	node = strip_relabel(node);
	if (node == NULL)
		return NULL;
	if (IsA(node, CaseExpr) && ((CaseExpr *) node)->arg != NULL)
		return searched_case((CaseExpr *) node);
	/* abs(x) of an integer is GREATEST(x, -x): -x of the smallest one fails as abs does. */
	if (IsA(node, FuncExpr) && list_length(((FuncExpr *) node)->args) == 1)
	{
		FuncExpr   *func = (FuncExpr *) node;
		Oid			negate = func->funcid == F_ABS_INT4 || func->funcid == F_INT4ABS ? F_INT4UM :
			func->funcid == F_ABS_INT8 || func->funcid == F_INT8ABS ? F_INT8UM :
			func->funcid == F_ABS_INT2 || func->funcid == F_INT2ABS ? F_INT2UM : InvalidOid;

		if (OidIsValid(negate))
		{
			MinMaxExpr *minmax = makeNode(MinMaxExpr);
			Node	   *arg = linitial(func->args);

			minmax->minmaxtype = func->funcresulttype;
			minmax->op = IS_GREATEST;
			minmax->args = list_make2(arg, makeFuncExpr(negate, func->funcresulttype,
														list_make1(arg), InvalidOid,
														InvalidOid, COERCE_EXPLICIT_CALL));
			minmax->location = -1;
			return (Node *) minmax;
		}
	}
	function = call_of(node, &args, &opno, &inputcollid);
	if (function == NULL || function->kind != TESS_FUNCTION_EQUIVALENT ||
		function->struct_size < TESS_FUNCTION_EQUIVALENT_MIN_SIZE ||
		list_length(args) > TESS_FUNCTION_MAX_ARGS)
		return node;
	foreach_ptr(Node, arg, args)
	{
		Oid			cast = function->arg_casts[index++];
		Node	   *cast_arg = arg;

		if (OidIsValid(cast))
		{
			cast_arg = (Node *) makeFuncExpr(cast, get_func_rettype(cast),
											 list_make1(arg), InvalidOid,
											 InvalidOid, COERCE_IMPLICIT_CAST);
			if (IsA(strip_relabel(arg), Const))
				cast_arg = eval_const_expressions(NULL, cast_arg);
		}
		cast_args = lappend(cast_args, cast_arg);
	}
	return (Node *) makeFuncExpr(function->equivalent, exprType(node), cast_args,
								 exprCollation(node), inputcollid,
								 COERCE_EXPLICIT_CALL);
}

/*
 * Strict, of the kind wanted, and right under the input collation:
 * insensitive to it, given none, or deterministic where the implementation
 * compares bytes (TESS_FUNCTION_DETERMINISTIC_COLLATION).
 */
static bool
usable(const TessFunction *function, Oid inputcollid, TessFunctionKind kind)
{
	return function != NULL && function->kind == kind &&
		(function->flags & TESS_FUNCTION_STRICT) != 0 &&
		((function->flags & TESS_FUNCTION_COLLATION_INSENSITIVE) != 0 ||
		 !OidIsValid(inputcollid) ||
		 ((function->flags & TESS_FUNCTION_DETERMINISTIC_COLLATION) != 0 &&
		  get_collation_isdeterministic(inputcollid)));
}

/* The implementation of the operator's commutator, for the column first. */
static const TessFunction *
commuted(Oid opno, Oid inputcollid, TessFunctionKind kind)
{
	const TessFunction *function;
	Oid			commutator;

	if (!OidIsValid(opno))
		return NULL;
	commutator = get_commutator(opno);
	if (!OidIsValid(commutator))
		return NULL;
	function = tess_runtime_api()->functions->find(get_opcode(commutator));
	return usable(function, inputcollid, kind) ? function : NULL;
}

/*
 * Whether every argument is a supported value, how many of them hold a
 * column, which argument carries the chain's column and which, if any,
 * is the call's other operand over the batch, compiled as an expression
 * of its own: a bare Var when one side is, so that the chain follows the
 * computed side, else the second argument.
 */
static bool
analyze_args(List *args, Index relid, int *nvars, int *column_arg,
			 int *column_operand)
{
	int			index = 0;

	*nvars = 0;
	*column_arg = -1;
	*column_operand = -1;
	if (list_length(args) < 1 || list_length(args) > MAX_ARGS)
		return false;
	foreach_ptr(Node, arg, args)
	{
		int			arg_vars;

		if (!analyze_value(arg, relid, &arg_vars))
			return false;
		if (arg_vars > 0)
		{
			bool		bare = IsA(strip_relabel(arg), Var);

			if (*column_arg < 0)
				*column_arg = index;
			else if (*column_operand >= 0)
				return false;
			else if (bare)
				*column_operand = index;
			else if (IsA(strip_relabel(list_nth(args, *column_arg)), Var))
			{
				*column_operand = *column_arg;
				*column_arg = index;
			}
			else
				*column_operand = index;
			(*nvars)++;
		}
		index++;
	}
	return true;
}

/* Whether the column may sit at column_arg of a call of function. */
static bool
shape_fits(const TessFunction *function, int column_arg, int nargs,
		   Oid opno, Oid inputcollid)
{
	if (column_arg == 0 || (function->flags & TESS_FUNCTION_ANY_SHAPE) != 0)
		return true;
	return nargs == 2 &&
		commuted(opno, inputcollid, function->kind) != NULL;
}

static bool analyze_cond(Node *node, Index relid);

/*
 * A boolean column as a condition: column = true through the registered
 * boolean equality, unknown where the column is NULL, as the executor
 * reads it, and NOT column = false, the same in three-valued logic without
 * the unknown rows a NOT asks its argument for; any other node as it is.
 */
static Node *
bool_condition(Node *node)
{
	Node	   *bare = strip_relabel(node);
	bool		value = true;
	OpExpr	   *clause;

	if (IsA(bare, BoolExpr) && ((BoolExpr *) bare)->boolop == NOT_EXPR)
	{
		bare = strip_relabel(linitial(((BoolExpr *) bare)->args));
		value = false;
	}
	if (!IsA(bare, Var) || exprType(bare) != BOOLOID)
		return node;
	clause = (OpExpr *) make_opclause(BooleanEqualOperator, BOOLOID, false, (Expr *) bare,
									  (Expr *) makeBoolConst(value, false), InvalidOid,
									  InvalidOid);
	set_opfuncid(clause);
	return (Node *) clause;
}

/*
 * GREATEST's or LEAST's comparisons of its type under its collation, as
 * the registry implements them: an argument beats the result so far by >
 * (< for LEAST), and the result loses to a scalar by the other one.
 */
static void
minmax_functions(MinMaxExpr *minmax, const TessFunction **beats, const TessFunction **loses)
{
	TypeCacheEntry *type = lookup_type_cache(minmax->minmaxtype,
											 TYPECACHE_LT_OPR | TYPECACHE_GT_OPR);
	const TessFunctionRegistryOps *functions = tess_runtime_api()->functions;
	Oid			greater = OidIsValid(type->gt_opr) ? get_opcode(type->gt_opr) : InvalidOid;
	Oid			less = OidIsValid(type->lt_opr) ? get_opcode(type->lt_opr) : InvalidOid;

	*beats = functions->find(minmax->op == IS_GREATEST ? greater : less);
	*loses = functions->find(minmax->op == IS_GREATEST ? less : greater);
}

/*
 * x IS DISTINCT FROM y as a condition of supported parts: (x = y) IS NOT
 * TRUE AND NOT (x IS NULL AND y IS NULL), true where exactly one is NULL
 * or both are not and differ; any other node as it is.
 */
static Node *
distinct_condition(Node *node)
{
	DistinctExpr *distinct;
	OpExpr	   *equal;
	BooleanTest *not_true;
	NullTest   *nulls[2];

	if (!IsA(node, DistinctExpr))
		return node;
	distinct = (DistinctExpr *) node;
	if (list_length(distinct->args) != 2)
		return node;
	equal = (OpExpr *) make_opclause(distinct->opno, BOOLOID, false,
									 linitial(distinct->args), lsecond(distinct->args),
									 InvalidOid, distinct->inputcollid);
	set_opfuncid(equal);
	not_true = makeNode(BooleanTest);
	not_true->arg = (Expr *) equal;
	not_true->booltesttype = IS_NOT_TRUE;
	not_true->location = -1;
	for (int side = 0; side < 2; side++)
	{
		nulls[side] = makeNode(NullTest);
		nulls[side]->arg = list_nth(distinct->args, side);
		nulls[side]->nulltesttype = IS_NULL;
		nulls[side]->location = -1;
	}
	return (Node *) make_andclause(list_make2(not_true,
											  make_notclause((Expr *) make_andclause(list_make2(nulls[0],
																								nulls[1])))));
}

/*
 * Whether a conditional value is supported: a searched CASE whose
 * conditions are supported conditions and whose values are supported
 * values, a COALESCE of supported values, a NULLIF of two supported values
 * with a registered equality that takes them in that shape. It has a
 * column when any part has one.
 */
static bool
analyze_choice(Node *node, Index relid, int *nvars)
{
	int			part_vars;

	*nvars = 0;
	if (IsA(node, CaseExpr))
	{
		CaseExpr   *choice = (CaseExpr *) node;

		foreach_node(CaseWhen, when, choice->args)
		{
			if (!analyze_cond((Node *) when->expr, relid) ||
				!analyze_value((Node *) when->result, relid, &part_vars))
				return false;
			/* A condition over a column makes a column too. */
			*nvars = 1;
		}
		if (choice->defresult == NULL ||
			!analyze_value((Node *) choice->defresult, relid, &part_vars))
			return false;
		*nvars |= part_vars;
		return true;
	}
	if (IsA(node, CoalesceExpr))
	{
		foreach_ptr(Node, arg, ((CoalesceExpr *) node)->args)
		{
			if (!analyze_value(arg, relid, &part_vars))
				return false;
			*nvars |= part_vars;
		}
		return true;
	}
	if (IsA(node, MinMaxExpr))
	{
		MinMaxExpr *minmax = (MinMaxExpr *) node;
		const TessFunction *beats;
		const TessFunction *loses;

		minmax_functions(minmax, &beats, &loses);
		if (!usable(beats, minmax->inputcollid, TESS_FUNCTION_PREDICATE) ||
			!usable(loses, minmax->inputcollid, TESS_FUNCTION_PREDICATE) ||
			(beats->flags & TESS_FUNCTION_ANY_SHAPE) == 0 ||
			(loses->flags & TESS_FUNCTION_ANY_SHAPE) == 0)
			return false;
		foreach_ptr(Node, arg, minmax->args)
		{
			if (!analyze_value(arg, relid, &part_vars))
				return false;
			*nvars |= part_vars;
		}
		return true;
	}
	{
		NullIfExpr *nullif = (NullIfExpr *) node;
		const TessFunction *function;
		int			right_vars;

		set_opfuncid((OpExpr *) nullif);
		function = tess_runtime_api()->functions->find(nullif->opfuncid);
		if (!usable(function, nullif->inputcollid, TESS_FUNCTION_PREDICATE) ||
			list_length(nullif->args) != 2 ||
			!analyze_value(linitial(nullif->args), relid, &part_vars) ||
			!analyze_value(lsecond(nullif->args), relid, &right_vars))
			return false;
		/* The first argument is a column; the second one a column or a scalar. */
		if (right_vars > 0 && (function->flags & TESS_FUNCTION_ANY_SHAPE) == 0)
			return false;
		*nvars = part_vars | right_vars;
		return true;
	}
}

/*
 * Whether node is a supported value expression, and whether it has a
 * column (nvars 1) or is a scalar (0). The column, when there is one,
 * must be the first argument of every call that takes it, unless the
 * implementation accepts any shape or the operator commutes into one
 * that does; an operand over the batch, a column or an expression,
 * needs an implementation of any shape.
 */
static bool
analyze_value(Node *node, Index relid, int *nvars)
{
	const TessFunction *function;
	List	   *args;
	Oid			opno;
	Oid			inputcollid;
	int			column_arg;
	int			column_operand;

	check_stack_depth();
	node = expand(node);
	if (node == NULL)
		return false;
	if (IsA(node, Var))
	{
		*nvars = 1;
		return valid_var((const Var *) node, relid);
	}
	if (scalar_leaf(node))
	{
		*nvars = 0;
		return true;
	}
	if (IsA(node, CaseExpr) || IsA(node, CoalesceExpr) || IsA(node, NullIfExpr) ||
		IsA(node, MinMaxExpr))
		return analyze_choice(node, relid, nvars);
	function = call_of(node, &args, &opno, &inputcollid);
	if (!usable(function, inputcollid, TESS_FUNCTION_VALUE) ||
		!analyze_args(args, relid, nvars, &column_arg, &column_operand))
		return false;
	if (column_operand >= 0 && (function->flags & TESS_FUNCTION_ANY_SHAPE) == 0)
		return false;
	if (*nvars == 0)
		return true;
	*nvars = 1;
	return shape_fits(function, column_arg, list_length(args), opno,
					  inputcollid);
}

/*
 * Whether node is a supported filter: a boolean call of a registered
 * predicate over one value and either a scalar or another value over the
 * batch, the operand, which the predicate must accept in any shape; with
 * a scalar the column comes first or moves first through the commutator.
 * A predicate of more arguments, up to MAX_ARGS, takes the value first
 * and scalars after it, with no operand.
 */
static bool
analyze_filter(Node *node, Index relid, int *column_arg, int *column_operand)
{
	const TessFunction *function;
	List	   *args;
	Oid			opno;
	Oid			inputcollid;
	int			nvars;

	node = expand(node);
	if (node == NULL || exprType(node) != BOOLOID)
		return false;
	function = call_of(node, &args, &opno, &inputcollid);
	if (!usable(function, inputcollid, TESS_FUNCTION_PREDICATE) ||
		list_length(args) < 2 ||
		!analyze_args(args, relid, &nvars, column_arg, column_operand) ||
		nvars < 1)
		return false;
	if (*column_operand >= 0 && (function->flags & TESS_FUNCTION_ANY_SHAPE) == 0)
		return false;
	if (list_length(args) > 2 && (*column_arg != 0 || *column_operand >= 0))
		return false;
	return shape_fits(function, *column_arg, list_length(args), opno, inputcollid);
}

bool
tess_expr_supports_value(Node *node, Index relid)
{
	int			nvars;

	return analyze_value(node, relid, &nvars);
}

/*
 * Whether node is a supported condition: a filter, a boolean column, or
 * AND, OR and NOT over supported conditions, IS [NOT] NULL over a supported value (a bare
 * column of any type among them), IS [NOT] TRUE, FALSE or UNKNOWN over a
 * supported condition, and an ANY or ALL over a short constant array.
 */
static bool
analyze_cond(Node *node, Index relid)
{
	int			column_arg;
	int			column_operand;
	int			nvars;

	check_stack_depth();
	node = expand(node);
	if (node == NULL)
		return false;
	node = distinct_condition(bool_condition(node));
	if (IsA(node, BoolExpr))
	{
		foreach_ptr(Node, arg, ((BoolExpr *) node)->args)
		{
			if (!analyze_cond(arg, relid))
				return false;
		}
		return true;
	}
	if (IsA(node, NullTest))
	{
		NullTest   *test = (NullTest *) node;

		return !test->argisrow &&
			analyze_value((Node *) test->arg, relid, &nvars);
	}
	if (IsA(node, BooleanTest))
		return analyze_cond((Node *) ((BooleanTest *) node)->arg, relid);
	if (IsA(node, ScalarArrayOpExpr))
	{
		List	   *clauses;

		/* A list of integer words: a set. */
		if (set_supported((ScalarArrayOpExpr *) node, relid))
			return true;
		clauses = array_clauses((ScalarArrayOpExpr *) node);
		/* x op element in the shape of a filter: x first, a scalar after. */
		return clauses != NIL &&
			analyze_filter(linitial(clauses), relid, &column_arg,
						   &column_operand) &&
			column_arg == 0 && column_operand < 0;
	}
	return analyze_filter(node, relid, &column_arg, &column_operand);
}

bool
tess_expr_supports_filter(Node *node, Index relid)
{
	return analyze_cond(node, relid);
}

static TessExpr *new_expr(Node *node, TessExprResolveVar resolve);
static void compile_value(TessExpr *expr, Node *node, PlanState *parent,
						  TessExprResolveVar resolve, void *context);
static Cond *compile_cond(Node *node, PlanState *parent,
						  TessExprResolveVar resolve, void *context);
static Choice *compile_choice(Node *node, PlanState *parent,
							  TessExprResolveVar resolve, void *context);
static void bind_selection(TessExpr *expr, TessRowMask *rows);
static void eval_choice(TessExpr *expr);
static void eval_cond(Cond *cond, const TessRowMask *rows, bool want_unknown);

/*
 * The display scale of extract's value of a unit the kernels compute (see
 * kernels/date.c): 6 for seconds, 3 for milliseconds, 0 for the other
 * fields and a date's epoch and Julian day; -1 for a unit that is not a
 * constant or that the core's function computes.
 */
#if TESS_PG_MAJOR >= 14
static int
extract_scale(Node *unit, bool timestamp)
{
	text	   *units;
	char	   *lowunits;
	int			type;
	int			val = 0;
	int			scale = -1;

	unit = strip_relabel(unit);
	if (!IsA(unit, Const) || ((Const *) unit)->constisnull)
		return -1;
	units = DatumGetTextPP(((Const *) unit)->constvalue);
	lowunits = downcase_truncate_identifier(VARDATA_ANY(units), VARSIZE_ANY_EXHDR(units), false);
	type = DecodeUnits(0, lowunits, &val);
	if (type == UNKNOWN_FIELD)
		type = DecodeSpecial(0, lowunits, &val);
	if (type == RESERV)
		scale = !timestamp && val == DTK_EPOCH ? 0 : -1;
	else if (type == UNITS)
	{
		switch (val)
		{
			case DTK_SECOND:
				scale = timestamp ? 6 : -1;
				break;
			case DTK_MILLISEC:
				scale = timestamp ? 3 : -1;
				break;
			case DTK_MICROSEC:
			case DTK_MINUTE:
			case DTK_HOUR:
				scale = timestamp ? 0 : -1;
				break;
			case DTK_JULIAN:
				scale = timestamp ? -1 : 0;
				break;
			case DTK_DAY:
			case DTK_MONTH:
			case DTK_QUARTER:
			case DTK_WEEK:
			case DTK_YEAR:
			case DTK_DECADE:
			case DTK_CENTURY:
			case DTK_MILLENNIUM:
			case DTK_ISOYEAR:
			case DTK_DOW:
			case DTK_ISODOW:
			case DTK_DOY:
				scale = 0;
				break;
			default:
				break;
		}
	}
	pfree(lowunits);
	return scale;
}
#endif

/*
 * The display scale every value of a numeric expression has, as the core
 * computes it, when the plan fixes it: a column of numeric(p, s) has s,
 * which a value of the column is stored with, a constant its own, + and -
 * the larger of their arguments', * their sum, negation and abs their
 * argument's, numeric of an integer 0, extract its field's
 * (extract_scale); -1 when it depends on the row (a
 * numeric without a typmod, a parameter), passes 18, or for anything else.
 * A row whose value turns out of another scale is written as a numeric,
 * so the scale only chooses where decimals go.
 */
static int
numeric_scale(Node *node)
{
	const TessFunction *function;
	List	   *args;
	Oid			opno;
	Oid			inputcollid;
	int			left;
	int			right;

	check_stack_depth();
	node = expand(node);
	if (node == NULL)
		return -1;
	node = strip_relabel(node);
	if (exprType(node) != NUMERICOID)
		return -1;
	if (IsA(node, Var))
	{
		int32		typmod = ((Var *) node)->vartypmod;
		int			scale;

		if (typmod < (int32) VARHDRSZ)
			return -1;
		scale = ((((typmod - VARHDRSZ) & 0x7ff) ^ 1024) - 1024);
		return scale >= 0 && scale <= TESS_DECIMAL_DIGITS ? scale : -1;
	}
	if (IsA(node, Const))
	{
		const TessKernelOps *kernels = tess_runtime_kernels();
		TessStatus	status = TESS_STRUCT_INITIALIZER(TessStatus);
		int64		value;
		int			scale;
		bool		found;

		if (((Const *) node)->constisnull || kernels == NULL)
			return -1;
		if (kernels->decimal_read_datum(((Const *) node)->constvalue, &value, &scale,
										&found, &status) != TESS_OK)
			tess_status_report(&status);
		return found ? scale : -1;
	}
	if (!IsA(node, OpExpr) && !IsA(node, FuncExpr))
		return -1;
	function = call_of(node, &args, &opno, &inputcollid);
	if (function == NULL)
		return -1;
	switch (function->funcid)
	{
		case F_NUMERIC_ADD:
		case F_NUMERIC_SUB:
		case F_NUMERIC_MUL:
			left = numeric_scale(linitial(args));
			right = numeric_scale(lsecond(args));
			if (left < 0 || right < 0)
				return -1;
			if (function->funcid != F_NUMERIC_MUL)
				return Max(left, right);
			return left + right <= TESS_DECIMAL_DIGITS ? left + right : -1;
		case F_NUMERIC_UMINUS:
		case F_NUMERIC_ABS:
			return numeric_scale(linitial(args));
		case F_NUMERIC_INT2:
		case F_NUMERIC_INT4:
		case F_NUMERIC_INT8:
			return 0;
#if TESS_PG_MAJOR >= 14
		/* Before PostgreSQL 14 EXTRACT is date_part, a float8: no kernel. */
		case F_EXTRACT_TEXT_DATE:
			return extract_scale(linitial(args), false);
		case F_EXTRACT_TEXT_TIMESTAMP:
		case F_EXTRACT_TEXT_TIMESTAMPTZ:
			return extract_scale(linitial(args), true);
#endif
		default:
			return -1;
	}
}

/*
 * Set up the call of node, whose column argument was compiled already;
 * the operand, when there is one, is compiled here as an expression of
 * its own.
 */
static void
init_step(Step *step, Node *node, int column_arg, int column_operand,
		  PlanState *parent, TessExprResolveVar resolve, void *context)
{
	List	   *args;
	Oid			opno;
	Oid			inputcollid;
	const TessFunction *function = call_of(node, &args, &opno, &inputcollid);
	int			index = 0;

	step->function = function;
	step->inputcollid = inputcollid;
	step->nargs = list_length(args);
	step->column_arg = column_arg;
	step->column_operand = column_operand;
	step->operand = NULL;
	step->reads_decimals = (function->flags & TESS_FUNCTION_DECIMALS) != 0;
	step->scale = step->reads_decimals && function->kind == TESS_FUNCTION_VALUE ?
		numeric_scale(node) : -1;
	if (column_operand >= 0)
	{
		Node	   *operand = list_nth(args, column_operand);

		step->operand = new_expr(operand, resolve);
		compile_value(step->operand, operand, parent, resolve, context);
	}
	if (column_arg != 0 && (function->flags & TESS_FUNCTION_ANY_SHAPE) == 0)
	{
		/* 7 - x has no commutator; 7 < x becomes x > 7 for a predicate. */
		step->function = commuted(opno, inputcollid, function->kind);
		step->column_arg = 0;
	}
	step->reads_bytes = (step->function->flags & TESS_FUNCTION_BYTES) != 0;
	foreach_ptr(Node, arg, args)
	{
		int			position = index++;

		if (position == column_arg || position == column_operand)
			continue;
		/* With the column moved first, the scalar moves to the other side. */
		if (step->column_arg != column_arg)
			position = column_arg;
		step->scalars[position] = ExecInitExpr((Expr *) arg, parent);
	}
}

static void
append_step(TessExpr *expr, Node *node, int column_arg, int column_operand,
			PlanState *parent, TessExprResolveVar resolve, void *context)
{
	expr->steps = expr->steps == NULL ? palloc0_array(Step, 1) :
		repalloc0_array(expr->steps, Step, expr->nsteps, expr->nsteps + 1);
	init_step(&expr->steps[expr->nsteps++], node, column_arg, column_operand,
			  parent, resolve, context);
}

static void
compile_value(TessExpr *expr, Node *node, PlanState *parent,
			  TessExprResolveVar resolve, void *context)
{
	List	   *args;
	Oid			opno;
	Oid			inputcollid;
	int			nvars;
	int			column_arg;
	int			column_operand;

	check_stack_depth();
	node = expand(node);
	if (IsA(node, Var))
	{
		expr->column = resolve((const Var *) node, context);
		if (expr->column < 0)
			elog(ERROR, "Tessera expression input column is unavailable");
		return;
	}
	if (!analyze_value(node, 0, &nvars))
		elog(ERROR, "Tessera received an unsupported batch expression");
	if (nvars == 0)
	{
		expr->scalar_value = ExecInitExpr((Expr *) node, parent);
		return;
	}
	if (IsA(node, CaseExpr) || IsA(node, CoalesceExpr) || IsA(node, NullIfExpr) ||
		IsA(node, MinMaxExpr))
	{
		expr->choice = compile_choice(node, parent, resolve, context);
		return;
	}
	call_of(node, &args, &opno, &inputcollid);
	(void) analyze_args(args, 0, &nvars, &column_arg, &column_operand);
	compile_value(expr, list_nth(args, column_arg), parent, resolve, context);
	append_step(expr, node, column_arg, column_operand, parent, resolve,
				context);
}

/* A supported conditional value, compiled: its conditions and values. */
static Choice *
compile_choice(Node *node, PlanState *parent, TessExprResolveVar resolve,
			   void *context)
{
	Choice	   *choice = palloc0_object(Choice);
	int			index = 0;

	if (IsA(node, CaseExpr))
	{
		CaseExpr   *case_expr = (CaseExpr *) node;

		choice->kind = CHOICE_CASE;
		choice->nvalues = list_length(case_expr->args) + 1;
		choice->conds = palloc_array(Cond *, choice->nvalues);
		choice->values = palloc_array(TessExpr *, choice->nvalues);
		foreach_node(CaseWhen, when, case_expr->args)
		{
			choice->conds[index] = compile_cond((Node *) when->expr, parent,
												resolve, context);
			choice->values[index++] = tess_expr_compile_value((Node *) when->result,
															  parent, resolve,
															  context);
		}
		choice->values[index] = tess_expr_compile_value((Node *) case_expr->defresult,
														parent, resolve, context);
	}
	else if (IsA(node, MinMaxExpr))
	{
		MinMaxExpr *minmax = (MinMaxExpr *) node;

		choice->kind = CHOICE_MINMAX;
		minmax_functions(minmax, &choice->function, &choice->loses);
		choice->inputcollid = minmax->inputcollid;
		choice->nvalues = list_length(minmax->args);
		choice->values = palloc_array(TessExpr *, choice->nvalues);
		foreach_ptr(Node, arg, minmax->args)
			choice->values[index++] = tess_expr_compile_value(arg, parent, resolve,
															  context);
	}
	else if (IsA(node, CoalesceExpr))
	{
		CoalesceExpr *coalesce = (CoalesceExpr *) node;

		choice->kind = CHOICE_COALESCE;
		choice->nvalues = list_length(coalesce->args);
		choice->values = palloc_array(TessExpr *, choice->nvalues);
		foreach_ptr(Node, arg, coalesce->args)
			choice->values[index++] = tess_expr_compile_value(arg, parent, resolve,
															  context);
	}
	else
	{
		NullIfExpr *nullif = (NullIfExpr *) node;
		Node	   *right = lsecond(nullif->args);
		int			right_vars;

		choice->kind = CHOICE_NULLIF;
		set_opfuncid((OpExpr *) nullif);
		choice->function = tess_runtime_api()->functions->find(nullif->opfuncid);
		choice->inputcollid = nullif->inputcollid;
		choice->nvalues = 1;
		choice->values = palloc_array(TessExpr *, 1);
		choice->values[0] = tess_expr_compile_value(linitial(nullif->args), parent,
													resolve, context);
		(void) analyze_value(right, 0, &right_vars);
		if (right_vars > 0)
			choice->right = tess_expr_compile_value(right, parent, resolve, context);
		else
			choice->right_scalar = ExecInitExpr((Expr *) right, parent);
	}
	return choice;
}

static TessExpr *
new_expr(Node *node, TessExprResolveVar resolve)
{
	TessExpr   *expr;

	if (node == NULL || resolve == NULL)
		elog(ERROR, "Tessera expression requires a node and a column resolver");
	expr = palloc0_object(TessExpr);
	expr->context = CurrentMemoryContext;
	expr->column = -1;
	expr->status = (TessStatus) TESS_STRUCT_INITIALIZER(TessStatus);
	return expr;
}

TessExpr *
tess_expr_compile_value(Node *node, PlanState *parent,
						TessExprResolveVar resolve, void *context)
{
	TessExpr   *expr = new_expr(node, resolve);

	if (!tess_expr_supports_value(node, 0))
		elog(ERROR, "Tessera received an unsupported batch expression");
	compile_value(expr, node, parent, resolve, context);
	return expr;
}

/* A supported condition, compiled: its filters and values, its scratch. */
static Cond *
compile_cond(Node *node, PlanState *parent, TessExprResolveVar resolve,
			 void *context)
{
	Cond	   *cond = palloc0_object(Cond);
	int			column_arg;
	int			column_operand;

	check_stack_depth();
	node = distinct_condition(bool_condition(expand(node)));
	if (IsA(node, BoolExpr))
	{
		BoolExpr   *bool_expr = (BoolExpr *) node;
		int			index = 0;

		cond->kind = bool_expr->boolop == AND_EXPR ? COND_AND :
			bool_expr->boolop == OR_EXPR ? COND_OR : COND_NOT;
		cond->nargs = list_length(bool_expr->args);
		cond->args = palloc_array(Cond *, cond->nargs);
		foreach_ptr(Node, arg, bool_expr->args)
			cond->args[index++] = compile_cond(arg, parent, resolve, context);
	}
	else if (IsA(node, NullTest))
	{
		NullTest   *test = (NullTest *) node;

		cond->kind = COND_NULL_TEST;
		cond->is_null = test->nulltesttype == IS_NULL;
		cond->expr = tess_expr_compile_value((Node *) test->arg, parent,
											 resolve, context);
	}
	else if (IsA(node, BooleanTest))
	{
		BooleanTest *test = (BooleanTest *) node;

		cond->kind = COND_BOOL_TEST;
		cond->test = test->booltesttype;
		cond->nargs = 1;
		cond->args = palloc_array(Cond *, 1);
		cond->args[0] = compile_cond((Node *) test->arg, parent, resolve,
									 context);
	}
	else if (IsA(node, ScalarArrayOpExpr) &&
			 set_supported((ScalarArrayOpExpr *) node, 0))
	{
		ScalarArrayOpExpr *array_op = (ScalarArrayOpExpr *) node;
		Const	   *array = (Const *) strip_relabel(lsecond(array_op->args));
		ArrayType  *elements = DatumGetArrayTypeP(array->constvalue);
		Oid			element_type = ARR_ELEMTYPE(elements);
		bool		element_wide;
		int16		typlen;
		bool		byval;
		char		align;
		Datum	   *values;
		bool	   *nulls;
		int			count;

		if (!set_key_kind(element_type, &element_wide))
			elog(ERROR, "Tessera received an unsupported batch condition");
		cond->kind = COND_SET;
		cond->use_or = array_op->useOr;
		cond->kernels = tess_runtime_kernels();
		(void) set_key_kind(exprType(linitial(array_op->args)), &cond->wide);
		get_typlenbyvalalign(element_type, &typlen, &byval, &align);
		deconstruct_array(elements, element_type, typlen, byval, align, &values, &nulls,
						  &count);
		cond->keys = palloc_array(int64, Max(count, 1));
		/*
		 * The array has no small limit here: its copy and the removal of
		 * its repeats turn every 1024 elements, and the sort checks too.
		 */
		for (int index = 0; index < count; index++)
		{
			if (index % 1024 == 0)
				tess_loop_turn("set keys");
			if (nulls[index])
				cond->has_null = true;
			else
				cond->keys[cond->nkeys++] = set_key(values[index], element_wide);
		}
		qsort_interruptible(cond->keys, cond->nkeys, sizeof(int64), compare_keys, NULL);
		/* Without repeats; an int4 value equals no key beyond its range. */
		{
			int			kept = 0;

			if (!cond->wide)
				cond->narrow_keys = palloc_array(int32, Max(cond->nkeys, 1));
			for (int index = 0; index < cond->nkeys; index++)
			{
				int64		key = cond->keys[index];

				if (index % 1024 == 0)
					tess_loop_turn("set repeats");
				if (kept > 0 && cond->keys[kept - 1] == key)
					continue;
				if (!cond->wide && (key < PG_INT32_MIN || key > PG_INT32_MAX))
					continue;
				if (!cond->wide)
					cond->narrow_keys[kept] = (int32) key;
				cond->keys[kept++] = key;
			}
			cond->nkeys = kept;
		}
		cond->expr = tess_expr_compile_value(linitial(array_op->args), parent, resolve,
											 context);
	}
	else if (IsA(node, ScalarArrayOpExpr))
	{
		List	   *clauses = array_clauses((ScalarArrayOpExpr *) node);
		Node	   *value = NULL;
		int			index = 0;

		cond->kind = COND_ARRAY;
		cond->use_or = ((ScalarArrayOpExpr *) node)->useOr;
		cond->nelements = list_length(clauses);
		cond->elements = palloc_array(Datum, Max(cond->nelements, 1));
		cond->element_nulls = palloc0_array(bool, Max(cond->nelements, 1));
		foreach_ptr(Node, clause, clauses)
		{
			List	   *args;
			Oid			opno;
			Const	   *element;

			cond->function = call_of(clause, &args, &opno, &cond->inputcollid);
			element = (Const *) strip_relabel(lsecond(args));
			if (value == NULL)
				value = linitial(args);
			if (!IsA(element, Const) || !equal(value, linitial(args)))
				elog(ERROR, "Tessera received an unsupported batch condition");
			cond->elements[index] = element->constvalue;
			if (element->constisnull)
			{
				cond->has_null = true;
				cond->elements[index] = (Datum) 0;
			}
			cond->element_nulls[index++] = element->constisnull;
		}
		cond->expr = tess_expr_compile_value(value, parent, resolve, context);
	}
	else if (analyze_filter(node, 0, &column_arg, &column_operand))
	{
		cond->kind = COND_LEAF;
		cond->expr = tess_expr_compile_filter(node, parent, resolve, context);
	}
	else
		elog(ERROR, "Tessera received an unsupported batch condition");
	return cond;
}

TessExpr *
tess_expr_compile_filter(Node *node, PlanState *parent,
						 TessExprResolveVar resolve, void *context)
{
	TessExpr   *expr = new_expr(node, resolve);
	List	   *args;
	Oid			opno;
	Oid			inputcollid;
	int			column_arg;
	int			column_operand;

	if (!analyze_filter(node, 0, &column_arg, &column_operand))
	{
		if (!analyze_cond(node, 0))
			elog(ERROR, "Tessera received an unsupported batch filter");
		expr->cond = compile_cond(node, parent, resolve, context);
		expr->filter = true;
		return expr;
	}
	node = expand(node);
	call_of(node, &args, &opno, &inputcollid);
	compile_value(expr, list_nth(args, column_arg), parent, resolve, context);
	init_step(&expr->predicate, node, column_arg, column_operand, parent,
			  resolve, context);
	expr->filter = true;
	return expr;
}

int
tess_expr_input_column(const TessExpr *expr)
{
	return expr->column;
}

/* Whether expr is the batch's column alone. */
static bool
bare_column(const TessExpr *expr, int column)
{
	return expr != NULL && expr->column == column && expr->nsteps == 0 &&
		expr->choice == NULL;
}

static bool cond_reads_bytes(const Cond *cond, int column);

bool
tess_expr_reads_bytes(const TessExpr *expr, int column)
{
	if (expr == NULL)
		return false;
	check_stack_depth();
	/* The first function of a chain over the column, or a filter's predicate. */
	if (expr->column == column && expr->choice == NULL &&
		(expr->nsteps > 0 ? expr->steps[0].reads_bytes :
		 expr->filter && expr->predicate.reads_bytes))
		return true;
	for (int index = 0; index < expr->nsteps; index++)
	{
		const Step *step = &expr->steps[index];

		if ((step->reads_bytes && bare_column(step->operand, column)) ||
			tess_expr_reads_bytes(step->operand, column))
			return true;
	}
	if (expr->filter &&
		((expr->predicate.reads_bytes && bare_column(expr->predicate.operand, column)) ||
		 tess_expr_reads_bytes(expr->predicate.operand, column)))
		return true;
	if (cond_reads_bytes(expr->cond, column))
		return true;
	if (expr->choice != NULL)
	{
		const Choice *choice = expr->choice;

		for (int index = 0; index < choice->nvalues; index++)
			if (tess_expr_reads_bytes(choice->values[index], column) ||
				(choice->conds != NULL && index < choice->nvalues - 1 &&
				 cond_reads_bytes(choice->conds[index], column)))
				return true;
		if (tess_expr_reads_bytes(choice->right, column))
			return true;
	}
	return false;
}

/* tess_expr_reads_bytes of a condition: its filters, IN lists and parts. */
static bool
cond_reads_bytes(const Cond *cond, int column)
{
	if (cond == NULL)
		return false;
	check_stack_depth();
	if (cond->kind == COND_ARRAY && (cond->function->flags & TESS_FUNCTION_BYTES) != 0 &&
		bare_column(cond->expr, column))
		return true;
	if (tess_expr_reads_bytes(cond->expr, column))
		return true;
	for (int index = 0; index < cond->nargs; index++)
		if (cond_reads_bytes(cond->args[index], column))
			return true;
	return false;
}

/*
 * Compute over rows, the bound batch's selection or a subset of it, from
 * now on; the operands follow, and results are computed anew.
 */
static void
bind_selection(TessExpr *expr, TessRowMask *rows)
{
	check_stack_depth();
	expr->rows = rows;
	expr->ready = false;
	for (int index = 0; index < expr->nsteps; index++)
		if (expr->steps[index].operand != NULL)
			bind_selection(expr->steps[index].operand, rows);
	if (expr->filter && expr->predicate.operand != NULL)
		bind_selection(expr->predicate.operand, rows);
}

/* Every filter and value of a condition, bound to the batch. */
static void
bind_cond(Cond *cond, TessBatch *batch, ExprContext *econtext,
		  TessColumnPurpose purpose)
{
	check_stack_depth();
	if (cond->expr != NULL)
		tess_expr_bind(cond->expr, batch, econtext, purpose);
	for (int index = 0; index < cond->nargs; index++)
		bind_cond(cond->args[index], batch, econtext, purpose);
}

void
tess_expr_bind(TessExpr *expr, TessBatch *batch, ExprContext *econtext,
			   TessColumnPurpose purpose)
{
	if (batch == NULL || econtext == NULL)
		elog(ERROR, "Tessera expression requires a batch and an expression context");
	check_stack_depth();
	expr->batch = batch;
	expr->econtext = econtext;
	expr->purpose = purpose;
	if (expr->values_context != NULL)
		MemoryContextReset(expr->values_context);
	for (int index = 0; index < expr->nsteps; index++)
		if (expr->steps[index].operand != NULL)
			tess_expr_bind(expr->steps[index].operand, batch, econtext, purpose);
	if (expr->filter && expr->predicate.operand != NULL)
		tess_expr_bind(expr->predicate.operand, batch, econtext, purpose);
	if (expr->cond != NULL)
		bind_cond(expr->cond, batch, econtext, purpose);
	if (expr->choice != NULL)
	{
		Choice	   *choice = expr->choice;

		for (int index = 0; index < choice->nvalues; index++)
		{
			tess_expr_bind(choice->values[index], batch, econtext, purpose);
			if (choice->conds != NULL && index < choice->nvalues - 1)
				bind_cond(choice->conds[index], batch, econtext, purpose);
		}
		if (choice->right != NULL)
			tess_expr_bind(choice->right, batch, econtext, purpose);
	}
	bind_selection(expr, &batch->rows);
}

/* Scratch for nrows rows; values stay initialized as placeholders. */
static void
ensure_capacity(TessExpr *expr, int nrows)
{
	MemoryContext oldcontext;
	int			nwords = tess_row_mask_word_count(nrows);

	if (expr->capacity >= nrows)
		return;
	oldcontext = MemoryContextSwitchTo(expr->context);
	for (int set = 0; set < 2; set++)
	{
		if (expr->values[set] != NULL)
		{
			pfree(expr->values[set]);
			pfree(expr->isnull[set]);
			pfree(expr->ints[set]);
			pfree(expr->bits[set]);
			pfree(expr->decimals[set]);
		}
		expr->values[set] = palloc0_array(Datum, nrows);
		expr->isnull[set] = palloc0_array(bool, nrows);
		expr->ints[set] = palloc0_array(int32, nrows);
		expr->bits[set] = palloc0_array(uint64, nwords);
		expr->decimals[set] = palloc0_array(uint64, nwords);
	}
	if (expr->numerics != NULL)
		pfree(expr->numerics);
	expr->numerics = palloc0_array(Datum, nrows);
	expr->capacity = nrows;
	MemoryContextSwitchTo(oldcontext);
}

/*
 * Broadcast one scalar, or its NULL, into a set: every row of the batch is
 * written, as finish_step writes every row of a word, so that the fill is
 * a plain loop and two block copies; the non-NULL mask is the batch's
 * selected rows, or empty for a NULL.
 */
static void
fill_scalar(TessExpr *expr, int set, Datum value, bool isnull)
{
	const TessRowMask *rows = expr->rows;
	int			nrows = rows->nrows;
	Size		mask_size = sizeof(uint64) * tess_row_mask_word_count(nrows);
	Datum	   *values = expr->values[set];

	if (isnull)
		value = (Datum) 0;
	for (int row = 0; row < nrows; row++)
		values[row] = value;
	memset(expr->isnull[set], isnull, nrows);
	if (isnull || mask_size == 0)
		memset(expr->bits[set], 0, mask_size);
	else
		memcpy(expr->bits[set], rows->bits, mask_size);
}

/*
 * Turn a step's results into the next column: Datums and NULL flags, word
 * by word over the batch's rows rather than row by row over the selected
 * ones. Every row of a word with selected rows is written: the value is
 * widened without a condition and the flag comes from the mask's bit, so
 * a row the step left out gets a placeholder and NULL, which is allowed in
 * the chain's own scratch arrays and lets the compiler vectorize.
 */
static void
finish_step(TessExpr *expr, int set, TessResultFormat format)
{
	const TessRowMask *rows = expr->rows;
	int			nrows = rows->nrows;
	int			nwords = tess_row_mask_word_count(nrows);
	const uint64 *present = expr->bits[set];
	Datum	   *values = expr->values[set];
	bool	   *isnull = expr->isnull[set];
	const int32 *ints = expr->ints[set];

	for (int word = 0; word < nwords; word++)
	{
		int			first = word * 64;
		int			count = Min(64, nrows - first);
		uint64		bits = present[word];

		if (rows->bits[word] == 0)
			continue;
		if (format == TESS_RESULT_INT32)
			for (int i = 0; i < count; i++)
				values[first + i] = Int32GetDatum(ints[first + i]);
		for (int i = 0; i < count; i++)
			isnull[first + i] = ((bits >> i) & 1) == 0;
	}
}

/*
 * Whether a consumer of decimals should read expr's: a chain's are made
 * anyway, a bare column's cost its provider a pass that pays only when
 * another expression reads the column too.
 */
static inline bool
wants_decimals(const TessExpr *expr)
{
	return expr->nsteps > 0 || expr->input_shared;
}

static void collect_cond_inputs(Cond *cond, List **inputs);

/* The expressions of a tree that read a column of the batch. */
static void
collect_inputs(TessExpr *expr, List **inputs)
{
	if (expr == NULL)
		return;
	if (expr->column >= 0)
		*inputs = lappend(*inputs, expr);
	for (int index = 0; index < expr->nsteps; index++)
		collect_inputs(expr->steps[index].operand, inputs);
	if (expr->filter)
		collect_inputs(expr->predicate.operand, inputs);
	if (expr->cond != NULL)
		collect_cond_inputs(expr->cond, inputs);
	if (expr->choice != NULL)
	{
		Choice	   *choice = expr->choice;

		for (int index = 0; index < choice->nvalues; index++)
		{
			collect_inputs(choice->values[index], inputs);
			if (choice->conds != NULL && index < choice->nvalues - 1)
				collect_cond_inputs(choice->conds[index], inputs);
		}
		collect_inputs(choice->right, inputs);
	}
}

static void
collect_cond_inputs(Cond *cond, List **inputs)
{
	if (cond == NULL)
		return;
	collect_inputs(cond->expr, inputs);
	for (int index = 0; index < cond->nargs; index++)
		collect_cond_inputs(cond->args[index], inputs);
}

void
tess_expr_share_inputs(TessExpr **exprs, int nexprs)
{
	List	   *inputs = NIL;

	for (int index = 0; index < nexprs; index++)
		collect_inputs(exprs[index], &inputs);
	foreach_ptr(TessExpr, reader, inputs)
	{
		int			readers = 0;

		foreach_ptr(TessExpr, other, inputs)
			readers += other->column == reader->column;
		reader->input_shared = readers > 1;
	}
	list_free(inputs);
}

/*
 * The expression's input column in the bytes form over its selection,
 * for a function that reads it: an expression that is the batch's column,
 * or whose chain starts from it, where the batch offers the form; NULL
 * otherwise. In an assert build, the first and the last byte of every row
 * are read, so that a sanitizer sees a pointer that outlived its bytes.
 */
static const TessBytesColumn *
input_bytes(TessExpr *expr)
{
	TessBytesColumn *bytes = &expr->bytes;

	if (expr->column < 0 || expr->batch == NULL ||
		!tess_batch_bytes_column(expr->batch, expr->column, expr->rows, bytes))
		return NULL;
	if (bytes->nrows != expr->rows->nrows || bytes->isnull == NULL || bytes->data == NULL ||
		bytes->lengths == NULL)
		elog(ERROR, "Tessera batch returned an invalid bytes column");
#ifdef USE_ASSERT_CHECKING
	for (int row = -1; (row = tess_row_mask_next(expr->rows, row)) >= 0;)
	{
		const volatile char *data = bytes->data[row];

		if (bytes->isnull[row])
			continue;
		Assert(data != NULL);
		if (bytes->lengths[row] == 0)
			continue;
		(void) data[0];
		(void) data[bytes->lengths[row] - 1];
	}
#endif
	return bytes;
}

/*
 * The column of a bare column's expression as a step's argument: in the
 * bytes form where the step reads it and the batch offers it, its Datum
 * values otherwise.
 */
static const TessDatumColumn *
operand_column(Step *step, TessExpr *operand, const TessBytesColumn **bytes)
{
	*bytes = NULL;
	if (step->reads_bytes && operand->nsteps == 0 && operand->choice == NULL &&
		(*bytes = input_bytes(operand)) != NULL)
		return NULL;
	return step->reads_decimals && wants_decimals(operand) ?
		tess_expr_get_decimal_column(operand) :
		tess_expr_get_column(operand);
}

/*
 * The call's arguments: the column, or its bytes form when column_bytes
 * is given, the operand computed over the current selection, and the
 * scalars; bytes gets each argument's bytes form, or NULL. True when a
 * scalar is NULL.
 */
static bool
build_args(TessExpr *expr, Step *step, const TessDatumColumn *column,
		   const TessBytesColumn *column_bytes, TessFunctionArg *args,
		   const TessBytesColumn **bytes)
{
	bool		scalar_null = false;

	for (int position = 0; position < step->nargs; position++)
	{
		args[position] = (TessFunctionArg)
			TESS_STRUCT_INITIALIZER(TessFunctionArg);
		bytes[position] = NULL;
		if (position == step->column_arg)
		{
			args[position].column = column_bytes != NULL ? NULL : column;
			bytes[position] = column_bytes;
		}
		else if (position == step->column_operand)
		{
			/* The selection may have narrowed since the operand was computed. */
			step->operand->ready = false;
			args[position].column = operand_column(step, step->operand, &bytes[position]);
		}
		else
		{
			bool		isnull;

			args[position].scalar =
				ExecEvalExprSwitchContext(step->scalars[position],
										  expr->econtext, &isnull);
			scalar_null |= isnull;
		}
	}
	return scalar_null;
}

/* Run one step over the selected rows; a failure is raised here. */
static void
call_step(TessExpr *expr, const Step *step, const TessFunctionArg *args,
		  const TessBytesColumn *const *bytes, void *values, TessRowMask *non_nulls,
		  TessRowMask *decimals)
{
	TessFunctionCall call = TESS_STRUCT_INITIALIZER(TessFunctionCall);

	/* A shorter batch than the last leaves stale bits past its rows. */
	if (non_nulls != NULL)
		memset(non_nulls->bits, 0,
			   sizeof(uint64) * tess_row_mask_word_count(non_nulls->nrows));
	if (decimals != NULL)
	{
		memset(decimals->bits, 0,
			   sizeof(uint64) * tess_row_mask_word_count(decimals->nrows));
		call.decimal_rows = decimals;
		call.result_scale = step->scale;
	}
	call.function = step->function;
	call.nargs = step->nargs;
	call.args = args;
	for (int position = 0; step->reads_bytes && position < step->nargs; position++)
		if (bytes[position] != NULL)
			call.bytes = bytes;
	call.inputcollid = step->inputcollid;
	call.rows = expr->rows;
	call.values = values;
	call.non_nulls = non_nulls;
	if (expr->values_context == NULL)
		expr->values_context = AllocSetContextCreate(expr->context,
													 "Tessera expression values",
													 ALLOCSET_DEFAULT_SIZES);
	call.context = expr->values_context;
	call.status = &expr->status;
	if (step->function->evaluate(&call) != TESS_OK)
		tess_status_report(&expr->status);
}

/*
 * A predicate over column, or column_bytes in the bytes form, and a
 * scalar, narrowing rows in place; a failure is raised here with value's
 * status.
 */
static void
call_predicate(TessExpr *value, const TessFunction *function,
			   Oid inputcollid, const TessDatumColumn *column,
			   const TessBytesColumn *column_bytes,
			   const TessDatumColumn *operand, Datum scalar, TessRowMask *rows)
{
	TessFunctionCall call = TESS_STRUCT_INITIALIZER(TessFunctionCall);
	TessFunctionArg args[2];
	const TessBytesColumn *bytes[2] = {column_bytes, NULL};

	args[0] = (TessFunctionArg) TESS_STRUCT_INITIALIZER(TessFunctionArg);
	args[0].column = column;
	if (column_bytes != NULL)
		call.bytes = bytes;
	args[1] = (TessFunctionArg) TESS_STRUCT_INITIALIZER(TessFunctionArg);
	args[1].column = operand;
	args[1].scalar = scalar;
	call.function = function;
	call.nargs = 2;
	call.args = args;
	call.inputcollid = inputcollid;
	call.rows = rows;
	call.context = value->context;
	call.status = &value->status;
	if (function->evaluate(&call) != TESS_OK)
		tess_status_report(&value->status);
}

/*
 * A column's decimals made numerics into the expression's array of
 * numerics, the other rows' Datums copied: the column's own arrays stay
 * as they are for a consumer of the decimals. The numerics go with the
 * batch's memory.
 */
static void
make_numerics(TessExpr *expr, const TessDatumColumn *from, TessDatumColumn *to)
{
	const TessKernelOps *kernels = tess_runtime_kernels();
	TessStatus	status = TESS_STRUCT_INITIALIZER(TessStatus);
	TessRowMask decimals = {from->nrows, unconstify(uint64 *, from->decimal_rows)};
	int			nrows = from->nrows;
	Datum	   *numerics = expr->numerics;
	Size		len = (Size) tess_row_mask_count(&decimals) * TESS_DECIMAL_NUMERIC_MAX;
	Size		used;

	/* Decimals come from the kernels' functions: they are installed. */
	if (kernels == NULL)
		elog(ERROR, "Tessera decimals need the kernels");
	memcpy(numerics, from->values, sizeof(Datum) * nrows);
	/* A bare column's decimals come before any step has made the context. */
	if (expr->values_context == NULL)
		expr->values_context = AllocSetContextCreate(expr->context,
													 "Tessera expression values",
													 ALLOCSET_DEFAULT_SIZES);
	if (len > 0 &&
		kernels->decimal_write(numerics, NULL, from->decimal_scale, &decimals,
							   MemoryContextAlloc(expr->values_context, len), len,
							   &used, &status) != TESS_OK)
		tess_status_report(&status);
	*to = *from;
	to->values = numerics;
	to->decimal_rows = NULL;
	to->decimal_scale = 0;
}

/*
 * The expression's column over the bound selection, computed once: with
 * the decimals its steps wrote when the consumer reads them, else with
 * numerics in their place.
 */
static const TessDatumColumn *
expr_column(TessExpr *expr, bool decimals)
{
	TessBatch  *batch = expr->batch;
	TessDatumColumn current = TESS_STRUCT_INITIALIZER(TessDatumColumn);
	const TessBytesColumn *current_bytes = NULL;
	uint64	   *current_bits;
	int			nrows;

	if (batch == NULL)
		elog(ERROR, "Tessera expression is not bound to a batch");
	if (expr->cond != NULL)
		elog(ERROR, "Tessera condition has no value column");
	if (expr->ready)
	{
		if (decimals || expr->result.decimal_rows == NULL)
			return &expr->result;
		if (!expr->numerics_ready)
		{
			make_numerics(expr, &expr->result, &expr->result_numerics);
			expr->numerics_ready = true;
		}
		return &expr->result_numerics;
	}
	/* Operands and branches recurse: once a batch, as ExecProcNodeFirst. */
	check_stack_depth();
	nrows = expr->rows->nrows;
	ensure_capacity(expr, nrows);
	/* A first step that reads bytes gets the input so, where offered. */
	if (expr->column >= 0 && expr->nsteps > 0 && expr->steps[0].reads_bytes)
		current_bytes = input_bytes(expr);
	if (current_bytes != NULL)
	{
		/* The first step's result is the first column of the chain's own. */
		current.nrows = nrows;
		current_bits = NULL;
	}
	else if (expr->column >= 0)
	{
		/*
		 * A numeric column another expression of the node reads too: its
		 * decimals, read once a batch by its provider, for a first step
		 * that reads them, or for the consumer of the bare column that
		 * asked.
		 */
		current.accept_decimals = expr->input_shared &&
			(expr->nsteps > 0 ? expr->steps[0].reads_decimals : decimals);
		batch->ops->get_datum_column(batch, expr->column, expr->rows,
									 expr->purpose, &current);
		if (current.values == NULL || current.isnull == NULL ||
			current.nrows != nrows)
			elog(ERROR, "Tessera batch returned an invalid column");
		/* The input's non-NULL rows are not counted unless asked for. */
		current_bits = NULL;
	}
	else if (expr->choice != NULL)
	{
		eval_choice(expr);
		current.values = expr->values[1];
		current.isnull = expr->isnull[1];
		current.nrows = nrows;
		current_bits = expr->bits[1];
	}
	else
	{
		bool		isnull;
		Datum		value = ExecEvalExprSwitchContext(expr->scalar_value,
													  expr->econtext, &isnull);

		fill_scalar(expr, 1, value, isnull);
		current.values = expr->values[1];
		current.isnull = expr->isnull[1];
		current.nrows = nrows;
		current_bits = expr->bits[1];
	}
	for (int index = 0; index < expr->nsteps; index++)
	{
		Step	   *step = &expr->steps[index];
		int			set = index % 2;
		TessFunctionArg args[MAX_ARGS];
		const TessBytesColumn *bytes[MAX_ARGS];
		TessRowMask non_nulls = {nrows, expr->bits[set]};
		TessRowMask decimal_rows = {nrows, expr->decimals[set]};
		bool		wrote_decimals = false;

		/* A step that reads no decimals gets numerics in their place. */
		if (!step->reads_decimals && current.decimal_rows != NULL)
			make_numerics(expr, &current, &current);
		if (build_args(expr, step, &current, current_bytes, args, bytes))
			fill_scalar(expr, set, (Datum) 0, true);
		else
		{
			wrote_decimals = step->scale >= 0;
			call_step(expr, step, args, bytes,
					  step->function->result_format == TESS_RESULT_INT32 ?
					  (void *) expr->ints[set] : (void *) expr->values[set],
					  &non_nulls, wrote_decimals ? &decimal_rows : NULL);
			finish_step(expr, set, step->function->result_format);
		}
		current.values = expr->values[set];
		current.isnull = expr->isnull[set];
		current.nrows = nrows;
		current.decimal_rows = wrote_decimals ? expr->decimals[set] : NULL;
		current.decimal_scale = wrote_decimals ? step->scale : 0;
		current_bits = expr->bits[set];
		current_bytes = NULL;
	}
	expr->result = current;
	expr->non_nulls.nrows = nrows;
	expr->non_nulls.bits = current_bits;
	expr->non_nulls_pending = current_bits == NULL;
	expr->ready = true;
	expr->numerics_ready = false;
	return expr_column(expr, decimals);
}

const TessDatumColumn *
tess_expr_get_column(TessExpr *expr)
{
	return expr_column(expr, false);
}

const TessDatumColumn *
tess_expr_get_decimal_column(TessExpr *expr)
{
	return expr_column(expr, true);
}

const TessRowMask *
tess_expr_non_nulls(TessExpr *expr)
{
	(void) expr_column(expr, true);
	if (expr->non_nulls_pending)
	{
		const TessRowMask *rows = expr->rows;
		uint64	   *bits = expr->bits[1];
		int			row = -1;

		memset(bits, 0, sizeof(uint64) * tess_row_mask_word_count(rows->nrows));
		while ((row = tess_row_mask_next(rows, row)) >= 0)
			if (!expr->result.isnull[row])
				bits[row / 64] |= UINT64CONST(1) << (row % 64);
		expr->non_nulls.bits = bits;
		expr->non_nulls_pending = false;
	}
	return &expr->non_nulls;
}

/*
 * The rows of an expression's selection whose value is not NULL: for a
 * bare column that a function with the flag reads (reads_bytes), from
 * the bytes form where the batch offers it, written into scratch, so that
 * no Datum of the column is asked; else from its values.
 */
static const uint64 *
non_null_bits(TessExpr *expr, bool reads_bytes, uint64 *scratch)
{
	const TessBytesColumn *bytes = NULL;

	if (reads_bytes && expr->nsteps == 0 && expr->choice == NULL)
		bytes = input_bytes(expr);
	if (bytes == NULL)
		return tess_expr_non_nulls(expr)->bits;
	memset(scratch, 0, sizeof(uint64) * tess_row_mask_word_count(expr->rows->nrows));
	for (int row = -1; (row = tess_row_mask_next(expr->rows, row)) >= 0;)
		if (!bytes->isnull[row])
			scratch[row / 64] |= UINT64CONST(1) << (row % 64);
	return scratch;
}

/* The masks of a condition node sized for nrows rows, cleared. */
static void
cond_masks(Cond *cond, int nrows)
{
	int			nwords = tess_row_mask_word_count(nrows);
	TessRowMask *masks[] = {&cond->truth, &cond->unknown, &cond->rest,
	&cond->all_true, &cond->work};

	if (cond->capacity < nwords)
	{
		MemoryContext oldcontext = MemoryContextSwitchTo(GetMemoryChunkContext(cond));

		for (int index = 0; index < lengthof(masks); index++)
		{
			if (masks[index]->bits != NULL)
				pfree(masks[index]->bits);
			masks[index]->bits = palloc_array(uint64, Max(nwords, 1));
		}
		cond->capacity = nwords;
		MemoryContextSwitchTo(oldcontext);
	}
	for (int index = 0; index < lengthof(masks); index++)
	{
		masks[index]->nrows = nrows;
		memset(masks[index]->bits, 0, sizeof(uint64) * Max(nwords, 1));
	}
}

/* Whether no row of the mask is set. */
static bool
mask_empty(const TessRowMask *mask)
{
	int			nwords = tess_row_mask_word_count(mask->nrows);

	for (int word = 0; word < nwords; word++)
		if (mask->bits[word] != 0)
			return false;
	return true;
}

/* The leaf's scalar arguments: whether one of them is NULL. */
static bool
scalar_null(TessExpr *expr)
{
	const Step *step = &expr->predicate;

	for (int position = 0; position < step->nargs; position++)
	{
		bool		isnull;

		if (position == step->column_arg || position == step->column_operand)
			continue;
		(void) ExecEvalExprSwitchContext(step->scalars[position],
										 expr->econtext, &isnull);
		if (isnull)
			return true;
	}
	return false;
}

/*
 * Evaluate a condition over the selection rows, a subset of the bound
 * batch's: cond->truth receives the rows where it is true and, when
 * unknown is asked for, cond->unknown those where it is NULL; the others
 * are false. A child runs only over the rows the executor would evaluate
 * it for: the right side of an OR where the left is not true, of an AND
 * where the left is not false, so a failure falls on the same rows.
 */
static void
eval_cond(Cond *cond, const TessRowMask *rows, bool want_unknown)
{
	int			nrows = rows->nrows;
	int			nwords = tess_row_mask_word_count(nrows);
	uint64	   *truth;
	uint64	   *unknown;
	uint64	   *rest;

	check_stack_depth();
	cond_masks(cond, nrows);
	truth = cond->truth.bits;
	unknown = cond->unknown.bits;
	rest = cond->rest.bits;
	switch (cond->kind)
	{
		case COND_LEAF:
			memcpy(truth, rows->bits, sizeof(uint64) * nwords);
			bind_selection(cond->expr, &cond->truth);
			if (want_unknown)
			{
				/* NULL in the value, the operand or a scalar. */
				if (scalar_null(cond->expr))
					memcpy(unknown, rows->bits, sizeof(uint64) * nwords);
				else
				{
					const Step *predicate = &cond->expr->predicate;
					const uint64 *value = non_null_bits(cond->expr, predicate->reads_bytes,
														cond->rest.bits);
					const uint64 *operand = predicate->operand != NULL ?
						non_null_bits(predicate->operand, predicate->reads_bytes,
									  cond->work.bits) : NULL;

					for (int word = 0; word < nwords; word++)
						unknown[word] = rows->bits[word] &
							~(value[word] & (operand != NULL ? operand[word] : ~UINT64CONST(0)));
				}
			}
			tess_expr_apply_filter(cond->expr);
			break;
		case COND_OR:
			memcpy(rest, rows->bits, sizeof(uint64) * nwords);
			for (int index = 0; index < cond->nargs && !mask_empty(&cond->rest); index++)
			{
				Cond	   *arg = cond->args[index];

				eval_cond(arg, &cond->rest, want_unknown);
				for (int word = 0; word < nwords; word++)
				{
					truth[word] |= arg->truth.bits[word];
					if (want_unknown)
						unknown[word] |= arg->unknown.bits[word];
					rest[word] &= ~arg->truth.bits[word];
				}
			}
			for (int word = 0; word < nwords; word++)
				unknown[word] &= ~truth[word];
			break;
		case COND_AND:
			memcpy(rest, rows->bits, sizeof(uint64) * nwords);
			memcpy(cond->all_true.bits, rows->bits, sizeof(uint64) * nwords);
			for (int index = 0; index < cond->nargs && !mask_empty(&cond->rest); index++)
			{
				Cond	   *arg = cond->args[index];
				bool		last = index == cond->nargs - 1;

				/* The next child runs where this one is true or unknown. */
				eval_cond(arg, &cond->rest, !last || want_unknown);
				for (int word = 0; word < nwords; word++)
				{
					cond->all_true.bits[word] &= arg->truth.bits[word];
					rest[word] = arg->truth.bits[word] |
						(!last || want_unknown ? arg->unknown.bits[word] : 0);
				}
			}
			for (int word = 0; word < nwords; word++)
			{
				truth[word] = cond->all_true.bits[word];
				if (want_unknown)
					unknown[word] = rest[word] & ~truth[word];
			}
			break;
		case COND_NOT:
			eval_cond(cond->args[0], rows, true);
			for (int word = 0; word < nwords; word++)
			{
				truth[word] = rows->bits[word] & ~cond->args[0]->truth.bits[word] &
					~cond->args[0]->unknown.bits[word];
				unknown[word] = cond->args[0]->unknown.bits[word];
			}
			break;
		case COND_NULL_TEST:
			{
				const TessRowMask *present;

				memcpy(rest, rows->bits, sizeof(uint64) * nwords);
				bind_selection(cond->expr, &cond->rest);
				present = tess_expr_non_nulls(cond->expr);
				for (int word = 0; word < nwords; word++)
					truth[word] = rows->bits[word] &
						(cond->is_null ? ~present->bits[word] : present->bits[word]);
				break;
			}
		case COND_ARRAY:
			{
				const TessDatumColumn *column = NULL;
				const TessBytesColumn *column_bytes = NULL;
				uint64	   *present = cond->all_true.bits;
				uint64	   *work = cond->work.bits;

				/* x once, over the selection: a bare column as bytes, where offered. */
				memcpy(rest, rows->bits, sizeof(uint64) * nwords);
				bind_selection(cond->expr, &cond->rest);
				if ((cond->function->flags & TESS_FUNCTION_BYTES) != 0 &&
					cond->expr->nsteps == 0 && cond->expr->choice == NULL)
					column_bytes = input_bytes(cond->expr);
				if (column_bytes == NULL)
					column = (cond->function->flags & TESS_FUNCTION_DECIMALS) != 0 &&
						wants_decimals(cond->expr) ?
						tess_expr_get_decimal_column(cond->expr) :
						tess_expr_get_column(cond->expr);
				if (want_unknown && column_bytes != NULL)
				{
					memset(present, 0, sizeof(uint64) * nwords);
					for (int row = -1; (row = tess_row_mask_next(&cond->rest, row)) >= 0;)
						if (!column_bytes->isnull[row])
							present[row / 64] |= UINT64CONST(1) << (row % 64);
				}
				else if (want_unknown)
					memcpy(present, tess_expr_non_nulls(cond->expr)->bits,
						   sizeof(uint64) * nwords);
				if (cond->use_or)
				{
					/* Each element over the rows no earlier one matched. */
					for (int index = 0; index < cond->nelements && !mask_empty(&cond->rest); index++)
					{
						if (cond->element_nulls[index])
							continue;
						memcpy(work, rest, sizeof(uint64) * nwords);
						call_predicate(cond->expr, cond->function,
									   cond->inputcollid, column, column_bytes, NULL,
									   cond->elements[index], &cond->work);
						for (int word = 0; word < nwords; word++)
						{
							truth[word] |= work[word];
							rest[word] &= ~work[word];
						}
					}
					if (want_unknown)
						for (int word = 0; word < nwords; word++)
							unknown[word] = rows->bits[word] &
								(~present[word] |
								 (cond->has_null ? present[word] & ~truth[word] : 0));
				}
				else
				{
					/* Each element over the rows every earlier one matched. */
					memcpy(work, rows->bits, sizeof(uint64) * nwords);
					for (int index = 0; index < cond->nelements && !mask_empty(&cond->work); index++)
					{
						if (cond->element_nulls[index])
							continue;
						call_predicate(cond->expr, cond->function,
									   cond->inputcollid, column, column_bytes, NULL,
									   cond->elements[index], &cond->work);
					}
					for (int word = 0; word < nwords; word++)
					{
						truth[word] = cond->has_null ? 0 : work[word];
						if (want_unknown)
							unknown[word] = rows->bits[word] &
								(~present[word] | (cond->has_null ? work[word] : 0));
					}
				}
				break;
			}
		case COND_SET:
			{
				const TessDatumColumn *column;
				uint64	   *present = cond->all_true.bits;
				uint64	   *found = cond->work.bits;

				/* x once, over the selection; each row's word looked up. */
				memcpy(rest, rows->bits, sizeof(uint64) * nwords);
				bind_selection(cond->expr, &cond->rest);
				column = tess_expr_get_column(cond->expr);
				if ((cond->wide ?
					 cond->kernels->int8_in_set(column, NULL, cond->keys, cond->nkeys,
												rows, &cond->work, &cond->all_true,
												&cond->expr->status) :
					 cond->kernels->int4_in_set(column, NULL, cond->narrow_keys,
												cond->nkeys, rows, &cond->work,
												&cond->all_true,
												&cond->expr->status)) != TESS_OK)
					tess_status_report(&cond->expr->status);
				/*
				 * IN: true where found; unknown where x is NULL, or not found
				 * with a NULL in the list. NOT IN: true where x differs from
				 * every element and the list has no NULL; unknown where x is
				 * NULL, or it differs from every element but the NULL.
				 */
				for (int word = 0; word < nwords; word++)
				{
					uint64		row_bits = rows->bits[word];
					uint64		differs = row_bits & present[word] & ~found[word];

					if (cond->use_or)
					{
						truth[word] = found[word];
						if (want_unknown)
							unknown[word] = row_bits & (~present[word] |
														(cond->has_null ? differs : 0));
					}
					else
					{
						truth[word] = cond->has_null ? 0 : differs;
						if (want_unknown)
							unknown[word] = row_bits & (~present[word] |
														(cond->has_null ? differs : 0));
					}
				}
				break;
			}
		case COND_BOOL_TEST:
			{
				Cond	   *arg = cond->args[0];

				eval_cond(arg, rows, true);
				for (int word = 0; word < nwords; word++)
				{
					uint64		yes = arg->truth.bits[word];
					uint64		maybe = arg->unknown.bits[word];
					uint64		no = rows->bits[word] & ~yes & ~maybe;
					uint64		result;

					switch (cond->test)
					{
						case IS_TRUE:
							result = yes;
							break;
						case IS_NOT_TRUE:
							result = no | maybe;
							break;
						case IS_FALSE:
							result = no;
							break;
						case IS_NOT_FALSE:
							result = yes | maybe;
							break;
						case IS_UNKNOWN:
							result = maybe;
							break;
						default:
							result = yes | no;
							break;
					}
					truth[word] = result;
				}
				break;
			}
	}
}

/* The scratch masks of a choice sized for nrows rows. */
static void
choice_masks(Choice *choice, int nrows)
{
	int			nwords = tess_row_mask_word_count(nrows);
	TessRowMask *masks[] = {&choice->rest, &choice->part};

	if (choice->capacity < nwords)
	{
		MemoryContext oldcontext = MemoryContextSwitchTo(GetMemoryChunkContext(choice));

		for (int index = 0; index < lengthof(masks); index++)
		{
			if (masks[index]->bits != NULL)
				pfree(masks[index]->bits);
			masks[index]->bits = palloc_array(uint64, Max(nwords, 1));
		}
		choice->capacity = nwords;
		MemoryContextSwitchTo(oldcontext);
	}
	for (int index = 0; index < lengthof(masks); index++)
	{
		masks[index]->nrows = nrows;
		memset(masks[index]->bits, 0, sizeof(uint64) * Max(nwords, 1));
	}
}

/* Below this many rows a partial word is copied row by row over its bits. */
#define BLEND_SPARSE_ROWS 16

/*
 * Copy the rows of mask from a branch's column into the expression's first
 * scratch set: the Datums, the NULL flags and the non-NULL bits. A full
 * word is copied by block; a word with few rows visits just those rows;
 * any other word is written without a branch per row, as finish_step
 * writes, so that it vectorizes.
 */
static void
blend(TessExpr *expr, const TessDatumColumn *column, const uint64 *mask)
{
	int			nrows = expr->rows->nrows;
	int			nwords = tess_row_mask_word_count(nrows);
	Datum	   *values = expr->values[1];
	bool	   *isnull = expr->isnull[1];

	for (int word = 0; word < nwords; word++)
	{
		uint64		take = mask[word];
		int			first = word * 64;
		int			count = Min(64, nrows - first);
		uint64		present = 0;

		if (take == 0)
			continue;
		if (pg_popcount64(take) < BLEND_SPARSE_ROWS)
		{
			uint64		rest = take;

			while (rest != 0)
			{
				int			i = pg_rightmost_one_pos64(rest);

				values[first + i] = column->values[first + i];
				isnull[first + i] = column->isnull[first + i];
				present |= (uint64) (!column->isnull[first + i]) << i;
				rest &= rest - 1;
			}
			expr->bits[1][word] |= present;
			continue;
		}
		if (count == 64 && take == ~UINT64CONST(0))
		{
			memcpy(values + first, column->values + first, sizeof(Datum) * 64);
			memcpy(isnull + first, column->isnull + first, sizeof(bool) * 64);
		}
		else
		{
			for (int i = 0; i < count; i++)
			{
				bool		chosen = ((take >> i) & 1) != 0;

				values[first + i] = chosen ? column->values[first + i] : values[first + i];
				isnull[first + i] = chosen ? column->isnull[first + i] : isnull[first + i];
			}
		}
		for (int i = 0; i < count; i++)
			present |= (uint64) (!column->isnull[first + i]) << i;
		expr->bits[1][word] |= present & take;
	}
}

/*
 * A branch that is a scalar, such as ELSE 0: evaluated once and written
 * straight into the rows of mask, with no column of its own.
 */
static void
blend_scalar(TessExpr *expr, TessExpr *branch, const uint64 *mask)
{
	int			nrows = expr->rows->nrows;
	int			nwords = tess_row_mask_word_count(nrows);
	Datum	   *values = expr->values[1];
	bool	   *isnull = expr->isnull[1];
	bool		null;
	Datum		value = ExecEvalExprSwitchContext(branch->scalar_value,
												  branch->econtext, &null);

	if (null)
		value = (Datum) 0;
	for (int word = 0; word < nwords; word++)
	{
		uint64		take = mask[word];
		int			first = word * 64;
		int			count = Min(64, nrows - first);

		if (take == 0)
			continue;
		if (pg_popcount64(take) < BLEND_SPARSE_ROWS)
		{
			uint64		rest = take;

			while (rest != 0)
			{
				int			i = pg_rightmost_one_pos64(rest);

				values[first + i] = value;
				isnull[first + i] = null;
				rest &= rest - 1;
			}
		}
		else
		{
			for (int i = 0; i < count; i++)
			{
				bool		chosen = ((take >> i) & 1) != 0;

				values[first + i] = chosen ? value : values[first + i];
				isnull[first + i] = chosen ? null : isnull[first + i];
			}
		}
		if (!null)
			expr->bits[1][word] |= take;
	}
}

/* The rows of mask take branch: a scalar written in place, else its column. */
static void
take_branch(TessExpr *expr, TessExpr *branch, TessRowMask *part)
{
	if (branch->scalar_value != NULL && branch->nsteps == 0)
	{
		blend_scalar(expr, branch, part->bits);
		return;
	}
	bind_selection(branch, part);
	blend(expr, tess_expr_get_column(branch), part->bits);
}

/*
 * A conditional value over the expression's selection, into its first
 * scratch set. Each branch is computed only over the rows that take it,
 * as the executor evaluates only the branch a row takes: a CASE value
 * where its condition is the first one true, the ELSE value where none
 * is, a COALESCE argument where the earlier ones are NULL. NULLIF
 * computes both arguments over every row, as the executor does.
 */
static void
eval_choice(TessExpr *expr)
{
	Choice	   *choice = expr->choice;
	const TessRowMask *rows = expr->rows;
	int			nrows = rows->nrows;
	int			nwords = tess_row_mask_word_count(nrows);
	uint64	   *rest;
	uint64	   *part;

	choice_masks(choice, nrows);
	rest = choice->rest.bits;
	part = choice->part.bits;
	memset(expr->isnull[1], true, nrows);
	memset(expr->bits[1], 0, sizeof(uint64) * Max(nwords, 1));
	memcpy(rest, rows->bits, sizeof(uint64) * nwords);
	switch (choice->kind)
	{
		case CHOICE_CASE:
			for (int index = 0; index < choice->nvalues && !mask_empty(&choice->rest); index++)
			{
				const uint64 *take = rest;

				if (index < choice->nvalues - 1)
				{
					eval_cond(choice->conds[index], &choice->rest, false);
					take = choice->conds[index]->truth.bits;
				}
				memcpy(part, take, sizeof(uint64) * nwords);
				if (mask_empty(&choice->part))
					continue;
				take_branch(expr, choice->values[index], &choice->part);
				for (int word = 0; word < nwords; word++)
					rest[word] &= ~part[word];
			}
			break;
		case CHOICE_COALESCE:
			for (int index = 0; index < choice->nvalues && !mask_empty(&choice->rest); index++)
			{
				const TessDatumColumn *column;
				TessExpr   *arg = choice->values[index];

				/* A scalar argument decides every row left, unless NULL. */
				if (arg->scalar_value != NULL && arg->nsteps == 0)
				{
					bool		null;

					(void) ExecEvalExprSwitchContext(arg->scalar_value,
													 arg->econtext, &null);
					if (null)
						continue;
					blend_scalar(expr, arg, rest);
					memset(rest, 0, sizeof(uint64) * nwords);
					break;
				}
				memcpy(part, rest, sizeof(uint64) * nwords);
				bind_selection(choice->values[index], &choice->part);
				column = tess_expr_get_column(choice->values[index]);
				/* The rows this argument decides: those where it is not NULL. */
				for (int word = 0; word < nwords; word++)
				{
					int			first = word * 64;
					int			count = Min(64, nrows - first);
					uint64		present = 0;

					for (int i = 0; i < count; i++)
						present |= (uint64) (!column->isnull[first + i]) << i;
					part[word] = rest[word] & present;
				}
				blend(expr, column, part);
				for (int word = 0; word < nwords; word++)
					rest[word] &= ~part[word];
			}
			break;
		case CHOICE_MINMAX:
			{
				TessDatumColumn result = TESS_STRUCT_INITIALIZER(TessDatumColumn);

				/* The result so far, the scratch set blend writes. */
				result.values = expr->values[1];
				result.isnull = expr->isnull[1];
				result.nrows = nrows;
				for (int index = 0; index < choice->nvalues; index++)
				{
					TessExpr   *arg = choice->values[index];

					/* part: where the result so far is not NULL, which a comparison needs. */
					for (int word = 0; word < nwords; word++)
						part[word] = rows->bits[word] & expr->bits[1][word];
					if (arg->scalar_value != NULL && arg->nsteps == 0 && arg->choice == NULL)
					{
						bool		null;
						Datum		scalar = ExecEvalExprSwitchContext(arg->scalar_value,
																	   arg->econtext, &null);

						if (null)
							continue;
						/* The scalar where the result loses to it or is NULL. */
						if (!mask_empty(&choice->part))
							call_predicate(expr, choice->loses, choice->inputcollid, &result,
										   NULL, NULL, scalar, &choice->part);
						for (int word = 0; word < nwords; word++)
							part[word] |= rows->bits[word] & ~expr->bits[1][word];
						blend_scalar(expr, arg, part);
					}
					else
					{
						const TessDatumColumn *column;

						bind_selection(arg, &choice->rest);
						column = tess_expr_get_column(arg);
						/* Where the argument beats the result, or the result is NULL. */
						if (!mask_empty(&choice->part))
							call_predicate(expr, choice->function, choice->inputcollid, column,
										   NULL, &result, (Datum) 0, &choice->part);
						for (int word = 0; word < nwords; word++)
							part[word] |= rows->bits[word] & ~expr->bits[1][word];
						blend(expr, column, part);
					}
				}
				break;
			}
		case CHOICE_NULLIF:
			{
				const TessDatumColumn *left;
				const TessDatumColumn *right = NULL;
				Datum		scalar = (Datum) 0;

				bind_selection(choice->values[0], &choice->rest);
				left = tess_expr_get_column(choice->values[0]);
				blend(expr, left, rows->bits);
				if (choice->right != NULL)
				{
					bind_selection(choice->right, &choice->rest);
					right = tess_expr_get_column(choice->right);
				}
				else
				{
					bool		isnull;

					scalar = ExecEvalExprSwitchContext(choice->right_scalar,
													   expr->econtext, &isnull);
					/* NULLIF(a, NULL) is a. */
					if (isnull)
						break;
				}
				memcpy(part, rows->bits, sizeof(uint64) * nwords);
				call_predicate(choice->values[0], choice->function,
							   choice->inputcollid, left, NULL, right, scalar,
							   &choice->part);
				/* Where the arguments are equal, NULL. */
				for (int word = 0; word < nwords; word++)
				{
					uint64		equal = part[word];

					expr->bits[1][word] &= ~equal;
					while (equal != 0)
					{
						expr->isnull[1][word * 64 + pg_rightmost_one_pos64(equal)] = true;
						equal &= equal - 1;
					}
				}
				break;
			}
	}
}

void
tess_expr_apply_filter(TessExpr *expr)
{
	const TessDatumColumn *column = NULL;
	const TessBytesColumn *column_bytes = NULL;
	TessFunctionArg args[MAX_ARGS];
	const TessBytesColumn *bytes[MAX_ARGS];

	if (!expr->filter)
		elog(ERROR, "Tessera expression is not a filter");
	if (expr->cond != NULL)
	{
		if (expr->batch == NULL)
			elog(ERROR, "Tessera expression is not bound to a batch");
		eval_cond(expr->cond, expr->rows, false);
		if (expr->rows->nrows > 0)
			memcpy(expr->rows->bits, expr->cond->truth.bits,
				   sizeof(uint64) * tess_row_mask_word_count(expr->rows->nrows));
		return;
	}
	/*
	 * Of two columns of a heap batch compared, the one before in the tuple
	 * is read first: the other then goes on with the row's walk instead of
	 * starting it again, and the batch keeps the first for the read
	 * build_args makes. Only there: another batch may compute its columns
	 * on request, whose order of computing, and of errors, stays.
	 */
	if (expr->column >= 0 && expr->nsteps == 0 && expr->predicate.operand != NULL &&
		expr->predicate.operand->column >= 0 && expr->predicate.operand->nsteps == 0 &&
		!expr->predicate.operand->ready &&
		expr->predicate.operand->column < expr->column &&
		tess_batch_is_heap(expr->batch))
		(void) expr_column(expr->predicate.operand, false);
	/* A bare column as bytes, for a predicate that reads them, where offered. */
	if (expr->predicate.reads_bytes && expr->nsteps == 0 && expr->choice == NULL)
		column_bytes = input_bytes(expr);
	if (column_bytes == NULL)
		column = expr_column(expr, expr->predicate.reads_decimals && wants_decimals(expr));
	if (build_args(expr, &expr->predicate, column, column_bytes, args, bytes))
	{
		/* A NULL scalar makes the strict predicate false everywhere. */
		TessRowMask *rows = expr->rows;
		int			nwords = tess_row_mask_word_count(rows->nrows);

		if (nwords > 0)
			memset(rows->bits, 0, sizeof(uint64) * nwords);
	}
	else
		call_step(expr, &expr->predicate, args, bytes, NULL, NULL, NULL);
	/* The value was computed over the wider selection. */
	expr->ready = false;
}

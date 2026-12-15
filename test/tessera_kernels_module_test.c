#include "postgres.h"

#include <string.h>

#include "access/toast_compression.h"
#include "access/toast_internals.h"
#include "catalog/namespace.h"
#include "catalog/pg_collation_d.h"
#include "catalog/pg_type_d.h"
#include "common/int.h"
#include "fmgr.h"
#include "lib/qunique.h"
#include "mb/pg_wchar.h"
#include "miscadmin.h"
#include "nodes/value.h"
#include "utils/array.h"
#include "lib/stringinfo.h"
#include "utils/builtins.h"
#include "utils/datum.h"
#include "utils/fmgroids.h"
#include "utils/fmgrprotos.h"
#include "utils/guc.h"
#include "utils/lsyscache.h"
#include "utils/memutils.h"
#include "utils/syscache.h"
#include "varatt.h"

#include "tessera/bridge.h"
#include "tessera/kernel_ops.h"
#include "tessera/runtime_loop.h"

#ifdef USE_INJECTION_POINTS
#include "injection_library.h"
#endif

PG_MODULE_MAGIC;

PG_FUNCTION_INFO_V1(tessera_test_kernels_module_registry);
PG_FUNCTION_INFO_V1(tessera_test_kernels_module_arithmetic);
PG_FUNCTION_INFO_V1(tessera_test_kernels_module_predicate);
PG_FUNCTION_INFO_V1(tessera_test_kernels_module_errors);
PG_FUNCTION_INFO_V1(tessera_test_kernels_module_aggregates);
PG_FUNCTION_INFO_V1(tessera_test_kernels_module_int8);
PG_FUNCTION_INFO_V1(tessera_test_kernels_module_table);
PG_FUNCTION_INFO_V1(tessera_test_kernels_module_regexp);
PG_FUNCTION_INFO_V1(tessera_test_kernels_module_regexp_filter);
PG_FUNCTION_INFO_V1(tessera_test_kernels_module_regexp_match);
PG_FUNCTION_INFO_V1(tessera_test_kernels_module_regexp_bound);
PG_FUNCTION_INFO_V1(tessera_test_kernels_module_regexp_stack);
PG_FUNCTION_INFO_V1(tessera_test_kernels_module_regexp_array_size);
PG_FUNCTION_INFO_V1(tessera_test_kernels_module_regexp_budget);
PG_FUNCTION_INFO_V1(tessera_test_kernels_module_regexp_forms);
PG_FUNCTION_INFO_V1(tessera_test_kernels_module_regexp_crate_rows);
PG_FUNCTION_INFO_V1(tessera_test_kernels_module_regexp_given_up);
PG_FUNCTION_INFO_V1(tessera_test_kernels_module_regexp_case);
PG_FUNCTION_INFO_V1(tessera_test_kernels_module_regexp_turkish);
PG_FUNCTION_INFO_V1(tessera_test_kernels_module_regexp_classes);
PG_FUNCTION_INFO_V1(tessera_test_kernels_module_regexp_class_ranges);
PG_FUNCTION_INFO_V1(tessera_test_kernels_module_regexp_constraints);

static const TessFunctionRegistryOps *
registry(void)
{
	const TessApi *api;
	void	  **rendezvous;

	rendezvous = find_rendezvous_variable(TESS_API_RENDEZVOUS);
	api = *rendezvous;
	if (api == NULL || api->abi_version != TESS_API_ABI_VERSION ||
		api->struct_size < TESS_API_MIN_SIZE ||
		api->functions == NULL ||
		api->functions->abi_version != TESS_FUNCTION_REGISTRY_OPS_ABI_VERSION ||
		api->functions->struct_size < TESS_FUNCTION_REGISTRY_OPS_MIN_SIZE)
		elog(ERROR, "Tessera test could not find a compatible function registry");
	return api->functions;
}

/* A three-row column: first, second, third; the second may be NULL. */
typedef struct Column
{
	Datum		values[3];
	bool		isnull[3];
	TessDatumColumn column;
} Column;

static void
init_column(Column *c, int32 first, int32 second, int32 third, bool second_null)
{
	c->values[0] = Int32GetDatum(first);
	c->values[1] = Int32GetDatum(second);
	c->values[2] = Int32GetDatum(third);
	c->isnull[0] = false;
	c->isnull[1] = second_null;
	c->isnull[2] = false;
	c->column.struct_size = sizeof(TessDatumColumn);
	c->column.values = c->values;
	c->column.isnull = c->isnull;
	c->column.nrows = 3;
}

/* The same three rows as int8 Datums. */
static void
init_column8(Column *c, int64 first, int64 second, int64 third, bool second_null)
{
	init_column(c, 0, 0, 0, second_null);
	c->values[0] = Int64GetDatum(first);
	c->values[1] = Int64GetDatum(second);
	c->values[2] = Int64GetDatum(third);
}

static TessFunctionArg
column_arg(const Column *c)
{
	TessFunctionArg arg = TESS_STRUCT_INITIALIZER(TessFunctionArg);

	arg.column = &c->column;
	return arg;
}

static TessFunctionArg
scalar_arg(int32 value)
{
	TessFunctionArg arg = TESS_STRUCT_INITIALIZER(TessFunctionArg);

	arg.scalar = Int32GetDatum(value);
	return arg;
}

static TessFunctionArg
scalar_arg8(int64 value)
{
	TessFunctionArg arg = TESS_STRUCT_INITIALIZER(TessFunctionArg);

	arg.scalar = Int64GetDatum(value);
	return arg;
}

/* Evaluate a call of one or two arguments over all three rows. */
static TessStatusCode
evaluate_args(const TessFunction *function, TessFunctionArg *args, int nargs,
			  uint64 *selection, void *values, uint64 *non_null_word,
			  TessStatus *status)
{
	TessRowMask rows = {3, selection};
	TessRowMask non_nulls = {3, non_null_word};
	TessFunctionCall call = TESS_STRUCT_INITIALIZER(TessFunctionCall);

	call.function = function;
	call.nargs = nargs;
	call.args = args;
	call.inputcollid = InvalidOid;
	call.rows = &rows;
	call.values = values;
	call.non_nulls = &non_nulls;
	call.context = CurrentMemoryContext;
	call.status = status;
	return function->evaluate(&call);
}

static TessStatusCode
evaluate(const TessFunction *function, TessFunctionArg left,
		 TessFunctionArg right, uint64 *selection, void *values,
		 uint64 *non_null_word, TessStatus *status)
{
	TessFunctionArg args[2] = {left, right};

	return evaluate_args(function, args, 2, selection, values, non_null_word,
						 status);
}

static TessStatusCode
evaluate_one(const TessFunction *function, TessFunctionArg arg,
			 uint64 *selection, void *values, uint64 *non_null_word,
			 TessStatus *status)
{
	return evaluate_args(function, &arg, 1, selection, values, non_null_word,
						 status);
}

Datum
tessera_test_kernels_module_registry(PG_FUNCTION_ARGS)
{
	const TessFunctionRegistryOps *functions = registry();
	const Oid	predicates[] = {F_INT4EQ, F_INT4NE, F_INT4LT, F_INT4LE,
	F_INT4GT, F_INT4GE};
	const Oid	values[] = {F_INT4PL, F_INT4MI, F_INT4MUL, F_INT4DIV, F_INT4MOD};
	int			i;

	for (i = 0; i < lengthof(predicates); i++)
	{
		const TessFunction *function = functions->find(predicates[i]);

		/* Comparisons take a column and a scalar on either side, or two columns. */
		if (function == NULL || function->funcid != predicates[i] ||
			function->kind != TESS_FUNCTION_PREDICATE ||
			(function->flags & TESS_FUNCTION_STRICT) == 0 ||
			(function->flags & TESS_FUNCTION_ANY_SHAPE) == 0 ||
			function->evaluate == NULL)
			PG_RETURN_BOOL(false);
	}
	for (i = 0; i < lengthof(values); i++)
	{
		const TessFunction *function = functions->find(values[i]);

		if (function == NULL || function->funcid != values[i] ||
			function->kind != TESS_FUNCTION_VALUE ||
			function->result_format != TESS_RESULT_INT32 ||
			(function->flags & TESS_FUNCTION_ANY_SHAPE) == 0 ||
			function->evaluate == NULL)
			PG_RETURN_BOOL(false);
	}
	{
		/* Unary minus takes the column as its only argument. */
		const TessFunction *negate = functions->find(F_INT4UM);

		if (negate == NULL || negate->funcid != F_INT4UM ||
			negate->kind != TESS_FUNCTION_VALUE ||
			negate->result_format != TESS_RESULT_INT32 ||
			(negate->flags & TESS_FUNCTION_STRICT) == 0 ||
			(negate->flags & TESS_FUNCTION_ANY_SHAPE) != 0)
			PG_RETURN_BOOL(false);
	}
	/* A function no module registers. */
	PG_RETURN_BOOL(functions->find(F_MD5_TEXT) == NULL);
}

Datum
tessera_test_kernels_module_arithmetic(PG_FUNCTION_ARGS)
{
	const TessFunctionRegistryOps *functions = registry();
	Column		c;
	uint64		selection = 7;
	uint64		non_nulls = 0;
	int32		values[3];
	TessStatus	status = TESS_STRUCT_INITIALIZER(TessStatus);

	init_column(&c, 10, 20, 30, true);
	/* x + 7 */
	if (evaluate(functions->find(F_INT4PL), column_arg(&c), scalar_arg(7),
				 &selection, values, &non_nulls, &status) != TESS_OK ||
		non_nulls != 5 || values[0] != 17 || values[2] != 37)
		PG_RETURN_BOOL(false);
	/* 100 - x */
	if (evaluate(functions->find(F_INT4MI), scalar_arg(100), column_arg(&c),
				 &selection, values, &non_nulls, &status) != TESS_OK ||
		non_nulls != 5 || values[0] != 90 || values[2] != 70)
		PG_RETURN_BOOL(false);
	/* x * x */
	if (evaluate(functions->find(F_INT4MUL), column_arg(&c), column_arg(&c),
				 &selection, values, &non_nulls, &status) != TESS_OK ||
		non_nulls != 5 || values[0] != 100 || values[2] != 900)
		PG_RETURN_BOOL(false);
	/* -x */
	if (evaluate_one(functions->find(F_INT4UM), column_arg(&c),
					 &selection, values, &non_nulls, &status) != TESS_OK ||
		non_nulls != 5 || values[0] != -10 || values[2] != -30)
		PG_RETURN_BOOL(false);
	/* x % 7 with the selection narrowed to the last row */
	selection = 4;
	if (evaluate(functions->find(F_INT4MOD), column_arg(&c), scalar_arg(7),
				 &selection, values, &non_nulls, &status) != TESS_OK ||
		non_nulls != 4 || values[2] != 2)
		PG_RETURN_BOOL(false);
	PG_RETURN_BOOL(true);
}

Datum
tessera_test_kernels_module_predicate(PG_FUNCTION_ARGS)
{
	const TessFunctionRegistryOps *functions = registry();
	Column		c;
	uint64		selection = 7;
	uint64		non_nulls = 0;
	TessStatus	status = TESS_STRUCT_INITIALIZER(TessStatus);
	Oid			less;
	Oid			greater;

	init_column(&c, 10, 20, 30, true);
	/* x < 25 keeps the first row; the NULL row never matches. */
	if (evaluate(functions->find(F_INT4LT), column_arg(&c), scalar_arg(25),
				 &selection, NULL, &non_nulls, &status) != TESS_OK ||
		selection != 1)
		PG_RETURN_BOOL(false);
	/* 25 < x is x > 25 through the catalog's commutator. */
	less = OpernameGetOprid(list_make1(makeString("<")), INT4OID, INT4OID);
	greater = get_commutator(less);
	if (!OidIsValid(less) || !OidIsValid(greater) ||
		functions->find(get_opcode(less)) != functions->find(F_INT4LT) ||
		functions->find(get_opcode(greater)) != functions->find(F_INT4GT))
		PG_RETURN_BOOL(false);
	selection = 7;
	if (evaluate(functions->find(get_opcode(greater)), column_arg(&c),
				 scalar_arg(25), &selection, NULL, &non_nulls,
				 &status) != TESS_OK || selection != 4)
		PG_RETURN_BOOL(false);
	/* A scalar on the left: 25 > x keeps the first row. */
	selection = 7;
	if (evaluate(functions->find(F_INT4GT), scalar_arg(25), column_arg(&c),
				 &selection, NULL, &non_nulls, &status) != TESS_OK ||
		selection != 1)
		PG_RETURN_BOOL(false);
	{
		/* Two columns: 10, NULL, 30 against 15, 20, 30. */
		Column		d;

		init_column(&d, 15, 20, 30, false);
		selection = 7;
		if (evaluate(functions->find(F_INT4LT), column_arg(&c), column_arg(&d),
					 &selection, NULL, &non_nulls, &status) != TESS_OK ||
			selection != 1)
			PG_RETURN_BOOL(false);
		selection = 7;
		if (evaluate(functions->find(F_INT4EQ), column_arg(&c), column_arg(&d),
					 &selection, NULL, &non_nulls, &status) != TESS_OK ||
			selection != 4)
			PG_RETURN_BOOL(false);
	}
	PG_RETURN_BOOL(true);
}

/* A partial aggregate over the selected rows of the three-row column. */
static TessStatusCode
aggregate(const TessFunction *function, const TessFunctionArg *arg, int nargs,
		  uint64 selection, Datum *result, bool *isnull, TessRowMask *present,
		  TessStatus *status)
{
	TessRowMask rows = {3, &selection};
	TessFunctionCall call = TESS_STRUCT_INITIALIZER(TessFunctionCall);
	TessStatusCode code;

	*present->bits = 0;
	call.function = function;
	call.nargs = nargs;
	call.args = arg;
	call.inputcollid = InvalidOid;
	call.rows = &rows;
	call.values = result;
	call.non_nulls = present;
	call.context = CurrentMemoryContext;
	call.status = status;
	code = function->evaluate(&call);
	*isnull = (*present->bits & 1) == 0;
	return code;
}

Datum
tessera_test_kernels_module_aggregates(PG_FUNCTION_ARGS)
{
	const TessFunctionRegistryOps *functions = registry();
	const Oid	aggregates[] = {F_COUNT_, F_COUNT_ANY, F_SUM_INT4, F_MIN_INT4,
	F_MAX_INT4};
	Column		c;
	TessFunctionArg arg;
	uint64		word;
	TessRowMask present = {1, &word};
	TessRowMask wide = {3, &word};
	Datum		result;
	bool		isnull;
	TessStatus	status = TESS_STRUCT_INITIALIZER(TessStatus);
	int			i;

	for (i = 0; i < lengthof(aggregates); i++)
	{
		const TessFunction *function = functions->find(aggregates[i]);

		if (function == NULL || function->funcid != aggregates[i] ||
			function->kind != TESS_FUNCTION_AGGREGATE ||
			function->result_format != TESS_RESULT_DATUM ||
			(function->flags & TESS_FUNCTION_STRICT) == 0 ||
			function->evaluate == NULL)
			PG_RETURN_BOOL(false);
	}
	init_column(&c, 10, 20, 30, true);
	arg = column_arg(&c);
	/* All three rows: count(*) counts the NULL row, the others skip it. */
	if (aggregate(functions->find(F_COUNT_), NULL, 0, 7, &result, &isnull,
				  &present, &status) != TESS_OK ||
		isnull || DatumGetInt64(result) != 3 ||
		aggregate(functions->find(F_COUNT_ANY), &arg, 1, 7, &result, &isnull,
				  &present, &status) != TESS_OK ||
		isnull || DatumGetInt64(result) != 2 ||
		aggregate(functions->find(F_SUM_INT4), &arg, 1, 7, &result, &isnull,
				  &present, &status) != TESS_OK ||
		isnull || DatumGetInt64(result) != 40 ||
		aggregate(functions->find(F_MIN_INT4), &arg, 1, 7, &result, &isnull,
				  &present, &status) != TESS_OK ||
		isnull || DatumGetInt32(result) != 10 ||
		aggregate(functions->find(F_MAX_INT4), &arg, 1, 7, &result, &isnull,
				  &present, &status) != TESS_OK ||
		isnull || DatumGetInt32(result) != 30)
		PG_RETURN_BOOL(false);
	/* Only the NULL row selected: counts are 0, the rest NULL. */
	if (aggregate(functions->find(F_COUNT_), NULL, 0, 2, &result, &isnull,
				  &present, &status) != TESS_OK ||
		isnull || DatumGetInt64(result) != 1 ||
		aggregate(functions->find(F_COUNT_ANY), &arg, 1, 2, &result, &isnull,
				  &present, &status) != TESS_OK ||
		isnull || DatumGetInt64(result) != 0 ||
		aggregate(functions->find(F_SUM_INT4), &arg, 1, 2, &result, &isnull,
				  &present, &status) != TESS_OK || !isnull ||
		aggregate(functions->find(F_MIN_INT4), &arg, 1, 2, &result, &isnull,
				  &present, &status) != TESS_OK || !isnull ||
		aggregate(functions->find(F_MAX_INT4), &arg, 1, 2, &result, &isnull,
				  &present, &status) != TESS_OK || !isnull)
		PG_RETURN_BOOL(false);
	/* Nothing selected. */
	if (aggregate(functions->find(F_COUNT_), NULL, 0, 0, &result, &isnull,
				  &present, &status) != TESS_OK ||
		isnull || DatumGetInt64(result) != 0 ||
		aggregate(functions->find(F_SUM_INT4), &arg, 1, 0, &result, &isnull,
				  &present, &status) != TESS_OK || !isnull)
		PG_RETURN_BOOL(false);
	/* Wrong shapes: an argument to count(*), none to sum, a wide mask. */
	if (aggregate(functions->find(F_COUNT_), &arg, 1, 7, &result, &isnull,
				  &present, &status) != TESS_ERROR_INVALID_ARGUMENT ||
		aggregate(functions->find(F_SUM_INT4), NULL, 0, 7, &result, &isnull,
				  &present, &status) != TESS_ERROR_INVALID_ARGUMENT ||
		aggregate(functions->find(F_SUM_INT4), &arg, 1, 7, &result, &isnull,
				  &wide, &status) != TESS_ERROR_INVALID_ARGUMENT)
		PG_RETURN_BOOL(false);
	PG_RETURN_BOOL(true);
}

/*
 * A function of each evaluator of the module, from int.c, text.c,
 * regexp.c, numeric.c, float.c and date.c.
 */
static const Oid null_call_refused[] = {
	F_INT4EQ, F_INT4PL, F_INT4UM, F_COUNT_, F_INT8EQ, F_INT8PL, F_INT8UM,
	F_INT8_INT4, F_INT4_INT8, F_INT2PL, F_INT2UM, F_DATE_EQ_TIMESTAMP,
	F_INT4_INT2, F_INT2_INT4,
	F_TEXTEQ, F_STARTS_WITH, F_LENGTH_TEXT, F_SUBSTRING_TEXT_INT4_INT4,
	F_NUMERIC_EQ, F_NUMERIC_INT2, F_NUMERIC_ADD,
	F_FLOAT8EQ, F_FLOAT8UM,
	F_DATE_PLI, F_DATE_TRUNC_TEXT_TIMESTAMP, F_TIMESTAMP_PL_INTERVAL,
	F_EXTRACT_TEXT_DATE, F_TIMESTAMPTZ_DATE, F_REGEXP_REPLACE_TEXT_TEXT_TEXT,
	F_REGEXP_MATCH_TEXT_TEXT,
};

Datum
tessera_test_kernels_module_errors(PG_FUNCTION_ARGS)
{
	const TessFunctionRegistryOps *functions = registry();
	Column		c;
	uint64		selection = 7;
	uint64		non_nulls = 0;
	int32		values[3];
	TessStatus	status = TESS_STRUCT_INITIALIZER(TessStatus);

	init_column(&c, 10, 20, 30, false);
	/* x / 0 */
	if (evaluate(functions->find(F_INT4DIV), column_arg(&c), scalar_arg(0),
				 &selection, values, &non_nulls,
				 &status) != TESS_ERROR_DIVISION_BY_ZERO ||
		status.code != TESS_ERROR_DIVISION_BY_ZERO ||
		strcmp(status.sqlstate, "22012") != 0)
		PG_RETURN_BOOL(false);
	/* A comparison needs a column: two scalars are refused. */
	if (evaluate(functions->find(F_INT4EQ), scalar_arg(1), scalar_arg(1),
				 &selection, NULL, &non_nulls,
				 &status) != TESS_ERROR_INVALID_ARGUMENT ||
		status.code != TESS_ERROR_INVALID_ARGUMENT ||
		strstr(status.message, "column") == NULL)
		PG_RETURN_BOOL(false);
	/* Two scalars are folded by the consumer, not evaluated. */
	if (evaluate(functions->find(F_INT4PL), scalar_arg(1), scalar_arg(2),
				 &selection, values, &non_nulls,
				 &status) != TESS_ERROR_INVALID_ARGUMENT)
		PG_RETURN_BOOL(false);
	/* Negating the smallest value overflows, as int4um does. */
	init_column(&c, PG_INT32_MIN, 20, 30, false);
	if (evaluate_one(functions->find(F_INT4UM), column_arg(&c),
					 &selection, values, &non_nulls,
					 &status) != TESS_ERROR_INTEGER_OUT_OF_RANGE ||
		strcmp(status.sqlstate, "22003") != 0)
		PG_RETURN_BOOL(false);
	/* Negation takes one argument, and it must be the column. */
	if (evaluate(functions->find(F_INT4UM), column_arg(&c), scalar_arg(1),
				 &selection, values, &non_nulls,
				 &status) != TESS_ERROR_INVALID_ARGUMENT ||
		evaluate_one(functions->find(F_INT4UM), scalar_arg(1),
					 &selection, values, &non_nulls,
					 &status) != TESS_ERROR_INVALID_ARGUMENT)
		PG_RETURN_BOOL(false);
	/* Every evaluator of the module refuses a NULL call, never reading it. */
	for (int i = 0; i < lengthof(null_call_refused); i++)
	{
		const TessFunction *function = functions->find(null_call_refused[i]);

		if (function == NULL ||
			function->evaluate(NULL) != TESS_ERROR_INVALID_ARGUMENT)
			PG_RETURN_BOOL(false);
	}
	PG_RETURN_BOOL(true);
}

/* The int8 family: registrations, the mixed operators and the cast. */
Datum
tessera_test_kernels_module_int8(PG_FUNCTION_ARGS)
{
	const TessFunctionRegistryOps *functions = registry();
	const Oid	predicates[] = {F_INT8EQ, F_INT8NE, F_INT8LT, F_INT8LE, F_INT8GT,
	F_INT8GE};
	const Oid	values[] = {F_INT8PL, F_INT8MI, F_INT8MUL, F_INT8DIV, F_INT8MOD};
	const Oid	mixed[] = {F_INT8UM, F_INT8_INT4};
	/* Each function over an int4 and an int8: its int8 function and casts. */
	const Oid	equivalents[][4] = {
		{F_INT84EQ, F_INT8EQ, InvalidOid, F_INT8_INT4},
		{F_INT84NE, F_INT8NE, InvalidOid, F_INT8_INT4},
		{F_INT84LT, F_INT8LT, InvalidOid, F_INT8_INT4},
		{F_INT84LE, F_INT8LE, InvalidOid, F_INT8_INT4},
		{F_INT84GT, F_INT8GT, InvalidOid, F_INT8_INT4},
		{F_INT84GE, F_INT8GE, InvalidOid, F_INT8_INT4},
		{F_INT48EQ, F_INT8EQ, F_INT8_INT4, InvalidOid},
		{F_INT48NE, F_INT8NE, F_INT8_INT4, InvalidOid},
		{F_INT48LT, F_INT8LT, F_INT8_INT4, InvalidOid},
		{F_INT48LE, F_INT8LE, F_INT8_INT4, InvalidOid},
		{F_INT48GT, F_INT8GT, F_INT8_INT4, InvalidOid},
		{F_INT48GE, F_INT8GE, F_INT8_INT4, InvalidOid},
		{F_INT84PL, F_INT8PL, InvalidOid, F_INT8_INT4},
		{F_INT84MI, F_INT8MI, InvalidOid, F_INT8_INT4},
		{F_INT84MUL, F_INT8MUL, InvalidOid, F_INT8_INT4},
		{F_INT84DIV, F_INT8DIV, InvalidOid, F_INT8_INT4},
		{F_INT48PL, F_INT8PL, F_INT8_INT4, InvalidOid},
		{F_INT48MI, F_INT8MI, F_INT8_INT4, InvalidOid},
		{F_INT48MUL, F_INT8MUL, F_INT8_INT4, InvalidOid},
		{F_INT48DIV, F_INT8DIV, F_INT8_INT4, InvalidOid}};
	const Oid	aggregates[] = {F_MIN_INT8, F_MAX_INT8};
	const int64 big = ((int64) 1) << 40;
	Column		c;
	TessFunctionArg arg;
	uint64		selection = 7;
	uint64		non_nulls = 0;
	uint64		word;
	TessRowMask present = {1, &word};
	int64		results[3];
	Datum		datums[3];
	Datum		result;
	bool		isnull;
	TessStatus	status = TESS_STRUCT_INITIALIZER(TessStatus);
	Oid			less;
	Oid			greater;
	int			i;

	for (i = 0; i < lengthof(predicates); i++)
	{
		const TessFunction *function = functions->find(predicates[i]);

		if (function == NULL || function->kind != TESS_FUNCTION_PREDICATE ||
			(function->flags & TESS_FUNCTION_STRICT) == 0 ||
			(function->flags & TESS_FUNCTION_ANY_SHAPE) == 0)
			PG_RETURN_BOOL(false);
	}
	for (i = 0; i < lengthof(values); i++)
	{
		const TessFunction *function = functions->find(values[i]);

		if (function == NULL || function->kind != TESS_FUNCTION_VALUE ||
			function->result_format != TESS_RESULT_DATUM ||
			(function->flags & TESS_FUNCTION_ANY_SHAPE) == 0)
			PG_RETURN_BOOL(false);
	}
	/* The negation and the cast keep the column first. */
	for (i = 0; i < lengthof(mixed); i++)
	{
		const TessFunction *function = functions->find(mixed[i]);

		if (function == NULL || function->kind != TESS_FUNCTION_VALUE ||
			function->result_format != TESS_RESULT_DATUM ||
			(function->flags & TESS_FUNCTION_ANY_SHAPE) != 0)
			PG_RETURN_BOOL(false);
	}
	for (i = 0; i < lengthof(aggregates); i++)
	{
		const TessFunction *function = functions->find(aggregates[i]);

		if (function == NULL || function->kind != TESS_FUNCTION_AGGREGATE ||
			function->result_format != TESS_RESULT_DATUM)
			PG_RETURN_BOOL(false);
	}
	/* The functions over an int4 and an int8 are equivalents, no callback. */
	for (i = 0; i < lengthof(equivalents); i++)
	{
		const TessFunction *function = functions->find(equivalents[i][0]);

		if (function == NULL || function->kind != TESS_FUNCTION_EQUIVALENT ||
			function->struct_size < TESS_FUNCTION_EQUIVALENT_MIN_SIZE ||
			function->evaluate != NULL ||
			function->equivalent != equivalents[i][1] ||
			function->arg_casts[0] != equivalents[i][2] ||
			function->arg_casts[1] != equivalents[i][3])
			PG_RETURN_BOOL(false);
	}
	selection = 7;

	/* x + 2^40 over int8 values past the int4 range, x * x, 100 * 2^33 - x. */
	init_column8(&c, 10 * big, 20 * big, 30 * big, true);
	if (evaluate(functions->find(F_INT8PL), column_arg(&c), scalar_arg8(big),
				 &selection, results, &non_nulls, &status) != TESS_OK ||
		non_nulls != 5 || results[0] != 11 * big || results[2] != 31 * big)
		PG_RETURN_BOOL(false);
	if (evaluate(functions->find(F_INT8MI), scalar_arg8(100 * big),
				 column_arg(&c), &selection, results, &non_nulls,
				 &status) != TESS_OK ||
		non_nulls != 5 || results[0] != 90 * big || results[2] != 70 * big)
		PG_RETURN_BOOL(false);
	/* x * x over values whose squares fit. */
	init_column8(&c, 10 << 20, 20 << 20, 30 << 20, true);
	if (evaluate(functions->find(F_INT8MUL), column_arg(&c), column_arg(&c),
				 &selection, results, &non_nulls, &status) != TESS_OK ||
		non_nulls != 5 || results[0] != (((int64) 100) << 40) ||
		results[2] != (((int64) 900) << 40))
		PG_RETURN_BOOL(false);
	/* -x */
	init_column8(&c, 10 * big, 20, 30 * big + 3, true);
	if (evaluate_one(functions->find(F_INT8UM), column_arg(&c),
					 &selection, results, &non_nulls, &status) != TESS_OK ||
		non_nulls != 5 || results[0] != -10 * big || results[2] != -30 * big - 3)
		PG_RETURN_BOOL(false);
	/* Predicates: x < 25 * 2^40 as int8; the mixed operator with the
	 * integer on the left commutes into another equivalent. */
	init_column8(&c, 10 * big, 20 * big, 30 * big, true);
	selection = 7;
	if (evaluate(functions->find(F_INT8LT), column_arg(&c), scalar_arg8(25 * big),
				 &selection, NULL, &non_nulls, &status) != TESS_OK ||
		selection != 1)
		PG_RETURN_BOOL(false);
	less = OpernameGetOprid(list_make1(makeString("<")), INT4OID, INT8OID);
	greater = get_commutator(less);
	if (!OidIsValid(less) || !OidIsValid(greater) ||
		functions->find(get_opcode(less)) != functions->find(F_INT48LT) ||
		functions->find(get_opcode(greater)) != functions->find(F_INT84GT))
		PG_RETURN_BOOL(false);
	/* The cast: int4 Datums widened into int8 Datums. */
	init_column(&c, PG_INT32_MIN, 20, PG_INT32_MAX, true);
	selection = 7;
	if (evaluate_one(functions->find(F_INT8_INT4), column_arg(&c),
					 &selection, datums, &non_nulls, &status) != TESS_OK ||
		non_nulls != 5 || DatumGetInt64(datums[0]) != PG_INT32_MIN ||
		DatumGetInt64(datums[2]) != PG_INT32_MAX)
		PG_RETURN_BOOL(false);
	/* The cast back: int8 values narrowed, and 22003 past the int4 range. */
	{
		int32		narrow[3];

		init_column8(&c, PG_INT32_MIN, 20, PG_INT32_MAX, true);
		selection = 7;
		if (functions->find(F_INT4_INT8) == NULL ||
			functions->find(F_INT4_INT8)->result_format != TESS_RESULT_INT32 ||
			evaluate_one(functions->find(F_INT4_INT8), column_arg(&c),
						 &selection, narrow, &non_nulls, &status) != TESS_OK ||
			non_nulls != 5 || narrow[0] != PG_INT32_MIN || narrow[2] != PG_INT32_MAX)
			PG_RETURN_BOOL(false);
		init_column8(&c, big, 20, 30, false);
		if (evaluate_one(functions->find(F_INT4_INT8), column_arg(&c),
						 &selection, narrow, &non_nulls,
						 &status) != TESS_ERROR_INTEGER_OUT_OF_RANGE ||
			strcmp(status.message, "integer out of range") != 0)
			PG_RETURN_BOOL(false);
	}
	/* Aggregates over int8, and the count over them. */
	init_column8(&c, 10 * big, 20 * big, 30 * big, true);
	arg = column_arg(&c);
	if (aggregate(functions->find(F_MIN_INT8), &arg, 1, 7, &result, &isnull,
				  &present, &status) != TESS_OK ||
		isnull || DatumGetInt64(result) != 10 * big ||
		aggregate(functions->find(F_MAX_INT8), &arg, 1, 7, &result, &isnull,
				  &present, &status) != TESS_OK ||
		isnull || DatumGetInt64(result) != 30 * big ||
		aggregate(functions->find(F_COUNT_ANY), &arg, 1, 7, &result, &isnull,
				  &present, &status) != TESS_OK ||
		isnull || DatumGetInt64(result) != 2 ||
		aggregate(functions->find(F_MIN_INT8), &arg, 1, 2, &result, &isnull,
				  &present, &status) != TESS_OK || !isnull)
		PG_RETURN_BOOL(false);
	/* Errors: bigint out of range, and a zero divisor. */
	init_column8(&c, PG_INT64_MIN, 20, 30, false);
	selection = 7;
	if (evaluate_one(functions->find(F_INT8UM), column_arg(&c),
					 &selection, results, &non_nulls,
					 &status) != TESS_ERROR_INTEGER_OUT_OF_RANGE ||
		strcmp(status.sqlstate, "22003") != 0 ||
		strcmp(status.message, "bigint out of range") != 0 ||
		evaluate(functions->find(F_INT8DIV), column_arg(&c), scalar_arg8(0),
				 &selection, results, &non_nulls,
				 &status) != TESS_ERROR_DIVISION_BY_ZERO ||
		strcmp(status.sqlstate, "22012") != 0)
		PG_RETURN_BOOL(false);
	PG_RETURN_BOOL(true);
}

/* The kernel operations the module installed, checked as a node checks them. */
static const TessKernelOps *
kernel_ops(void)
{
	void	  **rendezvous = find_rendezvous_variable(TESS_API_RENDEZVOUS);
	const TessApi *api = *rendezvous;
	const TessKernelOps *ops;

	if (api == NULL || !TESS_ABI_HAS_FIELD(api, TessApi, kernels) ||
		api->kernels == NULL ||
		api->kernels->abi_version != TESS_KERNEL_REGISTRY_OPS_ABI_VERSION ||
		api->kernels->struct_size < TESS_KERNEL_REGISTRY_OPS_MIN_SIZE)
		elog(ERROR, "Tessera test could not find a compatible kernel registry");
	ops = api->kernels->get();
	if (ops == NULL || ops->abi_version != TESS_KERNEL_OPS_ABI_VERSION ||
		ops->struct_size < TESS_KERNEL_OPS_MIN_SIZE ||
		ops->table_format_version != TESS_TABLE_FORMAT_VERSION)
		elog(ERROR, "Tessera test found no compatible kernels");
	return ops;
}

#define TABLE_ROWS 64
#define TABLE_CHUNKS 5

/* A column of 64 keys, row % modulo, as int4 or int8 Datums. */
static void
init_keys(TessDatumColumn *column, Datum *values, bool *isnull, int modulo,
		  bool int8)
{
	int			row;

	for (row = 0; row < TABLE_ROWS; row++)
	{
		values[row] = int8 ? Int64GetDatum(row % modulo) :
			Int32GetDatum(row % modulo);
		isnull[row] = false;
	}
	column->struct_size = sizeof(TessDatumColumn);
	column->values = values;
	column->isnull = isnull;
	column->nrows = TABLE_ROWS;
}

/*
 * The whole life of a table through the installed operations alone, as a
 * node module that does not link the kernels would run it: append int8
 * keys to chunks of sixteen records as they fill, link them into an
 * index, make a new index over the same chunks, probe with int4 keys,
 * walk the chains, gather the payload, scan, then group.
 */
/* Raise the step of the table cycle that failed, with the kernel's message. */
pg_noreturn static void
cycle_failed(const char *step, const TessStatus *status)
{
	elog(ERROR, "table cycle failed at %s: %s", step, status->message);
	pg_unreachable();
}

Datum
tessera_test_kernels_module_table(PG_FUNCTION_ARGS)
{
	const TessKernelOps *ops = kernel_ops();
	TessStatus	status = TESS_STRUCT_INITIALIZER(TessStatus);
	Datum		build_values[TABLE_ROWS];
	Datum		probe_values[TABLE_ROWS];
	Datum		group_values[TABLE_ROWS];
	bool		isnull[TABLE_ROWS];
	TessDatumColumn build_column;
	TessDatumColumn probe_column;
	TessDatumColumn group_column;
	TessTableKey key = {.kind = TESS_TABLE_KEY_INT8, .column = &build_column};
	uint32		hashes[TABLE_ROWS] = {0};
	uint32		offsets[TABLE_ROWS];
	uint32		matches[TABLE_ROWS];
	uint64		payload[TABLE_ROWS];
	Datum		gathered[TABLE_ROWS];
	uint64		all = ~UINT64CONST(0);
	uint64		valid_word = 0;
	uint64		pending_word;
	uint64		found_word = 0;
	uint64		inserted_word = 0;
	uint64		steps = 0;
	TessRowMask all_rows = {TABLE_ROWS, &all};
	TessRowMask valid = {TABLE_ROWS, &valid_word};
	TessRowMask pending = {TABLE_ROWS, &pending_word};
	TessRowMask found = {TABLE_ROWS, &found_word};
	TessRowMask inserted = {TABLE_ROWS, &inserted_word};
	TessTableStats stats = TESS_STRUCT_INITIALIZER(TessTableStats);
	TessTableRecord record = TESS_STRUCT_INITIALIZER(TessTableRecord);
	void	   *bases[TABLE_CHUNKS];
	Size		lens[TABLE_CHUNKS];
	TessTableRef table = {NULL, 0, bases, lens, 0};
	Size		small;
	Size		size;
	void	   *index;
	uint64		cursor = 0;
	int			count = 0;
	uint8	   *state;
	int			row;
	int			chunk;
	uint64		duplicates = 0;

	/* Build: 64 rows, keys 0..15 as int8, the row number as payload. */
	init_keys(&build_column, build_values, isnull, 16, true);
	for (row = 0; row < TABLE_ROWS; row++)
		payload[row] = row;
	if (ops->int8_hash(&build_column, NULL, &all_rows, TESS_NULL_KEYS_REJECT,
					   hashes, &valid, &status) != TESS_OK ||
		valid_word != all ||
		ops->table_size(1, 8, 16, &small, &status) != TESS_OK ||
		ops->table_size(1, 8, TABLE_ROWS * 16, &size, &status) != TESS_OK ||
		small >= size)
		cycle_failed("build: hash and size", &status);

	/* Sixteen records a chunk: four chunks, one more left for grouping. */
	pending_word = all;
	for (chunk = 0; chunk < TABLE_CHUNKS; chunk++)
	{
		lens[chunk] = TESS_TABLE_CHUNK_HEADER + 16 * 32;
		bases[chunk] = palloc(lens[chunk]);
		if (ops->table_chunk_init(bases[chunk], lens[chunk], &status) != TESS_OK)
			cycle_failed("build: chunk", &status);
		table.nchunks++;
		if (pending_word != 0 &&
			ops->table_append(&table, chunk, 8, hashes, 1, &key, (uint8 *) payload,
							  &pending, offsets, &status) != TESS_OK)
			cycle_failed("build: append", &status);
	}
	if (pending_word != 0)
		cycle_failed("build: room", &status);

	/*
	 * An index for sixteen records, the chunks linked into it: of the four
	 * records of each key, three find one linked before.
	 */
	table.index = palloc(small);
	table.index_len = small;
	if (ops->table_create(table.index, small, 1, 8, 16, &status) != TESS_OK)
		cycle_failed("build: index", &status);
	for (chunk = 0; chunk < TABLE_CHUNKS; chunk++)
	{
		Size		from = TESS_TABLE_CHUNK_HEADER;
		uint64		linked;
		uint64		repeated;

		if (ops->table_link(&table, chunk, &from, &linked, &repeated,
							&status) != TESS_OK ||
			linked != (chunk < 4 ? 16 : 0))
			cycle_failed("build: link", &status);
		duplicates += repeated;
	}
	if (duplicates != TABLE_ROWS - 16)
		cycle_failed("build: duplicates", &status);

	/*
	 * A larger index over the same chunks, through the runtime's loop, a
	 * piece a call with a flag of its own always set: the records keep
	 * their offsets.
	 */
	index = palloc(size);
	{
		uint64		pass[TESS_TABLE_PASS_STATE_WORDS] = {0};
		volatile sig_atomic_t stop = 1;
		bool		done;
		int			calls = 0;

		tess_loop_pieces("test regrow", done,
						 if (calls++, ops->table_regrow(&table, index, size, TABLE_ROWS * 16,
														pass, TESS_TABLE_PASS_STATE_WORDS,
														&stop, &done, &status) != TESS_OK)
						 cycle_failed("regrow", &status));
		if (calls < 2)
			cycle_failed("regrow in pieces", &status);
	}
	pfree(table.index);
	table.index = index;
	table.index_len = size;
	if (ops->table_stats(&table, &stats, &status) != TESS_OK ||
		stats.records != TABLE_ROWS || stats.region_len != size ||
		ops->table_record(&table, offsets[TABLE_ROWS - 1], &record,
						  &status) != TESS_OK ||
		record.keys[0] != (TABLE_ROWS - 1) % 16)
		cycle_failed("records after regrow", &status);

	/*
	 * Probe with the same keys as int4: an int8 in the int4 range hashes
	 * as the int4, so every row finds the newest record of its key, and
	 * the payload names a row with that key.
	 */
	init_keys(&probe_column, probe_values, isnull, 16, false);
	key.kind = TESS_TABLE_KEY_INT4;
	key.column = &probe_column;
	if (ops->int4_hash(&probe_column, NULL, &all_rows, TESS_NULL_KEYS_REJECT,
					   hashes, &valid, &status) != TESS_OK ||
		ops->table_probe(&table, hashes, 1, &key, &valid, matches,
						 &found, &status) != TESS_OK ||
		found_word != all ||
		ops->table_gather(&table, matches, &found, 0, gathered,
						  &status) != TESS_OK)
		cycle_failed("probe with int4 keys", &status);
	for (row = 0; row < TABLE_ROWS; row++)
	{
		if (DatumGetUInt64(gathered[row]) % 16 != row % 16 ||
			ops->table_record(&table, matches[row], &record,
							  &status) != TESS_OK ||
			record.keys[0] != row % 16)
			cycle_failed("gathered payload or record", &status);
	}

	/* Four records per key: three more steps down every chain. */
	for (count = 0; count < 3; count++)
	{
		valid_word = found_word;
		if (ops->table_next_match(&table, matches, &valid, &found, &steps,
								  &status) != TESS_OK ||
			found_word != all)
			cycle_failed("chain step", &status);
	}
	valid_word = found_word;
	if (ops->table_next_match(&table, matches, &valid, &found, &steps,
							  &status) != TESS_OK ||
		found_word != 0)
		cycle_failed("chain end", &status);

	/* A scan visits every record once. */
	if (ops->table_scan(&table, &cursor, offsets, TABLE_ROWS, &count,
						&status) != TESS_OK || count != TABLE_ROWS ||
		ops->table_scan(&table, &cursor, offsets, TABLE_ROWS, &count,
						&status) != TESS_OK || count != 0)
		cycle_failed("scan", &status);

	/*
	 * Grouping, in row order, into the fifth chunk: keys 0..19 find the
	 * records of 0..15, rows 16 to 19 create one record each and rows 36
	 * to 39 find those; a payload set in place is read back through
	 * another row's offset.
	 */
	init_keys(&group_column, group_values, isnull, 20, false);
	key.column = &group_column;
	pending_word = all;
	if (ops->int4_hash(&group_column, NULL, &all_rows, TESS_NULL_KEYS_GROUP,
					   hashes, &valid, &status) != TESS_OK ||
		ops->table_find_or_insert(&table, TABLE_CHUNKS - 1, hashes, 1, &key,
								  &pending, offsets, &inserted,
								  &status) != TESS_OK ||
		pending_word != 0 || inserted_word != (UINT64CONST(0xf) << 16) ||
		offsets[37] != offsets[17])
		cycle_failed("grouping", &status);
	{
		uint64		word = 1;
		TessRowMask one = {1, &word};

		if (ops->table_payloads(&table, &offsets[17], &one, &state, &status) != TESS_OK)
			cycle_failed("payload in place", &status);
	}
	memset(state, 0x5a, 8);
	if (ops->table_record(&table, offsets[37], &record,
						  &status) != TESS_OK ||
		record.payload[7] != 0x5a ||
		ops->table_stats(&table, &stats, &status) != TESS_OK ||
		stats.records != TABLE_ROWS + 4)
		cycle_failed("payload read back", &status);
	for (chunk = 0; chunk < TABLE_CHUNKS; chunk++)
		pfree(bases[chunk]);
	pfree(table.index);
	PG_RETURN_BOOL(true);
}

/*
 * regexp_replace(text, text, text), regexp_match(text, text),
 * substring(text, text) and the filters of kernels/regexp.c, called over a
 * column of 200 rows, four words of the mask: URLs, other strings,
 * multibyte UTF-8, empty strings, NULL rows and one compressed value, the
 * rows of row % 7 == 3 not selected, as Datum values and in the bytes form.
 */
#define REGEXP_ROWS 200
#define REGEXP_WORDS ((REGEXP_ROWS + 63) / 64)

typedef struct RegexpColumn
{
	Datum		values[REGEXP_ROWS];
	bool		isnull[REGEXP_ROWS];
	const char *data[REGEXP_ROWS];
	uint32		lengths[REGEXP_ROWS];
	TessDatumColumn column;
	TessBytesColumn bytes;
} RegexpColumn;

/* The counts of the cache of kernels/regexp.c, in its order (RegexCount). */
typedef enum RegexpCount
{
	REGEXP_ENTRIES,
	REGEXP_MEMORY,
	REGEXP_COMPILED,
	REGEXP_REFUSED,
	REGEXP_CRATE_ROWS,
	REGEXP_GIVEN_UP,
	REGEXP_CALLS,
	REGEXP_COUNTS
} RegexpCount;

/*
 * The counts of the cache, a bound of its memory for the test, and a limit
 * of the size of regexp_match's array for the test (0 for the default of
 * each), from the library of tessera_kernels, which gives them to this
 * module alone.
 */
static void
regexp_counts(int64 *counts)
{
	static void (*counts_of) (int64 *) = NULL;

	if (counts_of == NULL)
		counts_of = (void (*) (int64 *)) load_external_function("$libdir/tessera_kernels",
															   "tess_regexp_test_counts",
															   true, NULL);
	counts_of(counts);
}

static void
regexp_bound(Size bound)
{
	static void (*bound_of) (Size) = NULL;

	if (bound_of == NULL)
		bound_of = (void (*) (Size)) load_external_function("$libdir/tessera_kernels",
														   "tess_regexp_test_bound",
														   true, NULL);
	bound_of(bound);
}

/* A limit of the bytes of a word's results of regexp_replace for the test, 0 for the default. */
static void
regexp_results_limit(Size limit)
{
	static void (*limit_of) (Size) = NULL;

	if (limit_of == NULL)
		limit_of = (void (*) (Size)) load_external_function("$libdir/tessera_kernels",
															"tess_regexp_test_results_limit",
															true, NULL);
	limit_of(limit);
}

static void
regexp_array_limit(Size limit)
{
	static void (*limit_of) (Size) = NULL;

	if (limit_of == NULL)
		limit_of = (void (*) (Size)) load_external_function("$libdir/tessera_kernels",
															"tess_regexp_test_array_limit",
															true, NULL);
	limit_of(limit);
}

/*
 * The setting tessera.regexp_call_budget, in thousands of the crate's
 * steps, for the rest of the session; NULL for its default.
 */
static void
regexp_call_budget(const char *thousands)
{
	SetConfigOption("tessera.regexp_call_budget", thousands, PGC_USERSET, PGC_S_SESSION);
}

static void
init_regexp_column(RegexpColumn *c)
{
	for (int row = 0; row < REGEXP_ROWS; row++)
	{
		char	   *string;
		text	   *value;

		switch (row % 10)
		{
			case 1:
				string = "";
				break;
			case 2:
				string = psprintf("https://www.site%d.ru/path/%d", row % 13, row);
				break;
			case 3:
				string = psprintf("http://site%d.com/", row % 7);
				break;
			case 4:
				string = psprintf("ftp://host%d/x", row);
				break;
			case 5:
				string = psprintf("ключ-%d/путь", row % 4);
				break;
			case 6:
				string = psprintf("%d-%d", row, row * 7);
				break;
			case 7:
				string = row == 77 ? psprintf("https://www.long.ru/%0*d", 6000, 7) :
					psprintf("https://site%d.org", row);
				break;
			case 8:
				string = "abc";
				break;
			default:
				string = psprintf("http://www.x%d.ru/a/b?q=%d", row % 5, row);
				break;
		}
		c->isnull[row] = row % 10 == 0;
		value = cstring_to_text(c->isnull[row] ? "" : string);
		c->data[row] = c->isnull[row] ? NULL : VARDATA(value);
		c->lengths[row] = c->isnull[row] ? 0 : VARSIZE(value) - VARHDRSZ;
		c->values[row] = PointerGetDatum(value);
		/* The long value compressed, which the crate leaves for its row. */
		if (row == 77)
		{
			c->values[row] = toast_compress_datum(c->values[row], TOAST_PGLZ_COMPRESSION);
			if (DatumGetPointer(c->values[row]) == NULL ||
				!VARATT_IS_COMPRESSED(DatumGetPointer(c->values[row])))
				elog(ERROR, "regexp test: the long value did not compress");
		}
	}
	c->column = (TessDatumColumn) TESS_STRUCT_INITIALIZER(TessDatumColumn);
	c->column.values = c->values;
	c->column.isnull = c->isnull;
	c->column.nrows = REGEXP_ROWS;
	c->bytes = (TessBytesColumn) TESS_STRUCT_INITIALIZER(TessBytesColumn);
	c->bytes.nrows = REGEXP_ROWS;
	c->bytes.isnull = c->isnull;
	c->bytes.data = c->data;
	c->bytes.lengths = c->lengths;
}

/* The selected rows of the test, not NULL: 154 of them. */
#define REGEXP_COMPUTED 154

/*
 * The rows of REGEXP_COMPUTED of column c whose string holds a byte past
 * ASCII, which a pattern whose bounds of a word read alnum past ASCII, or
 * over ASCII alone, gives up where its search walks them.
 */
static int
regexp_past_ascii(const RegexpColumn *c)
{
	int			past_ascii = 0;

	for (int row = 0; row < REGEXP_ROWS; row++)
	{
		bool		past = false;

		for (uint32 at = 0; row % 7 != 3 && !c->isnull[row] && at < c->lengths[row]; at++)
			past |= (unsigned char) c->data[row][at] >= 0x80;
		past_ascii += past;
	}
	return past_ascii;
}

/*
 * The core's function of a match, regexp_match_no_flags or
 * textregexsubstr, over a string and a pattern, its result NULL without a
 * match, which DirectFunctionCall would take for a fault.
 */
static Datum
core_match(PGFunction core, Datum string, Datum pattern, bool *isnull)
{
	LOCAL_FCINFO(fcinfo, 2);
	Datum		result;

	InitFunctionCallInfoData(*fcinfo, NULL, 2, DEFAULT_COLLATION_OID, NULL, NULL);
	fcinfo->args[0].value = string;
	fcinfo->args[0].isnull = false;
	fcinfo->args[1].value = pattern;
	fcinfo->args[1].isnull = false;
	result = core(fcinfo);
	*isnull = fcinfo->isnull;
	return result;
}

/*
 * One call of a step over the column, of either form, against the core's
 * function at every row; an error names what differs: regexp_replace with
 * its replacement; or, its replacement NULL, a filter, which keeps the rows
 * the core's function finds true, or regexp_match and substring, whose
 * arrays and texts have the bytes of the core's; or, with a subscript, the
 * subscript of regexp_match, whose texts have the bytes of the core's
 * element, as array_get_element takes it from regexp_match_no_flags's array.
 */
static void
regexp_subscript_call(const TessFunction *function, const RegexpColumn *c, bool bytes,
					  const char *pattern, const char *replacement, const int *subscript)
{
	bool		filter = function->kind == TESS_FUNCTION_PREDICATE;
	bool		match = !filter && replacement == NULL;
	TessFunctionArg args[3];
	const TessBytesColumn *bytes_args[3] = {&c->bytes, NULL, NULL};
	Datum		values[REGEXP_ROWS];
	uint64		selection[REGEXP_WORDS] = {0};
	uint64		present[REGEXP_WORDS] = {0};
	TessRowMask rows = {REGEXP_ROWS, selection};
	TessRowMask non_nulls = {REGEXP_ROWS, present};
	TessFunctionCall call = TESS_STRUCT_INITIALIZER(TessFunctionCall);
	TessStatus	status = TESS_STRUCT_INITIALIZER(TessStatus);
	Datum		pattern_datum = CStringGetTextDatum(pattern);
	Datum		replacement_datum = replacement == NULL ? (Datum) 0 :
		CStringGetTextDatum(replacement);
	int			computed = 0;

	for (int row = 0; row < REGEXP_ROWS; row++)
		if (row % 7 != 3)
			selection[row / 64] |= UINT64CONST(1) << (row % 64);
	for (int arg = 0; arg < 3; arg++)
		args[arg] = (TessFunctionArg) TESS_STRUCT_INITIALIZER(TessFunctionArg);
	args[0].column = bytes ? NULL : &c->column;
	args[1].scalar = pattern_datum;
	args[2].scalar = subscript != NULL ? Int32GetDatum(*subscript) : replacement_datum;
	call.function = function;
	call.nargs = replacement == NULL && subscript == NULL ? 2 : 3;
	call.args = args;
	call.inputcollid = DEFAULT_COLLATION_OID;
	call.rows = &rows;
	call.values = filter ? NULL : values;
	call.non_nulls = filter ? NULL : &non_nulls;
	call.context = CurrentMemoryContext;
	call.status = &status;
	if (bytes)
		call.bytes = bytes_args;
	if (function->evaluate(&call) != TESS_OK)
		elog(ERROR, "regexp test: %s failed: %s", pattern, status.message);
	for (int row = 0; row < REGEXP_ROWS; row++)
	{
		bool		taken = row % 7 != 3 && !c->isnull[row];
		bool		set;
		text	   *ours;
		text	   *core;

		if (filter)
		{
			set = (selection[row / 64] >> (row % 64) & 1) != 0;
			if (set != (taken &&
						DatumGetBool(OidFunctionCall2Coll(function->funcid, DEFAULT_COLLATION_OID,
														  c->values[row], pattern_datum))))
				elog(ERROR, "regexp test: %s, row %d %s, against the core's function", pattern,
					 row, set ? "kept" : "left");
			computed += taken;
			continue;
		}
		set = (present[row / 64] >> (row % 64) & 1) != 0;
		if (match)
		{
			bool		substring = function->funcid == F_SUBSTRING_TEXT_TEXT;
			Oid			out = substring || subscript != NULL ? F_TEXTOUT : F_ARRAY_OUT;
			bool		core_null = true;
			Datum		result = taken ?
				core_match(substring ? textregexsubstr : regexp_match_no_flags, c->values[row],
						   pattern_datum, &core_null) : (Datum) 0;

			if (subscript != NULL && !core_null)
			{
				int			element = *subscript;

				result = array_get_element(result, 1, &element, -1, -1, false, TYPALIGN_INT,
										   &core_null);
			}

			if (set == core_null ||
				(set && (VARSIZE(DatumGetPointer(values[row])) != VARSIZE(DatumGetPointer(result)) ||
						 memcmp(DatumGetPointer(values[row]), DatumGetPointer(result),
								VARSIZE(DatumGetPointer(result))) != 0)))
				elog(ERROR, "regexp test: %s, row %d: %s against the core's %s", pattern, row,
					 set ? OidOutputFunctionCall(out, values[row]) : "NULL",
					 core_null ? "NULL" : OidOutputFunctionCall(out, result));
			computed += taken;
			continue;
		}
		if (set != taken)
			elog(ERROR, "regexp test: %s, row %d %s", pattern, row,
				 set ? "computed, not selected or NULL" : "not computed");
		if (!set)
			continue;
		computed++;
		ours = DatumGetTextPP(values[row]);
		core = DatumGetTextPP(DirectFunctionCall3Coll(textregexreplace_noopt,
													  DEFAULT_COLLATION_OID, c->values[row],
													  pattern_datum, replacement_datum));
		if (VARSIZE_ANY_EXHDR(ours) != VARSIZE_ANY_EXHDR(core) ||
			memcmp(VARDATA_ANY(ours), VARDATA_ANY(core), VARSIZE_ANY_EXHDR(core)) != 0)
			elog(ERROR, "regexp test: %s, row %d: \"%s\" against the core's \"%s\"", pattern,
				 row, text_to_cstring(ours), text_to_cstring(core));
	}
	if (computed != REGEXP_COMPUTED)
		elog(ERROR, "regexp test: %s computed %d rows", pattern, computed);
}

/* regexp_subscript_call without a subscript. */
static void
regexp_call(const TessFunction *function, const RegexpColumn *c, bool bytes,
			const char *pattern, const char *replacement)
{
	regexp_subscript_call(function, c, bytes, pattern, replacement, NULL);
}

static const TessFunction *
regexp_function(void)
{
	const TessFunction *function = registry()->find(F_REGEXP_REPLACE_TEXT_TEXT_TEXT);

	if (function == NULL || function->kind != TESS_FUNCTION_VALUE ||
		function->result_format != TESS_RESULT_DATUM ||
		function->flags != (TESS_FUNCTION_STRICT | TESS_FUNCTION_DETERMINISTIC_COLLATION |
							TESS_FUNCTION_BYTES) ||
		function->evaluate == NULL)
		elog(ERROR, "regexp test: regexp_replace is not registered as a value of text");
	return function;
}

/*
 * A match of kernels/regexp.c, by the OID of its function:
 * regexp_match(text, text) and regexp_match(text, text, text), values of
 * text[] with the flag of a subscript, or substring(text, text), a value of
 * text.
 */
static const TessFunction *
regexp_match_function(Oid funcid)
{
	const TessFunction *function = registry()->find(funcid);

	if (function == NULL || function->kind != TESS_FUNCTION_VALUE ||
		function->result_format != TESS_RESULT_DATUM ||
		function->flags != (TESS_FUNCTION_STRICT | TESS_FUNCTION_DETERMINISTIC_COLLATION |
							TESS_FUNCTION_BYTES |
							(funcid != F_SUBSTRING_TEXT_TEXT ? TESS_FUNCTION_SUBSCRIPT : 0)) ||
		function->evaluate == NULL)
		elog(ERROR, "regexp test: function %u is not registered as a value", funcid);
	return function;
}

/* A filter of kernels/regexp.c, by the OID of its function. */
static const TessFunction *
regexp_filter_function(Oid funcid)
{
	const TessFunction *function = registry()->find(funcid);

	if (function == NULL || function->kind != TESS_FUNCTION_PREDICATE ||
		function->flags != (TESS_FUNCTION_STRICT | TESS_FUNCTION_DETERMINISTIC_COLLATION |
							TESS_FUNCTION_BYTES) ||
		function->evaluate == NULL)
		elog(ERROR, "regexp test: function %u is not registered as a filter", funcid);
	return function;
}

/*
 * One call of the form with flags of regexp_like, a filter, or of
 * regexp_match, with the subscript n where subscript is given, over the
 * column as Datum values or, bytes, in the bytes form, against the core's
 * function of three arguments, the flags among them, at every row: the
 * rows a filter keeps, and the bytes of each row's array, or of its
 * element n, as array_get_element takes it, of a match. The rows the
 * crate computed, from the cache's counts.
 */
static int64
regexp_flags_call(const TessFunction *function, const RegexpColumn *c, bool bytes,
				  const char *pattern, const char *flags, const int *subscript)
{
	bool		filter = function->kind == TESS_FUNCTION_PREDICATE;
	TessFunctionArg args[4];
	const TessBytesColumn *bytes_args[4] = {&c->bytes, NULL, NULL, NULL};
	Datum		values[REGEXP_ROWS];
	uint64		selection[REGEXP_WORDS] = {0};
	uint64		present[REGEXP_WORDS] = {0};
	TessRowMask rows = {REGEXP_ROWS, selection};
	TessRowMask non_nulls = {REGEXP_ROWS, present};
	TessFunctionCall call = TESS_STRUCT_INITIALIZER(TessFunctionCall);
	TessStatus	status = TESS_STRUCT_INITIALIZER(TessStatus);
	Datum		pattern_datum = CStringGetTextDatum(pattern);
	Datum		flags_datum = CStringGetTextDatum(flags);
	int64		before[REGEXP_COUNTS];
	int64		after[REGEXP_COUNTS];
	FmgrInfo	core;

	for (int row = 0; row < REGEXP_ROWS; row++)
		if (row % 7 != 3)
			selection[row / 64] |= UINT64CONST(1) << (row % 64);
	for (int arg = 0; arg < lengthof(args); arg++)
		args[arg] = (TessFunctionArg) TESS_STRUCT_INITIALIZER(TessFunctionArg);
	args[0].column = bytes ? NULL : &c->column;
	args[1].scalar = pattern_datum;
	args[2].scalar = flags_datum;
	if (subscript != NULL)
		args[3].scalar = Int32GetDatum(*subscript);
	call.function = function;
	call.nargs = subscript != NULL ? 4 : 3;
	call.args = args;
	call.inputcollid = DEFAULT_COLLATION_OID;
	call.rows = &rows;
	call.values = filter ? NULL : values;
	call.non_nulls = filter ? NULL : &non_nulls;
	call.context = CurrentMemoryContext;
	call.status = &status;
	if (bytes)
		call.bytes = bytes_args;
	regexp_counts(before);
	if (function->evaluate(&call) != TESS_OK)
		elog(ERROR, "regexp test: %s with \"%s\" failed: %s", pattern, flags, status.message);
	regexp_counts(after);
	fmgr_info(function->funcid, &core);
	for (int row = 0; row < REGEXP_ROWS; row++)
	{
		bool		taken = row % 7 != 3 && !c->isnull[row];
		bool		core_null = true;
		Datum		result = (Datum) 0;
		bool		set;
		LOCAL_FCINFO(fcinfo, 3);

		if (taken)
		{
			InitFunctionCallInfoData(*fcinfo, &core, 3, DEFAULT_COLLATION_OID, NULL, NULL);
			fcinfo->args[0].value = c->values[row];
			fcinfo->args[0].isnull = false;
			fcinfo->args[1].value = pattern_datum;
			fcinfo->args[1].isnull = false;
			fcinfo->args[2].value = flags_datum;
			fcinfo->args[2].isnull = false;
			result = FunctionCallInvoke(fcinfo);
			core_null = fcinfo->isnull;
		}
		if (filter)
		{
			set = (selection[row / 64] >> (row % 64) & 1) != 0;
			if (set != (!core_null && DatumGetBool(result)))
				elog(ERROR, "regexp test: %s with \"%s\", row %d %s, against the core's function",
					 pattern, flags, row, set ? "kept" : "left");
			continue;
		}
		if (subscript != NULL && !core_null)
		{
			int			element = *subscript;

			result = array_get_element(result, 1, &element, -1, -1, false, TYPALIGN_INT,
									   &core_null);
		}
		set = (present[row / 64] >> (row % 64) & 1) != 0;
		if (set == core_null ||
			(set && (VARSIZE(DatumGetPointer(values[row])) != VARSIZE(DatumGetPointer(result)) ||
					 memcmp(DatumGetPointer(values[row]), DatumGetPointer(result),
							VARSIZE(DatumGetPointer(result))) != 0)))
			elog(ERROR, "regexp test: %s with \"%s\", row %d: %s against the core's %s", pattern,
				 flags, row,
				 set ? OidOutputFunctionCall(subscript != NULL ? F_TEXTOUT : F_ARRAY_OUT,
											 values[row]) : "NULL",
				 core_null ? "NULL" : OidOutputFunctionCall(subscript != NULL ? F_TEXTOUT :
															F_ARRAY_OUT, result));
	}
	return after[REGEXP_CRATE_ROWS] - before[REGEXP_CRATE_ROWS];
}

/*
 * Whether a call of function with nargs arguments, the column first and
 * text scalars after it, fails as an invalid call before it reads them.
 */
static bool
regexp_refused(const TessFunction *function, const RegexpColumn *c, int nargs)
{
	TessFunctionArg args[5];
	Datum		values[REGEXP_ROWS];
	uint64		selection[REGEXP_WORDS] = {0};
	uint64		present[REGEXP_WORDS] = {0};
	TessRowMask rows = {REGEXP_ROWS, selection};
	TessRowMask non_nulls = {REGEXP_ROWS, present};
	TessFunctionCall call = TESS_STRUCT_INITIALIZER(TessFunctionCall);
	TessStatus	status = TESS_STRUCT_INITIALIZER(TessStatus);

	Assert(nargs <= lengthof(args));
	selection[0] = 1;
	for (int arg = 0; arg < nargs; arg++)
	{
		args[arg] = (TessFunctionArg) TESS_STRUCT_INITIALIZER(TessFunctionArg);
		args[arg].scalar = CStringGetTextDatum("x");
	}
	args[0].column = &c->column;
	call.function = function;
	call.nargs = nargs;
	call.args = args;
	call.inputcollid = DEFAULT_COLLATION_OID;
	call.rows = &rows;
	call.values = values;
	call.non_nulls = &non_nulls;
	call.context = CurrentMemoryContext;
	call.status = &status;
	return function->evaluate(&call) != TESS_OK && status.code == TESS_ERROR_INVALID_ARGUMENT;
}

/*
 * Calls of a pattern over the Datum values until the crate compiles it,
 * each against the core's function, replacement NULL for a filter and for
 * a match (regexp_call): the core computes its rows until it has
 * computed the setting's rows, tessera.regexp_compile_rows, set by the
 * suite; the crate then compiles the pattern, or refuses it, and
 * computes the call's rows, or leaves them to the core. The calls made.
 */
static int
regexp_until_compiled(const TessFunction *function, const RegexpColumn *c,
					  const char *pattern, const char *replacement, bool taken)
{
	int64		before[REGEXP_COUNTS];
	int64		after[REGEXP_COUNTS];
	int			calls = 0;

	regexp_counts(before);
	do
	{
		if (++calls > 10)
			elog(ERROR, "regexp test: %s not compiled after %d calls", pattern, calls);
		regexp_call(function, c, false, pattern, replacement);
		regexp_counts(after);
	} while (after[REGEXP_COMPILED] == before[REGEXP_COMPILED] &&
			 after[REGEXP_REFUSED] == before[REGEXP_REFUSED]);
	if (after[taken ? REGEXP_COMPILED : REGEXP_REFUSED] !=
		before[taken ? REGEXP_COMPILED : REGEXP_REFUSED] + 1 ||
		after[REGEXP_CRATE_ROWS] != before[REGEXP_CRATE_ROWS] + (taken ? REGEXP_COMPUTED : 0))
		elog(ERROR, "regexp test: %s after %d calls: compiled %lld, refused %lld, "
			 "rows by the crate %lld", pattern, calls,
			 (long long) (after[REGEXP_COMPILED] - before[REGEXP_COMPILED]),
			 (long long) (after[REGEXP_REFUSED] - before[REGEXP_REFUSED]),
			 (long long) (after[REGEXP_CRATE_ROWS] - before[REGEXP_CRATE_ROWS]));
	return calls;
}

/*
 * The contract's rule "The crate computes a taken pattern". With the
 * setting at 300, each pattern is computed by the core's function over two
 * calls, 154 rows each, and compiled at the third, whose rows the crate
 * computes, the compressed value among them, as it computes those of the
 * bytes form after; a pattern the crate refuses stays with the core.
 */
Datum
tessera_test_kernels_module_regexp(PG_FUNCTION_ARGS)
{
	const TessFunction *function = regexp_function();
	static const char *const taken[][2] = {
		{"^https?://(?:www\\.)?([^/]+)/.*$", "\\1"},
		{"([0-9]+)", "<\\1>"},
		{"[a-z]+$", "[\\&]\\\\\\q"},
		{"x*", "-"},
	};
	RegexpColumn c;
	int64		before[REGEXP_COUNTS];
	int64		after[REGEXP_COUNTS];

	init_regexp_column(&c);
	for (int i = 0; i < lengthof(taken); i++)
	{
		int			calls = regexp_until_compiled(function, &c, taken[i][0], taken[i][1], true);

		if (calls != 3)
			elog(ERROR, "regexp test: %s compiled at call %d", taken[i][0], calls);
		regexp_counts(before);
		regexp_call(function, &c, true, taken[i][0], taken[i][1]);
		regexp_call(function, &c, false, taken[i][0], taken[i][1]);
		regexp_counts(after);
		if (after[REGEXP_CRATE_ROWS] != before[REGEXP_CRATE_ROWS] + 2 * REGEXP_COMPUTED ||
			after[REGEXP_COMPILED] != before[REGEXP_COMPILED])
			elog(ERROR, "regexp test: %s, a compiled pattern left rows to the core", taken[i][0]);
	}
	/* A back reference, which the crate refuses: the core's function computes it. */
	regexp_until_compiled(function, &c, "([a-z])\\1", "x", false);
	regexp_counts(before);
	regexp_call(function, &c, true, "([a-z])\\1", "x");
	regexp_counts(after);
	if (after[REGEXP_CRATE_ROWS] != before[REGEXP_CRATE_ROWS] ||
		after[REGEXP_REFUSED] != before[REGEXP_REFUSED])
		elog(ERROR, "regexp test: a refused pattern compiled again or computed by the crate");
	PG_RETURN_BOOL(true);
}

/*
 * The contract's rule "The crate computes a taken pattern" for the
 * filters, ~ and !~ of text and of char(n) and regexp_like, which share
 * the entry of a pattern compiled for a filter. With the setting at 300,
 * each pattern is computed by the core's function over two calls of ~ and
 * compiled for a filter at the third, whose rows the crate computes, the
 * compressed value among them; then every filter computes it in either
 * form by the crate. Then the pattern with a quantified group that
 * captures, which only a filter's way to compile takes, gets an entry of
 * its own for regexp_replace with an empty replacement, a key that differs
 * by its use alone: the core computes its first rows and the crate
 * refuses it, so the value compiled for a filter serves no other use. A
 * back reference stays with the core.
 */
Datum
tessera_test_kernels_module_regexp_filter(PG_FUNCTION_ARGS)
{
	static const Oid filters[] = {F_TEXTREGEXEQ, F_TEXTREGEXNE, F_BPCHARREGEXEQ,
	F_BPCHARREGEXNE, F_REGEXP_LIKE_TEXT_TEXT};
	static const char *const taken[] = {
		"^https?://(www\\.)?[a-z]+",
		"(ru|com)/|ключ",
		"[0-9]{3}",
		"[a-z]+$",
		"x*",
		"zzz",
	};
	const TessFunction *functions[lengthof(filters)];
	RegexpColumn c;
	int64		before[REGEXP_COUNTS];
	int64		after[REGEXP_COUNTS];
	int			calls;

	for (int i = 0; i < lengthof(filters); i++)
		functions[i] = regexp_filter_function(filters[i]);
	init_regexp_column(&c);
	for (int i = 0; i < lengthof(taken); i++)
	{
		calls = regexp_until_compiled(functions[0], &c, taken[i], NULL, true);
		if (calls != 3)
			elog(ERROR, "regexp test: %s compiled at call %d", taken[i], calls);
		regexp_counts(before);
		for (int f = 0; f < lengthof(functions); f++)
		{
			regexp_call(functions[f], &c, true, taken[i], NULL);
			regexp_call(functions[f], &c, false, taken[i], NULL);
		}
		regexp_counts(after);
		if (after[REGEXP_CRATE_ROWS] !=
			before[REGEXP_CRATE_ROWS] + 2 * lengthof(functions) * REGEXP_COMPUTED ||
			after[REGEXP_COMPILED] != before[REGEXP_COMPILED])
			elog(ERROR, "regexp test: %s, a compiled filter left rows to the core", taken[i]);
	}
	/*
	 * regexp_like(text, text, text) over the entry of the pattern without
	 * flags: with flags that keep case, the crate's rows in either form;
	 * with i, the case in the key, an entry of its own, whose first rows the
	 * core's function of three arguments computes. A call of two or four
	 * arguments is refused.
	 */
	{
		const TessFunction *flagged = regexp_filter_function(F_REGEXP_LIKE_TEXT_TEXT_TEXT);
		static const char *const keep[] = {"", "c", "ic", "cc"};

		for (int k = 0; k < lengthof(keep); k++)
			if (regexp_flags_call(flagged, &c, true, taken[0], keep[k], NULL) != REGEXP_COMPUTED ||
				regexp_flags_call(flagged, &c, false, taken[0], keep[k], NULL) != REGEXP_COMPUTED)
				elog(ERROR, "regexp test: %s with \"%s\" left rows to the core", taken[0], keep[k]);
		if (regexp_flags_call(flagged, &c, true, taken[0], "i", NULL) != 0)
			elog(ERROR, "regexp test: %s with \"i\" computed by the entry with regard to case",
				 taken[0]);
		if (!regexp_refused(flagged, &c, 2) || !regexp_refused(flagged, &c, 4) ||
			!regexp_refused(functions[4], &c, 3))
			elog(ERROR, "regexp test: a filter of a count of arguments not its own taken");
	}
	/* The use in the key: the filter's pattern, and no replacement, for regexp_replace. */
	calls = regexp_until_compiled(regexp_function(), &c, taken[0], "", false);
	if (calls != 3)
		elog(ERROR, "regexp test: regexp_replace of a filter's pattern refused at call %d", calls);
	regexp_counts(before);
	regexp_call(functions[0], &c, true, taken[0], NULL);
	regexp_counts(after);
	if (after[REGEXP_CRATE_ROWS] != before[REGEXP_CRATE_ROWS] + REGEXP_COMPUTED)
		elog(ERROR, "regexp test: the filter's entry left after regexp_replace's");
	/* A back reference, which the crate refuses: the core's function computes it. */
	regexp_until_compiled(functions[0], &c, "([a-z])\\1", NULL, false);
	regexp_counts(before);
	regexp_call(functions[1], &c, true, "([a-z])\\1", NULL);
	regexp_counts(after);
	if (after[REGEXP_CRATE_ROWS] != before[REGEXP_CRATE_ROWS] ||
		after[REGEXP_REFUSED] != before[REGEXP_REFUSED])
		elog(ERROR, "regexp test: a refused filter compiled again or computed by the crate");
	PG_RETURN_BOOL(true);
}

/*
 * The contract's rule "The crate computes a taken pattern" for
 * regexp_match, its subscript and substring, which share the entry of a
 * pattern. With the setting at 300, each pattern is computed by the core's
 * function over two calls and compiled at the third, whose rows the crate
 * computes, the compressed value among them, as it computes those of the
 * bytes form after, those of substring in either form, against
 * textregexsubstr, and those of the subscript by 1, by the pattern's
 * pieces, by 0, by -1 and by one past the pieces, in either form, against
 * the element of regexp_match_no_flags's array: patterns of one, two,
 * three and ten groups, without groups, of multibyte UTF-8, that match
 * empty and that match no string. A pattern substring has computed past
 * the setting's rows is compiled at its third call, and regexp_match of it
 * is the crate's at once; a pattern the subscript brings past the
 * setting's rows gets the core's elements until then. Then a pattern that
 * ~ has computed past the setting's rows, compiled for a filter without
 * its groups, starts with the core's function for regexp_match, in an
 * entry of its own whose rows of the core are counted apart, until the
 * crate compiles it with its groups at the third call. A pattern the crate
 * refuses whose group may take no part stays with the core, for substring
 * and the subscript too, whose group is NULL where it takes no part.
 */
Datum
tessera_test_kernels_module_regexp_match(PG_FUNCTION_ARGS)
{
	const TessFunction *function = regexp_match_function(F_REGEXP_MATCH_TEXT_TEXT);
	const TessFunction *substring = regexp_match_function(F_SUBSTRING_TEXT_TEXT);
	static const char *const taken[] = {
		"^https?://(?:www\\.)?([^/]+)/",
		"^(https?)://(?:www\\.)?[a-z]+([0-9]+)",
		"(ключ)-([0-9])/(путь)",
		"^(h)(t)(t)(p)(s?)(:)(/)(/)(w*)(\\.?)",
		"[0-9]+",
		"x*",
		"zzz",
	};
	/* The pieces of each taken pattern: its groups, or 1 without groups. */
	static const int pieces[] = {1, 2, 3, 10, 1, 1, 1};
	const char *filtered = "site([0-9]+)\\.(ru|com)";
	const char *piece = "//([^/.]+)\\.([a-z]+)";
	const char *element = "^([a-z]+)://(?:www\\.)?([a-z]+)";
	int			two = 2;
	RegexpColumn c;
	int64		before[REGEXP_COUNTS];
	int64		after[REGEXP_COUNTS];
	int			calls;

	StaticAssertDecl(lengthof(pieces) == lengthof(taken), "a count of pieces for each pattern");
	init_regexp_column(&c);
	for (int i = 0; i < lengthof(taken); i++)
	{
		int			subscripts[] = {1, pieces[i], 0, -1, pieces[i] + 1};

		calls = regexp_until_compiled(function, &c, taken[i], NULL, true);
		if (calls != 3)
			elog(ERROR, "regexp test: %s compiled at call %d", taken[i], calls);
		regexp_counts(before);
		regexp_call(function, &c, true, taken[i], NULL);
		regexp_call(function, &c, false, taken[i], NULL);
		regexp_call(substring, &c, true, taken[i], NULL);
		regexp_call(substring, &c, false, taken[i], NULL);
		for (int n = 0; n < lengthof(subscripts); n++)
		{
			regexp_subscript_call(function, &c, true, taken[i], NULL, &subscripts[n]);
			regexp_subscript_call(function, &c, false, taken[i], NULL, &subscripts[n]);
		}
		regexp_counts(after);
		if (after[REGEXP_CRATE_ROWS] !=
			before[REGEXP_CRATE_ROWS] + (4 + 2 * lengthof(subscripts)) * REGEXP_COMPUTED ||
			after[REGEXP_COMPILED] != before[REGEXP_COMPILED])
			elog(ERROR, "regexp test: %s, a compiled match left rows to the core", taken[i]);
	}
	/*
	 * regexp_match(text, text, text) over the entry of the pattern without
	 * flags: with flags that keep case, alone and with its subscript, four
	 * arguments, the crate's rows in either form; with i, alone and with its
	 * subscript, the case in the key, an entry of its own, whose first rows
	 * the core's function of three arguments computes. Then the counts of
	 * arguments each form refuses: two or five of the form with flags,
	 * four without, a subscript of substring.
	 */
	{
		const TessFunction *flagged = regexp_match_function(F_REGEXP_MATCH_TEXT_TEXT_TEXT);
		static const char *const keep[] = {"", "c", "ic", "cc"};

		for (int k = 0; k < lengthof(keep); k++)
			if (regexp_flags_call(flagged, &c, true, taken[1], keep[k], NULL) != REGEXP_COMPUTED ||
				regexp_flags_call(flagged, &c, false, taken[1], keep[k], NULL) != REGEXP_COMPUTED ||
				regexp_flags_call(flagged, &c, true, taken[1], keep[k], &two) != REGEXP_COMPUTED ||
				regexp_flags_call(flagged, &c, false, taken[1], keep[k], &two) != REGEXP_COMPUTED)
				elog(ERROR, "regexp test: %s with \"%s\" left rows to the core", taken[1], keep[k]);
		if (regexp_flags_call(flagged, &c, true, taken[1], "i", NULL) != 0 ||
			regexp_flags_call(flagged, &c, false, taken[1], "ci", &two) != 0)
			elog(ERROR, "regexp test: %s with \"i\" computed by the entry with regard to case",
				 taken[1]);
		if (!regexp_refused(flagged, &c, 2) || !regexp_refused(flagged, &c, 5) ||
			!regexp_refused(function, &c, 4) || !regexp_refused(substring, &c, 3))
			elog(ERROR, "regexp test: a match of a count of arguments not its own taken");
	}
	/* The subscript's first rows: the core's elements, then the crate's at the third call. */
	regexp_counts(before);
	for (calls = 1; calls <= 3; calls++)
	{
		regexp_subscript_call(function, &c, false, element, NULL, &two);
		regexp_counts(after);
		if (after[REGEXP_COMPILED] != before[REGEXP_COMPILED] + (calls == 3) ||
			after[REGEXP_CRATE_ROWS] != before[REGEXP_CRATE_ROWS] + (calls == 3) * REGEXP_COMPUTED)
			elog(ERROR, "regexp test: %s by a subscript, call %d: compiled %lld, "
				 "rows by the crate %lld", element, calls,
				 (long long) (after[REGEXP_COMPILED] - before[REGEXP_COMPILED]),
				 (long long) (after[REGEXP_CRATE_ROWS] - before[REGEXP_CRATE_ROWS]));
	}
	/* The entry shared: a pattern substring compiled, then matched. */
	calls = regexp_until_compiled(substring, &c, piece, NULL, true);
	if (calls != 3)
		elog(ERROR, "regexp test: %s compiled by substring at call %d", piece, calls);
	regexp_counts(before);
	regexp_call(function, &c, true, piece, NULL);
	regexp_counts(after);
	if (after[REGEXP_CRATE_ROWS] != before[REGEXP_CRATE_ROWS] + REGEXP_COMPUTED ||
		after[REGEXP_COMPILED] != before[REGEXP_COMPILED])
		elog(ERROR, "regexp test: %s, regexp_match after substring compiled again", piece);
	/* The use in the key: a pattern a filter compiled, then matched. */
	calls = regexp_until_compiled(regexp_filter_function(F_TEXTREGEXEQ), &c, filtered, NULL, true);
	if (calls != 3)
		elog(ERROR, "regexp test: %s filtered, compiled at call %d", filtered, calls);
	calls = regexp_until_compiled(function, &c, filtered, NULL, true);
	if (calls != 3)
		elog(ERROR, "regexp test: %s matched after a filter, compiled at call %d", filtered, calls);
	/* | over groups that capture, which the crate refuses: the core computes it. */
	regexp_until_compiled(function, &c, "(ru)|(ключ)", NULL, false);
	regexp_counts(before);
	regexp_call(function, &c, true, "(ru)|(ключ)", NULL);
	regexp_call(substring, &c, true, "(ru)|(ключ)", NULL);
	regexp_subscript_call(function, &c, true, "(ru)|(ключ)", NULL, &two);
	regexp_counts(after);
	if (after[REGEXP_CRATE_ROWS] != before[REGEXP_CRATE_ROWS] ||
		after[REGEXP_REFUSED] != before[REGEXP_REFUSED])
		elog(ERROR, "regexp test: a refused match compiled again or computed by the crate");
	PG_RETURN_BOOL(true);
}

/*
 * The contract's rule "Kept memory within a bound". With the setting at 1
 * and the cache's bound lowered to one and a half compiled patterns of one
 * shape: four patterns of that shape get their entries, then the first
 * two their compiled values, past the bound: the least recently used
 * leave, the two patterns not compiled yet among them, and the memory
 * stays within the bound after each call. Then, at a bound of one byte,
 * the entry of the call alone stays, compiled, and the crate computes its
 * rows: an entry in use never leaves; and so for the entry of a filter,
 * which pushes out regexp_replace's, and for the entry of regexp_match,
 * which pushes out the filter's.
 */
Datum
tessera_test_kernels_module_regexp_bound(PG_FUNCTION_ARGS)
{
	const TessFunction *function = regexp_function();
	const TessFunction *filter = regexp_filter_function(F_TEXTREGEXEQ);
	const TessFunction *match = regexp_match_function(F_REGEXP_MATCH_TEXT_TEXT);
	RegexpColumn c;
	int64		before[REGEXP_COUNTS];
	int64		after[REGEXP_COUNTS];
	int64		start[REGEXP_COUNTS];
	char	   *patterns[5];
	Size		one;
	Size		bound;

	init_regexp_column(&c);
	for (int i = 0; i < lengthof(patterns); i++)
		patterns[i] = psprintf("^https?://(?:www\\.)?site%d([0-9]*)\\.ru/", i);
	/* The memory a compiled pattern of the shape holds. */
	regexp_call(function, &c, false, patterns[0], "\\1");
	regexp_counts(before);
	regexp_call(function, &c, false, patterns[0], "\\1");
	regexp_counts(after);
	if (after[REGEXP_COMPILED] != before[REGEXP_COMPILED] + 1)
		elog(ERROR, "regexp test: the setting of 1 did not compile at the second call");
	one = after[REGEXP_MEMORY] - before[REGEXP_MEMORY];
	bound = one + one / 2;
	regexp_bound(bound);
	regexp_counts(start);
	for (int round = 0; round < 2; round++)
		for (int i = 1; i < 5; i++)
		{
			regexp_call(function, &c, false, patterns[i], "\\1");
			regexp_counts(after);
			if ((Size) after[REGEXP_MEMORY] > bound)
				elog(ERROR, "regexp test: %lld bytes kept past the bound of %zu",
					 (long long) after[REGEXP_MEMORY], bound);
		}
	/* The second round compiled the first two; the next two had left. */
	if (after[REGEXP_COMPILED] != start[REGEXP_COMPILED] + 2 ||
		after[REGEXP_CRATE_ROWS] != start[REGEXP_CRATE_ROWS] + 2 * REGEXP_COMPUTED ||
		after[REGEXP_ENTRIES] != 3)
		elog(ERROR, "regexp test: past the bound, %lld compiled, %lld rows by the crate, "
			 "%lld entries",
			 (long long) (after[REGEXP_COMPILED] - start[REGEXP_COMPILED]),
			 (long long) (after[REGEXP_CRATE_ROWS] - start[REGEXP_CRATE_ROWS]),
			 (long long) after[REGEXP_ENTRIES]);
	/* At a bound of a byte, the entry in use alone, kept while compiled. */
	regexp_bound(1);
	regexp_counts(before);
	for (int call = 0; call < 3; call++)
	{
		regexp_call(function, &c, call == 2, patterns[0], "<\\1>");
		regexp_counts(after);
		if (after[REGEXP_ENTRIES] != 1)
			elog(ERROR, "regexp test: %lld entries at a bound of a byte",
				 (long long) after[REGEXP_ENTRIES]);
	}
	if (after[REGEXP_COMPILED] != before[REGEXP_COMPILED] + 1 ||
		after[REGEXP_CRATE_ROWS] != before[REGEXP_CRATE_ROWS] + 2 * REGEXP_COMPUTED)
		elog(ERROR, "regexp test: at a bound of a byte, %lld compiled, %lld rows by the crate",
			 (long long) (after[REGEXP_COMPILED] - before[REGEXP_COMPILED]),
			 (long long) (after[REGEXP_CRATE_ROWS] - before[REGEXP_CRATE_ROWS]));
	/* A filter's entry under the same bound. */
	regexp_counts(before);
	for (int call = 0; call < 3; call++)
	{
		regexp_call(filter, &c, call == 2, patterns[0], NULL);
		regexp_counts(after);
		if (after[REGEXP_ENTRIES] != 1)
			elog(ERROR, "regexp test: %lld entries with a filter at a bound of a byte",
				 (long long) after[REGEXP_ENTRIES]);
	}
	if (after[REGEXP_COMPILED] != before[REGEXP_COMPILED] + 1 ||
		after[REGEXP_CRATE_ROWS] != before[REGEXP_CRATE_ROWS] + 2 * REGEXP_COMPUTED)
		elog(ERROR, "regexp test: a filter at a bound of a byte, %lld compiled, "
			 "%lld rows by the crate",
			 (long long) (after[REGEXP_COMPILED] - before[REGEXP_COMPILED]),
			 (long long) (after[REGEXP_CRATE_ROWS] - before[REGEXP_CRATE_ROWS]));
	/* A match's entry under the same bound. */
	regexp_counts(before);
	for (int call = 0; call < 3; call++)
	{
		regexp_call(match, &c, call == 2, patterns[0], NULL);
		regexp_counts(after);
		if (after[REGEXP_ENTRIES] != 1)
			elog(ERROR, "regexp test: %lld entries with a match at a bound of a byte",
				 (long long) after[REGEXP_ENTRIES]);
	}
	regexp_bound(0);
	if (after[REGEXP_COMPILED] != before[REGEXP_COMPILED] + 1 ||
		after[REGEXP_CRATE_ROWS] != before[REGEXP_CRATE_ROWS] + 2 * REGEXP_COMPUTED)
		elog(ERROR, "regexp test: a match at a bound of a byte, %lld compiled, "
			 "%lld rows by the crate",
			 (long long) (after[REGEXP_COMPILED] - before[REGEXP_COMPILED]),
			 (long long) (after[REGEXP_CRATE_ROWS] - before[REGEXP_CRATE_ROWS]));
	PG_RETURN_BOOL(true);
}

/*
 * The check of the stack before the crate compiles an entry, at a setting
 * of tessera.regexp_compile_rows of 1: a filter's first call makes a new
 * entry and the core computes its rows; at the second, which compiles it,
 * the stack's base is put far above the current frame, so that the stack
 * looks deeper than max_stack_depth, and the call raises the core's error,
 * 54001, the entry kept without a value and the cache's counts as before;
 * the base restored, the same call compiles it, its rows the crate's
 * against the core's function. The old base is restored in every way out.
 */
Datum
tessera_test_kernels_module_regexp_stack(PG_FUNCTION_ARGS)
{
	const TessFunction *filter = regexp_filter_function(F_TEXTREGEXEQ);
	const char *pattern = "^https?://(?:www\\.)?stack[0-9]*\\.ru/";
	RegexpColumn c;
	int64		before[REGEXP_COUNTS];
	int64		after[REGEXP_COUNTS];
	MemoryContext old = CurrentMemoryContext;
	ErrorData  *error = NULL;
	char		here;
	pg_stack_base_t base;

	init_regexp_column(&c);
	regexp_call(filter, &c, false, pattern, NULL);
	regexp_counts(before);
	base = set_stack_base();
	PG_TRY();
	{
		restore_stack_base(&here + (Size) (max_stack_depth + 1024) * 1024);
		regexp_call(filter, &c, false, pattern, NULL);
	}
	PG_CATCH();
	{
		restore_stack_base(base);
		MemoryContextSwitchTo(old);
		error = CopyErrorData();
		FlushErrorState();
	}
	PG_END_TRY();
	restore_stack_base(base);
	regexp_counts(after);
	if (error == NULL || error->sqlerrcode != ERRCODE_STATEMENT_TOO_COMPLEX)
		elog(ERROR, "regexp test: no error of the stack's depth before compiling: %s",
			 error == NULL ? "none" : error->message);
	if (memcmp(after, before, sizeof(before)) != 0)
		elog(ERROR, "regexp test: the counts moved at the stack's error, %lld compiled, "
			 "%lld entries",
			 (long long) (after[REGEXP_COMPILED] - before[REGEXP_COMPILED]),
			 (long long) (after[REGEXP_ENTRIES] - before[REGEXP_ENTRIES]));
	regexp_call(filter, &c, false, pattern, NULL);
	regexp_counts(after);
	if (after[REGEXP_COMPILED] != before[REGEXP_COMPILED] + 1 ||
		after[REGEXP_ENTRIES] != before[REGEXP_ENTRIES] ||
		after[REGEXP_CRATE_ROWS] != before[REGEXP_CRATE_ROWS] + REGEXP_COMPUTED)
		elog(ERROR, "regexp test: with the base restored, %lld compiled, %lld entries, "
			 "%lld rows by the crate",
			 (long long) (after[REGEXP_COMPILED] - before[REGEXP_COMPILED]),
			 (long long) (after[REGEXP_ENTRIES] - before[REGEXP_ENTRIES]),
			 (long long) (after[REGEXP_CRATE_ROWS] - before[REGEXP_CRATE_ROWS]));
	PG_RETURN_BOOL(true);
}

/*
 * The length of the second string of x in the test of an array's size,
 * whose array the limit refuses: each of the three pieces of ^(((x*))) is
 * longer than what a call holds before it makes a piece, the bounds of a
 * word, the crate's scratch area and the first row's array, and with its
 * header of 4 bytes not a multiple of 4, so each element is aligned. The
 * first string, a sixteenth of it, has an array the limits take.
 */
#define REGEXP_ARRAY_STRING (1024 * 1024 + 1)
#define REGEXP_ARRAY_FIRST (64 * 1024 + 1)

/*
 * A value of tessera.regexp_call_budget at which a call of the crate over
 * the test's two strings of x finishes the first, a walk of some 65 000
 * steps that one unit of the crate's work takes past the budget, but not
 * the second: the word takes two calls, a string each, and no string goes
 * to the core.
 */
#define REGEXP_ARRAY_CALLS "1"

/*
 * One call of regexp_match, or of its subscript by *subscript, over a
 * column of the two strings, with the limit of an array's size lowered to
 * limit, in a context of its own: the call's error, the context's memory
 * at it below the second string's length, so no piece of the second row
 * was made; or NULL, both rows then computed by the crate in `calls`
 * calls, each the core's.
 */
static ErrorData *
regexp_array_call(const TessFunction *function, Datum *strings, Datum pattern,
				  const int *subscript, Size limit, int calls)
{
	TessFunctionArg args[3];
	bool		isnull[2] = {false, false};
	Datum		values[2] = {(Datum) 0, (Datum) 0};
	uint64		selection = 0b11;
	uint64		present = 0;
	TessRowMask rows = {2, &selection};
	TessRowMask non_nulls = {2, &present};
	TessDatumColumn column = TESS_STRUCT_INITIALIZER(TessDatumColumn);
	TessFunctionCall call = TESS_STRUCT_INITIALIZER(TessFunctionCall);
	TessStatus	status = TESS_STRUCT_INITIALIZER(TessStatus);
	MemoryContext old = CurrentMemoryContext;
	ErrorData  *error = NULL;
	volatile TessStatusCode code = TESS_OK;
	int64		before[REGEXP_COUNTS];
	int64		after[REGEXP_COUNTS];

	column.values = strings;
	column.isnull = isnull;
	column.nrows = 2;
	for (int arg = 0; arg < 3; arg++)
		args[arg] = (TessFunctionArg) TESS_STRUCT_INITIALIZER(TessFunctionArg);
	args[0].column = &column;
	args[1].scalar = pattern;
	if (subscript != NULL)
		args[2].scalar = Int32GetDatum(*subscript);
	call.function = function;
	call.nargs = subscript != NULL ? 3 : 2;
	call.args = args;
	call.inputcollid = DEFAULT_COLLATION_OID;
	call.rows = &rows;
	call.values = values;
	call.non_nulls = &non_nulls;
	call.context = AllocSetContextCreate(old, "regexp array size test", ALLOCSET_DEFAULT_SIZES);
	call.status = &status;
	regexp_counts(before);
	regexp_array_limit(limit);
	PG_TRY();
	{
		code = function->evaluate(&call);
	}
	PG_CATCH();
	{
		MemoryContextSwitchTo(old);
		error = CopyErrorData();
		FlushErrorState();
	}
	PG_END_TRY();
	regexp_array_limit(0);
	regexp_counts(after);
	if (error != NULL)
	{
		if (MemoryContextMemAllocated(call.context, true) >= REGEXP_ARRAY_STRING)
			elog(ERROR, "regexp test: %zu bytes made before the error of an array's size",
				 MemoryContextMemAllocated(call.context, true));
		MemoryContextDelete(call.context);
		return error;
	}
	if (code != TESS_OK)
		elog(ERROR, "regexp test: an array's size failed: %s", status.message);
	for (int row = 0; row < 2; row++)
	{
		bool		set = (present >> row & 1) != 0;
		bool		core_null;
		Datum		core = core_match(regexp_match_no_flags, strings[row], pattern, &core_null);

		if (subscript != NULL && !core_null)
		{
			int			element = *subscript;

			core = array_get_element(core, 1, &element, -1, -1, false, TYPALIGN_INT, &core_null);
		}
		if (set == core_null || (set && !datumIsEqual(values[row], core, false, -1)))
			elog(ERROR, "regexp test: an array's size at a limit of %zu, row %d: %s", limit, row,
				 set == core_null ? "NULL differs from the core's" : "a value not the core's");
	}
	if (after[REGEXP_CRATE_ROWS] != before[REGEXP_CRATE_ROWS] + 2 ||
		after[REGEXP_CALLS] != before[REGEXP_CALLS] + calls)
		elog(ERROR, "regexp test: an array's size at a limit of %zu: rows by the crate %lld "
			 "in %lld calls", limit,
			 (long long) (after[REGEXP_CRATE_ROWS] - before[REGEXP_CRATE_ROWS]),
			 (long long) (after[REGEXP_CALLS] - before[REGEXP_CALLS]));
	MemoryContextDelete(call.context);
	return NULL;
}

/* A text of len bytes of x. */
static Datum
regexp_x(Size len)
{
	text	   *string = palloc(VARHDRSZ + len);

	memset(VARDATA(string), 'x', len);
	SET_VARSIZE(string, VARHDRSZ + len);
	return PointerGetDatum(string);
}

/*
 * The size of regexp_match's array checked before a piece is made, the
 * limit lowered for the test from the most one allocation holds. Over a
 * column of two strings of x, the second one byte longer than 1 MiB and
 * the first a sixteenth of it, ^(((x*))) has three pieces of the whole
 * string, each aligned; the core's array of the second row gives the sum
 * of its elements and its whole size, with its header, which the first
 * row's array passes far below. At one byte below the second's elements'
 * sum the step raises construct_md_array's error, at one below its whole
 * the allocation's, each with the number the core prints there, the first
 * row's array or piece made and no piece of the second, and at the whole
 * it computes the core's rows: for the array, and for the subscripts 0, 1
 * and 4, one past the pieces, of which the core makes the whole array too.
 * So at the default of tessera.regexp_call_budget, where one call takes
 * the word, and at REGEXP_ARRAY_CALLS, where the first row passes in the
 * first call and the second fails in the second: the check precedes every
 * row's array and piece in a word of one call and of several. The
 * SQLSTATEs of each form at the three limits, 00000 for none, at each
 * value.
 */
Datum
tessera_test_kernels_module_regexp_array_size(PG_FUNCTION_ARGS)
{
	const TessFunction *function = regexp_match_function(F_REGEXP_MATCH_TEXT_TEXT);
	const char *pattern = "^(((x*)))";
	Datum		pattern_datum = CStringGetTextDatum(pattern);
	static const int subscripts[] = {0, 1, 4};
	static const char *const budgets[] = {NULL, REGEXP_ARRAY_CALLS};
	Datum		strings[2] = {regexp_x(REGEXP_ARRAY_FIRST), regexp_x(REGEXP_ARRAY_STRING)};
	RegexpColumn c;
	ArrayType  *array;
	bool		isnull;
	Size		elements;
	Size		whole;
	StringInfoData out;

	init_regexp_column(&c);
	regexp_until_compiled(function, &c, pattern, NULL, true);
	array = DatumGetArrayTypeP(core_match(regexp_match_no_flags, strings[1], pattern_datum,
										  &isnull));
	if (isnull || ARR_NDIM(array) != 1 || ARR_DIMS(array)[0] != 3)
		elog(ERROR, "regexp test: %s did not give three pieces", pattern);
	whole = VARSIZE(array);
	elements = whole - ARR_DATA_OFFSET(array);
	initStringInfo(&out);
	for (int budget = 0; budget < lengthof(budgets); budget++)
	{
		regexp_call_budget(budgets[budget]);
		appendStringInfo(&out, "%sat %s: ", budget == 0 ? "" : "; ",
						 budgets[budget] == NULL ? "the default" : budgets[budget]);
		for (int form = 0; form <= lengthof(subscripts); form++)
		{
			const int  *subscript = form == 0 ? NULL : &subscripts[form - 1];
			const Size	limits[] = {elements - 1, whole - 1, whole};

			if (subscript != NULL)
				appendStringInfo(&out, ", [%d]:", *subscript);
			else
				appendStringInfoString(&out, "array:");
			for (int i = 0; i < lengthof(limits); i++)
			{
				ErrorData  *error = regexp_array_call(function, strings, pattern_datum, subscript,
													  limits[i], budget + 1);
				/* The core's error at the limit: construct_md_array's, the allocation's, none. */
				int			sqlstate = i == 0 ? ERRCODE_PROGRAM_LIMIT_EXCEEDED :
					ERRCODE_INTERNAL_ERROR;
				char	   *message = i == 0 ?
					psprintf("array size exceeds the maximum allowed (%zu)", limits[i]) :
					i == 1 ? psprintf("invalid memory alloc request size %zu", whole) : NULL;

				if ((error == NULL) != (message == NULL) ||
					(error != NULL && (error->sqlerrcode != sqlstate ||
									   strcmp(error->message, message) != 0)))
					elog(ERROR, "regexp test: %s at a limit of %zu: %s against the core's %s",
						 pattern, limits[i], error == NULL ? "no error" : error->message,
						 message == NULL ? "none" : message);
				appendStringInfo(&out, " %s",
								 error == NULL ? "00000" : unpack_sql_state(sqlstate));
			}
		}
	}
	regexp_call_budget(NULL);
	PG_RETURN_TEXT_P(cstring_to_text(out.data));
}

/*
 * A case of the test of a call's budget: a function with its pattern, and
 * the middle of the three values of tessera.regexp_call_budget it is
 * called at, in thousands of the crate's steps. At 1 the long string of
 * row 77, whose units of work pass a thousand steps, goes to the core's
 * function; at the middle value the long string finishes alone, so that
 * none goes to the core, while the word that holds it in the bytes form
 * takes several calls, as the word passes the budget with it; at the
 * default, NULL, each word takes one call, the long string's own call of
 * a compressed value among them.
 */
typedef struct RegexpBudget
{
	const TessFunction *function;
	const char *pattern;
	const char *replacement;
	const int  *subscript;
	const char *middle;
} RegexpBudget;

/* The words of the test's column: four, and the compressed value's own as Datum values. */
#define REGEXP_BYTES_WORDS 4
#define REGEXP_DATUM_WORDS 5

/*
 * One call of a case of the budget test in a form of the column, against
 * the core's function at every row (regexp_subscript_call): the strings
 * given up and the calls the call took, the crate computing every other
 * row.
 */
static void
regexp_budget_call(const RegexpBudget *test, const RegexpColumn *c, bool bytes,
				   int64 *given_up, int64 *calls)
{
	int64		before[REGEXP_COUNTS];
	int64		after[REGEXP_COUNTS];

	regexp_counts(before);
	regexp_subscript_call(test->function, c, bytes, test->pattern, test->replacement,
						  test->subscript);
	regexp_counts(after);
	*given_up = after[REGEXP_GIVEN_UP] - before[REGEXP_GIVEN_UP];
	*calls = after[REGEXP_CALLS] - before[REGEXP_CALLS];
	if (after[REGEXP_CRATE_ROWS] - before[REGEXP_CRATE_ROWS] + *given_up != REGEXP_COMPUTED ||
		after[REGEXP_COMPILED] != before[REGEXP_COMPILED])
		elog(ERROR, "regexp test: %s, %lld rows by the crate and %lld given up of %d",
			 test->pattern, (long long) (after[REGEXP_CRATE_ROWS] - before[REGEXP_CRATE_ROWS]),
			 (long long) *given_up, REGEXP_COMPUTED);
}

/*
 * One call of regexp_replace over a word of nrows values, each row against
 * the core's function, with the limit of a word's results lowered to limit
 * for the call, 0 for the default: the rows the crate computed, the
 * strings it gave up and its calls.
 */
static void
regexp_word_call(Datum *strings, int nrows, const char *pattern, const char *replacement,
				 Size limit, int64 *crate_rows, int64 *given_up, int64 *calls)
{
	const TessFunction *function = regexp_function();
	TessFunctionArg args[3];
	bool		isnull[64] = {false};
	Datum		values[64];
	uint64		selection = nrows == 64 ? ~UINT64CONST(0) : (UINT64CONST(1) << nrows) - 1;
	uint64		present = 0;
	TessRowMask rows = {nrows, &selection};
	TessRowMask non_nulls = {nrows, &present};
	TessDatumColumn column = TESS_STRUCT_INITIALIZER(TessDatumColumn);
	TessFunctionCall call = TESS_STRUCT_INITIALIZER(TessFunctionCall);
	TessStatus	status = TESS_STRUCT_INITIALIZER(TessStatus);
	Datum		pattern_datum = CStringGetTextDatum(pattern);
	Datum		replacement_datum = CStringGetTextDatum(replacement);
	int64		before[REGEXP_COUNTS];
	int64		after[REGEXP_COUNTS];
	TessStatusCode code;

	Assert(nrows >= 1 && nrows <= 64);
	column.values = strings;
	column.isnull = isnull;
	column.nrows = nrows;
	for (int arg = 0; arg < 3; arg++)
		args[arg] = (TessFunctionArg) TESS_STRUCT_INITIALIZER(TessFunctionArg);
	args[0].column = &column;
	args[1].scalar = pattern_datum;
	args[2].scalar = replacement_datum;
	call.function = function;
	call.nargs = 3;
	call.args = args;
	call.inputcollid = DEFAULT_COLLATION_OID;
	call.rows = &rows;
	call.values = values;
	call.non_nulls = &non_nulls;
	call.context = CurrentMemoryContext;
	call.status = &status;
	regexp_counts(before);
	regexp_results_limit(limit);
	code = function->evaluate(&call);
	regexp_results_limit(0);
	regexp_counts(after);
	if (code != TESS_OK)
		elog(ERROR, "regexp test: %s failed: %s", pattern, status.message);
	for (int row = 0; row < nrows; row++)
	{
		text	   *core = DatumGetTextPP(DirectFunctionCall3Coll(textregexreplace_noopt,
																 DEFAULT_COLLATION_OID,
																 strings[row], pattern_datum,
																 replacement_datum));
		text	   *ours;

		if ((present >> row & 1) == 0)
			elog(ERROR, "regexp test: %s, row %d not computed", pattern, row);
		ours = DatumGetTextPP(values[row]);
		if (VARSIZE_ANY_EXHDR(ours) != VARSIZE_ANY_EXHDR(core) ||
			memcmp(VARDATA_ANY(ours), VARDATA_ANY(core), VARSIZE_ANY_EXHDR(core)) != 0)
			elog(ERROR, "regexp test: %s, row %d differs from the core's", pattern, row);
	}
	*crate_rows = after[REGEXP_CRATE_ROWS] - before[REGEXP_CRATE_ROWS];
	*given_up = after[REGEXP_GIVEN_UP] - before[REGEXP_GIVEN_UP];
	*calls = after[REGEXP_CALLS] - before[REGEXP_CALLS];
}

/*
 * A word of ten strings of 300 x by zzzz, which matches none, at a budget
 * of a thousand steps. The searches of the ten, some 3 000 steps, spend
 * the first call's budget before it sizes any, so the call answers none;
 * every later call is then over a row alone, which its budget finishes:
 * eleven calls, one a string and the first, and none given up, where a
 * call over the rest after each row alone would spend a budget on
 * searches again. Then the bytes of the word's results, 300 a row,
 * summed over its calls against a limit lowered for the test: at 1 000,
 * the fourth row's call brings the word's past it, and the crate keeps
 * the three rows of its earlier calls while the core's function computes
 * the seven from that call on, which the core's rows of a word past the
 * limit do not count as given up; at 250, the first row's call does, and
 * the core's function computes them all. A limit checked a call at a time
 * would keep every row of 300 bytes with the crate.
 */
static void
regexp_word_budget(const RegexpColumn *c)
{
	static const struct
	{
		Size		limit;
		int64		crate_rows;
		int64		calls;
	}			cases[] = {{0, 10, 11}, {1000, 3, 5}, {250, 0, 2}};
	Datum		strings[10];

	for (int row = 0; row < lengthof(strings); row++)
		strings[row] = regexp_x(300);
	regexp_until_compiled(regexp_function(), c, "zzzz", "", true);
	regexp_call_budget("1");
	for (int i = 0; i < lengthof(cases); i++)
	{
		int64		crate_rows;
		int64		given_up;
		int64		calls;

		regexp_word_call(strings, lengthof(strings), "zzzz", "", cases[i].limit, &crate_rows,
						 &given_up, &calls);
		if (crate_rows != cases[i].crate_rows || given_up != 0 || calls != cases[i].calls)
			elog(ERROR, "regexp test: ten rows of 300 x at a limit of %zu: %lld rows by the "
				 "crate, %lld given up, %lld calls", cases[i].limit, (long long) crate_rows,
				 (long long) given_up, (long long) calls);
	}
	regexp_call_budget(NULL);
}

/*
 * The scenario "A word in several calls" of regexp-functions: the step of
 * each function, regexp_replace, a filter, regexp_match, its subscript and
 * substring, over the column of 200 rows at three values of
 * tessera.regexp_call_budget (RegexpBudget), each row against the core's
 * function. At 1, the core's function computes the long string, one string
 * given up in each form; at the middle value no string is given up, and
 * the word of the long string in the bytes form takes several calls; at
 * the default each word takes one call and none is given up. In each, the
 * crate computes every row of the call but those it gives up: the
 * contract's rule "The crate computes a taken pattern", the strings given
 * up counted. Then a word whose searches spend the budget before its
 * sizing, and the bytes of a word's results summed over its calls
 * (regexp_word_budget).
 */
Datum
tessera_test_kernels_module_regexp_budget(PG_FUNCTION_ARGS)
{
	static const int one = 1;
	RegexpBudget tests[] = {
		/* The long string some 18 thousand steps, its word without it some 1.9 thousand. */
		{regexp_function(), "([0-9]+)", "<\\1>", NULL, "19"},
		/* The long string some 12 thousand steps, its word without it some 0.9 thousand. */
		{regexp_filter_function(F_TEXTREGEXEQ), "[0-9]+", NULL, NULL, "7"},
		{regexp_match_function(F_REGEXP_MATCH_TEXT_TEXT), "([0-9]+)", NULL, NULL, "7"},
		{regexp_match_function(F_REGEXP_MATCH_TEXT_TEXT), "([0-9]+)", NULL, &one, "7"},
		{regexp_match_function(F_SUBSTRING_TEXT_TEXT), "([0-9]+)", NULL, NULL, "7"},
	};
	RegexpColumn c;

	init_regexp_column(&c);
	for (int i = 0; i < lengthof(tests); i++)
	{
		const RegexpBudget *test = &tests[i];
		const char *budgets[] = {"1", test->middle, NULL};

		if (test->subscript == NULL && test->function->funcid != F_SUBSTRING_TEXT_TEXT)
			regexp_until_compiled(test->function, &c, test->pattern, test->replacement, true);
		for (int budget = 0; budget < lengthof(budgets); budget++)
		{
			regexp_call_budget(budgets[budget]);
			for (int form = 0; form < 2; form++)
			{
				bool		bytes = form == 1;
				int64		words = bytes ? REGEXP_BYTES_WORDS : REGEXP_DATUM_WORDS;
				int64		given_up;
				int64		calls;
				bool		expected;

				regexp_budget_call(test, &c, bytes, &given_up, &calls);
				if (budget == 0)
					expected = given_up == 1 && calls >= words;
				else if (budget == 1)
					expected = given_up == 0 && (bytes ? calls > words : calls >= words);
				else
					expected = given_up == 0 && calls == words;
				if (!expected)
					elog(ERROR, "regexp test: %s at %s, %s: %lld given up, %lld calls over %lld words",
						 test->pattern, budgets[budget] == NULL ? "the default" : budgets[budget],
						 bytes ? "bytes" : "Datum values", (long long) given_up,
						 (long long) calls, (long long) words);
			}
		}
	}
	regexp_call_budget(NULL);
	regexp_word_budget(&c);
	PG_RETURN_BOOL(true);
}

/*
 * A case of the test of regexp_replace's forms: the OID of its function, of
 * nargs arguments; its pattern and replacement; its start and count, of the
 * forms that take them; its flags, or NULL; and the strings a call over the
 * column of 200 rows gives up past their own budget of work.
 */
typedef struct RegexpForm
{
	Oid			funcid;
	int			nargs;
	const char *pattern;
	const char *replacement;
	int32		start;
	int32		count;
	const char *flags;
	int64		given_up;
} RegexpForm;

/* The arguments of a case after the column, in its function's order. */
static void
regexp_form_args(const RegexpForm *form, Datum *scalars)
{
	int			next = 3;

	scalars[1] = CStringGetTextDatum(form->pattern);
	scalars[2] = CStringGetTextDatum(form->replacement);
	if (form->funcid != F_REGEXP_REPLACE_TEXT_TEXT_TEXT_TEXT)
		scalars[next++] = Int32GetDatum(form->start);
	if (form->nargs >= 5)
		scalars[next++] = Int32GetDatum(form->count);
	if (form->flags != NULL)
		scalars[next++] = CStringGetTextDatum(form->flags);
	if (next != form->nargs)
		elog(ERROR, "regexp test: a case of %d arguments with %d", form->nargs, next);
}

/*
 * One call of a case over a column, as Datum values or, bytes given, in the
 * bytes form, its rows `selection`, against the core's function of the
 * case, with every argument, at every row: each selected row not NULL gets
 * the core's text, and no other row a value. deltas gets what the call
 * added to each count of the cache.
 */
static void
regexp_form_call(const RegexpForm *form, const TessDatumColumn *column,
				 const TessBytesColumn *bytes, const uint64 *selection, int64 *deltas)
{
	const TessFunction *function = registry()->find(form->funcid);
	int			nrows = column->nrows;
	TessFunctionArg args[6];
	const TessBytesColumn *bytes_args[6] = {bytes};
	Datum		scalars[6];
	Datum		values[REGEXP_ROWS];
	uint64		chosen[REGEXP_WORDS];
	uint64		present[REGEXP_WORDS] = {0};
	TessRowMask rows = {nrows, chosen};
	TessRowMask non_nulls = {nrows, present};
	TessFunctionCall call = TESS_STRUCT_INITIALIZER(TessFunctionCall);
	TessStatus	status = TESS_STRUCT_INITIALIZER(TessStatus);
	FmgrInfo	core;
	int64		before[REGEXP_COUNTS];
	int64		after[REGEXP_COUNTS];

	if (function == NULL || function->kind != TESS_FUNCTION_VALUE ||
		function->result_format != TESS_RESULT_DATUM ||
		function->flags != (TESS_FUNCTION_STRICT | TESS_FUNCTION_DETERMINISTIC_COLLATION |
							TESS_FUNCTION_BYTES) ||
		function->evaluate == NULL)
		elog(ERROR, "regexp test: function %u is not registered as a value of text", form->funcid);
	Assert(nrows <= REGEXP_ROWS && form->nargs <= lengthof(args));
	memcpy(chosen, selection, sizeof(chosen));
	regexp_form_args(form, scalars);
	for (int arg = 0; arg < form->nargs; arg++)
	{
		args[arg] = (TessFunctionArg) TESS_STRUCT_INITIALIZER(TessFunctionArg);
		if (arg > 0)
			args[arg].scalar = scalars[arg];
	}
	args[0].column = bytes != NULL ? NULL : column;
	call.function = function;
	call.nargs = form->nargs;
	call.args = args;
	call.inputcollid = DEFAULT_COLLATION_OID;
	call.rows = &rows;
	call.values = values;
	call.non_nulls = &non_nulls;
	call.context = CurrentMemoryContext;
	call.status = &status;
	if (bytes != NULL)
		call.bytes = bytes_args;
	regexp_counts(before);
	if (function->evaluate(&call) != TESS_OK)
		elog(ERROR, "regexp test: %s by function %u failed: %s", form->pattern, form->funcid,
			 status.message);
	regexp_counts(after);
	fmgr_info(form->funcid, &core);
	for (int row = 0; row < nrows; row++)
	{
		bool		taken = (selection[row / 64] >> (row % 64) & 1) != 0 && !column->isnull[row];
		bool		set = (present[row / 64] >> (row % 64) & 1) != 0;
		LOCAL_FCINFO(fcinfo, 6);
		text	   *ours;
		text	   *theirs;

		if (set != taken)
			elog(ERROR, "regexp test: %s by function %u, row %d %s", form->pattern, form->funcid,
				 row, set ? "computed, not selected or NULL" : "not computed");
		if (!set)
			continue;
		InitFunctionCallInfoData(*fcinfo, &core, form->nargs, DEFAULT_COLLATION_OID, NULL, NULL);
		fcinfo->args[0].value = column->values[row];
		fcinfo->args[0].isnull = false;
		for (int arg = 1; arg < form->nargs; arg++)
		{
			fcinfo->args[arg].value = scalars[arg];
			fcinfo->args[arg].isnull = false;
		}
		theirs = DatumGetTextPP(FunctionCallInvoke(fcinfo));
		ours = DatumGetTextPP(values[row]);
		if (VARSIZE_ANY_EXHDR(ours) != VARSIZE_ANY_EXHDR(theirs) ||
			memcmp(VARDATA_ANY(ours), VARDATA_ANY(theirs), VARSIZE_ANY_EXHDR(theirs)) != 0)
			elog(ERROR, "regexp test: %s by function %u, row %d: \"%s\" against the core's \"%s\"",
				 form->pattern, form->funcid, row, text_to_cstring(ours), text_to_cstring(theirs));
	}
	for (int count = 0; count < REGEXP_COUNTS; count++)
		deltas[count] = after[count] - before[count];
}

/*
 * Row `row` of the column set to len bytes of x, in place in the bytes form
 * and, compress, compressed as a Datum value.
 */
static void
regexp_column_x(RegexpColumn *c, int row, Size len, bool compress)
{
	Datum		string = regexp_x(len);

	c->data[row] = VARDATA(DatumGetPointer(string));
	c->lengths[row] = len;
	c->values[row] = string;
	if (compress)
	{
		c->values[row] = toast_compress_datum(string, TOAST_PGLZ_COMPRESSION);
		if (DatumGetPointer(c->values[row]) == NULL ||
			!VARATT_IS_COMPRESSED(DatumGetPointer(c->values[row])))
			elog(ERROR, "regexp test: %zu x did not compress", len);
	}
}

/*
 * The requirement "regexp_replace with flags, a start and a count" of
 * regexp-functions, and the contract's rule "The crate computes a taken
 * pattern" for the forms: the step of each form of regexp_replace, with
 * empty flags and g, a start, a start and a count, and both with flags, a
 * count overriding g, over the column of 200 rows, whose row 18 is 64 x in
 * place and row 77 2 000 x, compressed as a Datum value. Each case is
 * called over the Datum values until the crate compiles its pattern, the
 * core's function computing its rows before, then in the bytes form and as
 * Datum values, against the core's function of the form at every row: the
 * crate computes every row but the strings it gives up, the two of x under
 * every match of x[^y]*z|x, past their own budget of work, which the core's
 * function computes, in place and unpacked. Then, at a budget of a call of
 * a thousand steps, a word of 2 000 x and abc by [a-z]+ from a start: the
 * find from a start searches and sizes the first string alone and goes on
 * past it, so its call that finished none gives that string to the core's
 * function with no call over it alone, two calls in all, where the find of
 * today, from a start of 1, takes a third.
 */
Datum
tessera_test_kernels_module_regexp_forms(PG_FUNCTION_ARGS)
{
	static const RegexpForm forms[] = {
		/* Empty flags: the find of today. */
		{F_REGEXP_REPLACE_TEXT_TEXT_TEXT_TEXT, 4, "([a-z]+)\\.", "<\\1>", 1, 1, "", 0},
		/* g: every match, the strings of x given up. */
		{F_REGEXP_REPLACE_TEXT_TEXT_TEXT_TEXT, 4, "x[^y]*z|x", "-", 1, 0, "g", 2},
		/* A start inside the strings, and one past every string. */
		{F_REGEXP_REPLACE_TEXT_TEXT_TEXT_INT4, 4, "[a-z]+", "#", 3, 1, NULL, 0},
		{F_REGEXP_REPLACE_TEXT_TEXT_TEXT_INT4, 4, "[0-9]", "#", PG_INT32_MAX, 1, NULL, 0},
		/* A start and the second match; every match for a count of 0. */
		{F_REGEXP_REPLACE_TEXT_TEXT_TEXT_INT4_INT4, 5, "([0-9])([0-9]*)", "\\2\\1", 2, 2, NULL, 0},
		{F_REGEXP_REPLACE_TEXT_TEXT_TEXT_INT4_INT4, 5, "x[^y]*z|x", "+", 1, 0, NULL, 2},
		/* With flags: every match from a start, and a count of 1 over g, the find of today. */
		{F_REGEXP_REPLACE_TEXT_TEXT_TEXT_INT4_INT4_TEXT, 6, "x[^y]*z|x", "*", 4, 0, "g", 2},
		{F_REGEXP_REPLACE_TEXT_TEXT_TEXT_INT4_INT4_TEXT, 6, "[a-z]+", "_", 1, 1, "g", 0},
	};
	/* [a-z]+ by #, compiled above, from a start of 3 and of 1: two calls and three. */
	static const RegexpForm word_forms[] = {
		{F_REGEXP_REPLACE_TEXT_TEXT_TEXT_INT4, 4, "[a-z]+", "#", 3, 1, NULL, 0},
		{F_REGEXP_REPLACE_TEXT_TEXT_TEXT_INT4, 4, "[a-z]+", "#", 1, 1, NULL, 0},
	};
	static const int64 word_calls[] = {2, 3};
	RegexpColumn c;
	uint64		selection[REGEXP_WORDS] = {0};
	int64		deltas[REGEXP_COUNTS];
	Datum		strings[2] = {regexp_x(2000), CStringGetTextDatum("abc")};
	bool		isnull[2] = {false, false};
	TessDatumColumn word = TESS_STRUCT_INITIALIZER(TessDatumColumn);
	uint64		both[REGEXP_WORDS] = {0b11};

	init_regexp_column(&c);
	regexp_column_x(&c, 18, 64, false);
	regexp_column_x(&c, 77, 2000, true);
	for (int row = 0; row < REGEXP_ROWS; row++)
		if (row % 7 != 3)
			selection[row / 64] |= UINT64CONST(1) << (row % 64);
	for (int i = 0; i < lengthof(forms); i++)
	{
		const RegexpForm *form = &forms[i];
		int			calls = 0;

		do
		{
			if (++calls > 10)
				elog(ERROR, "regexp test: %s not compiled after %d calls", form->pattern, calls);
			regexp_form_call(form, &c.column, NULL, selection, deltas);
			if (deltas[REGEXP_COMPILED] == 0 &&
				(deltas[REGEXP_REFUSED] != 0 || deltas[REGEXP_CRATE_ROWS] != 0 ||
				 deltas[REGEXP_GIVEN_UP] != 0))
				elog(ERROR, "regexp test: %s, the crate computed rows before compiling",
					 form->pattern);
		} while (deltas[REGEXP_COMPILED] == 0);
		for (int form_of_column = 0; form_of_column < 3; form_of_column++)
		{
			/* The compiling call, then the bytes form and the Datum values again. */
			if (form_of_column > 0)
				regexp_form_call(form, &c.column, form_of_column == 1 ? &c.bytes : NULL,
								 selection, deltas);
			if (deltas[REGEXP_COMPILED] != (form_of_column == 0) ||
				deltas[REGEXP_GIVEN_UP] != form->given_up ||
				deltas[REGEXP_CRATE_ROWS] != REGEXP_COMPUTED - form->given_up)
				elog(ERROR, "regexp test: %s by function %u, %s: %lld rows by the crate, "
					 "%lld given up", form->pattern, form->funcid,
					 form_of_column == 1 ? "bytes" : "Datum values",
					 (long long) deltas[REGEXP_CRATE_ROWS], (long long) deltas[REGEXP_GIVEN_UP]);
		}
	}
	word.values = strings;
	word.isnull = isnull;
	word.nrows = 2;
	regexp_call_budget("1");
	for (int i = 0; i < lengthof(word_forms); i++)
	{
		regexp_form_call(&word_forms[i], &word, NULL, both, deltas);
		if (deltas[REGEXP_CALLS] != word_calls[i] || deltas[REGEXP_GIVEN_UP] != 1 ||
			deltas[REGEXP_CRATE_ROWS] != 1)
			elog(ERROR, "regexp test: 2 000 x and abc from a start of %d: %lld calls, "
				 "%lld given up, %lld rows by the crate", word_forms[i].start,
				 (long long) deltas[REGEXP_CALLS], (long long) deltas[REGEXP_GIVEN_UP],
				 (long long) deltas[REGEXP_CRATE_ROWS]);
	}
	regexp_call_budget(NULL);
	PG_RETURN_BOOL(true);
}

/*
 * The rows the crate pg-regex has computed in this backend, for a suite to
 * read before and after a query and so show that the crate computed rows
 * of the query.
 */
Datum
tessera_test_kernels_module_regexp_crate_rows(PG_FUNCTION_ARGS)
{
	int64		counts[REGEXP_COUNTS];

	regexp_counts(counts);
	PG_RETURN_INT64(counts[REGEXP_CRATE_ROWS]);
}

/*
 * The strings the crate pg-regex has given up to the core's function in
 * this backend, which a whole budget of a call did not finish alone, for
 * a suite to read before and after a query.
 */
Datum
tessera_test_kernels_module_regexp_given_up(PG_FUNCTION_ARGS)
{
	int64		counts[REGEXP_COUNTS];

	regexp_counts(counts);
	PG_RETURN_INT64(counts[REGEXP_GIVEN_UP]);
}

/*
 * The table of cases kernels/regexp.c builds for a pattern under a
 * collation (regex_cases), from the library of tessera_kernels, which gives
 * it to this module alone: false where Tessera does not give the crate the
 * collation's cases.
 */
static bool
regexp_cases(Oid collation, const char *pattern, uint32 (**rows)[3], Size *nrows)
{
	static bool (*cases_of) (Oid, const char *, int, uint32 (**)[3], Size *) = NULL;

	if (cases_of == NULL)
		cases_of = (bool (*) (Oid, const char *, int, uint32 (**)[3], Size *))
			load_external_function("$libdir/tessera_kernels", "tess_regexp_test_cases", true, NULL);
	return cases_of(collation, pattern, strlen(pattern), rows, nrows);
}

/*
 * The characters of the worlds of case of pg-regex's corpus, a, A, é, É, s,
 * S, ſ, k, the Kelvin sign, ǅ, ǆ, Ǆ, σ, ς and Σ, and the four of i, i, I, ı
 * and İ: twelve beyond ASCII.
 */
static const char regexp_case_world[] = "aA\xc3\xa9\xc3\x89sS\xc5\xbfk\xe2\x84\xaa"
"\xc7\x85\xc7\x86\xc7\x84\xcf\x83\xcf\x82\xce\xa3iI\xc4\xb1\xc4\xb0";
#define REGEXP_CASE_WORLD_BEYOND_ASCII 12

static int
regexp_wchar_cmp(const void *a, const void *b)
{
	return pg_cmp_u32(*(const pg_wchar *) a, *(const pg_wchar *) b);
}

/* A character as a text value. */
static Datum
regexp_char(pg_wchar c)
{
	unsigned char bytes[8];

	unicode_to_utf8(c, bytes);
	return PointerGetDatum(cstring_to_text_with_len((char *) bytes, pg_utf_mblen(bytes)));
}

/*
 * The table of cases kernels/regexp.c builds under collation for the
 * characters of the worlds of case, against the core's own folding: for
 * each character c of the table but U+0000, which no text holds, the quoted
 * probe regexp_like(d COLLATE collation, c, 'iq') matches a character d
 * exactly where d is c's lower or upper case of the table, d among the
 * characters of the world, the 127 of ASCII and the cases of the table.
 * The table holds the world and the 128 of ASCII, ascending. Of a
 * collation whose cases Tessera does not give the crate, on PostgreSQL 18
 * under ICU, no table, and nothing to compare.
 */
static void
regexp_case_table(Oid collation, const char *name, bool given)
{
	uint32		(*rows)[3];
	Size		nrows;
	pg_wchar   *candidates;
	int			ncandidates = 0;
	Datum		flags = CStringGetTextDatum("iq");
	Size		world = 0;

	if (regexp_cases(collation, regexp_case_world, &rows, &nrows) != given)
		elog(ERROR, "regexp test: under %s the table of cases %s", name,
			 given ? "is not built" : "is built");
	if (!given)
		return;
	/* The table's characters and cases, ASCII among them, but U+0000, with no repeat. */
	candidates = palloc(3 * nrows * sizeof(pg_wchar));
	for (Size i = 0; i < nrows; i++)
	{
		if (i > 0 && rows[i][0] <= rows[i - 1][0])
			elog(ERROR, "regexp test: under %s the table of cases does not ascend", name);
		for (int k = 0; k < 3; k++)
			if (rows[i][k] != 0)
				candidates[ncandidates++] = rows[i][k];
		world += rows[i][0] >= 128;
	}
	if (nrows < 128 || rows[127][0] != 127 || world != REGEXP_CASE_WORLD_BEYOND_ASCII)
		elog(ERROR, "regexp test: under %s the table of cases has %zu rows", name, nrows);
	qsort(candidates, ncandidates, sizeof(pg_wchar), regexp_wchar_cmp);
	ncandidates = qunique(candidates, ncandidates, sizeof(pg_wchar), regexp_wchar_cmp);
	for (Size i = 1; i < nrows; i++)
	{
		Datum		pattern = regexp_char(rows[i][0]);

		for (int k = 0; k < ncandidates; k++)
		{
			pg_wchar	d = candidates[k];
			bool		core = DatumGetBool(DirectFunctionCall3Coll(regexp_like, collation,
																	regexp_char(d), pattern,
																	flags));

			if (core != (d == rows[i][1] || d == rows[i][2]))
				elog(ERROR, "regexp test: under %s U+%04X of the table has the cases U+%04X and "
					 "U+%04X, and the core %s U+%04X", name, rows[i][0], rows[i][1], rows[i][2],
					 core ? "matches" : "does not match", d);
		}
	}
	pfree(candidates);
	pfree(rows);
}

/*
 * A collation of the test by its name, InvalidOid where it is missing. In
 * CI (GITHUB_ACTIONS), whose jobs make every locale of the test, a missing
 * collation, or one whose locale is not locale where locale is given, fails
 * the test rather than leave a branch of the mapping untested.
 */
static Oid
regexp_case_collation(const char *name, const char *locale)
{
	Oid			oid = get_collation_oid(list_make1(makeString(pstrdup(name))), true);
	bool		ci = getenv("GITHUB_ACTIONS") != NULL;

	if (!OidIsValid(oid))
	{
		if (ci)
			elog(ERROR, "regexp test: the collation %s is missing", name);
		return oid;
	}
	if (locale != NULL && ci)
	{
		HeapTuple	tuple = SearchSysCache1(COLLOID, ObjectIdGetDatum(oid));
		char	   *collate;

		if (!HeapTupleIsValid(tuple))
			elog(ERROR, "cache lookup failed for collation %u", oid);
		collate = TextDatumGetCString(SysCacheGetAttrNotNull(COLLOID, tuple,
															 Anum_pg_collation_collcollate));
		ReleaseSysCache(tuple);
		if (strcmp(collate, locale) != 0)
			elog(ERROR, "regexp test: the collation %s is of %s, not %s", name, collate, locale);
	}
	return oid;
}

/*
 * One call of a step over the column of the test, as Datum values or,
 * bytes, in the bytes form, under collation, its
 * scalars after the column, nargs arguments in all, with the subscript n
 * where subscript is given, against the call's core function at every
 * row, under the same collation, with every argument but the subscript:
 * the rows a filter keeps, and of a value the bytes of each row's text or
 * array, or of its element n, as array_get_element takes it. The rows the
 * crate computed, from the cache's counts.
 */
static int64
regexp_case_call(const TessFunction *function, const RegexpColumn *c, bool bytes, Oid collation,
				 const Datum *scalars, int nargs, const int *subscript)
{
	bool		filter = function->kind == TESS_FUNCTION_PREDICATE;
	int			own = subscript != NULL ? nargs - 1 : nargs;
	TessFunctionArg args[6];
	const TessBytesColumn *bytes_args[6] = {&c->bytes};
	Datum		values[REGEXP_ROWS];
	uint64		selection[REGEXP_WORDS] = {0};
	uint64		present[REGEXP_WORDS] = {0};
	TessRowMask rows = {REGEXP_ROWS, selection};
	TessRowMask non_nulls = {REGEXP_ROWS, present};
	TessFunctionCall call = TESS_STRUCT_INITIALIZER(TessFunctionCall);
	TessStatus	status = TESS_STRUCT_INITIALIZER(TessStatus);
	int64		before[REGEXP_COUNTS];
	int64		after[REGEXP_COUNTS];
	FmgrInfo	core;

	Assert(nargs <= lengthof(args));
	for (int row = 0; row < REGEXP_ROWS; row++)
		if (row % 7 != 3)
			selection[row / 64] |= UINT64CONST(1) << (row % 64);
	for (int arg = 0; arg < nargs; arg++)
	{
		args[arg] = (TessFunctionArg) TESS_STRUCT_INITIALIZER(TessFunctionArg);
		args[arg].scalar = arg == own ? Int32GetDatum(*subscript) : scalars[arg];
	}
	args[0].column = bytes ? NULL : &c->column;
	call.function = function;
	call.nargs = nargs;
	call.args = args;
	call.inputcollid = collation;
	call.rows = &rows;
	call.values = filter ? NULL : values;
	call.non_nulls = filter ? NULL : &non_nulls;
	call.context = CurrentMemoryContext;
	call.status = &status;
	if (bytes)
		call.bytes = bytes_args;
	regexp_counts(before);
	if (function->evaluate(&call) != TESS_OK)
		elog(ERROR, "regexp test: function %u of %s failed: %s", function->funcid,
			 TextDatumGetCString(scalars[1]), status.message);
	regexp_counts(after);
	fmgr_info(function->funcid, &core);
	for (int row = 0; row < REGEXP_ROWS; row++)
	{
		bool		taken = row % 7 != 3 && !c->isnull[row];
		bool		core_null = true;
		Datum		result = (Datum) 0;
		bool		set;
		LOCAL_FCINFO(fcinfo, 6);

		if (taken)
		{
			InitFunctionCallInfoData(*fcinfo, &core, own, collation, NULL, NULL);
			fcinfo->args[0].value = c->values[row];
			fcinfo->args[0].isnull = false;
			for (int arg = 1; arg < own; arg++)
			{
				fcinfo->args[arg].value = scalars[arg];
				fcinfo->args[arg].isnull = false;
			}
			result = FunctionCallInvoke(fcinfo);
			core_null = fcinfo->isnull;
		}
		if (filter)
		{
			set = (selection[row / 64] >> (row % 64) & 1) != 0;
			if (set != (!core_null && DatumGetBool(result)))
				elog(ERROR, "regexp test: function %u of %s, row %d %s, against the core's function",
					 function->funcid, TextDatumGetCString(scalars[1]), row, set ? "kept" : "left");
			continue;
		}
		if (subscript != NULL && !core_null)
		{
			int			element = *subscript;

			result = array_get_element(result, 1, &element, -1, -1, false, TYPALIGN_INT,
									   &core_null);
		}
		set = (present[row / 64] >> (row % 64) & 1) != 0;
		if (set == core_null ||
			(set && (VARSIZE_ANY_EXHDR(DatumGetPointer(values[row])) !=
					 VARSIZE_ANY_EXHDR(DatumGetPointer(result)) ||
					 memcmp(VARDATA_ANY(DatumGetPointer(values[row])),
							VARDATA_ANY(DatumGetPointer(result)),
							VARSIZE_ANY_EXHDR(DatumGetPointer(result))) != 0)))
			elog(ERROR, "regexp test: function %u of %s, row %d differs from the core's function",
				 function->funcid, TextDatumGetCString(scalars[1]), row);
	}
	return after[REGEXP_CRATE_ROWS] - before[REGEXP_CRATE_ROWS];
}

/*
 * The scenario "The rows the crate computes under a collation" of
 * regexp-functions, the case in the contract's rule "The crate computes a
 * taken pattern", and the table of cases. Over the column of the test whose
 * rows 8, 18, ... hold strings of both cases and the letters whose cases
 * differ by collation, under "C", pg_c_utf8, "und-x-icu" and kernels_lc,
 * the collation of libc for a language that the suite makes, and with the
 * setting at 1: the step of each function without regard to case, ~* and
 * !~* of text and of char(n), regexp_like and regexp_match with i, the
 * latter's subscript, and regexp_replace with i and gi, with a pattern of
 * ASCII alone and one with é and ſ, is called once over the Datum values,
 * whose rows the core computes first, then in the bytes form and as Datum
 * values, every row against the core's function under the collation: the
 * crate computes every row of both patterns, but on PostgreSQL 18 under
 * ICU, whose entries are left to the core. Then the table of cases under
 * each of them and kernels_tr, a Turkish collation of libc the suite makes
 * where the machine has it (regexp_case_table). A collation missing is left
 * out, but in CI (regexp_case_collation).
 */
Datum
tessera_test_kernels_module_regexp_case(PG_FUNCTION_ARGS)
{
	/* With é, É, ſ, ǅ, σ, ς, Σ, İ, ı and the Kelvin sign. */
	static const char *const words[] = {"HTTPS://WWW.SITE7.RU/\xc3\x89", "\xc5\xbfite-\xc3\xa9" "2",
		"Site-\xc3\x89\xc5\xbfS", "\xc7\x85 \xcf\x83\xcf\x82 \xce\xa3",
	"\xc4\xb0\xc4\xb1 iI \xe2\x84\xaa"};
	static const struct
	{
		const char *name;
		const char *locale;
		bool		icu;
	}			collations[] = {
		{"C", NULL, false},
		{"pg_c_utf8", NULL, false},
		{"und-x-icu", NULL, true},
		{"kernels_lc", "en_US.UTF-8", false},
	};
	static const char *const patterns[][3] = {
		/* A filter's and a match's pattern, and a replacement's with its replacement. */
		{"^HTTPS?://(WWW\\.)?SITE[0-9]", "^(HTTPS?)://(?:WWW\\.)?([A-Z]+)", "(SITE)([0-9]+)"},
		/* ſ[A-Z]+|É[0-9], ([ſé])([A-Z]*) and [ſé]. */
		{"\xc5\xbf[A-Z]+|\xc3\x89[0-9]", "([\xc5\xbf\xc3\xa9])([A-Z]*)", "[\xc5\xbf\xc3\xa9]"},
	};
	static const Oid filters[] = {F_TEXTICREGEXEQ, F_TEXTICREGEXNE, F_BPCHARICREGEXEQ,
	F_BPCHARICREGEXNE};
	const TessFunction *like = regexp_filter_function(F_REGEXP_LIKE_TEXT_TEXT_TEXT);
	const TessFunction *match = regexp_match_function(F_REGEXP_MATCH_TEXT_TEXT_TEXT);
	const TessFunction *replace = registry()->find(F_REGEXP_REPLACE_TEXT_TEXT_TEXT_TEXT);
	Datum		i = CStringGetTextDatum("i");
	int			two = 2;
	RegexpColumn c;
	Oid			turkish;

	init_regexp_column(&c);
	for (int row = 8, k = 0; row < REGEXP_ROWS; row += 10, k++)
	{
		text	   *value = cstring_to_text(words[k % lengthof(words)]);

		c.values[row] = PointerGetDatum(value);
		c.data[row] = VARDATA(value);
		c.lengths[row] = VARSIZE(value) - VARHDRSZ;
	}
	for (int k = 0; k < lengthof(collations); k++)
	{
		Oid			collation = regexp_case_collation(collations[k].name, collations[k].locale);
		bool		given = !(collations[k].icu && PG_VERSION_NUM < 190000);

		if (!OidIsValid(collation))
			continue;
		for (int p = 0; p < lengthof(patterns); p++)
		{
			Datum		filter[3] = {0, CStringGetTextDatum(patterns[p][0]), i};
			Datum		matched[3] = {0, CStringGetTextDatum(patterns[p][1]), i};
			Datum		replaced[4] = {0, CStringGetTextDatum(patterns[p][2]),
			CStringGetTextDatum("<\\&>"), CStringGetTextDatum(p == 0 ? "i" : "gi")};
			int64		rows = 0;
			int			calls = 0;

			/* The core's first rows of each entry, then the crate's. */
			regexp_case_call(like, &c, false, collation, filter, 3, NULL);
			regexp_case_call(match, &c, false, collation, matched, 3, NULL);
			regexp_case_call(replace, &c, false, collation, replaced, 4, NULL);
			for (int bytes = 0; bytes < 2; bytes++)
			{
				for (int f = 0; f < lengthof(filters); f++)
					rows += regexp_case_call(regexp_filter_function(filters[f]), &c, bytes,
											 collation, filter, 2, NULL);
				rows += regexp_case_call(like, &c, bytes, collation, filter, 3, NULL);
				rows += regexp_case_call(match, &c, bytes, collation, matched, 3, NULL);
				rows += regexp_case_call(match, &c, bytes, collation, matched, 4, &two);
				rows += regexp_case_call(replace, &c, bytes, collation, replaced, 4, NULL);
				calls += lengthof(filters) + 4;
			}
			if (rows != (given ? calls * REGEXP_COMPUTED : 0))
				elog(ERROR, "regexp test: under %s, %s: %lld rows by the crate of %d calls",
					 collations[k].name, patterns[p][0], (long long) rows, calls);
		}
		regexp_case_table(collation, collations[k].name, given);
	}
	turkish = regexp_case_collation("kernels_tr", "tr_TR.UTF-8");
	if (OidIsValid(turkish))
		regexp_case_table(turkish, "kernels_tr", true);
	PG_RETURN_BOOL(true);
}

/*
 * The scenario "A Turkish default and a Turkish collation", in a database
 * whose locale is libc's tr_TR.UTF-8: the table of cases under its default
 * collation and under kernels_tr, a Turkish collation of libc, against the
 * core's folding (regexp_case_table). With glibc's data, i pairs with I
 * under the default collation, which keeps the rules of C up to 127, and
 * with İ under kernels_tr.
 */
Datum
tessera_test_kernels_module_regexp_turkish(PG_FUNCTION_ARGS)
{
	Oid			turkish = regexp_case_collation("kernels_tr", "tr_TR.UTF-8");

	regexp_case_table(DEFAULT_COLLATION_OID, "the default collation", true);
	if (!OidIsValid(turkish))
		elog(ERROR, "regexp test: no collation kernels_tr in the Turkish database");
	regexp_case_table(turkish, "kernels_tr", true);
#ifdef __GLIBC__
	{
		uint32		(*rows)[3];
		Size		nrows;

		regexp_cases(DEFAULT_COLLATION_OID, "i", &rows, &nrows);
		if (rows['i'][2] != 'I')
			elog(ERROR, "regexp test: i upper-cases to U+%04X under the Turkish default",
				 rows['i'][2]);
		regexp_cases(turkish, "i", &rows, &nrows);
		if (rows['i'][2] != 0x130)
			elog(ERROR, "regexp test: i upper-cases to U+%04X under kernels_tr", rows['i'][2]);
	}
#endif
	PG_RETURN_BOOL(true);
}

/*
 * The table of classes kernels/regexp.c builds for the classes named under
 * a collation (regex_classes), the bits 1 << c of the classes c, each of at
 * most `ranges` ranges, from the library of tessera_kernels, which gives it
 * to this module alone: false where Tessera does not give the crate the
 * collation's classes.
 */
static bool
regexp_classes(Oid collation, uint32 named, Size ranges, uint32 (**rows)[3], Size *nrows,
			   uint32 *given)
{
	static bool (*classes_of) (Oid, uint32, Size, uint32 (**)[3], Size *, uint32 *) = NULL;

	if (classes_of == NULL)
		classes_of = (bool (*) (Oid, uint32, Size, uint32 (**)[3], Size *, uint32 *))
			load_external_function("$libdir/tessera_kernels", "tess_regexp_test_classes", true,
								   NULL);
	return classes_of(collation, named, ranges, rows, nrows, given);
}

/*
 * The nine classes whose characters depend on the collation, by the codes
 * of tessera/text.h, TESS_REGEX_CLASS_ALNUM to TESS_REGEX_CLASS_UPPER.
 */
static const char *const regexp_class_names[] = {"alnum", "alpha", "digit", "graph", "lower",
"print", "punct", "space", "upper"};

#define REGEXP_CLASSES_ALL (((uint32) 1 << lengthof(regexp_class_names)) - 1)

/* The most ranges of a class the step gives the crate. */
#define REGEXP_CLASS_RANGES 4096

/* A text of every Unicode scalar value but U+0000, in order: some 4.4 MB. */
static Datum
regexp_every_character(void)
{
	StringInfoData every;

	initStringInfo(&every);
	appendStringInfoSpaces(&every, VARHDRSZ);
	for (pg_wchar c = 1; c <= 0x10FFFF; c++)
	{
		unsigned char bytes[4];

		if (c >= 0xD800 && c <= 0xDFFF)
			continue;
		unicode_to_utf8(c, bytes);
		appendBinaryStringInfo(&every, (char *) bytes, unicode_utf8len(c));
	}
	SET_VARSIZE(every.data, every.len);
	return PointerGetDatum(every.data);
}

/*
 * The scenario "Each class holds the core's characters": the table of the
 * nine classes kernels/regexp.c builds under collation against the core's
 * whole class of each, the characters that the core's regexp_replace,
 * called directly under the collation, keeps of every, a text of every
 * scalar value but U+0000, by [^[:name:]]+ replaced by nothing with g, as
 * ranges: the table holds each range of the core's class and no other, and
 * a class it does not give has more than REGEXP_CLASS_RANGES ranges. Of a
 * collation whose classes Tessera does not give the crate, on PostgreSQL
 * 18 under ICU, no table.
 */
static void
regexp_class_sets(Oid collation, const char *name, bool given, Datum every)
{
	uint32		(*rows)[3];
	Size		nrows;
	uint32		classes;
	Size		at = 0;

	if (regexp_classes(collation, REGEXP_CLASSES_ALL, REGEXP_CLASS_RANGES, &rows, &nrows,
					   &classes) != given)
		elog(ERROR, "regexp test: under %s the table of classes %s", name,
			 given ? "is not built" : "is built");
	if (!given)
		return;
	for (int class = 0; class < lengthof(regexp_class_names); class++)
	{
		bool		in_table = (classes >> class & 1) != 0;
		text	   *kept = DatumGetTextPP(DirectFunctionCall4Coll(textregexreplace, collation, every,
																  CStringGetTextDatum(psprintf("[^[:%s:]]+", regexp_class_names[class])),
																  CStringGetTextDatum(""),
																  CStringGetTextDatum("g")));
		const unsigned char *p = (const unsigned char *) VARDATA_ANY(kept);
		const unsigned char *end = p + VARSIZE_ANY_EXHDR(kept);
		Size		ranges = 0;

		while (p < end)
		{
			pg_wchar	first = utf8_to_unicode(p);
			pg_wchar	last = first;

			for (p += pg_utf_mblen(p); p < end && utf8_to_unicode(p) == last + 1;
				 p += pg_utf_mblen(p))
				last++;
			ranges++;
			if (!in_table)
				continue;
			if (at == nrows || rows[at][0] != (uint32) class || rows[at][1] != first ||
				rows[at][2] != last)
				elog(ERROR, "regexp test: under %s the core's class %s holds U+%04X to U+%04X, "
					 "and the table has %s", name, regexp_class_names[class], first, last,
					 at == nrows ? "no row more" :
					 psprintf("the class %u from U+%04X to U+%04X", rows[at][0], rows[at][1],
							  rows[at][2]));
			at++;
		}
		if (in_table && at < nrows && rows[at][0] == (uint32) class)
			elog(ERROR, "regexp test: under %s the table's class %s holds U+%04X to U+%04X, past "
				 "the core's", name, regexp_class_names[class], rows[at][1], rows[at][2]);
		if (!in_table && ranges <= REGEXP_CLASS_RANGES)
			elog(ERROR, "regexp test: under %s the class %s of %zu ranges is not given", name,
				 regexp_class_names[class], ranges);
		pfree(kept);
	}
	if (at != nrows)
		elog(ERROR, "regexp test: under %s the table of classes has %zu rows past the classes",
			 name, nrows - at);
	pfree(rows);
}

/*
 * A class past the most ranges the builder gives, under "C": its classes
 * built with a limit of two ranges a class are those built with the step's
 * limit, REGEXP_CLASS_RANGES, but for each class of more than two, alnum
 * and punct, which is not given and has none of its rows; alpha, of two
 * ranges, is given, and the classes after alnum are kept.
 */
static void
regexp_class_limit(void)
{
	uint32		(*rows)[3];
	uint32		(*limited)[3];
	Size		nrows;
	Size		nlimited;
	uint32		given;
	uint32		limited_given;
	uint32		expected = 0;
	Size		at = 0;
	Size		first = 0;

	regexp_classes(C_COLLATION_OID, REGEXP_CLASSES_ALL, REGEXP_CLASS_RANGES, &rows, &nrows, &given);
	regexp_classes(C_COLLATION_OID, REGEXP_CLASSES_ALL, 2, &limited, &nlimited, &limited_given);
	if (given != REGEXP_CLASSES_ALL)
		elog(ERROR, "regexp test: under \"C\" the classes given %#x", given);
	for (Size i = 1; i <= nrows; i++)
	{
		if (i < nrows && rows[i][0] == rows[first][0])
			continue;
		/* The rows first to i - 1 are a class's. */
		if (i - first <= 2)
		{
			expected |= (uint32) 1 << rows[first][0];
			for (Size k = first; k < i; k++, at++)
				if (at == nlimited || memcmp(limited[at], rows[k], sizeof(rows[k])) != 0)
					elog(ERROR, "regexp test: with a limit of two ranges, the class %u lacks its "
						 "range from U+%04X to U+%04X", rows[k][0], rows[k][1], rows[k][2]);
		}
		first = i;
	}
	if (limited_given != expected || at != nlimited ||
		(expected & (uint32) 1 << TESS_REGEX_CLASS_ALPHA) == 0 ||
		(expected & (uint32) 1 << TESS_REGEX_CLASS_ALNUM) != 0)
		elog(ERROR, "regexp test: with a limit of two ranges, the classes given %#x, not %#x, in %zu "
			 "rows, not %zu", limited_given, expected, nlimited, at);
	pfree(rows);
	pfree(limited);
}

#ifdef USE_INJECTION_POINTS
/*
 * The turns of the loop "regexp class" in this backend since the watch
 * was set, and the turn at which its callback marks a cancel pending, 0
 * for none.
 */
static int32 class_turns = 0;
static int32 class_cancel_at = 0;

PGDLLEXPORT void tessera_test_kernels_module_class_turn(const char *name,
														const void *private_data, void *arg);

/*
 * The callback of "tessera-loop", given the loop's name, in the backend
 * whose pid is its private data: it counts the turns of the loop "regexp
 * class" and, at the turn class_cancel_at, does what the SIGINT handler
 * does, so that the loop's next turn raises the cancel.
 */
void
tessera_test_kernels_module_class_turn(const char *name, const void *private_data, void *arg)
{
	if (*(const int *) private_data != MyProcPid || strcmp(arg, "regexp class") != 0)
		return;
	if (++class_turns == class_cancel_at)
	{
		QueryCancelPending = true;
		InterruptPending = true;
	}
}

/*
 * The turns of the loop "regexp class" in the probe of one class under a
 * collation that is not of the C character type: a turn before each block
 * of 65 536 characters up to U+10FFFF.
 */
#define REGEXP_CLASS_TURNS ((0x10FFFF >> 16) + 1)

/*
 * Two calls of the filter of pattern under collation, the first making its
 * entry, whose rows the core computes, the second compiling it: the crate
 * takes it, or with taken false refuses it, after `turns` turns of the loop
 * "regexp class", 0 where the first try settles it with no probe. Taken,
 * the crate computes `computed` rows, or with exact false at least those,
 * and gives up the others of REGEXP_COMPUTED, which the count of strings
 * given up counts; refused, the core computes every row and none is given
 * up. The counts' moves into moved.
 */
static void
regexp_class_compiled(const TessFunction *filter, const RegexpColumn *c, Oid collation,
					  const char *pattern, bool taken, int32 turns, int64 computed, bool exact,
					  int64 *moved)
{
	Datum		scalars[2] = {0, CStringGetTextDatum(pattern)};
	int64		before[REGEXP_COUNTS];
	int64		after[REGEXP_COUNTS];
	int64		rows;

	regexp_counts(before);
	class_turns = 0;
	regexp_case_call(filter, c, false, collation, scalars, 2, NULL);
	rows = regexp_case_call(filter, c, false, collation, scalars, 2, NULL);
	regexp_counts(after);
	for (int k = 0; k < REGEXP_COUNTS; k++)
		moved[k] = after[k] - before[k];
	if (moved[REGEXP_COMPILED] != (taken ? 1 : 0) || moved[REGEXP_REFUSED] != (taken ? 0 : 1) ||
		(taken ? rows < computed || (exact && rows != computed) : rows != 0) ||
		class_turns != turns)
		elog(ERROR, "regexp test: %s compiled %lld, refused %lld, %lld rows by the crate, %d turns "
			 "of a probe, not %d", pattern, (long long) moved[REGEXP_COMPILED],
			 (long long) moved[REGEXP_REFUSED], (long long) rows, class_turns, turns);
	if (moved[REGEXP_GIVEN_UP] != (taken ? REGEXP_COMPUTED - rows : 0))
		elog(ERROR, "regexp test: %s gave up %lld strings, and the crate computed %lld rows of %d",
			 pattern, (long long) moved[REGEXP_GIVEN_UP], (long long) rows, REGEXP_COMPUTED);
}

/*
 * The call of the filter of pattern under collation that would compile its
 * new entry, made by a call before it, cancelled at the turn `at` of its
 * probe, the last turn too: the core's error, 57014, the entry and the
 * counts as they were. Then the same call compiles it, its rows the
 * crate's, in a context of its own that keeps the bytes of blocks a later
 * call keeps, which compiles nothing, so the table of classes was freed.
 * The counts' moves over the calls into moved.
 */
static void
regexp_class_cancel(const TessFunction *filter, const RegexpColumn *c, Oid collation,
					const char *pattern, int32 at, int64 *moved)
{
	Datum		scalars[2] = {0, CStringGetTextDatum(pattern)};
	int64		before[REGEXP_COUNTS];
	int64		first[REGEXP_COUNTS];
	int64		after[REGEXP_COUNTS];
	Size		allocated[2];
	MemoryContext old = CurrentMemoryContext;
	ErrorData  *error = NULL;

	regexp_counts(before);
	regexp_case_call(filter, c, false, collation, scalars, 2, NULL);
	regexp_counts(first);
	class_turns = 0;
	class_cancel_at = at;
	PG_TRY();
	{
		regexp_case_call(filter, c, false, collation, scalars, 2, NULL);
	}
	PG_CATCH();
	{
		MemoryContextSwitchTo(old);
		error = CopyErrorData();
		FlushErrorState();
	}
	PG_END_TRY();
	class_cancel_at = 0;
	regexp_counts(after);
	if (error == NULL || error->sqlerrcode != ERRCODE_QUERY_CANCELED || class_turns != at)
		elog(ERROR, "regexp test: the probe of %s not cancelled after its turn %d: %s, %d turns",
			 pattern, at, error == NULL ? "no error" : error->message, class_turns);
	if (memcmp(after, first, sizeof(after)) != 0)
		elog(ERROR, "regexp test: the counts moved at a cancel at the turn %d of the probe of %s, "
			 "%lld compiled, %lld refused", at, pattern,
			 (long long) (after[REGEXP_COMPILED] - first[REGEXP_COMPILED]),
			 (long long) (after[REGEXP_REFUSED] - first[REGEXP_REFUSED]));
	for (int k = 0; k < 2; k++)
	{
		MemoryContext context = AllocSetContextCreate(old, "regexp test call",
													  ALLOCSET_DEFAULT_SIZES);
		int64		rows;

		MemoryContextSwitchTo(context);
		rows = regexp_case_call(filter, c, false, collation, scalars, 2, NULL);
		allocated[k] = MemoryContextMemAllocated(context, true);
		MemoryContextSwitchTo(old);
		MemoryContextDelete(context);
		if (rows != REGEXP_COMPUTED)
			elog(ERROR, "regexp test: after a cancel, %s: %lld rows by the crate", pattern,
				 (long long) rows);
	}
	if (allocated[0] != allocated[1])
		elog(ERROR, "regexp test: the call that compiled %s keeps %zu bytes of blocks, and the "
			 "next %zu", pattern, allocated[0], allocated[1]);
	regexp_counts(after);
	for (int k = 0; k < REGEXP_COUNTS; k++)
		moved[k] = after[k] - before[k];
}

/*
 * The tries of an entry, with the setting at 1, the turns of the loop
 * "regexp class" watched by the callback of "tessera-loop" loaded from
 * module, this module's file without its suffix. Under pg_c_utf8:
 * [:alpha:]x, which names no class outside a bracket expression, is
 * compiled at the first try with no probe; [0-9]\d*, which names one
 * class, after a probe of REGEXP_CLASS_TURNS turns, and \d+\s, which names
 * two, after twice as many; a back reference, which the crate refuses
 * whatever the classes, before \\\d, an escape after an odd run of
 * backslashes, after the probe of digit, and before \\d, after an even
 * run, with no probe. A bound alone, \y, names alnum over ASCII alone
 * under pg_c_utf8, one turn, and the crate computes the rows of ASCII
 * alone, giving up the others, as it searches no literal before its walk;
 * under "C" alnum whole, one turn, and the crate computes every row; and
 * \y\d+ under pg_c_utf8 probes digit and alnum over ASCII alone, one turn
 * more, the crate computing the rows of ASCII alone at least and giving
 * up the others, as which rows past ASCII it answers before a walk it
 * does not promise. Then [0-9]\d*, its entry pushed out, is cancelled at
 * the first turn of its probe and compiled at the next call, the counts of
 * entries, memory, compiled and refused patterns those of its first
 * compiling; [1-9]\d* is cancelled at the last turn, and so is [0-9]\d*
 * under "C", whose probe has one turn, each compiled at the next call
 * (regexp_class_cancel).
 */
static void
regexp_class_tries(const char *module, const RegexpColumn *c)
{
	static const RegexpCount kept[] = {REGEXP_ENTRIES, REGEXP_MEMORY, REGEXP_COMPILED,
	REGEXP_REFUSED};
	const TessFunction *filter = regexp_filter_function(F_TEXTREGEXEQ);
	Oid			utf8 = regexp_case_collation("pg_c_utf8", NULL);
	int64		ascii = REGEXP_COMPUTED - regexp_past_ascii(c);
	int			pid = MyProcPid;
	int64		one[REGEXP_COUNTS];
	int64		moved[REGEXP_COUNTS];

	if (!OidIsValid(utf8))
		elog(ERROR, "regexp test: no collation pg_c_utf8");
	InjectionPointDetach("tessera-loop");
	InjectionPointAttach("tessera-loop", module_from_pkglib(module),
						 "tessera_test_kernels_module_class_turn", &pid, sizeof(pid));
	regexp_class_compiled(filter, c, utf8, "[:alpha:]x", true, 0, REGEXP_COMPUTED, true, moved);
	regexp_class_compiled(filter, c, utf8, "[0-9]\\d*", true, REGEXP_CLASS_TURNS, REGEXP_COMPUTED,
						  true, one);
	regexp_class_compiled(filter, c, utf8, "\\d+\\s", true, 2 * REGEXP_CLASS_TURNS,
						  REGEXP_COMPUTED, true, moved);
	regexp_class_compiled(filter, c, utf8, "([a-z])\\1\\\\\\d", false, REGEXP_CLASS_TURNS,
						  REGEXP_COMPUTED, true, moved);
	regexp_class_compiled(filter, c, utf8, "([a-z])\\1\\\\d", false, 0, REGEXP_COMPUTED, true,
						  moved);
	regexp_class_compiled(filter, c, utf8, "\\y", true, 1, ascii, true, moved);
	regexp_class_compiled(filter, c, C_COLLATION_OID, "\\y", true, 1, REGEXP_COMPUTED, true, moved);
	regexp_class_compiled(filter, c, utf8, "\\y\\d+", true, REGEXP_CLASS_TURNS + 1, ascii, false,
						  moved);
	/* [0-9]\d*'s entry pushed out by another's at a bound of a byte. */
	regexp_bound(1);
	regexp_call(filter, c, false, "regexp classes: pushed out", NULL);
	regexp_bound(0);
	regexp_class_cancel(filter, c, utf8, "[0-9]\\d*", 1, moved);
	for (int k = 0; k < lengthof(kept); k++)
		if (moved[kept[k]] != one[kept[k]])
			elog(ERROR, "regexp test: after a cancel and a compiling, the count %d moved by %lld, "
				 "and by %lld in one compiling", kept[k], (long long) moved[kept[k]],
				 (long long) one[kept[k]]);
	regexp_class_cancel(filter, c, utf8, "[1-9]\\d*", REGEXP_CLASS_TURNS, moved);
	if (moved[REGEXP_COMPILED] != 1 || moved[REGEXP_REFUSED] != 0 || moved[REGEXP_ENTRIES] != 1)
		elog(ERROR, "regexp test: a cancel at the probe's last turn, then %lld compiled",
			 (long long) moved[REGEXP_COMPILED]);
	regexp_class_cancel(filter, c, C_COLLATION_OID, "[0-9]\\d*", 1, moved);
	if (moved[REGEXP_COMPILED] != 1 || moved[REGEXP_REFUSED] != 0 || moved[REGEXP_ENTRIES] != 1)
		elog(ERROR, "regexp test: a cancel at the only turn under \"C\", then %lld compiled",
			 (long long) moved[REGEXP_COMPILED]);
	InjectionPointDetach("tessera-loop");
}
#endif

/*
 * The scenarios "The rows the crate computes with classes" and "Each class
 * holds the core's characters" of regexp-functions, and the classes in the
 * contract's rule "The crate computes a taken pattern". Over the column of
 * the test whose rows 8, 18, ... hold words between runs of white space,
 * digits, signs and the characters that the classes and the providers
 * tell apart, past U+07FF and of four bytes among them, and with the
 * setting at 1: under "C" and pg_c_utf8 the step of each filter, of
 * regexp_match, its subscript and substring, and of regexp_replace, and
 * under pg_unicode_fast, "und-x-icu" and kernels_lc, the collation of libc
 * for a language that the suite makes, the step of each filter, with \d+,
 * \s+, ^[^[:alpha:]]*([[:upper:]][[:lower:]]+) and \w+, is called once
 * over the Datum values, whose rows the core computes first, then in the
 * bytes form and as Datum values, every row against the core's function
 * under the collation: the crate computes every row of the four, but on
 * PostgreSQL 18 under ICU, where Tessera gives no class and the core
 * computes them; under kernels_lc, whose classes differ between C
 * libraries, the crate's bounds decide. The matches and the replacements
 * are left out under the last three, whose classes they would probe again
 * for each use, as types.sql computes them. Then the table of the nine
 * classes under each collation against the core's whole class
 * (regexp_class_sets), and under "C" with a lower limit of ranges
 * (regexp_class_limit). First, in a build with injection points, the
 * tries of an entry and cancels of its probe (regexp_class_tries), the
 * callback loaded from module, this module's file without its suffix. A
 * collation missing is left out, but in CI (regexp_case_collation).
 */
Datum
tessera_test_kernels_module_regexp_classes(PG_FUNCTION_ARGS)
{
	/*
	 * Ǆa ǅb ǆc ª Ⅷ º; ٣ ² 𝟘 12_ab; a, U+00A0, b, U+3000, c, U+0085, d, a
	 * tab and e; Привет, Мир! 中文 €5; and Été — x.y-z_w between spaces.
	 */
	static const char *const words[] = {
		"\xc7\x84" "a \xc7\x85" "b \xc7\x86" "c \xc2\xaa \xe2\x85\xa7 \xc2\xba",
		"\xd9\xa3 \xc2\xb2 \xf0\x9d\x9f\x98 12_ab",
		"a\xc2\xa0" "b\xe3\x80\x80" "c\xc2\x85" "d\te",
		"\xd0\x9f\xd1\x80\xd0\xb8\xd0\xb2\xd0\xb5\xd1\x82, \xd0\x9c\xd0\xb8\xd1\x80! "
		"\xe4\xb8\xad\xe6\x96\x87 \xe2\x82\xac" "5",
		"  \xc3\x89t\xc3\xa9  \xe2\x80\x94 x.y-z_w  ",
	};
	static const struct
	{
		const char *name;
		const char *locale;
		bool		icu;
		bool		libc;
		/* The matches and the replacements too, beside the filters. */
		bool		every_use;
	}			collations[] = {
		{"C", NULL, false, false, true},
		{"pg_c_utf8", NULL, false, false, true},
		{"pg_unicode_fast", NULL, false, false, false},
		{"und-x-icu", NULL, true, false, false},
		{"kernels_lc", "en_US.UTF-8", false, true, false},
	};
	static const char *const patterns[] = {"\\d+", "\\s+",
	"^[^[:alpha:]]*([[:upper:]][[:lower:]]+)", "\\w+"};
	static const Oid filters[] = {F_TEXTREGEXEQ, F_TEXTREGEXNE, F_BPCHARREGEXEQ,
	F_BPCHARREGEXNE, F_REGEXP_LIKE_TEXT_TEXT};
	const TessFunction *match = regexp_match_function(F_REGEXP_MATCH_TEXT_TEXT);
	const TessFunction *substring = regexp_match_function(F_SUBSTRING_TEXT_TEXT);
	const TessFunction *replace = regexp_function();
	Datum		every = regexp_every_character();
	int			one = 1;
	RegexpColumn c;

	init_regexp_column(&c);
	for (int row = 8, k = 0; row < REGEXP_ROWS; row += 10, k++)
	{
		text	   *value = cstring_to_text(words[k % lengthof(words)]);

		c.values[row] = PointerGetDatum(value);
		c.data[row] = VARDATA(value);
		c.lengths[row] = VARSIZE(value) - VARHDRSZ;
	}
#ifdef USE_INJECTION_POINTS
	regexp_class_tries(text_to_cstring(PG_GETARG_TEXT_PP(0)), &c);
#endif
	regexp_class_limit();
	for (int k = 0; k < lengthof(collations); k++)
	{
		Oid			collation = regexp_case_collation(collations[k].name, collations[k].locale);
		bool		given = !(collations[k].icu && PG_VERSION_NUM < 190000);

		if (!OidIsValid(collation))
			continue;
		for (int p = 0; p < lengthof(patterns); p++)
		{
			Datum		scalars[3] = {0, CStringGetTextDatum(patterns[p]),
			CStringGetTextDatum("<\\&>")};
			int64		rows = 0;
			int			calls = 0;

			/* The core's first rows of each entry, then the crate's. */
			regexp_case_call(regexp_filter_function(F_TEXTREGEXEQ), &c, false, collation, scalars,
							 2, NULL);
			if (collations[k].every_use)
			{
				regexp_case_call(match, &c, false, collation, scalars, 2, NULL);
				regexp_case_call(replace, &c, false, collation, scalars, 3, NULL);
			}
			for (int bytes = 0; bytes < 2; bytes++)
			{
				for (int f = 0; f < lengthof(filters); f++)
					rows += regexp_case_call(regexp_filter_function(filters[f]), &c, bytes,
											 collation, scalars, 2, NULL);
				calls += lengthof(filters);
				if (!collations[k].every_use)
					continue;
				rows += regexp_case_call(match, &c, bytes, collation, scalars, 2, NULL);
				rows += regexp_case_call(match, &c, bytes, collation, scalars, 3, &one);
				rows += regexp_case_call(substring, &c, bytes, collation, scalars, 2, NULL);
				rows += regexp_case_call(replace, &c, bytes, collation, scalars, 3, NULL);
				calls += 4;
			}
			if (!collations[k].libc && rows != (given ? calls * REGEXP_COMPUTED : 0))
				elog(ERROR, "regexp test: under %s, %s: %lld rows by the crate of %d calls",
					 collations[k].name, patterns[p], (long long) rows, calls);
		}
		regexp_class_sets(collation, collations[k].name, given, every);
	}
	PG_RETURN_BOOL(true);
}

/*
 * tessera_test_kernels_module_regexp_class_ranges(collation, class): the
 * builder of kernels/regexp.c alone (regex_classes), as the measurement
 * plan counts it under pg_pmu: the ranges of the class named under the
 * collation, or of the nine for 'all', NULL where Tessera gives the crate
 * no class of the collation.
 */
Datum
tessera_test_kernels_module_regexp_class_ranges(PG_FUNCTION_ARGS)
{
	char	   *name = text_to_cstring(PG_GETARG_TEXT_PP(1));
	uint32		named = strcmp(name, "all") == 0 ? REGEXP_CLASSES_ALL : 0;
	uint32		(*rows)[3];
	Size		nrows;
	uint32		given;

	for (int class = 0; class < lengthof(regexp_class_names); class++)
		if (strcmp(name, regexp_class_names[class]) == 0)
			named = (uint32) 1 << class;
	if (named == 0)
		elog(ERROR, "no class \"%s\"", name);
	if (!regexp_classes(PG_GETARG_OID(0), named, REGEXP_CLASS_RANGES, &rows, &nrows, &given))
		PG_RETURN_NULL();
	pfree(rows);
	PG_RETURN_INT64(nrows);
}

/*
 * The scenario "The rows the crate computes with constraints" of
 * regexp-functions, its anchors and its bounds of a word under "C" and
 * pg_c_utf8, and a case of the rule "The crate computes a taken pattern"
 * of its contract.
 * Over the column of the test whose rows 8, 18, ... hold strings with white
 * space at both ends, at one and inside alone, tabs among it, paths, lists
 * of numbers, words beside _ and digits, and characters past ASCII, U+00A0
 * at both ends among them, which \s holds under pg_c_utf8 alone, under "C"
 * and pg_c_utf8, and with the setting at 1: the step of each filter, of
 * regexp_match, its subscript and substring, and of regexp_replace without
 * flags and with g, with ^\s+|\s+$, (^|/)[a-z]+, ([0-9]+)(,|$) and ^$, and
 * with \y\w+\y, \y[a-z]+\y and \yphoto\y, is called once over the Datum
 * values, whose rows the core computes first, then in the bytes form and
 * as Datum values, every row against the core's function under the
 * collation: the crate computes every row, and gives none up, but for the
 * bounds under pg_c_utf8, whose alnum, given whole for \w, goes
 * past ASCII, and is given over ASCII alone for \y[a-z]+\y and \yphoto\y:
 * the crate computes every row of ASCII alone, and computes each other as
 * no match or gives it up, which the core's function computes and the
 * counts of strings given up count; \y\w+\y gives up each, as its search
 * walks each. A collation missing is left out, but in CI
 * (regexp_case_collation).
 */
Datum
tessera_test_kernels_module_regexp_constraints(PG_FUNCTION_ARGS)
{
	/* Été and two spaces; U+00A0, nbsp and U+00A0; éphotoé and x. */
	static const char *const words[] = {"  a b  ", "\tx/y \t", "  lead", "trail  ", "in side",
		"/usr/bin/x", "12,34,", "5", "\xc3\x89t\xc3\xa9  ", "\xc2\xa0nbsp\xc2\xa0", "a photo.",
	"photos photo_1 2photo", "\xc3\xa9photo\xc3\xa9 x"};
	static const char *const collations[] = {"C", "pg_c_utf8"};

	/* The anchors, then the bounds of a word. */
	static const char *const patterns[] = {"^\\s+|\\s+$", "(^|/)[a-z]+", "([0-9]+)(,|$)", "^$",
	"\\y\\w+\\y", "\\y[a-z]+\\y", "\\yphoto\\y"};
	const int	anchors = 4;
	int			past_ascii;
	static const Oid filters[] = {F_TEXTREGEXEQ, F_TEXTREGEXNE, F_BPCHARREGEXEQ,
	F_BPCHARREGEXNE, F_REGEXP_LIKE_TEXT_TEXT};
	const TessFunction *match = regexp_match_function(F_REGEXP_MATCH_TEXT_TEXT);
	const TessFunction *substring = regexp_match_function(F_SUBSTRING_TEXT_TEXT);
	const TessFunction *replace = regexp_function();
	const TessFunction *every = registry()->find(F_REGEXP_REPLACE_TEXT_TEXT_TEXT_TEXT);
	int			one = 1;
	RegexpColumn c;

	init_regexp_column(&c);
	for (int row = 8, k = 0; row < REGEXP_ROWS; row += 10, k++)
	{
		text	   *value = cstring_to_text(words[k % lengthof(words)]);

		c.values[row] = PointerGetDatum(value);
		c.data[row] = VARDATA(value);
		c.lengths[row] = VARSIZE(value) - VARHDRSZ;
	}
	past_ascii = regexp_past_ascii(&c);
	for (int k = 0; k < lengthof(collations); k++)
	{
		Oid			collation = regexp_case_collation(collations[k], NULL);

		if (!OidIsValid(collation))
			continue;
		for (int p = 0; p < lengthof(patterns); p++)
		{
			/* The rows a bound under pg_c_utf8 may give up, \y\w+\y each. */
			int			past = k == 1 && p >= anchors ? past_ascii : 0;
			Datum		scalars[4] = {0, CStringGetTextDatum(patterns[p]),
			CStringGetTextDatum("<\\&>"), CStringGetTextDatum("g")};
			int64		before[REGEXP_COUNTS];
			int64		after[REGEXP_COUNTS];
			int64		rows = 0;
			int64		given_up;
			int			calls = 0;

			/* The core's first rows of each entry, then the crate's. */
			regexp_case_call(regexp_filter_function(F_TEXTREGEXEQ), &c, false, collation, scalars,
							 2, NULL);
			regexp_case_call(match, &c, false, collation, scalars, 2, NULL);
			regexp_case_call(replace, &c, false, collation, scalars, 3, NULL);
			regexp_case_call(every, &c, false, collation, scalars, 4, NULL);
			regexp_counts(before);
			for (int bytes = 0; bytes < 2; bytes++)
			{
				for (int f = 0; f < lengthof(filters); f++)
					rows += regexp_case_call(regexp_filter_function(filters[f]), &c, bytes,
											 collation, scalars, 2, NULL);
				rows += regexp_case_call(match, &c, bytes, collation, scalars, 2, NULL);
				rows += regexp_case_call(match, &c, bytes, collation, scalars, 3, &one);
				rows += regexp_case_call(substring, &c, bytes, collation, scalars, 2, NULL);
				rows += regexp_case_call(replace, &c, bytes, collation, scalars, 3, NULL);
				rows += regexp_case_call(every, &c, bytes, collation, scalars, 4, NULL);
				calls += lengthof(filters) + 5;
			}
			regexp_counts(after);
			given_up = after[REGEXP_GIVEN_UP] - before[REGEXP_GIVEN_UP];
			if (rows + given_up != calls * REGEXP_COMPUTED || given_up > calls * past ||
				(p == anchors && given_up != calls * past))
				elog(ERROR, "regexp test: under %s, %s: %lld rows by the crate of %d calls, %lld given up",
					 collations[k], patterns[p], (long long) rows, calls, (long long) given_up);
		}
	}
	PG_RETURN_BOOL(true);
}

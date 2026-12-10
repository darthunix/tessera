/*
 * TessAgg's generic aggregates (AGG_GENERIC): the core's transition,
 * combine and final functions over a batch's rows, and the fast path,
 * the node's own states for sum, avg, min and max of numbers, with the
 * sum states of a GROUP BY. See agg.c.
 */
#include "postgres.h"

#include "access/htup_details.h"
#include "catalog/pg_aggregate.h"
#include "common/int.h"
#include "executor/executor.h"
#include "parser/parse_agg.h"
#include "utils/array.h"
#include "utils/float.h"
#include "utils/fmgroids.h"
#include "utils/syscache.h"
#include "utils/lsyscache.h"
#include "utils/datum.h"
#include "utils/builtins.h"
#include "utils/numeric.h"

#include "agg.h"
#include "agg_node.h"

/* A numeric of at most 18 digits (tessera/decimal.h): its value at its display scale. */
typedef struct FastDecimal
{
	int64		value;
	int			scale;
} FastDecimal;

/*
 * The state of such an aggregate, in the states' context. sum and avg: the
 * decimals' sum (numeric values of at most 18 digits, integers at scale 0)
 * at the largest scale met, below 10^36 in magnitude, the count, and the
 * numeric sum of the rest, NaN, infinities, longer values and the
 * decimals' sums past the bound. min and max: the extreme, a decimal or
 * else a copy of the numeric (fast_extreme_numeric). A float's: the count, sum and sum of squared
 * deviations float8_accum keeps (the sum of a float4 in float4), or the
 * extreme.
 */
typedef struct FastState
{
#ifdef HAVE_INT128
	int128		sum;
#endif
	int			scale;
	int64		count;
	bool		has_rest;
	Datum		rest;
	bool		has_extreme;
	Datum		extreme;
	bool		decimal_valid;
	FastDecimal decimal;
	float8		n;
	float8		sx;
	float8		sxx;
	float4		sx4;
} FastState;

/* The float type of an aggregate the node folds over floats, else InvalidOid. */
static Oid
fast_float_type(Oid aggfnoid)
{
	switch (aggfnoid)
	{
		case F_SUM_FLOAT8:
		case F_AVG_FLOAT8:
		case F_MIN_FLOAT8:
		case F_MAX_FLOAT8:
			return FLOAT8OID;
		case F_SUM_FLOAT4:
		case F_AVG_FLOAT4:
		case F_MIN_FLOAT4:
		case F_MAX_FLOAT4:
			return FLOAT4OID;
		default:
			return InvalidOid;
	}
}

/*
 * The bytes of a group's state of a float aggregate the node folds, which
 * it allocates apart from the group's record (fast_advance), for the
 * planner's estimate of the groups; 0 for any other aggregate.
 */
Size
agg_float_state_bytes(const Aggref *agg)
{
#ifdef HAVE_INT128
	if (list_length(agg->args) == 1 && OidIsValid(fast_float_type(agg->aggfnoid)))
		return sizeof(FastState);
#endif
	return 0;
}

/*
 * Whether the node folds an aggregate itself, and over which argument: a
 * whole one, or a partial one whose state the node writes as the final
 * aggregation above reads it: the core's own transition value, for a
 * state that is not internal, or the node's own format (own_states), for
 * the node's final aggregation (fast_partial, agg_sum_state_partial).
 */
static FastKind
fast_kind(const Aggref *agg, GenericAgg *generic, bool own_states)
{
#ifdef HAVE_INT128
	if ((agg->aggsplit != AGGSPLIT_SIMPLE &&
		 !(agg->aggsplit == AGGSPLIT_INITIAL_SERIAL &&
		   (agg->aggtranstype != INTERNALOID || own_states))) ||
		list_length(agg->args) != 1)
		return FAST_NONE;
	generic->fast_numeric = false;
	generic->fast_wide = false;
	generic->fast_int8_result = false;
	generic->fast_float = fast_float_type(agg->aggfnoid);
	switch (agg->aggfnoid)
	{
		case F_SUM_FLOAT8:
		case F_SUM_FLOAT4:
			return FAST_SUM;
		case F_AVG_FLOAT8:
		case F_AVG_FLOAT4:
			return FAST_AVG;
		case F_MIN_FLOAT8:
		case F_MIN_FLOAT4:
			return FAST_MIN;
		case F_MAX_FLOAT8:
		case F_MAX_FLOAT4:
			return FAST_MAX;
		case F_SUM_NUMERIC:
		case F_AVG_NUMERIC:
		case F_MIN_NUMERIC:
		case F_MAX_NUMERIC:
			/* The decimals are the kernels': without them, the core's functions. */
			generic->kernels = tess_runtime_kernels();
			if (generic->kernels == NULL)
				return FAST_NONE;
			generic->fast_numeric = true;
			return agg->aggfnoid == F_SUM_NUMERIC ? FAST_SUM :
				agg->aggfnoid == F_AVG_NUMERIC ? FAST_AVG :
				agg->aggfnoid == F_MIN_NUMERIC ? FAST_MIN : FAST_MAX;
		case F_SUM_INT8:
		case F_AVG_INT8:
		case F_SUM_INT2:
		case F_AVG_INT4:
		case F_AVG_INT2:
			/* A batch's integers are the kernels' to add: without them, the core's functions. */
			generic->kernels = tess_runtime_kernels();
			if (generic->kernels == NULL)
				return FAST_NONE;
			generic->fast_wide = agg->aggfnoid == F_SUM_INT8 || agg->aggfnoid == F_AVG_INT8;
			generic->fast_int8_result = agg->aggfnoid == F_SUM_INT2;
			return agg->aggfnoid == F_SUM_INT8 || agg->aggfnoid == F_SUM_INT2 ? FAST_SUM :
				FAST_AVG;
		default:
			break;
	}
#endif
	return FAST_NONE;
}

#ifdef HAVE_INT128

/*
 * The numeric of an int128 at a scale, with that display scale, as the
 * core makes one of an int128 sum: a part of 18 digits and the rest.
 */
static Datum
fast_numeric(int128 value, int scale)
{
	/* 10^18 */
	int64		unit = INT64CONST(1000000000000000000);

	if (value >= PG_INT64_MIN && value <= PG_INT64_MAX)
		return NumericGetDatum(int64_div_fast_to_numeric((int64) value, scale));
	return DirectFunctionCall2(numeric_add,
							   NumericGetDatum(int64_div_fast_to_numeric((int64) (value / unit),
																		 scale - TESS_DECIMAL_DIGITS)),
							   NumericGetDatum(int64_div_fast_to_numeric((int64) (value % unit),
																		 scale)));
}

/*
 * fast_numeric over the whole range of an int128, for the planner and the
 * derived outputs: fast_numeric's part above 10^18 must fit an int8, so
 * a value of 10^36 or more goes in its part above 10^36 and the rest.
 */
Datum
agg_int128_numeric(int128 value, int scale)
{
	int128		bound = (int128) INT64CONST(1000000000000000000) * INT64CONST(1000000000000000000);

	if (value > -bound && value < bound)
		return fast_numeric(value, scale);
	return DirectFunctionCall2(numeric_add,
							   NumericGetDatum(int64_div_fast_to_numeric((int64) (value / bound),
																		 scale - 2 * TESS_DECIMAL_DIGITS)),
							   fast_numeric(value % bound, scale));
}

/*
 * sum(int2)'s int8 from a sum at scale 0 and its rest, or 0: the sum
 * wrapped as int2_sum's addition wraps, a sum with a rest (past 10^36)
 * through numeric_int8, which refuses a value past an int8.
 */
static Datum
fast_int8(int128 sum, Datum rest)
{
	if (rest == (Datum) 0)
		return Int64GetDatum((int64) sum);
	return DirectFunctionCall1(numeric_int8,
							   DirectFunctionCall2(numeric_add, rest, fast_numeric(sum, 0)));
}

/*
 * A sum's count with rows more: a row the kernels left, or another state's
 * count. Past an int64, as the core's count(*) fails, bigint out of range;
 * the kernels' sums count within it too (SUM_COUNT_MOST).
 */
static uint64
sum_count(uint64 count, uint64 rows)
{
	uint64		total;

	if (pg_add_u64_overflow(count, rows, &total) || total > (uint64) PG_INT64_MAX)
		ereport(ERROR,
				(errcode(ERRCODE_NUMERIC_VALUE_OUT_OF_RANGE),
				 errmsg("bigint out of range")));
	return total;
}

/* A numeric added to the rest's sum, in the states' context. */
static void
fast_rest(FastState *fast, Datum value, MemoryContext states)
{
	MemoryContext old = MemoryContextSwitchTo(states);

	if (!fast->has_rest)
		fast->rest = PointerGetDatum(pg_detoast_datum_copy((struct varlena *) DatumGetPointer(value)));
	else
	{
		Datum		sum = DirectFunctionCall2(numeric_add, fast->rest, value);

		pfree(DatumGetPointer(fast->rest));
		fast->rest = sum;
	}
	fast->has_rest = true;
	MemoryContextSwitchTo(old);
}

/* The decimals' sum moved to the rest's, before it passes the bound. */
static void
fast_flush(FastState *fast, MemoryContext states)
{
	MemoryContext old = MemoryContextSwitchTo(states);
	Datum		sum = fast_numeric(fast->sum, fast->scale);

	MemoryContextSwitchTo(old);
	fast_rest(fast, sum, states);
	pfree(DatumGetPointer(sum));
	fast->sum = 0;
}

/* A row the kernels left to a sum or a sum state (fast_sum), as a numeric. */
static Datum
sum_state_term(const GenericAgg *generic, const TessDatumColumn *column, int row)
{
	Datum		value = column->values[row];
	const uint64 *side = tess_column_decimal_rows(column);

	switch (generic->sum_input)
	{
		case TESS_TABLE_SUM_OF_INT4:
			return NumericGetDatum(int64_to_numeric(DatumGetInt32(value)));
		case TESS_TABLE_SUM_OF_INT8:
			return NumericGetDatum(int64_to_numeric(DatumGetInt64(value)));
		default:
			if (side != NULL && ((side[row / 64] >> (row % 64)) & 1) != 0)
				return NumericGetDatum(int64_div_fast_to_numeric(DatumGetInt64(value),
																 column->decimal_scale));
			return value;
	}
}

/*
 * A new extreme of min or max into the state: a decimal as it is, any
 * other value as a copy in the states' context, the copy it had freed.
 */
static void
fast_extreme_set(FastState *fast, Datum value, const FastDecimal *decimal,
				 MemoryContext states)
{
	MemoryContext old;

	if (fast->has_extreme && !fast->decimal_valid)
		pfree(DatumGetPointer(fast->extreme));
	fast->has_extreme = true;
	fast->decimal_valid = decimal != NULL;
	if (decimal != NULL)
	{
		fast->decimal = *decimal;
		fast->extreme = (Datum) 0;
		return;
	}
	old = MemoryContextSwitchTo(states);
	fast->extreme = PointerGetDatum(pg_detoast_datum_copy((struct varlena *) DatumGetPointer(value)));
	MemoryContextSwitchTo(old);
}

/* The numeric of a state's extreme, a decimal's made in the current context. */
static Datum
fast_extreme_numeric(const FastState *fast)
{
	if (!fast->decimal_valid)
		return fast->extreme;
	return NumericGetDatum(int64_div_fast_to_numeric(fast->decimal.value, fast->decimal.scale));
}

/*
 * A float row into the state, as the core's functions take it: sum the
 * first value, then float8pl or float4pl (22003 on overflow); avg as
 * float8_accum and float4_accum, the Youngs-Cramer sums whose overflow
 * from finite values fails; min and max as float8smaller and
 * float8larger, the new value unless the state beats it.
 */
static void
fast_float_advance(GenericAgg *generic, FastState *fast, bool first, Datum value)
{
	bool		single = generic->fast_float == FLOAT4OID;
	float8		number = single ? (float8) DatumGetFloat4(value) : DatumGetFloat8(value);

	switch (generic->fast)
	{
		case FAST_SUM:
			if (single)
				fast->sx4 = first ? DatumGetFloat4(value) :
					float4_pl(fast->sx4, DatumGetFloat4(value));
			else
				fast->sx = first ? number : float8_pl(fast->sx, number);
			break;
		case FAST_AVG:
			{
				float8		previous_n = fast->n;
				float8		previous_sx = fast->sx;

				fast->n += 1.0;
				fast->sx += number;
				if (previous_n > 0.0)
				{
					float8		deviation = number * fast->n - fast->sx;

					fast->sxx += deviation * deviation / (fast->n * previous_n);
					if (isinf(fast->sx) || isinf(fast->sxx))
					{
						if (!isinf(previous_sx) && !isinf(number))
							float_overflow_error();
						fast->sxx = get_float8_nan();
					}
				}
				else if (isnan(number) || isinf(number))
					fast->sxx = get_float8_nan();
				break;
			}
		default:
			if (first ||
				!(generic->fast == FAST_MAX ?
				  (single ? float4_gt(fast->sx4, DatumGetFloat4(value)) : float8_gt(fast->sx, number)) :
				  (single ? float4_lt(fast->sx4, DatumGetFloat4(value)) : float8_lt(fast->sx, number))))
			{
				fast->sx = number;
				fast->sx4 = single ? DatumGetFloat4(value) : 0;
			}
			break;
	}
}

/* The node's arrays of a batch's decimals, for rows rows. */
static void
fast_scratch(GenericAgg *generic, int rows)
{
	MemoryContext context = GetMemoryChunkContext(generic);
	int			capacity = Max(rows, 64);
	int			words = tess_row_mask_word_count(capacity);

	if (rows <= generic->decimal_capacity)
		return;
	if (generic->decimal_values != NULL)
	{
		pfree(generic->decimal_values);
		pfree(generic->decimal_scales);
		pfree(generic->decimal_bits);
		pfree(generic->decimal_pending);
		pfree(generic->decimal_rest);
	}
	generic->decimal_values = MemoryContextAlloc(context, sizeof(Datum) * capacity);
	generic->decimal_scales = MemoryContextAlloc(context, capacity);
	generic->decimal_bits = MemoryContextAlloc(context, sizeof(uint64) * words);
	generic->decimal_pending = MemoryContextAlloc(context, sizeof(uint64) * words);
	generic->decimal_rest = MemoryContextAlloc(context, sizeof(uint64) * words);
	generic->decimal_capacity = capacity;
	generic->decimal_status = (TessStatus) TESS_STRUCT_INITIALIZER(TessStatus);
}

/*
 * A numeric argument's decimals over the rows of a batch, read by the
 * kernels once, for the rows the column does not hold as decimals itself.
 */
static void
fast_read(GenericAgg *generic, const TessRowMask *rows)
{
	const TessDatumColumn *column = &generic->columns[0];
	const uint64 *side = tess_column_decimal_rows(column);
	int			nwords = tess_row_mask_word_count(rows->nrows);
	TessRowMask pending = {rows->nrows, NULL};
	TessRowMask decimals = {rows->nrows, NULL};
	uint64		any = 0;

	fast_scratch(generic, rows->nrows);
	pending.bits = generic->decimal_pending;
	decimals.bits = generic->decimal_bits;
	for (int word = 0; word < nwords; word++)
	{
		pending.bits[word] = rows->bits[word] & ~(side != NULL ? side[word] : 0);
		decimals.bits[word] = 0;
		any |= pending.bits[word];
	}
	if (any != 0 &&
		generic->kernels->decimal_read(column, &pending, NULL, generic->decimal_values,
									   generic->decimal_scales, &decimals,
									   &generic->decimal_status) != TESS_OK)
		tess_status_report(&generic->decimal_status);
}

/*
 * sum and avg of a number without groups: a batch's values added to the
 * state by the kernels in one pass, numeric's decimals and integers as
 * decimals at scale 0, as fast_add adds them (the largest scale, below
 * 10^36); the rows they leave (NaN, longer values, a sum at its bound)
 * are returned for the row-by-row path. The state is made when the batch
 * has a value the kernels took.
 */
static TessRowMask
fast_sum(GenericAgg *generic, const TessRowMask *rows, MemoryContext states)
{
	FastState  *fast = generic->state_null ? NULL : (FastState *) DatumGetPointer(generic->state);
	TessDecimalSum sum = {0};
	TessRowMask rest = {rows->nrows, NULL};

	fast_scratch(generic, rows->nrows);
	rest.bits = generic->decimal_rest;
	/* An output mask comes clean: a smaller batch after a larger one. */
	memset(rest.bits, 0, sizeof(uint64) * tess_row_mask_word_count(rows->nrows));
	if (fast != NULL)
	{
		sum.low = (uint64) fast->sum;
		sum.high = (int64) (fast->sum >> 64);
		sum.scale = fast->scale;
		sum.count = fast->count;
	}
	if (generic->kernels->decimal_sum(generic->sum_input, &generic->columns[0], rows, &sum,
									  &rest, &generic->decimal_status) != TESS_OK)
		tess_status_report(&generic->decimal_status);
	if (fast == NULL && sum.count > 0)
	{
		generic->state = PointerGetDatum(MemoryContextAllocZero(states, sizeof(FastState)));
		generic->state_null = false;
		fast = (FastState *) DatumGetPointer(generic->state);
	}
	if (fast != NULL)
	{
		fast->sum = (int128) (((uint128) (uint64) sum.high << 64) | sum.low);
		fast->scale = sum.scale;
		fast->count = sum.count;
	}
	return rest;
}

/* A row's decimal: the column's own, or the one the kernels read (fast_read). */
static inline bool
fast_row_decimal(const GenericAgg *generic, uint64 side, uint64 read, int row, FastDecimal *decimal)
{
	uint64		bit = UINT64CONST(1) << (row % 64);

	if ((side & bit) != 0)
	{
		decimal->value = DatumGetInt64(generic->columns[0].values[row]);
		decimal->scale = generic->columns[0].decimal_scale;
		return true;
	}
	if ((read & bit) != 0)
	{
		decimal->value = DatumGetInt64(generic->decimal_values[row]);
		decimal->scale = generic->decimal_scales[row];
		return true;
	}
	return false;
}

/*
 * A row's numeric: the column's, or, for a decimal of its side, one made
 * in the current context, as the core makes a numeric of an int64 at a
 * scale.
 */
static Datum
fast_row_numeric(const GenericAgg *generic, int row)
{
	const TessDatumColumn *column = &generic->columns[0];
	const uint64 *side = tess_column_decimal_rows(column);

	if (side == NULL || ((side[row / 64] >> (row % 64)) & 1) == 0)
		return column->values[row];
	return NumericGetDatum(int64_div_fast_to_numeric(DatumGetInt64(column->values[row]),
													 column->decimal_scale));
}

/*
 * min and max of a numeric argument without groups, a batch at a time:
 * the kernels find its extreme decimal, against the state's when that is
 * a decimal, and leave the rows that are not decimals, which numeric_cmp
 * compares with it, with a state's extreme that is not a decimal, and
 * with each other. Of equal values the later row wins, the state's
 * extreme being the earliest, as numeric_larger and numeric_smaller keep
 * it; the winner of the batch goes into the state once, a decimal without
 * a numeric made.
 */
static void
fast_extreme_batch(GenericAgg *generic, const TessRowMask *rows, MemoryContext states)
{
	FastState  *fast = generic->state_null ? NULL : (FastState *) DatumGetPointer(generic->state);
	bool		max = generic->fast == FAST_MAX;
	bool		any = fast != NULL && fast->has_extreme;
	TessDecimalExtreme extreme = {0};
	TessRowMask rest = {rows->nrows, NULL};
	FastDecimal decimal;
	Datum		best_value = (Datum) 0;
	int			found;
	int			best;
	int			row = -1;

	fast_scratch(generic, rows->nrows);
	rest.bits = generic->decimal_rest;
	/* An output mask comes clean, as fast_sum's. */
	memset(rest.bits, 0, sizeof(uint64) * tess_row_mask_word_count(rows->nrows));
	if (any && fast->decimal_valid)
	{
		extreme.value = fast->decimal.value;
		extreme.scale = fast->decimal.scale;
		extreme.valid = true;
	}
	if (generic->kernels->decimal_extreme(&generic->columns[0], rows, max, &extreme, &found,
										  &rest, &generic->decimal_status) != TESS_OK)
		tess_status_report(&generic->decimal_status);
	/*
	 * The best so far: a row of the batch, or -1 for the state's extreme,
	 * its numeric made only for the core's comparisons.
	 */
	best = found;
	if (found >= 0 && any && !fast->decimal_valid)
	{
		Datum		value = fast_row_numeric(generic, found);
		int			cmp = DatumGetInt32(DirectFunctionCall2(numeric_cmp, value, fast->extreme));

		best = (max ? cmp < 0 : cmp > 0) ? -1 : found;
		best_value = best < 0 ? fast->extreme : value;
	}
	if ((row = tess_row_mask_next(&rest, row)) >= 0 && best_value == (Datum) 0)
		best_value = best >= 0 ? fast_row_numeric(generic, best) :
			any ? fast_extreme_numeric(fast) : (Datum) 0;
	for (; row >= 0; row = tess_row_mask_next(&rest, row))
	{
		Datum		value = fast_row_numeric(generic, row);

		if (best >= 0 || any)
		{
			int			cmp = DatumGetInt32(DirectFunctionCall2(numeric_cmp, value,
																best_value));

			if ((max ? cmp < 0 : cmp > 0) || (cmp == 0 && row < best))
				continue;
		}
		best = row;
		best_value = value;
	}
	if (best < 0)
		return;
	if (fast == NULL)
	{
		generic->state = PointerGetDatum(MemoryContextAllocZero(states, sizeof(FastState)));
		generic->state_null = false;
		fast = (FastState *) DatumGetPointer(generic->state);
	}
	decimal.value = extreme.value;
	decimal.scale = extreme.scale;
	fast_extreme_set(fast, best_value, best == found ? &decimal : NULL, states);
}

/* One row into the state, the first non-NULL one making it. */
static void
fast_advance(GenericAgg *generic, int row, MemoryContext states)
{
	const TessDatumColumn *column = &generic->columns[0];
	const uint64 *decimal_rows = tess_column_decimal_rows(column);
	FastState  *fast;
	Datum		value;
	FastDecimal decimal;

	if (column->isnull[row])
		return;
	value = column->values[row];
	if (generic->state_null)
	{
		generic->state = PointerGetDatum(MemoryContextAllocZero(states, sizeof(FastState)));
		generic->state_null = false;
		if (OidIsValid(generic->fast_float))
		{
			fast_float_advance(generic, (FastState *) DatumGetPointer(generic->state), true,
							   value);
			return;
		}
	}
	fast = (FastState *) DatumGetPointer(generic->state);
	if (OidIsValid(generic->fast_float))
	{
		fast_float_advance(generic, fast, false, value);
		return;
	}
	/*
	 * A row the kernels left to the sum (fast_sum): NaN, an infinity or a
	 * longer value, or a decimal or an integer at the sum's bound, which
	 * then moves the sum to the rest, so that the next batches add from
	 * zero. The row's numeric joins the rest.
	 */
	fast->count = (int64) sum_count((uint64) fast->count, 1);
	if (fast->sum != 0 &&
		(!generic->fast_numeric ||
		 fast_row_decimal(generic, decimal_rows != NULL ? decimal_rows[row / 64] : 0,
						  generic->decimal_bits[row / 64], row, &decimal)))
		fast_flush(fast, states);
	fast_rest(fast, sum_state_term(generic, column, row), states);
}

/*
 * The value, as the core's final functions make it: sum the decimals'
 * sum at its scale plus the rest's (numeric_add keeps NaN and the
 * infinities as the core's sum does), sum(int2) its int8, avg that sum
 * divided by the count as numeric_avg and int8_avg divide it, min and max
 * the extreme.
 */
static Datum
fast_value(GenericAgg *generic, bool *isnull)
{
	FastState  *fast;
	Datum		sum;

	*isnull = generic->state_null;
	if (generic->state_null)
		return (Datum) 0;
	fast = (FastState *) DatumGetPointer(generic->state);
	/* A float's: float8_avg's Sx / N, the sum or the extreme of its type. */
	if (OidIsValid(generic->fast_float))
	{
		if (generic->fast == FAST_AVG)
			return Float8GetDatum(fast->sx / fast->n);
		return generic->fast_float == FLOAT4OID ? Float4GetDatum(fast->sx4) :
			Float8GetDatum(fast->sx);
	}
	if (generic->fast == FAST_MIN || generic->fast == FAST_MAX)
		return fast_extreme_numeric(fast);
	if (generic->fast_int8_result)
		return fast_int8(fast->sum, fast->has_rest ? fast->rest : (Datum) 0);
	sum = fast_numeric(fast->sum, fast->scale);
	if (fast->has_rest)
		sum = DirectFunctionCall2(numeric_add, fast->rest, sum);
	if (generic->fast == FAST_SUM)
		return sum;
	return DirectFunctionCall2(numeric_div, sum,
							   NumericGetDatum(int64_to_numeric(fast->count)));
}

/*
 * A sum state as the node's own partial value (TessTableSumInput): a bytea
 * of the tag, the words and the rest whole with its header.
 */
static Datum
sum_state_bytes(const uint64 *words, const struct varlena *rest)
{
	uint32		tag = TESS_TABLE_SUM_STATE_TAG;
	Size		len = VARHDRSZ + TESS_TABLE_SUM_STATE_BYTES +
		(rest != NULL ? VARSIZE_ANY(rest) : 0);
	bytea	   *result = palloc(len);

	SET_VARSIZE(result, len);
	memcpy(VARDATA(result), &tag, sizeof(tag));
	memcpy(VARDATA(result) + sizeof(tag), words, sizeof(uint64) * TESS_TABLE_SUM_WORDS);
	if (rest != NULL)
		memcpy(VARDATA(result) + TESS_TABLE_SUM_STATE_BYTES, rest, VARSIZE_ANY(rest));
	return PointerGetDatum(result);
}

/*
 * A plain partial aggregate's value from its state, for the final
 * aggregation above: a numeric or bigint sum or average (an internal state
 * in the core) in the node's own format, its sum's words, the count of
 * every value taken and its scale, NaN and the infinities in its rest, NULL
 * for an empty state; the others as the core's own transition value, which
 * any final aggregation reads, the initial value for an empty state: a
 * float's sum or extreme, the float8[] of avg's N, Sx and Sxx, the int8[]
 * of avg of integers' count and sum (its int8 wrapping as the core's
 * does), sum(int2)'s int8, a numeric extreme.
 */
static Datum
fast_partial(GenericAgg *generic, bool *isnull)
{
	FastState  *fast = generic->state_null ? NULL :
		(FastState *) DatumGetPointer(generic->state);
	uint64		words[TESS_TABLE_SUM_WORDS];

	*isnull = false;
	if (OidIsValid(generic->fast_float) && generic->fast == FAST_AVG)
	{
		Datum		items[3] = {
			Float8GetDatum(fast != NULL ? fast->n : 0),
			Float8GetDatum(fast != NULL ? fast->sx : 0),
			Float8GetDatum(fast != NULL ? fast->sxx : 0)
		};

		return PointerGetDatum(construct_array(items, 3, FLOAT8OID, sizeof(float8),
											   FLOAT8PASSBYVAL, TYPALIGN_DOUBLE));
	}
	if (generic->fast == FAST_AVG && !generic->fast_numeric && !generic->fast_wide &&
		!OidIsValid(generic->fast_float))
	{
		Datum		items[2] = {
			Int64GetDatum(fast != NULL ? fast->count : 0),
			Int64GetDatum(fast != NULL ? (int64) fast->sum : 0)
		};

		return PointerGetDatum(construct_array(items, 2, INT8OID, sizeof(int64),
											   FLOAT8PASSBYVAL, TYPALIGN_DOUBLE));
	}
	if (fast == NULL)
	{
		*isnull = true;
		return (Datum) 0;
	}
	if (OidIsValid(generic->fast_float))
		return generic->fast_float == FLOAT4OID ? Float4GetDatum(fast->sx4) :
			Float8GetDatum(fast->sx);
	if (generic->fast == FAST_MIN || generic->fast == FAST_MAX)
		return fast_extreme_numeric(fast);
	if (generic->fast_int8_result)
		return fast_int8(fast->sum, fast->has_rest ? fast->rest : (Datum) 0);
	words[0] = (uint64) fast->sum;
	words[1] = (uint64) ((uint128) fast->sum >> 64);
	words[2] = (uint64) fast->count;
	words[3] = (uint64) fast->scale;
	return sum_state_bytes(words, fast->has_rest ?
						   (const struct varlena *) DatumGetPointer(fast->rest) : NULL);
}

#endif							/* HAVE_INT128 */

/*
 * The aggregate's functions and initial value, as the core's ExecInitAgg
 * reads them; the states live in the context the stand-in AggState gives
 * the transition functions, one for every generic aggregate of the node.
 */
GenericAgg *
agg_generic_init(TessAggState *state, Aggref *agg, bool merge)
{
	EState	   *estate = state->css.ss.ps.state;
	GenericAgg *generic = palloc0_object(GenericAgg);
	HeapTuple	tuple;
	Form_pg_aggregate form;
	Datum		initval;
	bool		isnull;
	Oid			inputs[FUNC_MAX_ARGS];
	int			ninputs = get_aggregate_argtypes(agg, inputs);
	Expr	   *expr;

	if (state->generic_agg == NULL)
	{
		state->generic_agg = makeNode(AggState);
		state->generic_agg->ss.ps.state = estate;
		state->generic_agg->curaggcontext = CreateExprContext(estate);
		state->generic_agg->aggcontexts = palloc_array(ExprContext *, 1);
		state->generic_agg->aggcontexts[0] = state->generic_agg->curaggcontext;
		/* AggGetTempMemoryContext: the node's own, reset a batch at a time. */
		state->generic_agg->tmpcontext = state->css.ss.ps.ps_ExprContext;
	}
	tuple = SearchSysCache1(AGGFNOID, ObjectIdGetDatum(agg->aggfnoid));
	if (!HeapTupleIsValid(tuple))
		elog(ERROR, "cache lookup failed for aggregate %u", agg->aggfnoid);
	form = (Form_pg_aggregate) GETSTRUCT(tuple);
	generic->nargs = list_length(agg->args);
	/* A function of polymorphic arguments asks their types of its call. */
	fmgr_info_cxt(form->aggtransfn, &generic->transfn, estate->es_query_cxt);
	build_aggregate_transfn_expr(inputs, ninputs, 0, agg->aggvariadic, agg->aggtranstype,
								 agg->inputcollid, form->aggtransfn, InvalidOid,
								 &expr, NULL);
	fmgr_info_set_expr((Node *) expr, &generic->transfn);
	/* A final stage's partial values, which its combine function merges. */
	generic->merge = merge;
	if (merge)
	{
		/* Two arguments of the transition type, as the core's ExecInitAgg builds it. */
		Oid			states[2] = {agg->aggtranstype, agg->aggtranstype};

		if (!OidIsValid(form->aggcombinefn))
			elog(ERROR, "TessAgg received a foreign plan");
		fmgr_info_cxt(form->aggcombinefn, &generic->combinefn, estate->es_query_cxt);
		build_aggregate_transfn_expr(states, 2, 0, agg->aggvariadic, agg->aggtranstype,
									 agg->inputcollid, form->aggcombinefn, InvalidOid,
									 &expr, NULL);
		fmgr_info_set_expr((Node *) expr, &generic->combinefn);
		generic->combine_call = palloc0(SizeForFunctionCallInfo(2));
		InitFunctionCallInfoData(*generic->combine_call, &generic->combinefn, 2,
								 agg->inputcollid, (Node *) state->generic_agg, NULL);
		generic->has_deserial = OidIsValid(form->aggdeserialfn);
		if (generic->has_deserial)
		{
			fmgr_info_cxt(form->aggdeserialfn, &generic->deserialfn, estate->es_query_cxt);
			build_aggregate_deserialfn_expr(form->aggdeserialfn, &expr);
			fmgr_info_set_expr((Node *) expr, &generic->deserialfn);
			generic->deserial_call = palloc0(SizeForFunctionCallInfo(2));
			InitFunctionCallInfoData(*generic->deserial_call, &generic->deserialfn, 2,
									 InvalidOid, (Node *) state->generic_agg, NULL);
		}
	}
	/* A partial aggregate goes to the Finalize Aggregate unfinished. */
	if (DO_AGGSPLIT_SKIPFINAL(agg->aggsplit))
	{
		generic->has_serial = DO_AGGSPLIT_SERIALIZE(agg->aggsplit) &&
			OidIsValid(form->aggserialfn);
		if (generic->has_serial)
		{
			fmgr_info_cxt(form->aggserialfn, &generic->serialfn, estate->es_query_cxt);
			build_aggregate_serialfn_expr(form->aggserialfn, &expr);
			fmgr_info_set_expr((Node *) expr, &generic->serialfn);
		}
	}
	else if (OidIsValid(form->aggfinalfn))
	{
		generic->has_final = true;
		fmgr_info_cxt(form->aggfinalfn, &generic->finalfn, estate->es_query_cxt);
		generic->final_nargs = form->aggfinalextra ? ninputs + 1 : 1;
		build_aggregate_finalfn_expr(inputs, generic->final_nargs, agg->aggtranstype,
									 agg->aggtype, agg->inputcollid, form->aggfinalfn,
									 &expr);
		fmgr_info_set_expr((Node *) expr, &generic->finalfn);
	}
	get_typlenbyval(agg->aggtranstype, &generic->translen, &generic->transbyval);
	initval = SysCacheGetAttr(AGGFNOID, tuple, Anum_pg_aggregate_agginitval, &isnull);
	generic->init_null = isnull;
	if (!isnull)
	{
		Oid			input;
		Oid			ioparam;
		char	   *string = TextDatumGetCString(initval);

		getTypeInputInfo(agg->aggtranstype, &input, &ioparam);
		generic->init = OidInputFunctionCall(input, string, ioparam, -1);
	}
	ReleaseSysCache(tuple);
	generic->trans_call = palloc0(SizeForFunctionCallInfo(generic->nargs + 1));
	InitFunctionCallInfoData(*generic->trans_call, &generic->transfn, generic->nargs + 1,
							 agg->inputcollid, (Node *) state->generic_agg, NULL);
	if (generic->has_final)
	{
		generic->final_call = palloc0(SizeForFunctionCallInfo(generic->final_nargs));
		InitFunctionCallInfoData(*generic->final_call, &generic->finalfn,
								 generic->final_nargs, agg->inputcollid,
								 (Node *) state->generic_agg, NULL);
	}
	if (generic->has_serial)
	{
		generic->serial_call = palloc0(SizeForFunctionCallInfo(1));
		InitFunctionCallInfoData(*generic->serial_call, &generic->serialfn, 1,
								 InvalidOid, (Node *) state->generic_agg, NULL);
	}
	generic->columns = palloc0_array(TessDatumColumn, generic->nargs);
	/*
	 * A final plain aggregate combines the core's partial states, but the
	 * node's own (own_states) of a numeric or bigint sum or average.
	 */
	if (merge && state->nkeys == 0)
		generic->fast = state->own_states && own_partial_aggregate(agg) ?
			fast_kind(agg, generic, false) : FAST_NONE;
	/*
	 * A final grouping: the node's own of the sum states and of the
	 * extremes of numeric, whose partial values are numerics; any other
	 * partial value is the core's state (avg of float8's an array), which
	 * the combine function merges.
	 */
	else if (merge && !sum_state_aggregate(agg) &&
			 agg->aggfnoid != F_MIN_NUMERIC && agg->aggfnoid != F_MAX_NUMERIC)
		generic->fast = FAST_NONE;
	else
		generic->fast = fast_kind(agg, generic, state->own_states);
	generic->partial = DO_AGGSPLIT_SKIPFINAL(agg->aggsplit);
	/* Its state starts empty, as the core's of these but avg(int4)'s. */
	if (generic->fast != FAST_NONE)
		generic->init_null = true;
#ifdef HAVE_INT128
	/* A group's sum or average of a number, whole: words of its record. */
	generic->sum_state = state->nkeys > 0 && generic->fast != FAST_NONE &&
		sum_state_aggregate(agg);
	generic->sum_pair = generic->sum_state &&
		(agg->aggfnoid == F_AVG_INT4 || agg->aggfnoid == F_AVG_INT2);
	/* A group's min or max of numeric: words of its record too. */
	generic->extreme_state = state->nkeys > 0 && generic->fast_numeric &&
		(generic->fast == FAST_MIN || generic->fast == FAST_MAX);
	/*
	 * Above a gather, the participants' partial values of the state:
	 * sum(int2)'s the core's int8, which adds as a bigint argument does.
	 */
	generic->sum_input = merge ?
		(generic->sum_pair ? TESS_TABLE_SUM_OF_PAIR :
		 generic->fast_int8_result ? TESS_TABLE_SUM_OF_INT8 : TESS_TABLE_SUM_OF_STATE) :
		generic->fast_numeric ? TESS_TABLE_SUM_OF_NUMERIC :
		generic->fast_wide ? TESS_TABLE_SUM_OF_INT8 : TESS_TABLE_SUM_OF_INT4;
#endif
	return generic;
}

/* The initial state, in the states' context. */
void
agg_generic_reset(TessAggState *state, GenericAgg *generic)
{
	MemoryContext old =
		MemoryContextSwitchTo(state->generic_agg->curaggcontext->ecxt_per_tuple_memory);

	generic->state_null = generic->init_null;
	generic->state = generic->init_null ? (Datum) 0 :
		datumCopy(generic->init, generic->transbyval, generic->translen);
	MemoryContextSwitchTo(old);
}

/*
 * The transition function over the selected rows of the arguments'
 * columns, as the core's Aggregate calls it per row: a strict function
 * skips a row with a NULL argument and, without an initial value, takes
 * the first argument of the first row it keeps as the state; a new
 * by-reference state is copied into the states' context and the old one
 * freed. What a call allocates besides goes with the batch's memory.
 */
static void
generic_advance(GenericAgg *generic, int row, MemoryContext states, MemoryContext temporary)
{
	FunctionCallInfo call = generic->trans_call;
	Datum		result;
	bool		skip = false;

	for (int arg = 0; arg < generic->nargs; arg++)
	{
		call->args[arg + 1].value = generic->columns[arg].values[row];
		call->args[arg + 1].isnull = generic->columns[arg].isnull[row];
		skip |= call->args[arg + 1].isnull;
	}
	if (generic->transfn.fn_strict)
	{
		if (skip)
			return;
		if (generic->state_null)
		{
			MemoryContextSwitchTo(states);
			generic->state = datumCopy(call->args[1].value, generic->transbyval,
									   generic->translen);
			generic->state_null = false;
			MemoryContextSwitchTo(temporary);
			return;
		}
	}
	call->args[0].value = generic->state;
	call->args[0].isnull = generic->state_null;
	call->isnull = false;
	result = FunctionCallInvoke(call);
	if (!generic->transbyval &&
		DatumGetPointer(result) != DatumGetPointer(generic->state))
	{
		if (!call->isnull)
		{
			MemoryContextSwitchTo(states);
			result = datumCopy(result, generic->transbyval, generic->translen);
			MemoryContextSwitchTo(temporary);
		}
		if (!generic->state_null)
			pfree(DatumGetPointer(generic->state));
	}
	generic->state = result;
	generic->state_null = call->isnull;
}

/*
 * A participant's partial value into a generic aggregate's state, as the
 * core's Finalize Aggregate combines one: deserialized first when the
 * state is internal (a strict deserialization function keeps NULL), then
 * the combine function, which, strict, skips NULL and takes the first
 * value as the state; a new by-reference state is copied into the states'
 * context and the old one freed, as generic_advance does.
 */
void
agg_generic_combine(TessAggState *state, GenericAgg *generic, Datum value, bool isnull)
{
	MemoryContext states = state->generic_agg->curaggcontext->ecxt_per_tuple_memory;
	MemoryContext old =
		MemoryContextSwitchTo(state->css.ss.ps.ps_ExprContext->ecxt_per_tuple_memory);
	FunctionCallInfo call;
	Datum		result;

	if (generic->has_deserial && !(isnull && generic->deserialfn.fn_strict))
	{
		call = generic->deserial_call;
		call->args[0].value = value;
		call->args[0].isnull = isnull;
		call->args[1].value = (Datum) 0;
		call->args[1].isnull = false;
		call->isnull = false;
		value = FunctionCallInvoke(call);
		isnull = call->isnull;
	}
	if (generic->combinefn.fn_strict)
	{
		if (isnull)
		{
			MemoryContextSwitchTo(old);
			return;
		}
		if (generic->state_null)
		{
			MemoryContextSwitchTo(states);
			generic->state = datumCopy(value, generic->transbyval, generic->translen);
			generic->state_null = false;
			MemoryContextSwitchTo(old);
			return;
		}
	}
	call = generic->combine_call;
	call->args[0].value = generic->state;
	call->args[0].isnull = generic->state_null;
	call->args[1].value = value;
	call->args[1].isnull = isnull;
	call->isnull = false;
	result = FunctionCallInvoke(call);
	if (!generic->transbyval &&
		DatumGetPointer(result) != DatumGetPointer(generic->state))
	{
		if (!call->isnull)
		{
			MemoryContextSwitchTo(states);
			result = datumCopy(result, generic->transbyval, generic->translen);
		}
		if (!generic->state_null)
			pfree(DatumGetPointer(generic->state));
	}
	generic->state = result;
	generic->state_null = call->isnull;
	MemoryContextSwitchTo(old);
}

void
agg_generic_accumulate(TessAggState *state, GenericAgg *generic, const TessRowMask *rows)
{
	MemoryContext states = state->generic_agg->curaggcontext->ecxt_per_tuple_memory;
	MemoryContext temporary = state->css.ss.ps.ps_ExprContext->ecxt_per_tuple_memory;
	MemoryContext old = MemoryContextSwitchTo(temporary);
	int			row = -1;

#ifdef HAVE_INT128
	TessRowMask rest;

	/*
	 * Without groups, sum and avg of a number leave the kernels a few rows
	 * at most, whose decimals fast_advance asks for; min and max of numeric
	 * go a batch at a time.
	 */
	if ((generic->fast == FAST_SUM || generic->fast == FAST_AVG) &&
		!OidIsValid(generic->fast_float))
	{
		rest = fast_sum(generic, rows, states);
		rows = &rest;
		if (generic->fast_numeric)
			fast_read(generic, rows);
	}
	else if (generic->fast != FAST_NONE && generic->fast_numeric)
	{
		fast_extreme_batch(generic, rows, states);
		MemoryContextSwitchTo(old);
		return;
	}
	/* The rows one by one: the node's own state, or the core's function. */
	if (generic->fast != FAST_NONE)
	{
		while ((row = tess_row_mask_next(rows, row)) >= 0)
			fast_advance(generic, row, states);
	}
	else
#endif
		while ((row = tess_row_mask_next(rows, row)) >= 0)
			generic_advance(generic, row, states, temporary);
	MemoryContextSwitchTo(old);
}

/*
 * The payloads of the records refs names for the selected rows, into
 * payloads[row], in the chunks' memory, which the node writes; the
 * kernels check every reference, in one call.
 */
void
agg_record_payloads(TessAggState *state, const uint32 *refs, const TessRowMask *rows,
					uint8 **payloads)
{
	if (tess_row_mask_next(rows, -1) >= 0)
		check(state, state->kernels->table_payloads(&state->table, refs, rows, payloads,
													&state->status));
}

#ifdef HAVE_INT128
/* A special value of numeric, made as the core makes it from its text. */
static Datum
sum_state_special(const char *name)
{
	return DirectFunctionCall3(numeric_in, CStringGetDatum(name),
							   ObjectIdGetDatum(InvalidOid), Int32GetDatum(-1));
}

/*
 * A row the kernels left to a sum state, by the core's means: NaN or an
 * infinity into its bit, any other value counted and added to the group's
 * rest, a numeric in the states' context whose address is the word after
 * the kernels' state.
 */
static void
sum_state_rest(TessAggState *state, const GenericAgg *generic, int slot, int row,
			   MemoryContext states)
{
	uint64	   *words = (uint64 *) state->payloads[row] + slot;
	Numeric		number = DatumGetNumeric(sum_state_term(generic, &generic->columns[0], row));
	MemoryContext old;

	if (numeric_is_nan(number))
	{
		words[3] |= TESS_TABLE_SUM_NAN;
		return;
	}
	if (numeric_is_inf(number))
	{
		bool		positive = DatumGetInt32(DirectFunctionCall2(numeric_cmp,
																 NumericGetDatum(number),
																 NumericGetDatum(int64_to_numeric(0)))) > 0;

		words[3] |= positive ? TESS_TABLE_SUM_POSITIVE_INFINITY :
			TESS_TABLE_SUM_NEGATIVE_INFINITY;
		return;
	}
	words[2] = sum_count(words[2], 1);
	old = MemoryContextSwitchTo(states);
	if (words[TESS_TABLE_SUM_WORDS] == 0)
		words[TESS_TABLE_SUM_WORDS] =
			(uint64) DatumGetPointer(datumCopy(NumericGetDatum(number), false, -1));
	else
	{
		Datum		sum = DirectFunctionCall2(numeric_add,
											  (Datum) words[TESS_TABLE_SUM_WORDS],
											  NumericGetDatum(number));

		pfree((void *) words[TESS_TABLE_SUM_WORDS]);
		words[TESS_TABLE_SUM_WORDS] = (uint64) DatumGetPointer(sum);
	}
	MemoryContextSwitchTo(old);
}

/*
 * A partial sum state of the node's own format (TessTableSumInput): its
 * words, and its rest, copied out to a place of its own in the current
 * context, or 0 without one.
 */
static void
sum_state_read(Datum value, uint64 *words, Datum *rest)
{
	bytea	   *bytes = DatumGetByteaPP(value);
	const char *data = VARDATA_ANY(bytes);
	Size		len = VARSIZE_ANY_EXHDR(bytes);
	uint32		tag;

	if (len >= TESS_TABLE_SUM_STATE_BYTES)
		memcpy(&tag, data, sizeof(tag));
	if (len < TESS_TABLE_SUM_STATE_BYTES || tag != TESS_TABLE_SUM_STATE_TAG)
		elog(ERROR, "TessAgg received a partial sum state of another format");
	memcpy(words, data + sizeof(tag), sizeof(uint64) * TESS_TABLE_SUM_WORDS);
	*rest = (Datum) 0;
	if (len > TESS_TABLE_SUM_STATE_BYTES)
	{
		char	   *copy = palloc(len - TESS_TABLE_SUM_STATE_BYTES);

		memcpy(copy, data + TESS_TABLE_SUM_STATE_BYTES, len - TESS_TABLE_SUM_STATE_BYTES);
		*rest = PointerGetDatum(copy);
	}
}

/*
 * A partial state the kernels left to a final grouping's sum state, merged
 * by the core's means: one with a numeric rest, or one whose sum would
 * take the group's past its bound. Its flags and its count go into the
 * words, its sum at its scale and its rest into the group's rest.
 */
static void
sum_state_merge_rest(TessAggState *state, const GenericAgg *generic, int slot, int row,
					 MemoryContext states)
{
	uint64	   *words = (uint64 *) state->payloads[row] + slot;
	Datum		value = generic->columns[0].values[row];
	uint64		theirs[TESS_TABLE_SUM_WORDS];
	Datum		rest = (Datum) 0;
	Datum		sum;
	MemoryContext old =
		MemoryContextSwitchTo(state->css.ss.ps.ps_ExprContext->ecxt_per_tuple_memory);

	if (generic->sum_pair)
	{
		ArrayType  *pair = DatumGetArrayTypeP(value);
		const int64 *items = (const int64 *) ARR_DATA_PTR(pair);

		if (ARR_NDIM(pair) != 1 || ARR_HASNULL(pair) || ARR_ELEMTYPE(pair) != INT8OID ||
			ARR_DIMS(pair)[0] != 2)
			elog(ERROR, "TessAgg received a partial average of another format");
		theirs[0] = (uint64) items[1];
		theirs[1] = items[1] < 0 ? PG_UINT64_MAX : 0;
		theirs[2] = (uint64) items[0];
		theirs[3] = 0;
	}
	else
		sum_state_read(value, theirs, &rest);
	words[3] |= theirs[3] & (TESS_TABLE_SUM_NAN | TESS_TABLE_SUM_POSITIVE_INFINITY |
							 TESS_TABLE_SUM_NEGATIVE_INFINITY);
	words[2] = sum_count(words[2], theirs[2]);
	sum = fast_numeric((int128) (((uint128) theirs[1] << 64) | theirs[0]),
					   (int) (theirs[3] & TESS_TABLE_SUM_SCALE_MASK));
	if (rest != (Datum) 0)
		sum = DirectFunctionCall2(numeric_add, sum, rest);
	MemoryContextSwitchTo(states);
	if (words[TESS_TABLE_SUM_WORDS] == 0)
		words[TESS_TABLE_SUM_WORDS] = (uint64) DatumGetPointer(datumCopy(sum, false, -1));
	else
	{
		Datum		total = DirectFunctionCall2(numeric_add,
												(Datum) words[TESS_TABLE_SUM_WORDS], sum);

		pfree((void *) words[TESS_TABLE_SUM_WORDS]);
		words[TESS_TABLE_SUM_WORDS] = (uint64) DatumGetPointer(total);
	}
	MemoryContextSwitchTo(old);
}

/*
 * The participants' partial states of the node's own format (fast_partial)
 * in a batch, into a plain final aggregation's state: the kernels merge
 * the sums and counts (fast_sum), the sums at the larger of the scales;
 * a state they leave, one with a rest or one the sum refuses at its bound,
 * goes to the rest here, its count added, its sum at its own scale (the
 * rest's display scale keeps it) and its rest. A grouping's sum state
 * (Greengage's stages of a DISTINCT aggregate) marks NaN and the
 * infinities by bits and does not count them: each goes to the rest as
 * its numeric, and the count takes one, so that an average divides it
 * by no zero.
 */
void
agg_fast_merge(TessAggState *state, GenericAgg *generic, const TessDatumColumn *column,
			   const TessRowMask *rows)
{
	MemoryContext states = state->generic_agg->curaggcontext->ecxt_per_tuple_memory;
	MemoryContext old =
		MemoryContextSwitchTo(state->css.ss.ps.ps_ExprContext->ecxt_per_tuple_memory);
	TessRowMask rest;
	int			row = -1;

	generic->columns[0] = *column;
	rest = fast_sum(generic, rows, states);
	while ((row = tess_row_mask_next(&rest, row)) >= 0)
	{
		const uint64 specials = TESS_TABLE_SUM_NAN | TESS_TABLE_SUM_POSITIVE_INFINITY |
			TESS_TABLE_SUM_NEGATIVE_INFINITY;
		uint64		words[TESS_TABLE_SUM_WORDS];
		Datum		numeric_rest;
		FastState  *fast;
		int			scale;

		sum_state_read(column->values[row], words, &numeric_rest);
		scale = (int) (words[3] & TESS_TABLE_SUM_SCALE_MASK);
		if ((words[3] & ~(TESS_TABLE_SUM_SCALE_MASK | specials)) != 0 ||
			scale > TESS_DECIMAL_DIGITS)
			elog(ERROR, "TessAgg received a partial sum state of another format");
		if (generic->state_null)
		{
			generic->state = PointerGetDatum(MemoryContextAllocZero(states, sizeof(FastState)));
			generic->state_null = false;
		}
		fast = (FastState *) DatumGetPointer(generic->state);
		fast->count = (int64) sum_count((uint64) fast->count, words[2]);
		fast_rest(fast, fast_numeric((int128) (((uint128) words[1] << 64) | words[0]), scale),
				  states);
		if (numeric_rest != (Datum) 0)
			fast_rest(fast, numeric_rest, states);
		if ((words[3] & specials) != 0)
			fast->count = (int64) sum_count((uint64) fast->count, 1);
		if ((words[3] & TESS_TABLE_SUM_NAN) != 0)
			fast_rest(fast, sum_state_special("NaN"), states);
		if ((words[3] & TESS_TABLE_SUM_POSITIVE_INFINITY) != 0)
			fast_rest(fast, sum_state_special("Infinity"), states);
		if ((words[3] & TESS_TABLE_SUM_NEGATIVE_INFINITY) != 0)
			fast_rest(fast, sum_state_special("-Infinity"), states);
	}
	MemoryContextSwitchTo(old);
}

/*
 * The rows of a batch into the groups' sum states of the aggregates at
 * indexes, words of their records: the kernels fold what they can, the
 * record found once a row for all of them (tess_table_accumulate_sums),
 * and leave the rest here (sum_state_rest; a final grouping's partial
 * states of the node's format or avg's pairs, sum_state_merge_rest). A new group's words are zeros, the empty
 * state.
 */
void
agg_sum_states_accumulate(TessAggState *state, int nsums, const int *indexes,
					  const TessRowMask *rows)
{
	MemoryContext states = state->generic_agg->curaggcontext->ecxt_per_tuple_memory;
	int			nwords = tess_row_mask_word_count(rows->nrows);

	for (int first = 0; first < nsums; first += TESS_TABLE_MAX_SUMS)
	{
		int			count = Min(nsums - first, TESS_TABLE_MAX_SUMS);
		TessTableSumArg args[TESS_TABLE_MAX_SUMS];
		TessRowMask rests[TESS_TABLE_MAX_SUMS];

		for (int sum = 0; sum < count; sum++)
		{
			AggValue   *value = &state->values[indexes[first + sum]];

			rests[sum] = (TessRowMask) {rows->nrows, state->sum_rest_bits + sum * nwords};
			memset(rests[sum].bits, 0, sizeof(uint64) * nwords);
			args[sum] = (TessTableSumArg) {
				.kind = value->generic->sum_input,
				.column = &value->generic->columns[0],
				.value_at = sizeof(uint64) * value->slot,
				.rest = &rests[sum],
			};
		}
		check(state, state->kernels->table_accumulate_sums(&state->table, state->offsets, rows,
														   count, args, &state->status));
		for (int sum = 0; sum < count; sum++)
		{
			AggValue   *value = &state->values[indexes[first + sum]];
			int			row = -1;

			agg_record_payloads(state, state->offsets, &rests[sum], state->payloads);
			while ((row = tess_row_mask_next(&rests[sum], row)) >= 0)
			{
				if (value->generic->sum_input == TESS_TABLE_SUM_OF_STATE ||
					value->generic->sum_input == TESS_TABLE_SUM_OF_PAIR)
					sum_state_merge_rest(state, value->generic, value->slot, row, states);
				else
					sum_state_rest(state, value->generic, value->slot, row, states);
			}
		}
	}
}

/*
 * A group's sum or average from its sum state, as the core's numeric_sum,
 * numeric_avg, numeric_poly_sum, numeric_poly_avg and int8_avg finish
 * theirs: NULL without a value, NaN after NaN or both infinities, an
 * infinity after one, else the sum at its scale plus the rest, the
 * average that divided by the count; sum(int2)'s int8 (fast_int8).
 */
Datum
agg_sum_state_value(const GenericAgg *generic, const uint64 *words, bool *isnull)
{
	uint64		flags = words[3];
	int64		count = (int64) words[2];
	int128		value = (int128) (((uint128) words[1] << 64) | words[0]);
	Datum		sum;

	*isnull = false;
	if ((flags & TESS_TABLE_SUM_NAN) != 0 ||
		((flags & TESS_TABLE_SUM_POSITIVE_INFINITY) != 0 &&
		 (flags & TESS_TABLE_SUM_NEGATIVE_INFINITY) != 0))
		return sum_state_special("NaN");
	if ((flags & TESS_TABLE_SUM_POSITIVE_INFINITY) != 0)
		return sum_state_special("Infinity");
	if ((flags & TESS_TABLE_SUM_NEGATIVE_INFINITY) != 0)
		return sum_state_special("-Infinity");
	if (count == 0)
	{
		*isnull = true;
		return (Datum) 0;
	}
	if (generic->fast_int8_result)
		return fast_int8(value, (Datum) words[TESS_TABLE_SUM_WORDS]);
	sum = fast_numeric(value, (int) (flags & TESS_TABLE_SUM_SCALE_MASK));
	if (words[TESS_TABLE_SUM_WORDS] != 0)
		sum = DirectFunctionCall2(numeric_add, (Datum) words[TESS_TABLE_SUM_WORDS], sum);
	if (generic->fast == FAST_SUM)
		return sum;
	return DirectFunctionCall2(numeric_div, sum, NumericGetDatum(int64_to_numeric(count)));
}

/*
 * The sum of the integers of a sum state and their count, for the outputs
 * derived from it (agg_derive): of a group's words, or of the state
 * without GROUP BY, nothing for an empty one.
 */
void
agg_sum_state_sum(const uint64 *words, AggSum *sum)
{
	uint64		flags = words[3];

	sum->sum = (int128) (((uint128) words[1] << 64) | words[0]);
	sum->scale = (int) (flags & TESS_TABLE_SUM_SCALE_MASK);
	sum->rest = (Datum) words[TESS_TABLE_SUM_WORDS];
	sum->count = (int64) words[2];
	/* NaN and the infinities in the flags, as the rest numeric_add keeps. */
	if ((flags & TESS_TABLE_SUM_NAN) != 0 ||
		((flags & TESS_TABLE_SUM_POSITIVE_INFINITY) != 0 &&
		 (flags & TESS_TABLE_SUM_NEGATIVE_INFINITY) != 0))
		sum->rest = sum_state_special("NaN");
	else if ((flags & TESS_TABLE_SUM_POSITIVE_INFINITY) != 0)
		sum->rest = sum_state_special("Infinity");
	else if ((flags & TESS_TABLE_SUM_NEGATIVE_INFINITY) != 0)
		sum->rest = sum_state_special("-Infinity");
}

void
agg_fast_sum(const GenericAgg *generic, AggSum *sum)
{
	const FastState *fast = (const FastState *) DatumGetPointer(generic->state);

	*sum = (AggSum)
	{
		0
	};
	if (generic->state_null)
		return;
	sum->sum = fast->sum;
	sum->scale = fast->scale;
	sum->rest = fast->has_rest ? fast->rest : (Datum) 0;
	sum->count = fast->count;
}

/*
 * A group's sum state as its partial value, for the node's final grouping
 * (TessTableSumInput): the node's own bytea of the tag, the words and the
 * rest, NULL for the empty state; for avg of integer or smallint, the
 * core's int8[] of the count and the sum, whose int8 wraps as the core's
 * transition's (no rest: an integer is always a decimal the sum takes);
 * for sum(int2), the core's int8 (fast_int8), NULL without a value.
 */
Datum
agg_sum_state_partial(const GenericAgg *generic, const uint64 *words, bool *isnull)
{
	const struct varlena *rest = (const struct varlena *) words[TESS_TABLE_SUM_WORDS];

	*isnull = false;
	if (generic->sum_pair)
	{
		Datum		pair[2] = {Int64GetDatum((int64) words[2]), Int64GetDatum((int64) words[0])};

		return PointerGetDatum(construct_array(pair, 2, INT8OID, sizeof(int64),
											   FLOAT8PASSBYVAL, TYPALIGN_DOUBLE));
	}
	if (generic->fast_int8_result)
	{
		*isnull = words[2] == 0;
		return *isnull ? (Datum) 0 :
			fast_int8((int128) (((uint128) words[1] << 64) | words[0]),
					  (Datum) words[TESS_TABLE_SUM_WORDS]);
	}
	if (rest == NULL && (words[0] | words[1] | words[2] | words[3]) == 0)
	{
		*isnull = true;
		return (Datum) 0;
	}
	return sum_state_bytes(words, rest);
}
#endif

#ifdef HAVE_INT128
/* The numeric of a group's extreme state that is not empty. */
static Datum
extreme_state_numeric(const uint64 *words)
{
	switch ((words[1] & TESS_TABLE_EXTREME_KIND_MASK) >> TESS_TABLE_EXTREME_KIND_SHIFT)
	{
		case TESS_TABLE_EXTREME_DECIMAL:
			return NumericGetDatum(int64_div_fast_to_numeric((int64) words[0],
															 (int) (words[1] & TESS_TABLE_EXTREME_SCALE_MASK)));
		case TESS_TABLE_EXTREME_NAN:
			return sum_state_special("NaN");
		case TESS_TABLE_EXTREME_POSITIVE_INFINITY:
			return sum_state_special("Infinity");
		case TESS_TABLE_EXTREME_NEGATIVE_INFINITY:
			return sum_state_special("-Infinity");
		default:
			return (Datum) words[2];
	}
}

/*
 * A row the kernels left to a group's extreme state, by numeric_cmp: a
 * value that beats the extreme or equals it takes its place, as a
 * decimal (fast_read), NaN or an infinity, or else as a copy in the
 * states' context whose address is the state's last word, the copy it
 * had freed. The state is no longer pending.
 */
static void
extreme_state_rest(TessAggState *state, const GenericAgg *generic, int slot, int row,
				   MemoryContext states)
{
	uint64	   *words = (uint64 *) state->payloads[row] + slot;
	const uint64 *side = tess_column_decimal_rows(&generic->columns[0]);
	Datum		value = fast_row_numeric(generic, row);
	Numeric		number;
	FastDecimal decimal;
	uint64		kind;

	words[1] &= ~TESS_TABLE_EXTREME_PENDING;
	if ((words[1] & TESS_TABLE_EXTREME_KIND_MASK) != 0)
	{
		int			cmp = DatumGetInt32(DirectFunctionCall2(numeric_cmp, value,
															extreme_state_numeric(words)));

		if (generic->fast == FAST_MAX ? cmp < 0 : cmp > 0)
			return;
	}
	if (fast_row_decimal(generic, side != NULL ? side[row / 64] : 0,
						 generic->decimal_bits[row / 64], row, &decimal))
	{
		words[0] = (uint64) decimal.value;
		words[1] = (uint64) decimal.scale |
			(uint64) TESS_TABLE_EXTREME_DECIMAL << TESS_TABLE_EXTREME_KIND_SHIFT;
		return;
	}
	number = DatumGetNumeric(value);
	if (numeric_is_nan(number))
		kind = TESS_TABLE_EXTREME_NAN;
	else if (numeric_is_inf(number))
		kind = DatumGetInt32(DirectFunctionCall2(numeric_cmp, value,
												 NumericGetDatum(int64_to_numeric(0)))) > 0 ?
			TESS_TABLE_EXTREME_POSITIVE_INFINITY : TESS_TABLE_EXTREME_NEGATIVE_INFINITY;
	else
	{
		MemoryContext old = MemoryContextSwitchTo(states);

		if (words[2] != 0)
			pfree((void *) words[2]);
		words[2] = (uint64) pg_detoast_datum_copy((struct varlena *) DatumGetPointer(value));
		MemoryContextSwitchTo(old);
		kind = TESS_TABLE_EXTREME_NUMERIC;
	}
	words[0] = 0;
	words[1] = kind << TESS_TABLE_EXTREME_KIND_SHIFT;
}

/*
 * The rows of a batch into the groups' extreme states of a min or max of
 * numeric, words of their records: the kernels offer the rows in order
 * (tess_table_accumulate_extremes) and leave the rest here, in order too,
 * their decimals read once (fast_read). A new group's words are zeros, the
 * empty state.
 */
static void
extreme_states_accumulate(TessAggState *state, int index, const TessRowMask *rows)
{
	GenericAgg *generic = state->values[index].generic;
	int			slot = state->values[index].slot;
	MemoryContext states = state->generic_agg->curaggcontext->ecxt_per_tuple_memory;
	MemoryContext old =
		MemoryContextSwitchTo(state->css.ss.ps.ps_ExprContext->ecxt_per_tuple_memory);
	TessRowMask rest = {rows->nrows, NULL};
	int			row = -1;

	fast_scratch(generic, rows->nrows);
	rest.bits = generic->decimal_rest;
	/* An output mask comes clean, as fast_sum's. */
	memset(rest.bits, 0, sizeof(uint64) * tess_row_mask_word_count(rows->nrows));
	check(state, state->kernels->table_accumulate_extremes(&state->table, state->offsets, rows,
															&generic->columns[0],
															sizeof(uint64) * slot,
															generic->fast == FAST_MAX, &rest,
															&state->status));
	fast_read(generic, &rest);
	agg_record_payloads(state, state->offsets, &rest, state->payloads);
	while ((row = tess_row_mask_next(&rest, row)) >= 0)
		extreme_state_rest(state, generic, slot, row, states);
	MemoryContextSwitchTo(old);
}

/* A group's min or max of numeric from its extreme state: NULL when empty. */
Datum
agg_extreme_state_value(const uint64 *words, bool *isnull)
{
	*isnull = (words[1] & TESS_TABLE_EXTREME_KIND_MASK) == 0;
	return *isnull ? (Datum) 0 : extreme_state_numeric(words);
}
#endif

/*
 * The groups' states of a generic aggregate over the rows of a batch:
 * the groups the batch inserted start from the initial value; then, row
 * by row, as rows of one group may follow one another, the state is read
 * from the group's record, advanced and written back, with the
 * aggregate's flag bit set while it is not NULL.
 */
void
agg_generic_group_accumulate(TessAggState *state, int index, const TessRowMask *rows,
						 const TessRowMask *inserted)
{
	GenericAgg *generic = state->values[index].generic;
	int			slot = state->values[index].slot;
	MemoryContext states = state->generic_agg->curaggcontext->ecxt_per_tuple_memory;
	MemoryContext temporary = state->css.ss.ps.ps_ExprContext->ecxt_per_tuple_memory;
	MemoryContext old;
	/* The state's flag, in the word of its 64. */
	int			word = index / 64;
	uint64		bit = UINT64CONST(1) << (index % 64);
	int			row = -1;

#ifdef HAVE_INT128
	if (generic->sum_state)
	{
		agg_sum_states_accumulate(state, 1, &index, rows);
		return;
	}
	if (generic->extreme_state)
	{
		extreme_states_accumulate(state, index, rows);
		return;
	}
#endif
	old = MemoryContextSwitchTo(states);

	agg_record_payloads(state, state->offsets, inserted, state->payloads);
	while ((row = tess_row_mask_next(inserted, row)) >= 0)
	{
		uint64	   *payload = (uint64 *) state->payloads[row];

		payload[slot] = generic->init_null ? 0 :
			(uint64) datumCopy(generic->init, generic->transbyval, generic->translen);
		payload[word] = generic->init_null ? payload[word] & ~bit : payload[word] | bit;
	}
	MemoryContextSwitchTo(temporary);
	row = -1;
	agg_record_payloads(state, state->offsets, rows, state->payloads);
	while ((row = tess_row_mask_next(rows, row)) >= 0)
	{
		uint64	   *payload = (uint64 *) state->payloads[row];

		generic->state = (Datum) payload[slot];
		generic->state_null = (payload[word] & bit) == 0;
#ifdef HAVE_INT128
		if (generic->fast != FAST_NONE)
			fast_advance(generic, row, states);
		else
#endif
		if (generic->merge)
			agg_generic_combine(state, generic, generic->columns[0].values[row],
								generic->columns[0].isnull[row]);
		else
			generic_advance(generic, row, states, temporary);
		payload[slot] = generic->state_null ? 0 : (uint64) generic->state;
		payload[word] = generic->state_null ? payload[word] & ~bit : payload[word] | bit;
	}
	MemoryContextSwitchTo(old);
}

/*
 * The aggregate's value: the final function over the state (with NULL
 * for the extra arguments it asks for), or, in a partial plan, the
 * state serialized, or the state itself.
 */
Datum
agg_generic_value(GenericAgg *generic, bool *isnull)
{
	FunctionCallInfo call;
	Datum		result;

#ifdef HAVE_INT128
	if (generic->fast != FAST_NONE)
		return generic->partial ? fast_partial(generic, isnull) : fast_value(generic, isnull);
#endif

	if (generic->has_serial)
	{
		if (generic->state_null)
		{
			*isnull = true;
			return (Datum) 0;
		}
		call = generic->serial_call;
		call->args[0].value = generic->state;
		call->args[0].isnull = false;
	}
	else if (generic->has_final)
	{
		if (generic->finalfn.fn_strict && generic->state_null)
		{
			*isnull = true;
			return (Datum) 0;
		}
		call = generic->final_call;
		call->args[0].value = generic->state;
		call->args[0].isnull = generic->state_null;
		for (int arg = 1; arg < generic->final_nargs; arg++)
		{
			call->args[arg].value = (Datum) 0;
			call->args[arg].isnull = true;
		}
	}
	else
	{
		*isnull = generic->state_null;
		return generic->state;
	}
	call->isnull = false;
	result = FunctionCallInvoke(call);
	*isnull = call->isnull;
	return result;
}

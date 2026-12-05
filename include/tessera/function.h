/* Batch implementations of PostgreSQL functions, found by function OID. */
#ifndef TESSERA_FUNCTION_H
#define TESSERA_FUNCTION_H

#include "postgres.h"

#include "tessera/abi.h"
#include "tessera/batch.h"
#include "tessera/row_mask.h"
#include "tessera/status.h"

#define TESS_FUNCTION_ABI_VERSION 0
#define TESS_FUNCTION_REGISTRY_OPS_ABI_VERSION 0

/*
 * A TessFunction describes a batch implementation of one PostgreSQL function
 * (pg_proc), identified by its OID: the implementation returns the same
 * values and raises the same errors as the function on every input, so a
 * consumer may evaluate a FuncExpr or an OpExpr's function with it over a
 * whole batch instead of calling the function per row. The argument and
 * result types are those of the function in the catalog; the description
 * does not repeat them. See docs/function.md.
 *
 * The description is independent of the argument types: int4 kernels are
 * registered by the module that links the Rust kernels, and implementations
 * for other types, or from other extensions, use the same structure.
 */

/* What an implementation produces. */
typedef enum TessFunctionKind
{
	/* A boolean: keeps in the call's rows the selected rows where it is true. */
	TESS_FUNCTION_PREDICATE = 0,
	/* A column of the function's result type with a non-NULL mask. */
	TESS_FUNCTION_VALUE = 1,
	/*
	 * A partial aggregate over the selected rows of one batch: one value of
	 * the aggregate's transition type, or NULL without a contributing row.
	 * The consumer combines the partials of the batches; strict means that
	 * NULL rows are left out, as with a strict transition function.
	 */
	TESS_FUNCTION_AGGREGATE = 2,
	/*
	 * No implementation of its own: for every input the function returns
	 * and raises what the function equivalent returns and raises over the
	 * arguments cast by arg_casts, which the consumer compiles instead.
	 * Such as int48pl(a, b), which is int8pl(int8(a), b).
	 */
	TESS_FUNCTION_EQUIVALENT = 3
} TessFunctionKind;

/* How a VALUE implementation stores its result column. */
typedef enum TessResultFormat
{
	/* One Datum per row; by-reference values are allocated in the call's context. */
	TESS_RESULT_DATUM = 0,
	/* One int32 per row, for int4-compatible result types. */
	TESS_RESULT_INT32 = 1
} TessResultFormat;

/* A NULL argument yields NULL (a false predicate); required in this version. */
#define TESS_FUNCTION_STRICT 0x1
/* The input collation does not affect the result. */
#define TESS_FUNCTION_COLLATION_INSENSITIVE 0x2
/*
 * Every combination of column and scalar arguments is accepted. Without it,
 * args[0] is the only column and the others are scalars; a consumer moves the
 * column first through the operator's commutator from the catalog.
 */
#define TESS_FUNCTION_ANY_SHAPE 0x4
/*
 * The result is the function's under a deterministic input collation, where
 * equal strings are equal bytes (texteq, LIKE): a consumer uses the
 * implementation only then, and leaves another collation to the executor.
 */
#define TESS_FUNCTION_DETERMINISTIC_COLLATION 0x8
/*
 * A numeric function that reads the decimals of its column arguments
 * (TessDatumColumn) and, a VALUE, writes decimals where the call asks
 * (TessFunctionCall.decimal_rows).
 */
#define TESS_FUNCTION_DECIMALS 0x10
/*
 * A function that reads its string arguments in the bytes form
 * (TessBytesColumn, tessera/batch.h): a consumer may give a column its
 * input offers so with the argument's column NULL and its pointer in
 * TessFunctionCall.bytes set. Without the flag, a function gets Datums.
 */
#define TESS_FUNCTION_BYTES 0x20
/*
 * A VALUE whose result is an array of one dimension and that takes at most
 * five arguments of its own, one fewer than the calls the expression
 * compiler takes: it also computes the subscript (f(args))[n], a call
 * whose last argument, after its own, is n, a scalar of int4. It then
 * writes, in its result_format, the element of the array's element type
 * that the core's subscript gives, NULL outside the array's bounds. It
 * tells the two forms by the call's nargs. A consumer gives it so only a
 * subscript by a constant int4 that is not NULL, never a slice, more than
 * one subscript or an assignment.
 */
#define TESS_FUNCTION_SUBSCRIPT 0x40

/* The most arguments an equivalent's casts describe. */
#define TESS_FUNCTION_MAX_ARGS 2

/* One argument of a call: a column of the batch or a scalar. */
typedef struct TessFunctionArg
{
	Size		struct_size;
	/* The column, or NULL for a scalar. */
	const TessDatumColumn *column;
	/* The readiness of the column (see tessera/kernels.h); NULL when whole. */
	const TessRowMask *prepared;
	/* The scalar when column is NULL; never NULL: the consumer folds those. */
	Datum		scalar;
} TessFunctionArg;

#define TESS_FUNCTION_ARG_MIN_SIZE \
	TESS_ABI_SIZE_INCLUDING_FIELD(TessFunctionArg, scalar)

typedef struct TessFunction TessFunction;

/*
 * One evaluation over a batch. The consumer fills every field it uses and
 * initializes struct_size; the implementation reads the arguments and
 * writes the outputs of its kind. After a failure the mutable outputs are
 * unspecified; results are complete only on TESS_OK. An AGGREGATE takes no
 * argument (count(*)) or one column, writes its partial as one Datum into
 * values, and sets the only bit of non_nulls, a mask of one row, when the
 * partial is not NULL.
 */
typedef struct TessFunctionCall
{
	Size		struct_size;
	const TessFunction *function;
	int			nargs;
	const TessFunctionArg *args;
	Oid			inputcollid;
	/* The selected rows; a PREDICATE narrows the mask in place. */
	TessRowMask *rows;
	/*
	 * VALUE: the result array in the function's format, one slot per batch
	 * row. AGGREGATE: one Datum, the partial.
	 */
	void	   *values;
	/*
	 * VALUE: the rows whose result was written and is non-NULL. AGGREGATE: a
	 * mask of one row, set when the partial is not NULL.
	 */
	TessRowMask *non_nulls;
	/*
	 * VALUE with TESS_RESULT_DATUM: where by-reference results are
	 * allocated. It lives until the consumer is done with the results (the
	 * expression compiler resets it at the next batch), so scratch the
	 * implementation allocates there, or anywhere, it frees itself.
	 */
	MemoryContext context;
	/* Filled on failure, as by the kernels. */
	TessStatus *status;
	/*
	 * VALUE of TESS_FUNCTION_DECIMALS, when not NULL: the rows whose result
	 * the function wrote as a decimal, an int64 of result_scale in values
	 * (TessDatumColumn), the others as numerics; the caller clears it.
	 */
	TessRowMask *decimal_rows;
	int			result_scale;
	/*
	 * A function of TESS_FUNCTION_BYTES finds this field by struct_size:
	 * NULL, or nargs pointers, one an argument, set for an argument whose
	 * column the consumer gives in the bytes form, with the argument's
	 * column NULL, and NULL for every other argument. The bytes form lives
	 * as long as the batch it comes from, at least for the call.
	 */
	const TessBytesColumn *const *bytes;
} TessFunctionCall;

#define TESS_FUNCTION_CALL_MIN_SIZE \
	TESS_ABI_SIZE_INCLUDING_FIELD(TessFunctionCall, status)
#define TESS_FUNCTION_CALL_DECIMALS_SIZE \
	TESS_ABI_SIZE_INCLUDING_FIELD(TessFunctionCall, result_scale)
#define TESS_FUNCTION_CALL_BYTES_SIZE \
	TESS_ABI_SIZE_INCLUDING_FIELD(TessFunctionCall, bytes)

/*
 * The column in the bytes form of argument arg of a call, or NULL: none
 * given, or a call of a consumer that knows no field bytes.
 */
static inline const TessBytesColumn *
tess_function_bytes_arg(const TessFunctionCall *call, int arg)
{
	if (call->struct_size < TESS_FUNCTION_CALL_BYTES_SIZE || call->bytes == NULL)
		return NULL;
	return call->bytes[arg];
}

/*
 * The description of one implementation. The provider owns it and keeps it
 * valid and unchanged from registration until removal; the registry stores
 * the pointer without copying.
 */
struct TessFunction
{
	uint32		abi_version;
	Size		struct_size;
	/* The pg_proc function this implementation is equivalent to; an aggregate's aggfnoid. */
	Oid			funcid;
	TessFunctionKind kind;
	TessResultFormat result_format;
	/* TESS_FUNCTION_* flags. */
	uint32		flags;
	/*
	 * Evaluate one call; returns the code also stored in the call's status.
	 * It may also raise ERROR, as the function it implements does on the
	 * same input: a consumer treats it as a call that may raise. NULL for an
	 * EQUIVALENT.
	 */
	TessStatusCode (*evaluate) (TessFunctionCall *call);
	/* EQUIVALENT: the function the consumer calls instead, by OID. */
	Oid			equivalent;
	/*
	 * EQUIVALENT: per argument, the OID of a one-argument cast applied to it
	 * first, or InvalidOid to pass it as it is.
	 */
	Oid			arg_casts[TESS_FUNCTION_MAX_ARGS];
};

#define TESS_FUNCTION_MIN_SIZE \
	TESS_ABI_SIZE_INCLUDING_FIELD(TessFunction, evaluate)
#define TESS_FUNCTION_EQUIVALENT_MIN_SIZE \
	TESS_ABI_SIZE_INCLUDING_FIELD(TessFunction, arg_casts)

/* The registry of batch implementations, keyed by function OID. */
typedef struct TessFunctionRegistryOps
{
	uint32		abi_version;
	Size		struct_size;
	/*
	 * Register without copying. Repeating the same registration is safe;
	 * another description for the same function is an error, as is an
	 * invalid description.
	 */
	void		(*add) (const TessFunction *function);
	/*
	 * Unregister this exact description without freeing it or waiting for
	 * users. NULL and repeated calls for an object that is still alive are
	 * safe.
	 */
	void		(*remove) (const TessFunction *function);
	/*
	 * The implementation of the function with this OID, or NULL. The
	 * borrowed pointer does not extend the description's lifetime and must
	 * not be used after remove. The consumer must not modify or free it.
	 */
	const TessFunction *(*find) (Oid funcid);
} TessFunctionRegistryOps;

#define TESS_FUNCTION_REGISTRY_OPS_MIN_SIZE \
	TESS_ABI_SIZE_INCLUDING_FIELD(TessFunctionRegistryOps, find)

#endif							/* TESSERA_FUNCTION_H */

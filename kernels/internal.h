/* Definitions shared within the tessera_kernels module. */
#ifndef TESSERA_KERNELS_INTERNAL_H
#define TESSERA_KERNELS_INTERNAL_H

#include "fmgr.h"
#include "varatt.h"

#include "tessera/function.h"
#include "tessera/kernel_ops.h"
#include "tessera/row_mask.h"
#include "tessera/text.h"

/* The entry points of the linked Rust kernels, installed in the bridge. */
extern const TessKernelOps tess_kernel_ops;

/*
 * The text, regexp_replace, date, numeric and float functions (text.c,
 * regexp.c, date.c, numeric.c, float.c), registered with the others.
 */
struct TessFunctionRegistryOps;
extern void tess_register_text_functions(const struct TessFunctionRegistryOps *functions);
extern void tess_register_regexp_functions(const struct TessFunctionRegistryOps *functions);
extern void tess_register_date_functions(const struct TessFunctionRegistryOps *functions);
extern void tess_register_numeric_functions(const struct TessFunctionRegistryOps *functions);
extern void tess_register_float_functions(const struct TessFunctionRegistryOps *functions);

/* A numeric of an integer: a small one from the process's cache, else made in context. */
extern struct NumericData *tess_numeric_from_int64(int64 value, MemoryContext context);

/*
 * The numerics of the rows of write, each an int64 in values at its scale
 * in scales, replacing it: a small integer from the cache, the others
 * written by the kernels into one block of context; write is narrowed to
 * the rows the kernels wrote.
 */
extern TessStatusCode tess_numeric_results(MemoryContext context, Datum *values,
										   const uint8 *scales, TessRowMask *write,
										   TessStatus *status);

/*
 * Fail a call with code, sqlstate and message in its status, before any
 * kernel runs or for a check of the module's own after one; a NULL call or
 * a NULL or undersized status is left alone. Returns code.
 */
static inline TessStatusCode
tess_call_fail(TessFunctionCall *call, TessStatusCode code,
			   const char *sqlstate, const char *message)
{
	if (call != NULL && call->status != NULL &&
		call->status->struct_size >= TESS_STATUS_MIN_SIZE)
	{
		call->status->code = code;
		strlcpy(call->status->sqlstate, sqlstate, sizeof(call->status->sqlstate));
		strlcpy(call->status->message, message, sizeof(call->status->message));
	}
	return code;
}

/* Fail a call with an invalid argument, XX000. */
static inline TessStatusCode
tess_call_invalid(TessFunctionCall *call, const char *message)
{
	return tess_call_fail(call, TESS_ERROR_INVALID_ARGUMENT, "XX000", message);
}

/*
 * Scratch space of a call: local, a buffer of the caller's stack frame,
 * when size fits in it, else memory of the current context; release frees
 * only the latter.
 */
static inline void *
tess_scratch_alloc(Size size, void *local, Size local_size)
{
	return size <= local_size ? local : palloc(size);
}

static inline void
tess_scratch_release(void *pointer, void *local)
{
	if (pointer != local)
		pfree(pointer);
}

/* An empty mask of nrows rows over the local words, or allocated ones past them. */
static inline TessRowMask
tess_scratch_mask(uint64 *local, Size local_size, int nrows)
{
	int			nwords = tess_row_mask_word_count(nrows);
	uint64	   *words = tess_scratch_alloc(sizeof(uint64) * nwords, local, local_size);

	/* A batch is a word or a few: no call to memset. */
	for (int word = 0; word < nwords; word++)
		words[word] = 0;
	return (TessRowMask) {nrows, words};
}

/*
 * The strings of the text functions (text.c), shared with regexp_replace
 * (regexp.c).
 *
 * A string's bytes: in place, or of a detoasted copy when compressed or
 * external, which the caller frees after the row (tess_string_free): the
 * call's context lives as long as the expression.
 */
static inline struct varlena *
tess_string_bytes(Datum value, const char **data, int *len)
{
	struct varlena *string = (struct varlena *) DatumGetPointer(value);
	struct varlena *copy = NULL;

	if (VARATT_IS_COMPRESSED(string) || VARATT_IS_EXTERNAL(string))
		string = copy = pg_detoast_datum_packed(string);
	*data = VARDATA_ANY(string);
	*len = VARSIZE_ANY_EXHDR(string);
	return copy;
}

static inline void
tess_string_free(struct varlena *copy)
{
	if (copy != NULL)
		pfree(copy);
}

/* Whether argument arg of a call is a column: of Datums or in the bytes form. */
static inline bool
tess_text_is_column(const TessFunctionCall *call, int arg)
{
	return call->args[arg].column != NULL || tess_function_bytes_arg(call, arg) != NULL;
}

/* A column argument as the kernels take it: its Datums or its bytes form. */
static inline TessTextArg
tess_text_column(const TessFunctionCall *call, int arg)
{
	if (call->args[arg].column != NULL)
		return (TessTextArg) {.column = call->args[arg].column};
	return (TessTextArg) {.bytes = tess_function_bytes_arg(call, arg)};
}

static inline bool
tess_text_row_null(const TessTextArg *arg, int row)
{
	return arg->column != NULL ? arg->column->isnull[row] : arg->bytes->isnull[row];
}

/*
 * A row's string detoasted, as a column of that one row for the kernels,
 * with the masks of a call over it; the copy is freed by tess_one_row_free.
 */
typedef struct OneRow
{
	Datum		value;
	bool		isnull;
	uint64		selected;
	uint64		out;
	uint64		other;
	TessDatumColumn column;
	/* The column as the kernels' argument. */
	TessTextArg arg;
	TessRowMask rows;
	TessRowMask result;
	TessRowMask rest;
	struct varlena *copy;
} OneRow;

/* A row of an argument as a column of that one row (text.c). */
extern void tess_one_row_of(OneRow *one, const TessTextArg *arg, int row,
							const TessFunctionCall *call);
extern void tess_one_row_free(OneRow *one);

/* A row of a column for the core's function (text.c). */
extern Datum tess_core_value(const TessTextArg *arg, int row, const TessFunctionCall *call,
							 struct varlena **made);

/*
 * Memory for a batch's text results, carved from blocks of the call's
 * context: a palloc per row costs as much as the piece.
 */
typedef struct TextArena
{
	MemoryContext context;
	char	   *next;
	Size		left;
} TextArena;

static inline text *
tess_arena_text(TextArena *arena, const char *data, int len)
{
	Size		size = MAXALIGN(VARHDRSZ + len);
	text	   *result;

	if (size > arena->left)
	{
		Size		block = Max(size, 8192);

		arena->next = MemoryContextAlloc(arena->context, block);
		arena->left = block;
	}
	result = (text *) arena->next;
	arena->next += size;
	arena->left -= size;
	SET_VARSIZE(result, VARHDRSZ + len);
	memcpy(VARDATA(result), data, len);
	return result;
}

#endif							/* TESSERA_KERNELS_INTERNAL_H */

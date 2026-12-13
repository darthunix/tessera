/*
 * The packing of a statement's rows by column into portions for the
 * writer of crates/tessera-parquet, which the receiver of a COPY and the
 * node of a copy in parallel share: the words of the columns of types
 * passed by value, the bytes of strings in an arena, and the masks of
 * the NULL rows.
 */
#include "postgres.h"

#include "catalog/pg_type.h"
#include "fmgr.h"
#include "mb/pg_wchar.h"
#include "utils/lsyscache.h"
#include "utils/memutils.h"
#include "varatt.h"

#include "copy.h"

/* A portion ends at these rows, or before a row that would carry its
 * bytes, a word a value and the strings' bytes, past these bytes. */
#define PORTION_ROWS 8192
#define PORTION_BYTES ((size_t) 16 * 1024 * 1024)

/* A column of this base type is packed as bytes, others as words. */
bool
copy_column_bytes(Oid base)
{
	return base == TEXTOID || base == VARCHAROID || base == BYTEAOID;
}

/*
 * The portion of the columns of desc, in the current memory context:
 * rows enough that the columns' words fit in a portion's bytes.
 */
CopyPortion *
copy_portion_make(TupleDesc desc)
{
	CopyPortion *p = palloc0_object(CopyPortion);
	int			n = desc->natts;

	p->ncolumns = n;
	p->rows_cap = (uint32) Max(1, Min((size_t) PORTION_ROWS,
									  PORTION_BYTES / (sizeof(uint64_t) * Max(n, 1))));
	p->names = palloc_array(char *, Max(n, 1));
	p->columns = palloc0_array(PortionColumn, Max(n, 1));
	p->given = palloc0_array(TessParquetPortionColumn, Max(n, 1));
	p->detoasted = palloc0_array(struct varlena *, Max(n, 1));
	p->arena_context = AllocSetContextCreate(CurrentMemoryContext, "COPY TO Parquet arenas",
											 ALLOCSET_DEFAULT_SIZES);
	p->row_context = AllocSetContextCreate(CurrentMemoryContext, "COPY TO Parquet row",
										   ALLOCSET_DEFAULT_SIZES);
	for (int c = 0; c < n; c++)
	{
		Form_pg_attribute attr = TupleDescAttr(desc, c);
		int32		typmod = attr->atttypmod;
		Oid			base = getBaseTypeAndTypmod(attr->atttypid, &typmod);
		PortionColumn *col = &p->columns[c];

		p->names[c] = pstrdup(NameStr(attr->attname));
		col->bytes = copy_column_bytes(base);
		col->nulls = palloc0_array(uint64_t, (p->rows_cap + 63) / 64);
		if (col->bytes)
			col->offsets = palloc0_array(uint32, p->rows_cap + 1);
		else
			col->values = palloc_array(uint64_t, p->rows_cap);
	}
	return p;
}

/* Room for len more bytes in a column's arena. */
static void
arena_reserve(CopyPortion *p, PortionColumn *col, size_t len)
{
	size_t		need = col->arena_len + len;
	size_t		cap;

	if (need <= col->arena_cap)
		return;
	/*
	 * A portion's arena holds 16 MiB or one value, below the gigabyte; a
	 * small start keeps a portion of many columns of strings small.
	 */
	cap = Max(need, Max(col->arena_cap * 2, (size_t) 1024));
	if (cap > MaxAllocSize)
		cap = need;
	if (col->arena == NULL)
		col->arena = MemoryContextAlloc(p->arena_context, cap);
	else
		col->arena = repalloc(col->arena, cap);
	col->arena_cap = cap;
}

/*
 * Reads the slot's row, its strings detoasted, and tells whether the
 * portion must be written before it: it holds its most rows, or the row
 * would carry it past its bytes. copy_portion_add then adds that row.
 */
bool
copy_portion_full(CopyPortion *p, TupleTableSlot *slot)
{
	MemoryContext old;

	p->row_bytes = sizeof(uint64_t) * p->ncolumns;
	slot_getallattrs(slot);
	MemoryContextReset(p->row_context);
	old = MemoryContextSwitchTo(p->row_context);
	for (int c = 0; c < p->ncolumns; c++)
	{
		p->detoasted[c] = NULL;
		if (p->columns[c].bytes && !slot->tts_isnull[c])
		{
			p->detoasted[c] = pg_detoast_datum_packed((struct varlena *)
													  DatumGetPointer(slot->tts_values[c]));
			p->row_bytes += VARSIZE_ANY_EXHDR(p->detoasted[c]);
		}
	}
	MemoryContextSwitchTo(old);
	return p->rows == p->rows_cap ||
		(p->rows > 0 && p->bytes + p->row_bytes > PORTION_BYTES);
}

/* Adds the row that copy_portion_full read, to a portion that takes it. */
void
copy_portion_add(CopyPortion *p, TupleTableSlot *slot)
{
	uint32		row = p->rows;

	for (int c = 0; c < p->ncolumns; c++)
	{
		PortionColumn *col = &p->columns[c];

		if (slot->tts_isnull[c])
			col->nulls[row / 64] |= UINT64CONST(1) << (row % 64);
		if (!col->bytes)
			col->values[row] = slot->tts_isnull[c] ? 0 : (uint64_t) slot->tts_values[c];
		else
		{
			if (!slot->tts_isnull[c])
			{
				size_t		len = VARSIZE_ANY_EXHDR(p->detoasted[c]);

				/* An empty value copies nothing: the arena may not exist yet. */
				if (len > 0)
				{
					arena_reserve(p, col, len);
					memcpy(col->arena + col->arena_len, VARDATA_ANY(p->detoasted[c]), len);
					col->arena_len += len;
				}
			}
			col->offsets[row + 1] = (uint32) col->arena_len;
		}
	}
	p->rows++;
	p->bytes += p->row_bytes;
}

/* The portion's columns as the writer takes them. */
const TessParquetPortionColumn *
copy_portion_columns(CopyPortion *p)
{
	for (int c = 0; c < p->ncolumns; c++)
	{
		PortionColumn *col = &p->columns[c];
		TessParquetPortionColumn *given = &p->given[c];

		given->nulls = col->nulls;
		if (col->bytes)
		{
			given->values = NULL;
			given->arena = (const uint8 *) col->arena;
			given->arena_len = col->arena_len;
			given->offsets = col->offsets;
		}
		else
		{
			given->values = col->values;
			given->arena = NULL;
			given->arena_len = 0;
			given->offsets = NULL;
		}
	}
	return p->given;
}

/* An empty portion, once the writer took the last. */
void
copy_portion_reset(CopyPortion *p)
{
	p->rows = 0;
	p->bytes = 0;
	MemoryContextReset(p->arena_context);
	for (int c = 0; c < p->ncolumns; c++)
	{
		PortionColumn *col = &p->columns[c];

		memset(col->nulls, 0, sizeof(uint64_t) * ((p->rows_cap + 63) / 64));
		if (col->bytes)
		{
			col->offsets[0] = 0;
			col->arena = NULL;
			col->arena_len = 0;
			col->arena_cap = 0;
		}
	}
}

/*
 * The writer's columns of desc: their names in UTF-8 and their types,
 * a domain's base type for a domain.
 */
TessParquetField *
copy_fields(TupleDesc desc)
{
	TessParquetField *fields = palloc0_array(TessParquetField, Max(desc->natts, 1));

	for (int c = 0; c < desc->natts; c++)
	{
		Form_pg_attribute attr = TupleDescAttr(desc, c);
		int32		typmod = attr->atttypmod;
		Oid			base = getBaseTypeAndTypmod(attr->atttypid, &typmod);
		const char *name = NameStr(attr->attname);

		fields[c].name = pg_server_to_any(name, strlen(name), PG_UTF8);
		fields[c].name_len = strlen(fields[c].name);
		fields[c].type_oid = base;
		fields[c].typmod = typmod;
	}
	return fields;
}

/*
 * A type the writer took is one of words or one of bytes, as a portion
 * packs it.
 */
void
copy_check_columns(TupleDesc desc, const TessParquetField *fields)
{
	for (int c = 0; c < desc->natts; c++)
	{
		int16		typlen;
		bool		byval;

		get_typlenbyval(fields[c].type_oid, &typlen, &byval);
		if (!copy_column_bytes(fields[c].type_oid) && !byval)
			elog(ERROR, "column \"%s\" is neither of words nor of bytes",
				 NameStr(TupleDescAttr(desc, c)->attname));
	}
}

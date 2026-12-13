/*
 * ANALYZE of a Parquet table: rows sampled at random over all the rows of
 * its files, uniformly, then found in their groups, and only those rows
 * read, every column of the table not dropped made into its values as a
 * query's scan makes them.
 */
#include "postgres.h"

#include <math.h>

#include "access/htup_details.h"
#include "common/pg_prng.h"
#include "foreign/fdwapi.h"
#include "miscadmin.h"
#include "port/pg_bitutils.h"
#include "utils/memutils.h"
#include "utils/rel.h"

#if TESS_MPP
#include "cdb/cdbvars.h"
#include "commands/vacuum.h"
#endif

#include "tessera_parquet.h"

#define WINDOW_WORDS (PARQUET_WINDOW_ROWS / 64)

/* What a sample reads of a column in a window: the values of the rows
 * selected, in their order. */
typedef struct SampleColumn
{
	uint64_t	values[PARQUET_WINDOW_ROWS];
	bool		isnull[PARQUET_WINDOW_ROWS];
} SampleColumn;

/* The columns of the relation not dropped, by their numbers. */
static List *
columns_of(Relation rel)
{
	TupleDesc	desc = RelationGetDescr(rel);
	List	   *attnums = NIL;

	for (int a = 1; a <= desc->natts; a++)
	{
		if (!TupleDescAttr(desc, a - 1)->attisdropped)
			attnums = lappend_int(attnums, a);
	}
	return attnums;
}

static int
compare_positions(const void *a, const void *b, void *arg)
{
	uint64_t	x = *(const uint64_t *) a;
	uint64_t	y = *(const uint64_t *) b;

	return x < y ? -1 : x > y;
}

/*
 * `k` distinct positions among `total` rows, `k` at most half of them,
 * each set as likely as another, in ascending order: drawn at random
 * until `k` distinct ones are found, which a few rounds do.
 */
static uint64_t *
distinct_draws(uint64_t total, int k)
{
	uint64_t   *positions = palloc_array(uint64_t, Max(k, 1));
	int			found = 0;

	while (found < k)
	{
		int			kept = 0;

		tess_loop_turn("draw rounds");
		for (int i = found; i < k; i++)
		{
			if ((i - found) % 1024 == 0)
				tess_loop_turn("draws");
			positions[i] = pg_prng_uint64_range(&pg_global_prng_state, 0, total - 1);
		}
		qsort_interruptible(positions, k, sizeof(uint64_t), compare_positions, NULL);
		for (int i = 0; i < k; i++)
		{
			if (i % 1024 == 0)
				tess_loop_turn("draw doubles");
			if (kept == 0 || positions[i] != positions[kept - 1])
				positions[kept++] = positions[i];
		}
		found = kept;
	}
	return positions;
}

/*
 * `k` distinct positions among `total` rows, `k` below `total`, each set
 * as likely as another, in ascending order: drawn, or, where they are
 * more than half of the rows, the rows left out drawn and the others
 * taken, so that the draws stay few.
 */
static uint64_t *
sample_positions(uint64_t total, int k)
{
	uint64_t   *positions;
	uint64_t   *left;
	int			out;
	int			next = 0;
	int			taken = 0;

	if ((uint64_t) k <= total / 2)
		return distinct_draws(total, k);
	/* Fewer than 2k rows: the complement of total - k drawn ones. */
	out = (int) (total - (uint64_t) k);
	left = distinct_draws(total, out);
	positions = palloc_array(uint64_t, k);
	for (uint64_t r = 0; r < total; r++)
	{
		if (r % 1024 == 0)
			tess_loop_turn("complement");
		if (next < out && left[next] == r)
			next++;
		else
			positions[taken++] = r;
	}
	pfree(left);
	return positions;
}

/*
 * Reads the window of the group read from row `start`, of `len` rows, for
 * the rows of the sample, the group's selection: their values in
 * `columns`, in their order; returns their count.
 */
static size_t
read_window(ParquetScan *scan, uint64_t start, size_t len, SampleColumn *columns)
{
	uint16		places[PARQUET_WINDOW_ROWS];
	uint64_t	need[WINDOW_WORDS];
	TessParquetRows asked = {0};
	TessParquetGroup *reading;
	size_t		count = 0;

	/* A table of no column read has no file open and samples no row. */
	if (scan->ncolumns == 0)
		return 0;
	for (size_t p = 0; p < len; p++)
	{
		uint64_t	r = start + p;

		if ((scan->selection[r / 64] >> (r % 64)) & 1)
			places[count++] = (uint16) p;
	}
	if (count == 0)
		return 0;
	reading = parquet_scan_group(scan);
	memset(need, 0xFF, sizeof(need));
	asked.window = start;
	asked.len = len;
	asked.places = places;
	asked.n = count;
	asked.need = need;
	asked.need_words = (count + 63) / 64;
	for (int c = 0; c < scan->ncolumns; c++)
	{
		TessParquetStatus status;
		bool		read = false;

		if (scan->info[c].gives_datums)
		{
			if (!tess_parquet_group_values(reading, c, &asked, columns[c].values,
										   columns[c].isnull, PARQUET_WINDOW_ROWS, &read,
										   &status))
				parquet_raise(&status);
		}
		else
		{
			size_t		bytes = 0;
			uint8	   *arena;

			if (!tess_parquet_group_text_size(reading, c, &asked, columns[c].isnull,
											  PARQUET_WINDOW_ROWS, &bytes, &read, &status))
				parquet_raise(&status);
			arena = MemoryContextAlloc(scan->window_cxt, Max(bytes, 1));
			if (!tess_parquet_group_text(reading, c, arena, bytes, columns[c].values,
										 PARQUET_WINDOW_ROWS, &status))
				parquet_raise(&status);
		}
	}
	return count;
}

static int
sample_rows(Relation rel, int elevel, HeapTuple *rows, int targrows, double *totalrows,
			double *totaldeadrows)
{
	TupleDesc	desc = RelationGetDescr(rel);
	MemoryContext caller = CurrentMemoryContext;
	MemoryContext work = AllocSetContextCreate(caller, "tessera_parquet analyze",
											   ALLOCSET_DEFAULT_SIZES);
	Datum	   *values = palloc_array(Datum, Max(desc->natts, 1));
	bool	   *nulls = palloc_array(bool, Max(desc->natts, 1));
	List	   *items;
	bool		segments;
	ParquetScan *scan;
	SampleColumn *columns;
	uint64_t	total = 0;
	uint64_t	seen = 0;
	uint64_t   *positions = NULL;
	int			wanted;
	int			next = 0;
	int			taken = 0;

	MemoryContextSwitchTo(work);
	items = parquet_table_files(RelationGetRelid(rel), &segments);
	scan = parquet_scan_begin(RelationGetRelid(rel), items, columns_of(rel), segments);
#if TESS_MPP
	if (scan == NULL)
		parquet_scan_elsewhere();
#endif
	/* Zeroed: the reader writes into initialized words alone. */
	columns = palloc0_array(SampleColumn, Max(scan->ncolumns, 1));
	for (int f = 0; f < list_length(scan->paths); f++)
	{
		tess_loop_turn("analyze files");
		for (size_t g = 0; g < scan->groups[f]; g++)
		{
			tess_loop_turn("analyze groups");
			total += scan->group_rows[f][g];
		}
	}
	*totalrows = (double) total;
	*totaldeadrows = 0;
	/* Every row where the files hold no more than the sample. */
	wanted = (int) Min(total, (uint64_t) targrows);
	if (total > (uint64_t) targrows)
		positions = sample_positions(total, targrows);
	while (taken < wanted && parquet_scan_next_group(scan))
	{
		uint64_t	group = parquet_scan_group_rows(scan);
		uint64_t   *mask;
		bool		any = false;

		tess_loop_turn("sample groups");
		parquet_scan_check_rows(scan, group);
		/* The group read for the rows of the sample alone. */
		MemoryContextSwitchTo(scan->group_cxt);
		mask = palloc0_array(uint64_t, Max((group + 63) / 64, 1));
		if (positions == NULL)
		{
			for (uint64_t r = 0; r < group; r++)
			{
				if (r % 1024 == 0)
					tess_loop_turn("group bits");
				mask[r / 64] |= UINT64CONST(1) << (r % 64);
			}
			any = group > 0;
		}
		/* The positions taken in this group, the next ones in order. */
		for (; positions != NULL && next < targrows && positions[next] < seen + group; next++)
		{
			uint64_t	r = positions[next] - seen;

			if (next % 1024 == 0)
				tess_loop_turn("group marks");
			mask[r / 64] |= UINT64CONST(1) << (r % 64);
			any = true;
		}
		seen += group;
		MemoryContextSwitchTo(work);
		if (!any)
			continue;
		scan->selection = mask;
		for (uint64_t start = 0; start < group && taken < wanted; start += PARQUET_WINDOW_ROWS)
		{
			size_t		len = (size_t) Min((uint64_t) PARQUET_WINDOW_ROWS, group - start);
			size_t		count;

			tess_loop_turn("sample windows");
			count = read_window(scan, start, len, columns);
			MemoryContextSwitchTo(caller);
			for (size_t p = 0; p < count && taken < wanted; p++)
			{
				for (int a = 0; a < desc->natts; a++)
				{
					values[a] = (Datum) 0;
					nulls[a] = true;
				}
				for (int c = 0; c < scan->ncolumns; c++)
				{
					int			a = scan->columns[c].attnum - 1;

					nulls[a] = columns[c].isnull[p];
					values[a] = nulls[a] ? (Datum) 0 : (Datum) columns[c].values[p];
				}
				rows[taken++] = heap_form_tuple(desc, values, nulls);
			}
			MemoryContextSwitchTo(work);
			MemoryContextReset(scan->window_cxt);
		}
	}
	parquet_scan_end(scan);
	MemoryContextSwitchTo(caller);
	MemoryContextDelete(work);
	ereport(elevel,
			(errmsg("\"%s\": %d rows sampled of %.0f in its Parquet files",
					RelationGetRelationName(rel), taken, *totalrows)));
	return taken;
}

/*
 * ANALYZE of the table: its sample, and its files' pages, a page a
 * BLCKSZ bytes. Of a table read on every segment of the Greenplum family
 * the coordinator hands the sampling to the core, which runs this on
 * each segment over its own files and merges the samples and the counts,
 * as for a distributed table; the coordinator's pages are a mark that
 * the table was analyzed, its rows the planner's.
 */
bool
parquet_analyze(Relation relation, AcquireSampleRowsFunc *func, BlockNumber *totalpages)
{
	ParquetFound found = {0};
	bool		segments;
	List	   *items = parquet_table_files(RelationGetRelid(relation), &segments);
	List	   *paths;

#if TESS_MPP
	if (segments && Gp_role == GP_ROLE_DISPATCH)
	{
		*func = gp_acquire_sample_rows_func;
		*totalpages = 1;
		return true;
	}
#endif
	paths = parquet_scan_paths(RelationGetRelid(relation), items, segments);
	(void) parquet_check_files(paths, RelationGetRelid(relation), NIL, NULL, NULL, NULL, &found);
	*func = sample_rows;
	*totalpages = (BlockNumber) Min(ceil(found.file_bytes / BLCKSZ), (double) MaxBlockNumber);
	return true;
}

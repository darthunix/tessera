/*
 * The rows of the wrapper's scan: the files read one by one, each checked
 * against what fstat said of it when the scan began, each group of rows
 * read window by window, every column the query reads made into its
 * PostgreSQL values through the reader, and the rows given out one by
 * one. A query that reads no column gets empty rows, counted from the
 * footers, and reads no data page.
 */
#include "postgres.h"

#include "access/parallel.h"
#include "executor/tuptable.h"
#include "miscadmin.h"
#include "port/atomics.h"
#include "utils/injection_point.h"
#include "utils/memutils.h"

#include "tessera/runtime.h"

#if TESS_MPP
#include "cdb/cdbvars.h"
#endif

#include "tessera_parquet.h"

/*
 * The list a parallel scan's leader shares: the files it found when its
 * scan began, what fstat said of each, the rows of each group, and the
 * counter of the groups taken, over the files in their order, so that the
 * participants take the groups in turn. After the header come the
 * identities, the groups of each file, the rows of each group, the paths,
 * each ended by a zero byte, and the participants' counters.
 */
typedef struct ParquetShared
{
	pg_atomic_uint64 next;		/* the next group to take */
	int			nfiles;
	uint64_t	ngroups;
	Size		stats_offset;	/* where the counters start */
} ParquetShared;

static size_t
words_of(size_t rows)
{
	return (rows + 63) / 64;
}

/* A mask of `rows` rows, every bit set. */
static uint64_t *
every_row(size_t rows)
{
	size_t		words = words_of(rows);
	uint64_t   *mask = palloc_array(uint64_t, Max(words, 1));

	for (size_t w = 0; w < words; w++)
		mask[w] = ~UINT64CONST(0);
	if (rows % 64 != 0)
		mask[words - 1] = (UINT64CONST(1) << (rows % 64)) - 1;
	return mask;
}

static void scan_contexts(ParquetScan *scan);

/*
 * The scan of the files of `patterns` of the table `relid`, the columns
 * `attnums` mapped to each; or NULL, in the Greenplum family, in a
 * process that does not read the table: the coordinator, which
 * initializes the nodes of every slice of a dispatched plan, for a table
 * read on every segment, and a segment for a table read on the
 * coordinator. A backend in utility mode reads either table as its own,
 * with its own number.
 */
ParquetScan *
parquet_scan_begin(Oid relid, List *patterns, List *attnums, bool segments)
{
	ParquetScan *scan;
	int			i = 0;

#if TESS_MPP
	if (segments ? Gp_role == GP_ROLE_DISPATCH : Gp_role == GP_ROLE_EXECUTE)
		return NULL;
#endif
	scan = palloc0_object(ParquetScan);

	scan->relid = relid;
	scan->paths = parquet_scan_paths(relid, patterns, segments);
	scan->identities = palloc0_array(TessParquetIdentity, Max(list_length(scan->paths), 1));
	scan->groups = palloc0_array(size_t, Max(list_length(scan->paths), 1));
	scan->group_rows = palloc0_array(uint64_t *, Max(list_length(scan->paths), 1));
	/* The files as they are now, their columns checked again. */
	(void) parquet_check_files(scan->paths, relid, attnums, scan->identities, scan->groups,
							   scan->group_rows, NULL);
	scan->ncolumns = list_length(attnums);
	scan->columns = palloc_array(ParquetColumn, Max(scan->ncolumns, 1));
	foreach_int(attnum, attnums)
		scan->columns[i++] = parquet_column(relid, attnum);
	scan_contexts(scan);
	return scan;
}

#if TESS_MPP
/*
 * Refuses rows of a scan that parquet_scan_begin left NULL: a plan the
 * core places by force, as that of a copy on every segment, can run on a
 * segment the scan of a table read on the coordinator.
 */
void
parquet_scan_elsewhere(void)
{
	if (Gp_role == GP_ROLE_EXECUTE)
		ereport(ERROR,
				(errcode(ERRCODE_FEATURE_NOT_SUPPORTED),
				 errmsg("a Parquet table read on the coordinator cannot be read on a segment"),
				 errhint("Copy a query over such a table without on_segment.")));
	ereport(ERROR,
			(errcode(ERRCODE_FEATURE_NOT_SUPPORTED),
			 errmsg("a Parquet table read on every segment cannot be read on the coordinator")));
}
#endif

/* The scan's contexts and the first group of each file, its state reset. */
static void
scan_contexts(ParquetScan *scan)
{
	uint64_t	first = 0;

	scan->first_group = palloc_array(uint64_t, Max(list_length(scan->paths), 1));
	for (int f = 0; f < list_length(scan->paths); f++)
	{
		tess_loop_turn("first groups");
		scan->first_group[f] = first;
		first += scan->groups[f];
	}
	scan->file_cxt = AllocSetContextCreate(CurrentMemoryContext, "tessera_parquet file",
										   ALLOCSET_DEFAULT_SIZES);
	/* A sibling of the file's, not its child: a reset deletes children. */
	scan->group_cxt = AllocSetContextCreate(CurrentMemoryContext, "tessera_parquet group",
											ALLOCSET_DEFAULT_SIZES);
	scan->window_cxt = AllocSetContextCreate(CurrentMemoryContext, "tessera_parquet window",
											 ALLOCSET_DEFAULT_SIZES);
	parquet_scan_rescan(scan);
}

void
parquet_scan_rescan(ParquetScan *scan)
{
	MemoryContextReset(scan->window_cxt);
	MemoryContextReset(scan->group_cxt);
	MemoryContextReset(scan->file_cxt);
	scan->reading = NULL;
	scan->aimed = false;
	scan->file_index = -1;
	scan->file = NULL;
	scan->group = 0;
	scan->window_start = 0;
	scan->window_len = 0;
	scan->row = 0;
	scan->group_started = false;
}

/* Ends the scan: its file closed, its descriptor given back, now rather
 * than with the query's memory. */
void
parquet_scan_end(ParquetScan *scan)
{
	if (scan->stats != NULL)
		tess_shared_stats_end(scan->stats);
	MemoryContextDelete(scan->window_cxt);
	MemoryContextDelete(scan->group_cxt);
	MemoryContextDelete(scan->file_cxt);
}

/* Opens the file `f`, its columns mapped. */
static void
open_file(ParquetScan *scan, int f)
{
	MemoryContext outer;

	MemoryContextReset(scan->window_cxt);
	MemoryContextReset(scan->group_cxt);
	MemoryContextReset(scan->file_cxt);
	scan->reading = NULL;
	scan->aimed = false;
	scan->file = NULL;
	scan->file_index = f;
	scan->group = 0;
	scan->group_started = false;
	/* Without a column read, the footer's counts give the rows. */
	if (scan->ncolumns == 0)
		return;
	outer = MemoryContextSwitchTo(scan->file_cxt);
	scan->file = parquet_open_file(list_nth(scan->paths, scan->file_index),
								   &scan->identities[scan->file_index]);
	scan->mapped = palloc_array(TessParquetColumn *, scan->ncolumns);
	scan->info = palloc_array(TessParquetColumnInfo, scan->ncolumns);
	for (int c = 0; c < scan->ncolumns; c++)
	{
		TessParquetStatus status;

		scan->mapped[c] = parquet_map_column(scan->file, &scan->columns[c]);
		if (!tess_parquet_column_info(scan->mapped[c], &scan->info[c], &status))
			parquet_raise(&status);
	}
	MemoryContextSwitchTo(outer);
}

/* Opens the next file; false past the last. */
static bool
next_file(ParquetScan *scan)
{
	if (scan->file_index + 1 >= list_length(scan->paths))
	{
		MemoryContextReset(scan->window_cxt);
		MemoryContextReset(scan->group_cxt);
		MemoryContextReset(scan->file_cxt);
		scan->reading = NULL;
		scan->aimed = false;
		scan->file = NULL;
		scan->file_index = list_length(scan->paths);
		return false;
	}
	open_file(scan, scan->file_index + 1);
	return true;
}

/*
 * A parallel scan's next group: the one the shared counter gives, its
 * file opened where it is another than the one read; false past the
 * last. A participant's groups come in the list's order.
 */
static bool
take_group(ParquetScan *scan)
{
	uint64_t	g = pg_atomic_fetch_add_u64(&scan->shared->next, 1);
	int			f = Max(scan->file_index, 0);

	if (g >= scan->shared->ngroups)
	{
		scan->file_index = list_length(scan->paths);
		return false;
	}
	while (g >= scan->first_group[f] + scan->groups[f])
	{
		tess_loop_turn("take group");
		f++;
	}
	if (f != scan->file_index)
		open_file(scan, f);
	scan->group = (size_t) (g - scan->first_group[f]);
	return true;
}

static TessParquetReader *make_reader(ParquetScan *scan, int c, MemoryContext cxt,
									  uint64_t *chosen);

/*
 * Refuses a group of more rows than one palloc'd mask holds bits.
 *
 * shortcut: a group's selection is one palloc'd mask, which the reader
 * copies, so a group of more rows than it holds bits is refused; lift it
 * with huge allocations here and a fallible copy in the reader if such
 * groups are met.
 */
void
parquet_scan_check_rows(const ParquetScan *scan, uint64_t rows)
{
	if (words_of(rows) > MaxAllocSize / sizeof(uint64_t))
		ereport(ERROR,
				(errcode(ERRCODE_PROGRAM_LIMIT_EXCEEDED),
				 errmsg("a group of rows of Parquet file \"%s\" holds %llu"
						" rows, more than a scan selects",
						(char *) list_nth(scan->paths, scan->file_index),
						(unsigned long long) rows)));
}

static void
free_reader(void *arg)
{
	tess_parquet_reader_free((TessParquetReader *) arg);
}

/* The rows of the group read. */
uint64_t
parquet_scan_group_rows(const ParquetScan *scan)
{
	return scan->group_rows[scan->file_index][scan->group];
}

/* Starts the current group, the file's group aimed at it when first asked. */
static void
start_group(ParquetScan *scan)
{
	MemoryContextReset(scan->window_cxt);
	MemoryContextReset(scan->group_cxt);
	scan->window_start = 0;
	scan->window_len = 0;
	scan->row = 0;
	scan->group_started = true;
	scan->selection = NULL;
	scan->aimed = false;
	scan->own[PARQUET_GROUPS_READ]++;
}

/*
 * Moves to the next group of rows, of the file read or of the next one;
 * false past the last, until a rescan.
 */
bool
parquet_scan_next_group(ParquetScan *scan)
{
	if (scan->file_index >= list_length(scan->paths))
		return false;
	if (scan->shared != NULL)
	{
		scan->group_started = false;
		if (!take_group(scan))
			return false;
		start_group(scan);
		return true;
	}
	if (scan->group_started)
	{
		scan->group++;
		scan->group_started = false;
	}
	while (scan->file_index < 0 || scan->group >= scan->groups[scan->file_index])
	{
		tess_loop_turn("next file");
		if (!next_file(scan))
			return false;
	}
	start_group(scan);
	return true;
}

static void
free_group(void *arg)
{
	tess_parquet_group_free((TessParquetGroup *) arg);
}

/*
 * The reading of the groups of the file read, made at the first ask in the
 * file and freed with the file's memory, the place of its freeing made
 * before it; aimed at the group read at the group's first ask, after the
 * pass over its clauses, for the rows of its selection, or every row.
 */
TessParquetGroup *
parquet_scan_group(ParquetScan *scan)
{
	TessParquetStatus status;

	if (scan->reading == NULL)
	{
		MemoryContextCallback *callback = MemoryContextAllocZero(scan->file_cxt,
																 sizeof(MemoryContextCallback));
		TessParquetGroup *reading;

		if (!tess_parquet_group(scan->file->file, (const TessParquetColumn *const *) scan->mapped,
								scan->ncolumns, PARQUET_WINDOW_ROWS, &reading, &status))
			parquet_raise(&status);
		callback->func = free_group;
		callback->arg = reading;
		MemoryContextRegisterResetCallback(scan->file_cxt, callback);
		scan->reading = reading;
	}
	if (!scan->aimed)
	{
		uint64_t	rows = parquet_scan_group_rows(scan);

		parquet_scan_check_rows(scan, rows);
		if (!tess_parquet_group_start(scan->reading, scan->group, scan->selection,
									  scan->selection != NULL ? words_of(rows) : 0, &status))
			parquet_raise(&status);
		scan->aimed = true;
	}
	return scan->reading;
}

/*
 * A reader of column c of the group read, for the rows of selection, a
 * bit a row of the group, which it copies, or for every row where it is
 * NULL, freed with cxt: the reader of a column of the pass over the
 * clauses the source checks, before the group's selection is known.
 */
TessParquetReader *
parquet_scan_pass_reader(ParquetScan *scan, int c, MemoryContext cxt, uint64_t *selection)
{
	return make_reader(scan, c, cxt, selection);
}

/*
 * The group's selection, a bit a row, palloc'd in the group's context: the
 * file's group, aimed at the first ask after it, reads its rows alone.
 */
void
parquet_scan_select(ParquetScan *scan, uint64_t *selection)
{
	scan->selection = selection;
}

/*
 * A reader of column c of the group read for the rows of selection, every
 * row where it is NULL, freed when cxt is reset or deleted.
 */
static TessParquetReader *
make_reader(ParquetScan *scan, int c, MemoryContext cxt, uint64_t *chosen)
{
	uint64_t	rows = parquet_scan_group_rows(scan);
	MemoryContext outer;
	uint64_t   *selection;
	MemoryContextCallback *callback;
	TessParquetStatus status;
	TessParquetReader *reader;

	parquet_scan_check_rows(scan, rows);
	outer = MemoryContextSwitchTo(cxt);
	selection = chosen != NULL ? chosen : every_row(rows);
	callback = palloc0_object(MemoryContextCallback);
	if (!tess_parquet_reader(scan->file->file, scan->mapped[c], scan->group, selection,
							 words_of(rows), PARQUET_WINDOW_ROWS, &reader, &status))
		parquet_raise(&status);
	callback->func = free_reader;
	callback->arg = reader;
	MemoryContextRegisterResetCallback(cxt, callback);
	if (selection != chosen)
		pfree(selection);
	MemoryContextSwitchTo(outer);
	return reader;
}

/*
 * Reads the next window of the current group into the window's arrays:
 * every row of it, of each column, asked of the group in their order.
 */
static void
read_window(ParquetScan *scan)
{
	uint64_t	rows = parquet_scan_group_rows(scan);
	size_t		len = (size_t) Min((uint64_t) PARQUET_WINDOW_ROWS, rows - scan->window_start);
	TessParquetGroup *reading = parquet_scan_group(scan);
	uint64_t	need[PARQUET_WINDOW_ROWS / 64];
	TessParquetRows asked = {0};
	MemoryContext outer;

	memset(need, 0xFF, sizeof(need));
	asked.window = scan->window_start;
	asked.len = len;
	asked.places = NULL;
	asked.first = 0;
	asked.n = len;
	asked.need = need;
	asked.need_words = words_of(len);
	MemoryContextReset(scan->window_cxt);
	outer = MemoryContextSwitchTo(scan->window_cxt);
	scan->values = palloc_array(uint64_t *, Max(scan->ncolumns, 1));
	scan->isnull = palloc_array(bool *, Max(scan->ncolumns, 1));
	for (int c = 0; c < scan->ncolumns; c++)
	{
		TessParquetStatus status;
		bool		read = false;

		scan->values[c] = palloc0_array(uint64_t, Max(len, 1));
		scan->isnull[c] = palloc0_array(bool, Max(len, 1));
		if (scan->info[c].gives_datums)
		{
			if (!tess_parquet_group_values(reading, c, &asked, scan->values[c], scan->isnull[c],
										   len, &read, &status))
				parquet_raise(&status);
		}
		else
		{
			size_t		bytes = 0;
			uint8	   *arena;

			if (!tess_parquet_group_text_size(reading, c, &asked, scan->isnull[c], len, &bytes,
											  &read, &status))
				parquet_raise(&status);
			arena = palloc(Max(bytes, 1));
			if (!tess_parquet_group_text(reading, c, arena, bytes, scan->values[c], len,
										 &status))
				parquet_raise(&status);
		}
	}
	MemoryContextSwitchTo(outer);
	scan->window_len = len;
	scan->row = 0;
	INJECTION_POINT("tessera-parquet-window", NULL);
}

/*
 * The next row into `slot`, or the slot cleared past the last row. A
 * cancel is checked between windows.
 */
TupleTableSlot *
parquet_scan_next(ParquetScan *scan, TupleTableSlot *slot)
{
	ExecClearTuple(slot);
	/* Past the last file, until a rescan. */
	if (scan->file_index >= list_length(scan->paths))
		return slot;
	while (scan->row >= scan->window_len)
	{
		tess_loop_turn("fdw windows");
		/* The next window of the group read. */
		if (scan->group_started &&
			scan->window_start + scan->window_len < parquet_scan_group_rows(scan))
		{
			scan->window_start += scan->window_len;
			read_window(scan);
			continue;
		}
		if (!parquet_scan_next_group(scan))
			return slot;
		if (scan->ncolumns == 0)
		{
			/* Empty rows, as many as the group holds, no page read. */
			scan->window_len = (size_t) parquet_scan_group_rows(scan);
			continue;
		}
		if (parquet_scan_group_rows(scan) > 0)
			read_window(scan);
	}
	for (int a = 0; a < slot->tts_tupleDescriptor->natts; a++)
	{
		slot->tts_values[a] = (Datum) 0;
		slot->tts_isnull[a] = true;
	}
	for (int c = 0; c < scan->ncolumns; c++)
	{
		int			a = scan->columns[c].attnum - 1;
		size_t		r = scan->row;

		slot->tts_isnull[a] = scan->isnull[c][r];
		slot->tts_values[a] = slot->tts_isnull[a] ? (Datum) 0 : (Datum) scan->values[c][r];
	}
	scan->row++;
	return ExecStoreVirtualTuple(slot);
}

/* ---- a parallel scan ---- */

static uint64_t
total_groups(const ParquetScan *scan)
{
	uint64_t	total = 0;

	for (int f = 0; f < list_length(scan->paths); f++)
	{
		tess_loop_turn("total groups");
		total += scan->groups[f];
	}
	return total;
}

/* The bytes of the list before the counters. */
static Size
list_size(const ParquetScan *scan)
{
	Size		size = MAXALIGN(sizeof(ParquetShared));
	int			nfiles = list_length(scan->paths);

	size = add_size(size, mul_size(nfiles, sizeof(TessParquetIdentity)));
	size = add_size(size, mul_size(nfiles, sizeof(uint64_t)));
	size = add_size(size, mul_size(total_groups(scan), sizeof(uint64_t)));
	foreach_ptr(char, path, scan->paths)
	{
		tess_loop_turn("list size");
		size = add_size(size, strlen(path) + 1);
	}
	return MAXALIGN(size);
}

/* The shared memory of the leader's scan: its list and the counters. */
Size
parquet_scan_estimate(const ParquetScan *scan, int nworkers)
{
	return add_size(list_size(scan), tess_shared_stats_estimate(PARQUET_COUNTERS, nworkers));
}

/* The leader's list of files and groups, laid out in `coordinate`. */
void
parquet_scan_share(ParquetScan *scan, void *coordinate, ParallelContext *pcxt,
				   MemoryContext cxt)
{
	ParquetShared *shared = coordinate;
	int			nfiles = list_length(scan->paths);
	char	   *at = (char *) coordinate + MAXALIGN(sizeof(ParquetShared));

	pg_atomic_init_u64(&shared->next, 0);
	shared->nfiles = nfiles;
	shared->ngroups = total_groups(scan);
	shared->stats_offset = list_size(scan);
	memcpy(at, scan->identities, sizeof(TessParquetIdentity) * nfiles);
	at += sizeof(TessParquetIdentity) * nfiles;
	for (int f = 0; f < nfiles; f++)
	{
		tess_loop_turn("share groups");
		((uint64_t *) at)[f] = scan->groups[f];
	}
	at += sizeof(uint64_t) * nfiles;
	for (int f = 0; f < nfiles; f++)
	{
		tess_loop_turn("share group rows");
		memcpy(at, scan->group_rows[f], sizeof(uint64_t) * scan->groups[f]);
		at += sizeof(uint64_t) * scan->groups[f];
	}
	foreach_ptr(char, path, scan->paths)
	{
		tess_loop_turn("share paths");
		strcpy(at, path);
		at += strlen(path) + 1;
	}
	scan->shared = shared;
	/* Without a segment the core puts the list in private memory, which it
	 * frees before the scan ends. */
	scan->private_shared = pcxt->seg == NULL;
	scan->stats = tess_shared_stats_setup(scan->stats, cxt,
										  (char *) coordinate + shared->stats_offset,
										  PARQUET_COUNTERS, pcxt->nworkers, pcxt->seg);
}

/*
 * The leader, at a rescan of the parallel plan: the groups from the
 * first. The workers of the scan that ended have stored their counters
 * and exited, and the leader stores its own only when the plan shuts
 * down: their counters join the leader's, and the rows are laid out
 * anew, so that EXPLAIN totals every scan. The handle of the ended scan,
 * some hundred bytes, stays in the query's context until the query ends,
 * since the runtime frees none.
 */
void
parquet_scan_reshare(ParquetScan *scan, ParallelContext *pcxt, MemoryContext cxt)
{
	const uint64 *ended;

	pg_atomic_write_u64(&scan->shared->next, 0);
	tess_shared_stats_collect(scan->stats);
	ended = tess_shared_stats_totals(scan->stats);
	for (int c = 0; c < PARQUET_COUNTERS && ended != NULL; c++)
		scan->own[c] += ended[c];
	scan->stats = tess_shared_stats_setup(scan->stats, cxt,
										  (char *) scan->shared + scan->shared->stats_offset,
										  PARQUET_COUNTERS, pcxt->nworkers, pcxt->seg);
}

/*
 * A worker's scan of the leader's list: the files the leader found, each
 * checked when the worker opens it against what fstat said of it then.
 */
ParquetScan *
parquet_scan_attach(Oid relid, List *attnums, void *coordinate, MemoryContext cxt)
{
	ParquetShared *shared = coordinate;
	MemoryContext outer = MemoryContextSwitchTo(cxt);
	ParquetScan *scan = palloc0_object(ParquetScan);
	int			nfiles = shared->nfiles;
	const char *at = (const char *) coordinate + MAXALIGN(sizeof(ParquetShared));
	const uint64_t *groups;
	int			i = 0;

	scan->relid = relid;
	scan->identities = palloc_array(TessParquetIdentity, Max(nfiles, 1));
	memcpy(scan->identities, at, sizeof(TessParquetIdentity) * nfiles);
	at += sizeof(TessParquetIdentity) * nfiles;
	groups = (const uint64_t *) at;
	at += sizeof(uint64_t) * nfiles;
	scan->groups = palloc0_array(size_t, Max(nfiles, 1));
	scan->group_rows = palloc0_array(uint64_t *, Max(nfiles, 1));
	for (int f = 0; f < nfiles; f++)
	{
		tess_loop_turn("attach groups");
		scan->groups[f] = (size_t) groups[f];
		scan->group_rows[f] = palloc_array(uint64_t, Max(groups[f], 1));
		memcpy(scan->group_rows[f], at, sizeof(uint64_t) * groups[f]);
		at += sizeof(uint64_t) * groups[f];
	}
	for (int f = 0; f < nfiles; f++)
	{
		tess_loop_turn("attach paths");
		scan->paths = lappend(scan->paths, pstrdup(at));
		at += strlen(at) + 1;
	}
	scan->ncolumns = list_length(attnums);
	scan->columns = palloc_array(ParquetColumn, Max(scan->ncolumns, 1));
	foreach_int(attnum, attnums)
		scan->columns[i++] = parquet_column(relid, attnum);
	scan_contexts(scan);
	scan->shared = shared;
	scan->stats = tess_shared_stats_attach(cxt, (char *) coordinate + shared->stats_offset,
										   ParallelWorkerNumber + 1);
	MemoryContextSwitchTo(outer);
	return scan;
}

/* At the parallel plan's shutdown: this participant's counters stored. */
void
parquet_scan_unshare(ParquetScan *scan)
{
	/* A serial plan shuts its scan down too, without shared memory. */
	if (scan->stats != NULL)
		tess_shared_stats_store(scan->stats, scan->own);
	/* Private memory is gone before the scan ends: summed now. */
	if (scan->stats != NULL && scan->private_shared)
		tess_shared_stats_collect(scan->stats);
	scan->shared = NULL;
}

/* The group started is skipped, not read: counted so. */
void
parquet_scan_skip_group(ParquetScan *scan)
{
	scan->own[PARQUET_GROUPS_READ]--;
	scan->own[PARQUET_GROUPS_SKIPPED]++;
}

/* For EXPLAIN: the counters of every participant, or this scan's own. */
const uint64 *
parquet_scan_counts(const ParquetScan *scan)
{
	return tess_shared_stats_totals_or(scan->stats, scan->own);
}

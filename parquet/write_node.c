/*
 * The write node of COPY ... TO ... (FORMAT parquet) written in
 * parallel: a custom scan the module puts between the core's Gather at
 * the top of a copy's plan and the Gather's input. In the Greenplum
 * family the same node, on top of the plan of a copy on every segment,
 * writes each segment's whole file through the receiver of a copy by the
 * backend alone (see "A copy on every segment" below). In each participant,
 * each worker and the backend, it packs the rows of its share into
 * portions, gives them to a writer of fragments of crates/tessera-parquet,
 * writes each group the writer closes into a range of the temporary file
 * that it reserves in the Gather's shared memory, and returns the
 * group's tail, its page indexes and footer, in pieces of one bytea each.
 * The Gather collects the pieces for the backend's receiver, whose
 * merger writes the file's footer (copy.c).
 *
 * The backend makes the temporary file and hands it to its node after
 * ExecutorStart; the first call of the Gather fills the shared piece,
 * which names the file to the workers, before any worker starts. A
 * worker opens the file by that name and checks it is the same file.
 */
#include "postgres.h"

#include <fcntl.h>
#include <sys/stat.h>
#include <unistd.h>

#include "access/parallel.h"
#include "catalog/pg_type.h"
#include "executor/executor.h"
#include "executor/tuptable.h"
#include "mb/pg_wchar.h"
#include "miscadmin.h"
#include "nodes/extensible.h"
#include "nodes/makefuncs.h"
#include "nodes/nodeFuncs.h"
#include "storage/fd.h"
#include "utils/injection_point.h"
#include "utils/memutils.h"
#include "utils/resowner.h"
#include "varatt.h"

#if TESS_MPP
#include "cdb/cdbvars.h"
#include "tcop/pquery.h"
#endif

#include "copy.h"
#include "tessera_parquet.h"

/* The bytes written between two turns of the loop that writes them. */
#define WRITE_CHUNK ((size_t) 1024 * 1024)

/* The state of the node in one participant. */
typedef struct WriteState
{
	CustomScanState css;
	TupleDesc	columns;		/* the copy's columns, by their names */
	TessParquetField *fields;
	int32		compression;
	CopyPortion *portion;
	TessParquetFragments *writer;	/* made at the first call */
	ResourceOwner owner;		/* the writer's */
	void	   *shared;			/* the piece of the Gather's shared memory */
	int			fd;				/* the temporary file */
	bool		opened;			/* fd opened by this worker */
	const char *path;
	uint64_t	device;
	uint64_t	inode;
	bool		input_done;		/* the input returned its last row */
	bool		done;			/* and the last group was closed */
	bool		pause;			/* the backend returns a NULL tuple next */
	size_t		closed;			/* the fragments the last call closed */
	size_t		fragment;		/* the one being sent */
	bool		placed;			/* its body written at base */
	uint64_t	base;
	uint64_t	tail_len;
	uint64_t	at;				/* its tail's next byte to send */
	bytea	   *piece;			/* a piece of a tail, as a value */
	uint64_t	groups;			/* the groups this participant wrote */
} WriteState;

static Node *create_state(CustomScan *cscan);
static void write_begin(CustomScanState *node, EState *estate, int eflags);
static TupleTableSlot *write_exec(CustomScanState *node);
static void write_end(CustomScanState *node);
static void write_rescan(CustomScanState *node);
static Size write_estimate_dsm(CustomScanState *node, ParallelContext *pcxt);
static void write_initialize_dsm(CustomScanState *node, ParallelContext *pcxt,
								 void *coordinate);
static void write_initialize_worker(CustomScanState *node, shm_toc *toc, void *coordinate);
static void release_fragments(Datum resource);

static const CustomScanMethods scan_methods = {
	.CustomName = "TessParquetWrite",
	.CreateCustomScanState = create_state,
};

static const CustomExecMethods exec_methods = {
	.CustomName = "TessParquetWrite",
	.BeginCustomScan = write_begin,
	.ExecCustomScan = write_exec,
	.EndCustomScan = write_end,
	.ReScanCustomScan = write_rescan,
	.EstimateDSMCustomScan = write_estimate_dsm,
	.InitializeDSMCustomScan = write_initialize_dsm,
	.InitializeWorkerCustomScan = write_initialize_worker,
};

static const ResourceOwnerDesc fragments_desc = {
	.name = "tessera_parquet COPY fragments",
	.release_phase = RESOURCE_RELEASE_AFTER_LOCKS,
	.release_priority = RELEASE_PRIO_FIRST,
	.ReleaseResource = release_fragments,
	.DebugPrint = NULL,
};

static void
release_fragments(Datum resource)
{
	tess_parquet_fragments_free((TessParquetFragments *) DatumGetPointer(resource));
}

/* Registers the node's methods by name, for the workers. */
void
parquet_write_register(void)
{
	RegisterCustomScanMethods(&scan_methods);
}

/*
 * Puts a write node between gather, the top of a copy's plan that
 * qualifies, and its input: the node returns one bytea column, which the
 * Gather returns as it is. The node keeps the copy's columns, as the
 * Gather's target list names them, and the codec.
 */
void
parquet_write_rewrite(Gather *gather, int32 compression)
{
	CustomScan *cscan = makeNode(CustomScan);
	Plan	   *input = outerPlan(gather);
	List	   *names = NIL;
	List	   *types = NIL;
	List	   *typmods = NIL;

	foreach_node(TargetEntry, entry, gather->plan.targetlist)
	{
		names = lappend(names, makeString(pstrdup(entry->resname != NULL ?
												  entry->resname : "?column?")));
		types = lappend_oid(types, exprType((Node *) entry->expr));
		typmods = lappend_int(typmods, exprTypmod((Node *) entry->expr));
	}
	cscan->scan.plan.startup_cost = input->startup_cost;
	cscan->scan.plan.total_cost = input->total_cost;
	cscan->scan.plan.plan_rows = input->plan_rows;
	cscan->scan.plan.plan_width = input->plan_width;
	cscan->scan.plan.parallel_aware = true;
	cscan->scan.plan.parallel_safe = true;
	cscan->scan.plan.targetlist =
		list_make1(makeTargetEntry((Expr *) makeVar(INDEX_VAR, 1, BYTEAOID, -1, InvalidOid, 0),
								   1, pstrdup("piece"), false));
	cscan->scan.plan.extParam = bms_copy(input->extParam);
	cscan->scan.plan.allParam = bms_copy(input->allParam);
	cscan->scan.scanrelid = 0;
	cscan->custom_plans = list_make1(input);
	cscan->custom_private = list_make4(names, types, typmods, makeInteger(compression));
	cscan->custom_scan_tlist =
		list_make1(makeTargetEntry((Expr *) makeNullConst(BYTEAOID, -1, InvalidOid),
								   1, pstrdup("piece"), false));
	cscan->methods = &scan_methods;
	gather->plan.lefttree = &cscan->scan.plan;
	gather->plan.targetlist =
		list_make1(makeTargetEntry((Expr *) makeVar(OUTER_VAR, 1, BYTEAOID, -1, InvalidOid, 0),
								   1, pstrdup("piece"), false));
}

#if TESS_MPP
static Node *create_segment_state(CustomScan *cscan);
#endif

static Node *
create_state(CustomScan *cscan)
{
	WriteState *state;

#if TESS_MPP
	/* A copy on every segment keeps its target as a fifth item. */
	if (list_length(cscan->custom_private) == 5)
		return create_segment_state(cscan);
#endif
	state = palloc0_object(WriteState);
	NodeSetTag(state, T_CustomScanState);
	state->css.methods = &exec_methods;
	state->fd = -1;
	return (Node *) state;
}

/* The copy's columns, as the plan keeps them. */
static TupleDesc
columns_of(const CustomScan *cscan)
{
	List	   *names = linitial(cscan->custom_private);
	List	   *types = lsecond(cscan->custom_private);
	List	   *typmods = lthird(cscan->custom_private);
	TupleDesc	desc = CreateTemplateTupleDesc(list_length(names));

	for (int c = 0; c < list_length(names); c++)
		TupleDescInitEntry(desc, (AttrNumber) (c + 1), strVal(list_nth(names, c)),
						   list_nth_oid(types, c), list_nth_int(typmods, c), 0);
	return desc;
}

static void
write_begin(CustomScanState *node, EState *estate, int eflags)
{
	WriteState *state = (WriteState *) node;
	CustomScan *cscan = (CustomScan *) node->ss.ps.plan;

	state->columns = columns_of(cscan);
	state->compression = intVal(lfourth(cscan->custom_private));
	node->custom_ps = list_make1(ExecInitNode(linitial(cscan->custom_plans), estate, eflags));
	state->piece = palloc(VARHDRSZ + TESS_PARQUET_PIECE_HEAD + TESS_PARQUET_PIECE_BYTES);
}

/* Hands the backend's node the temporary file, which it writes too. */
void
parquet_write_attach(PlanState *planstate, int fd, const char *path, uint64_t device,
					 uint64_t inode)
{
	WriteState *state = (WriteState *) planstate;

	state->fd = fd;
	state->path = path;
	state->device = device;
	state->inode = inode;
}

/* The groups the node in this process wrote. */
uint64_t
parquet_write_groups(PlanState *planstate)
{
	return ((WriteState *) planstate)->groups;
}

static Size
write_estimate_dsm(CustomScanState *node, ParallelContext *pcxt)
{
	WriteState *state = (WriteState *) node;
	Size		size;

	if (state->path == NULL)
		elog(ERROR, "the write node of a copy has no file");
	size = tess_parquet_shared_size(strlen(state->path));
	if (size == 0)
		elog(ERROR, "the path of a copy is too long");
	return size;
}

static void
write_initialize_dsm(CustomScanState *node, ParallelContext *pcxt, void *coordinate)
{
	WriteState *state = (WriteState *) node;
	TessParquetStatus status;

	if (!tess_parquet_shared_init(coordinate, tess_parquet_shared_size(strlen(state->path)),
								  state->device, state->inode, state->path,
								  strlen(state->path), &status))
		copy_raise_writer(&status, -1, NULL, NULL, false, 0);
	state->shared = coordinate;
}

/* Whether st is the regular file the backend made. */
static bool
same_file(const WriteState *state, const struct stat *st)
{
	return S_ISREG(st->st_mode) && (uint64_t) st->st_dev == state->device &&
		(uint64_t) st->st_ino == state->inode;
}

pg_noreturn static void
file_changed(const WriteState *state)
{
	ereport(ERROR,
			(errcode(ERRCODE_OBJECT_NOT_IN_PREREQUISITE_STATE),
			 errmsg("file \"%s\" was changed while a copy wrote it", state->path)));
}

/*
 * A worker opens the file the shared piece names: for writing, neither
 * made nor cut, no link followed and no pipe waited on, and the same
 * regular file the backend made, 55000 where it is not.
 */
static void
write_initialize_worker(CustomScanState *node, shm_toc *toc, void *coordinate)
{
	WriteState *state = (WriteState *) node;
	TessParquetStatus status;
	const char *path;
	struct stat st;

	if (!tess_parquet_shared_file(coordinate, &state->device, &state->inode, &path, &status))
		copy_raise_writer(&status, -1, NULL, NULL, false, 0);
	state->shared = coordinate;
	state->path = pstrdup(path);
	INJECTION_POINT("tessera-parquet-copy-open", unconstify(char *, state->path));
	state->fd = OpenTransientFile(state->path, O_WRONLY | O_NOFOLLOW | O_NONBLOCK | PG_BINARY);
	if (state->fd < 0)
	{
		int			error = errno;

		/* Gone, or a link, a directory or another file in its place. */
		if (lstat(state->path, &st) != 0 || !same_file(state, &st))
			file_changed(state);
		errno = error;
		ereport(ERROR,
				(errcode_for_file_access(),
				 errmsg("could not open file \"%s\": %m", state->path)));
	}
	state->opened = true;
	if (fstat(state->fd, &st) != 0)
		ereport(ERROR,
				(errcode_for_file_access(),
				 errmsg("could not stat file \"%s\": %m", state->path)));
	if (!same_file(state, &st))
		file_changed(state);
}

/* The writer of fragments, made at the first call, owned by a resource. */
static void
make_writer(WriteState *state)
{
	int32		column = -1;
	TessParquetStatus status;

	state->fields = copy_fields(state->columns);
	state->portion = copy_portion_make(state->columns);
	copy_check_columns(state->columns, state->fields);
	ResourceOwnerEnlarge(CurrentResourceOwner);
	if (!tess_parquet_fragments_new(state->fields, state->columns->natts, state->compression,
									GetDatabaseEncoding() == PG_UTF8, &state->writer, &column,
									&status))
		copy_raise_writer(&status, column, (const char *const *) state->portion->names,
						  state->columns, false, 0);
	state->owner = CurrentResourceOwner;
	ResourceOwnerRemember(state->owner, PointerGetDatum(state->writer), &fragments_desc);
}

/* Writes the body of the fragment being sent at a range it reserves. */
static void
place_body(WriteState *state)
{
	const uint8 *body;
	uint64_t	body_len;
	uint64_t	left;
	TessParquetStatus status;

	if (!tess_parquet_fragment_body(state->writer, state->fragment, &body, &body_len,
									&state->tail_len, &status) ||
		!tess_parquet_shared_reserve(state->shared, body_len, &state->base, &status))
		copy_raise_writer(&status, -1, NULL, NULL, false, 0);
	left = body_len;
	while (left > 0)
	{
		size_t		chunk = (size_t) Min(left, (uint64_t) WRITE_CHUNK);
		ssize_t		done;

		tess_loop_turn("parquet copy body");
		INJECTION_POINT("tessera-parquet-copy-write", unconstify(char *, state->path));
		errno = 0;
		done = pg_pwrite(state->fd, body, chunk, (off_t) (state->base + body_len - left));
		if (done < 0 && errno == EINTR)
			continue;
		if (done <= 0)
		{
			/* A write that wrote nothing without an error is a full disk. */
			if (errno == 0)
				errno = ENOSPC;
			ereport(ERROR,
					(errcode_for_file_access(),
					 errmsg("could not write file \"%s\": %m", state->path)));
		}
		body += done;
		left -= (uint64_t) done;
	}
	state->placed = true;
	state->at = 0;
	state->groups++;
}

/* The portion to the writer, and a new portion. */
static void
write_portion(WriteState *state)
{
	CopyPortion *p = state->portion;
	int32		column = -1;
	TessParquetStatus status;

	if (!tess_parquet_fragments_append(state->writer, copy_portion_columns(p), p->rows,
									   &state->closed, &column, &status))
		copy_raise_writer(&status, column, (const char *const *) p->names, NULL, false, 0);
	copy_portion_reset(p);
	state->fragment = 0;
	state->placed = false;
	/* The backend lets the Gather read the workers' queues. */
	state->pause = !IsParallelWorker();
}

/* A slot of one bytea, or of a NULL where piece is NULL. */
static TupleTableSlot *
return_piece(WriteState *state, bytea *piece)
{
	TupleTableSlot *slot = state->css.ss.ss_ScanTupleSlot;

	ExecClearTuple(slot);
	slot->tts_values[0] = PointerGetDatum(piece);
	slot->tts_isnull[0] = piece == NULL;
	return ExecStoreVirtualTuple(slot);
}

static TupleTableSlot *
write_exec(CustomScanState *node)
{
	WriteState *state = (WriteState *) node;
	PlanState  *input = linitial(node->custom_ps);
	TessParquetStatus status;

	if (state->shared == NULL)
		elog(ERROR, "the write node of a copy has no shared state");
	if (state->writer == NULL)
		make_writer(state);
	for (;;)
	{
		if (state->fragment < state->closed)
		{
			size_t		len;

			if (!state->placed)
				place_body(state);
			if (!tess_parquet_fragment_piece(state->writer, state->fragment,
											 ParallelWorkerNumber, state->base, state->at,
											 (uint8 *) VARDATA(state->piece), &len, &status))
				copy_raise_writer(&status, -1, NULL, NULL, false, 0);
			SET_VARSIZE(state->piece, VARHDRSZ + len);
			state->at += len - TESS_PARQUET_PIECE_HEAD;
			if (state->at >= state->tail_len)
			{
				state->fragment++;
				state->placed = false;
			}
			return return_piece(state, state->piece);
		}
		if (state->pause)
		{
			state->pause = false;
			return return_piece(state, NULL);
		}
		if (state->done)
			return ExecClearTuple(node->ss.ss_ScanTupleSlot);
		if (state->input_done)
		{
			if (!tess_parquet_fragments_finish(state->writer, &state->closed, &status))
				copy_raise_writer(&status, -1, NULL, NULL, false, 0);
			state->fragment = 0;
			state->placed = false;
			state->done = true;
			continue;
		}
		for (;;)
		{
			TupleTableSlot *slot = ExecProcNode(input);

			if (TupIsNull(slot))
			{
				state->input_done = true;
				if (state->portion->rows > 0)
					write_portion(state);
				break;
			}
			if (copy_portion_full(state->portion, slot))
			{
				write_portion(state);
				copy_portion_add(state->portion, slot);
				break;
			}
			copy_portion_add(state->portion, slot);
		}
	}
}

static void
write_end(CustomScanState *node)
{
	WriteState *state = (WriteState *) node;

	ExecEndNode(linitial(node->custom_ps));
	if (state->writer != NULL)
	{
		ResourceOwnerForget(state->owner, PointerGetDatum(state->writer), &fragments_desc);
		tess_parquet_fragments_free(state->writer);
		state->writer = NULL;
	}
	if (state->opened)
	{
		CloseTransientFile(state->fd);
		state->opened = false;
	}
}

static void
write_rescan(CustomScanState *node)
{
	elog(ERROR, "the write node of a copy cannot be rescanned");
}

#if TESS_MPP
/*
 * A copy on every segment of the Greenplum family. The node stands on top
 * of the plan the core makes for the query of its own copy on every
 * segment, in the top slice, which runs on every segment; on each it
 * writes its input's rows into the segment's file at the target, its
 * tokens replaced, through the receiver of a copy by the backend alone,
 * adds them to the executor's count, which the coordinator sums, and
 * returns no row. The coordinator initializes the node and runs it not.
 */
typedef struct SegmentWriteState
{
	CustomScanState css;
	TupleDesc	columns;		/* the copy's columns, by their names */
	int32		compression;
	const char *target;			/* with the tokens */
	bool		done;
} SegmentWriteState;

static void segment_begin(CustomScanState *node, EState *estate, int eflags);
static TupleTableSlot *segment_exec(CustomScanState *node);
static void segment_end(CustomScanState *node);

static const CustomExecMethods segment_methods = {
	.CustomName = "TessParquetWrite",
	.BeginCustomScan = segment_begin,
	.ExecCustomScan = segment_exec,
	.EndCustomScan = segment_end,
	.ReScanCustomScan = write_rescan,
};

/*
 * Puts the write node on top of `plan`, a copy's on every segment, with
 * the copy's columns, the codec and the target; the node returns no
 * column.
 */
void
parquet_write_on_segments(PlannedStmt *plan, const char *target, int32 compression)
{
	CustomScan *cscan = makeNode(CustomScan);
	Plan	   *input = plan->planTree;
	List	   *names = NIL;
	List	   *types = NIL;
	List	   *typmods = NIL;

	/* The columns the copy writes; the junk ones come after them. */
	foreach_node(TargetEntry, entry, input->targetlist)
	{
		if (entry->resjunk)
			continue;
		names = lappend(names, makeString(pstrdup(entry->resname != NULL ?
												  entry->resname : "?column?")));
		types = lappend_oid(types, exprType((Node *) entry->expr));
		typmods = lappend_int(typmods, exprTypmod((Node *) entry->expr));
	}
	cscan->scan.plan.startup_cost = input->startup_cost;
	cscan->scan.plan.total_cost = input->total_cost;
	cscan->scan.plan.plan_rows = input->plan_rows;
	cscan->scan.plan.plan_width = input->plan_width;
	cscan->scan.plan.extParam = bms_copy(input->extParam);
	cscan->scan.plan.allParam = bms_copy(input->allParam);
	cscan->scan.scanrelid = 0;
	cscan->custom_plans = list_make1(input);
	cscan->custom_private = list_make5(names, types, typmods, makeInteger(compression),
									   makeString(pstrdup(target)));
	cscan->methods = &scan_methods;
	plan->planTree = &cscan->scan.plan;
}

static Node *
create_segment_state(CustomScan *cscan)
{
	SegmentWriteState *state = palloc0_object(SegmentWriteState);

	NodeSetTag(state, T_CustomScanState);
	state->css.methods = &segment_methods;
	return (Node *) state;
}

static void
segment_begin(CustomScanState *node, EState *estate, int eflags)
{
	SegmentWriteState *state = (SegmentWriteState *) node;
	CustomScan *cscan = (CustomScan *) node->ss.ps.plan;

	state->columns = columns_of(cscan);
	state->compression = intVal(lfourth(cscan->custom_private));
	state->target = strVal(list_nth(cscan->custom_private, 4));
	node->custom_ps = list_make1(ExecInitNode(linitial(cscan->custom_plans), estate, eflags));
}

static TupleTableSlot *
segment_exec(CustomScanState *node)
{
	SegmentWriteState *state = (SegmentWriteState *) node;
	PlanState  *input = linitial(node->custom_ps);
	DestReceiver *file;

	if (state->done)
		return ExecClearTuple(node->ss.ss_ScanTupleSlot);
	file = copy_file_begin(state->columns, parquet_segment_path(state->target),
						   state->compression);
	for (;;)
	{
		TupleTableSlot *slot = ExecProcNode(input);

		if (TupIsNull(slot))
			break;
		file->receiveSlot(slot, file);
	}
	node->ss.ps.state->es_processed += copy_file_end(file);

	/*
	 * A segment's reply names the rows the coordinator sums by the portal's
	 * tag, which only "SELECT" gets the count in: the segment runs the plan
	 * in a portal of its own, whose tag names the role of the command. Only
	 * that portal: a copy a function runs on a segment has none.
	 */
	if (Gp_role == GP_ROLE_EXECUTE && ActivePortal != NULL &&
		ActivePortal->queryDesc != NULL &&
		ActivePortal->queryDesc->estate == node->ss.ps.state)
		ActivePortal->commandTag = "SELECT";
	state->done = true;
	return ExecClearTuple(node->ss.ss_ScanTupleSlot);
}

static void
segment_end(CustomScanState *node)
{
	ExecEndNode(linitial(node->custom_ps));
}
#endif

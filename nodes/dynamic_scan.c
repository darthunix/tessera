/*
 * TessDynamicScan reads in batches the partitions of a table that one of
 * GPORCA's dynamic scans reads, on a fork of the Greenplum family. The
 * plan keeps the table's list of partitions; at each start the node takes
 * the partitions GPORCA chose when it planned, less those the query's
 * partition selectors left out, by the core's ExecFindMatchingSubPlans,
 * so that the core's code decides for every type of key, the default
 * partition and NULL keys. It then opens them one at a time: it reads a
 * heap partition by TessHeapScan's page loop (heap_pages.h), one
 * append-only by row or by column by the batches TessPack reads such a
 * table by (ao_reader.h), and closes it, its batch and its scan freed,
 * before it opens the next. Its batches hold the root table's columns by
 * the root's numbers: a partition whose columns differ, attached with a
 * dropped column or in another order, gives its columns through the
 * core's map of attributes by name. The node evaluates no clause: a
 * TessFilter above takes the scan's. See docs/greengage.md.
 */
#include "postgres.h"

#include "access/table.h"
#include "access/tableam.h"
#include "access/tupconvert.h"
#include "catalog/pg_inherits.h"
#include "commands/explain.h"
#include "executor/execPartition.h"
#include "executor/executor.h"
#include "executor/instrument.h"
#include "optimizer/optimizer.h"
#include "utils/memutils.h"
#include "utils/rel.h"

#include "tessera/plan.h"
#include "tessera/runtime.h"

#include "ao_reader.h"
#include "heap_pages.h"
#include "internal.h"
#include "registry.h"

#if TESS_MPP

#define DYNAMIC_SCAN_DATA "tessera.dynamic_scan"
#define DYNAMIC_SCAN_DATA_VERSION 1
#define DYNAMIC_SCAN_BATCH_ROWS 64

typedef struct DynamicScanState
{
	CustomScanState css;
	TessOutput *output;
	const TessRequest *request;
	int			capacity;
	/* A row-wise parent: whether a batch is published, its row served. */
	bool		rows;
	bool		published;
	int			served;
	TessBatch  *current;
	/*
	 * The plan's partitions, GPORCA's choice of them by their positions,
	 * and the parameters through which the selectors publish theirs.
	 */
	Oid		   *parts;
	int			nparts;
	Bitmapset  *selected;
	List	   *join_params;
	/*
	 * The choice of this start, made at its first execution in memory of
	 * its own, which the next choice frees; the last position taken, and
	 * whether none is left.
	 */
	bool		started;
	MemoryContext choice_context;
	Bitmapset  *chosen;
	int			part;
	bool		exhausted;
	/* Whether the parent reads each column of the root, by its number. */
	bool	   *read;
	/*
	 * The partition open, whether its scan ended, its page loop or, for
	 * one append-only, its batches, and the memory of what lives while it
	 * is open: the heap batch, the slot, the scan.
	 */
	Relation	partition;
	bool		partition_done;
	bool		blocks;
	TessHeapPages loop;
	TessAoBatch ao;
	MemoryContext partition_context;
	/*
	 * Where the partition's columns differ from the root's: column n of
	 * the root is the partition's attribute map[n] (0 for a column the
	 * root dropped), given through the batch mapped from the heap batch.
	 */
	AttrNumber *map;
	TessBatch	mapped;
	TessBatch  *inner;
} DynamicScanState;

static Node *dynamic_scan_create_state(CustomScan *cscan);
static void dynamic_scan_begin(CustomScanState *css, EState *estate, int eflags);
static TupleTableSlot *dynamic_scan_exec(CustomScanState *css);
static void dynamic_scan_end(CustomScanState *css);
static void dynamic_scan_rescan(CustomScanState *css);
static void dynamic_scan_explain(CustomScanState *css, List *ancestors, ExplainState *es);

const CustomScanMethods tess_dynamic_scan_scan_methods = {
	.CustomName = "TessDynamicScan",
	.CreateCustomScanState = dynamic_scan_create_state,
};

static const CustomExecMethods dynamic_scan_exec_methods = {
	.CustomName = "TessDynamicScan",
	.BeginCustomScan = dynamic_scan_begin,
	.ExecCustomScan = dynamic_scan_exec,
	.EndCustomScan = dynamic_scan_end,
	.ReScanCustomScan = dynamic_scan_rescan,
	.ExplainCustomScan = dynamic_scan_explain,
};

const TessNode tess_dynamic_scan_node = {
	TESS_ABI_INITIALIZER(TESS_NODE_ABI_VERSION, TessNode),
	.name = TESS_DYNAMIC_SCAN_NODE_NAME,
};

Plan *
tess_dynamic_scan_build(const DynamicSeqScan *scan, List *targets, int ncolumns)
{
	TessPlanConfig config = TESS_STRUCT_INITIALIZER(TessPlanConfig);
	TessLayout	layout = TESS_STRUCT_INITIALIZER(TessLayout);
	TessPlanWriter *writer = tess_plan_writer_create(DYNAMIC_SCAN_DATA,
													 DYNAMIC_SCAN_DATA_VERSION);

	tess_plan_write_node(writer, "parts", (Node *) scan->partOids);
	tess_plan_write_bitmap(writer, "selected", scan->selected_parts);
	tess_plan_write_int_list(writer, "join_params", scan->join_prune_paramids);
	layout.ncolumns = ncolumns;
	layout.ntargets = ncolumns;
	config.methods = &tess_dynamic_scan_scan_methods;
	config.layout_policy = TESS_LAYOUT_PROJECTED;
	config.explicit_layout = &layout;
	config.scanrelid = scan->seqscan.scanrelid;
	config.scan_tuple_is_relation = true;
	config.node_data = (Node *) tess_plan_writer_finish(writer);
	return tess_nodes_build(&tess_dynamic_scan_node, 0, NULL, targets, NIL, &config);
}

static Node *
dynamic_scan_create_state(CustomScan *cscan)
{
	DynamicScanState *state = (DynamicScanState *)
		newNode(sizeof(DynamicScanState), T_CustomScanState);

	state->css.methods = &dynamic_scan_exec_methods;
	return (Node *) state;
}

/* A column of the batch mapped: the partition's column of the root's. */
static void
mapped_get_column(TessBatch *batch, int column, const TessRowMask *rows,
				  TessColumnPurpose purpose, TessDatumColumn *result)
{
	DynamicScanState *state = (DynamicScanState *) batch->private_data;

	if (column < 0 || column >= RelationGetDescr(state->css.ss.ss_currentRelation)->natts ||
		state->map[column] <= 0 || state->inner == NULL)
		elog(ERROR, "TessDynamicScan has no column %d", column);
	state->inner->ops->get_datum_column(state->inner, state->map[column] - 1, rows,
										purpose, result);
}

/* The parent finished the batch mapped: the heap batch's pins go. */
static void
mapped_release(TessBatch *batch)
{
	DynamicScanState *state = (DynamicScanState *) batch->private_data;
	TessBatch  *inner = state->inner;

	state->inner = NULL;
	if (inner != NULL && inner->ops->release != NULL)
		inner->ops->release(inner);
}

static const TessBatchOps mapped_batch_ops = {
	TESS_ABI_INITIALIZER(TESS_BATCH_OPS_ABI_VERSION, TessBatchOps),
	.get_datum_column = mapped_get_column,
	.release = mapped_release,
};

static void
dynamic_scan_begin(CustomScanState *css, EState *estate, int eflags)
{
	DynamicScanState *state = (DynamicScanState *) css;
	CustomScan *cscan = castNode(CustomScan, css->ss.ps.plan);
	TessPlanInfo info = TESS_STRUCT_INITIALIZER(TessPlanInfo);
	TessPlanReader *reader;
	List	   *parts;
	int			index = 0;

	tess_node_require_forward(eflags, "TessDynamicScan");
	tess_plan_get_info(cscan, &info);
	if (info.node != &tess_dynamic_scan_node || info.nchildren != 0 ||
		css->ss.ss_currentRelation == NULL || cscan->custom_scan_tlist != NIL ||
		info.computed != NIL)
		elog(ERROR, "TessDynamicScan received a foreign plan");
	reader = tess_plan_reader_create((List *) info.node_data, DYNAMIC_SCAN_DATA,
									 DYNAMIC_SCAN_DATA_VERSION);
	parts = (List *) tess_plan_read_node(reader, "parts");
	state->selected = tess_plan_read_bitmap(reader, "selected");
	state->join_params = tess_plan_read_int_list(reader, "join_params");
	tess_plan_reader_finish(reader);
	if (parts == NIL || !IsA(parts, OidList))
		elog(ERROR, "TessDynamicScan received a foreign plan");
	state->nparts = list_length(parts);
	state->parts = palloc_array(Oid, state->nparts);
	foreach_oid(part, parts)
		state->parts[index++] = part;
	/* The columns the targets name, which a reader of blocks reads alone. */
	state->read = palloc0_array(bool, RelationGetDescr(css->ss.ss_currentRelation)->natts);
	foreach_node(Var, var, pull_var_clause((Node *) cscan->scan.plan.targetlist, 0))
	{
		if (var->varattno <= 0 ||
			var->varattno > RelationGetDescr(css->ss.ss_currentRelation)->natts)
			elog(ERROR, "TessDynamicScan received a foreign plan");
		state->read[var->varattno - 1] = true;
	}
	state->partition_context = AllocSetContextCreate(estate->es_query_cxt,
													 "TessDynamicScan partition",
													 ALLOCSET_DEFAULT_SIZES);
	state->choice_context = AllocSetContextCreate(estate->es_query_cxt,
												  "TessDynamicScan choice",
												  ALLOCSET_SMALL_SIZES);
	state->mapped.abi_version = TESS_BATCH_ABI_VERSION;
	state->mapped.struct_size = sizeof(TessBatch);
	state->mapped.ops = &mapped_batch_ops;
	state->mapped.private_data = state;
	state->output = tess_output_create(estate->es_query_cxt, &css->ss.ps,
									   css->ss.ps.ps_ResultTupleSlot, &info.layout);
}

/*
 * The partitions of this start: GPORCA's, less those the selectors left
 * out. The core's dynamic scan keeps its first choice on a rescan; the
 * node chooses at every start, which gives the same partitions, as a
 * join over a selector that may be read again stays the core's.
 */
static void
choose(DynamicScanState *state)
{
	/* The core's call leaves a set behind for each selector: a rescan frees them. */
	MemoryContext old;

	MemoryContextReset(state->choice_context);
	old = MemoryContextSwitchTo(state->choice_context);
	state->chosen = bms_copy(state->selected);
	/* No pruning state: the selectors' choice alone, as the core's scan. */
	if (state->join_params != NIL)
		state->chosen = bms_int_members(state->chosen,
										ExecFindMatchingSubPlans(NULL, state->css.ss.ps.state,
																 state->nparts,
																 state->join_params));
	MemoryContextSwitchTo(old);
	state->part = -1;
	state->exhausted = false;
	state->started = true;
}

/* Open the next partition chosen and begin its scan; false when none is left. */
static bool
open_next(DynamicScanState *state)
{
	Relation	root = state->css.ss.ss_currentRelation;
	Instrumentation *instrument = state->css.ss.ps.instrument;
	TessHeapBatchConfig config = TESS_STRUCT_INITIALIZER(TessHeapBatchConfig);
	TupleDesc	desc;
	MemoryContext old;

	if (state->exhausted)
		return false;
	state->part = bms_next_member(state->chosen, state->part);
	if (state->part < 0)
	{
		/* bms_next_member does not take its own end back. */
		state->exhausted = true;
		return false;
	}
	if (state->part >= state->nparts)
		elog(ERROR, "TessDynamicScan chose partition %d of %d", state->part, state->nparts);
	/* EXPLAIN ANALYZE's count, which the segments send to the coordinator. */
	if (instrument != NULL)
		instrument->numPartScanned++;
	state->partition = table_open(state->parts[state->part], AccessShareLock);
	state->blocks = tess_ao_reader_format(state->partition->rd_rel->relam) != NULL;
	if (state->partition->rd_rel->relkind != RELKIND_RELATION ||
		(state->partition->rd_tableam != GetHeapamTableAmRoutine() && !state->blocks))
		elog(ERROR, "TessDynamicScan cannot read partition \"%s\"",
			 RelationGetRelationName(state->partition));
	desc = RelationGetDescr(state->partition);
	old = MemoryContextSwitchTo(state->partition_context);
	state->map = convert_tuples_by_name_map_if_req(desc, RelationGetDescr(root),
												   gettext_noop("could not convert row type"));
	state->partition_done = false;
	if (state->blocks)
	{
		int			natts = RelationGetDescr(root)->natts;
		AttrNumber *columns = palloc_array(AttrNumber, natts);

		/* Column n of the root, the partition's attribute: the map done here. */
		for (int column = 0; column < natts; column++)
			columns[column] = !state->read[column] ? -1 :
				state->map == NULL ? column : state->map[column] - 1;
		tess_ao_batch_begin(&state->ao, state->partition,
							state->css.ss.ps.state->es_snapshot, natts, columns);
		state->map = NULL;
		MemoryContextSwitchTo(old);
		return true;
	}
	config.parent_context = state->partition_context;
	config.ncolumns = desc->natts;
	config.capacity = state->capacity;
	config.tuple_desc = desc;
	config.first_non_guaranteed_attr = 0;
	state->loop.heap = tess_heap_batch_create(&config);
	state->loop.landing = MakeSingleTupleTableSlot(desc, table_slot_callbacks(state->partition));
	MemoryContextSwitchTo(old);
	tess_heap_pages_begin(&state->loop,
						  table_beginscan(state->partition,
										  state->css.ss.ps.state->es_snapshot, 0, NULL));
	return true;
}

/*
 * Close the partition open: its batch's pins, its scan and its slot go,
 * then the memory of them. The batch given out was released before.
 */
static void
close_partition(DynamicScanState *state)
{
	if (state->partition == NULL)
		return;
	if (state->blocks)
		tess_ao_reader_end(state->ao.reader);
	else
	{
		tess_heap_batch_reset(state->loop.heap);
		ExecDropSingleTupleTableSlot(state->loop.landing);
		table_endscan(state->loop.scan);
	}
	memset(&state->loop, 0, sizeof(state->loop));
	memset(&state->ao, 0, sizeof(state->ao));
	table_close(state->partition, NoLock);
	state->partition = NULL;
	state->map = NULL;
	state->inner = NULL;
	MemoryContextReset(state->partition_context);
}

/* The next batch with rows, of the partition open or the next ones; NULL at the end. */
static TessBatch *
next_batch(DynamicScanState *state)
{
	for (;;)
	{
		TessBatch  *batch;

		if (state->partition == NULL && !open_next(state))
			return NULL;
		if (state->blocks)
		{
			batch = tess_ao_batch_next(&state->ao, state->capacity);
			if (batch != NULL)
				return batch;
		}
		else if (!state->partition_done)
		{
			tess_heap_batch_reset(state->loop.heap);
			if (!tess_heap_pages_fill(&state->loop, state->partition, state->capacity))
				state->partition_done = true;
			batch = tess_heap_batch_finish(state->loop.heap,
										   RelationGetRelid(state->partition));
			if (batch != NULL && state->map == NULL)
				return batch;
			if (batch != NULL)
			{
				state->inner = batch;
				state->mapped.rows = batch->rows;
				state->mapped.table_oid = batch->table_oid;
				state->mapped.values_stored = tess_batch_values_stored(batch);
				return &state->mapped;
			}
		}
		close_partition(state);
	}
}

static TupleTableSlot *
dynamic_scan_exec(CustomScanState *css)
{
	DynamicScanState *state = (DynamicScanState *) css;

	CHECK_FOR_INTERRUPTS();
	if (state->request == NULL)
	{
		state->request = tess_output_request(state->output);
		state->capacity = state->request->max_batch_rows > 0 ?
			Min(state->request->max_batch_rows, DYNAMIC_SCAN_BATCH_ROWS) :
			DYNAMIC_SCAN_BATCH_ROWS;
		state->rows = state->request->output_mode == TESS_OUTPUT_ROWS;
	}
	if (!state->started)
		choose(state);
	/* A row-wise parent takes the published batch's rows one at a time. */
	if (state->rows && state->published)
	{
		int			next = tess_row_mask_next(&state->current->rows, state->served);

		if (next >= 0)
		{
			state->served = next;
			return tess_output_select(state->output, next);
		}
		tess_output_finish(state->output);
	}
	tess_output_release(state->output);
	state->published = false;
	state->current = next_batch(state);
	if (state->current == NULL)
		return NULL;
	state->published = true;
	state->served = tess_row_mask_next(&state->current->rows, -1);
	return tess_output_publish(state->output, state->current);
}

static void
dynamic_scan_end(CustomScanState *css)
{
	DynamicScanState *state = (DynamicScanState *) css;

	tess_output_end(state->output);
	close_partition(state);
}

static void
dynamic_scan_rescan(CustomScanState *css)
{
	DynamicScanState *state = (DynamicScanState *) css;

	tess_output_clear(state->output);
	state->published = false;
	state->current = NULL;
	close_partition(state);
	state->started = false;
}

/* The partitions to scan of the table's, as the core prints them for its scan. */
static void
dynamic_scan_explain(CustomScanState *css, List *ancestors, ExplainState *es)
{
	DynamicScanState *state = (DynamicScanState *) css;
	Oid			root = RelationGetRelid(css->ss.ss_currentRelation);
	List	   *tables = find_all_inheritors(root, NoLock, NULL);

	ExplainPropertyInteger("Number of partitions to scan",
						   psprintf("(out of %d)", list_length(tables) - 1),
						   bms_num_members(state->selected), es);
}

#endif							/* TESS_MPP */

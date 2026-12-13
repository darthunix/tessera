/*
 * The foreign data wrapper tessera_parquet: its handler, its planning,
 * which expands the table's patterns, opens the files and maps the
 * columns a query reads, and the begin of its scan, which does so again,
 * so that a plan kept by a prepared statement reads the files as they are
 * when its scan begins. A table read on every segment of the Greenplum
 * family is planned without its files, which each segment finds when its
 * scan begins.
 */
#include "postgres.h"

#include "access/htup_details.h"
#include "access/parallel.h"
#include "access/sysattr.h"
#include "access/table.h"
#include "commands/explain.h"
#include "commands/explain_format.h"
#include "commands/explain_state.h"
#include "executor/executor.h"
#include "foreign/fdwapi.h"
#include "foreign/foreign.h"
#include "nodes/makefuncs.h"
#include <math.h>

#include "optimizer/cost.h"
#include "optimizer/optimizer.h"
#include "optimizer/paths.h"
#include "optimizer/pathnode.h"
#include "optimizer/planmain.h"
#include "optimizer/restrictinfo.h"
#include "utils/builtins.h"
#include "utils/rel.h"

#include "tessera_parquet.h"

PG_MODULE_MAGIC_EXT(.name = "tessera_parquet", .version = "0.1");

PG_FUNCTION_INFO_V1(tessera_parquet_handler);

/* What planning found of a table, kept for its paths and its plan. */
typedef struct PlannedTable
{
	List	   *patterns;		/* the option files */
	List	   *attnums;		/* the columns the query reads */
	List	   *paths;			/* the files the patterns matched */
	double		rows;			/* the rows of the files */
	ParquetFound found;			/* their groups and bytes */
	bool		segments;		/* read on every segment, paths NIL */
} PlannedTable;

/* The columns of `relid` a scan of `baserel` reads, as their numbers. */
static List *
columns_read(RelOptInfo *baserel, Oid relid)
{
	Bitmapset  *attrs = NULL;
	List	   *attnums = NIL;
	int			i = -1;

	pull_varattnos((Node *) baserel->reltarget->exprs, baserel->relid, &attrs);
	foreach_node(RestrictInfo, rinfo, baserel->baserestrictinfo)
		pull_varattnos((Node *) rinfo->clause, baserel->relid, &attrs);
	while ((i = bms_next_member(attrs, i)) >= 0)
	{
		AttrNumber	attnum = i + FirstLowInvalidHeapAttributeNumber;

		/* A whole-row reference reads every column not dropped. */
		if (attnum == 0)
		{
			Relation	rel = table_open(relid, NoLock);
			TupleDesc	desc = RelationGetDescr(rel);

			for (int a = 1; a <= desc->natts; a++)
			{
				if (!TupleDescAttr(desc, a - 1)->attisdropped)
					attnums = list_append_unique_int(attnums, a);
			}
			table_close(rel, NoLock);
		}
		else if (attnum > 0)
			attnums = list_append_unique_int(attnums, attnum);
	}
	return attnums;
}

/*
 * The rows of a table read on every segment, whose files the coordinator
 * does not see: the core's, the last ANALYZE's or before it its guess of
 * a table it cannot see; and the bytes the costs count, those rows times
 * the width of the columns read.
 */
static double
segments_estimate(RelOptInfo *baserel, ParquetFound *found)
{
	found->column_bytes = baserel->tuples * baserel->reltarget->width;
	found->file_bytes = found->column_bytes;
	return baserel->tuples;
}

/*
 * The segments among which a table's rows spread: the Greenplum family
 * counts the rows and the costs of a path on one of them, those of a
 * relation on all.
 */
static double
segment_share(const RelOptInfo *baserel)
{
#if TESS_MPP
	if (baserel->cdbpolicy != NULL && baserel->cdbpolicy->ptype == POLICYTYPE_PARTITIONED)
		return baserel->cdbpolicy->numsegments;
#endif
	return 1.0;
}

static void
rel_size(PlannerInfo *root, RelOptInfo *baserel, Oid foreigntableid)
{
	PlannedTable *planned = palloc0_object(PlannedTable);

	/* The source of a bridge loaded after the module. */
	parquet_register();
	planned->patterns = parquet_table_files(foreigntableid, &planned->segments);
	planned->attnums = columns_read(baserel, foreigntableid);
	if (planned->segments)
		planned->rows = segments_estimate(baserel, &planned->found);
	else
	{
		/* The table's files as they are now, each column the query reads
		 * mapped to each. */
		planned->paths = parquet_expand(planned->patterns);
		planned->rows = parquet_check_files(planned->paths, foreigntableid, planned->attnums,
											NULL, NULL, NULL, &planned->found);
	}
	/* The table's rows are its files' now, where planning sees them, not
	 * the last ANALYZE's: the statistics scale their distinct values by
	 * them. */
	baserel->tuples = planned->rows;
	baserel->rows = clamp_row_est(planned->rows *
								  clauselist_selectivity(root, baserel->baserestrictinfo,
														 0, JOIN_INNER, NULL));
	baserel->fdw_private = planned;
}

/* The share of the rows of a partial path of `workers` that one
 * participant takes, as the core's get_parallel_divisor counts it. */
static double
participants(int workers)
{
	double		divisor = workers;

	if (parallel_leader_participation && 1.0 - 0.3 * workers > 0)
		divisor += 1.0 - 0.3 * workers;
	return divisor;
}

/*
 * The cost of reading the chunks of the columns a scan reads, a page a
 * BLCKSZ bytes, and of forming a row of those columns out of the files'
 * rows, the core's cost of a tuple and of an operator a column.
 */
static void
scan_costs(const PlannedTable *planned, Cost *pages, Cost *per_row)
{
	*pages = seq_page_cost * ceil(planned->found.column_bytes / BLCKSZ);
	*per_row = cpu_tuple_cost + list_length(planned->attnums) * cpu_operator_cost;
}

/*
 * The wrapper's serial path, and, where the relation may be read in
 * parallel, its partial path, with the workers the core gives a scan of
 * the files' size; the source knows its tables by this function. The
 * wrapper reads every row of the files, forms the columns read, and the
 * core checks the clauses on each.
 */
void
parquet_get_foreign_paths(PlannerInfo *root, RelOptInfo *baserel, Oid foreigntableid)
{
	PlannedTable *planned = baserel->fdw_private;
	double		segments = segment_share(baserel);
	Cost		pages;
	Cost		per_row;
	Cost		startup = baserel->baserestrictcost.startup + baserel->reltarget->cost.startup;
	Cost		run;
	int			workers;

	scan_costs(planned, &pages, &per_row);
	run = (pages + planned->rows * (per_row + baserel->baserestrictcost.per_tuple) +
		   baserel->rows * baserel->reltarget->cost.per_tuple) / segments;
	add_path(baserel, (Path *) tess_create_foreignscan_path(root, baserel, NULL,
															clamp_row_est(baserel->rows / segments),
															0, startup, startup + run, NIL,
															baserel->lateral_relids, NULL, NIL,
															NIL));
	if (!baserel->consider_parallel || baserel->lateral_relids != NULL)
		return;
	workers = compute_parallel_worker(baserel, planned->found.file_bytes / BLCKSZ, -1,
									  max_parallel_workers_per_gather);
	if (workers > 0)
	{
		double		share = participants(workers);
		ForeignPath *partial = tess_create_foreignscan_path(root, baserel, NULL,
															clamp_row_est(baserel->rows / share),
															0, startup, startup + run / share,
															NIL, NULL, NULL, NIL, NIL);

		partial->path.parallel_aware = true;
		partial->path.parallel_workers = workers;
		add_partial_path(baserel, &partial->path);
	}
}

static ForeignScan *
plan(PlannerInfo *root, RelOptInfo *baserel, Oid foreigntableid, ForeignPath *best_path,
	 List *tlist, List *scan_clauses, Plan *outer_plan)
{
	return make_foreignscan(tlist, extract_actual_clauses(scan_clauses, false),
							baserel->relid, NIL, parquet_planned_list(baserel->fdw_private),
							NIL, NIL, outer_plan);
}

/*
 * What planning found, as a list a plan carries: the patterns and the
 * files' paths as strings, the columns read, the groups as a string, and
 * whether every segment reads the table, which parquet_planned_segments
 * reads.
 */
List *
parquet_planned_list(void *fdw_private)
{
	PlannedTable *planned = fdw_private;
	List	   *patterns = NIL;
	List	   *paths = NIL;

	foreach_ptr(char, pattern, planned->patterns)
	{
		tess_loop_turn("planned patterns");
		patterns = lappend(patterns, makeString(pattern));
	}
	foreach_ptr(char, path, planned->paths)
	{
		tess_loop_turn("planned paths");
		paths = lappend(paths, makeString(path));
	}
	return lappend(list_make4(patterns, planned->attnums, paths,
							  makeString(psprintf("%llu",
												  (unsigned long long) planned->found.groups))),
				   makeInteger(planned->segments));
}

/* Whether every segment reads the table of a list parquet_planned_list made. */
bool
parquet_planned_segments(List *planned)
{
	return intVal(list_nth(planned, 4)) != 0;
}

/*
 * The source's path for the wrapper's path `offered`, serial or partial,
 * which checks the clauses `exact`, on `checked` columns: the rows it
 * returns, those of the files the clauses' selectivity leaves, the others
 * left to TessFilter above it; and its costs, the chunks the wrapper
 * reads, its batches at a share of the wrapper's rows over the same
 * columns, and the targets PostgreSQL computes on the rows the relation
 * returns, at their whole cost; a participant's share for a partial path,
 * and a segment's for a table read on every segment.
 */
void
parquet_source_costs(PlannerInfo *root, const Path *offered, List *exact, int checked,
					 double *rows, Cost *startup, Cost *total)
{
	const PlannedTable *planned = offered->parent->fdw_private;
	double		share = (offered->parallel_workers > 0 ?
						 participants(offered->parallel_workers) : 1.0) *
		segment_share(offered->parent);
	Cost		pages;
	Cost		per_row;
	Selectivity passed = exact != NIL ?
		clauselist_selectivity(root, exact, 0, JOIN_INNER, NULL) : 1.0;
	double		selected = planned->rows * passed;
	Cost		checks;
	Cost		made;

	const PathTarget *target = offered->parent->reltarget;

	scan_costs(planned, &pages, &per_row);
	/*
	 * The columns of the clauses it checks are read for every row and
	 * their clauses checked on the stored values; every column read is
	 * costed as made for the rows that pass, at the batches' share of a
	 * row's cost; TessFilter adds the clauses left.
	 */
	checks = planned->rows * (checked + list_length(exact)) * cpu_operator_cost;
	made = selected * per_row;
	*rows = clamp_row_est(selected / share);
	*startup = target->cost.startup;
	*total = *startup + (pages + (checks + made) * PARQUET_BATCH_SHARE +
						 offered->parent->rows * target->cost.per_tuple) / share;
}

/* The strings of a list of String nodes. */
List *
parquet_strings(List *nodes)
{
	List	   *strings = NIL;

	foreach_node(String, node, nodes)
	{
		tess_loop_turn("planned strings");
		strings = lappend(strings, strVal(node));
	}
	return strings;
}

/*
 * The lines of EXPLAIN of both scans: the files and groups planned, with
 * VERBOSE the files' paths, and with ANALYZE the groups read.
 */
void
parquet_explain_files(List *planned, const ParquetScan *scan, ExplainState *es)
{
	/* Each segment's files, which only its scan finds. */
	if (parquet_planned_segments(planned))
	{
		ExplainPropertyList("Parquet Paths", parquet_strings(linitial(planned)), es);
		return;
	}
	ExplainPropertyInteger("Parquet Files", NULL, list_length(lthird(planned)), es);
	ExplainPropertyUInteger("Row Groups", NULL, strtou64(strVal(lfourth(planned)), NULL, 10), es);
	if (es->verbose)
		ExplainPropertyList("Parquet File Paths", parquet_strings(lthird(planned)), es);
	if (es->analyze && scan != NULL)
		ExplainPropertyUInteger("Row Groups Read", NULL,
								parquet_scan_counts(scan)[PARQUET_GROUPS_READ], es);
}

static void
begin_scan(ForeignScanState *node, int eflags)
{
	ForeignScan *scan = (ForeignScan *) node->ss.ps.plan;

	if (eflags & EXEC_FLAG_EXPLAIN_ONLY)
		return;
	/* A worker reads the leader's list, which it is given after its begin. */
	if (IsParallelWorker() && node->ss.ps.plan->parallel_aware)
		return;
	node->fdw_state = parquet_scan_begin(RelationGetRelid(node->ss.ss_currentRelation),
										 parquet_strings(linitial(scan->fdw_private)),
										 lsecond(scan->fdw_private),
										 parquet_planned_segments(scan->fdw_private));
}

static void
explain(ForeignScanState *node, ExplainState *es)
{
	parquet_explain_files(((ForeignScan *) node->ss.ps.plan)->fdw_private, node->fdw_state, es);
}

static TupleTableSlot *
iterate(ForeignScanState *node)
{
#if TESS_MPP
	if (unlikely(node->fdw_state == NULL))
		parquet_scan_elsewhere();
#endif
	return parquet_scan_next(node->fdw_state, node->ss.ss_ScanTupleSlot);
}

static void
rescan(ForeignScanState *node)
{
	if (node->fdw_state != NULL)
		parquet_scan_rescan(node->fdw_state);
}

static void
end_scan(ForeignScanState *node)
{
	if (node->fdw_state != NULL)
		parquet_scan_end(node->fdw_state);
}

/* Every table of the wrapper may be read in a worker. */
static bool
parallel_safe(PlannerInfo *root, RelOptInfo *rel, RangeTblEntry *rte)
{
	return true;
}

static Size
estimate_dsm(ForeignScanState *node, ParallelContext *pcxt)
{
	return parquet_scan_estimate(node->fdw_state, pcxt->nworkers);
}

static void
initialize_dsm(ForeignScanState *node, ParallelContext *pcxt, void *coordinate)
{
	parquet_scan_share(node->fdw_state, coordinate, pcxt, node->ss.ps.state->es_query_cxt);
}

static void
reinitialize_dsm(ForeignScanState *node, ParallelContext *pcxt, void *coordinate)
{
	parquet_scan_reshare(node->fdw_state, pcxt, node->ss.ps.state->es_query_cxt);
}

static void
initialize_worker(ForeignScanState *node, shm_toc *toc, void *coordinate)
{
	ForeignScan *scan = (ForeignScan *) node->ss.ps.plan;

	node->fdw_state = parquet_scan_attach(RelationGetRelid(node->ss.ss_currentRelation),
										  lsecond(scan->fdw_private), coordinate,
										  node->ss.ps.state->es_query_cxt);
}

static void
shutdown_scan(ForeignScanState *node)
{
	if (node->fdw_state != NULL)
		parquet_scan_unshare(node->fdw_state);
}

Datum
tessera_parquet_handler(PG_FUNCTION_ARGS)
{
	FdwRoutine *routine = makeNode(FdwRoutine);

	routine->GetForeignRelSize = rel_size;
	routine->GetForeignPaths = parquet_get_foreign_paths;
	routine->GetForeignPlan = plan;
	routine->BeginForeignScan = begin_scan;
	routine->IterateForeignScan = iterate;
	routine->ReScanForeignScan = rescan;
	routine->EndForeignScan = end_scan;
	routine->ExplainForeignScan = explain;
	routine->AnalyzeForeignTable = parquet_analyze;
	routine->IsForeignScanParallelSafe = parallel_safe;
	routine->EstimateDSMForeignScan = estimate_dsm;
	routine->InitializeDSMForeignScan = initialize_dsm;
	routine->ReInitializeDSMForeignScan = reinitialize_dsm;
	routine->InitializeWorkerForeignScan = initialize_worker;
	routine->ShutdownForeignScan = shutdown_scan;
	PG_RETURN_POINTER(routine);
}

#include "postgres.h"

#include <math.h>

#include "access/genam.h"
#include "access/heapam.h"
#include "access/parallel.h"
#include "access/relscan.h"
#include "access/stratnum.h"
#include "access/table.h"
#include "access/tableam.h"
#include "catalog/pg_am_d.h"
#include "catalog/pg_index.h"
#include "catalog/pg_statistic.h"
#include "commands/explain.h"
#include "commands/explain_format.h"
#include "executor/executor.h"
#include "nodes/tidbitmap.h"
#include "optimizer/cost.h"
#include "optimizer/optimizer.h"
#include "optimizer/plancat.h"
#include "parser/parsetree.h"
#include "pgstat.h"
#include "storage/bufmgr.h"
#include "storage/bufpage.h"
#include "storage/condition_variable.h"
#include "storage/shm_toc.h"
#include "storage/spin.h"
#include "utils/lsyscache.h"
#include "utils/rel.h"
#include "utils/syscache.h"
#include "utils/typcache.h"
#include "utils/wait_event.h"

#include "tessera/runtime.h"

#include "heap_pages.h"
#if PG_VERSION_NUM < 200000
#include "access/visibilitymap.h"
#include "storage/predicate.h"
#include "utils/builtins.h"
#endif

#include "internal.h"

/*
 * TessHeapScan reads a heap relation in batches, for a batch-aware parent
 * or, row by row from each batch, for any other.
 * It lets the core's scan bring one page at a time into memory, prune it
 * and decide which tuples are visible, then publishes the page's visible
 * tuples as heap batches, up to 64 rows each, that pin the page and
 * deform a column only when a consumer asks for it. The node evaluates no
 * clause: a filter above takes those its reading leaves, or none is
 * left. A row-wise parent gets each batch's rows from the columns of
 * its targets, taken once per batch: the page is still pinned once and a
 * column deformed only when a target reads it, which makes the node
 * faster than the core's scan there too (docs/nodes.md). Under a Gather,
 * the participants share the core's parallel
 * scan descriptor, which hands each of them its own pages, and the
 * leader reports the counters of all of them. With one child, the core's
 * plan of a bitmap of an index (Bitmap Index Scan, BitmapAnd, BitmapOr),
 * the node reads the pages of that bitmap instead of all of them: the
 * core's bitmap scan brings each in, finds its visible tuples (those the
 * bitmap names, or all of a lossy page's) and leaves them in the page's
 * list, as its page-at-a-time scan does, and the batches are taken from
 * it the same way; a filter above evaluates every clause of the
 * relation, the index's recheck among them. With the core's index scan
 * as its child, stripped of clauses and projection, the node takes the
 * rows that scan returns, in the index's order, into batches of rows of
 * any pages, each pinned by the batch: the core keeps the index's keys,
 * parameters and rechecks, the node saves the slot's rows their copies,
 * deforms the columns asked for and lets the filter above run in batches.
 * With the core's index-only scan as its child, the node drives that
 * scan itself, as IndexOnlyNext does but without its ExecScan and a call
 * of the node a row: the table AM fills the child's slot from the index
 * tuple, and the node copies it into a batch of the index's columns.
 * See docs/nodes.md.
 */
#define HEAP_SCAN_BATCH_ROWS 64

/*
 * The lookup mode follows the core's scans of PostgreSQL 18 and later, a
 * lookup's index scan begun with its instrumentation; on an older core
 * the node leaves it to the core. The bitmap, index and index-only modes
 * run on every core. From 18 the table AM iterates a bitmap and returns
 * the first tuple of each page it reads (HEAP_BITMAP_IN_AM); before, the
 * node iterates the bitmap itself and hands the table one page at a time,
 * of which the AM returns no tuple. Before 18 the scans begin without
 * instrumentation and, as on 18, with no flags (SCAN_FLAGS).
 */
#define HEAP_BITMAP_IN_AM (TESS_PG_MAJOR >= 18)
#define HEAP_LOOKUP_MODE (TESS_PG_MAJOR >= 18)

/*
 * A parallel bitmap's shared state, as the core's ParallelBitmapHeapState
 * (private to nodeBitmapHeapscan.c): the shared iterator in the query's
 * shared memory once the bitmap is built, and who builds it.
 */
typedef enum SharedBitmapBuild
{
	BITMAP_INITIAL,
	BITMAP_BUILDING,
	BITMAP_BUILT,
} SharedBitmapBuild;

typedef struct SharedBitmap
{
	dsa_pointer iterator;
	slock_t		mutex;
	SharedBitmapBuild build;
	ConditionVariable cv;
} SharedBitmap;

/* The counters every participant of a parallel scan shares. */
enum
{
	HEAP_SCAN_RAN,
	HEAP_SCAN_CAPACITY,
	HEAP_SCAN_BATCHES,
	HEAP_SCAN_PAGES,
	HEAP_SCAN_DEFORMED,
	HEAP_SCAN_RESTARTED,
	HEAP_SCAN_COMPUTED,
	HEAP_SCAN_EXACT,
	HEAP_SCAN_LOSSY,
	HEAP_SCAN_NCOUNTERS
};

typedef struct HeapScanState
{
	CustomScanState css;
	TessOutput *output;
	TessLayout	layout;
	/*
	 * The page loop: its scan begun in the shared memory callbacks, or at
	 * the first execution.
	 */
	TessHeapPages loop;
	/* The counters of every participant, in a parallel plan. */
	TessSharedStats *stats;
	/* The targets PostgreSQL asks the node to compute, or NULL. */
	TessProjection *projection;
	/* The relation's row as the scan tuple: attribute n is column n. */
	TessLayout	relation;
	const TessRequest *request;
	int			capacity;
	bool		exhausted;
	/* Rows the parent needs at most in this scan, or -1; rows given so far. */
	int64		tuples_needed;
	int64		produced;
	uint64		batches;
	/* A row-wise parent: the batch being served, its next row, its targets' columns. */
	bool		rows;
	TessBatch  *active;
	int			next_row;
	TessDatumColumn *columns;
	/*
	 * Bitmap mode: the plan of the bitmap, the bitmap once built (by this
	 * participant), the shared state of a parallel one, and the pages read
	 * whole (lossy) and by their tuples (exact).
	 */
	PlanState  *bitmap_plan;
	TIDBitmap  *tbm;
	SharedBitmap *shared_bitmap;
#if !HEAP_BITMAP_IN_AM
	/* Before 18, the node's own iterator of the bitmap, until its end. */
	TBMIterator *tbm_iterator;
#endif
	/* Index mode: the core's index scan, whose rows the node takes. */
	PlanState  *index_plan;
	/*
	 * Index-only mode: the core's index-only scan, whose scan the node
	 * drives; a builder of batches of the index's columns, the batch it
	 * finished, and the batch given out, whose column n is the relation's
	 * attribute n + 1, the index's column index_columns[n] (-1 for one the
	 * index does not return).
	 */
	IndexOnlyScanState *ios_plan;
	TessBuilder *builder;
	TessBatch  *built;
	TessBatch	ios_batch;
	int		   *index_columns;
	uint64		exact_pages;
	uint64		lossy_pages;
	/*
	 * Lookup mode: the index scanned for the arrays of keys a join gives
	 * (tess_heap_lookup), its one scan key, whether a call gave it keys
	 * since the last rescan, and the btree's descents.
	 */
	bool		lookup;
	Oid			lookup_index_id;
	Relation	lookup_index;
	IndexScanDesc lookup_scan;
	ScanKeyData lookup_key;
	bool		lookup_armed;
#if TESS_PG_MAJOR >= 18
	IndexScanInstrumentation lookup_instrument;
#endif
} HeapScanState;

static CustomPath *heap_scan_rows(PlannerInfo *root, Path *path);
#if PG_VERSION_NUM >= 190000
static uint32 heap_scan_flags(HeapScanState *state);

/*
 * The last argument of the core's scans, its hint that the query only
 * reads the relation. PostgreSQL 18's scans take no flags.
 */
#define SCAN_FLAGS(state) , heap_scan_flags(state)
#else
#define SCAN_FLAGS(state)
#endif
static int *index_only_columns(HeapScanState *state, IndexOnlyScan *plan);
static bool next_plain_page(TessHeapPages *loop);
static Plan *heap_scan_plan(PlannerInfo *root, RelOptInfo *rel,
							CustomPath *best_path, List *tlist, List *clauses,
							List *custom_plans);
static Node *heap_scan_create_state(CustomScan *cscan);
static void heap_scan_begin(CustomScanState *css, EState *estate, int eflags);
static TupleTableSlot *heap_scan_exec(CustomScanState *css);
static void heap_scan_end(CustomScanState *css);
static void heap_scan_rescan(CustomScanState *css);
static void heap_scan_explain(CustomScanState *css, List *ancestors,
							  ExplainState *es);
static Size heap_scan_estimate_dsm(CustomScanState *css, ParallelContext *pcxt);
static void heap_scan_initialize_dsm(CustomScanState *css, ParallelContext *pcxt,
									 void *coordinate);
static void heap_scan_reinitialize_dsm(CustomScanState *css,
									   ParallelContext *pcxt, void *coordinate);
static void heap_scan_initialize_worker(CustomScanState *css, shm_toc *toc,
										void *coordinate);
static void heap_scan_shutdown(CustomScanState *css);

static const CustomPathMethods heap_scan_path_methods = {
	.CustomName = "TessHeapScan",
	.PlanCustomPath = heap_scan_plan,
};

const CustomScanMethods tess_heap_scan_scan_methods = {
	.CustomName = "TessHeapScan",
	.CreateCustomScanState = heap_scan_create_state,
};

static const CustomExecMethods heap_scan_exec_methods = {
	.CustomName = "TessHeapScan",
	.BeginCustomScan = heap_scan_begin,
	.ExecCustomScan = heap_scan_exec,
	.EndCustomScan = heap_scan_end,
	.ReScanCustomScan = heap_scan_rescan,
	.ExplainCustomScan = heap_scan_explain,
	.EstimateDSMCustomScan = heap_scan_estimate_dsm,
	.InitializeDSMCustomScan = heap_scan_initialize_dsm,
	.ReInitializeDSMCustomScan = heap_scan_reinitialize_dsm,
	.InitializeWorkerCustomScan = heap_scan_initialize_worker,
	.ShutdownCustomScan = heap_scan_shutdown,
};

/* The parent needs at most tuples_needed rows: read no more than that. */
static void
heap_scan_set_tuple_bound(CustomScanState *css, int64 tuples_needed)
{
	HeapScanState *state = (HeapScanState *) css;

	state->tuples_needed = tuples_needed < 0 ? -1 : tuples_needed;
}

const TessNode tess_heap_scan_node = {
	TESS_ABI_INITIALIZER(TESS_NODE_ABI_VERSION, TessNode),
	.name = TESS_HEAP_SCAN_NODE_NAME,
	.set_tuple_bound = heap_scan_set_tuple_bound,
	.scan_rows = heap_scan_rows,
};

/*
 * Whether the relation is a plain heap table and the target columns of it
 * or expressions over them, which the node computes.
 */
static bool
plain_heap_relation(PlannerInfo *root, RelOptInfo *rel, const PathTarget *target)
{
	RangeTblEntry *rte;
	Relation	relation;
	bool		heap;

	if (root == NULL || rel == NULL || target == NULL || !IS_SIMPLE_REL(rel) ||
		rel->rtekind != RTE_RELATION)
		return false;
	rte = planner_rt_fetch(rel->relid, root);
	if (rte->relkind != RELKIND_RELATION || rte->inh ||
		rte->tablesample != NULL)
		return false;
	foreach_ptr(Var, var, pull_var_clause((Node *) target->exprs,
										  PVC_RECURSE_AGGREGATES |
										  PVC_RECURSE_WINDOWFUNCS |
										  PVC_RECURSE_PLACEHOLDERS))
	{
		if (var->varno != rel->relid || var->varattno <= 0 ||
			var->varlevelsup != 0)
			return false;
	}
	/* The planner holds the lock; the executor reads pages as the heap AM. */
	relation = table_open(rte->relid, NoLock);
	heap = relation->rd_tableam == GetHeapamTableAmRoutine();
	table_close(relation, NoLock);
	return heap;
}

/*
 * Whether the path is a sequential scan of a plain heap table. A stand-in
 * path of a test has neither a relation nor a target.
 */
static bool
plain_heap_scan(PlannerInfo *root, const Path *path)
{
	return path->pathtype == T_SeqScan &&
		plain_heap_relation(root, path->parent, path->pathtarget);
}

/*
 * The core's get_parallel_divisor: the share of one participant. A copy of
 * the function of optimizer/path/costsize.c, static there; keep it in step
 * with the core, whose body is the same from PostgreSQL 12 to 20devel
 * (checked 2026-09-30).
 */
double
tess_parallel_divisor(const Path *path)
{
	double		divisor = path->parallel_workers;

	if (parallel_leader_participation)
	{
		double		leader_contribution = 1.0 - 0.3 * path->parallel_workers;

		if (leader_contribution > 0)
			divisor += leader_contribution;
	}
	return divisor;
}

/*
 * The path starts at the core scan's cost: a parent that asked for a
 * batch input over the scan costs its own work, and the scan planner
 * prices the scans it adds by the scan model (scan_planner.c,
 * rank_scans). A partial scan's path is parallel-aware, as the template
 * is, and gives each participant its share of the rows.
 */
static CustomPath *
heap_scan_rows(PlannerInfo *root, Path *path)
{
	TessPathConfig config = TESS_STRUCT_INITIALIZER(TessPathConfig);
	CustomPath *scan;
	double		rows = path->parent->tuples / tess_rel_segments(path->parent);

	if (!plain_heap_scan(root, path))
		return NULL;
	config.template_path = path;
	config.methods = &heap_scan_path_methods;
	config.node = &tess_heap_scan_node;
	/* Expressions in the targets are computed over the batches. */
	config.flags = CUSTOMPATH_SUPPORT_PROJECTION;
	scan = tess_path_create(&config);
	/* Every row of the relation comes out: the node evaluates no clause. */
	if (path->parallel_workers > 0)
		rows /= tess_parallel_divisor(path);
	scan->path.rows = clamp_row_est(rows);
	return scan;
}

/*
 * Whether every index of the bitmap is BRIN, whose bitmap names whole
 * pages (lossy), every row of which the scan reads.
 */
bool
tess_bitmap_only_brin(Path *bitmapqual)
{
	if (IsA(bitmapqual, BitmapAndPath))
	{
		foreach_ptr(Path, child, ((BitmapAndPath *) bitmapqual)->bitmapquals)
			if (!tess_bitmap_only_brin(child))
				return false;
		return true;
	}
	if (IsA(bitmapqual, BitmapOrPath))
	{
		foreach_ptr(Path, child, ((BitmapOrPath *) bitmapqual)->bitmapquals)
			if (!tess_bitmap_only_brin(child))
				return false;
		return true;
	}
	return IsA(bitmapqual, IndexPath) &&
		((IndexPath *) bitmapqual)->indexinfo->relam == BRIN_AM_OID;
}

#ifdef BITMAP_AM_OID
/*
 * Whether an index of the bitmap is Greengage's bitmap index, which
 * returns a stream of TIDs in place of a TIDBitmap, as does an AND or an
 * OR with such a stream. The node reads one kind of bitmap; the core
 * reads a stream.
 */
static bool
bitmap_holds_stream(Path *bitmapqual)
{
	List	   *children = IsA(bitmapqual, BitmapAndPath) ?
		((BitmapAndPath *) bitmapqual)->bitmapquals :
		IsA(bitmapqual, BitmapOrPath) ? ((BitmapOrPath *) bitmapqual)->bitmapquals : NIL;

	foreach_ptr(Path, child, children)
		if (bitmap_holds_stream(child))
			return true;
	return IsA(bitmapqual, IndexPath) &&
		((IndexPath *) bitmapqual)->indexinfo->relam == BITMAP_AM_OID;
}
#endif

/*
 * The node's scan of the pages of a bitmap in place of the core's bitmap
 * heap scan, with the target given (the relation's columns and the
 * clauses'): the core's path, which the caller copied (add_path frees a
 * path another dominates), is the child, whose plan's bitmap the node
 * takes; its rows are the tuples the bitmap's pages give, before any
 * clause. NULL for a relation the node does not read, or for a bitmap
 * whose pages the planner expects to give fewer than two tuples each:
 * then a page costs the node a pin of its own besides the one the core's
 * scan takes, which its batches do not make up for (a bitmap of 1.4
 * tuples a page, 14 500 pages, took 9 % more than the core's scan). The
 * bound is tessera.bitmap_page_rows, 2 by default. NULL too for a bitmap
 * of Greengage's bitmap index, and for a parallel bitmap before 18.
 */

Path *
tess_heap_bitmap_path(PlannerInfo *root, BitmapHeapPath *bitmap, PathTarget *target)
{
	TessPathConfig config = TESS_STRUCT_INITIALIZER(TessPathConfig);
	RelOptInfo *rel = bitmap->path.parent;
	Path		template = bitmap->path;
	CustomPath *scan;
	double		tuples;

	double		pages;

	if (!plain_heap_relation(root, rel, target))
		return NULL;
#ifdef BITMAP_AM_OID
	if (bitmap_holds_stream(bitmap->bitmapqual))
		return NULL;
#endif
#if !HEAP_BITMAP_IN_AM
	/* The node's iterator of a bitmap before 18 is its own. */
	if (bitmap->path.parallel_aware)
		return NULL;
#endif
	pages = compute_bitmap_pages(root, rel, bitmap->bitmapqual, 1.0, NULL, &tuples);
	/*
	 * A BRIN bitmap's pages give all their rows, which the core's estimate
	 * of the tuples fetched, the index's selectivity, leaves out: a week of
	 * 14 000 rows over pages of 138 each looked like fewer than two a page.
	 */
	if (tess_bitmap_only_brin(bitmap->bitmapqual) && rel->pages > 0)
		tuples = pages * rel->tuples / rel->pages;
	if (pages <= 0 || tuples / pages < tess_bitmap_page_rows)
		return NULL;
	template.pathtarget = target;
	template.pathkeys = NIL;
	config.template_path = &template;
	config.methods = &heap_scan_path_methods;
	config.node = &tess_heap_scan_node;
	config.flags = CUSTOMPATH_SUPPORT_PROJECTION;
	config.children = list_make1(bitmap);
	scan = tess_path_create(&config);
	/* A partial bitmap's path gives each participant its share, as the node's does. */
	scan->path.rows = clamp_row_est(tuples / (bitmap->path.parallel_workers > 0 ?
											  tess_parallel_divisor(&bitmap->path) : 1.0));
	return &scan->path;
}

/*
 * The correlation of a btree index's order with the table's, as the
 * core's btcost_correlation takes it: its first column's, from the
 * statistics, three quarters of it for several columns; 0 when unknown.
 * Another kind of index, BRIN above all, takes its first column's by the
 * type's default order: rows its conditions select lie as closely in the
 * table's pages whatever the index (a BRIN bitmap of five months of
 * bench_idx's ordered days read 2 304 pages, which the correlation of 0
 * put at all 14 511).
 */
double
tess_index_correlation(PlannerInfo *root, IndexOptInfo *index)
{
	RangeTblEntry *rte = planner_rt_fetch(index->rel->relid, root);
	HeapTuple	stats;
	AttStatsSlot slot;
	Oid			sortop;
	double		correlation = 0;

	if (index->nkeycolumns < 1 || index->indexkeys[0] <= 0)
		return 0;
	stats = SearchSysCache3(STATRELATTINH, ObjectIdGetDatum(rte->relid),
							Int16GetDatum(index->indexkeys[0]), BoolGetDatum(rte->inh));
	if (!HeapTupleIsValid(stats))
		return 0;
	sortop = index->relam == BTREE_AM_OID ?
		get_opfamily_member(index->opfamily[0], index->opcintype[0],
							index->opcintype[0], BTLessStrategyNumber) :
		lookup_type_cache(index->opcintype[0], TYPECACHE_LT_OPR)->lt_opr;
	if (OidIsValid(sortop) &&
		get_attstatsslot(&slot, stats, STATISTIC_KIND_CORRELATION, sortop,
						 ATTSTATSSLOT_NUMBERS))
	{
		correlation = fabs(slot.numbers[0]) * (index->nkeycolumns > 1 ? 0.75 : 1.0);
		free_attstatsslot(&slot);
	}
	ReleaseSysCache(stats);
	return correlation;
}

/*
 * An index scan the node takes: one whose rows come mostly in runs of a
 * page, where the batch pins a page once for its run (an index of a
 * scattered column pinned a page a row besides the core scan's pin: 21 %
 * more than the core's), and many of them, since the node's setup costs
 * each query a few microseconds more (one row of an index took 11 against
 * 6, the first 10 of an order 12 against 8): at least
 * tessera.index_min_correlation (0.8) and tessera.index_min_rows (1000).
 * An index-only scan pins no page of the table for its rows: any
 * correlation will do.
 */

/*
 * The node over the core's index scan or index-only scan, in its order,
 * with the target given: the core's path, which the caller copied, is the
 * child, whose plan the node keeps without clauses (and, for an index
 * scan, its projection); its rows are the tuples the index's conditions
 * select, before any other clause. NULL for a relation the node does not
 * read, an ordering by distance, or a scan the node does not take (above).
 */
Path *
tess_heap_index_path(PlannerInfo *root, IndexPath *index, PathTarget *target)
{
	TessPathConfig config = TESS_STRUCT_INITIALIZER(TessPathConfig);
	RelOptInfo *rel = index->path.parent;
	Path		template = index->path;
	CustomPath *scan;
	/* A segment's rows on the family, as the core's paths count them. */
	double		rows = index->indexselectivity * rel->tuples / tess_rel_segments(rel);

	if (root->limit_tuples >= 0)
		rows = Min(rows, root->limit_tuples);
	/*
	 * The index mode takes the table's tuple as the page holds it, through
	 * the core's scan given the relation's columns (build_physical_tlist),
	 * which a relation with a dropped or missing column does not have.
	 */
	if ((index->path.pathtype != T_IndexScan && index->path.pathtype != T_IndexOnlyScan) ||
		index->indexorderbys != NIL || !plain_heap_relation(root, rel, target) ||
		(index->path.pathtype == T_IndexScan && build_physical_tlist(root, rel) == NIL) ||
		rows < tess_index_min_rows ||
		(index->path.pathtype == T_IndexScan && tess_index_min_correlation > 0 &&
		 tess_index_correlation(root, index->indexinfo) < tess_index_min_correlation))
		return NULL;
	template.pathtarget = target;
	config.template_path = &template;
	config.methods = &heap_scan_path_methods;
	config.node = &tess_heap_scan_node;
	config.flags = CUSTOMPATH_SUPPORT_PROJECTION;
	config.children = list_make1(index);
	scan = tess_path_create(&config);
	/*
	 * A parallel index scan's path gives each participant its share, and so
	 * does the node over it; its callbacks keep only the shared counters.
	 */
	scan->path.rows = clamp_row_est(index->indexselectivity * rel->tuples /
									tess_rel_segments(rel) /
									(index->path.parallel_workers > 0 ?
									 tess_parallel_divisor(&index->path) : 1.0));
	return &scan->path;
}

/*
 * The plan data of a lookup scan: the index and its scan key's equality,
 * as the core's index scan builds an array key (ExecIndexBuildScanKeys):
 * the operator's function, its right-hand type, its input collation.
 */
List *
tess_heap_lookup_data(Oid index, Oid opfuncid, Oid subtype, Oid collation)
{
	return list_make4_oid(index, opfuncid, subtype, collation);
}

/*
 * The node in lookup mode over the relation: no child, a scan of the index
 * that the plan data names for the keys a join gives. Its rows are those
 * of one lookup, its cost the join's to count; it is not parallel-aware,
 * each participant looking up its own keys.
 */
Path *
tess_heap_lookup_path(PlannerInfo *root, RelOptInfo *rel, PathTarget *target,
					  List *lookup, double rows)
{
	TessPathConfig config = TESS_STRUCT_INITIALIZER(TessPathConfig);
	Path		template = {0};

	if (!plain_heap_relation(root, rel, target))
		return NULL;
	template.type = T_CustomPath;
	template.pathtype = T_CustomScan;
	template.parent = rel;
	template.pathtarget = target;
	template.parallel_safe = rel->consider_parallel;
	template.rows = clamp_row_est(rows);
	config.template_path = &template;
	config.methods = &heap_scan_path_methods;
	config.node = &tess_heap_scan_node;
	config.flags = CUSTOMPATH_SUPPORT_PROJECTION;
	config.node_data = (Node *) lookup;
	return &tess_path_create(&config)->path;
}

/*
 * Every relation column is a batch column and the relation's row is the
 * scan tuple; the targets, PostgreSQL's projection among them, are derived
 * from it when the plan is read. A bitmap's scan keeps the bitmap's plan
 * of the core's bitmap heap scan as its child, and none of the rest; an
 * index scan below is kept whole but for its clauses, which the filter
 * above evaluates, and its projection: its targets are the relation's
 * columns, so that it returns the tuple as the page holds it.
 */
static Plan *
heap_scan_plan(PlannerInfo *root, RelOptInfo *rel, CustomPath *best_path,
			   List *tlist, List *clauses, List *custom_plans)
{
	TessHeapScanPlan plan = {0};

	if (custom_plans != NIL)
	{
		Plan	   *bitmap = linitial(custom_plans);

		if (list_length(custom_plans) == 1 && IsA(bitmap, IndexScan))
		{
			bitmap->qual = NIL;
			bitmap->targetlist = build_physical_tlist(root, rel);
		}
		else if (list_length(custom_plans) == 1 && IsA(bitmap, IndexOnlyScan))
			bitmap->qual = NIL;
		else if (list_length(custom_plans) != 1 || !IsA(bitmap, BitmapHeapScan) ||
				 outerPlan(bitmap) == NULL)
			elog(ERROR, "TessHeapScan expected the core's bitmap heap scan below");
		else
			custom_plans = list_make1(outerPlan(bitmap));
	}

	/* A lookup scan's plan data: its index and scan key. */
	if (custom_plans == NIL)
	{
		TessPathInfo path = TESS_STRUCT_INITIALIZER(TessPathInfo);

		tess_path_get_info(best_path, &path);
		plan.lookup = (List *) path.node_data;
	}
	plan.targets = tlist;
	plan.relid = rel->relid;
	plan.ncolumns = rel->max_attr;
	return tess_heap_scan_build(&plan, custom_plans, best_path);
}

Plan *
tess_heap_scan_build(const TessHeapScanPlan *plan, List *child_plans,
					 CustomPath *path)
{
	TessPlanConfig config = TESS_STRUCT_INITIALIZER(TessPlanConfig);
	TessLayout	layout = TESS_STRUCT_INITIALIZER(TessLayout);

	layout.ncolumns = plan->ncolumns;
	layout.ntargets = plan->ncolumns;
	config.methods = &tess_heap_scan_scan_methods;
	config.layout_policy = TESS_LAYOUT_PROJECTED;
	config.explicit_layout = &layout;
	config.scanrelid = plan->relid;
	config.scan_tuple_is_relation = true;
	config.node_data = (Node *) plan->lookup;
	return tess_nodes_build(&tess_heap_scan_node, CUSTOMPATH_SUPPORT_PROJECTION,
							path, plan->targets, child_plans, &config);
}

static Node *
heap_scan_create_state(CustomScan *cscan)
{
	HeapScanState *state = (HeapScanState *)
		newNode(sizeof(HeapScanState), T_CustomScanState);

	state->css.methods = &heap_scan_exec_methods;
	return (Node *) state;
}

static void
heap_scan_begin(CustomScanState *css, EState *estate, int eflags)
{
	HeapScanState *state = (HeapScanState *) css;
	CustomScan *cscan = castNode(CustomScan, css->ss.ps.plan);
	TessPlanInfo info = TESS_STRUCT_INITIALIZER(TessPlanInfo);
	Relation	rel = css->ss.ss_currentRelation;

	tess_node_require_forward(eflags, "TessHeapScan");
	tess_plan_get_info(cscan, &info);
	if (info.node != &tess_heap_scan_node || info.nchildren > 1 ||
		rel == NULL || cscan->custom_scan_tlist != NIL ||
		info.layout.ncolumns < RelationGetDescr(rel)->natts)
		elog(ERROR, "TessHeapScan received a foreign plan");
	/*
	 * The bitmap's plan (an index's bitmap scan, or their AND or OR), or
	 * the core's index scan.
	 */
	if (info.nchildren == 1)
	{
		Plan	   *child = linitial(cscan->custom_plans);

		if (IsA(child, IndexScan))
		{
			state->index_plan = ExecInitNode(child, estate, eflags);
			css->custom_ps = list_make1(state->index_plan);
		}
		else if (IsA(child, IndexOnlyScan))
		{
			state->ios_plan = castNode(IndexOnlyScanState, ExecInitNode(child, estate, eflags));
			css->custom_ps = list_make1(state->ios_plan);
			state->index_columns = index_only_columns(state, (IndexOnlyScan *) child);
		}
		else
		{
			state->bitmap_plan = ExecInitNode(child, estate, eflags);
			css->custom_ps = list_make1(state->bitmap_plan);
		}
	}
	/*
	 * Lookup mode: the index, opened as the core's index scan opens it, and
	 * the scan of its one key, which reads as NULL until a join's call.
	 */
	else if (info.node_data != NULL)
	{
		List	   *lookup = (List *) info.node_data;

		if (!IsA(lookup, OidList) || list_length(lookup) != 4)
			elog(ERROR, "TessHeapScan received a foreign plan");
		state->lookup = true;
		state->lookup_index_id = linitial_oid(lookup);
		ScanKeyEntryInitialize(&state->lookup_key, SK_SEARCHARRAY | SK_ISNULL, 1,
							   BTEqualStrategyNumber, lthird_oid(lookup),
							   lfourth_oid(lookup), lsecond_oid(lookup), (Datum) 0);
#if !HEAP_LOOKUP_MODE
		elog(ERROR, "TessHeapScan looks up no index on this core");
#else
		if ((eflags & EXEC_FLAG_EXPLAIN_ONLY) == 0)
		{
			LOCKMODE	lockmode = exec_rt_fetch(cscan->scan.scanrelid, estate)->rellockmode;

			state->lookup_index = index_open(state->lookup_index_id, lockmode);
			state->lookup_scan = index_beginscan(rel, state->lookup_index,
#if PG_VERSION_NUM >= 200000
												 false,
#endif
												 estate->es_snapshot,
												 &state->lookup_instrument, 1, 0
												 SCAN_FLAGS(state));
		}
#endif
	}
	state->layout = info.layout;
	state->relation = (TessLayout) TESS_STRUCT_INITIALIZER(TessLayout);
	state->relation.ncolumns = RelationGetDescr(rel)->natts;
	state->relation.ntargets = RelationGetDescr(rel)->natts;
	/* The computed columns follow the relation's own. */
	if (info.computed != NIL)
		state->projection = tess_node_projection(css, css->ss.ss_ScanTupleSlot, &state->relation,
												 state->relation.ncolumns, info.computed);
	state->output = tess_output_create(estate->es_query_cxt, &css->ss.ps,
									   css->ss.ps.ps_ResultTupleSlot,
									   &info.layout);
	state->loop.landing = table_slot_create(rel, &estate->es_tupleTable);
	state->tuples_needed = -1;
}

/*
 * The index's column of each of the relation's attributes: the index's
 * targets that are the relation's columns and that the index returns (it
 * marks the others resjunk); -1 for the rest.
 */
static int *
index_only_columns(HeapScanState *state, IndexOnlyScan *plan)
{
	int			natts = RelationGetDescr(state->css.ss.ss_currentRelation)->natts;
	int		   *columns = palloc_array(int, natts);

	for (int attribute = 0; attribute < natts; attribute++)
		columns[attribute] = -1;
	foreach_node(TargetEntry, entry, plan->indextlist)
	{
		Var		   *var = (Var *) entry->expr;

		if (!entry->resjunk && IsA(var, Var) && var->varattno > 0 &&
			var->varattno <= natts)
			columns[var->varattno - 1] = foreach_current_index(entry);
	}
	return columns;
}

/* An index-only batch's column: the built batch's of the index's column. */
static void
index_only_get_column(TessBatch *batch, int column, const TessRowMask *rows,
					  TessColumnPurpose purpose, TessDatumColumn *result)
{
	HeapScanState *state = (HeapScanState *) batch->private_data;
	int			index_column = column >= 0 && column < state->relation.ncolumns ?
		state->index_columns[column] : -1;

	if (index_column < 0 || state->built == NULL)
		elog(ERROR, "TessHeapScan's index returns no column %d", column);
	state->built->ops->get_datum_column(state->built, index_column, rows, purpose, result);
}

static const TessBatchOps index_only_batch_ops = {
	TESS_ABI_INITIALIZER(TESS_BATCH_OPS_ABI_VERSION, TessBatchOps),
	.get_datum_column = index_only_get_column,
};

/* Freeze the parent's request and create the provider. */
static void
heap_scan_start(HeapScanState *state)
{
	EState	   *estate = state->css.ss.ps.state;
	Relation	rel = state->css.ss.ss_currentRelation;
	TessHeapBatchConfig config = TESS_STRUCT_INITIALIZER(TessHeapBatchConfig);

	state->request = tess_output_request(state->output);
	state->capacity = state->request->max_batch_rows > 0 ?
		Min(state->request->max_batch_rows, HEAP_SCAN_BATCH_ROWS) :
		HEAP_SCAN_BATCH_ROWS;
	state->rows = state->request->output_mode == TESS_OUTPUT_ROWS;
	if (state->rows)
		state->columns = palloc0_array(TessDatumColumn,
									   Max(state->layout.ntargets, 1));
	/* Index-only mode: batches of the index's columns, copied from its slot. */
	if (state->ios_plan != NULL)
	{
		TessBuilderConfig builder = TESS_STRUCT_INITIALIZER(TessBuilderConfig);

		builder.parent_context = estate->es_query_cxt;
		builder.tuple_desc = state->ios_plan->ss.ss_ScanTupleSlot->tts_tupleDescriptor;
		builder.ncolumns = builder.tuple_desc->natts;
		builder.capacity = state->capacity;
		state->builder = tess_builder_create(&builder);
		state->ios_batch.abi_version = TESS_BATCH_ABI_VERSION;
		state->ios_batch.struct_size = sizeof(TessBatch);
		state->ios_batch.values_stored = true;
		state->ios_batch.ops = &index_only_batch_ops;
		state->ios_batch.private_data = state;
		return;
	}
	config.parent_context = estate->es_query_cxt;
	config.ncolumns = state->relation.ncolumns;
	config.capacity = state->capacity;
	config.tuple_desc = RelationGetDescr(rel);
#if PG_VERSION_NUM >= 190000
	config.first_non_guaranteed_attr = RelationGetDescr(rel)->firstNonGuaranteedAttr;
#else
	config.first_non_guaranteed_attr = 0;
#endif
	state->loop.heap = tess_heap_batch_create(&config);
}

#if PG_VERSION_NUM >= 190000
static uint32
heap_scan_flags(HeapScanState *state)
{
	return ScanRelIsReadOnly(&state->css.ss) ? SO_HINT_REL_READ_ONLY : SO_NONE;
}
#endif

/* Take the scan the core began: serial, or a participant's parallel one. */
static void
begin_scan(HeapScanState *state, TableScanDesc scan)
{
	tess_heap_pages_begin(&state->loop, scan);
}

void
tess_heap_pages_begin(TessHeapPages *loop, TableScanDesc scan)
{
	loop->scan = scan;
	/* Cleared for a non-MVCC snapshot: then one tuple at a time. */
	loop->pagemode = (scan->rs_flags & SO_ALLOW_PAGEMODE) != 0;
}

#if HEAP_BITMAP_IN_AM
/*
 * A parallel bitmap: whether this participant builds it, as the core's
 * BitmapShouldInitializeSharedState: the first to come does, the others
 * wait until it is built. The same protocol over the node's own shared
 * state as the function of executor/nodeBitmapHeapscan.c, static there,
 * whose body is the same from PostgreSQL 12 to 20devel (checked
 * 2026-09-30).
 */
static bool
should_build_bitmap(SharedBitmap *shared)
{
	SharedBitmapBuild seen;

	for (;;)
	{
		SpinLockAcquire(&shared->mutex);
		seen = shared->build;
		if (shared->build == BITMAP_INITIAL)
			shared->build = BITMAP_BUILDING;
		SpinLockRelease(&shared->mutex);
		if (seen != BITMAP_BUILDING)
			break;
		ConditionVariableSleep(&shared->cv, WAIT_EVENT_PARALLEL_BITMAP_SCAN);
	}
	ConditionVariableCancelSleep();
	return seen == BITMAP_INITIAL;
}

/* A parallel bitmap is built: the waiting participants may iterate it. */
static void
bitmap_built(SharedBitmap *shared)
{
	SpinLockAcquire(&shared->mutex);
	shared->build = BITMAP_BUILT;
	SpinLockRelease(&shared->mutex);
	ConditionVariableBroadcast(&shared->cv);
}
#endif

/* The bitmap of the child's plan. */
static void
build_bitmap(HeapScanState *state)
{
	state->tbm = (TIDBitmap *) MultiExecProcNode(state->bitmap_plan);
	if (state->tbm == NULL || !IsA(state->tbm, TIDBitmap))
		elog(ERROR, "TessHeapScan bitmap child returned an invalid result");
}

/*
 * Bitmap mode: build the bitmap from the child's plan and begin the
 * core's bitmap scan over its pages, which always collects a page's
 * visible tuples. A parallel one, as the core's Parallel Bitmap Heap
 * Scan: the participant that builds it, into the query's shared memory
 * (the core's plan of a partial bitmap marks its child shared), prepares
 * a shared iterator, which every participant then takes pages from.
 * Before 18, the node's own iterator, never a parallel one.
 */
static void
begin_bitmap_scan(HeapScanState *state)
{
#if !HEAP_BITMAP_IN_AM
	EState	   *estate = state->css.ss.ps.state;

	if (state->shared_bitmap != NULL)
		elog(ERROR, "TessHeapScan reads no parallel bitmap on this core");
	build_bitmap(state);
	state->tbm_iterator = tbm_begin_iterate(state->tbm);
	begin_scan(state, table_beginscan_bm(state->css.ss.ss_currentRelation,
										 estate->es_snapshot, 0, NULL));
	state->loop.pagemode = true;
#else
	EState	   *estate = state->css.ss.ps.state;
	SharedBitmap *shared = state->shared_bitmap;
	TableScanDesc scan;

	if (shared == NULL)
		build_bitmap(state);
	else if (should_build_bitmap(shared))
	{
		build_bitmap(state);
		shared->iterator = tbm_prepare_shared_iterate(state->tbm);
		bitmap_built(shared);
	}
	scan = table_beginscan_bm(state->css.ss.ss_currentRelation, estate->es_snapshot,
							  0, NULL SCAN_FLAGS(state));
	scan->st.rs_tbmiterator = tbm_begin_iterate(state->tbm, estate->es_query_dsa,
												shared != NULL ? shared->iterator :
												InvalidDsaPointer);
	begin_scan(state, scan);
	state->loop.pagemode = true;
#endif
}

#if !HEAP_BITMAP_IN_AM
/* End the node's iterator of the bitmap, at its end or before. */
static void
end_bitmap_iterator(HeapScanState *state)
{
	if (state->tbm_iterator != NULL)
		tbm_end_iterate(state->tbm_iterator);
	state->tbm_iterator = NULL;
}
#endif

/* Drop the batch's pins and the landing slot's, then the scan and its bitmap. */
static void
end_scan(HeapScanState *state)
{
	if (state->loop.heap != NULL)
		tess_heap_batch_reset(state->loop.heap);
	ExecClearTuple(state->loop.landing);
#if !HEAP_BITMAP_IN_AM
	end_bitmap_iterator(state);
#endif
	if (state->loop.scan != NULL)
	{
#if HEAP_BITMAP_IN_AM
		if (state->bitmap_plan != NULL &&
			!tbm_exhausted(&state->loop.scan->st.rs_tbmiterator))
			tbm_end_iterate(&state->loop.scan->st.rs_tbmiterator);
#endif
		table_endscan(state->loop.scan);
	}
	state->loop.scan = NULL;
	if (state->tbm != NULL)
		tbm_free(state->tbm);
	state->tbm = NULL;
	state->loop.page_active = false;
}

/*
 * The page at a time. heapam has no call that gives a page's visible
 * tuples at once, so the node reads its scan descriptor (HeapScanDescData,
 * access/heapam.h), here and in fill_from_page alone: in page mode the
 * scan keeps the page's visible tuples in rs_vistuples, rs_ntuples of
 * them, the one it returned last at rs_cindex, the page pinned in rs_cbuf,
 * its number in rs_cblock; the node writes only rs_cindex, so that the
 * scan's next call fetches the next page. fill_from_page checks the
 * bounds it reads within; another core's descriptor goes through the
 * compatibility layer (plan item 7.1).
 *
 * Move the core's scan to the next page with visible tuples: it brings
 * the page in, prunes it, checks visibility and returns the first visible
 * tuple, which is left in the page's list for the batch. False at the end.
 */
static bool
next_page(HeapScanState *state)
{
#if !HEAP_BITMAP_IN_AM
	if (state->bitmap_plan != NULL)
	{
		TBMIterateResult *tbmres;

		/*
		 * The next page of the bitmap with a visible tuple: the table
		 * collects the page's visible tuples (all of a lossy page's) and
		 * returns none of them. The node counts the pages, as the core's
		 * scan does, those without a visible tuple too.
		 */
		do
		{
			CHECK_FOR_INTERRUPTS();
			tbmres = state->tbm_iterator != NULL ? tbm_iterate(state->tbm_iterator) : NULL;
			if (tbmres == NULL)
			{
				/*
				 * The bitmap is freed at its end, as Greengage's core
				 * frees its own, so that an Append of many partitions
				 * does not keep every bitmap it read.
				 */
				end_bitmap_iterator(state);
				if (state->tbm != NULL)
					tbm_free(state->tbm);
				state->tbm = NULL;
				return false;
			}
			if (tbmres->ntuples >= 0)
				state->exact_pages++;
			else
				state->lossy_pages++;
		} while (!table_scan_bitmap_next_block(state->loop.scan, tbmres));
		state->loop.page_active = true;
		state->loop.page_cursor = 0;
		state->loop.pages++;
		return true;
	}
#else
	if (state->bitmap_plan != NULL)
	{
		HeapScanDesc hscan = (HeapScanDesc) state->loop.scan;
		bool		recheck;

		/*
		 * The next page of the bitmap with a visible tuple; the scan steps
		 * past the one it returns. A filter above rechecks every row.
		 */
		if (state->loop.page_active)
			hscan->rs_cindex = hscan->rs_ntuples;
		if (!table_scan_bitmap_next_tuple(state->loop.scan, state->loop.landing, &recheck,
										  &state->lossy_pages, &state->exact_pages))
			return false;
		ExecClearTuple(state->loop.landing);
		state->loop.page_active = true;
		state->loop.page_cursor = hscan->rs_cindex - 1;
		state->loop.pages++;
		return true;
	}
#endif
	return next_plain_page(&state->loop);
}

/* The next page of a plain scan, as next_page. */
static bool
next_plain_page(TessHeapPages *loop)
{
	HeapScanDesc hscan = (HeapScanDesc) loop->scan;

	/* Skip the rest of the current page: the next call fetches another. */
	if (loop->page_active)
		hscan->rs_cindex = hscan->rs_ntuples - 1;
	if (!heap_getnextslot(loop->scan, ForwardScanDirection, loop->landing))
		return false;
	/* The scan keeps its own pin on the page; the slot's is not needed. */
	ExecClearTuple(loop->landing);
	loop->page_active = true;
	loop->page_cursor = hscan->rs_cindex;
	loop->pages++;
	return true;
}

/*
 * Add count rows to the table's statistics, as count calls of
 * pgstat_count_heap_getnext would, or of pgstat_count_heap_fetch for a
 * bitmap's rows (pgstat.h): the same test and counters, the macros'
 * bodies, a page's rows at once. Called a row at a time, the macros took
 * 15 % of count(*) over 2 M rows (5.3 against 6.4 ms) and 7 to 15 % of
 * other full scans (plan 4.30).
 */
static inline void
count_heap_rows(Relation rel, bool fetched, int count)
{
#if TESS_PG_MAJOR < 15
	/* The counters of the table before PostgreSQL 15. */
	if (count <= 0 || rel->pgstat_info == NULL)
		return;
	if (fetched)
		rel->pgstat_info->t_counts.t_tuples_fetched += count;
	else
		rel->pgstat_info->t_counts.t_tuples_returned += count;
#elif TESS_PG_MAJOR < 18
#error "the table counters of PostgreSQL 15 to 17 are not written"
#else
	PgStat_TableCounts *counts;

	if (count <= 0 || !pgstat_should_count_relation(rel))
		return;
#if PG_VERSION_NUM >= 200000
	Assert(rel->pgstat_info->kind == PGSTAT_KIND_RELATION);
	counts = &rel->pgstat_info->tab.counts;
#else
	counts = &rel->pgstat_info->counts;
#endif
	if (fetched)
		counts->tuples_fetched += count;
	else
		counts->tuples_returned += count;
#endif
}

/*
 * Take up to limit visible tuples of the current page into the batch; how
 * many. fetched: the rows are a bitmap's, counted as fetched.
 */
static int
fill_from_page(TessHeapPages *loop, Relation rel, bool fetched, int limit)
{
	HeapScanDesc hscan = (HeapScanDesc) loop->scan;
	int			nrows;

	if (hscan->rs_ntuples > MaxHeapTuplesPerPage || loop->page_cursor < 0 ||
		loop->page_cursor > (int) hscan->rs_ntuples || !BufferIsValid(hscan->rs_cbuf))
		elog(ERROR, "TessHeapScan found the heap scan's page at %d of %u tuples",
			 loop->page_cursor, hscan->rs_ntuples);
	nrows = Min(limit, (int) hscan->rs_ntuples - loop->page_cursor);
	tess_heap_batch_append_page(loop->heap, hscan->rs_cbuf, hscan->rs_cblock,
								hscan->rs_vistuples + loop->page_cursor, nrows,
								RelationGetRelid(rel));
	/*
	 * The rows the scan did not return itself: it counted the first of a
	 * page it returned, which the table returns of no bitmap's page before
	 * 18.
	 */
	count_heap_rows(rel, fetched, loop->page_cursor > 0 || (fetched && !HEAP_BITMAP_IN_AM) ?
					nrows : nrows - 1);
	loop->page_cursor += nrows;
	return nrows;
}

bool
tess_heap_pages_fill(TessHeapPages *loop, Relation rel, int limit)
{
	HeapScanDesc hscan = (HeapScanDesc) loop->scan;

	if (loop->pagemode)
	{
		/* A batch takes the rows of one page, never of two. */
		if (!loop->page_active || loop->page_cursor >= hscan->rs_ntuples)
		{
			if (!next_plain_page(loop))
				return false;
		}
		fill_from_page(loop, rel, false, limit);
		return true;
	}
	while (limit > 0 && !tess_heap_batch_is_full(loop->heap))
	{
		if (!heap_getnextslot(loop->scan, ForwardScanDirection, loop->landing))
			return false;
		tess_heap_batch_append_slot(loop->heap, loop->landing);
		limit--;
	}
	return true;
}

/* A batch to give out, NULL for none: counted, and wrapped by the projection. */
static TessBatch *
give_out(HeapScanState *state, TessBatch *batch)
{
	if (batch == NULL)
		return NULL;
	state->produced += tess_row_mask_count(&batch->rows);
	state->batches++;
	if (state->projection != NULL)
		batch = tess_projection_wrap(state->projection, batch);
	return batch;
}

/* The index-only mode's next row. */
#if PG_VERSION_NUM < 200000
/*
 * PostgreSQL 19 and older have no table_index_getnext_slot: the next
 * entry's row is IndexOnlyNext's of 19 (nodeIndexonlyscan.c; 18's is the
 * same loop, and Greengage's PostgreSQL 12 has it too for a heap table),
 * from the index's tuple, with the table's page read only where
 * the visibility map does not show it all visible, and StoreIndexTuple's
 * copy of name columns.
 * The page's predicate lock is taken before the caller's recheck, as
 * master's table AM takes it.
 */
static bool
index_only_next(IndexOnlyScanState *ios, IndexScanDesc scan, ScanDirection direction,
				TupleTableSlot *slot)
{
	ItemPointer tid;

	while ((tid = index_getnext_tid(scan, direction)) != NULL)
	{
		bool		from_heap = false;

		CHECK_FOR_INTERRUPTS();
		/* As ExecScan before each row: the names of the last are dropped. */
		ResetExprContext(ios->ss.ps.ps_ExprContext);
		if (!VM_ALL_VISIBLE(scan->heapRelation, ItemPointerGetBlockNumber(tid),
							&ios->ioss_VMBuffer))
		{
			InstrCountTuples2(ios, 1);
			if (!index_fetch_heap(scan, ios->ioss_TableSlot))
				continue;
			ExecClearTuple(ios->ioss_TableSlot);
			if (scan->xs_heap_continue)
				elog(ERROR, "non-MVCC snapshots are not supported in index-only scans");
			from_heap = true;
		}
		ExecClearTuple(slot);
		if (scan->xs_hitup)
		{
			Assert(slot->tts_tupleDescriptor->natts == scan->xs_hitupdesc->natts);
			heap_deform_tuple(scan->xs_hitup, scan->xs_hitupdesc,
							  slot->tts_values, slot->tts_isnull);
		}
		else if (scan->xs_itup)
		{
			Assert(slot->tts_tupleDescriptor->natts == scan->xs_itupdesc->natts);
			index_deform_tuple(scan->xs_itup, scan->xs_itupdesc,
							   slot->tts_values, slot->tts_isnull);
			/* btree's name opclass stores cstrings: each back to NAMEDATALEN. */
			for (int i = 0; i < ios->ioss_NameCStringCount; i++)
			{
				int			attnum = ios->ioss_NameCStringAttNums[i];
				Name		name;

				if (slot->tts_isnull[attnum])
					continue;
				name = (Name) MemoryContextAlloc(ios->ss.ps.ps_ExprContext->ecxt_per_tuple_memory,
												 NAMEDATALEN);
				namestrcpy(name, DatumGetCString(slot->tts_values[attnum]));
				slot->tts_values[attnum] = NameGetDatum(name);
			}
		}
		else
			elog(ERROR, "no data returned for index-only scan");
		ExecStoreVirtualTuple(slot);
		if (!from_heap)
			PredicateLockPage(scan->heapRelation, ItemPointerGetBlockNumber(tid),
							  ios->ss.ps.state->es_snapshot);
		return true;
	}
	return false;
}
#else
static inline bool
index_only_next(IndexOnlyScanState *ios, IndexScanDesc scan, ScanDirection direction,
				TupleTableSlot *slot)
{
	return table_index_getnext_slot(scan, direction, slot);
}
#endif

/*
 * Index-only mode: up to limit rows of the core's index-only scan, which
 * the node drives as IndexOnlyNext does, but not through its ExecScan and
 * a call of the node a row: the table AM finds the next index entry,
 * reads the table's page only where the visibility map does not show it
 * all visible, and fills the child's slot from the index tuple, which the
 * builder copies, values by reference too, since the index tuples live
 * only until the scan leaves their page. The child's instrumentation
 * counts the rows, as its own execution would.
 */
static TessBatch *
index_only_batch(HeapScanState *state, int limit)
{
	IndexOnlyScanState *ios = state->ios_plan;
	EState	   *estate = state->css.ss.ps.state;
	TupleTableSlot *slot = ios->ss.ss_ScanTupleSlot;
	ExprContext *econtext = ios->ss.ps.ps_ExprContext;
	ScanDirection direction =
		ScanDirectionCombine(estate->es_direction,
							 castNode(IndexOnlyScan, ios->ss.ps.plan)->indexorderdir);
	IndexScanDesc scan;
	int			nrows = 0;

	/* As ExecIndexOnlyScan: runtime keys computed before the first row. */
	if (ios->ioss_NumRuntimeKeys != 0 && !ios->ioss_RuntimeKeysReady)
		ExecReScan(&ios->ss.ps);
	scan = ios->ioss_ScanDesc;
	if (scan == NULL)
	{
#if PG_VERSION_NUM >= 190000
		scan = index_beginscan(ios->ss.ss_currentRelation, ios->ioss_RelationDesc,
#if PG_VERSION_NUM >= 200000
							   true,
#endif
							   estate->es_snapshot, ios->ioss_Instrument,
							   ios->ioss_NumScanKeys, ios->ioss_NumOrderByKeys,
							   ScanRelIsReadOnly(&ios->ss) ? SO_HINT_REL_READ_ONLY : SO_NONE);
#elif TESS_PG_MAJOR >= 18
		/* PostgreSQL 18 keeps the scan's counters in the node and takes no flags. */
		scan = index_beginscan(ios->ss.ss_currentRelation, ios->ioss_RelationDesc,
							   estate->es_snapshot, &ios->ioss_Instrument,
							   ios->ioss_NumScanKeys, ios->ioss_NumOrderByKeys);
#else
		/* Before PostgreSQL 18 a scan keeps no counters of its own. */
		scan = index_beginscan(ios->ss.ss_currentRelation, ios->ioss_RelationDesc,
							   estate->es_snapshot,
							   ios->ioss_NumScanKeys, ios->ioss_NumOrderByKeys);
#endif
		ios->ioss_ScanDesc = scan;
#if PG_VERSION_NUM < 200000
		/* Master's index_beginscan does these for an index-only scan. */
		scan->xs_want_itup = true;
		ios->ioss_VMBuffer = InvalidBuffer;
#endif
		if (ios->ioss_NumRuntimeKeys == 0 || ios->ioss_RuntimeKeysReady)
			index_rescan(scan, ios->ioss_ScanKeys, ios->ioss_NumScanKeys,
						 ios->ioss_OrderByKeys, ios->ioss_NumOrderByKeys);
	}
	tess_builder_reset(state->builder);
	state->built = NULL;
	if (ios->ss.ps.instrument != NULL)
		InstrStartNode(ios->ss.ps.instrument);
	while (nrows < limit)
	{
		/* Every candidate, those the recheck refuses too, as IndexOnlyNext. */
		tess_loop_turn("index candidates");
		if (!index_only_next(ios, scan, direction, slot))
		{
			state->exhausted = true;
			break;
		}
		/* A lossy index's condition, rechecked on the index's columns. */
		if (scan->xs_recheck)
		{
			econtext->ecxt_scantuple = slot;
			if (!ExecQualAndReset(ios->recheckqual, econtext))
			{
				InstrCountFiltered2(ios, 1);
				continue;
			}
		}
		tess_builder_append_slot(state->builder, slot);
		nrows++;
	}
	if (ios->ss.ps.instrument != NULL)
		InstrStopNode(ios->ss.ps.instrument, nrows);
	state->built = tess_builder_finish(state->builder,
									   RelationGetRelid(state->css.ss.ss_currentRelation));
	if (state->built == NULL)
		return NULL;
	state->ios_batch.rows = state->built->rows;
	state->ios_batch.table_oid = state->built->table_oid;
	return &state->ios_batch;
}

/* The next batch of the relation's rows, or NULL at the end. */
static TessBatch *
next_batch(HeapScanState *state)
{
	CustomScanState *css = &state->css;
	HeapScanDesc hscan;
	TessBatch  *batch;
	int			limit;

	if (state->exhausted)
		return NULL;
	/* A bounded parent never gets more rows than it asked for. */
	limit = state->capacity;
	if (state->tuples_needed >= 0)
	{
		if (state->produced >= state->tuples_needed)
			return NULL;
		limit = (int) Min((int64) limit, state->tuples_needed - state->produced);
	}
	if (state->ios_plan != NULL)
		return give_out(state, index_only_batch(state, limit));
	tess_heap_batch_reset(state->loop.heap);
	hscan = (HeapScanDesc) state->loop.scan;
	if (state->lookup)
	{
		/*
		 * The rows of the keys given, in the index's order, each the tuple
		 * where it lies; none before a call. A btree never asks to recheck.
		 */
#if HEAP_LOOKUP_MODE
		while (limit > 0)
		{
			if (!state->lookup_armed ||
#if PG_VERSION_NUM >= 200000
				!table_index_getnext_slot(state->lookup_scan, ForwardScanDirection,
										  state->loop.landing))
#else
				!index_getnext_slot(state->lookup_scan, ForwardScanDirection,
									state->loop.landing))
#endif
			{
				state->exhausted = true;
				break;
			}
			if (state->lookup_scan->xs_recheck)
				elog(ERROR, "TessHeapScan found a lookup to recheck");
			tess_heap_batch_append_slot(state->loop.heap, state->loop.landing);
			limit--;
		}
#endif
	}
	else if (state->index_plan != NULL)
	{
		/*
		 * The index scan's rows, in its order, from any pages: the batch
		 * keeps each row's tuple where it lies, its page pinned again only
		 * when eight other pages came between.
		 */
		while (limit > 0)
		{
			TupleTableSlot *slot = ExecProcNode(state->index_plan);

			if (TupIsNull(slot))
			{
				state->exhausted = true;
				break;
			}
			tess_heap_batch_append_slot(state->loop.heap, slot);
			limit--;
		}
	}
	else if (state->bitmap_plan != NULL)
	{
		/*
		 * A bitmap's pages may give a few rows each: a batch takes them
		 * from page after page, each page pinned by the batch, up to its
		 * capacity; one page a batch made 1.6 rows a batch of a sparse
		 * bitmap, where every batch's cost fell on its few rows.
		 */
		while (limit > 0)
		{
			if (!state->loop.page_active || state->loop.page_cursor >= hscan->rs_ntuples)
			{
				if (!next_page(state))
				{
					state->exhausted = true;
					break;
				}
			}
			limit -= fill_from_page(&state->loop, css->ss.ss_currentRelation, true, limit);
		}
	}
	else if (!tess_heap_pages_fill(&state->loop, css->ss.ss_currentRelation, limit))
	{
		state->exhausted = true;
		if (state->loop.pagemode)
			return NULL;
	}
	batch = tess_heap_batch_finish(state->loop.heap,
								   RelationGetRelid(css->ss.ss_currentRelation));
	return give_out(state, batch);
}

/* Forget the batch being served: the wrapper's values go with it. */
static void
drop_active(HeapScanState *state)
{
	if (state->active != NULL && state->projection != NULL)
		state->active->ops->release(state->active);
	state->active = NULL;
}

/*
 * A row-wise parent: the next row of the batch being served, in the
 * node's slot, which the parent reads before it asks for another; the
 * batch's pins go when the next batch is read.
 */
static TupleTableSlot *
exec_rows(HeapScanState *state)
{
	TupleTableSlot *slot = state->css.ss.ps.ps_ResultTupleSlot;

	for (;;)
	{
		int			row;

		if (state->active == NULL)
		{
			TessBatch  *batch = next_batch(state);

			if (batch == NULL)
				return NULL;
			/* The column of every target, for the batch's rows: deformed or computed once. */
			tess_batch_target_columns(batch, &state->layout, state->layout.ntargets,
									  state->columns);
			state->active = batch;
			state->next_row = tess_row_mask_next(&batch->rows, -1);
		}
		if (state->next_row < 0)
		{
			drop_active(state);
			continue;
		}
		row = state->next_row;
		state->next_row = tess_row_mask_next(&state->active->rows, row);
		ExecClearTuple(slot);
		for (int target = 0; target < state->layout.ntargets; target++)
		{
			slot->tts_values[target] = state->columns[target].values[row];
			slot->tts_isnull[target] = state->columns[target].isnull[row];
		}
		slot->tts_tableOid = state->active->table_oid;
		return ExecStoreVirtualTuple(slot);
	}
}

static TupleTableSlot *
heap_scan_exec(CustomScanState *css)
{
	HeapScanState *state = (HeapScanState *) css;
	TessBatch  *batch;

	if (state->request == NULL)
		heap_scan_start(state);
	/* Without a parallel scan from the callbacks, a serial one. */
	if (state->loop.scan == NULL && state->bitmap_plan != NULL)
		begin_bitmap_scan(state);
	else if (state->loop.scan == NULL && state->index_plan == NULL && state->ios_plan == NULL &&
			 !state->lookup)
	{
		EState	   *estate = css->ss.ps.state;

		begin_scan(state, table_beginscan(css->ss.ss_currentRelation,
										  estate->es_snapshot, 0, NULL
										  SCAN_FLAGS(state)));
	}
	if (!ScanDirectionIsForward(css->ss.ps.state->es_direction))
		elog(ERROR, "TessHeapScan supports only forward scans");
	if (state->rows)
		return exec_rows(state);
	/* Refuses while the parent has not finished the previous batch. */
	tess_output_release(state->output);
	batch = next_batch(state);
	if (batch == NULL)
		return NULL;
	return tess_output_publish(state->output, batch);
}

static void
heap_scan_end(CustomScanState *css)
{
	HeapScanState *state = (HeapScanState *) css;

	if (state->stats != NULL)
		tess_shared_stats_end(state->stats);
	drop_active(state);
	tess_output_end(state->output);
	/* The pins of a batch a projection wrapped are the node's to drop. */
	end_scan(state);
	if (state->bitmap_plan != NULL)
		ExecEndNode(state->bitmap_plan);
	if (state->index_plan != NULL)
		ExecEndNode(state->index_plan);
	if (state->ios_plan != NULL)
		ExecEndNode(&state->ios_plan->ss.ps);
	if (state->lookup_scan != NULL)
		index_endscan(state->lookup_scan);
	if (state->lookup_index != NULL)
		index_close(state->lookup_index, NoLock);
	/* The relation is closed by the executor. */
}

static void
heap_scan_rescan(CustomScanState *css)
{
	HeapScanState *state = (HeapScanState *) css;

	tess_output_clear(state->output);
	drop_active(state);
	if (state->projection != NULL)
		tess_projection_reset(state->projection);
	if (state->loop.heap != NULL)
		tess_heap_batch_reset(state->loop.heap);
	ExecClearTuple(state->loop.landing);
	/*
	 * Bitmap mode: the bitmap is built again at the next execution, from
	 * the child rescanned, now or by its first execution when a parameter
	 * of it changed (the core passes those to outer and inner plans only).
	 */
	if (state->bitmap_plan != NULL)
	{
		end_scan(state);
		if (css->ss.ps.chgParam != NULL)
			UpdateChangedParamSet(state->bitmap_plan, css->ss.ps.chgParam);
		if (state->bitmap_plan->chgParam == NULL)
			ExecReScan(state->bitmap_plan);
	}
	else if (state->index_plan != NULL)
	{
		/* The index scan computes its keys anew from changed parameters. */
		if (css->ss.ps.chgParam != NULL)
			UpdateChangedParamSet(state->index_plan, css->ss.ps.chgParam);
		if (state->index_plan->chgParam == NULL)
			ExecReScan(state->index_plan);
	}
	else if (state->ios_plan != NULL)
	{
		/*
		 * The index-only scan too, now: the node never calls it, which
		 * would rescan it on changed parameters.
		 */
		if (css->ss.ps.chgParam != NULL)
			UpdateChangedParamSet(&state->ios_plan->ss.ps, css->ss.ps.chgParam);
		ExecReScan(&state->ios_plan->ss.ps);
		if (state->builder != NULL)
			tess_builder_reset(state->builder);
		state->built = NULL;
	}
	else if (state->lookup)
	{
		/* No keys until the join's next call, which rescans the index. */
		state->lookup_armed = false;
	}
	else if (state->loop.scan != NULL)
		table_rescan(state->loop.scan, NULL);
	state->loop.page_active = false;
	state->loop.page_cursor = 0;
	state->exhausted = false;
	/* The rows of this scan, for its bound; EXPLAIN's counters total every scan. */
	state->produced = 0;
}

/* This participant's counters; a node that never ran counts nothing. */
static void
heap_scan_counters(HeapScanState *state, uint64 *values)
{
	memset(values, 0, HEAP_SCAN_NCOUNTERS * sizeof(uint64));
	values[HEAP_SCAN_RAN] = state->request != NULL;
	values[HEAP_SCAN_CAPACITY] = state->request != NULL ? state->capacity : 0;
	values[HEAP_SCAN_BATCHES] = state->batches;
	values[HEAP_SCAN_PAGES] = state->loop.pages;
	if (state->loop.heap != NULL)
	{
		const TessHeapBatchStats *stats = tess_heap_batch_stats(state->loop.heap);

		values[HEAP_SCAN_DEFORMED] = stats->deformed_datums;
		values[HEAP_SCAN_RESTARTED] = stats->restarted_datums;
	}
	if (state->projection != NULL)
	{
		const TessProjectionStats *computed = tess_projection_stats(state->projection);

		values[HEAP_SCAN_COMPUTED] = computed->chain_datums + computed->row_datums;
	}
	values[HEAP_SCAN_EXACT] = state->exact_pages;
	values[HEAP_SCAN_LOSSY] = state->lossy_pages;
}

/* The column of a lookup's index the keys are looked up by. */
static const char *
lookup_key_name(HeapScanState *state)
{
	HeapTuple	tuple = SearchSysCache1(INDEXRELID, ObjectIdGetDatum(state->lookup_index_id));
	const char *name;

	if (!HeapTupleIsValid(tuple))
		elog(ERROR, "cache lookup failed for index %u", state->lookup_index_id);
	name = get_attname(RelationGetRelid(state->css.ss.ss_currentRelation),
					   ((Form_pg_index) GETSTRUCT(tuple))->indkey.values[0], false);
	ReleaseSysCache(tuple);
	return name;
}

/* The totals of every participant in a parallel plan, else the node's own. */
static void
heap_scan_explain(CustomScanState *css, List *ancestors, ExplainState *es)
{
	HeapScanState *state = (HeapScanState *) css;
	const uint64 *totals;
	uint64		own[HEAP_SCAN_NCOUNTERS];

	heap_scan_counters(state, own);
	totals = tess_shared_stats_totals_or(state->stats, own);
	/* The index and key a join looks up; the join counts the descents. */
	if (state->lookup)
	{
		ExplainPropertyText("Lookup Index", get_rel_name(state->lookup_index_id), es);
		ExplainPropertyText("Lookup Key", lookup_key_name(state), es);
	}
	/* As the core's bitmap heap scan shows them. */
	if (es->analyze && state->bitmap_plan != NULL)
	{
		ExplainPropertyInteger("Exact Heap Blocks", NULL, totals[HEAP_SCAN_EXACT], es);
		ExplainPropertyInteger("Lossy Heap Blocks", NULL, totals[HEAP_SCAN_LOSSY], es);
	}
	/* The batches and their columns: VERBOSE only. */
	if (!es->verbose)
		return;
	/* The parent's request, and so the size, is known once executed. */
	if (totals[HEAP_SCAN_RAN] > 0)
		ExplainPropertyInteger("Batch Size", NULL,
							   totals[HEAP_SCAN_CAPACITY] / totals[HEAP_SCAN_RAN], es);
	if (!es->analyze)
		return;
	ExplainPropertyInteger("Batches", NULL, totals[HEAP_SCAN_BATCHES], es);
	if (state->index_plan == NULL && state->ios_plan == NULL && !state->lookup)
		ExplainPropertyInteger("Pages", NULL, totals[HEAP_SCAN_PAGES], es);
	if (totals[HEAP_SCAN_RAN] > 0 && state->ios_plan == NULL)
	{
		ExplainPropertyInteger("Deformed Datums", NULL, totals[HEAP_SCAN_DEFORMED], es);
		ExplainPropertyInteger("Restarted Datums", NULL, totals[HEAP_SCAN_RESTARTED], es);
	}
	if (state->projection != NULL)
		ExplainPropertyInteger("Computed Datums", NULL, totals[HEAP_SCAN_COMPUTED], es);
}

/*
 * A parallel plan: the participants share the core's parallel scan
 * descriptor, which hands each of them its own pages, followed by the
 * rows of their counters, in the node's chunk of the query's shared
 * memory. The leader lays the chunk out and begins its scan before its
 * first execution; a worker attaches to it. The node's own rescan leaves
 * the shared descriptor to the leader's reinitialization, which the
 * Gather runs before it launches the workers again.
 */
static ParallelTableScanDesc
shared_scan(void *coordinate)
{
	return (ParallelTableScanDesc)
		((char *) coordinate + tess_shared_stats_size(coordinate));
}

/* The shared state of a parallel bitmap, past the counters. */
static SharedBitmap *
shared_bitmap(void *coordinate)
{
	return (SharedBitmap *)
		((char *) coordinate + tess_shared_stats_size(coordinate));
}

/*
 * The full scan divides the heap's pages through a parallel scan of it in
 * the node's chunk, a bitmap through its shared state there; in the index
 * modes the core's parallel index scan below divides the work, through
 * its own shared memory: the node's chunk holds only the counters, and
 * the node begins no parallel scan of the heap.
 */
static bool
reads_heap_itself(HeapScanState *state)
{
	return state->index_plan == NULL && state->ios_plan == NULL &&
		state->bitmap_plan == NULL;
}

static Size
heap_scan_estimate_dsm(CustomScanState *css, ParallelContext *pcxt)
{
	EState	   *estate = css->ss.ps.state;
	Size		size = tess_shared_stats_estimate(HEAP_SCAN_NCOUNTERS, pcxt->nworkers);

	if (((HeapScanState *) css)->bitmap_plan != NULL)
		return add_size(size, MAXALIGN(sizeof(SharedBitmap)));
	if (!reads_heap_itself((HeapScanState *) css))
		return size;
	return add_size(size, table_parallelscan_estimate(css->ss.ss_currentRelation,
													  estate->es_snapshot));
}

static void
heap_scan_initialize_dsm(CustomScanState *css, ParallelContext *pcxt,
						 void *coordinate)
{
	HeapScanState *state = (HeapScanState *) css;
	EState	   *estate = css->ss.ps.state;
	Relation	rel = css->ss.ss_currentRelation;
	ParallelTableScanDesc pscan;

	/* A Gather a limit above shut down sets up anew when rescanned. */
	end_scan(state);
	state->stats = tess_shared_stats_setup(state->stats, estate->es_query_cxt,
										   coordinate, HEAP_SCAN_NCOUNTERS,
										   pcxt->nworkers, pcxt->seg);
	if (state->bitmap_plan != NULL)
	{
		SharedBitmap *shared = shared_bitmap(coordinate);

		shared->iterator = InvalidDsaPointer;
		SpinLockInit(&shared->mutex);
		shared->build = BITMAP_INITIAL;
		ConditionVariableInit(&shared->cv);
		state->shared_bitmap = shared;
		return;
	}
	if (!reads_heap_itself(state))
		return;
	pscan = shared_scan(coordinate);
	table_parallelscan_initialize(rel, pscan, estate->es_snapshot);
	begin_scan(state, table_beginscan_parallel(rel, pscan SCAN_FLAGS(state)));
}

static void
heap_scan_reinitialize_dsm(CustomScanState *css, ParallelContext *pcxt,
						   void *coordinate)
{
	HeapScanState *state = (HeapScanState *) css;

	/* A bitmap is built anew, its shared area freed, as the core's. */
	if (state->shared_bitmap != NULL)
	{
		state->shared_bitmap->build = BITMAP_INITIAL;
		if (DsaPointerIsValid(state->shared_bitmap->iterator))
			tbm_free_shared_area(css->ss.ps.state->es_query_dsa,
								 state->shared_bitmap->iterator);
		state->shared_bitmap->iterator = InvalidDsaPointer;
	}
	else if (reads_heap_itself(state))
		table_parallelscan_reinitialize(css->ss.ss_currentRelation,
										shared_scan(coordinate));
	tess_shared_stats_reset(state->stats);
}

static void
heap_scan_initialize_worker(CustomScanState *css, shm_toc *toc,
							void *coordinate)
{
	HeapScanState *state = (HeapScanState *) css;
	EState	   *estate = css->ss.ps.state;
	Relation	rel = css->ss.ss_currentRelation;

	state->stats = tess_shared_stats_attach(estate->es_query_cxt, coordinate,
											ParallelWorkerNumber + 1);
	if (state->bitmap_plan != NULL)
		state->shared_bitmap = shared_bitmap(coordinate);
	else if (reads_heap_itself(state))
		begin_scan(state, table_beginscan_parallel(rel, shared_scan(coordinate)
												   SCAN_FLAGS(state)));
}

/*
 * After the plan's last row, in every participant: the counters into the
 * shared rows, and the parallel scan's descriptor, which refers to the
 * shared memory, ended while that is mapped. A serial scan stays: the
 * executor shuts a plan down after every partial run of it too.
 */
static void
heap_scan_shutdown(CustomScanState *css)
{
	HeapScanState *state = (HeapScanState *) css;
	uint64		values[HEAP_SCAN_NCOUNTERS];

	if (state->stats != NULL)
	{
		heap_scan_counters(state, values);
		tess_shared_stats_store(state->stats, values);
	}
	if (state->loop.scan != NULL && state->loop.scan->rs_parallel != NULL)
		end_scan(state);
}

/*
 * The lookup scan below a join: its inner child, or the child of a
 * TessFilter there; NULL when it is not a scan in lookup mode.
 */
PlanState *
tess_heap_lookup_scan(PlanState *inner)
{
	PlanState  *scan = tess_filter_child(inner);

	if (scan == NULL)
		scan = inner;
	if (scan == NULL || !IsA(scan, CustomScanState) ||
		((CustomScanState *) scan)->methods != &heap_scan_exec_methods ||
		!((HeapScanState *) scan)->lookup)
		return NULL;
	return scan;
}

/*
 * Give the scan an array of keys, after its rescan: the index is rescanned
 * for them, and the scan's batches are their rows. The array is the
 * caller's, alive until the next rescan, since the btree reads it when it
 * starts to fetch and keeps pointers into it.
 */
/*
 * The btree's descents of a lookup scan so far, every rescan's: the join
 * that drives it counts them, since in a parallel plan only the join
 * shares its counters (the scan is not parallel-aware).
 */
uint64
tess_heap_lookup_searches(PlanState *scan)
{
#if HEAP_LOOKUP_MODE
	return ((HeapScanState *) scan)->lookup_instrument.nsearches;
#else
	(void) scan;
	return 0;
#endif
}

void
tess_heap_lookup(PlanState *scan, Datum keys)
{
	HeapScanState *state = (HeapScanState *) scan;

	if (state->lookup_scan == NULL)
		elog(ERROR, "TessHeapScan was given keys without its index");
	state->lookup_key.sk_argument = keys;
	state->lookup_key.sk_flags &= ~SK_ISNULL;
	index_rescan(state->lookup_scan, &state->lookup_key, 1, NULL, 0);
	state->lookup_armed = true;
	state->exhausted = false;
}

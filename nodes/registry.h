/*
 * The nodes of this module: their names, the kinds and versions of their
 * plan data, their methods and their planners' entry points.
 */
#ifndef TESSERA_NODES_REGISTRY_H
#define TESSERA_NODES_REGISTRY_H

#include "nodes/extensible.h"
#include "nodes/pathnodes.h"

#include "tessera/node.h"
#include "tessera/planner.h"

#define TESS_FILTER_NODE_NAME "tessera.filter"
#define TESS_AGG_NODE_NAME "tessera.agg"
#define TESS_HASH_JOIN_NODE_NAME "tessera.hash_join"
#define TESS_SORT_NODE_NAME "tessera.sort"
#define TESS_GATHER_NODE_NAME "tessera.gather"
#define TESS_SEND_NODE_NAME "tessera.send"
#define TESS_GATHER_MERGE_NODE_NAME "tessera.gather_merge"
#define TESS_DYNAMIC_SCAN_NODE_NAME "tessera.dynamic_scan"

/* The plan data of the nodes of this module, written by their planners. */
#define TESS_AGG_DATA "tessera.agg"
#define TESS_AGG_DATA_VERSION 12
#define TESS_FILTER_DATA "tessera.filter"
#define TESS_FILTER_DATA_VERSION 1
#define TESS_HASH_JOIN_DATA "tessera.hash_join"
#define TESS_HASH_JOIN_DATA_VERSION 9
/* The hash join's index join mode: the outer rows a lookup takes the keys of, at most. */
#define JOIN_LOOKUP_ROWS 64
#define TESS_SORT_DATA "tessera.sort"
#define TESS_SORT_DATA_VERSION 2
#define TESS_GATHER_DATA "tessera.gather"
#define TESS_GATHER_DATA_VERSION 2
#define TESS_SEND_DATA "tessera.send"
#define TESS_SEND_DATA_VERSION 2
#define TESS_APPEND_DATA "tessera.append"
#define TESS_APPEND_DATA_VERSION 2

/*
 * A node's plan is built from its description, which the callback of its
 * path fills from the path and a rewrite of a finished plan from the
 * core's node it replaces. A builder takes the description and the
 * children's finished plans, and the path when there is one: its plan is
 * then tess_plan_create's, else tess_plan_build's with the node's flags,
 * and the caller sets its costs, rows, width and parameters.
 */
static inline Plan *
tess_nodes_build(const TessNode *node, uint32 flags, CustomPath *path,
				 List *targets, List *child_plans, const TessPlanConfig *config)
{
	return path != NULL ? tess_plan_create(path, targets, child_plans, config) :
		tess_plan_build(node, flags, targets, child_plans, config);
}

/*
 * One child of the plan tess_nodes_build makes: of its path's kind when
 * there is a path, as tess_plan_child says.
 */
static inline bool
tess_nodes_child(CustomPath *path, List *child_plans, int index,
				 TessPlanChild *child)
{
	return path != NULL ? tess_plan_child(path, child_plans, index, child) :
		tess_plan_build_child(child_plans, index, child);
}

/* How TessPack stands above its child. */
#define PACK_DENSE 0
#define PACK_PHYSICAL_TARGETS 1
#define PACK_FORWARD 2

/*
 * A pack's description: its targets, and each one's position among the
 * targets of the child, or of the plan under the child, a subquery scan,
 * whose batches the pack forwards. A dense pack reads target N from the
 * child's target N and has no positions.
 */
typedef struct TessPackPlan
{
	int			mode;
	List	   *targets;
	int		   *positions;
} TessPackPlan;

extern const TessNode tess_pack_node;
extern const CustomScanMethods tess_pack_scan_methods;
extern bool tess_pack_forwards(const Path *path);
extern bool tess_pack_reads_blocks(const Path *path);
extern Plan *tess_pack_build(const TessPackPlan *plan, List *child_plans,
							 CustomPath *path);

/*
 * A heap scan's description: its targets, its relation and that
 * relation's number of columns, and a lookup scan's plan data
 * (tess_heap_lookup_data), else NULL. Its children, a bitmap's or an
 * index's plan, come from the PostgreSQL planner's paths alone.
 */
typedef struct TessHeapScanPlan
{
	List	   *targets;
	Index		relid;
	int			ncolumns;
	List	   *lookup;
} TessHeapScanPlan;

extern const TessNode tess_heap_scan_node;
extern const CustomScanMethods tess_heap_scan_scan_methods;
/* The node's scan of a bitmap's pages in place of the core's bitmap heap scan. */
extern Path *tess_heap_bitmap_path(PlannerInfo *root, BitmapHeapPath *bitmap,
								   PathTarget *target);
/* The node over the core's index scan, in the index's order. */
extern Path *tess_heap_index_path(PlannerInfo *root, IndexPath *index, PathTarget *target);
/*
 * The node's lookup mode, inside the module only: a scan of an index of
 * its relation for the arrays of keys a join gives it. The path belongs
 * to the join that builds it; `lookup` is its plan data
 * (tess_heap_lookup_data). The join finds the scan below it, at most one
 * TessFilter down, and gives it each batch's keys after a rescan.
 */
extern List *tess_heap_lookup_data(Oid index, Oid opfuncid, Oid subtype, Oid collation);
extern Path *tess_heap_lookup_path(PlannerInfo *root, RelOptInfo *rel, PathTarget *target,
								   List *lookup, double rows);
extern PlanState *tess_heap_lookup_scan(PlanState *inner);
/*
 * The node's time, in the scan model's units, for rows of a relation an
 * index gives and the relation's clauses over them (scan_planner.c).
 */
extern double tess_scan_index_rows_time(PlannerInfo *root, RelOptInfo *rel, double rows);
extern Path *tess_scan_lookup_path(PlannerInfo *root, RelOptInfo *rel, List *lookup,
								   double rows);
extern void tess_heap_lookup(PlanState *scan, Datum keys);
extern uint64 tess_heap_lookup_searches(PlanState *scan);
extern Plan *tess_heap_scan_build(const TessHeapScanPlan *plan,
								  List *child_plans, CustomPath *path);

/*
 * A filter's description: its targets, its clauses in the order they are
 * evaluated, none left on the child's plan, and the relation they are
 * over, which the node names. Its scan tuple is its batch child's
 * targets, by position.
 */
typedef struct TessFilterPlan
{
	List	   *targets;
	List	   *clauses;
	Index		relid;
} TessFilterPlan;

extern const TessNode tess_filter_node;
extern const CustomScanMethods tess_filter_scan_methods;
extern Node *tess_filter_create_state(CustomScan *cscan);
/* The child of a TessFilter's state, or NULL for another node. */
extern PlanState *tess_filter_child(PlanState *state);
extern Plan *tess_filter_build(const TessFilterPlan *plan, List *child_plans,
							   CustomPath *path);
extern void tess_filter_planner_init(void);
extern Path *tess_filter_row_path(PlannerInfo *root, RelOptInfo *rel, Path *seqscan);
extern Path *tess_filter_batch_input(PlannerInfo *root, Path *path);

extern const TessNode tess_agg_node;
extern const CustomScanMethods tess_agg_scan_methods;
extern void tess_agg_planner_init(void);

#if TESS_MPP
/*
 * GPORCA's finished plan with Tessera's nodes in place of the core's
 * (gporca.c), through a planner hook.
 */
extern void tess_gporca_init(void);
/*
 * GPORCA's sequential scan, or its dynamic scan of a partitioned table,
 * read in batches, the scan changed in place where it stays under a
 * pack; NULL, the scan untouched, where no node reads its table.
 */
extern Plan *tess_scan_rewrite(SeqScan *scan, List *rtable);
/*
 * The partitions a GPORCA dynamic scan reads, read in batches of the root
 * table's ncolumns columns (dynamic_scan.c); targets are its columns.
 */
extern const TessNode tess_dynamic_scan_node;
extern const CustomScanMethods tess_dynamic_scan_scan_methods;
extern Plan *tess_dynamic_scan_build(const DynamicSeqScan *scan, List *targets,
									 int ncolumns);
/*
 * Whether TessAgg takes GPORCA's grouping in one stage, and its plan
 * over the batches of the Agg's child, whose columns keep their
 * positions. A sorted grouping comes over its sort's input.
 */
extern bool tess_agg_takes(Agg *agg);
extern Plan *tess_agg_rewrite(Agg *agg, Plan *child);
/*
 * Whether TessAgg takes both stages of GPORCA's grouping, the final one
 * (upper) over a Motion over the partial one (lower), inputs the
 * Motion's columns followed down to the tables; and the plan of one
 * stage, the final one where final is true, over the batches of its
 * child: of the partial one's input, or of the Motion.
 */
extern bool tess_agg_takes_stages(Agg *upper, Agg *lower, List *inputs);
extern Plan *tess_agg_rewrite_stage(Agg *upper, Agg *lower, List *inputs, bool final,
									Plan *child);
/*
 * Whether TessHashJoin takes GPORCA's hash join, NOT IN where never_null
 * says its key's columns are never NULL; and its plan over the batches of
 * the join's outer side and of its Hash's input, whose columns keep their
 * positions.
 */
extern bool tess_join_takes(HashJoin *join, bool never_null);
extern Plan *tess_join_rewrite(HashJoin *join, bool never_null, Plan *outer, Plan *inner);
/* A key's integer GPORCA widened to compare it with another type's; else the key. */
extern Node *tess_join_unwidened(Node *node);
#endif

extern const TessNode tess_hash_join_node;
/*
 * The flag of a path whose node reads rows only from its children: on a
 * fork of the Greenplum family the core's targeted dispatch then follows
 * the children (extensible.h); 0 on other cores. Every node of this
 * module sets it but those that read a table themselves, TessHeapScan and
 * TessFilter, which name the table (scanrelid); TessLimit, which builds
 * on installed headers only, sets the core's flag itself. TessPack, which
 * may read the blocks of its child's table in the child's place, returns
 * the rows the child would, on the same segments.
 */
#ifdef CUSTOMPATH_GP_CHILD_ROWS_ONLY
#define TESS_CHILD_ROWS_ONLY CUSTOMPATH_GP_CHILD_ROWS_ONLY
#else
#define TESS_CHILD_ROWS_ONLY 0
#endif

/*
 * The places of TessHashJoin's two children in its custom_paths and
 * custom_plans: in the order the join starts them, the inner side first,
 * on a fork whose walks of a plan follow that order (extensible.h);
 * outer first elsewhere, as the core's joins keep them. custom_ps, which
 * EXPLAIN prints, lists the outer side first on every core.
 */
#if TESS_MPP
#define JOIN_OUTER_CHILD 1
#define JOIN_INNER_CHILD 0
#else
#define JOIN_OUTER_CHILD 0
#define JOIN_INNER_CHILD 1
#endif
extern const CustomScanMethods tess_hash_join_scan_methods;
extern void tess_hash_join_planner_init(void);

/* TessSort's flags: it reads its rows again backwards, as the core's Sort. */
#define SORT_FLAGS (CUSTOMPATH_SUPPORT_BACKWARD_SCAN | TESS_CHILD_ROWS_ONLY)

/*
 * A sort's description: its targets, each one's position among the
 * child's targets, and its keys, each the position of a target, with
 * their kinds, flags, operators and collations.
 */
typedef struct TessSortPlan
{
	List	   *targets;
	List	   *positions;
	List	   *keys;
	List	   *kinds;
	List	   *flags;
	List	   *sortops;
	List	   *collations;
} TessSortPlan;

extern const TessNode tess_sort_node;
extern const CustomScanMethods tess_sort_scan_methods;
extern void tess_sort_planner_init(void);
extern Plan *tess_sort_build(const TessSortPlan *plan, List *child_plans,
							 CustomPath *path);
#if TESS_MPP
/*
 * A sort's description from the keys of a finished plan's node, each the
 * position of a target (from 1) with its operator, collation and order
 * of nulls; each target a column of the child, an OUTER_VAR. False for
 * another target, a key TessSort does not take, or without the kernels
 * module.
 */
extern bool tess_sort_describe(List *targets, int nkeys, const AttrNumber *columns,
							   const Oid *sortops, const Oid *collations,
							   const bool *nulls_first, TessSortPlan *plan);
#endif

extern const TessNode tess_gather_node;
extern const CustomScanMethods tess_gather_scan_methods;
extern const TessNode tess_send_node;
extern const CustomScanMethods tess_send_scan_methods;
extern const TessNode tess_gather_merge_node;
extern const CustomScanMethods tess_gather_merge_scan_methods;
extern void tess_gather_planner_init(void);
extern void tess_gather_add_paths(PlannerInfo *root, RelOptInfo *rel);
extern Path *tess_gather_path(PlannerInfo *root, RelOptInfo *rel, Path *subpath);
extern Path *tess_gather_merge_path(PlannerInfo *root, RelOptInfo *rel, Path *sorted,
									PathTarget *target);

extern const TessNode tess_append_node;
extern const CustomScanMethods tess_append_scan_methods;

#endif							/* TESSERA_NODES_REGISTRY_H */

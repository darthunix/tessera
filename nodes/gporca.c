/*
 * GPORCA's finished plans with Tessera's nodes in place of the core's.
 * The planner hook walks the plan GPORCA hands back and each of its
 * subplans, and puts a TessAgg in place of a grouping the node takes,
 * in one stage or in both of two, with a TessSort over it in place of
 * the order of a sorted one, a TessSort and a TessLimit in place of a
 * sort and its limit on the segments, and a TessHashJoin in place of a
 * hash join and its Hash, each over the batches of its input: a scan
 * read in batches, or the core's node below through a TessPack. A plan
 * of the PostgreSQL planner, a query GPORCA handed back among them,
 * holds Tessera's nodes from its paths already and is left as it is.
 * GPORCA chose the plan's shape: no cost is compared, and no Motion
 * changes. See docs/greengage.md.
 */
#include "postgres.h"

#include "access/htup_details.h"
#include "catalog/pg_attribute.h"
#include "nodes/makefuncs.h"
#include "nodes/nodeFuncs.h"
#include "optimizer/clauses.h"
#include "optimizer/optimizer.h"
#include "optimizer/planner.h"
#include "parser/parsetree.h"
#include "utils/lsyscache.h"
#include "utils/syscache.h"

#include "tessera/plan.h"
#include "tessera/runtime.h"

#include "internal.h"
#include "limit.h"
#include "registry.h"

#if TESS_MPP

static planner_hook_type previous_planner_hook = NULL;

typedef struct Rewrite
{
	PlannedStmt *stmt;
	/* The id of the next node put in, past the plan's largest. */
	int			next_id;
} Rewrite;

/*
 * How the node above reads a node's rows, and where the node runs: the
 * flags of the walk.
 */
/* In their order, as all but a Motion that does not merge may. */
#define READ_ORDERED 0x1
/* Marking and restoring its place in them, as a Merge Join's sides do. */
#define READ_MARKED 0x2
/* Under a limit: the node above, or above a Result or a merging Motion. */
#define READ_LIMITED 0x4
/* On the segments: in a slice whose gang reads their databases. */
#define ON_SEGMENTS 0x8
/*
 * Read again: on a nested loop's inner side or in a subplan, with no
 * Motion between, whose child begins another slice.
 */
#define READ_AGAIN 0x10

static Plan *walk(Rewrite *rewrite, Plan *plan, uint32 reads);
static bool holds(Plan *plan, NodeTag kind);
static uint32 slice_place(Rewrite *rewrite, int index);

/* The places of a node's children in the plan, for the walks. */
static List *
child_places(Plan *plan)
{
	List	   *places = list_make2(&plan->lefttree, &plan->righttree);
	List	   *children = NIL;
	ListCell   *cell;

	switch (nodeTag(plan))
	{
		case T_Append:
			children = ((Append *) plan)->appendplans;
			break;
		case T_MergeAppend:
			children = ((MergeAppend *) plan)->mergeplans;
			break;
		case T_Sequence:
			children = ((Sequence *) plan)->subplans;
			break;
		case T_CustomScan:
			children = ((CustomScan *) plan)->custom_plans;
			break;
		case T_BitmapAnd:
			children = ((BitmapAnd *) plan)->bitmapplans;
			break;
		case T_BitmapOr:
			children = ((BitmapOr *) plan)->bitmapplans;
			break;
		case T_SubqueryScan:
			places = lappend(places, &((SubqueryScan *) plan)->subplan);
			break;
		default:
			break;
	}
	foreach(cell, children)
		places = lappend(places, &lfirst(cell));
	return places;
}

static int
largest_id(Plan *plan)
{
	int			largest;
	ListCell   *cell;

	if (plan == NULL)
		return -1;
	largest = plan->plan_node_id;
	foreach(cell, child_places(plan))
	{
		/* Out of Max, which would walk the child twice. */
		int			child = largest_id(*(Plan **) lfirst(cell));

		largest = Max(largest, child);
	}
	return largest;
}

/*
 * The plan whose columns a node's OUTER_VAR names, or its INNER_VAR, as
 * the core's EXPLAIN finds it.
 */
static Plan *
child_of(Plan *plan, bool inner)
{
	switch (nodeTag(plan))
	{
		case T_CustomScan:
			{
				List	   *children = ((CustomScan *) plan)->custom_plans;

				if (list_length(children) == 1)
					return inner ? NULL : linitial(children);
				if (list_length(children) == 2)
					return list_nth(children, inner ? JOIN_INNER_CHILD : JOIN_OUTER_CHILD);
				return NULL;
			}
		case T_Append:
			return inner ? NULL : linitial(((Append *) plan)->appendplans);
		case T_MergeAppend:
			return inner ? NULL : linitial(((MergeAppend *) plan)->mergeplans);
		case T_Sequence:
			return inner ? NULL : llast(((Sequence *) plan)->subplans);
		default:
			return inner ? innerPlan(plan) : outerPlan(plan);
	}
}

static Node *resolve_mutator(Node *node, void *context);

/* A column of a node's output in the columns of the tables below. */
static Node *
resolve_output(Plan *plan, AttrNumber column)
{
	if (plan == NULL || column < 1 || column > list_length(plan->targetlist))
		return NULL;
	return resolve_mutator((Node *) list_nth_node(TargetEntry, plan->targetlist,
												  column - 1)->expr, plan);
}

/*
 * An expression of a node, its references to its children's columns
 * followed down to the tables' columns, through the scan tuples of
 * Tessera's nodes, which are resolved before their parents'. A reference
 * that leads nowhere stays.
 */
static Node *
resolve_mutator(Node *node, void *context)
{
	Plan	   *plan = (Plan *) context;
	Var		   *var = (Var *) node;
	Node	   *found = NULL;

	if (node == NULL)
		return NULL;
	if (!IsA(node, Var) || var->varlevelsup != 0)
		return expression_tree_mutator(node, resolve_mutator, context);
	if (var->varno == OUTER_VAR || var->varno == INNER_VAR)
		found = resolve_output(child_of(plan, var->varno == INNER_VAR), var->varattno);
	else if (var->varno == INDEX_VAR)
	{
		/* The list of the scan tuple, which holds the tables' columns. */
		List	   *tlist = IsA(plan, CustomScan) ? ((CustomScan *) plan)->custom_scan_tlist :
			IsA(plan, IndexOnlyScan) ? ((IndexOnlyScan *) plan)->indextlist :
			IsA(plan, DynamicIndexOnlyScan) ?
			((DynamicIndexOnlyScan *) plan)->indexscan.indextlist :
			IsA(plan, ForeignScan) ? ((ForeignScan *) plan)->fdw_scan_tlist : NIL;

		if (var->varattno >= 1 && var->varattno <= list_length(tlist))
			found = (Node *) copyObject(list_nth_node(TargetEntry, tlist,
													  var->varattno - 1)->expr);
	}
	return found != NULL ? found : copyObject(node);
}

/*
 * Whether an expression still names a column of a plan's tuple, which
 * EXPLAIN cannot follow from a custom scan's list: an INDEX_VAR there
 * would name the list itself, which it would follow without end.
 */
static bool
names_tuple(Node *node, void *context)
{
	if (node == NULL)
		return false;
	if (IsA(node, Var) && IS_SPECIAL_VARNO(((Var *) node)->varno))
		return true;
	return expression_tree_walker(node, names_tuple, context);
}

typedef struct IndexContext
{
	List	   *tlist;
	/* The scan tuple is the child's targets: OUTER_VAR k is its entry k. */
	bool		by_position;
} IndexContext;

/*
 * An expression of a node with each part its scan tuple holds made a
 * reference to it, as set_customscan_references gives the PostgreSQL
 * planner's nodes: a whole expression first, never one that reads
 * neither a column nor an aggregate, such as a constant or a limit's
 * parameter, which the node evaluates before it reads a row.
 */
static Node *
index_mutator(Node *node, void *context)
{
	IndexContext *index = (IndexContext *) context;

	if (node == NULL)
		return NULL;
	if (index->by_position && IsA(node, Var) && ((Var *) node)->varno == OUTER_VAR &&
		((Var *) node)->varlevelsup == 0)
	{
		Var		   *var = copyObject((Var *) node);

		var->varno = INDEX_VAR;
		return (Node *) var;
	}
	if (!IsA(node, Const) && (contain_var_clause(node) || contain_agg_clause(node)))
	{
		foreach_node(TargetEntry, entry, index->tlist)
		{
			if (equal(node, entry->expr))
				return (Node *) makeVar(INDEX_VAR, entry->resno, exprType(node),
										exprTypmod(node), exprCollation(node), 0);
		}
	}
	return expression_tree_mutator(node, index_mutator, context);
}

/*
 * A node of Tessera put in place of the core's node replaced, with its
 * children made before it: the replaced node's costs, rows, width and
 * parameters, an id past the plan's largest, and its references made as
 * set_plan_references makes the PostgreSQL planner's, which never runs
 * on GPORCA's plan. The scan tuple of a pack or a filter is its child's
 * targets by position, resolved first, and the node's own references
 * name its entries; another node's scan tuple names its child's columns
 * by OUTER_VAR, as its targets do, which are matched to it before it is
 * resolved. EXPLAIN prints a scan tuple's entries, which must name the
 * tables' columns: it finds no child of a custom scan for OUTER_VAR. A
 * node already finished, or the core's, is left.
 */
static void
finish(Rewrite *rewrite, Plan *plan, Plan *replaced)
{
	CustomScan *scan = (CustomScan *) plan;
	const TessNode *node = tess_plan_node(plan);
	IndexContext index;

	/* GPORCA numbers from 0 at the top, which is never a node of Tessera. */
	if (node == NULL || plan->plan_node_id != 0)
		return;
	foreach_ptr(Plan, child, scan->custom_plans)
		finish(rewrite, child, replaced);
	plan->startup_cost = replaced->startup_cost;
	plan->total_cost = replaced->total_cost;
	plan->plan_rows = replaced->plan_rows;
	plan->plan_width = replaced->plan_width;
	plan->parallel_safe = replaced->parallel_safe;
	plan->extParam = bms_copy(replaced->extParam);
	plan->allParam = bms_copy(replaced->allParam);
	plan->flow = replaced->flow;
	plan->plan_node_id = rewrite->next_id++;
	/* EXPLAIN names a relation that a custom scan's list holds, as a path's. */
	if (scan->scan.scanrelid > 0)
		scan->custom_relids = bms_make_singleton(scan->scan.scanrelid);
	if (scan->custom_scan_tlist == NIL)
		return;
	index.tlist = scan->custom_scan_tlist;
	index.by_position = node == &tess_pack_node || node == &tess_filter_node ||
		node == &tess_sort_node || node == &tess_limit_node;
	if (index.by_position)
	{
		foreach_node(TargetEntry, entry, index.tlist)
		{
			Node	   *column = resolve_output(linitial(scan->custom_plans), entry->resno);

			if (column != NULL && !names_tuple(column, NULL))
				entry->expr = (Expr *) column;
		}
	}
	plan->targetlist = (List *) index_mutator((Node *) plan->targetlist, &index);
	plan->qual = (List *) index_mutator((Node *) plan->qual, &index);
	scan->custom_exprs = (List *) index_mutator((Node *) scan->custom_exprs, &index);
	if (!index.by_position)
	{
		foreach_node(TargetEntry, entry, index.tlist)
		{
			Node	   *column = resolve_mutator((Node *) entry->expr, plan);

			if (!names_tuple(column, NULL))
				entry->expr = (Expr *) column;
		}
	}
}

/*
 * The batches of a node's input, which it reads in no order: a scan the
 * node reads in batches, or the core's node, walked, through a TessPack,
 * whose targets are its columns by position. reads: the walk's flags of
 * the node, of which only where it runs counts.
 */
static Plan *
batch_input(Rewrite *rewrite, Plan *plan, uint32 reads)
{
	TessPackPlan pack = {.mode = PACK_DENSE};
	Plan	   *batch;

	if ((IsA(plan, SeqScan) || IsA(plan, DynamicSeqScan)) &&
		(batch = tess_scan_rewrite((SeqScan *) plan, rewrite->stmt->rtable)) != NULL)
	{
		/*
		 * The rewrite read each partition's storage, which the plan's
		 * relations, the root's alone, do not show: a change of one makes
		 * a cached plan planned again.
		 */
		if (IsA(plan, DynamicSeqScan))
			rewrite->stmt->relationOids =
				list_concat_unique_oid(rewrite->stmt->relationOids,
									   ((DynamicSeqScan *) plan)->partOids);
		finish(rewrite, batch, plan);
		return batch;
	}
	plan = walk(rewrite, plan, reads & (ON_SEGMENTS | READ_AGAIN));
	if (tess_plan_node(plan) != NULL)
		return plan;
	foreach_node(TargetEntry, entry, plan->targetlist)
		pack.targets = lappend(pack.targets,
							   makeTargetEntry((Expr *) makeVarFromTargetEntry(OUTER_VAR, entry),
											   entry->resno, NULL, false));
	batch = tess_pack_build(&pack, list_make1(plan), NULL);
	finish(rewrite, batch, plan);
	return batch;
}

/* Whether a node's columns are its input's first ones, in their order. */
static bool
in_order(Plan *plan)
{
	foreach_node(TargetEntry, entry, plan->targetlist)
	{
		Var		   *var = (Var *) entry->expr;

		if (!IsA(var, Var) || var->varno != OUTER_VAR || var->varlevelsup != 0 ||
			var->varattno != entry->resno)
			return false;
	}
	return true;
}

/*
 * A sorted grouping over its Sort as a grouping over the Sort's input,
 * which TessAgg hashes: a copy over the input, whose columns the Sort
 * passes on in their order, as the core's Sort returns its input's rows.
 * NULL where the grouping's child is not such a Sort.
 */
static Agg *
unsorted(Agg *agg)
{
	Sort	   *sort = (Sort *) agg->plan.lefttree;
	Agg		   *copy;

	if (sort == NULL || !IsA(sort, Sort) || sort->plan.initPlan != NIL ||
		!in_order(&sort->plan))
		return NULL;
	copy = makeNode(Agg);
	*copy = *agg;
	copy->plan.lefttree = sort->plan.lefttree;
	return copy;
}

/*
 * The order of a sorted grouping's groups, which TessAgg, hashing, does
 * not keep, as a TessSort over it takes it: the Sort's keys the grouping
 * returns, the longest prefix of them, which orders its groups as the
 * Sort ordered its input. Without such a key the groups come in no order
 * a node above can read, and *sorted is false. False where TessSort does
 * not take a key.
 */
static bool
group_order(Agg *agg, Sort *sort, TessSortPlan *order, bool *sorted)
{
	AttrNumber *columns = palloc_array(AttrNumber, Max(sort->numCols, 1));
	List	   *targets = NIL;
	int			nkeys = 0;

	*sorted = false;
	for (; nkeys < sort->numCols; nkeys++)
	{
		columns[nkeys] = 0;
		foreach_node(TargetEntry, entry, agg->plan.targetlist)
		{
			Var		   *var = (Var *) entry->expr;

			if (IsA(var, Var) && var->varno == OUTER_VAR && var->varlevelsup == 0 &&
				var->varattno == sort->sortColIdx[nkeys])
			{
				columns[nkeys] = entry->resno;
				break;
			}
		}
		if (columns[nkeys] == 0)
			break;
	}
	if (nkeys == 0)
		return true;
	*sorted = true;
	foreach_node(TargetEntry, entry, agg->plan.targetlist)
		targets = lappend(targets,
						  makeTargetEntry((Expr *) makeVarFromTargetEntry(OUTER_VAR, entry),
										  entry->resno, NULL, false));
	return tess_sort_describe(targets, nkeys, columns, sort->sortOperators,
							  sort->collations, sort->nullsFirst, order);
}

/*
 * Both stages of a grouping, the final one over a Motion over the
 * partial one, as TessAgg nodes: the partial one in place of the core's
 * under the Motion, which is left as it was, and the final one, returned,
 * over the Motion's batches. NULL where TessAgg does not take both: a
 * Motion that merges sorted streams among them, which the partial
 * TessAgg would not keep sorted.
 */
static Plan *
stages(Rewrite *rewrite, Agg *upper, uint32 reads)
{
	Plan	   *motion = upper->plan.lefttree;
	Agg		   *partial;
	Agg		   *lower;
	List	   *inputs = NIL;
	Plan	   *built;

	if (motion == NULL || !IsA(motion, Motion) || ((Motion *) motion)->sendSorted ||
		!IsA(motion->lefttree, Agg))
		return NULL;
	partial = (Agg *) motion->lefttree;
	lower = partial->aggstrategy == AGG_SORTED ? unsorted(partial) : partial;
	/* The Motion passes the partial grouping's columns in their order. */
	if (lower == NULL || !in_order(motion))
		return NULL;
	/* The partial values, followed through the core's partial grouping. */
	foreach_node(TargetEntry, entry, motion->targetlist)
		inputs = lappend(inputs, resolve_output(motion, entry->resno));
	if (!tess_agg_takes_stages(upper, lower, inputs))
		return NULL;
	built = tess_agg_rewrite_stage(upper, lower, inputs, false,
								   batch_input(rewrite, lower->plan.lefttree,
											   slice_place(rewrite, ((Motion *) motion)->motionID)));
	finish(rewrite, built, &partial->plan);
	motion->lefttree = built;
	return tess_agg_rewrite_stage(upper, lower, inputs, true,
								  batch_input(rewrite, motion, reads));
}

/*
 * A grouping as TessAgg nodes, in one stage or in two: a sorted one, over
 * its Sort, as a grouping over the Sort's input, with a TessSort over it
 * by the Sort's keys where the node above reads its rows in order, or
 * reads them again over a Motion below, which the Sort's rows spared a
 * second read; there a grouping by a parameter stays the core's, as a new
 * value would read the Motion again. NULL where TessAgg or TessSort does
 * not take it.
 */
static Plan *
grouping(Rewrite *rewrite, Agg *agg, uint32 reads)
{
	Plan	   *replaced = &agg->plan;
	TessSortPlan order = {0};
	bool		sorted = false;
	Plan	   *built = NULL;

	if (agg->aggstrategy == AGG_SORTED)
	{
		bool		again = (reads & READ_AGAIN) && IsA(agg->plan.lefttree, Sort) &&
			holds(agg->plan.lefttree, T_Motion);

		if (((reads & READ_ORDERED) || again) && IsA(agg->plan.lefttree, Sort) &&
			(!group_order(agg, (Sort *) agg->plan.lefttree, &order, &sorted) ||
			 (again && (!sorted || agg->plan.extParam != NULL))))
			return NULL;
		agg = unsorted(agg);
		if (agg == NULL)
			return NULL;
	}
	if (agg->aggsplit == AGGSPLIT_FINAL_DESERIAL)
		built = stages(rewrite, agg, reads);
	else if (tess_agg_takes(agg))
		built = tess_agg_rewrite(agg, batch_input(rewrite, agg->plan.lefttree, reads));
	if (built == NULL)
		return NULL;
	finish(rewrite, built, replaced);
	if (sorted)
	{
		built = tess_sort_build(&order, list_make1(built), NULL);
		finish(rewrite, built, replaced);
	}
	return built;
}

/*
 * The core's nodes the rewrite leaves as they are, with the nodes below
 * them: a set operation's, the selector of partitions that GPORCA's
 * dynamic scans read, and the Sequence and Shared Scan of a common table
 * expression shared between slices.
 */
static bool
kept(Plan *plan)
{
	switch (nodeTag(plan))
	{
		case T_Append:
		case T_MergeAppend:
		case T_RecursiveUnion:
		case T_SetOp:
		case T_Sequence:
		case T_ShareInputScan:
		case T_PartitionSelector:
			return true;
		default:
			return false;
	}
}

/*
 * A Sort on the segments as a TessSort by its keys over its input's
 * batches. NULL where it stays the core's: on the coordinator, under a
 * Merge Join, which marks and restores its place in the sorted rows,
 * over a set operation, and over a key TessSort does not take or, under
 * a limit, a first key compared by its type's function of a type passed
 * by value, whose bounded heap of the core's stays ahead.
 */
static Plan *
sorting(Rewrite *rewrite, Sort *sort, uint32 reads)
{
	TessSortPlan order;
	Plan	   *built;

	if (!(reads & ON_SEGMENTS) || (reads & READ_MARKED) || sort->plan.initPlan != NIL ||
		sort->plan.lefttree == NULL || kept(sort->plan.lefttree) || !in_order(&sort->plan) ||
		!tess_sort_describe(sort->plan.targetlist, sort->numCols, sort->sortColIdx,
							sort->sortOperators, sort->collations, sort->nullsFirst, &order))
		return NULL;
	if ((reads & READ_LIMITED) && linitial_int(order.kinds) == TESS_SORT_KIND_GENERIC &&
		get_typbyval(exprType((Node *) list_nth_node(TargetEntry, order.targets,
													  linitial_int(order.keys))->expr)))
		return NULL;
	built = tess_sort_build(&order, list_make1(batch_input(rewrite, sort->plan.lefttree, reads)),
							NULL);
	finish(rewrite, built, &sort->plan);
	return built;
}

/*
 * A Limit on the segments over a sort, with its child walked first, as a
 * TessLimit, whose bound reaches the TessSort below; the Limit itself,
 * over its child walked, where it stays the core's.
 */
static Plan *
limiting(Rewrite *rewrite, Limit *limit, uint32 reads)
{
	TessLimitPlan plan = {0};
	Plan	   *built;

	limit->plan.lefttree = walk(rewrite, limit->plan.lefttree,
								READ_ORDERED | (limit->limitCount != NULL ? READ_LIMITED : 0) |
								(reads & (ON_SEGMENTS | READ_AGAIN)));
	if (!(reads & ON_SEGMENTS) || limit->plan.initPlan != NIL ||
		tess_plan_node(limit->plan.lefttree) != &tess_sort_node || !in_order(&limit->plan))
		return &limit->plan;
	plan.targets = limit->plan.targetlist;
	plan.offset = (Node *) copyObject(limit->limitOffset);
	plan.count = (Node *) copyObject(limit->limitCount);
	built = tess_limit_build(&plan, list_make1(limit->plan.lefttree), NULL);
	finish(rewrite, built, &limit->plan);
	return built;
}

/*
 * Whether a node or one below it is of a kind: a Motion from another
 * slice.
 */
static bool
holds(Plan *plan, NodeTag kind)
{
	ListCell   *cell;

	if (plan == NULL)
		return false;
	if (nodeTag(plan) == kind)
		return true;
	foreach(cell, child_places(plan))
	{
		if (holds(*(Plan **) lfirst(cell), kind))
			return true;
	}
	return false;
}

/*
 * Whether a column of a node's output is never NULL: a column declared
 * NOT NULL of a table a scan reads, passed up by nodes that make no NULL
 * of it, as a join does on its side that may be NULL.
 */
static bool
never_null(Rewrite *rewrite, Plan *plan, AttrNumber column)
{
	Var		   *var;
	RangeTblEntry *rte;
	HeapTuple	tuple;
	bool		declared;

	if (plan == NULL || column < 1 || column > list_length(plan->targetlist))
		return false;
	var = (Var *) list_nth_node(TargetEntry, plan->targetlist, column - 1)->expr;
	while (IsA(var, RelabelType))
		var = (Var *) ((RelabelType *) var)->arg;
	if (!IsA(var, Var) || var->varlevelsup != 0)
		return false;
	/* An index-only scan's column: the table's column its index returns. */
	if (var->varno == INDEX_VAR)
	{
		List	   *index = IsA(plan, IndexOnlyScan) ? ((IndexOnlyScan *) plan)->indextlist :
			IsA(plan, DynamicIndexOnlyScan) ?
			((DynamicIndexOnlyScan *) plan)->indexscan.indextlist : NIL;

		if (var->varattno < 1 || var->varattno > list_length(index))
			return false;
		var = (Var *) list_nth_node(TargetEntry, index, var->varattno - 1)->expr;
		if (!IsA(var, Var) || var->varlevelsup != 0 || IS_SPECIAL_VARNO(var->varno))
			return false;
	}
	if (var->varno == OUTER_VAR || var->varno == INNER_VAR)
	{
		switch (nodeTag(plan))
		{
			case T_HashJoin:
			case T_NestLoop:
			case T_MergeJoin:
				{
					JoinType	type = ((Join *) plan)->jointype;

					if (var->varno == OUTER_VAR ? type == JOIN_RIGHT || type == JOIN_FULL :
						type != JOIN_INNER && type != JOIN_RIGHT)
						return false;
					break;
				}
			case T_Agg:
				if (((Agg *) plan)->groupingSets != NIL)
					return false;
				break;
			case T_Motion:
			case T_Hash:
			case T_Sort:
			case T_Material:
			case T_Limit:
			case T_Unique:
			case T_Result:
				break;
			default:
				return false;
		}
		return never_null(rewrite, child_of(plan, var->varno == INNER_VAR), var->varattno);
	}
	if (var->varno < 1 || var->varno > list_length(rewrite->stmt->rtable) || var->varattno < 1)
		return false;
	rte = rt_fetch(var->varno, rewrite->stmt->rtable);
	if (rte->rtekind != RTE_RELATION)
		return false;
	tuple = SearchSysCache2(ATTNUM, ObjectIdGetDatum(rte->relid), Int16GetDatum(var->varattno));
	if (!HeapTupleIsValid(tuple))
		return false;
	declared = ((Form_pg_attribute) GETSTRUCT(tuple))->attnotnull;
	ReleaseSysCache(tuple);
	return declared;
}

/* Whether a node or one below it, with no Material between, is a Motion. */
static bool
reads_motion(Plan *plan)
{
	ListCell   *cell;

	if (plan == NULL || IsA(plan, Material))
		return false;
	if (IsA(plan, Motion))
		return true;
	foreach(cell, child_places(plan))
	{
		if (reads_motion(*(Plan **) lfirst(cell)))
			return true;
	}
	return false;
}

/*
 * Whether a join reads its Hash's input as batches: a node the rewrite
 * does not keep, or the selector of partitions GPORCA puts there, which
 * passes its input's rows on and chooses the partitions of the scan on
 * the outer side. The join reads its inner side whole first, so every
 * selector in it has chosen before the outer side reads. A join that may
 * be read again builds its table again from the selector's input read
 * again, which a Motion cannot be.
 */
static bool
inner_taken(Plan *inner, uint32 reads)
{
	if (!IsA(inner, PartitionSelector))
		return !kept(inner);
	return inner->initPlan == NIL && in_order(inner) &&
		!((reads & READ_AGAIN) && reads_motion(inner->lefttree));
}

/*
 * A Hash Join over its Hash as a TessHashJoin over the batches of the
 * join's outer side and of the Hash's input. NULL where it stays the
 * core's: over a set operation, over an inner side it does not read as
 * batches, or where TessHashJoin does not take it.
 */
static Plan *
joining(Rewrite *rewrite, HashJoin *join, uint32 reads)
{
	Plan	   *outer = join->join.plan.lefttree;
	Plan	   *hash = join->join.plan.righttree;
	bool		keys_never_null = false;
	Plan	   *built;

	if (join->join.plan.initPlan != NIL || outer == NULL || hash == NULL ||
		!IsA(hash, Hash) || hash->lefttree == NULL || hash->initPlan != NIL ||
		kept(outer) || !in_order(hash) || !inner_taken(hash->lefttree, reads))
		return NULL;
	/* NOT IN's one clause, an equality of a column of each side. */
	if (join->join.jointype == JOIN_LASJ_NOTIN && list_length(join->hashclauses) == 1 &&
		IsA(linitial(join->hashclauses), OpExpr) &&
		list_length(linitial_node(OpExpr, join->hashclauses)->args) == 2)
	{
		keys_never_null = true;
		foreach_ptr(Expr, key, linitial_node(OpExpr, join->hashclauses)->args)
		{
			/* A widened integer is NULL only where the integer is. */
			Expr	   *arg = (Expr *) tess_join_unwidened((Node *) key);

			while (IsA(arg, RelabelType))
				arg = ((RelabelType *) arg)->arg;
			if (!IsA(arg, Var) || (((Var *) arg)->varno != OUTER_VAR &&
								   ((Var *) arg)->varno != INNER_VAR) ||
				!never_null(rewrite, ((Var *) arg)->varno == OUTER_VAR ? outer : hash,
							((Var *) arg)->varattno))
				keys_never_null = false;
		}
	}
	if (!tess_join_takes(join, keys_never_null))
		return NULL;
	built = tess_join_rewrite(join, keys_never_null, batch_input(rewrite, outer, reads),
							  batch_input(rewrite, hash->lefttree, reads));
	finish(rewrite, built, &join->join.plan);
	built->extParam = bms_union(built->extParam, hash->extParam);
	built->allParam = bms_union(built->allParam, hash->allParam);
	return built;
}

/* ON_SEGMENTS where the plan's slice of this index runs on the segments. */
static uint32
slice_place(Rewrite *rewrite, int index)
{
	GangType	gang;

	if (index < 0 || index >= rewrite->stmt->numSlices)
		return 0;
	gang = rewrite->stmt->slices[index].gangType;
	return gang == GANGTYPE_PRIMARY_READER || gang == GANGTYPE_PRIMARY_WRITER ||
		gang == GANGTYPE_SINGLETON_READER ? ON_SEGMENTS : 0;
}

/*
 * A node and the nodes below it, with Tessera's in place of those it
 * takes. reads: the walk's flags of the node.
 */
static Plan *
walk(Rewrite *rewrite, Plan *plan, uint32 reads)
{
	Plan	   *built;
	uint32		below;
	ListCell   *cell;

	if (plan == NULL || tess_plan_node(plan) != NULL || kept(plan))
		return plan;
	if (IsA(plan, Agg) && (built = grouping(rewrite, (Agg *) plan, reads)) != NULL)
		return built;
	if (IsA(plan, Sort) && (built = sorting(rewrite, (Sort *) plan, reads)) != NULL)
		return built;
	if (IsA(plan, HashJoin) && (built = joining(rewrite, (HashJoin *) plan, reads)) != NULL)
		return built;
	if (IsA(plan, Limit))
		return limiting(rewrite, (Limit *) plan, reads);
	below = (IsA(plan, Motion) && !((Motion *) plan)->sendSorted ? 0 : READ_ORDERED) |
		(IsA(plan, MergeJoin) ? READ_MARKED : 0) |
		(IsA(plan, Result) ? reads & (READ_LIMITED | READ_MARKED) :
		 IsA(plan, Motion) && ((Motion *) plan)->sendSorted ? reads & READ_LIMITED : 0) |
		(IsA(plan, Motion) ? slice_place(rewrite, ((Motion *) plan)->motionID) :
		 reads & (ON_SEGMENTS | READ_AGAIN));
	foreach(cell, child_places(plan))
	{
		Plan	  **place = (Plan **) lfirst(cell);

		*place = walk(rewrite, *place, below |
					  (IsA(plan, NestLoop) && place == &plan->righttree ? READ_AGAIN : 0));
	}
	return plan;
}

/*
 * A statement that reads alone, as Tessera's paths take one: no rows
 * locked, no cursor that scrolls back.
 */
static PlannedStmt *
gporca_planner(Query *parse, int cursorOptions, ParamListInfo boundParams)
{
	PlannedStmt *stmt = previous_planner_hook != NULL ?
		previous_planner_hook(parse, cursorOptions, boundParams) :
		standard_planner(parse, cursorOptions, boundParams);

	if (stmt->planGen == PLANGEN_OPTIMIZER && tess_enabled() &&
		stmt->commandType == CMD_SELECT && stmt->rowMarks == NIL &&
		(cursorOptions & CURSOR_OPT_SCROLL) == 0)
	{
		Rewrite		rewrite = {.stmt = stmt};
		ListCell   *cell;
		int			index = 0;

		rewrite.next_id = largest_id(stmt->planTree) + 1;
		foreach(cell, stmt->subplans)
		{
			int			next = largest_id(lfirst(cell)) + 1;

			rewrite.next_id = Max(rewrite.next_id, next);
		}
		stmt->planTree = walk(&rewrite, stmt->planTree, READ_ORDERED | slice_place(&rewrite, 0));
		foreach(cell, stmt->subplans)
		{
			lfirst(cell) = walk(&rewrite, lfirst(cell),
								READ_ORDERED | READ_AGAIN |
								slice_place(&rewrite, stmt->subplan_sliceIds != NULL ?
											stmt->subplan_sliceIds[index] : -1));
			index++;
		}
	}
	return stmt;
}

void
tess_gporca_init(void)
{
	previous_planner_hook = planner_hook;
	planner_hook = gporca_planner;
}

#endif							/* TESS_MPP */

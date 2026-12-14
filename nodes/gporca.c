/*
 * GPORCA's finished plans with Tessera's nodes in place of the core's.
 * The planner hook walks the plan GPORCA hands back and each of its
 * subplans, and puts a TessAgg in place of a grouping the node takes,
 * over the batches of the grouping's input: a scan read in batches, or
 * the core's node below through a TessPack. A plan of the PostgreSQL
 * planner, a query GPORCA handed back among them, holds Tessera's nodes
 * from its paths already and is left as it is. GPORCA chose the plan's
 * shape: no cost is compared, and no Motion changes. See
 * docs/greengage.md.
 */
#include "postgres.h"

#include "nodes/makefuncs.h"
#include "nodes/nodeFuncs.h"
#include "optimizer/planner.h"

#include "tessera/plan.h"
#include "tessera/runtime.h"

#include "internal.h"
#include "registry.h"

#if TESS_MPP

static planner_hook_type previous_planner_hook = NULL;

typedef struct Rewrite
{
	PlannedStmt *stmt;
	/* The id of the next node put in, past the plan's largest. */
	int			next_id;
} Rewrite;

static Plan *walk(Rewrite *rewrite, Plan *plan);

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
		largest = Max(largest, largest_id(*(Plan **) lfirst(cell)));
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
	else if (var->varno == INDEX_VAR && IsA(plan, CustomScan))
	{
		List	   *tlist = ((CustomScan *) plan)->custom_scan_tlist;

		if (var->varattno >= 1 && var->varattno <= list_length(tlist))
			found = (Node *) copyObject(list_nth_node(TargetEntry, tlist,
													  var->varattno - 1)->expr);
	}
	return found != NULL ? found : copyObject(node);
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
 * planner's nodes: a whole expression first, never a constant.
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
	if (!IsA(node, Const))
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
	if (scan->custom_scan_tlist == NIL)
		return;
	index.tlist = scan->custom_scan_tlist;
	index.by_position = node == &tess_pack_node || node == &tess_filter_node;
	if (index.by_position)
	{
		foreach_node(TargetEntry, entry, index.tlist)
		{
			Node	   *column = resolve_output(linitial(scan->custom_plans), entry->resno);

			if (column != NULL)
				entry->expr = (Expr *) column;
		}
	}
	plan->targetlist = (List *) index_mutator((Node *) plan->targetlist, &index);
	plan->qual = (List *) index_mutator((Node *) plan->qual, &index);
	scan->custom_exprs = (List *) index_mutator((Node *) scan->custom_exprs, &index);
	if (!index.by_position)
	{
		foreach_node(TargetEntry, entry, index.tlist)
			entry->expr = (Expr *) resolve_mutator((Node *) entry->expr, plan);
	}
}

/*
 * The batches of a node's input: a scan the node reads in batches, or
 * the core's node, walked, through a TessPack, whose targets are its
 * columns by position.
 */
static Plan *
batch_input(Rewrite *rewrite, Plan *plan)
{
	TessPackPlan pack = {.mode = PACK_DENSE};
	Plan	   *batch;

	if (IsA(plan, SeqScan) &&
		(batch = tess_scan_rewrite((SeqScan *) plan, rewrite->stmt->rtable)) != NULL)
	{
		finish(rewrite, batch, plan);
		return batch;
	}
	plan = walk(rewrite, plan);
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

/* A node and the nodes below it, with Tessera's in place of those it takes. */
static Plan *
walk(Rewrite *rewrite, Plan *plan)
{
	Plan	   *built;
	ListCell   *cell;

	if (plan == NULL)
		return NULL;
	if (IsA(plan, Agg) && tess_agg_takes((Agg *) plan))
	{
		built = tess_agg_rewrite((Agg *) plan, batch_input(rewrite, plan->lefttree));
		finish(rewrite, built, plan);
		return built;
	}
	foreach(cell, child_places(plan))
	{
		Plan	  **place = (Plan **) lfirst(cell);

		*place = walk(rewrite, *place);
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

		rewrite.next_id = largest_id(stmt->planTree) + 1;
		foreach(cell, stmt->subplans)
			rewrite.next_id = Max(rewrite.next_id, largest_id(lfirst(cell)) + 1);
		stmt->planTree = walk(&rewrite, stmt->planTree);
		foreach(cell, stmt->subplans)
			lfirst(cell) = walk(&rewrite, lfirst(cell));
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

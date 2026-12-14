#include "postgres.h"

#include "access/stratnum.h"
#include "catalog/pg_opfamily_d.h"
#include "catalog/pg_type_d.h"
#include "nodes/nodeFuncs.h"
#include "optimizer/pathnode.h"
#include "optimizer/paths.h"
#include "optimizer/planner.h"
#include "optimizer/tlist.h"
#include "utils/lsyscache.h"

#include "tessera/plan.h"
#include "tessera/runtime.h"

#include "internal.h"

/*
 * The planner of TessSort: the sort keys the node takes, the path that
 * stands in for the core's Sort, and the plan it writes for the executor
 * (sort.c). See docs/nodes.md.
 */

static create_upper_paths_hook_type previous_create_upper_paths_hook = NULL;

static Plan *sort_plan(PlannerInfo *root, RelOptInfo *rel,
					   CustomPath *best_path, List *tlist, List *clauses,
					   List *custom_plans);

static const CustomPathMethods sort_path_methods = {
	.CustomName = "TessSort",
	.PlanCustomPath = sort_plan,
};

/*
 * The place in the target of the expression a path key orders by, with
 * its kind and flags: an int4 or int8 of the integer operator family,
 * ascending or descending. False for any other key.
 */
bool
tess_sort_key_of(PathKey *pathkey, PathTarget *target, Relids relids, int *place,
			TessSortKey *key)
{
	EquivalenceClass *ec = pathkey->pk_eclass;

	if (ec->ec_has_volatile ||
		(pathkey->pk_cmptype != COMPARE_LT && pathkey->pk_cmptype != COMPARE_GT))
		return false;
	foreach_ptr(Expr, expr, target->exprs)
	{
		Oid			type = exprType((Node *) expr);
		TessTableKeyKind kind;

		if (!tess_word_key_order(type, pathkey->pk_opfamily) ||
			!tess_word_key_kind(type, &kind) ||
			find_ec_member_matching_expr(ec, expr, relids) == NULL)
			continue;
		*place = foreach_current_index(expr);
		key->kind = kind;
		key->flags = (pathkey->pk_cmptype == COMPARE_GT ? TESS_SORT_DESCENDING : 0) |
			(pathkey->pk_nulls_first ? TESS_SORT_NULLS_FIRST : 0);
		return true;
	}
	return false;
}

/*
 * A key the kernels do not order by words: its expression's place in the
 * target, the operator that orders it (of the path key's operator family,
 * < or >) and its collation. False for a volatile key or a type without
 * one.
 */
bool
tess_sort_generic_key(PathKey *pathkey, PathTarget *target, Relids relids, int *place,
					  Oid *sortop, Oid *collation)
{
	EquivalenceClass *ec = pathkey->pk_eclass;

	if (ec->ec_has_volatile ||
		(pathkey->pk_cmptype != COMPARE_LT && pathkey->pk_cmptype != COMPARE_GT))
		return false;
	foreach_ptr(Expr, expr, target->exprs)
	{
		EquivalenceMember *member = find_ec_member_matching_expr(ec, expr, relids);

		if (member == NULL)
			continue;
		/* The family's type, as varchar is compared as text. */
		*sortop = get_opfamily_member_for_cmptype(pathkey->pk_opfamily, member->em_datatype,
												  member->em_datatype, pathkey->pk_cmptype);
		if (!OidIsValid(*sortop))
			continue;
		*place = foreach_current_index(expr);
		*collation = ec->ec_collation;
		return true;
	}
	return false;
}

/*
 * Whether a key of type, ordered by the operator family under collation,
 * orders by its bytes: text and varchar under a collation PostgreSQL
 * compares by bytes, by the built-in family of text, and bytea by its
 * own. Another family, a module's, may order otherwise, a default class
 * of varchar of its own among them.
 */
static bool
sort_key_by_bytes(Oid type, Oid opfamily, Oid collation)
{
	type = getBaseType(type);
	if (type == TEXTOID || type == VARCHAROID)
		return opfamily == TEXT_BTREE_FAM_OID && tess_collation_orders_by_bytes(collation);
	return type == BYTEAOID && opfamily == BYTEA_BTREE_FAM_OID;
}

/*
 * The keys of path keys as TessSort and TessGatherMerge take them, in
 * lists for the plan: each key's place in target, its kind and flags, the
 * operator that orders it and its collation. A key of the sort kernels
 * keeps its type's comparison for the rows a generic key before it leaves
 * equal; a key of another type orders by its comparison (sort support),
 * by its abbreviated key where it has one, or, with by_bytes, a string
 * that orders by its bytes by a word of its first bytes. False for a key
 * neither takes.
 */
bool
tess_sort_keys(List *pathkeys, PathTarget *target, Relids relids, bool by_bytes,
			   TessSortKeys *keys)
{
	*keys = (TessSortKeys) {0};
	foreach_node(PathKey, pathkey, pathkeys)
	{
		TessSortKey key;
		int			place;
		Oid			sortop = InvalidOid;
		Oid			collation = InvalidOid;

		if (tess_sort_key_of(pathkey, target, relids, &place, &key))
		{
			Oid			type = exprType(list_nth(target->exprs, place));

			sortop = get_opfamily_member_for_cmptype(pathkey->pk_opfamily, type, type,
													 pathkey->pk_cmptype);
			collation = pathkey->pk_eclass->ec_collation;
		}
		else if (tess_sort_generic_key(pathkey, target, relids, &place, &sortop, &collation))
		{
			key.kind = by_bytes &&
				sort_key_by_bytes(exprType(list_nth(target->exprs, place)),
								  pathkey->pk_opfamily, collation) ?
				TESS_SORT_KIND_BYTES : TESS_SORT_KIND_GENERIC;
			key.flags = (pathkey->pk_cmptype == COMPARE_GT ? TESS_SORT_DESCENDING : 0) |
				(pathkey->pk_nulls_first ? TESS_SORT_NULLS_FIRST : 0);
		}
		else
			return false;
		keys->places = lappend_int(keys->places, place);
		keys->kinds = lappend_int(keys->kinds, (int) key.kind);
		keys->flags = lappend_int(keys->flags, (int) key.flags);
		keys->sortops = lappend_int(keys->sortops, (int) sortop);
		keys->collations = lappend_int(keys->collations, (int) collation);
	}
	return true;
}

/*
 * The node's path in place of the core's full sort: the same planner
 * properties over the batch child of the sort's input, with the key
 * expressions, which the sort's targets hold, and their kinds and flags. NULL when a key is not one the
 * kernels sort, the output has too many columns, or the input cannot be
 * read in batches.
 */
static CustomPath *
make_sort_path(PlannerInfo *root, SortPath *sort)
{
	TessPathConfig config = TESS_STRUCT_INITIALIZER(TessPathConfig);
	Path	   *input = sort->subpath;
	PathTarget *target = input->pathtarget;
	List	   *exprs = NIL;
	TessSortKeys keys;
	int			nkeys = list_length(sort->path.pathkeys);
	int			ncolumns = list_length(target->exprs);
	Path	   *child;

	if (nkeys == 0 || nkeys > TESS_TABLE_MAX_KEYS ||
		ncolumns == 0 || ncolumns > TESS_ROWS_MAX_COLUMNS ||
		!tess_sort_keys(sort->path.pathkeys, target, input->parent->relids, true, &keys))
		return NULL;

	/*
	 * A first key without an abbreviated key (float8, text under a
	 * collation of libc): every row one group, which the node orders by
	 * the comparison, as the core's sort does, and was measured no slower
	 * over the same scan (a million rows: text 2712 ms against 2640,
	 * float8 90.7 against 89.1, float8 and an integer 125.0 against 92.6);
	 * with a key before it, groups of that key's values. Under a limit, a
	 * type passed by value compares cheaply, and the core's bounded heap
	 * of tuples stays ahead of the node's (float8, LIMIT 10: 10.5 ms
	 * against 16.5; text 132.7 against 117.0 the other way): the core's.
	 */
	if (linitial_int(keys.kinds) == TESS_SORT_KIND_GENERIC && root->limit_tuples >= 0 &&
		get_typbyval(exprType(list_nth(target->exprs, linitial_int(keys.places)))))
		return NULL;
	foreach_int(place, keys.places)
		exprs = lappend(exprs, list_nth(target->exprs, place));
	/*
	 * A set operation's constant column would stand for every row's. In the
	 * Greenplum family the merging Motion above looks its keys up in the
	 * sort's targets, where the node shows its first branch's expressions:
	 * the core's sort.
	 */
	if (tess_plan_has_setop_columns((Node *) input->pathtarget->exprs) &&
		(TESS_MPP || tess_path_setop_constant(input)))
		return NULL;
	/* Rows past work_mem go to runs on disk and merge: no gate on the rows. */
	child = tess_batch_input_path(root, input);
	if (child == NULL)
		return NULL;
	config.template_path = &sort->path;
	config.methods = &sort_path_methods;
	config.node = &tess_sort_node;
	config.children = list_make1(child);
	config.expressions = exprs;
	config.node_data = (Node *) list_make4(keys.kinds, keys.flags, keys.sortops,
										   keys.collations);
	config.flags = SORT_FLAGS;
	return tess_path_create(&config);
}

/*
 * The node's path in place of each of the core's full sorts of the
 * ordered relation, also one under a projection. Under LIMIT the limit
 * sets the node a bound at execution and it keeps the best rows in a heap
 * (top-N); WITH TIES, which passes no bound, keeps the core's sort, as
 * does a backend without the kernels module.
 */
static void
create_upper_paths(PlannerInfo *root, UpperRelationKind stage,
				   RelOptInfo *input_rel, RelOptInfo *output_rel, void *extra)
{
	ListCell   *lc;
	const TessKernelOps *kernels;

	if (previous_create_upper_paths_hook != NULL)
		previous_create_upper_paths_hook(root, stage, input_rel, output_rel,
										 extra);
	if (!tess_enabled() || stage != UPPERREL_ORDERED ||
		tess_limit_with_ties(root->parse))
		return;
	/* Without the kernels module there is nothing to sort with. */
	kernels = tess_runtime_kernels();
	if (kernels == NULL)
		return;
	foreach(lc, output_rel->pathlist)
	{
		Path	   *path = lfirst(lc);
		ProjectionPath *projection = NULL;
		CustomPath *sort;

		if (IsA(path, ProjectionPath))
		{
			projection = (ProjectionPath *) path;
			path = projection->subpath;
		}
		/*
		 * A sort in every participant under a Gather Merge: the node sorts
		 * each participant's share, the Gather Merge merges them as it
		 * merges the core's sorts.
		 */
		if (IsA(path, GatherMergePath))
		{
			GatherMergePath *gather = (GatherMergePath *) path;
			ProjectionPath *below = NULL;
			Path	   *subpath = gather->subpath;

			if (IsA(subpath, ProjectionPath))
			{
				below = (ProjectionPath *) subpath;
				subpath = below->subpath;
			}
			if (!IsA(subpath, SortPath))
				continue;
			sort = make_sort_path(root, (SortPath *) subpath);
			if (sort == NULL || !sort->path.parallel_safe)
				continue;
			/* Parallel-aware for the counters the participants share. */
			sort->path.parallel_aware = true;
			if (below != NULL)
				below->subpath = &sort->path;
			else
				gather->subpath = &sort->path;
			continue;
		}
		if (!IsA(path, SortPath))
			continue;
		sort = make_sort_path(root, (SortPath *) path);
		if (sort == NULL)
			continue;
		/*
		 * Replace the path in place rather than through add_path: nothing is
		 * freed, and the sort's input lives on in the input relation.
		 */
		if (projection != NULL)
			projection->subpath = &sort->path;
		else
			lfirst(lc) = sort;
	}

	/*
	 * The node's sort of the cheapest partial path under TessGatherMerge,
	 * at the batch gather's cost of a row: the core's Gather Merge of the
	 * same sort, costed at its own, may have lost to a serial sort already.
	 */
	if (output_rel->consider_parallel && root->sort_pathkeys != NIL &&
		input_rel->partial_pathlist != NIL && output_rel->pathlist != NIL)
	{
		Path	   *input = linitial(input_rel->partial_pathlist);
		CustomPath *sort;
		Path	   *path;

		/* make_sort_path reads a core scan through the node's batch input. */
		if (pathkeys_contained_in(root->sort_pathkeys, input->pathkeys))
			return;
		sort = make_sort_path(root, create_sort_path(root, output_rel, input,
													 root->sort_pathkeys,
													 root->limit_tuples));
		if (sort == NULL || !sort->path.parallel_safe)
			return;
		sort->path.parallel_aware = true;
		/* Every path of the ordered relation emits its target; the relation keeps none. */
		path = tess_gather_merge_path(root, output_rel, &sort->path,
									  ((Path *) linitial(output_rel->pathlist))->pathtarget);
		if (path != NULL)
			add_path(output_rel, path);
	}
}

/*
 * A target is found among the child's targets by its expression, a key
 * among the node's own targets.
 */
static Plan *
sort_plan(PlannerInfo *root, RelOptInfo *rel, CustomPath *best_path,
		  List *tlist, List *clauses, List *custom_plans)
{
	TessPathInfo info = TESS_STRUCT_INITIALIZER(TessPathInfo);
	TessSortPlan plan = {0};
	Plan	   *child = linitial(custom_plans);
	List	   *data;

	tess_path_get_info(best_path, &info);
	/* Over a set operation's rows: its columns are the child's targets. */
	tlist = (List *) tess_plan_setop_columns((Node *) tlist, child);
	info.expressions = (List *) tess_plan_setop_columns((Node *) info.expressions, child);
	data = (List *) info.node_data;
	foreach_node(TargetEntry, entry, tlist)
	{
		TargetEntry *found = tlist_member(entry->expr, child->targetlist);

		plan.positions = lappend_int(plan.positions, found == NULL ? -1 : found->resno - 1);
	}
	foreach_ptr(Expr, expr, info.expressions)
	{
		TargetEntry *found = tlist_member(expr, tlist);

		if (found == NULL)
			elog(ERROR, "TessSort key is missing from its targets");
		plan.keys = lappend_int(plan.keys, found->resno - 1);
	}
	plan.targets = tlist;
	plan.kinds = linitial(data);
	plan.flags = lsecond(data);
	plan.sortops = lthird(data);
	plan.collations = lfourth(data);
	return tess_sort_build(&plan, custom_plans, best_path);
}

/*
 * The output columns are the plan's targets, each a column of the child's
 * target list; the keys are targets too. The keys' expressions travel in
 * custom_exprs, for EXPLAIN.
 */
Plan *
tess_sort_build(const TessSortPlan *plan, List *child_plans, CustomPath *path)
{
	TessPlanConfig config = TESS_STRUCT_INITIALIZER(TessPlanConfig);
	TessPlanChild child = TESS_STRUCT_INITIALIZER(TessPlanChild);
	List	   *columns = NIL;
	List	   *key_exprs = NIL;
	TessPlanWriter *writer;

	if (!tess_nodes_child(path, child_plans, 0, &child))
		elog(ERROR, "TessSort expected a batch child");
	foreach_int(position, plan->positions)
	{
		int			column = position < 0 || position >= child.layout.ntargets ? -1 :
			tess_layout_column(&child.layout, position);

		if (column < 0)
			elog(ERROR, "TessSort target is missing from its child");
		columns = lappend_int(columns, column);
	}
	foreach_int(key, plan->keys)
		key_exprs = lappend(key_exprs,
							copyObject(list_nth_node(TargetEntry, plan->targets, key)->expr));
	writer = tess_plan_writer_create(TESS_SORT_DATA, TESS_SORT_DATA_VERSION);
	tess_plan_write_int_list(writer, "columns", columns);
	tess_plan_write_int_list(writer, "keys", plan->keys);
	tess_plan_write_int_list(writer, "kinds", plan->kinds);
	tess_plan_write_int_list(writer, "flags", plan->flags);
	tess_plan_write_int_list(writer, "sortops", plan->sortops);
	tess_plan_write_int_list(writer, "collations", plan->collations);
	config.methods = &tess_sort_scan_methods;
	config.layout_policy = TESS_LAYOUT_DENSE;
	config.expressions = key_exprs;
	config.scanrelid = 0;
	config.node_data = (Node *) tess_plan_writer_finish(writer);
	/* Its rows take a share of the query's memory, as the core's Sort asks. */
	if (path != NULL)
		tess_path_ask_memory(path, false);
	return tess_nodes_build(&tess_sort_node, SORT_FLAGS | tess_memory_flags(false),
							path, plan->targets, child_plans, &config);
}

#if TESS_MPP
/*
 * A sort's description from the keys of a node of a finished plan, as
 * tess_sort_keys takes path keys: each key the position of a target,
 * ordered by its operator under its collation, nulls first or last. Each
 * target is a column of the child, an OUTER_VAR. False for another
 * target, or for a key neither the sort kernels nor the comparison take.
 */
bool
tess_sort_describe(List *targets, int nkeys, const AttrNumber *columns, const Oid *sortops,
				   const Oid *collations, const bool *nulls_first, TessSortPlan *plan)
{
	*plan = (TessSortPlan) {0};
	/* Without the kernels module there is nothing to sort with. */
	if (tess_runtime_kernels() == NULL || nkeys == 0 || nkeys > TESS_TABLE_MAX_KEYS ||
		targets == NIL || list_length(targets) > TESS_ROWS_MAX_COLUMNS)
		return false;
	for (int i = 0; i < nkeys; i++)
	{
		Oid			opfamily;
		Oid			opcintype;
		int16		strategy;
		Oid			type;
		TessSortKey key;

		if (columns[i] < 1 || columns[i] > list_length(targets) ||
			!get_ordering_op_properties(sortops[i], &opfamily, &opcintype, &strategy))
			return false;
		type = exprType((Node *) list_nth_node(TargetEntry, targets, columns[i] - 1)->expr);
		if (!tess_word_key_order(type, opfamily) || !tess_word_key_kind(type, &key.kind))
			key.kind = sort_key_by_bytes(type, opfamily, collations[i]) ?
				TESS_SORT_KIND_BYTES : TESS_SORT_KIND_GENERIC;
		key.flags = (strategy == BTGreaterStrategyNumber ? TESS_SORT_DESCENDING : 0) |
			(nulls_first[i] ? TESS_SORT_NULLS_FIRST : 0);
		plan->keys = lappend_int(plan->keys, columns[i] - 1);
		plan->kinds = lappend_int(plan->kinds, (int) key.kind);
		plan->flags = lappend_int(plan->flags, (int) key.flags);
		plan->sortops = lappend_int(plan->sortops, (int) sortops[i]);
		plan->collations = lappend_int(plan->collations, (int) collations[i]);
	}
	foreach_node(TargetEntry, entry, targets)
	{
		Var		   *var = (Var *) entry->expr;

		if (!IsA(var, Var) || var->varno != OUTER_VAR || var->varlevelsup != 0 ||
			var->varattno < 1)
			return false;
		plan->positions = lappend_int(plan->positions, var->varattno - 1);
	}
	plan->targets = copyObject(targets);
	return true;
}
#endif

void
tess_sort_planner_init(void)
{
	previous_create_upper_paths_hook = create_upper_paths_hook;
	create_upper_paths_hook = create_upper_paths;
}

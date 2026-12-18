#include "postgres.h"

#include "nodes/makefuncs.h"
#include "nodes/nodeFuncs.h"
#include "nodes/value.h"
#include "optimizer/clauses.h"
#include "optimizer/optimizer.h"
#include "optimizer/tlist.h"

#include "tessera/plan.h"
#include "tessera/planner.h"
#include "tessera/runtime.h"

#define PATH_DATA_KIND "tessera.path"
#define PLAN_DATA_KIND "tessera.plan"
#define DATA_VERSION 1

/* The registered node of this name; an unloaded node module is an error. */
static const TessNode *
find_node(const char *name)
{
	const TessNode *node = tess_runtime_api()->nodes->find(name);

	if (node == NULL)
		elog(ERROR, "Tessera node \"%s\" is not registered", name);
	return node;
}

static void
check_path_config(const TessPathConfig *config)
{
	if (config == NULL || config->struct_size < TESS_PATH_CONFIG_MIN_SIZE)
		elog(ERROR, "Tessera received an incompatible path configuration");
	if (config->template_path == NULL || config->methods == NULL)
		elog(ERROR, "Tessera path requires a template and methods");
	if (config->node == NULL || config->node->name == NULL ||
		tess_runtime_api()->nodes->find(config->node->name) != config->node)
		elog(ERROR, "Tessera path requires a registered node");
	/* Batch paths are never the inner side of a nested loop. */
	if (config->template_path->param_info != NULL)
		elog(ERROR, "Tessera path cannot be parameterized");
	foreach_ptr(Path, child, config->children)
	{
		if (child == NULL)
			elog(ERROR, "Tessera path received an invalid child");
	}
}

CustomPath *
tess_path_create(const TessPathConfig *config)
{
	TessPlanWriter *writer;
	CustomPath *path;

	check_path_config(config);
	path = makeNode(CustomPath);
	path->path = *config->template_path;
	NodeSetTag(path, T_CustomPath);
	path->path.pathtype = T_CustomScan;
	path->flags = config->flags;
	path->custom_paths = list_copy(config->children);
#if TESS_PG_MAJOR < 17
	/* shortcut: no custom_restrictinfo before PostgreSQL 17; TessFilter's clauses are not ported there. */
	if (config->restrictinfo != NIL)
		elog(ERROR, "Tessera cannot keep a custom path's clauses on this core");
#else
	path->custom_restrictinfo = copyObject(config->restrictinfo);
#endif
	writer = tess_plan_writer_create(PATH_DATA_KIND, DATA_VERSION);
	tess_plan_write_string(writer, "node", config->node->name);
	tess_plan_write_list(writer, "expressions", config->expressions);
	tess_plan_write_node(writer, "node_data", config->node_data);
	path->custom_private = tess_plan_writer_finish(writer);
	path->methods = config->methods;
	return path;
}

bool
tess_path_matches(const Path *path, const CustomPathMethods *methods)
{
	return path != NULL && methods != NULL && IsA(path, CustomPath) &&
		((const CustomPath *) path)->methods == methods;
}

const TessNode *
tess_path_node(const Path *path)
{
	const CustomPath *custom = (const CustomPath *) path;
	const char *kind;
	TessPlanReader *reader;

	if (path == NULL || !IsA(path, CustomPath))
		return NULL;
	kind = tess_plan_data_kind(custom->custom_private);
	if (kind == NULL || strcmp(kind, PATH_DATA_KIND) != 0)
		return NULL;
	reader = tess_plan_reader_create(custom->custom_private, PATH_DATA_KIND,
									 DATA_VERSION);
	return find_node(tess_plan_read_string(reader, "node"));
}

void
tess_path_get_info(const CustomPath *path, TessPathInfo *result)
{
	TessPlanReader *reader;

	if (result == NULL || result->struct_size < TESS_PATH_INFO_MIN_SIZE)
		elog(ERROR, "Tessera received an incompatible path result");
	if (path == NULL || !IsA(path, CustomPath))
		elog(ERROR, "Tessera expected a custom path");
	reader = tess_plan_reader_create(path->custom_private, PATH_DATA_KIND,
									 DATA_VERSION);
	result->node = find_node(tess_plan_read_string(reader, "node"));
	result->expressions = tess_plan_read_list(reader, "expressions");
	result->node_data = tess_plan_read_node(reader, "node_data");
	tess_plan_reader_finish(reader);
}

/*
 * Whether the planner will gate every scan of the path's relation with a
 * Result for a pseudoconstant clause: it stands between a batch parent
 * and its child, which the parent cannot read through.
 */
static bool
gated(PlannerInfo *root, const Path *path)
{
	if (root == NULL || path->parent == NULL || !root->hasPseudoConstantQuals)
		return false;
	foreach_ptr(RestrictInfo, rinfo, path->parent->baserestrictinfo)
	{
		if (rinfo->pseudoconstant)
			return true;
	}
	return false;
}

Path *
tess_batch_scan_path(PlannerInfo *root, Path *path)
{
	const TessNode *scan;
	CustomPath *built;

	if (path == NULL)
		elog(ERROR, "Tessera batch scan requires a path");
	if (path->pathtype != T_SeqScan || path->param_info != NULL ||
		gated(root, path))
		return NULL;
	scan = tess_runtime_api()->nodes->find(TESS_HEAP_SCAN_NODE_NAME);
	if (scan == NULL || !TESS_ABI_HAS_FIELD(scan, TessNode, scan_rows) ||
		scan->scan_rows == NULL)
		return NULL;
	built = scan->scan_rows(root, path);
	if (built == NULL)
		return NULL;
	if (tess_path_node(&built->path) != scan)
		elog(ERROR, "Tessera batch scan node returned a foreign path");
	return &built->path;
}

Path *
tess_batch_input_path(PlannerInfo *root, Path *path)
{
	const TessNode *node;
	const TessNode *pack;
	CustomPath *wrapped;

	if (path == NULL)
		elog(ERROR, "Tessera batch input requires a path");
	/*
	 * A projection the planner put above a batch node that projects itself
	 * is the node's to compute: a copy of the node's path takes the target
	 * and stands in for the projection path, which would otherwise hide it
	 * behind a Result. The path itself may stand under other parents, in
	 * its relation's list: its target stays.
	 */
	if (IsA(path, ProjectionPath) && ((ProjectionPath *) path)->dummypp)
	{
		ProjectionPath *projection = (ProjectionPath *) path;
		Path	   *subpath = projection->subpath;

		if (tess_path_node(subpath) != NULL)
		{
			CustomPath *copy = makeNode(CustomPath);

			*copy = *castNode(CustomPath, subpath);
			copy->path.pathtarget = projection->path.pathtarget;
			path = &copy->path;
		}
		else if (subpath->pathtype == T_SeqScan && subpath->param_info == NULL)
		{
			/* A native scan may compute it too; the core path is left alone. */
			Path	   *copy = makeNode(Path);

			*copy = *subpath;
			copy->pathtarget = projection->path.pathtarget;
			path = copy;
		}
	}
	if ((node = tess_path_node(path)) != NULL)
	{
		if (TESS_ABI_HAS_FIELD(node, TessNode, batch_input) &&
			node->batch_input != NULL &&
			(path = node->batch_input(root, path)) == NULL)
			elog(ERROR, "Tessera batch node returned no batch input");
		return path;
	}
	if (path->param_info != NULL || gated(root, path))
		return NULL;
	/* An Append's children are read in turn as batches when a node kind can. */
	if (IsA(path, AppendPath))
	{
		const TessNode *append = tess_runtime_api()->nodes->find(TESS_APPEND_NODE_NAME);

		if (append != NULL && TESS_ABI_HAS_FIELD(append, TessNode, wrap_append) &&
			append->wrap_append != NULL)
		{
			CustomPath *built = append->wrap_append(root, path);

			if (built != NULL)
			{
				if (tess_path_node(&built->path) != append)
					elog(ERROR, "Tessera append node returned a foreign path");
				return &built->path;
			}
		}
	}
	/* A relation without clauses is read natively when a node kind can. */
	if (path->parent != NULL && path->parent->baserestrictinfo == NIL)
	{
		Path	   *scan = tess_batch_scan_path(root, path);

		if (scan != NULL)
			return scan;
	}
	pack = tess_runtime_api()->nodes->find(TESS_PACK_NODE_NAME);
	if (pack == NULL || !TESS_ABI_HAS_FIELD(pack, TessNode, wrap_rows) ||
		pack->wrap_rows == NULL)
		return NULL;
	wrapped = pack->wrap_rows(root, path);
	if (wrapped == NULL || tess_path_node(&wrapped->path) != pack)
		elog(ERROR, "Tessera pack node returned a foreign path");
	return &wrapped->path;
}

/*
 * A set operation's column: a Var of varno 0; in the Greenplum family of
 * OUTER_VAR, which prepunion.c alone makes before setrefs (for its
 * EXPLAIN).
 */
static bool
setop_column(const Var *var)
{
	return var->varlevelsup == 0 &&
		(var->varno == 0 || (TESS_MPP && var->varno == OUTER_VAR));
}

static Node *
setop_columns_mutator(Node *node, void *context)
{
	const List *targets = (const List *) context;

	if (node == NULL)
		return NULL;
	if (IsA(node, Var) && setop_column((Var *) node))
	{
		Var		   *var = (Var *) node;

		Node	   *target;

		if (var->varattno < 1 || var->varattno > list_length(targets))
			elog(ERROR, "Tessera found no child target for column %d of a set operation",
				 var->varattno);
		target = (Node *) ((TargetEntry *) list_nth(targets, var->varattno - 1))->expr;
		/* setrefs would keep it, not read the child: see tess_path_setop_constant. */
		if (IsA(target, Const) || IsA(target, Param))
			elog(ERROR, "Tessera cannot read column %d of a set operation, a constant of its first branch",
				 var->varattno);
		return (Node *) copyObject(target);
	}
	return expression_tree_mutator(node, setop_columns_mutator, context);
}

static bool
setop_columns_walker(Node *node, void *context)
{
	if (node == NULL)
		return false;
	if (IsA(node, Var))
		return setop_column((Var *) node);
	return expression_tree_walker(node, setop_columns_walker, context);
}

bool
tess_plan_has_setop_columns(Node *node)
{
	return setop_columns_walker(node, NULL);
}

/* The first plan's first child: the one whose targets the plan's show. */
static const Plan *
first_child(const Plan *plan)
{
	if (IsA(plan, Append))
		return ((const Append *) plan)->appendplans != NIL ?
			linitial(((const Append *) plan)->appendplans) : NULL;
	if (IsA(plan, MergeAppend))
		return ((const MergeAppend *) plan)->mergeplans != NIL ?
			linitial(((const MergeAppend *) plan)->mergeplans) : NULL;
	if (IsA(plan, CustomScan))
		return ((const CustomScan *) plan)->custom_plans != NIL ?
			linitial(((const CustomScan *) plan)->custom_plans) : NULL;
	return plan->lefttree;
}

/*
 * Whether the first ncolumns targets of a list (all for -1) hold a Const or
 * a Param, which setrefs keeps.
 */
static bool
constant_targets(List *exprs, int ncolumns)
{
	foreach_ptr(Node, expr, exprs)
	{
		if (foreach_current_index(expr) == ncolumns)
			break;
		if (IsA(expr, Const) || IsA(expr, Param))
			return true;
	}
	return false;
}

static bool
setop_constant(const Path *path, int ncolumns)
{
	if (path == NULL)
		return false;
#if TESS_MPP
	/* A Motion gives its input's targets: the branch's, or the operation's. */
	while (IsA(path, CdbMotionPath))
		path = ((const CdbMotionPath *) path)->subpath;
#endif
	if (path->pathtarget == NULL ||
		!tess_plan_has_setop_columns((Node *) path->pathtarget->exprs))
	{
		/* A branch: its targets are the set operation's columns. */
		if (IsA(path, SubqueryScanPath) &&
			constant_targets(((const SubqueryScanPath *) path)->subpath->pathtarget->exprs,
							 ncolumns))
			return true;
		return path->pathtarget != NULL && constant_targets(path->pathtarget->exprs, ncolumns);
	}
	switch (nodeTag(path))
	{
		case T_AppendPath:
			foreach_ptr(Path, child, ((const AppendPath *) path)->subpaths)
			{
				if (setop_constant(child, ncolumns))
					return true;
			}
			return false;
		case T_MergeAppendPath:
			foreach_ptr(Path, child, ((const MergeAppendPath *) path)->subpaths)
			{
				if (setop_constant(child, ncolumns))
					return true;
			}
			return false;
		case T_SetOpPath:
#if TESS_PG_MAJOR < 18
			/* Before PostgreSQL 18 a set operation reads one appended input. */
			return setop_constant(((const SetOpPath *) path)->subpath, ncolumns);
#else
			return setop_constant(((const SetOpPath *) path)->leftpath, ncolumns) ||
				setop_constant(((const SetOpPath *) path)->rightpath, ncolumns);
#endif
		case T_CustomPath:
			foreach_ptr(Path, child, ((const CustomPath *) path)->custom_paths)
			{
				if (setop_constant(child, ncolumns))
					return true;
			}
			return false;
		case T_AggPath:
			return setop_constant(((const AggPath *) path)->subpath, ncolumns);
		case T_SortPath:
#if TESS_PG_MAJOR >= 13
		case T_IncrementalSortPath:
#endif
			return setop_constant(((const SortPath *) path)->subpath, ncolumns);
		case T_UniquePath:
			return setop_constant(((const UniquePath *) path)->subpath, ncolumns);
		case T_GatherPath:
			return setop_constant(((const GatherPath *) path)->subpath, ncolumns);
		case T_GatherMergePath:
			return setop_constant(((const GatherMergePath *) path)->subpath, ncolumns);
		case T_LimitPath:
			return setop_constant(((const LimitPath *) path)->subpath, ncolumns);
		case T_ProjectionPath:
			return setop_constant(((const ProjectionPath *) path)->subpath, ncolumns);
		default:
			/* A path of the columns whose branches are not known here. */
			return true;
	}
}

bool
tess_path_setop_constant(const Path *path)
{
	return setop_constant(path, -1);
}

bool
tess_path_setop_constant_columns(const Path *path, int ncolumns)
{
	return setop_constant(path, ncolumns);
}

Node *
tess_plan_setop_columns(Node *node, const Plan *child)
{
	if (child == NULL || !tess_plan_has_setop_columns(node))
		return node;
	while (tess_plan_has_setop_columns((Node *) child->targetlist))
	{
		child = first_child(child);
		if (child == NULL)
			elog(ERROR, "Tessera found no plan with targets for a set operation's columns");
	}
	return setop_columns_mutator(node, (void *) child->targetlist);
}

static void
check_layout(const TessLayout *layout)
{
	if (layout == NULL || layout->struct_size < TESS_LAYOUT_MIN_SIZE)
		elog(ERROR, "Tessera received an incompatible layout");
	if (layout->ncolumns < 0 || layout->ntargets < 0)
		elog(ERROR, "Tessera layout has a negative size");
	for (int target = 0; layout->target_columns != NULL &&
		 target < layout->ntargets; target++)
	{
		int			column = layout->target_columns[target];

		if (column < -1 || column >= layout->ncolumns)
			elog(ERROR, "Tessera layout maps target %d to an invalid column %d",
				 target, column);
	}
}

/* Copy into a caller-initialized layout; the map is allocated here. */
static void
copy_layout(const TessLayout *source, TessLayout *result)
{
	check_layout(source);
	result->ncolumns = source->ncolumns;
	result->ntargets = source->ntargets;
	result->target_columns = NULL;
	if (source->target_columns != NULL)
	{
		int		   *columns = palloc_array(int, source->ntargets);

		memcpy(columns, source->target_columns,
			   sizeof(*columns) * source->ntargets);
		result->target_columns = columns;
	}
}

static void
check_plan_config(const TessPlanConfig *config)
{
	if (config == NULL || config->struct_size < TESS_PLAN_CONFIG_MIN_SIZE)
		elog(ERROR, "Tessera received an incompatible plan configuration");
	if (config->methods == NULL)
		elog(ERROR, "Tessera plan requires scan methods");
	if (config->layout_policy < TESS_LAYOUT_DENSE ||
		config->layout_policy > TESS_LAYOUT_PROJECTED)
		elog(ERROR, "Tessera plan received an invalid layout policy");
	if ((config->layout_policy == TESS_LAYOUT_EXPLICIT ||
		 config->layout_policy == TESS_LAYOUT_PROJECTED) &&
		config->explicit_layout == NULL)
		elog(ERROR, "Tessera plan requires an explicit output layout");
}

static void
check_child_plans(const List *child_plans)
{
	foreach_ptr(Plan, plan, child_plans)
	{
		if (plan == NULL)
			elog(ERROR, "Tessera received an invalid child plan");
	}
}

/* A path's children against their plans: one plan a path. */
static void
check_children(const CustomPath *path, const List *child_plans)
{
	if (path == NULL || !IsA(path, CustomPath))
		elog(ERROR, "Tessera expected a custom path");
	if (list_length(path->custom_paths) != list_length(child_plans))
		elog(ERROR, "Tessera path and plan child counts differ");
	check_child_plans(child_plans);
}

/*
 * The node of a child: its path's, when there is a path. The core plans
 * some paths as their child's plan (a Unique that removes nothing, a
 * Motion it skips), so a plan built here can stand where the path said
 * rows; the node above reads it as rows, as the path said.
 */
static const TessNode *
child_node(const CustomPath *path, const List *child_plans, int index)
{
	if (path != NULL)
		return tess_path_node(list_nth(path->custom_paths, index));
	return tess_plan_node(list_nth(child_plans, index));
}

const TessNode *
tess_plan_node(const Plan *plan)
{
	const CustomScan *scan = (const CustomScan *) plan;
	const char *kind;
	TessPlanReader *reader;

	if (plan == NULL || !IsA(plan, CustomScan))
		return NULL;
	kind = tess_plan_data_kind(scan->custom_private);
	if (kind == NULL || strcmp(kind, PLAN_DATA_KIND) != 0)
		return NULL;
	reader = tess_plan_reader_create(scan->custom_private, PLAN_DATA_KIND,
									 DATA_VERSION);
	return find_node(tess_plan_read_string(reader, "node"));
}

static bool
describe_child(const CustomPath *path, const List *child_plans, int index,
			   TessPlanChild *result)
{
	if (result == NULL || result->struct_size < TESS_PLAN_CHILD_MIN_SIZE)
		elog(ERROR, "Tessera received an incompatible plan child result");
	if (index < 0 || index >= list_length(child_plans))
		elog(ERROR, "Tessera plan child index %d is out of range", index);
	result->path = path == NULL ? NULL : list_nth(path->custom_paths, index);
	result->plan = list_nth(child_plans, index);
	if (result->plan == NULL)
		elog(ERROR, "Tessera received an invalid child plan");
	result->node = child_node(path, child_plans, index);
	result->layout = (TessLayout) TESS_STRUCT_INITIALIZER(TessLayout);
	if (result->node == NULL)
		return false;
	tess_plan_get_layout(result->plan, &result->layout);
	return true;
}

bool
tess_plan_build_child(const List *child_plans, int index, TessPlanChild *result)
{
	return describe_child(NULL, child_plans, index, result);
}

bool
tess_plan_child(const CustomPath *path, const List *child_plans, int index,
				TessPlanChild *result)
{
	check_children(path, child_plans);
	return describe_child(path, child_plans, index, result);
}

TargetEntry *
tess_plan_child_entry(const TessPlanChild *child, Expr *expr)
{
	TargetEntry *entry;

	if (child == NULL || child->node == NULL || expr == NULL)
		return NULL;
	entry = tlist_member(expr, child->plan->targetlist);
	if (entry == NULL || tess_layout_column(&child->layout, entry->resno - 1) < 0)
		return NULL;
	return entry;
}

int
tess_plan_child_column(const TessPlanChild *child, Expr *expr)
{
	TargetEntry *entry = tess_plan_child_entry(child, expr);

	return entry == NULL ? -1 : tess_layout_column(&child->layout, entry->resno - 1);
}

static Plan *build_plan(const TessNode *node, uint32 flags, List *targetlist,
						List *child_plans, const TessPlanConfig *config,
						const CustomPath *path);

Plan *
tess_plan_create(CustomPath *path, List *targetlist, List *child_plans,
				 const TessPlanConfig *config)
{
	TessPathInfo path_info = TESS_STRUCT_INITIALIZER(TessPathInfo);

	check_plan_config(config);
	check_children(path, child_plans);
	tess_path_get_info(path, &path_info);
	return build_plan(path_info.node, path->flags, targetlist, child_plans,
					  config, path);
}

Plan *
tess_plan_build(const TessNode *node, uint32 flags, List *targetlist,
				List *child_plans, const TessPlanConfig *config)
{
	check_plan_config(config);
	if (node == NULL || node->name == NULL || find_node(node->name) != node)
		elog(ERROR, "Tessera plan requires a registered node");
	check_child_plans(child_plans);
	return build_plan(node, flags, targetlist, child_plans, config, NULL);
}

/*
 * The plan of node over child_plans. With a path, the children's kinds
 * are its children's, and a set operation's columns are resolved: the
 * core's planner names them by position until setrefs runs. Without one,
 * the expressions are taken as given.
 */
static Plan *
build_plan(const TessNode *node, uint32 flags, List *targetlist,
		   List *child_plans, const TessPlanConfig *config,
		   const CustomPath *path)
{
	TessLayout	layout = TESS_STRUCT_INITIALIZER(TessLayout);
	TessPlanWriter *writer;
	CustomScan *scan;
	List	   *child_names = NIL;
	List	   *target_columns = NIL;
	List	   *scan_targetlist;
	const List *qual = config->qual;
	const List *expressions = config->expressions;
	const List *given_scan_targetlist = config->scan_targetlist;

	/* Over a set operation's rows: its columns are the first child's targets. */
	if (path != NULL && child_plans != NIL)
	{
		const Plan *first = linitial(child_plans);

		targetlist = (List *) tess_plan_setop_columns((Node *) targetlist, first);
		qual = (List *) tess_plan_setop_columns((Node *) unconstify(List *, config->qual), first);
		expressions = (List *) tess_plan_setop_columns((Node *) unconstify(List *, config->expressions), first);
		given_scan_targetlist = (List *) tess_plan_setop_columns((Node *) unconstify(List *, config->scan_targetlist),
																	first);
	}
	for (int child = 0; child < list_length(child_plans); child++)
	{
		const TessNode *kind = child_node(path, child_plans, child);

		child_names = lappend(child_names, kind == NULL ? NULL :
							  makeString(pstrdup(kind->name)));
	}
	switch (config->layout_policy)
	{
		case TESS_LAYOUT_DENSE:
			layout.ncolumns = list_length(targetlist);
			layout.ntargets = layout.ncolumns;
			break;
		case TESS_LAYOUT_EXPLICIT:
		case TESS_LAYOUT_PROJECTED:
			copy_layout(config->explicit_layout, &layout);
			break;
		case TESS_LAYOUT_PRESERVE_CHILD:
			{
				TessPlanChild child = TESS_STRUCT_INITIALIZER(TessPlanChild);

				if (!describe_child(path, child_plans, config->layout_child,
									&child))
					elog(ERROR, "Tessera cannot preserve the layout of a row-producing child");
				layout = child.layout;
				break;
			}
	}
	/* The casts: PostgreSQL 18's copyObject keeps the const of its argument. */
	if (TESS_ABI_HAS_FIELD(config, TessPlanConfig, scan_tuple_is_relation) &&
		config->scan_tuple_is_relation)
	{
		/* The relation's row is the scan tuple: no custom_scan_tlist. */
		if (config->scanrelid == 0 || config->scan_targetlist != NIL ||
			config->layout_policy != TESS_LAYOUT_PROJECTED)
			elog(ERROR, "Tessera plan can use the relation as its scan tuple only when projected over a relation");
		scan_targetlist = NIL;
	}
	else if (given_scan_targetlist != NIL)
		scan_targetlist = (List *) copyObject(given_scan_targetlist);
	else if (config->layout_policy == TESS_LAYOUT_PRESERVE_CHILD)
		scan_targetlist = copyObject(((Plan *)
			list_nth(child_plans, config->layout_child))->targetlist);
	else
		scan_targetlist = copyObject(targetlist);
	/* A projected plan's targets are derived when it is read: the layout
	 * stored is its scan tuple's, one target per scan tuple entry. */
	if (config->layout_policy == TESS_LAYOUT_PROJECTED)
	{
		if (scan_targetlist != NIL &&
			layout.ntargets != list_length(scan_targetlist))
			elog(ERROR, "Tessera scan tuple layout does not match its scan target list");
	}
	else if (layout.ntargets != list_length(targetlist))
		elog(ERROR, "Tessera output layout does not match its target list");
	for (int target = 0; layout.target_columns != NULL &&
		 target < layout.ntargets; target++)
		target_columns = lappend_int(target_columns,
									 layout.target_columns[target]);

	scan = makeNode(CustomScan);
	scan->methods = config->methods;
	scan->flags = flags;
	scan->scan.scanrelid = config->scanrelid;
	scan->scan.plan.targetlist = copyObject(targetlist);
	scan->scan.plan.qual = (List *) copyObject(qual);
	scan->custom_plans = child_plans;
	scan->custom_exprs = (List *) copyObject(expressions);
	scan->custom_scan_tlist = scan_targetlist;
	writer = tess_plan_writer_create(PLAN_DATA_KIND, DATA_VERSION);
	tess_plan_write_string(writer, "node", node->name);
	tess_plan_write_list(writer, "child_names", child_names);
	tess_plan_write_int(writer, "layout_policy", config->layout_policy);
	tess_plan_write_int(writer, "ncolumns", layout.ncolumns);
	tess_plan_write_int(writer, "ntargets", layout.ntargets);
	tess_plan_write_int(writer, "mapped", layout.target_columns != NULL);
	tess_plan_write_int_list(writer, "target_columns", target_columns);
	tess_plan_write_node(writer, "node_data", config->node_data);
	scan->custom_private = tess_plan_writer_finish(writer);
	return &scan->scan.plan;
}

/*
 * The batch column a target of a projected plan reads from the scan
 * tuple, or -1 for a target the node computes. With a scan target list,
 * the target is one of its entries, by position (INDEX_VAR after setrefs)
 * or by equality before; without one, the scan tuple is the relation's
 * row and the target is a column of it.
 */
static int
scan_tuple_column(const CustomScan *scan, const TessLayout *tuple, Node *expr)
{
	int			entry = -1;

	if (scan->custom_scan_tlist != NIL)
	{
		TargetEntry *found;

		if (IsA(expr, Var) && ((Var *) expr)->varno == INDEX_VAR)
			entry = ((Var *) expr)->varattno - 1;
		/*
		 * An expression that reads no column or aggregate, as a constant, a
		 * parameter or a function of them, is computed: an equal entry may
		 * hold another value, as the NULL of an outer join's side.
		 */
		else if ((contain_var_clause(expr) || contain_agg_clause(expr)) &&
				 (found = tlist_member((Expr *) expr, scan->custom_scan_tlist)) != NULL)
			entry = found->resno - 1;
	}
	else if (IsA(expr, Var) && ((Var *) expr)->varno == scan->scan.scanrelid)
		entry = ((Var *) expr)->varattno - 1;
	if (entry < 0 || entry >= tuple->ntargets)
		return -1;
	return tess_layout_column(tuple, entry);
}

/*
 * The final layout of a projected plan from its final target list: the
 * stored layout describes the scan tuple; a target that is a column of it
 * maps there, the others become computed columns after the scan tuple's.
 */
static void
derive_projected_layout(const CustomScan *scan, TessPlanInfo *result)
{
	TessLayout	tuple = result->layout;
	List	   *targets = scan->scan.plan.targetlist;
	int			ntargets = list_length(targets);
	int		   *map = ntargets > 0 ? palloc_array(int, ntargets) : NULL;
	int			ncomputed = 0;
	int			target = 0;

	foreach_ptr(TargetEntry, entry, targets)
	{
		int			column = scan_tuple_column(scan, &tuple, (Node *) entry->expr);

		if (column < 0)
		{
			column = tuple.ncolumns + ncomputed++;
			if (TESS_ABI_HAS_FIELD(result, TessPlanInfo, computed))
				result->computed = lappend(result->computed, entry);
		}
		map[target++] = column;
	}
	if (tuple.target_columns != NULL)
		pfree(unconstify(int *, tuple.target_columns));
	result->layout.ncolumns = tuple.ncolumns + ncomputed;
	result->layout.ntargets = ntargets;
	result->layout.target_columns = map;
}

void
tess_plan_get_info(const CustomScan *scan, TessPlanInfo *result)
{
	TessPlanReader *reader;
	List	   *child_names;
	List	   *target_columns;
	int			layout_policy;
	bool		mapped;
	int			child = 0;

	if (result == NULL || result->struct_size < TESS_PLAN_INFO_MIN_SIZE)
		elog(ERROR, "Tessera received an incompatible plan result");
	if (scan == NULL || !IsA(scan, CustomScan))
		elog(ERROR, "Tessera expected a custom plan");
	reader = tess_plan_reader_create(scan->custom_private, PLAN_DATA_KIND,
									 DATA_VERSION);
	result->node = find_node(tess_plan_read_string(reader, "node"));
	child_names = tess_plan_read_list(reader, "child_names");
	result->nchildren = list_length(child_names);
	if (result->nchildren != list_length(scan->custom_plans))
		elog(ERROR, "Tessera plan child names do not match its children");
	result->child_names = palloc0_array(const char *, result->nchildren);
	foreach_ptr(Node, value, child_names)
	{
		if (value != NULL && !IsA(value, String))
			elog(ERROR, "Tessera plan received an invalid child name");
		result->child_names[child++] = value == NULL ? NULL : strVal(value);
	}
	layout_policy = tess_plan_read_int(reader, "layout_policy");
	if (layout_policy < TESS_LAYOUT_DENSE ||
		layout_policy > TESS_LAYOUT_PROJECTED)
		elog(ERROR, "Tessera plan received an invalid layout policy");
	result->layout = (TessLayout) TESS_STRUCT_INITIALIZER(TessLayout);
	result->layout.ncolumns = tess_plan_read_int(reader, "ncolumns");
	result->layout.ntargets = tess_plan_read_int(reader, "ntargets");
	mapped = tess_plan_read_int(reader, "mapped") != 0;
	target_columns = tess_plan_read_int_list(reader, "target_columns");
	if (mapped)
	{
		int		   *columns;
		int			target = 0;

		if (list_length(target_columns) != result->layout.ntargets)
			elog(ERROR, "Tessera plan received an invalid target map");
		columns = palloc_array(int, result->layout.ntargets);
		foreach_int(column, target_columns)
			columns[target++] = column;
		result->layout.target_columns = columns;
	}
	else if (target_columns != NIL)
		elog(ERROR, "Tessera identity layout carries a target map");
	result->node_data = tess_plan_read_node(reader, "node_data");
	tess_plan_reader_finish(reader);
	if (TESS_ABI_HAS_FIELD(result, TessPlanInfo, computed))
		result->computed = NIL;
	if (layout_policy == TESS_LAYOUT_DENSE)
	{
		/* PostgreSQL may replace a projection after PlanCustomPath. */
		if (result->layout.target_columns != NULL)
			pfree(unconstify(int *, result->layout.target_columns));
		result->layout.ncolumns = list_length(scan->scan.plan.targetlist);
		result->layout.ntargets = result->layout.ncolumns;
		result->layout.target_columns = NULL;
	}
	else if (layout_policy == TESS_LAYOUT_PROJECTED)
		derive_projected_layout(scan, result);
	check_layout(&result->layout);
	if (result->layout.ntargets != list_length(scan->scan.plan.targetlist))
		elog(ERROR, "Tessera plan layout does not match its target list");
}

void
tess_plan_get_layout(const Plan *plan, TessLayout *result)
{
	TessPlanInfo info = TESS_STRUCT_INITIALIZER(TessPlanInfo);

	if (result == NULL || result->struct_size < TESS_LAYOUT_MIN_SIZE)
		elog(ERROR, "Tessera received an incompatible output layout");
	if (plan == NULL || !IsA(plan, CustomScan))
		elog(ERROR, "Tessera expected a custom plan");
	tess_plan_get_info((const CustomScan *) plan, &info);
	result->ncolumns = info.layout.ncolumns;
	result->ntargets = info.layout.ntargets;
	result->target_columns = info.layout.target_columns;
	pfree(info.child_names);
}

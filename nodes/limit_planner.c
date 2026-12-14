#include "postgres.h"

#include "optimizer/pathnode.h"
#include "optimizer/planner.h"

#include "tessera/runtime.h"

#include "limit.h"

/*
 * It reads rows only from its child: on a fork of the Greenplum family the
 * core's targeted dispatch then follows the child (extensible.h). The node
 * builds on installed headers only, so the flag comes straight from the
 * core's, not through TESS_CHILD_ROWS_ONLY.
 */
#ifdef CUSTOMPATH_GP_CHILD_ROWS_ONLY
#define LIMIT_FLAGS CUSTOMPATH_GP_CHILD_ROWS_ONLY
#else
#define LIMIT_FLAGS 0
#endif

static create_upper_paths_hook_type previous_create_upper_paths_hook = NULL;

static Plan *limit_plan(PlannerInfo *root, RelOptInfo *rel,
						CustomPath *best_path, List *tlist, List *clauses,
						List *custom_plans);

static const CustomPathMethods limit_path_methods = {
	.CustomName = "TessLimit",
	.PlanCustomPath = limit_plan,
};

/* The node's kind; tessera.enable turns it off with every other batch node. */
const TessNode tess_limit_node = {
	TESS_ABI_INITIALIZER(TESS_NODE_ABI_VERSION, TessNode),
	.name = TESS_LIMIT_NODE_NAME,
};

const CustomScanMethods tess_limit_scan_methods = {
	.CustomName = "TessLimit",
	.CreateCustomScanState = tess_limit_create_state,
};

/*
 * Whether a batch input is worth a limit above it. A pack pays for itself
 * under a limit only over a scan, whose columns it deforms on request, or
 * over a subquery whose batches it forwards; over any other row-wise node
 * (a sort, an aggregate, a join) it would copy every row the limit reads,
 * and the core limit reads them for free.
 */
static bool
worth_limiting(const Path *child)
{
	const TessNode *pack = tess_runtime_api()->nodes->find(TESS_PACK_NODE_NAME);
	const Path *wrapped;

	if (pack == NULL || tess_path_node(child) != pack)
		return true;
	wrapped = linitial(((const CustomPath *) child)->custom_paths);
	if (wrapped->pathtype == T_SeqScan)
		return true;
	return IsA(wrapped, SubqueryScanPath) &&
		tess_path_node(((const SubqueryScanPath *) wrapped)->subpath) != NULL;
}

/*
 * The node's path in place of the core limit path: the same planner
 * properties above a batch input over the limit's child, carrying the
 * offset and count expressions. NULL when no batch input is possible or
 * worth it.
 */
static CustomPath *
make_limit_path(PlannerInfo *root, LimitPath *limit)
{
	TessPathConfig config = TESS_STRUCT_INITIALIZER(TessPathConfig);
	Path	   *child;

#if TESS_PG_MAJOR < 18
	/*
	 * Over INTERSECT or EXCEPT of PostgreSQL 12, whose rows carry their
	 * side's flag past the set operation's columns: the node would map that
	 * column through the plan below, where TessAgg gives it as NULL. The
	 * core's limit reads its child's columns by position. (Over the core's
	 * SetOp the node's limit is not worth its pack either.)
	 */
	if (root->parse->setOperations != NULL &&
		castNode(SetOperationStmt, root->parse->setOperations)->op != SETOP_UNION)
		return NULL;
#endif
	child = tess_batch_input_path(root, limit->subpath);
	if (child == NULL || !worth_limiting(child))
		return NULL;
	config.template_path = &limit->path;
	config.methods = &limit_path_methods;
	config.node = &tess_limit_node;
	config.children = list_make1(child);
	config.flags = LIMIT_FLAGS;
	config.expressions = list_make2(limit->limitOffset, limit->limitCount);
	return tess_path_create(&config);
}

#if TESS_MPP
/*
 * The node's limit below a projection it cannot stand over, as a
 * volatile column computed above a sort makes, which would keep the
 * bound from the sort: the projection over the node's limit computes the
 * limit's rows alone, as it did. A preliminary limit has no offset, whose
 * rows the projection would compute too; a projection that filters rows
 * stays above. NULL when the node cannot stand in for the limit.
 */
static Path *
limit_below_projection(PlannerInfo *root, LimitPath *limit)
{
	ProjectionPath *projection = (ProjectionPath *) limit->subpath;
	ProjectionPath *copy;
	LimitPath  *below;
	CustomPath *node;

	if (limit->limitOffset != NULL || projection->cdb_restrict_clauses != NIL)
		return NULL;
	below = makeNode(LimitPath);
	*below = *limit;
	below->subpath = projection->subpath;
	below->path.pathtarget = projection->subpath->pathtarget;
	node = make_limit_path(root, below);
	if (node == NULL)
		return NULL;
	copy = makeNode(ProjectionPath);
	*copy = *projection;
	copy->subpath = &node->path;
	copy->path.rows = node->path.rows;
	copy->path.startup_cost = node->path.startup_cost;
	copy->path.total_cost = node->path.total_cost;
	return &copy->path;
}

/*
 * The Greenplum family limits rows on each segment before a Gather Motion, with
 * a preliminary limit of offset + count rows, and again above it: the
 * final relation's path is a chain of Motion and Limit paths over the
 * ordered rows. The chain with its lowest limit, one under a Motion, the
 * node's: its bound reaches a sort below, and the limits above stay the
 * core's. NULL when the chain has no such limit or the node cannot stand
 * in for it.
 */
static Path *
with_preliminary_limit(PlannerInfo *root, Path *path, bool under_motion)
{
	if (IsA(path, CdbMotionPath))
	{
		CdbMotionPath *copy;
		Path	   *below = with_preliminary_limit(root, ((CdbMotionPath *) path)->subpath, true);

		if (below == NULL)
			return NULL;
		copy = makeNode(CdbMotionPath);
		*copy = *(CdbMotionPath *) path;
		copy->subpath = below;
		return &copy->path;
	}
	if (IsA(path, LimitPath))
	{
		LimitPath  *limit = (LimitPath *) path;
		CustomPath *node;

		if (IsA(limit->subpath, CdbMotionPath) || IsA(limit->subpath, LimitPath))
		{
			LimitPath  *copy;
			Path	   *below = with_preliminary_limit(root, limit->subpath, under_motion);

			if (below == NULL)
				return NULL;
			copy = makeNode(LimitPath);
			*copy = *limit;
			copy->subpath = below;
			return &copy->path;
		}
		if (!under_motion)
			return NULL;
		node = make_limit_path(root, limit);
		if (node != NULL)
			return &node->path;
		return IsA(limit->subpath, ProjectionPath) ?
			limit_below_projection(root, limit) : NULL;
	}
	return NULL;
}
#endif

static void
create_upper_paths(PlannerInfo *root, UpperRelationKind stage,
				   RelOptInfo *input_rel, RelOptInfo *output_rel, void *extra)
{
	ListCell   *lc;

	if (previous_create_upper_paths_hook != NULL)
		previous_create_upper_paths_hook(root, stage, input_rel, output_rel,
										 extra);
	if (!tess_enabled() || stage != UPPERREL_FINAL)
		return;
	foreach(lc, output_rel->pathlist)
	{
		LimitPath  *limit;
		CustomPath *path;

#if TESS_MPP
		{
			Path	   *chain = with_preliminary_limit(root, lfirst(lc), false);

			/* In place, as below. */
			if (chain != NULL)
			{
				lfirst(lc) = chain;
				continue;
			}
		}
#endif
		if (!IsA(lfirst(lc), LimitPath))
			continue;
		limit = lfirst(lc);
#if TESS_PG_MAJOR >= 13
		/* WITH TIES stays with the core node; PostgreSQL 13 brought it. */
		if (limit->limitOption != LIMIT_OPTION_COUNT)
			continue;
#endif
		path = make_limit_path(root, limit);
		/*
		 * Replace the path in place rather than through add_path: nothing
		 * is freed, and the limit's child lives on in the input relation.
		 */
		if (path != NULL)
			lfirst(lc) = path;
	}
}

static Plan *
limit_plan(PlannerInfo *root, RelOptInfo *rel, CustomPath *best_path,
		   List *tlist, List *clauses, List *custom_plans)
{
	TessPathInfo info = TESS_STRUCT_INITIALIZER(TessPathInfo);
	TessLimitPlan plan = {0};

	tess_path_get_info(best_path, &info);
	plan.targets = tlist;
	plan.offset = linitial(info.expressions);
	plan.count = lsecond(info.expressions);
	return tess_limit_build(&plan, custom_plans, best_path);
}

Plan *
tess_limit_build(const TessLimitPlan *plan, List *child_plans, CustomPath *path)
{
	TessPlanConfig config = TESS_STRUCT_INITIALIZER(TessPlanConfig);

	/* The limit returns its child's rows: the layout and targets are its. */
	config.methods = &tess_limit_scan_methods;
	config.layout_policy = TESS_LAYOUT_PRESERVE_CHILD;
	config.layout_child = 0;
	config.expressions = list_make2(plan->offset, plan->count);
	return path != NULL ?
		tess_plan_create(path, plan->targets, child_plans, &config) :
		tess_plan_build(&tess_limit_node, LIMIT_FLAGS, plan->targets, child_plans,
						&config);
}

void
tess_limit_planner_init(void)
{
	RegisterCustomScanMethods(&tess_limit_scan_methods);
	previous_create_upper_paths_hook = create_upper_paths_hook;
	create_upper_paths_hook = create_upper_paths;
}

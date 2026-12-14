/* Batch CustomPaths and CustomScans built through the runtime library. */
#ifndef TESSERA_PLANNER_H
#define TESSERA_PLANNER_H

#include "postgres.h"

#include "nodes/extensible.h"
#include "nodes/pathnodes.h"
#include "nodes/plannodes.h"

#include "tessera/abi.h"
#include "tessera/layout.h"
#include "tessera/node.h"

/*
 * A node module owns its planner hooks, path selection and costs; the
 * helpers here only build the CustomPath and CustomScan the same way for
 * every batch node, so that other nodes and the executor helpers can
 * recognize a batch path and read its layout. See docs/runtime.md.
 */

/* Complete description of a CustomPath built from an existing path. */
typedef struct TessPathConfig
{
	Size		struct_size;
	/* Rows, costs, path keys and parallel properties are copied from it. */
	const Path *template_path;
	const CustomPathMethods *methods;
	/* The registered kind of node that owns the path. */
	const TessNode *node;
	/* Child paths; a child of another batch node stays recognizable. */
	List	   *children;
	List	   *restrictinfo;
	/* Carried to PlanCustomPath in copyObject-safe form. */
	const List *expressions;
	const Node *node_data;
	/* CUSTOMPATH_* flags. */
	uint32		flags;
} TessPathConfig;

#define TESS_PATH_CONFIG_MIN_SIZE \
	TESS_ABI_SIZE_INCLUDING_FIELD(TessPathConfig, flags)

/*
 * Build the path. The template must not be parameterized, and the node
 * must be registered under its name; both are errors otherwise.
 */
extern CustomPath *tess_path_create(const TessPathConfig *config);

/* True when the path is a CustomPath with these methods. */
extern bool tess_path_matches(const Path *path,
							  const CustomPathMethods *methods);

/*
 * The registered node that owns a path built here, or NULL for any other
 * path, including a CustomPath of another provider.
 */
extern const TessNode *tess_path_node(const Path *path);

/* What a path built here carries. */
typedef struct TessPathInfo
{
	Size		struct_size;
	const TessNode *node;
	List	   *expressions;
	Node	   *node_data;
} TessPathInfo;

#define TESS_PATH_INFO_MIN_SIZE \
	TESS_ABI_SIZE_INCLUDING_FIELD(TessPathInfo, node_data)

/* Read the path's data; the pointers are borrowed from the path. */
extern void tess_path_get_info(const CustomPath *path, TessPathInfo *result);

/* The registered node kind that turns rows into batches. */
#define TESS_PACK_NODE_NAME "tessera.pack"

/* The registered node kind that reads a heap relation in batches. */
#define TESS_HEAP_SCAN_NODE_NAME "tessera.heap_scan"

/* The registered node kind that reads the children of an Append in turn. */
#define TESS_APPEND_NODE_NAME "tessera.append"

/*
 * A batch path over any path: the path itself when it is one, a batch scan
 * of its relation when the path is a sequential scan of a relation without
 * clauses and a node kind reads batches natively, a node kind's path in
 * place of an Append path over batch paths of its children when one takes
 * it, otherwise the pack node's path over it, so that a batch parent can stand above any core path; the
 * pack node forwards the batches of a subquery scan without clauses whose
 * subquery is planned as a batch path, instead of packing its rows. NULL
 * when the path is parameterized, when a pseudoconstant clause makes the
 * planner gate every scan of the relation with a Result the parent could
 * not read through, or when no pack node is registered; the caller then
 * adds no path.
 */
extern Path *tess_batch_input_path(PlannerInfo *root, Path *path);

/*
 * A batch scan of the relation a sequential scan path reads, evaluating
 * none of the relation's clauses, for a parent that evaluates them itself.
 * NULL when the path is not such a scan, is parameterized, is gated as
 * above, or no node kind takes it.
 */
extern Path *tess_batch_scan_path(PlannerInfo *root, Path *path);

/* How a plan describes the columns of the batches it publishes. */
typedef enum TessLayoutPolicy
{
	/*
	 * One column per entry of the final target list, including a projection
	 * that PostgreSQL installs after PlanCustomPath returns.
	 */
	TESS_LAYOUT_DENSE,
	/* The layout the node supplies. */
	TESS_LAYOUT_EXPLICIT,
	/* Keep one batch child's layout: a pass-through with the same targets. */
	TESS_LAYOUT_PRESERVE_CHILD,
	/*
	 * Derived from the final target list whenever the plan is read, for a
	 * node with CUSTOMPATH_SUPPORT_PROJECTION: the node supplies the layout
	 * of its scan tuple (the batch columns of the scan_targetlist entries,
	 * or of the relation's attributes without one), a target that is one of
	 * those maps to its column, and every other target is a computed column
	 * after the scan tuple's, listed in TessPlanInfo.computed.
	 */
	TESS_LAYOUT_PROJECTED
} TessLayoutPolicy;

/* Complete description of the CustomScan returned by PlanCustomPath. */
typedef struct TessPlanConfig
{
	Size		struct_size;
	const CustomScanMethods *methods;
	TessLayoutPolicy layout_policy;
	/* Copied, for TESS_LAYOUT_EXPLICIT; the scan tuple's, for TESS_LAYOUT_PROJECTED. */
	const TessLayout *explicit_layout;
	/* Exactly what the executor evaluates; nothing is added implicitly. */
	const List *qual;
	const List *expressions;
	const Node *node_data;
	/*
	 * custom_scan_tlist, what the scan tuple contains. NULL takes the
	 * preserved child's target list, or otherwise the plan's own.
	 */
	const List *scan_targetlist;
	Index		scanrelid;
	/* Which child to preserve, for TESS_LAYOUT_PRESERVE_CHILD. */
	int			layout_child;
	/*
	 * PROJECTED over a relation: the relation's row is the scan tuple, with
	 * no custom_scan_tlist, and the scan tuple layout has one target per
	 * attribute.
	 */
	bool		scan_tuple_is_relation;
} TessPlanConfig;

#define TESS_PLAN_CONFIG_MIN_SIZE \
	TESS_ABI_SIZE_INCLUDING_FIELD(TessPlanConfig, layout_child)

/*
 * Build the plan of a path built here, in PlanCustomPath. Costs and relids
 * are copied from the path by PostgreSQL afterwards. It is tess_plan_build
 * with the path's node and flags, except that a child is a batch node when
 * its path is one, and a set operation's columns are resolved.
 */
extern Plan *tess_plan_create(CustomPath *path, List *targetlist,
							  List *child_plans, const TessPlanConfig *config);

/*
 * Build the plan of a node of a registered kind from its children's
 * finished plans, for a planner that has no path for it, such as a
 * rewrite of a plan another planner finished. flags are the CustomScan's
 * (CUSTOMPATH_SUPPORT_*). A child is a batch node when its plan is one
 * built here. The expressions are taken as given. Costs, rows, width,
 * relids and parameters are the caller's to set on the result.
 */
extern Plan *tess_plan_build(const TessNode *node, uint32 flags,
							 List *targetlist, List *child_plans,
							 const TessPlanConfig *config);

/* One child seen while PlanCustomPath builds the plan. */
typedef struct TessPlanChild
{
	Size		struct_size;
	Path	   *path;
	Plan	   *plan;
	/* NULL when the child produces ordinary rows. */
	const TessNode *node;
	/* Valid when node is not NULL; the map is allocated for the caller. */
	TessLayout	layout;
} TessPlanChild;

#define TESS_PLAN_CHILD_MIN_SIZE \
	TESS_ABI_SIZE_INCLUDING_FIELD(TessPlanChild, layout)

/* Describe one child; true when it is a batch node. */
extern bool tess_plan_child(const CustomPath *path, const List *child_plans,
							int index, TessPlanChild *result);

/*
 * The same for tess_plan_build, from the child's plan alone: path is
 * NULL.
 */
extern bool tess_plan_build_child(const List *child_plans, int index,
								  TessPlanChild *result);

/* The registered node of a plan built here; NULL for any other plan. */
extern const TessNode *tess_plan_node(const Plan *plan);

/*
 * The target of a batch child's plan equal to expr, as tlist_member finds
 * it, when it has a batch column; NULL otherwise.
 */
extern TargetEntry *tess_plan_child_entry(const TessPlanChild *child, Expr *expr);

/* The batch column of that target, or -1. */
extern int	tess_plan_child_column(const TessPlanChild *child, Expr *expr);

/* What a plan built here carries, read in BeginCustomScan. */
typedef struct TessPlanInfo
{
	Size		struct_size;
	const TessNode *node;
	int			nchildren;
	/* A NULL entry is a child that produces ordinary rows. */
	const char **child_names;
	/* Derived from the final target list for DENSE and PROJECTED. */
	TessLayout	layout;
	Node	   *node_data;
	/*
	 * PROJECTED: the target entries the node computes, in the order of
	 * their columns after the scan tuple's; borrowed from the plan.
	 */
	List	   *computed;
} TessPlanInfo;

#define TESS_PLAN_INFO_MIN_SIZE \
	TESS_ABI_SIZE_INCLUDING_FIELD(TessPlanInfo, node_data)

/* The names and the layout's map are allocated for the caller. */
extern void tess_plan_get_info(const CustomScan *scan, TessPlanInfo *result);

/*
 * A set operation's output columns are Vars of no relation (varno 0),
 * which a custom scan's target lists cannot carry: setrefs offsets them
 * as a relation's, and EXPLAIN cannot name them. The core's Append shows
 * its first child's targets in their place; a batch node over a set
 * operation's rows does the same: node, or a copy in which such a Var of
 * column N is the expression of target N of the first plan down from
 * child (through the first child of each) whose targets are not the set
 * operation's columns. Nodes above read columns by position, as the
 * core's Sort and Limit above a set operation do. tess_plan_create
 * applies it to every list of the plan; a node that matches expressions
 * to its child's targets before that applies it first.
 */
extern Node *tess_plan_setop_columns(Node *node, const Plan *child);

/*
 * Whether node holds a set operation's output column (a Var of varno 0,
 * in the Greenplum family of OUTER_VAR).
 */
extern bool tess_plan_has_setop_columns(Node *node);

/*
 * Whether a branch of the set operation path reads gives one of its
 * columns as a Const or a Param. The core's references of a custom scan
 * to its child's targets (set_customscan_references) leave a Const or a
 * Param where tess_plan_setop_columns put the first branch's: every row
 * would get that value. A batch path over such a set operation's rows is
 * not built; the core's plan reads its child's columns by position.
 */
extern bool tess_path_setop_constant(const Path *path);

/*
 * As tess_path_setop_constant, of the first ncolumns columns alone: past
 * them a branch of INTERSECT or EXCEPT on PostgreSQL 12 gives its side's
 * flag, a Const by design that no key reads.
 */
extern bool tess_path_setop_constant_columns(const Path *path, int ncolumns);

/* The layout of a plan built here; the map is allocated for the caller. */
extern void tess_plan_get_layout(const Plan *plan, TessLayout *result);

#endif							/* TESSERA_PLANNER_H */

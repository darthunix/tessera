/* The limits of memory of the Tessera nodes, and its release on a squelch. */
#ifndef TESSERA_NODES_MEMORY_LIMIT_H
#define TESSERA_NODES_MEMORY_LIMIT_H

#include "postgres.h"

#include "executor/executor.h"
#include "executor/nodeHash.h"
#include "miscadmin.h"
#include "nodes/execnodes.h"
#include "nodes/extensible.h"
#include "nodes/plannodes.h"
#include "optimizer/cost.h"

#include "tessera/table.h"

/*
 * hash_mem in bytes, at most what one table of the kernels may take
 * (tess_table_memory_limit): the memory a join or a grouping fills before
 * it sends rows to disk, and the one its planner prices.
 */
static inline Size
tess_hash_memory_limit(void)
{
	return tess_table_memory_limit(get_hash_memory_limit());
}

/*
 * The memory of a node while it runs: on a core of the Greenplum family,
 * where its plan asked for a share of the query's memory
 * (CUSTOMPATH_GP_MEMORY_INTENSIVE, a fork's patch), the share the resource
 * manager gave it; elsewhere the setting the node's kind fills, hash_mem
 * for a join or a grouping, work_mem for a sort (elsewhere). At most what
 * one table of the kernels may take.
 */
static inline Size
tess_node_memory_limit(const PlanState *ps, Size elsewhere)
{
#if TESS_MPP && defined(CUSTOMPATH_GP_MEMORY_INTENSIVE)
	if (IsA(ps->plan, CustomScan) &&
		(((const CustomScan *) ps->plan)->flags & CUSTOMPATH_GP_MEMORY_INTENSIVE) != 0)
		return tess_table_memory_limit((Size) PlanStateOperatorMemKB(ps) * 1024);
#endif
	return elsewhere;
}

/*
 * The flags of a node's plan that ask the core, on a core of the family,
 * for a share of the query's memory (a fork's patch); none elsewhere. A node
 * that builds its table from one child and keeps it while it reads the
 * next, as a hash join or a set operation does, needs the memory at the
 * same time as the operators under it (overlaps_children), and the core
 * then gives the table a share beside theirs.
 */
static inline uint32
tess_memory_flags(bool overlaps_children)
{
#if defined(CUSTOMPATH_GP_MEMORY_OVERLAPS_CHILDREN)
	return overlaps_children ? CUSTOMPATH_GP_MEMORY_OVERLAPS_CHILDREN :
		CUSTOMPATH_GP_MEMORY_INTENSIVE;
#elif defined(CUSTOMPATH_GP_MEMORY_INTENSIVE)
	(void) overlaps_children;
	return CUSTOMPATH_GP_MEMORY_INTENSIVE;
#else
	(void) overlaps_children;
	return 0;
#endif
}

/* The same, asked on the path of the node, whose flags its plan takes. */
static inline void
tess_path_ask_memory(CustomPath *path, bool overlaps_children)
{
	path->flags |= tess_memory_flags(overlaps_children);
}

/*
 * The memory the planner prices such a node with, before the resource
 * manager shares the query's memory out: on a core of the family, what
 * the family's planner sizes its own hash join's table with
 * (global_work_mem, planner_work_mem of every segment, against one
 * segment's rows, as cost_hashjoin does); elsewhere hash_mem.
 */
static inline Size
tess_planned_memory_limit(PlannerInfo *root)
{
#if TESS_MPP
	return tess_table_memory_limit((Size) Min(global_work_mem(root), (double) SIZE_MAX / 2));
#else
	(void) root;
	return tess_hash_memory_limit();
#endif
}

#if TESS_MPP
/*
 * On a core of the Greenplum family, a squelch tells a node that its
 * parent reads no more rows from it until a rescan. A node that releases
 * its memory then has a squelch callback, which must squelch each of its
 * children as the core squelches those of a node without one, so that the
 * senders of a Motion below stop waiting for this reader.
 */
static inline void
tess_squelch_children(CustomScanState *css)
{
	ListCell   *lc;

	ExecSquelchNode(outerPlanState(css));
	ExecSquelchNode(innerPlanState(css));
	foreach(lc, css->custom_ps)
		ExecSquelchNode((PlanState *) lfirst(lc));
}
#endif

/* work_mem in bytes, at most what one table may take: a sort's memory. */
static inline Size
tess_work_memory_limit(void)
{
	return tess_table_memory_limit((Size) work_mem * 1024);
}

/*
 * The limit a node fills at a decision, from a state whose memory_limit
 * tess_node_memory_limit set when the node began. On a core of the family
 * that value, the share of the query's memory, fixed for the query.
 * Elsewhere hash_mem or work_mem as in force at the decision, so that a
 * table rebuilt after the setting fell within a query takes the new limit.
 */
#if TESS_MPP
#define TESS_NODE_HASH_LIMIT(state) ((state)->memory_limit)
#define TESS_NODE_WORK_LIMIT(state) ((state)->memory_limit)
#else
#define TESS_NODE_HASH_LIMIT(state) tess_hash_memory_limit()
#define TESS_NODE_WORK_LIMIT(state) tess_work_memory_limit()
#endif

#endif							/* TESSERA_NODES_MEMORY_LIMIT_H */

/* Definitions shared within the Tessera nodes module. */
#ifndef TESSERA_NODES_INTERNAL_H
#define TESSERA_NODES_INTERNAL_H

#include "catalog/pg_type_d.h"
#include "miscadmin.h"
#include "utils/injection_point.h"
#include "utils/sortsupport.h"
#include "utils/typcache.h"

#include "tessera/kernel_ops.h"
#include "tessera/node.h"
#include "tessera/planner.h"
#include "tessera/runtime_loop.h"
#include "tessera/runtime_rows.h"
#include "tessera/sort.h"

#include "abbrev.h"
#include "costs.h"
#include "key_kind.h"
#include "prune.h"
#include "memory_limit.h"
#include "registry.h"

/*
 * Whether a sort key's B-tree family orders as the key's word does: the
 * default family of a type a word holds (integer_ops, datetime_ops,
 * bool_ops), its ordinary order, which the word's keeps.
 */
static inline bool
tess_word_key_order(Oid type, Oid opfamily)
{
	TessTableKeyKind kind;

	return tess_word_key_kind(type, &kind) &&
		opfamily == lookup_type_cache(type, TYPECACHE_BTREE_OPFAMILY)->btree_opf;
}

/*
 * tess_value_copy for a writer of a spill file, which lays its values
 * MAXALIGN apart and writes them whole: the bytes from the value's end to
 * the next boundary are zeroed, so that no byte of the file is one that
 * nothing wrote. to has room for MAXALIGN(size) bytes.
 */
static inline void
tess_value_copy_padded(Datum value, ExpandedObjectHeader *expanded, char *to, Size size)
{
	tess_value_copy(value, expanded, to, size);
	memset(to + size, 0, MAXALIGN(size) - size);
}

/* Clauses (RestrictInfos) in the order the planner evaluates a plan's quals. */
extern List *tess_order_clauses(PlannerInfo *root, List *rinfos);
extern double tess_parallel_divisor(const Path *path);

/*
 * The sizes of a context of a spill's chunks: the small sizes, so that a
 * chunk past a few kB gets a block of its own, of its size, not a share of
 * a block twice as large, and memory is what the chunks take. Its minimum
 * is its first block, as the small sizes make it, not 0: a context of the
 * small sizes themselves may be one the allocator recycles (aset.c), which
 * keeps the largest chunk a block shares from its first life, 8 kB for a
 * plan's, and then rounded the chunks up to powers of two: a partition of
 * 656 kB read back took 1.3 MB.
 */
#define TESS_CHUNK_CONTEXT_SIZES \
	ALLOCSET_SMALL_INITSIZE, ALLOCSET_SMALL_INITSIZE, ALLOCSET_SMALL_MAXSIZE

/*
 * The weights a grouping's and a join's spills give the one rule that
 * sends partitions to disk (docs/spill.md, "Weights"), set in module.c.
 */
extern double tess_agg_spill_start;
extern double tess_agg_spill_target;
extern double tess_agg_spill_spilled_weight;
extern double tess_agg_spill_split_room;
extern double tess_join_spill_start;
extern double tess_join_spill_target;
extern double tess_join_spill_spilled_weight;
extern double tess_join_spill_tail_weight;
extern double tess_join_spill_resident_share;
extern double tess_join_spill_split_room;
extern double tess_join_spill_split_key_share;
extern int	tess_join_shared_spill_evictions;

/*
 * A top-N by count (agg-count-floor), between TessSort and its child
 * TessAgg, nodes of this module (agg.c): the column of the scan tuple of
 * the node's count(*) that its output column `column` is, where a floor
 * may bound it, else -1; and the bound of the sort above, -1 for none,
 * with whether that count is the sort's only key, handed before the sort
 * reads the node.
 */
extern int	tess_agg_floor_column(PlanState *node, int column);
extern void tess_agg_set_floor_bound(PlanState *node, int attno, int64 bound, bool only_key);

#endif							/* TESSERA_NODES_INTERNAL_H */

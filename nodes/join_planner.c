#include "postgres.h"

#include <math.h>

#include "access/htup_details.h"
#include "access/nbtree.h"
#include "access/stratnum.h"
#include "catalog/pg_am_d.h"
#include "catalog/pg_statistic.h"
#include "catalog/pg_type_d.h"
#include "miscadmin.h"
#include "nodes/makefuncs.h"
#include "nodes/nodeFuncs.h"
#include "optimizer/appendinfo.h"
#include "optimizer/clauses.h"
#include "optimizer/cost.h"
#include "optimizer/optimizer.h"
#include "optimizer/paramassign.h"
#include "optimizer/pathnode.h"
#include "optimizer/paths.h"
#include "optimizer/restrictinfo.h"
#include "optimizer/tlist.h"
#include "port/pg_bitutils.h"
#include "partitioning/partprune.h"
#include "utils/datum.h"
#include "utils/fmgroids.h"
#include "utils/lsyscache.h"
#include "utils/selfuncs.h"
#include "utils/typcache.h"

#if TESS_MPP
#include "cdb/cdbvars.h"
#endif

#include "tessera/expr.h"
#include "tessera/kernel_ops.h"
#include "tessera/plan.h"
#include "tessera/runtime.h"

#include "internal.h"

/*
 * The planner of TessHashJoin: through set_join_pathlist_hook it offers
 * the node for a join with an equality of a column of each side, of words
 * or of a type whose equality hashes, the others such keys too or
 * residual clauses over the joined rows, with a cost below the core's
 * hash join of the same inputs, which serves as the template. The
 * children are batch paths over the sides' cheapest paths. See
 * docs/nodes.md.
 */
/* The executor keeps each inner column in a payload word; see hashjoin.c. */
#define JOIN_MAX_INNER_COLUMNS 64

/*
 * The node's flags: a target above the join becomes the node's, computed
 * over the pairs; its table takes a share of the query's memory, as a
 * Hash does, and keeps it while the outer side runs.
 */
#define JOIN_FLAGS (CUSTOMPATH_SUPPORT_PROJECTION | TESS_CHILD_ROWS_ONLY | \
					tess_memory_flags(true))

static set_join_pathlist_hook_type previous_set_join_pathlist_hook = NULL;

static Plan *join_plan(PlannerInfo *root, RelOptInfo *rel,
					   CustomPath *best_path, List *tlist, List *clauses,
					   List *custom_plans);

static const CustomPathMethods join_path_methods = {
	.CustomName = "TessHashJoin",
	.PlanCustomPath = join_plan,
};

/* The join clauses: each one's column on each side and its kind there. */
typedef struct JoinKeys
{
	int			nkeys;
	List	   *rinfos;
	List	   *clauses;
	List	   *outer;
	List	   *inner;
	List	   *outer_kinds;
	List	   *inner_kinds;
	/*
	 * A key a word does not hold (text, numeric, ...): the table keeps the
	 * 64-bit hash of its value by its type's function, 0 for a word key, and
	 * the clause is also a residual one, which decides whether two rows of
	 * one hash match.
	 */
	List	   *hashers;
	List	   *collations;
	/* The other join clauses, which decide with the keys whether rows match. */
	List	   *residual;
	/*
	 * LEFT and ANTI: the clauses pushed down to the join from above, a
	 * filter over the rows it returns, after NULL extension.
	 */
	List	   *filters;
} JoinKeys;

/*
 * An index join's lookup: the join key looked up (its position) and the
 * type of its arrays, the inner side's path (a lookup scan of the index,
 * under TessFilter for the relation's clauses), the index, the inner rows
 * the core expects a key to find, and the share of the index the outer
 * keys reach (lookup_coverage).
 */
typedef struct JoinLookup
{
	int			key;
	Oid			type;
	Path	   *inner;
	IndexOptInfo *index;
	double		key_rows;
	double		coverage;
} JoinLookup;

/*
 * Whether an equality compares its operands' words bit for bit, as the
 * table does: of integers in any combination, since the table keeps int2,
 * int4 and int8 as 8-byte keys and an int8 in the range of a smaller type
 * hashes as that type's; of two dates, of two timestamps, of two
 * timestamps with time zone, of two times, of two booleans. Not of two
 * money values: PostgreSQL's equality of money is no hash join's, so no
 * clause of it reaches the join.
 */
static bool
word_equality(Oid funcid)
{
	switch (funcid)
	{
		case F_INT2EQ:
		case F_INT4EQ:
		case F_INT8EQ:
		case F_INT24EQ:
		case F_INT42EQ:
		case F_INT28EQ:
		case F_INT82EQ:
		case F_INT48EQ:
		case F_INT84EQ:
		case F_DATE_EQ:
		case F_TIMESTAMP_EQ:
		case F_TIMESTAMPTZ_EQ:
		case F_TIME_EQ:
		case F_BOOLEQ:
			return true;
		default:
			return false;
	}
}

/* A column of the query level: the only operand a key may be. */
static bool
plain_var(Node *node)
{
	return IsA(node, Var) && ((Var *) node)->varlevelsup == 0;
}

/*
 * An operand under a binary coercion, which changes no value: a varchar
 * column compared as text is the column.
 */
static Node *
strip_relabel(Node *node)
{
	while (IsA(node, RelabelType))
		node = (Node *) ((RelabelType *) node)->arg;
	return node;
}

/* Whether an expression holds a placeholder, which no batch child computes. */
static bool
has_placeholder(Node *node, void *context)
{
	if (node == NULL)
		return false;
	if (IsA(node, PlaceHolderVar))
		return true;
	return expression_tree_walker(node, has_placeholder, context);
}

/*
 * A key's operand: a column under binary coercions, or an expression of
 * the side's columns that the side's batch child computes as a target of
 * its own (a.k = b.k + 1, a.d = b.ts::date, lower(a.t) = lower(b.t)),
 * without a volatile function, a subplan or a placeholder, and of columns
 * no outer join below nulls. NULL for anything else.
 */
static Node *
key_operand(Node *node)
{
	Node	   *bare = strip_relabel(node);
	List	   *vars;

	if (plain_var(bare))
		return bare;
	if (contain_volatile_functions(node) || contain_subplans(node) ||
		has_placeholder(node, NULL))
		return NULL;
	vars = pull_var_clause(node, 0);
	if (vars == NIL)
		return NULL;
#if TESS_PG_MAJOR >= 16
	foreach_node(Var, var, vars)
	{
		if (!bms_is_empty(var->varnullingrels))
			return NULL;
	}
	return node;
#else

	/*
	 * shortcut: before PostgreSQL 16 a Var does not say which outer joins
	 * null it, so an expression over a column an outer join below may null
	 * (coalesce(r.k, 0) above a LEFT JOIN) cannot be told from one that
	 * none does: every expression key stays the core's join. Prove where
	 * the expression is computed to take those no outer join nulls.
	 */
	return NULL;
#endif
}

/*
 * The 64-bit hash function of a key a word does not hold: the clause is
 * the default equality of the type both operands are compared as, which
 * hashes.
 */
static Oid
key_hasher(const OpExpr *op, Oid left, Oid right)
{
	TypeCacheEntry *type;

	if (left != right)
		return InvalidOid;
	type = lookup_type_cache(left, TYPECACHE_EQ_OPR | TYPECACHE_HASH_EXTENDED_PROC);
	if (type->eq_opr != op->opno || !OidIsValid(type->hash_extended_proc))
		return InvalidOid;
	return type->hash_extended_proc;
}

/*
 * An equality as a key, its operands given in the join's orientation:
 * of words of a column of each side, or of values its type hashes,
 * *hashed then set. The check of both planners, which the key's clause
 * and its columns, its kinds, its hasher and its collation join.
 */
static bool
take_key(Node *clause, OpExpr *op, Node *outer_arg, Node *inner_arg,
		 JoinKeys *keys, bool *hashed)
{
	Oid			hasher = InvalidOid;
	Node	   *outer = key_operand(outer_arg);
	Node	   *inner = key_operand(inner_arg);
	TessTableKeyKind outer_kind;
	TessTableKeyKind inner_kind;

	/* The columns or expressions, the types those the equality compares. */
	if (outer == NULL || inner == NULL)
		return false;
	if (!word_equality(op->opfuncid) &&
		!OidIsValid(hasher = key_hasher(op, exprType(outer_arg), exprType(inner_arg))))
		return false;
	if (OidIsValid(hasher))
		outer_kind = inner_kind = TESS_KEY_KIND_NUMBER;
	else if (!tess_word_key_kind(exprType(outer_arg), &outer_kind) ||
			 !tess_word_key_kind(exprType(inner_arg), &inner_kind))
		return false;
	keys->hashers = lappend_int(keys->hashers, (int) hasher);
	keys->collations = lappend_int(keys->collations, (int) op->inputcollid);
	*hashed = OidIsValid(hasher);
	keys->clauses = lappend(keys->clauses, clause);
	keys->outer = lappend(keys->outer, outer);
	keys->inner = lappend(keys->inner, inner);
	keys->outer_kinds = lappend_int(keys->outer_kinds, outer_kind);
	keys->inner_kinds = lappend_int(keys->inner_kinds, inner_kind);
	keys->nkeys++;
	return true;
}

/*
 * One clause as a key, when take_key takes it. NOT IN over a column that
 * may be NULL (not_in): the family wraps the equality, (a = b) IS NOT
 * FALSE, hashes it as a = b and leaves the NULLs to the rules of its
 * executor, which the node keeps too.
 */
static bool
add_key(RestrictInfo *rinfo, RelOptInfo *outerrel, RelOptInfo *innerrel,
		JoinKeys *keys, bool not_in, bool *hashed)
{
	Node	   *clause = (Node *) rinfo->clause;
	OpExpr	   *op;
	Node	   *outer_arg;
	Node	   *inner_arg;

#if TESS_MPP
	if (not_in && IsA(clause, BooleanTest) &&
		((BooleanTest *) clause)->booltesttype == IS_NOT_FALSE)
		clause = (Node *) ((BooleanTest *) clause)->arg;
#else
	(void) not_in;
#endif
	if (rinfo->pseudoconstant || !rinfo->can_join ||
		!OidIsValid(rinfo->hashjoinoperator) || !IsA(clause, OpExpr))
		return false;
	op = (OpExpr *) clause;
	set_opfuncid(op);
	if (bms_is_subset(rinfo->left_relids, outerrel->relids) &&
		bms_is_subset(rinfo->right_relids, innerrel->relids))
	{
		outer_arg = linitial(op->args);
		inner_arg = lsecond(op->args);
	}
	else if (bms_is_subset(rinfo->left_relids, innerrel->relids) &&
			 bms_is_subset(rinfo->right_relids, outerrel->relids))
	{
		outer_arg = lsecond(op->args);
		inner_arg = linitial(op->args);
	}
	else
		return false;
	if (!take_key(clause, op, outer_arg, inner_arg, keys, hashed))
		return false;
	keys->rinfos = lappend(keys->rinfos, rinfo);
	return true;
}

/*
 * A residual clause the node evaluates over the joined rows: one reading
 * plain columns of the query level and no placeholder; of a path's, no
 * pseudoconstant, which the planner gates the whole join with instead.
 */
static bool
residual_clause(Node *clause)
{
	foreach_ptr(Node, node, pull_var_clause(clause, PVC_INCLUDE_PLACEHOLDERS))
	{
		if (!plain_var(node))
			return false;
	}
	return true;
}

static bool
residual_supported(RestrictInfo *rinfo)
{
	return !rinfo->pseudoconstant && residual_clause((Node *) rinfo->clause);
}

/*
 * The join's clauses: its integer equalities between the sides as keys,
 * as many as the table takes, and the others as residual clauses, in the
 * order the core's hash join evaluates them, which sorts the join's
 * clauses by cost within security levels. An outer join (LEFT, ANTI)
 * splits them as the core does: a clause pushed down from above is no
 * join clause but a filter over the joined rows, and never a key. There
 * must be a key.
 */
static bool
find_keys(PlannerInfo *root, RelOptInfo *joinrel, List *restrictlist,
		  RelOptInfo *outerrel, RelOptInfo *innerrel, JoinType jointype,
		  bool not_in, JoinKeys *keys)
{
	List	   *residual = NIL;
	List	   *filters = NIL;

	memset(keys, 0, sizeof(*keys));
	foreach_node(RestrictInfo, rinfo, restrictlist)
	{
		bool		hashed = false;

		if (IS_OUTER_JOIN(jointype) && RINFO_IS_PUSHED_DOWN(rinfo, joinrel->relids))
		{
			if (!residual_supported(rinfo))
				return false;
			filters = lappend(filters, rinfo);
			continue;
		}
		if (keys->nkeys < TESS_TABLE_MAX_KEYS &&
			add_key(rinfo, outerrel, innerrel, keys, not_in, &hashed))
		{
			/* One hash for two values: the equality decides. */
			if (hashed)
				residual = lappend(residual, rinfo);
			continue;
		}
		if (!residual_supported(rinfo))
			return false;
		residual = lappend(residual, rinfo);
	}
	foreach_node(RestrictInfo, rinfo, tess_order_clauses(root, residual))
		keys->residual = lappend(keys->residual, rinfo->clause);
	foreach_node(RestrictInfo, rinfo, tess_order_clauses(root, filters))
		keys->filters = lappend(keys->filters, rinfo->clause);
	return keys->nkeys > 0;
}

/*
 * Greengage's semi join done as an inner join, whose pairs the core's
 * Unique above dedupes by the id of the row of one side, which a
 * projection under that side computes (create_unique_rowid_path): the
 * node joins as INNER and carries the id as a column of the side. The
 * id is the inner side's, a column of the payload, in the REVERSE form.
 */
static bool
dedup_join(JoinType jointype)
{
#if TESS_MPP
	return jointype == JOIN_DEDUP_SEMI || jointype == JOIN_DEDUP_SEMI_REVERSE;
#else
	(void) jointype;
	return false;
#endif
}

static bool
dedup_inner_id(JoinType jointype)
{
#if TESS_MPP
	return jointype == JOIN_DEDUP_SEMI_REVERSE;
#else
	(void) jointype;
	return false;
#endif
}

#if TESS_MPP
/*
 * Whether each segment that runs the join sees every row of its inner
 * side: the side is sent to every segment, or is on each alike, or both
 * sides are in one process.
 */
static bool
inner_side_whole(const Path *outer, const Path *inner)
{
	return CdbPathLocus_IsReplicated(inner->locus) ||
		CdbPathLocus_IsGeneral(inner->locus) ||
		CdbPathLocus_IsSegmentGeneral(inner->locus) ||
		(CdbPathLocus_IsBottleneck(inner->locus) && CdbPathLocus_IsBottleneck(outer->locus));
}
#endif

/*
 * The family's join for NOT IN: an anti join to which its executor adds
 * rules for NULLs, as the node does (hashjoin.h, not_in). The core's
 * constructor of a hash join gets the type as it is, for its Motions.
 */
static bool
not_in_join(JoinType jointype)
{
#if TESS_MPP
	return jointype == JOIN_LASJ_NOTIN;
#else
	(void) jointype;
	return false;
#endif
}

/*
 * The join's target is plain columns, which the node passes through or
 * keeps in the payload, and the inner ones fit there. The count is the
 * inner columns of the target and the inner key.
 */
static bool
target_supported(RelOptInfo *joinrel, RelOptInfo *innerrel, const JoinKeys *keys,
				 int *ninner)
{
	Bitmapset  *inner_keys = NULL;

	*ninner = 0;
	foreach_ptr(Node, expr, joinrel->reltarget->exprs)
	{
		Var		   *var;

		if (!plain_var(expr))
			return false;
		var = (Var *) expr;
		if (!bms_is_member(var->varno, innerrel->relids))
			continue;
		(*ninner)++;
		foreach_ptr(Node, key, keys->inner)
		{
			if (IsA(key, Var) && var->varno == ((Var *) key)->varno &&
				var->varattno == ((Var *) key)->varattno)
				inner_keys = bms_add_member(inner_keys,
											foreach_current_index(key));
		}
	}
	/* Keys outside the target are columns of the scan tuple too, an expression's own. */
	foreach_ptr(Node, key, keys->inner)
	{
		if (!IsA(key, Var))
			*ninner += list_length(pull_var_clause(key, 0));
		else if (!bms_is_member(foreach_current_index(key), inner_keys))
			(*ninner)++;
	}
	/* So are the clauses' inner columns, counted generously. */
	foreach_node(Var, var, pull_var_clause((Node *) list_make2(keys->residual,
															   keys->filters), 0))
	{
		if (bms_is_member(var->varno, innerrel->relids))
			(*ninner)++;
	}
	return *ninner <= JOIN_MAX_INNER_COLUMNS;
}

/* Whether a node is the column. */
static bool
same_column(const Node *node, const Var *var)
{
	return IsA(node, Var) && ((const Var *) node)->varno == var->varno &&
		((const Var *) node)->varattno == var->varattno &&
		((const Var *) node)->varlevelsup == 0;
}

/* The operator of `outer op inner` for a key clause of the two columns. */
static Oid
outer_operator(const OpExpr *clause, const Var *outer)
{
	return same_column(strip_implicit_coercions(linitial(clause->args)), outer) ?
		clause->opno : get_commutator(clause->opno);
}

/* A column of a partitioned relation as its partition, a relation of the hierarchy, sees it. */
static Var *
partition_column(PlannerInfo *root, RelOptInfo *child, Var *var)
{
	AppendRelInfo *appinfo = root->append_rel_array[child->relid];

	return (Var *) adjust_appendrel_attrs(root, (Node *) var, 1, &appinfo);
}

/*
 * The partitioning of the relation or of a partitioned partition of it
 * whose key's first column is the column, compared by the operator's
 * family, and a hash one by that column alone: the core's pruning then
 * has steps for `column op value`, as it matches a clause to a key. NULL
 * where none is.
 */
/*
 * The partitions the planner's pruning left (PostgreSQL 15 keeps them as
 * live_parts): before, a partition it pruned has no relation, and one
 * proved empty later is a dummy relation, left out too.
 */
#if TESS_PG_MAJOR >= 15
#define live_parts(rel) ((rel)->live_parts)
#else
static Bitmapset *
live_parts(RelOptInfo *rel)
{
	Bitmapset  *result = NULL;

	for (int part = 0; part < rel->nparts; part++)
	{
		if (rel->part_rels[part] != NULL && !IS_DUMMY_REL(rel->part_rels[part]))
			result = bms_add_member(result, part);
	}
	return result;
}
#endif

static PartitionScheme
key_partitioning(PlannerInfo *root, RelOptInfo *rel, Var *column, Oid opno)
{
	PartitionScheme scheme = rel->part_scheme;
	Bitmapset  *parts;
	int			part = -1;

	if (scheme == NULL || scheme->partnatts == 0)
		return NULL;
	if ((scheme->strategy != PARTITION_STRATEGY_HASH || scheme->partnatts == 1) &&
		op_in_opfamily(opno, scheme->partopfamily[0]))
	{
		foreach_ptr(Node, expr, rel->partexprs[0])
		{
			if (same_column(expr, column))
				return scheme;
		}
	}
	parts = live_parts(rel);
	while ((part = bms_next_member(parts, part)) >= 0)
	{
		RelOptInfo *child = rel->part_rels[part];
		PartitionScheme found;

		if (child == NULL || child->part_scheme == NULL)
			continue;
		found = key_partitioning(root, child, partition_column(root, child, column),
								 opno);
		if (found != NULL)
			return found;
	}
	return NULL;
}

/*
 * The key the join prunes its outer side by, at planning and at execution
 * alike: the first key of words whose outer column is a partition key
 * (key_partitioning), or -1; *scheme then that partitioning.
 */
static int
prune_key(PlannerInfo *root, RelOptInfo *rel, List *clauses, List *outer_keys,
		  List *hashers, PartitionScheme *scheme)
{
	for (int key = 0; key < list_length(outer_keys); key++)
	{
		OpExpr	   *clause = list_nth_node(OpExpr, clauses, key);
		Var		   *outer = list_nth(outer_keys, key);

		if (list_nth_int(hashers, key) != 0 || list_length(clause->args) != 2 ||
			!IsA(outer, Var))
			continue;
		*scheme = key_partitioning(root, rel, outer, outer_operator(clause, outer));
		if (*scheme != NULL)
			return key;
	}
	return -1;
}

/* `outer op value` for op of the strategy in the family of the partitioning, or NULL. */
static Expr *
bound_clause(PartitionScheme scheme, int strategy, Var *outer, Const *value)
{
	Oid			opno = get_opfamily_member(scheme->partopfamily[0],
										   scheme->partopcintype[0],
										   value->consttype, strategy);
	Expr	   *clause;

	if (!OidIsValid(opno))
		return NULL;
	clause = make_opclause(opno, BOOLOID, false, (Expr *) copyObject(outer),
						   (Expr *) copyObject(value), InvalidOid, value->constcollid);
	set_opfuncid((OpExpr *) clause);
	return clause;
}

/*
 * The clauses on the outer key the inner key's values keep to, as far as
 * the planner knows them before execution: between the lowest and the
 * highest value of its statistics (the histogram's ends and the common
 * values), and its relation's clauses `key op constant`, carried over to
 * the outer key, which the core does for no inequality. NIL where it knows
 * nothing.
 */
static List *
inner_key_bounds(PlannerInfo *root, PartitionScheme scheme, Var *outer, Var *inner)
{
	Oid			family = scheme->partopfamily[0];
	Oid			less = get_opfamily_member(family, inner->vartype, inner->vartype,
										   BTLessStrategyNumber);
	VariableStatData vardata;
	List	   *bounds = NIL;

	examine_variable(root, (Node *) inner, 0, &vardata);
	if (OidIsValid(less) && HeapTupleIsValid(vardata.statsTuple) && vardata.acl_ok)
	{
		FmgrInfo	compare;
		AttStatsSlot slot;
		bool		found = false;
		Datum		low = 0;
		Datum		high = 0;
		int16		typlen;
		bool		typbyval;

		fmgr_info(get_opcode(less), &compare);
		get_typlenbyval(inner->vartype, &typlen, &typbyval);
		/* The histogram is sorted by the type's <, which the family has. */
		if (get_attstatsslot(&slot, vardata.statsTuple, STATISTIC_KIND_HISTOGRAM, less,
							 ATTSTATSSLOT_VALUES))
		{
			if (slot.nvalues > 0)
			{
				low = datumCopy(slot.values[0], typbyval, typlen);
				high = datumCopy(slot.values[slot.nvalues - 1], typbyval, typlen);
				found = true;
			}
			free_attstatsslot(&slot);
		}
		if (get_attstatsslot(&slot, vardata.statsTuple, STATISTIC_KIND_MCV, InvalidOid,
							 ATTSTATSSLOT_VALUES))
		{
			for (int i = 0; i < slot.nvalues; i++)
			{
				Datum		value = slot.values[i];

				tess_loop_turn("mcv bounds");
				if (!found || DatumGetBool(FunctionCall2Coll(&compare, inner->varcollid,
															 value, low)))
					low = datumCopy(value, typbyval, typlen);
				if (!found || DatumGetBool(FunctionCall2Coll(&compare, inner->varcollid,
															 high, value)))
					high = datumCopy(value, typbyval, typlen);
				found = true;
			}
			free_attstatsslot(&slot);
		}
		if (found)
		{
			Expr	   *lower = bound_clause(scheme, BTGreaterEqualStrategyNumber, outer,
											 makeConst(inner->vartype, inner->vartypmod,
													   inner->varcollid, typlen, low,
													   false, typbyval));
			Expr	   *upper = bound_clause(scheme, BTLessEqualStrategyNumber, outer,
											 makeConst(inner->vartype, inner->vartypmod,
													   inner->varcollid, typlen, high,
													   false, typbyval));

			if (lower != NULL && upper != NULL)
				bounds = list_make2(lower, upper);
		}
	}
	ReleaseVariableStats(vardata);
	foreach_node(RestrictInfo, rinfo, find_base_rel(root, inner->varno)->baserestrictinfo)
	{
		OpExpr	   *op = (OpExpr *) rinfo->clause;
		Node	   *left;
		Node	   *right;
		Const	   *value;
		int			strategy;
		Expr	   *bound;

		if (!IsA(op, OpExpr) || list_length(op->args) != 2)
			continue;
		left = strip_implicit_coercions(linitial(op->args));
		right = strip_implicit_coercions(lsecond(op->args));
		strategy = get_op_opfamily_strategy(op->opno, family);
		if (same_column(left, inner) && IsA(right, Const))
			value = (Const *) right;
		else if (same_column(right, inner) && IsA(left, Const))
		{
			/* `value op key` is `key op' value`, op' the commuted strategy. */
			value = (Const *) left;
			strategy = BTMaxStrategyNumber + 1 - strategy;
		}
		else
			continue;
		if (value->constisnull || strategy < BTLessStrategyNumber ||
			strategy > BTMaxStrategyNumber)
			continue;
		bound = bound_clause(scheme, strategy, outer, value);
		if (bound != NULL)
			bounds = lappend(bounds, bound);
	}
	return bounds;
}

/*
 * The partitions of the relation that clauses on its columns leave, by the
 * core's pruning at planning, at each level: the leaves, and the
 * partitioned partitions with a leaf left.
 */
static Relids
leaves_left(PlannerInfo *root, RelOptInfo *rel, List *clauses)
{
	RelOptInfo	pruned = *rel;
	Relids		leaves = NULL;
	Bitmapset  *parts;
	int			part = -1;

	/* The core's pruning at planning reads the relation's own clauses. */
	pruned.baserestrictinfo = clauses;
	parts = bms_intersect(prune_append_rel_partitions(&pruned), live_parts(rel));
	while ((part = bms_next_member(parts, part)) >= 0)
	{
		RelOptInfo *child = rel->part_rels[part];

		if (child == NULL)
			continue;
		if (child->part_scheme != NULL)
		{
			AppendRelInfo *appinfo = root->append_rel_array[child->relid];
			Relids		below = leaves_left(root, child,
											(List *) adjust_appendrel_attrs(root,
																			(Node *) clauses,
																			1, &appinfo));

			if (below != NULL)
				leaves = bms_add_members(bms_add_members(leaves, below), child->relids);
		}
		else
			leaves = bms_add_members(leaves, child->relids);
	}
	return leaves;
}

/*
 * The partitions of the outer side the join's pruning is expected to
 * leave, as it prunes at execution (write_join_prune): an inner, semi or
 * right join over a partitioned relation, by the prune key and the bounds
 * the planner knows of the inner key's values. NULL where it expects to
 * prune none, or knows nothing.
 */
static Relids
expected_leaves(PlannerInfo *root, RelOptInfo *outerrel, const JoinKeys *keys,
				JoinType jointype)
{
	PartitionScheme scheme = NULL;
	int			key;
	List	   *bounds;
	Relids		leaves;

	if (!enable_partition_pruning || !IS_SIMPLE_REL(outerrel) ||
		outerrel->part_scheme == NULL ||
		(jointype != JOIN_INNER && jointype != JOIN_SEMI && jointype != JOIN_RIGHT &&
		 jointype != JOIN_RIGHT_ANTI))
		return NULL;
	key = prune_key(root, outerrel, keys->clauses, keys->outer, keys->hashers, &scheme);
	if (key < 0)
		return NULL;
	/*
	 * A hash partitioning has no order, so no range of the inner keys
	 * prunes it. An inner clause setting the key equal to a constant the
	 * core carries over to the outer key itself, and prunes by while
	 * planning.
	 */
	if (scheme->strategy == PARTITION_STRATEGY_HASH)
		return NULL;
	/* The bounds of the inner side's column; an expression has none known. */
	if (!IsA(list_nth(keys->inner, key), Var))
		return NULL;
	bounds = inner_key_bounds(root, scheme, list_nth_node(Var, keys->outer, key),
							  list_nth_node(Var, keys->inner, key));
	if (bounds == NIL)
		return NULL;
	leaves = leaves_left(root, outerrel, bounds);
	/* Every partition pruned: a set no relation is in, NULL being no estimate. */
	return leaves != NULL ? leaves : bms_make_singleton(0);
}

/*
 * The core's Append path of the outer side over the partitions expected
 * to be left, with its cost and rows by the core's costing, for the
 * template's cost only: the join's child keeps every partition, which it
 * prunes at execution. The path itself where it is no Append.
 */
static Path *
pruned_append(PlannerInfo *root, Path *path, Relids leaves)
{
	AppendPath *append = (AppendPath *) path;
	AppendPath *pruned;

	if (leaves == NULL || !IsA(path, AppendPath))
		return path;
	pruned = makeNode(AppendPath);
	*pruned = *append;
	pruned->subpaths = NIL;
	pruned->first_partial_path = 0;
	foreach_ptr(Path, subpath, append->subpaths)
	{
		if (!bms_is_subset(subpath->parent->relids, leaves))
			continue;
		pruned->subpaths = lappend(pruned->subpaths, subpath);
		if (foreach_current_index(subpath) < append->first_partial_path)
			pruned->first_partial_path++;
	}
#if PG_VERSION_NUM >= 190000
	cost_append(pruned, root);
#else
	cost_append(pruned);
#endif
	pruned->path.rows = clamp_row_est(pruned->path.rows);
	return &pruned->path;
}

/*
 * The outer side's parallel Append that divides every partition among
 * the participants, over the partitions' cheapest partial paths, as the
 * core builds it before its add_partial_path may keep instead the Append
 * that gives some partitions whole to one participant each: our partial
 * scan's cost carries a worker's start (scan_planner.c), which the core's
 * Append adds up once a partition. The path itself where it divides
 * every partition already; NULL where a partition has no partial path.
 */
#if TESS_PARALLEL_QUERY
static Path *
divided_append(PlannerInfo *root, RelOptInfo *rel, AppendPath *append)
{
#if PG_VERSION_NUM >= 190000
	AppendPathInput input = {0};
#else
	/* PostgreSQL 18's create_append_path takes the lists one by one. */
	struct
	{
		List	   *partial_subpaths;
	}			input = {0};
#endif

	if (append->first_partial_path == 0)
		return &append->path;
	foreach_ptr(Path, subpath, append->subpaths)
	{
		RelOptInfo *child = subpath->parent;

		if (foreach_current_index(subpath) >= append->first_partial_path)
			input.partial_subpaths = lappend(input.partial_subpaths, subpath);
		else if (child->part_scheme == NULL && child->partial_pathlist != NIL)
			input.partial_subpaths = lappend(input.partial_subpaths,
											 linitial(child->partial_pathlist));
		else
			return NULL;
	}
#if PG_VERSION_NUM >= 190000
	input.child_append_relid_sets = append->child_append_relid_sets;
	return (Path *) create_append_path(root, rel, input, NIL, NULL,
									   append->path.parallel_workers, true, -1);
#else
	return (Path *) create_append_path(root, rel, NIL, input.partial_subpaths, NIL,
									   NULL, append->path.parallel_workers, true, -1);
#endif
}
#endif

/*
 * A batch child with the join's key expressions among its targets, which
 * it computes as it projects (a copy, the child left as it is); the child
 * itself where every key is a column or a target already; NULL where it
 * does not project.
 */
static Path *
with_key_targets(PlannerInfo *root, Path *child, List *keys)
{
	List	   *missing = NIL;
	CustomPath *copy;
	PathTarget *target;

	foreach_ptr(Node, key, keys)
	{
		if (!IsA(key, Var) && !list_member(child->pathtarget->exprs, key))
			missing = lappend(missing, key);
	}
	if (missing == NIL)
		return child;
	if (!IsA(child, CustomPath) ||
		(((CustomPath *) child)->flags & CUSTOMPATH_SUPPORT_PROJECTION) == 0)
		return NULL;
	copy = makeNode(CustomPath);
	memcpy(copy, child, sizeof(CustomPath));
	target = copy_pathtarget(child->pathtarget);
	foreach_ptr(Node, key, missing)
		add_new_column_to_pathtarget(target, (Expr *) key);
	set_pathtarget_cost_width(root, target);
	copy->path.pathtarget = target;
	copy->path.total_cost += (target->cost.per_tuple - child->pathtarget->cost.per_tuple) *
		child->rows;
	return &copy->path;
}

/* The rows of a batch, as the sources fill them. */
#define JOIN_COST_BATCH_ROWS 64

/*
 * The pairs of an inner join of the two sides by these clauses, of these
 * many combinations of their rows, as the core counts them for its right
 * anti join (approx_tuple_count, which it does not export).
 */
#if TESS_PG_MAJOR >= 16 || TESS_MPP
static double
inner_pairs(PlannerInfo *root, Relids outer, Relids inner, List *clauses, double tuples)
{
	SpecialJoinInfo sjinfo;
	Selectivity selectivity = 1.0;

#if TESS_PG_MAJOR >= 16
	init_dummy_sjinfo(&sjinfo, outer, inner);
#else
	/* What init_dummy_sjinfo makes, before PostgreSQL 16 had it. */
	memset(&sjinfo, 0, sizeof(sjinfo));
	sjinfo.type = T_SpecialJoinInfo;
	sjinfo.min_lefthand = sjinfo.syn_lefthand = outer;
	sjinfo.min_righthand = sjinfo.syn_righthand = inner;
	sjinfo.jointype = JOIN_INNER;
#endif
	foreach_node(RestrictInfo, rinfo, clauses)
		selectivity *= tess_clause_selectivity(root, (Node *) rinfo, 0, JOIN_INNER, &sjinfo);
	return clamp_row_est(tuples * selectivity);
}
#endif

/*
 * The inner columns the records keep, the target's and the residual
 * clauses', by value and by reference; and the keys a word does not hold,
 * hashed by their type's function.
 */
static void
kept_columns(RelOptInfo *joinrel, RelOptInfo *innerrel, const JoinKeys *keys,
			 int *ints, int *texts, int *hashed)
{
	List	   *kept = NIL;
	List	   *vars;

	*ints = *texts = *hashed = 0;
	foreach_int(hasher, keys->hashers)
		*hashed += hasher != 0;
	vars = list_copy(joinrel->reltarget->exprs);
	vars = list_concat(vars, pull_var_clause((Node *) keys->residual, 0));
	foreach_ptr(Node, node, vars)
	{
		Var		   *var = (Var *) node;
		int16		len;
		bool		byval;

		if (!IsA(node, Var) || !bms_is_member(var->varno, innerrel->relids) ||
			list_member(kept, var))
			continue;
		kept = lappend(kept, var);
		get_typlenbyval(var->vartype, &len, &byval);
		if (byval)
			(*ints)++;
		else
			(*texts)++;
	}
}

/*
 * The path's cost: the children's as they are, and the node's own time in
 * the units of the scan model (docs/nodes.md, Parameters), from the rows
 * the planner expects of each side and of the join. A row built, a row
 * probed, a pair, and a batch published (an outer batch with a pair goes
 * out as a round, which the parent pays for however few rows it selects);
 * an inner column kept, gathered for a pair, a text value copied into the
 * table and gathered; a hashed key hashed on a row of either side; a pair
 * of a compact batch where the inner side has several records a key (the
 * inner keys' distinct values, from the statistics); the residual clauses
 * over the records matched, at the filter's price of a batch clause; a
 * Bloom filter's test a probe row in place of the probe of each row it
 * rejects, where the node is expected to build one (fewer probe rows with
 * a pair than tessera.join_bloom_ratio, a table of JOIN_BLOOM_MIN_ROWS
 * rows at least); and a price a row of either side once the table
 * outgrows hash_mem, every participant's with a shared table. A partial
 * path's rows are one participant's, and its cost that participant's
 * time. The outer child's cost is scaled by outer_scale, below 1 where
 * the join prunes its partitions.
 *
 * The time goes into the cost at tessera.join_cost_unit units a unit: the
 * core's hash join, which the planner weighs this path against, is costed
 * by the core's nominal constants, at 4.9 µs of its time a unit of its
 * cost over the same joins, where a unit of the scan model is 0.27 µs (the
 * core's rate is 1 to 7.5 µs by the join's shape: it underprices its
 * build the most). One rate keeps the node's joins ordered by their time
 * among themselves, and the node's join below the core's wherever it is
 * at least 1.5 times as fast, which the slowest shape measured is by 2.7.
 * Calibrated by bench/pg/joincost.
 */
static void
join_cost(PlannerInfo *root, RelOptInfo *joinrel, RelOptInfo *innerrel, JoinType jointype,
		  bool inner_unique, const JoinKeys *keys, const Path *outer, const Path *inner,
		  double outer_scale, bool shared, Path *path)
{
	double		probe_rows = outer->rows;
	double		build_rows = inner->rows;
	double		participants = shared ? tess_parallel_divisor(inner) : 1.0;
	double		table_rows = build_rows * participants;
	double		rows = path->rows;
	double		per_key = 1.0;
	double		matched;
	double		pairs;
	double		tail = 0;
	double		gathered;
	double		share;
	double		out_share;
	double		batches;
	bool		compact;
	bool		bloom;
	bool		spills;
	int			hashed;
	int			ints;
	int			texts;
	Cost		build;
	Cost		probe;

	kept_columns(joinrel, innerrel, keys, &ints, &texts, &hashed);
	if (dedup_inner_id(jointype))
		ints++;
	/* Records a key: a compact batch of the pairs when there are several. */
	if (!inner_unique && keys->inner != NIL)
	{
		double		distinct = tess_estimate_num_groups(root, keys->inner, table_rows);

		if (distinct > 0)
			per_key = Max(1.0, table_rows / distinct);
	}
	compact = per_key > 1.05;
	switch (jointype)
	{
		case JOIN_SEMI:
			matched = rows;
			pairs = rows;
			break;
		case JOIN_ANTI:
			/* The rows returned found no record; the others a pair each. */
			matched = Max(probe_rows - rows, 0);
			pairs = matched;
			break;
		case JOIN_LEFT:
		case JOIN_FULL:
			matched = Min(rows, probe_rows);
			pairs = rows;
			break;
#if TESS_MPP
		case JOIN_DEDUP_SEMI:
		case JOIN_DEDUP_SEMI_REVERSE:
			/* An inner join's pairs, before the Unique above dedupes them. */
			pairs = inner_pairs(root, outer->parent->relids, innerrel->relids,
								keys->rinfos, probe_rows * table_rows);
			rows = pairs;
			matched = compact ? pairs / per_key : pairs;
			break;
#endif
#if TESS_PG_MAJOR >= 16
		case JOIN_RIGHT_ANTI:
			/*
			 * The pairs, an inner join's, only mark their records and are
			 * not copied into compact batches; the rows returned are the
			 * records left unmarked.
			 */
			pairs = inner_pairs(root, outer->parent->relids, innerrel->relids,
								keys->rinfos, probe_rows * table_rows);
			matched = pairs / per_key;
			compact = false;
			break;
#endif
		default:
			matched = compact ? rows / per_key : rows;
			pairs = rows;
			break;
	}
	matched = Min(matched, probe_rows);
	share = probe_rows > 0 ? matched / probe_rows : 0;
	if (jointype == JOIN_ANTI)
		out_share = probe_rows > 0 ? Min(rows / probe_rows, 1.0) : 0;
	else if (jointype == JOIN_LEFT || jointype == JOIN_FULL)
		out_share = 1.0;
	else if (jointype == JOIN_RIGHT_ANTI)
		out_share = 0;
	else
		out_share = share;
	batches = compact ? pairs / JOIN_COST_BATCH_ROWS :
		probe_rows / JOIN_COST_BATCH_ROWS * (1.0 - pow(1.0 - out_share, JOIN_COST_BATCH_ROWS));
	/*
	 * RIGHT ANTI returns its tail alone, the whole of it by the last
	 * participant to leave a shared table, in batches of its own.
	 */
	if (jointype == JOIN_RIGHT_ANTI)
	{
		tail = rows * participants;
		batches += tail / JOIN_COST_BATCH_ROWS;
	}
	bloom = join_bloom_wanted(tess_join_bloom_ratio, table_rows, share, 1.0);
	/*
	 * A record, its payload 8 bytes for the NULL bits of the columns kept
	 * and 8 a column, and 8 of the index.
	 */
	spills = table_rows *
		(double) (tess_table_record_bytes(keys->nkeys,
										  sizeof(uint64) * (1 + ints + texts)) + 8) >
		Min((double) tess_planned_memory_limit(root) * participants,
			(double) TESS_TABLE_MEMORY_MAX);

	/*
	 * RIGHT ANTI gathers the columns of the records it returns, and of
	 * its pairs those of the join clauses, which every pair is checked by.
	 */
	gathered = jointype != JOIN_RIGHT_ANTI ? pairs :
		tail + (keys->residual != NIL ? pairs : 0);
	build = build_rows * (tess_join_build_cost + texts * tess_join_text_value_cost +
						  hashed * tess_join_hashed_key_cost);
	probe = probe_rows * (hashed * tess_join_hashed_key_cost +
						  (bloom ? tess_join_bloom_test_cost : tess_join_probe_cost)) +
		(bloom ? matched * tess_join_probe_cost : 0) +
		pairs * (tess_join_pair_cost + (compact ? tess_join_compact_pair_cost : 0)) +
		gathered * (ints * tess_join_gather_cost + texts * tess_join_text_value_cost) +
		batches * tess_join_batch_cost +
		(jointype == JOIN_RIGHT_ANTI ? pairs : matched) *
		list_length(keys->residual) * tess_filter_clause_cost;
	if (spills)
	{
		build += build_rows * tess_join_spill_row_cost;
		probe += probe_rows * tess_join_spill_row_cost;
	}
	build /= tess_join_cost_unit;
	probe /= tess_join_cost_unit;
	path->startup_cost = outer->startup_cost * outer_scale + inner->total_cost + build;
	path->total_cost = outer->total_cost * outer_scale + inner->total_cost + build + probe;
	/* RIGHT ANTI returns nothing before the probe is over: all but its tail is startup. */
	if (jointype == JOIN_RIGHT_ANTI)
		path->startup_cost = path->total_cost -
			(tail * (ints * tess_join_gather_cost + texts * tess_join_text_value_cost) +
			 tail / JOIN_COST_BATCH_ROWS * tess_join_batch_cost) / tess_join_cost_unit;
}

/*
 * The inner rows of the key the statistics count most often: the first of
 * the most common values, or the rest over the distinct values; -1
 * without statistics, where no lookup is offered.
 */
static double
lookup_key_rows(PlannerInfo *root, RelOptInfo *rel, Var *var)
{
	VariableStatData vardata;
	AttStatsSlot sslot;
	double		share;
	double		ndistinct;
	bool		isdefault;

	examine_variable(root, (Node *) var, 0, &vardata);
	if (!HeapTupleIsValid(vardata.statsTuple))
	{
		ReleaseVariableStats(vardata);
		return -1;
	}
	ndistinct = get_variable_numdistinct(&vardata, &isdefault);
	share = (1.0 - ((Form_pg_statistic) GETSTRUCT(vardata.statsTuple))->stanullfrac) /
		Max(ndistinct, 1.0);
	if (get_attstatsslot(&sslot, vardata.statsTuple, STATISTIC_KIND_MCV, InvalidOid,
						 ATTSTATSSLOT_NUMBERS))
	{
		if (sslot.nnumbers > 0)
			share = Max(share, sslot.numbers[0]);
		free_attstatsslot(&sslot);
	}
	ReleaseVariableStats(vardata);
	return Max(share * rel->tuples, 1.0);
}

/*
 * The inner rows the core expects a key to find, as its estimate of an
 * equality with a value it does not know (var_eq_non_const): the rows
 * not NULL over the distinct values, at most the most common value's.
 */
static double
lookup_expected_rows(PlannerInfo *root, RelOptInfo *rel, Var *var)
{
	VariableStatData vardata;
	AttStatsSlot sslot;
	double		share;
	double		ndistinct;
	bool		isdefault;

	examine_variable(root, (Node *) var, 0, &vardata);
	ndistinct = get_variable_numdistinct(&vardata, &isdefault);
	share = 1.0 / Max(ndistinct, 1.0);
	if (HeapTupleIsValid(vardata.statsTuple))
	{
		share *= 1.0 - ((Form_pg_statistic) GETSTRUCT(vardata.statsTuple))->stanullfrac;
		if (get_attstatsslot(&sslot, vardata.statsTuple, STATISTIC_KIND_MCV, InvalidOid,
							 ATTSTATSSLOT_NUMBERS))
		{
			if (sslot.nnumbers > 0)
				share = Min(share, sslot.numbers[0]);
			free_attstatsslot(&sslot);
		}
	}
	ReleaseVariableStats(vardata);
	return clamp_row_est(share * rel->tuples);
}

/*
 * The correlation of a column of a table with its order, 0 where unknown or
 * where the key is not a column; and the share of its rows that are NULL,
 * 0 where unknown.
 */
static double
lookup_key_stats(PlannerInfo *root, Node *key, double *nullfrac)
{
	VariableStatData vardata;
	AttStatsSlot sslot;
	double		correlation = 0;

	*nullfrac = 0;
	examine_variable(root, key, 0, &vardata);
	if (HeapTupleIsValid(vardata.statsTuple))
	{
		*nullfrac = ((Form_pg_statistic) GETSTRUCT(vardata.statsTuple))->stanullfrac;
		if (IsA(key, Var) &&
			get_attstatsslot(&sslot, vardata.statsTuple, STATISTIC_KIND_CORRELATION,
							 InvalidOid, ATTSTATSSLOT_NUMBERS))
		{
			if (sslot.nnumbers > 0)
				correlation = sslot.numbers[0];
			free_attstatsslot(&sslot);
		}
	}
	ReleaseVariableStats(vardata);
	return correlation;
}

/*
 * The share of an index the outer keys reach: the core's selectivity, on
 * the inner column, of the range between the first and the last bound of
 * the outer key column's histogram, under the index's operator family; 1
 * where the outer key is not a column, has no histogram in the family's
 * order and the clause's collation, or its rows are not all the user's to
 * read (the bounds would reach the inner side's estimators), or where the
 * family has no such comparisons.
 */
static double
lookup_coverage(PlannerInfo *root, RelOptInfo *innerrel, Var *var, Node *outer_key,
				Oid family, Oid lefttype, Oid righttype, Oid collation)
{
	VariableStatData vardata;
	AttStatsSlot sslot;
	double		coverage = 1.0;
	Oid			ge = get_opfamily_member(family, lefttype, righttype, BTGreaterEqualStrategyNumber);
	Oid			le = get_opfamily_member(family, lefttype, righttype, BTLessEqualStrategyNumber);

	if (!IsA(outer_key, Var) || !OidIsValid(ge) || !OidIsValid(le))
		return 1.0;
	examine_variable(root, outer_key, 0, &vardata);
	/* The bounds go to the inner side's estimators: rows the user may read. */
	if (HeapTupleIsValid(vardata.statsTuple) && vardata.acl_ok &&
		get_attstatsslot(&sslot, vardata.statsTuple, STATISTIC_KIND_HISTOGRAM, InvalidOid,
						 ATTSTATSSLOT_VALUES))
	{
		/* The histogram in the order and the collation of the index's family. */
		if (sslot.nvalues >= 2 && sslot.valuetype == righttype &&
			get_op_opfamily_strategy(sslot.staop, family) == BTLessStrategyNumber &&
			(!OidIsValid(collation) || sslot.stacoll == collation))
		{
			int16		typlen;
			bool		typbyval;
			Const	   *low;
			Const	   *high;
			List	   *range;

			get_typlenbyval(righttype, &typlen, &typbyval);
			low = makeConst(righttype, -1, collation, typlen,
							datumCopy(sslot.values[0], typbyval, typlen), false, typbyval);
			high = makeConst(righttype, -1, collation, typlen,
							 datumCopy(sslot.values[sslot.nvalues - 1], typbyval, typlen),
							 false, typbyval);
			range = list_make2(make_opclause(ge, BOOLOID, false, (Expr *) var, (Expr *) low,
											 InvalidOid, collation),
							   make_opclause(le, BOOLOID, false, (Expr *) var, (Expr *) high,
											 InvalidOid, collation));
			foreach_node(OpExpr, op, range)
				set_opfuncid(op);
			coverage = clauselist_selectivity(root, range, innerrel->relid, JOIN_INNER, NULL);
		}
		free_attstatsslot(&sslot);
	}
	ReleaseVariableStats(vardata);
	return Min(Max(coverage, 0.0), 1.0);
}

/*
 * The lookup of an index join: one of the join's equalities whose inner
 * side is a column of the table that is the first column of a btree index
 * of it, not partial, not hypothetical, whose operator family serves the
 * equality with the index column on its left under the index's collation
 * (as the core matches a clause to an index column), with both of the
 * comparisons an array key of the outer type needs, a deterministic
 * collation and a clause the table may promote into an index scan; and
 * whose most frequent key's rows for a batch fit a quarter of hash_mem,
 * of a table that fits effective_cache_size. False where none does.
 * shortcut: none on a core of the Greenplum family, whose Motions may move
 * the outer rows away from the inner table's; offer one there when the
 * inner side's locus is checked to be the join's.
 */
static bool
find_lookup(PlannerInfo *root, RelOptInfo *innerrel, const JoinKeys *keys, int ninner,
			JoinLookup *lookup)
{
	int			key = -1;

	/*
	 * Not on a fork of the Greenplum family: the lookup does not check the
	 * inner table's locus, and it reads the table itself, while the join
	 * says it reads rows only from its children (TESS_CHILD_ROWS_ONLY).
	 */
	if (TESS_MPP)
		return false;
	/* Pages that may come from the disk: the prices are measured in memory. */
	if (!enable_indexscan || innerrel->reloptkind != RELOPT_BASEREL ||
		innerrel->pages > (BlockNumber) effective_cache_size)
		return false;
	foreach_node(RestrictInfo, rinfo, keys->rinfos)
	{
		OpExpr	   *clause = (OpExpr *) rinfo->clause;
		Var		   *var = (Var *) list_nth(keys->inner, ++key);
		Oid			opno;
		Oid			lefttype;
		Oid			righttype;
		double		key_rows;
		double		rows;
		double		bytes;

		if (!IsA(clause, OpExpr) || list_length(clause->args) != 2 || !IsA(var, Var) ||
			var->varno != innerrel->relid || var->varlevelsup != 0 || var->varattno <= 0 ||
			(OidIsValid(clause->inputcollid) &&
			 !get_collation_isdeterministic(clause->inputcollid)) ||
			!restriction_is_securely_promotable(rinfo, innerrel))
			continue;
		opno = bms_is_subset(rinfo->left_relids, innerrel->relids) ?
			clause->opno : get_commutator(clause->opno);
		if (!OidIsValid(opno))
			continue;
		op_input_types(opno, &lefttype, &righttype);
		if (!OidIsValid(get_array_type(righttype)))
			continue;
		key_rows = lookup_key_rows(root, innerrel, var);
		if (key_rows < 0)
			continue;
		/*
		 * A batch's table: the records and the values copied, each in a
		 * first chunk of 64 kB at least, and the index, 4 bytes a bucket,
		 * at least 1024 buckets and 2 a record, a power of two.
		 */
		rows = Min(JOIN_LOOKUP_ROWS * key_rows, (double) PG_INT32_MAX);
		bytes = 2 * 65536.0 +
			rows * (tess_table_record_bytes(keys->nkeys, sizeof(uint64) * (1 + ninner)) +
					innerrel->reltarget->width) +
			4.0 * pg_nextpower2_64(Max((uint64) (2 * rows), 1024));
		if (bytes > (double) tess_hash_memory_limit() / 4)
			continue;
		foreach_node(IndexOptInfo, index, innerrel->indexlist)
		{
			Oid			family = index->opfamily[0];

			if (index->relam != BTREE_AM_OID || !index->amsearcharray ||
				index->indpred != NIL || index->hypothetical ||
				index->indexkeys[0] != var->varattno || lefttype != index->opcintype[0] ||
				!op_in_opfamily(opno, family) ||
				get_op_opfamily_strategy(opno, family) != BTEqualStrategyNumber ||
				(OidIsValid(index->indexcollations[0]) &&
				 index->indexcollations[0] != clause->inputcollid))
				continue;
			if (righttype != lefttype &&
				(!OidIsValid(get_opfamily_proc(family, lefttype, righttype, BTORDER_PROC)) ||
				 !OidIsValid(get_opfamily_proc(family, righttype, righttype, BTORDER_PROC))))
				continue;
			lookup->inner = tess_scan_lookup_path(root, innerrel,
												  tess_heap_lookup_data(index->indexoid,
																		get_opcode(opno),
																		righttype,
																		clause->inputcollid),
												  key_rows);
			if (lookup->inner == NULL)
				return false;
			lookup->key = key;
			lookup->type = righttype;
			lookup->index = index;
			/* The core's estimate of the join clause: both sides' distinct keys. */
			lookup->key_rows = Min(lookup_expected_rows(root, innerrel, var),
								   clamp_row_est(tess_clause_selectivity(root, (Node *) rinfo, 0,
																		 JOIN_INNER, NULL) *
												 innerrel->tuples));
			lookup->coverage = lookup_coverage(root, innerrel, var, list_nth(keys->outer, key),
											   family, lefttype, righttype,
											   clause->inputcollid);
			return true;
		}
	}
	return false;
}

/*
 * Whether the node's join path returns no more batches than its outer
 * side, or full ones: where an outer row finds one record at most (a
 * unique inner side, SEMI, ANTI), or the join copies its pairs into
 * compact batches. An index join, and a LEFT join with join clauses,
 * return each round of pairs as a batch of its own, as sparse as it is.
 */
static bool
join_path_packs(const Path *path)
{
	TessPathInfo info = TESS_STRUCT_INITIALIZER(TessPathInfo);
	List	   *data;
	List	   *flags;
	JoinType	jointype;

	tess_path_get_info((const CustomPath *) path, &info);
	data = (List *) info.node_data;
	flags = list_nth(data, 2);
	jointype = (JoinType) list_nth_int(flags, 2);
	if (list_nth_int(flags, 0) != 0 || jointype == JOIN_SEMI || jointype == JOIN_ANTI ||
		not_in_join(jointype))
		return true;
	return list_length(data) == 5 &&
		!(jointype == JOIN_LEFT && list_nth(info.expressions, 3) != NIL);
}

/*
 * The shape of an index join's outer side: its batches with a row; the
 * relation of the scan that drives it (0 where none is found), that
 * scan's rows and the rows of it a batch spans.
 */
/*
 * An outer side's batches with a row, and, for the gathering of its input
 * (runtime_input.h): those at least half full, which go as they are; the
 * rows of the others; the runs of sparse batches that a batch going as it
 * is starts, whose first batch goes as it is too, and those runs' first
 * rows; and the runs of two sparse batches or more, whose others' rows
 * are copied.
 */
typedef struct LookupShape
{
	double		batches;
	Index		relid;
	double		tuples;
	double		span;
	double		passing;
	double		sparse_rows;
	double		firsts;
	double		first_rows;
	double		longer;
} LookupShape;

/* A shape of full batches, or of a batch a row, which gathering copies. */
static void
shape_full(LookupShape *shape, double batches)
{
	shape->batches = batches;
	shape->passing = batches;
	shape->sparse_rows = shape->firsts = shape->first_rows = shape->longer = 0;
}

static void
shape_row_each(LookupShape *shape, double rows)
{
	shape->batches = rows;
	shape->passing = shape->firsts = shape->first_rows = shape->longer = 0;
	shape->sparse_rows = rows;
}

/* The rows a gathering input copies over a shape. */
static double
shape_copied(const LookupShape *shape)
{
	return Max(shape->sparse_rows - shape->first_rows, 0.0);
}

/*
 * The share of a relation's rows in the run its clauses select in the
 * table's order: for each range or equality of a column with a value, the
 * share it keeps, moved toward the whole table by 1 - c² for the column's
 * correlation c; the least of them, 1 without one.
 */
static double
lookup_run(PlannerInfo *root, RelOptInfo *rel)
{
	double		run = 1.0;

	foreach_node(RestrictInfo, rinfo, rel->baserestrictinfo)
	{
		OpExpr	   *clause = (OpExpr *) rinfo->clause;
		Node	   *column;
		RegProcedure estimator;
		double		correlation;
		double		nullfrac;
		Selectivity share;

		if (!IsA(clause, OpExpr) || list_length(clause->args) != 2 || rinfo->pseudoconstant)
			continue;
		column = bms_is_empty(rinfo->right_relids) ? linitial(clause->args) :
			bms_is_empty(rinfo->left_relids) ? lsecond(clause->args) : NULL;
		estimator = get_oprrest(clause->opno);
		if (column == NULL || !IsA(column, Var) || contain_volatile_functions((Node *) clause) ||
			(estimator != F_EQSEL && estimator != F_SCALARLTSEL &&
			 estimator != F_SCALARLESEL && estimator != F_SCALARGTSEL &&
			 estimator != F_SCALARGESEL))
			continue;
		correlation = lookup_key_stats(root, column, &nullfrac);
		share = tess_clause_selectivity(root, (Node *) rinfo, 0, JOIN_INNER, NULL);
		run = Min(run, share * correlation * correlation + 1.0 - correlation * correlation);
	}
	return run;
}

/* A batch of n rows, each kept with chance p: its rows' binomial law. */
typedef struct BatchLaw
{
	double		dense;			/* the chance of half the capacity or more */
	double		sparse;			/* of fewer, but a row */
	double		sparse_rows;	/* the rows of a sparse batch, times its chance */
} BatchLaw;

static BatchLaw
batch_law(int n, double p)
{
	BatchLaw	law = {0, 0, 0};

	for (int k = 1; k <= n; k++)
	{
		double		pmf;

		/* In logarithms: (1 - p)^n alone underflows for p near 1. */
		if (p <= 0.0)
			pmf = 0.0;
		else if (p >= 1.0)
			pmf = k == n ? 1.0 : 0.0;
		else
			pmf = exp(lgamma(n + 1.0) - lgamma(k + 1.0) - lgamma(n - k + 1.0) +
					  k * log(p) + (n - k) * log1p(-p));
		if (k * 2 >= JOIN_LOOKUP_ROWS)
			law.dense += pmf;
		else
		{
			law.sparse += pmf;
			law.sparse_rows += k * pmf;
		}
	}
	return law;
}

/*
 * The gathering's counts of a scan's pages of per_page rows, each row kept
 * with chance p: a page gives batches of 64 rows and a short last one,
 * each with its binomial law. A sparse batch goes as it is right after a
 * dense one, the chance that the last batch with a row before it was
 * dense, its predecessor's, the last batch of the page before for the
 * first; such a batch starts a run of copied batches when the batch after
 * it is sparse. pages is the pages over the run.
 */
static void
shape_binomial(LookupShape *shape, double pages, double per_page, double p)
{
	int			npos = Max((int) ceil(per_page / JOIN_LOOKUP_ROWS), 1);
	BatchLaw   *laws = palloc_array(BatchLaw, npos);
	double	   *firsts = palloc_array(double, npos);

	shape->passing = shape->sparse_rows = 0;
	shape->firsts = shape->first_rows = shape->longer = 0;
	for (int pos = 0; pos < npos; pos++)
	{
		int			n = pos < npos - 1 ? JOIN_LOOKUP_ROWS :
			Max((int) round(per_page - JOIN_LOOKUP_ROWS * (npos - 1)), 1);

		laws[pos] = batch_law(n, Min(p, 1.0));
	}
	for (int pos = 0; pos < npos; pos++)
	{
		const BatchLaw *law = &laws[pos];
		const BatchLaw *before = &laws[pos > 0 ? pos - 1 : npos - 1];
		double		after_dense = before->dense + before->sparse > 0 ?
			before->dense / (before->dense + before->sparse) : 0;

		firsts[pos] = law->sparse * after_dense;
		shape->passing += pages * law->dense;
		shape->sparse_rows += pages * law->sparse_rows;
		shape->firsts += pages * firsts[pos];
		shape->first_rows += law->sparse > 0 ?
			pages * firsts[pos] * law->sparse_rows / law->sparse : 0;
	}
	for (int pos = 0; pos < npos; pos++)
	{
		const BatchLaw *law = &laws[pos];
		double		sparse_next = law->dense + law->sparse > 0 ?
			law->sparse / (law->dense + law->sparse) : 0;

		shape->longer += pages * firsts[pos > 0 ? pos - 1 : npos - 1] * sparse_next;
	}
	pfree(laws);
	pfree(firsts);
}

/*
 * The batches of an index join's outer side with a row: those of the
 * node's full scan of the table that drives it, through the filters and
 * the joins above it that keep its batches, the outer rows spread over the
 * run of that scan its clauses select; the sum of its partitions' under
 * an append; full batches from a pack, an index or bitmap scan, an
 * aggregate, a sort or any other node; a batch a row above a join whose
 * rounds may each be a batch, or where no scan is found. The counts of a partial path are one
 * participant's, the run and the span the whole table's.
 */
static void
lookup_shape(PlannerInfo *root, const Path *outer, double share, LookupShape *shape)
{
	const Path *driver = outer;
	const Path *scan;
	double		divisor = outer->parallel_workers > 0 ? tess_parallel_divisor(outer) : 1.0;
	double		rows = Max(outer->rows * divisor * share, 1.0);
	double		per_page;
	double		batch_rows;
	double		run;
	double		batches;

	shape->relid = 0;
	shape->tuples = 0;
	shape->span = 0;
	while (IsA(driver, CustomPath) && !IS_SIMPLE_REL(driver->parent) &&
		   ((const CustomPath *) driver)->custom_paths != NIL)
	{
		if (tess_path_node(driver) != &tess_hash_join_node)
		{
			shape_full(shape, Max(outer->rows * share / JOIN_LOOKUP_ROWS, 1.0));
			return;
		}
		if (!join_path_packs(driver))
		{
			shape_row_each(shape, Max(outer->rows * share, 1.0));
			return;
		}
		driver = list_nth(((const CustomPath *) driver)->custom_paths, JOIN_OUTER_CHILD);
	}
	scan = driver;
	if (!IS_SIMPLE_REL(driver->parent) || driver->parent->tuples <= 0)
	{
		shape_row_each(shape, Max(outer->rows * share, 1.0));
		return;
	}
	/*
	 * A partitioned table's append: the batches of its partitions, summed.
	 * An append hands its parts on with no end between them, so a part's
	 * last run of sparse batches goes on into the next part's.
	 */
	if (tess_path_node(driver) == &tess_append_node)
	{
		double		sum = 0;
		/* The share of the parts' rows the joins above the append keep. */
		double		kept = driver->rows > 0 ?
			Min(outer->rows * share / driver->rows, 1.0) : 1.0;

		shape->passing = shape->sparse_rows = 0;
		shape->firsts = shape->first_rows = shape->longer = 0;
		foreach_ptr(Path, child, ((const CustomPath *) driver)->custom_paths)
		{
			LookupShape part;

			lookup_shape(root, child, kept, &part);
			sum += part.batches;
			shape->passing += part.passing;
			shape->sparse_rows += part.sparse_rows;
			shape->firsts += part.firsts;
			shape->first_rows += part.first_rows;
			shape->longer += part.longer;
		}
		shape->batches = Max(Min(sum, outer->rows * share), 1.0);
		return;
	}
	/*
	 * The node's full scan of the table, under its filter, gives batches of
	 * a page; a pack, an index or bitmap scan, or another node full ones.
	 */
	if (tess_path_node(driver) == &tess_filter_node &&
		((const CustomPath *) driver)->custom_paths != NIL)
		scan = linitial(((const CustomPath *) driver)->custom_paths);
	if (tess_path_node(scan) != &tess_heap_scan_node ||
		((const CustomPath *) scan)->custom_paths != NIL)
	{
		shape_full(shape, Max(outer->rows * share / JOIN_LOOKUP_ROWS, 1.0));
		return;
	}
	/*
	 * A scan's batch holds 64 rows at most and none across a page, and a
	 * page no more rows than the heap's limit, whatever the statistics say.
	 */
	per_page = driver->parent->pages > 0 ?
		Max(driver->parent->tuples / driver->parent->pages, 1.0) : JOIN_LOOKUP_ROWS;
	per_page = Min(per_page, (double) MaxHeapTuplesPerPage);
	batch_rows = Min(per_page / ceil(per_page / JOIN_LOOKUP_ROWS), JOIN_LOOKUP_ROWS);
	run = Max(driver->parent->tuples * lookup_run(root, driver->parent), 1.0);
	batches = run / batch_rows * (1.0 - pow(1.0 - Min(rows / run, 1.0), batch_rows));
	batches = Max(Min(Max(batches, rows / batch_rows), rows), 1.0);
	shape->batches = Max(batches / divisor, 1.0);
	shape->relid = driver->parent->relid;
	shape->tuples = driver->parent->tuples;
	shape->span = run / batches;
	shape_binomial(shape, run / per_page / divisor, per_page, Min(rows / run, 1.0));
}

/*
 * The batches a gathering input gives over an outer side of that shape:
 * the first; those that go as they are, and the first batch of each run
 * of sparse batches they start; then each run's copied rows over the
 * capacity and about half a batch for its last, short one, at least one
 * batch, the run the child's end closes too. Never more than the
 * child's. Simulated batch by batch over pages of 30 to 290 rows cut
 * into batches of 64 and a short last one, by the input's rules, it comes
 * within 3 % of their count where it is 100 batches or more.
 */
static double
gathered_batches(const LookupShape *shape)
{
	double		runs = shape->longer + 1.0;
	double		gathered = 1.0 + shape->passing + shape->firsts +
		Max(runs, shape_copied(shape) / JOIN_LOOKUP_ROWS + runs / 2.0);

	return Max(Min(gathered, shape->batches), 1.0);
}

/*
 * Whether an outer path's batches hold stored values (TessBatch's
 * values_stored), so that its input gathers them: no computed column on
 * the way, a node that builds its batches, or one that hands on its
 * child's, whose own then decide. A core path comes under a pack that
 * builds them.
 */
static bool
path_values_stored(const Path *path)
{
	const TessNode *node = tess_path_node(path);
	List	   *children;

	if (node == NULL || node == &tess_agg_node || node == &tess_sort_node)
		return true;
	foreach_ptr(Node, expr, path->pathtarget->exprs)
	{
		if (!IsA(expr, Var))
			return false;
	}
	children = ((const CustomPath *) path)->custom_paths;
	if (node == &tess_append_node)
	{
		foreach_ptr(Path, child, children)
		{
			if (!path_values_stored(child))
				return false;
		}
		return true;
	}
	if (node == &tess_hash_join_node)
		return path_values_stored(list_nth(children, JOIN_OUTER_CHILD));
	return children == NIL || path_values_stored(linitial(children));
}

/*
 * The share of the nested loop's time an index lookup must stay within to
 * be offered: on the samples of bench/pg/lookupcost the lookups that ran
 * faster came within 0.73 of the nested loop by the planner's counts, the
 * slower ones at 1.06 or more, and a lookup taken wrongly costs where one
 * left out leaves the core's plan.
 */
#define JOIN_LOOKUP_MARGIN 0.8

/*
 * The btree's descents for the keys of batches of a shape, each spanning
 * span rows of the driving scan's table: a batch's keys at random over
 * the leaves the outer keys reach, one a leaf page they fall on; where
 * the outer key is a column of that table, in its order by c, a batch
 * reaches at most span × L / T of its L pages, c² of that, 1 - c² of the
 * first.
 */
static double
lookup_descents(const LookupShape *shape, double batches, double span, double keys_count,
				double leaves, double correlation, Node *outer_key)
{
	double		keys_batch = keys_count / batches;
	double		per_batch = Min(keys_batch, leaves * (1.0 - pow(1.0 - 1.0 / leaves, keys_batch)));

	if (shape->relid != 0 && IsA(outer_key, Var) && ((Var *) outer_key)->varno == shape->relid &&
		shape->tuples > 0)
	{
		double		spanned = 1.0 + span * leaves / shape->tuples;
		double		c2 = correlation * correlation;

		per_batch = c2 * Min(keys_batch, spanned) + (1.0 - c2) * per_batch;
	}
	return Min(Max(batches * per_batch, batches), keys_count);
}

/*
 * The rows read until the first of n that passes, each passing with the
 * chance p alone, an outer row with no match reading all n: (1 - (1 -
 * p)^n) / p, and n where p is 0; written so that a small p keeps its
 * digits.
 */
static double
first_match_rows(double n, double p)
{
	if (p <= 0)
		return n;
	if (p >= 1)
		return Min(n, 1.0);
	return -expm1(n * log1p(-p)) / p;
}

/*
 * An index join's cost: its time by the model of docs/costs.md (the index
 * join), the inner side's work as a scan's, the tables' at the hash
 * join's rate, as the node's hash join prices its child and its own work;
 * false where that time is not within JOIN_LOOKUP_MARGIN of the time of
 * the core's nested loop over the same keys by the same model, which
 * then keeps the join. The
 * lookup's time: its batches with a key, the keys that descend the btree,
 * the other keys, the rows fetched as the node's index scan prices them,
 * and the hash join's work over the batches' tables, of the rows the
 * relation's clauses keep. The nested loop's: its keys, the same descents
 * (the nearness of the keys in the index, which spares its descents too),
 * and its rows. Each checks the relation's clauses over the rows it reads
 * and the join's over the candidate pairs, at the filter's prices. A semi
 * or anti join stops at a row's first match: the nested loop reads a
 * key's rows until then, and the probe's candidate pairs are counted as
 * the loop's: as many where the rows pass alone of their order, fewer
 * where the probe checks the join's other keys first. Nothing goes out
 * before the first batch's table.
 *
 * The lookup counts the batches its input gives, gathered where the outer
 * side has stored values, and their copies; the descents of each count
 * come from lookup_descents. *estimate is the counts and the two times,
 * for EXPLAIN.
 */
static bool
lookup_cost(PlannerInfo *root, RelOptInfo *joinrel, JoinType jointype,
			const SemiAntiJoinFactors *semifactors, const JoinLookup *lookup,
			const JoinKeys *keys, const Path *outer, Path *path, char **estimate)
{
	RelOptInfo *innerrel = lookup->inner->parent;
	Node	   *outer_key = list_nth(keys->outer, lookup->key);
	LookupShape shape;
	double		nullfrac;
	double		correlation = lookup_key_stats(root, outer_key, &nullfrac);
	double		outer_rows = Max(outer->rows, 1.0);
	double		keys_count = Max(outer_rows * (1.0 - nullfrac), 1.0);
	double		leaves = Max(lookup->index->pages * lookup->coverage, 1.0);
	double		key_rows = Max(lookup->key_rows, 1.0);
	double		share = innerrel->tuples > 0 ? Min(innerrel->rows / innerrel->tuples, 1.0) : 1.0;
	bool		stops = jointype == JOIN_SEMI || jointype == JOIN_ANTI;
	double		gathered;
	double		span;
	double		copied;
	double		descents;
	double		loop_descents;
	double		fetched;
	double		kept;
	double		loop_rows;
	double		checks;
	double		rounds;
	int			ints;
	int			texts;
	int			hashed;
	Cost		filter;
	Cost		loop_filter;
	Cost		residual;
	Cost		inner;
	Cost		table;
	Cost		nested_loop;
	Cost		cost;

	lookup_shape(root, outer, 1.0, &shape);
	/*
	 * The input gathers sparse outer batches with stored values: the lookup
	 * takes the keys of a gathered batch, which spans the child batches it
	 * took, together. The nested loop's keys come one by one, gathered or
	 * not, so its descents stay those of the child's batches.
	 */
	if (path_values_stored(outer))
	{
		gathered = gathered_batches(&shape);
		span = shape.span * shape.batches / gathered;
		copied = shape_copied(&shape);
	}
	else
	{
		gathered = shape.batches;
		span = shape.span;
		copied = 0;
	}
	/* A batch of NULL keys only looks nothing up. */
	gathered = Max(Min(gathered, keys_count), 1.0);
	descents = lookup_descents(&shape, gathered, span, keys_count, leaves,
							   correlation, outer_key);
	loop_descents = lookup_descents(&shape, Max(Min(shape.batches, keys_count), 1.0),
									shape.span, keys_count, leaves, correlation, outer_key);
	/* The lookup reads every row of a key; its table takes those kept. */
	fetched = keys_count * lookup->key_rows;
	kept = fetched * share;
	loop_rows = fetched;
	checks = kept;
	if (stops)
	{
		/*
		 * A row's chance to pass the relation's clauses and the join's: the
		 * pairs an outer row finds by the core's factors (the join's clauses
		 * at an inner join's selectivity over the inner rows that pass their
		 * own) over its key's rows, within the relation's share.
		 */
		double		chance = Min(semifactors->outer_match_frac * semifactors->match_count /
								 key_rows, share);

		loop_rows = keys_count * first_match_rows(key_rows, chance);
		checks = loop_rows * share;
	}
	filter = tess_scan_index_rows_time(root, innerrel, fetched) - fetched * tess_index_tuple_cost;
	loop_filter = tess_scan_index_rows_time(root, innerrel, loop_rows) -
		loop_rows * tess_index_tuple_cost;
	residual = checks * list_length(keys->residual) * tess_filter_clause_cost;
	kept_columns(joinrel, innerrel, keys, &ints, &texts, &hashed);
	/*
	 * A batch goes out in a round for each record a key at most; a semi or
	 * anti batch goes out once, its rounds stepping on to a key's next
	 * record only while the join's clauses reject a row: a hashed key's
	 * recheck, among them, rejects only another key of the same hash.
	 */
	if (stops)
		rounds = gathered * (list_length(keys->residual) > hashed ?
							 Max(key_rows * share, 1.0) : 1.0);
	else
		rounds = Min(gathered * Max(lookup->key_rows, 1.0), Max(path->rows, gathered));
	/* The inner side's work, a scan's: its cost is its time, as a child's. */
	inner = gathered * tess_join_lookup_batch_cost +
		descents * tess_join_lookup_descent_cost +
		(keys_count - descents) * tess_join_lookup_key_cost +
		fetched * tess_index_tuple_cost + filter;
	/* The tables' work, the hash join's: at the hash join's rate. */
	table = kept * (tess_join_build_cost + texts * tess_join_text_value_cost +
					hashed * tess_join_hashed_key_cost) +
		outer_rows * (tess_join_probe_cost + hashed * tess_join_hashed_key_cost) +
		path->rows * (tess_join_pair_cost + ints * tess_join_gather_cost +
					  texts * tess_join_text_value_cost) +
		rounds * tess_join_batch_cost + residual +
		copied * list_length(outer->pathtarget->exprs) * tess_join_lookup_copy_cost;
	nested_loop = keys_count * tess_join_loop_key_cost +
		loop_descents * tess_join_loop_descent_cost + loop_rows * tess_join_loop_row_cost +
		loop_filter + residual;
	*estimate = psprintf("batches=%.0f keys=%.0f descents=%.0f rows=%.0f time=%.0f loop=%.0f "
						 "copied=%.0f loop_descents=%.0f loop_rows=%.0f checks=%.0f",
						 gathered, keys_count, descents, fetched, inner + table, nested_loop,
						 copied, loop_descents, loop_rows, checks);
	if (inner + table > JOIN_LOOKUP_MARGIN * nested_loop)
		return false;
	cost = inner + table / tess_join_cost_unit;
	path->startup_cost = outer->startup_cost + cost / gathered;
	path->total_cost = outer->total_cost + cost;
	return true;
}

/*
 * The path: the core's hash join of the same inputs as the template, for
 * its rows and properties, over batch paths of them, at the cost of
 * join_cost. Where the join prunes its outer TessAppend, the template
 * reads only the partitions expected to be left (leaves, expected_leaves),
 * and the outer child's cost is scaled down by as much.
 */
#if TESS_MPP
/*
 * Whether clause reads a partition key of rel: a column of the key, or of
 * an expression the key is, which a clause on the expression reads.
 */
static bool
reads_partition_key(RelOptInfo *rel, Node *clause)
{
	/* An equivalence member may be an aggregate the rows are sorted by. */
	foreach_node(Var, var, pull_var_clause(clause, PVC_RECURSE_AGGREGATES |
										   PVC_RECURSE_WINDOWFUNCS |
										   PVC_RECURSE_PLACEHOLDERS))
	{
		for (int key = 0; key < rel->part_scheme->partnatts; key++)
		{
			foreach_ptr(Node, expr, rel->partexprs[key])
			{
				foreach_node(Var, column, pull_var_clause(expr, 0))
				{
					if (same_column((Node *) column, var))
						return true;
				}
			}
		}
	}
	return false;
}

/* Whether a clause of the join reads a partition key of rel. */
static bool
join_reads_partition_key(RelOptInfo *rel, List *restrictlist)
{
	if (rel == NULL || rel->part_scheme == NULL || rel->partexprs == NULL)
		return false;
	foreach_node(RestrictInfo, rinfo, restrictlist)
	{
		if (reads_partition_key(rel, (Node *) rinfo->clause))
			return true;
	}
	return false;
}

/*
 * Whether a selector of the family could prune the partitions of an
 * Append of rel: the partitioned tables of the Append are rel's own, one
 * level of them, and a clause of the join reads its partition key. Below
 * a level, or in an Append of a UNION ALL, the core translates the clauses
 * to every partitioned table: such an Append counts as one a selector may
 * prune.
 */
static bool
several_levels(RelOptInfo *rel, List *partitioned_rels)
{
	int			tables = 0;

	/* Lists of integers (T_IntList), which castNode(List) would reject. */
	foreach_ptr(List, tree, partitioned_rels)
		tables += list_length(tree);
	return rel == NULL || rel->part_scheme == NULL || tables != 1;
}

static bool
selectable_append(RelOptInfo *rel, List *partitioned_rels, List *restrictlist)
{
	if (partitioned_rels == NIL)
		return false;
	if (several_levels(rel, partitioned_rels))
		return true;
	return join_reads_partition_key(rel, restrictlist);
}

/*
 * Whether the family's planner may put a Partition Selector for this join
 * on an Append in the outer side's slice (joinpartprune.c): an Append of a
 * partitioned table, not parameterized, whose partition key a clause of
 * the join reads, and no Motion above it. The walk follows the path kinds
 * whose children plan in the same planner; a kind it does not know counts
 * as such an Append, a subquery as none (planned by its own planner).
 */
static bool
selector_append(Path *path, List *restrictlist)
{
	if (path == NULL)
		return false;
	switch (nodeTag(path))
	{
		case T_CdbMotionPath:
			return false;
		case T_AppendPath:
		case T_MergeAppendPath:
			{
				List	   *subpaths = IsA(path, AppendPath) ?
					((AppendPath *) path)->subpaths : ((MergeAppendPath *) path)->subpaths;
				List	   *partitioned = IsA(path, AppendPath) ?
					((AppendPath *) path)->partitioned_rels :
					((MergeAppendPath *) path)->partitioned_rels;

				if (path->param_info == NULL &&
					selectable_append(path->parent, partitioned, restrictlist))
					return true;
				foreach_ptr(Path, subpath, subpaths)
				{
					if (selector_append(subpath, restrictlist))
						return true;
				}
				return false;
			}
		case T_NestPath:
		case T_MergePath:
		case T_HashPath:
			return selector_append(((JoinPath *) path)->outerjoinpath, restrictlist) ||
				selector_append(((JoinPath *) path)->innerjoinpath, restrictlist);
		case T_CustomPath:
			/* TessAppend in place of an Append, its partitioned tables kept. */
			if (tess_path_node(path) == &tess_append_node && path->param_info == NULL &&
				selectable_append(path->parent, tess_append_partitioned_rels(path),
								  restrictlist))
				return true;
			foreach_ptr(Path, child, ((CustomPath *) path)->custom_paths)
			{
				if (selector_append(child, restrictlist))
					return true;
			}
			return false;
		case T_ProjectionPath:
			return selector_append(((ProjectionPath *) path)->subpath, restrictlist);
		case T_SortPath:
			return selector_append(((SortPath *) path)->subpath, restrictlist);
		case T_MaterialPath:
			return selector_append(((MaterialPath *) path)->subpath, restrictlist);
		case T_UniquePath:
			return selector_append(((UniquePath *) path)->subpath, restrictlist);
		case T_SubqueryScanPath:
			return false;
		case T_Path:
		case T_IndexPath:
		case T_BitmapHeapPath:
			return false;
		default:
			return true;
	}
}

/*
 * Whether a side holds the scan of a recursive query's work table, as
 * cdbpath_contains_wts finds it through joins and Appends, and through
 * custom paths too, which it does not look into: a Motion above the scan
 * would leave it without its recursive union's state, so the family keeps
 * such a side in place, which it could not see under the node.
 */
static bool
contains_worktable(Path *path)
{
	if (path == NULL)
		return false;
	if (IsA(path, NestPath) || IsA(path, MergePath) || IsA(path, HashPath))
		return contains_worktable(((JoinPath *) path)->outerjoinpath) ||
			contains_worktable(((JoinPath *) path)->innerjoinpath);
	if (IsA(path, AppendPath))
	{
		foreach_ptr(Path, subpath, ((AppendPath *) path)->subpaths)
		{
			if (contains_worktable(subpath))
				return true;
		}
		return false;
	}
	if (IsA(path, CustomPath))
	{
		foreach_ptr(Path, child, ((CustomPath *) path)->custom_paths)
		{
			if (contains_worktable(child))
				return true;
		}
		return false;
	}
	return path->pathtype == T_WorkTableScan;
}

/*
 * Whether a relation joined later than joinrelids may meet rel's partition
 * key in a join clause: an equivalence class with a member of the key and
 * one of another relation, or a join clause of rel's that reads the key
 * and needs another relation.
 */
static bool
partition_key_joins_later(PlannerInfo *root, RelOptInfo *rel, Relids joinrelids)
{
	if (rel == NULL || rel->part_scheme == NULL || rel->partexprs == NULL)
		return false;
	foreach_node(RestrictInfo, rinfo, rel->joininfo)
	{
		if (!bms_is_subset(rinfo->required_relids, joinrelids) &&
			reads_partition_key(rel, (Node *) rinfo->clause))
			return true;
	}
	foreach_node(EquivalenceClass, ec, root->eq_classes)
	{
		bool		key = false;
		bool		later = false;

		foreach_node(EquivalenceMember, member, ec->ec_members)
		{
			if (member->em_is_const || member->em_is_child)
				continue;
			if (bms_is_subset(member->em_relids, rel->relids) &&
				reads_partition_key(rel, (Node *) member->em_expr))
				key = true;
			else if (!bms_is_subset(member->em_relids, joinrelids))
				later = true;
		}
		if (key && later)
			return true;
	}
	return false;
}

/*
 * Whether a side holds, in its slice, an Append of partitions whose
 * partition key a join above this one may read: the family's selector of
 * that join prunes it only as a native Append, which the node would turn
 * into its own (TessAppend), the side's partitions then all read.
 */
static bool
append_pruned_later(PlannerInfo *root, Path *path, Relids joinrelids)
{
	if (path == NULL)
		return false;
	switch (nodeTag(path))
	{
		case T_CdbMotionPath:
			return false;
		case T_AppendPath:
		case T_MergeAppendPath:
			{
				List	   *subpaths = IsA(path, AppendPath) ?
					((AppendPath *) path)->subpaths : ((MergeAppendPath *) path)->subpaths;
				List	   *partitioned = IsA(path, AppendPath) ?
					((AppendPath *) path)->partitioned_rels :
					((MergeAppendPath *) path)->partitioned_rels;

				if (partitioned != NIL &&
					(several_levels(path->parent, partitioned) ||
					 partition_key_joins_later(root, path->parent, joinrelids)))
					return true;
				foreach_ptr(Path, subpath, subpaths)
				{
					if (append_pruned_later(root, subpath, joinrelids))
						return true;
				}
				return false;
			}
		case T_NestPath:
		case T_MergePath:
		case T_HashPath:
			return append_pruned_later(root, ((JoinPath *) path)->outerjoinpath, joinrelids) ||
				append_pruned_later(root, ((JoinPath *) path)->innerjoinpath, joinrelids);
		case T_CustomPath:
			if (tess_path_node(path) == &tess_append_node &&
				tess_append_partitioned_rels(path) != NIL &&
				(several_levels(path->parent, tess_append_partitioned_rels(path)) ||
				 partition_key_joins_later(root, path->parent, joinrelids)))
				return true;
			foreach_ptr(Path, child, ((CustomPath *) path)->custom_paths)
			{
				if (append_pruned_later(root, child, joinrelids))
					return true;
			}
			return false;
		case T_ProjectionPath:
			return append_pruned_later(root, ((ProjectionPath *) path)->subpath, joinrelids);
		case T_SortPath:
			return append_pruned_later(root, ((SortPath *) path)->subpath, joinrelids);
		case T_MaterialPath:
			return append_pruned_later(root, ((MaterialPath *) path)->subpath, joinrelids);
		case T_UniquePath:
			return append_pruned_later(root, ((UniquePath *) path)->subpath, joinrelids);
		case T_SubqueryScanPath:
		case T_Path:
		case T_IndexPath:
		case T_BitmapHeapPath:
			return false;
		default:
			return true;
	}
}

/*
 * Whether a core's hash join of these sides could prune a side's
 * partitions by a Partition Selector: it adds the selector after the plan
 * is chosen and prices the join without its saving, so the node, which
 * would read every partition, must not win the join from it. The core
 * prunes its outer side, for a join that keeps no outer row without a
 * pair (INNER, SEMI, RIGHT); with the sides the other way round, the
 * node's inner side is the core's outer one, its join INNER, SEMI or, for
 * the node's LEFT, RIGHT.
 * The node stays out but where it prunes the same side by its own keys
 * (make_join_path).
 */
static bool
core_selects_partitions(JoinType jointype, Path *outer, Path *inner, List *restrictlist)
{
	if (Gp_role != GP_ROLE_DISPATCH || !gp_dynamic_partition_pruning ||
		!enable_partition_pruning)
		return false;
	if ((jointype == JOIN_INNER || jointype == JOIN_SEMI || jointype == JOIN_RIGHT) &&
		selector_append(outer, restrictlist))
		return true;
	return (jointype == JOIN_INNER || jointype == JOIN_SEMI || jointype == JOIN_LEFT) &&
		selector_append(inner, restrictlist);
}
#endif

static Path *
make_join_path(PlannerInfo *root, RelOptInfo *joinrel, JoinType jointype,
			   JoinPathExtraData *extra, const JoinKeys *keys,
			   Path *outer_path, Path *inner_path, bool shared, Relids leaves,
			   const JoinLookup *lookup)
{
	/* The type of the pairs: a dedup join's are an inner join's. */
	JoinType	asked = jointype;
	List	   *data;
	char	   *estimate = NULL;
	TessPathConfig config = TESS_STRUCT_INITIALIZER(TessPathConfig);
	JoinCostWorkspace workspace;
	List	   *hashclauses = keys->rinfos;
	HashPath   *template;
	Path	   *outer;
	Path	   *inner;
	Path	   *priced;
	CustomPath *path;
#if TESS_MPP
	UniquePath *unique = NULL;
#endif

	/* A partial inner path's rows are one participant's share. */
	double		inner_rows = shared ?
		inner_path->rows * tess_parallel_divisor(inner_path) : inner_path->rows;

	if (dedup_join(jointype))
		jointype = JOIN_INNER;
	else if (not_in_join(jointype))
		jointype = JOIN_ANTI;

#if TESS_MPP
	{
		/*
		 * The family's constructor first: it places the Motions that bring
		 * a key's rows together (cdbpath_motion_for_join), may shield a side
		 * with a Material, and declines a join it cannot place. The node's
		 * children are the sides it chose, with their Motions, and its path
		 * the constructor's distribution; the inner rows those a segment
		 * builds after its Motion.
		 */
		Path	   *made;

		/* NOT IN keeps its type for the core, which places its Motions by it. */
		JoinType	placed = not_in_join(asked) ? asked : jointype;

		initial_cost_hashjoin(root, &workspace, placed, hashclauses,
							  outer_path, inner_path, extra, shared);
		foreach_node(RestrictInfo, rinfo, keys->rinfos)
			rinfo->outer_is_left = bms_is_subset(rinfo->left_relids,
												 outer_path->parent->relids);
		made = create_hashjoin_path(root, joinrel, placed, asked, &workspace,
									extra, outer_path, inner_path, shared,
									extra->restrictlist, NULL,
									extra->redistribution_clauses, hashclauses);
		/*
		 * A dedup join's: the core's Unique, over the Motion that brings a
		 * row's pairs together, over the join, whose sides the node takes;
		 * one side carries the row's id, which its projection computes.
		 */
		if (made != NULL && dedup_join(asked) && IsA(made, UniquePath))
		{
			unique = (UniquePath *) made;
			made = unique->subpath;
			if (IsA(made, CdbMotionPath))
				made = ((CdbMotionPath *) made)->subpath;
		}
		if (made == NULL || !IsA(made, HashPath) || dedup_join(asked) != (unique != NULL))
			return NULL;
		template = (HashPath *) made;
		if (contains_worktable(template->jpath.outerjoinpath) ||
			contains_worktable(template->jpath.innerjoinpath))
			return NULL;
		/*
		 * NOT IN over a column that may be NULL: its rules for NULLs give
		 * SQL's answer on a segment only where it sees the whole inner
		 * side. The wrapped clause moves no row by itself, so the core
		 * sends the inner side to every segment or brings both sides to
		 * one; where it found another way, as through a constant of the
		 * key's class, the node offers no path, so that it never makes
		 * the core choose such a plan.
		 */
		if (not_in_join(asked) &&
			IsA(linitial_node(RestrictInfo, keys->rinfos)->clause, BooleanTest) &&
			!inner_side_whole(template->jpath.outerjoinpath, template->jpath.innerjoinpath))
			return NULL;
		/* A join above may select the partitions of a side: its Append stays the core's. */
		if (!bms_equal(joinrel->relids, root->all_baserels) &&
			(append_pruned_later(root, template->jpath.outerjoinpath, joinrel->relids) ||
			 append_pruned_later(root, template->jpath.innerjoinpath, joinrel->relids)))
			return NULL;
		outer_path = template->jpath.outerjoinpath;
		inner_path = template->jpath.innerjoinpath;
		inner_rows = inner_path->rows;
	}
#endif
	outer = tess_batch_input_path(root, outer_path);
	inner = lookup != NULL ? lookup->inner : tess_batch_input_path(root, inner_path);
	/* A key that is an expression: its side's child computes it. */
	if (outer != NULL)
		outer = with_key_targets(root, outer, keys->outer);
	if (inner != NULL)
		inner = with_key_targets(root, inner, keys->inner);
	if (outer == NULL || inner == NULL)
		return NULL;
#if TESS_MPP
	{
		/*
		 * Where the outer child is TessAppend over the partitioned table the
		 * key prunes, the node prunes it by the build's keys as the core's
		 * selector would (write_join_prune): only the other orientation
		 * still counts against it.
		 */
		RelOptInfo *rel = outer_path->parent;
		PartitionScheme scheme = NULL;
		bool		prunes = enable_partition_pruning &&
			tess_path_node(outer) == &tess_append_node &&
			IS_SIMPLE_REL(rel) && rel->part_scheme != NULL &&
			(jointype == JOIN_INNER || jointype == JOIN_SEMI || jointype == JOIN_RIGHT) &&
			prune_key(root, rel, keys->clauses, keys->outer, keys->hashers, &scheme) >= 0;

		if (core_selects_partitions(jointype, prunes ? NULL : outer_path, inner_path,
									extra->restrictlist))
			return NULL;
	}
#endif
	priced = tess_path_node(outer) == &tess_append_node ?
		pruned_append(root, outer_path, leaves) : outer_path;
#if !TESS_MPP
	initial_cost_hashjoin(root, &workspace, jointype, hashclauses,
						  priced, inner_path, extra, shared);
	/*
	 * The clauses' sides for this join, which the core's costing reads: a
	 * field of the join being costed, which the core sets the same way
	 * before it costs each one (clause_sides_match_join).
	 */
	foreach_node(RestrictInfo, rinfo, keys->rinfos)
		rinfo->outer_is_left = bms_is_subset(rinfo->left_relids,
											 outer_path->parent->relids);
	template = create_hashjoin_path(root, joinrel, jointype, &workspace,
									extra, priced, inner_path, shared,
									extra->restrictlist, NULL, hashclauses);
#endif
	if (lookup != NULL)
	{
		if (!lookup_cost(root, joinrel, jointype, &extra->semifactors, lookup, keys, outer,
						 &template->jpath.path, &estimate))
			return NULL;
	}
	else
		join_cost(root, joinrel, inner_path->parent, not_in_join(asked) ? jointype : asked,
				  extra->inner_unique, keys,
				  outer, inner,
				  outer_path->total_cost > 0 ? priced->total_cost / outer_path->total_cost : 1.0,
				  shared, &template->jpath.path);
	config.template_path = &template->jpath.path;
	config.methods = &join_path_methods;
	config.node = &tess_hash_join_node;
	config.children = JOIN_OUTER_CHILD == 0 ? list_make2(outer, inner) :
		list_make2(inner, outer);
	config.flags = JOIN_FLAGS;
	config.expressions = list_make5(keys->clauses, keys->outer, keys->inner,
									keys->residual, keys->filters);
	data = list_make5(keys->outer_kinds, keys->inner_kinds,
					  lappend_int(list_make4_int(extra->inner_unique ? 1 : 0,
												 (int) Min(inner_rows, (double) PG_INT32_MAX),
												 (int) (not_in_join(asked) ? asked : jointype),
												 shared ? 1 : 0),
								  dedup_join(asked) ? 1 : 0),
					  keys->hashers, keys->collations);
	/* Index join mode: the key looked up, the type of its arrays, the estimates. */
	if (lookup != NULL)
	{
		data = lappend(data, list_make2_int(lookup->key, (int) lookup->type));
		data = lappend(data, makeString(estimate));
	}
	config.node_data = (Node *) data;
	path = tess_path_create(&config);
#if TESS_MPP
	/*
	 * The core's dedup over the node: it adds the row's id to the node's
	 * target, which the copied template carries already, and places the
	 * Motion and the Unique.
	 */
	if (unique != NULL)
	{
		path->path.pathtarget = joinrel->reltarget;
		return (Path *) create_unique_rowid_path(root, joinrel, &path->path,
												 inner_path->parent->relids,
												 castNode(RowIdExpr, linitial(unique->uniq_exprs))->rowidexpr_id);
	}
#endif
	return &path->path;
}

/*
 * The partial paths over a partial outer path, every participant building
 * the whole inner side, as the core's hash join without a shared table
 * does, from the cheapest inner path a worker may run; and a shared
 * table, where the core offers a Parallel Hash: the inner side's partial
 * path divides the build among the participants too, into one table in
 * the query's shared memory. The paths are parallel-aware for the
 * counters the node shares. RIGHT, FULL and RIGHT ANTI take a shared
 * table only, as the core does: with a table each, every participant
 * would return the records without a pair.
 */
#if TESS_PARALLEL_QUERY
static void
add_partial_join_paths(PlannerInfo *root, RelOptInfo *joinrel, RelOptInfo *innerrel,
					   JoinType jointype, JoinPathExtraData *extra, const JoinKeys *keys,
					   Path *outer_path, Path *inner_path, Relids leaves,
					   const JoinLookup *lookup)
{
	Path	   *path;

	if (jointype == JOIN_INNER || jointype == JOIN_SEMI)
	{
		Path	   *filtered = tess_filter_row_path(root, outer_path->parent, outer_path);

		if (filtered != NULL)
			outer_path = filtered;
	}
	path = jointype == JOIN_RIGHT || jointype == JOIN_FULL || jointype == JOIN_RIGHT_ANTI ? NULL :
		make_join_path(root, joinrel, jointype, extra, keys,
					   outer_path, inner_path, false, leaves, NULL);
	if (path != NULL && path->parallel_safe && path->parallel_workers > 0)
	{
		path->parallel_aware = true;
		add_partial_path(joinrel, path);
	}
	/* An index join: each participant looks up the keys of its own batches. */
	path = lookup == NULL ? NULL :
		make_join_path(root, joinrel, jointype, extra, keys,
					   outer_path, inner_path, false, NULL, lookup);
	if (path != NULL && path->parallel_safe && path->parallel_workers > 0)
	{
		path->parallel_aware = true;
		add_partial_path(joinrel, path);
	}
	if (!enable_parallel_hash || innerrel->partial_pathlist == NIL)
		return;
	path = make_join_path(root, joinrel, jointype, extra, keys,
						  outer_path, linitial(innerrel->partial_pathlist), true, leaves, NULL);
	if (path == NULL || !path->parallel_safe || path->parallel_workers <= 0)
		return;
	path->parallel_aware = true;
	add_partial_path(joinrel, path);
}
#endif

static void
add_join_paths(PlannerInfo *root, RelOptInfo *joinrel, RelOptInfo *outerrel,
			   RelOptInfo *innerrel, JoinType jointype,
			   JoinPathExtraData *extra)
{
	JoinKeys	keys;
	JoinLookup	lookup;
	bool		lookup_found;
	int			ninner;
	Path	   *outer_path = outerrel->cheapest_total_path;
	Path	   *inner_path = innerrel->cheapest_total_path;
	Path	   *path;
	Relids		leaves;
	/* The type of the pairs: a dedup join's are an inner join's, NOT IN's an anti join's. */
	JoinType	pairs = dedup_join(jointype) ? JOIN_INNER :
		not_in_join(jointype) ? JOIN_ANTI : jointype;

	/*
	 * Without PGS_HASHJOIN, or on PostgreSQL 18 without enable_hashjoin, the
	 * core offers a hash join only for FULL, whose clauses may allow no
	 * other join, and the node offers none. The kinds that keep the outer
	 * side, which the node probes with: each outer row's matches are known
	 * when its batch has been probed; RIGHT and FULL keep the inner side
	 * too, marking the table's records that find a pair and returning the
	 * others after the outer side, and RIGHT ANTI returns only those.
	 */
	if (!tess_enabled() ||
		(pairs != JOIN_INNER && pairs != JOIN_SEMI &&
		 pairs != JOIN_ANTI && pairs != JOIN_LEFT &&
		 pairs != JOIN_RIGHT && pairs != JOIN_FULL &&
		 pairs != JOIN_RIGHT_ANTI) ||
#if PG_VERSION_NUM >= 190000
		(extra->pgs_mask & PGS_HASHJOIN) == 0 ||
#else
		!enable_hashjoin ||
#endif
		!find_keys(root, joinrel, extra->restrictlist, outerrel, innerrel,
				   pairs, not_in_join(jointype), &keys) ||
		/*
		 * NOT IN of one column: the core's rules for NULLs look at all the
		 * keys of a row at once, and the node's at its one key.
		 */
		(not_in_join(jointype) &&
		 (list_length(extra->restrictlist) != 1 || keys.nkeys != 1)) ||
		!target_supported(joinrel, innerrel, &keys, &ninner) ||
		(dedup_inner_id(jointype) && ++ninner > JOIN_MAX_INNER_COLUMNS) ||
		outer_path == NULL || inner_path == NULL ||
		PATH_REQ_OUTER(outer_path) != NULL || PATH_REQ_OUTER(inner_path) != NULL ||
		tess_runtime_kernels() == NULL)
		return;
	leaves = expected_leaves(root, outerrel, &keys, pairs);
	/*
	 * An inner or semi join drops an outer row without a pair: over a
	 * relation whose clauses all run row by row, TessFilter takes them
	 * from the core scan, and the join's Bloom filter reaches them.
	 */
	if (pairs == JOIN_INNER || pairs == JOIN_SEMI)
	{
		Path	   *filtered = tess_filter_row_path(root, outerrel, outer_path);

		if (filtered != NULL)
			outer_path = filtered;
	}
	path = make_join_path(root, joinrel, jointype, extra, &keys,
						  outer_path, inner_path, false, leaves, NULL);
	if (path != NULL)
		add_path(joinrel, path);
	/*
	 * An index join: INNER, LEFT, SEMI and ANTI, each outer batch's keys
	 * looked up in an index of the inner table, which builds the batch's
	 * table; where it is faster than the core's nested loop over the
	 * index. The joins that keep the inner side need all its rows.
	 */
	lookup_found = (jointype == JOIN_INNER || jointype == JOIN_LEFT ||
					jointype == JOIN_SEMI || jointype == JOIN_ANTI) &&
		find_lookup(root, innerrel, &keys, ninner, &lookup);
	path = lookup_found ?
		make_join_path(root, joinrel, jointype, extra, &keys,
					   outer_path, inner_path, false, NULL, &lookup) : NULL;
	if (path != NULL)
		add_path(joinrel, path);
#if TESS_PARALLEL_QUERY

	/*
	 * Under a Gather: the outer side's cheapest partial path divides the
	 * rows. A join expected to prune its partitions divides each among
	 * the participants: the core's Append may give a partition whole to
	 * one participant, which leaves the others nothing to read once fewer
	 * partitions are left than participants; with at least as many left,
	 * the core's Append competes, the divided one's cost counting a
	 * worker's start once a partition.
	 */
	if (!joinrel->consider_parallel || outerrel->partial_pathlist == NIL ||
		!bms_is_empty(joinrel->lateral_relids))
		return;
	if (!inner_path->parallel_safe)
		inner_path = get_cheapest_parallel_safe_total_inner(innerrel->pathlist);
	if (inner_path == NULL)
		return;
	outer_path = linitial(outerrel->partial_pathlist);
	if (leaves != NULL && IsA(outer_path, AppendPath))
	{
		Path	   *divided = divided_append(root, outerrel, (AppendPath *) outer_path);
		AppendPath *left = (AppendPath *) pruned_append(root, outer_path, leaves);
		int			participants = outer_path->parallel_workers +
			(parallel_leader_participation ? 1 : 0);

		if (divided != NULL && divided != outer_path)
		{
			add_partial_join_paths(root, joinrel, innerrel, jointype, extra, &keys,
								   divided, inner_path, leaves, lookup_found ? &lookup : NULL);
			if (list_length(left->subpaths) < participants)
				return;
		}
	}
	add_partial_join_paths(root, joinrel, innerrel, jointype, extra, &keys,
						   outer_path, inner_path, leaves, lookup_found ? &lookup : NULL);
#endif
}

/* The node's paths, then TessGather over the cheapest partial path, before the core gathers it. */
static void
join_pathlist(PlannerInfo *root, RelOptInfo *joinrel, RelOptInfo *outerrel,
			  RelOptInfo *innerrel, JoinType jointype,
			  JoinPathExtraData *extra)
{
	if (previous_set_join_pathlist_hook != NULL)
		previous_set_join_pathlist_hook(root, joinrel, outerrel, innerrel,
										jointype, extra);
	add_join_paths(root, joinrel, outerrel, innerrel, jointype, extra);
	tess_gather_add_paths(root, joinrel);
}


/*
 * The batch column of a child that holds this column or computes this
 * key. A column matches by its relation and attribute alone: above an
 * outer join it carries the join's nulling relations, which the child's
 * own target does not.
 */
static int
child_column(const TessPlanChild *child, const Node *node)
{
	const Var  *var = (const Var *) node;
	int			column = -1;

	if (!IsA(node, Var))
		column = tess_plan_child_column(child, (Expr *) unconstify(Node *, node));
	else if (var->varno == OUTER_VAR || var->varno == INNER_VAR)
	{
		/* A finished plan's reference: the child's target of its position. */
		if (var->varattno >= 1 && var->varattno <= list_length(child->plan->targetlist))
			column = tess_layout_column(&child->layout, var->varattno - 1);
	}
	else
		foreach_ptr(TargetEntry, entry, child->plan->targetlist)
		{
			Var		   *other = (Var *) entry->expr;

			if (IsA(other, Var) && other->varno == var->varno &&
				other->varattno == var->varattno &&
				other->varlevelsup == var->varlevelsup)
			{
				column = tess_layout_column(&child->layout, entry->resno - 1);
				break;
			}
		}
	if (column < 0)
		elog(ERROR, "TessHashJoin found a column missing from its child");
	return column;
}

/* The scan tuple's entry of this column, or NULL. */
static Var *
scan_entry(List *scan, const Var *var)
{
	foreach_ptr(TargetEntry, entry, scan)
	{
		Var		   *other = (Var *) entry->expr;

		if (IsA(other, Var) && other->varno == var->varno &&
			other->varattno == var->varattno)
			return other;
	}
	return NULL;
}

/* Whether the scan tuple already has this column. */
static bool
scan_has(List *scan, const Var *var)
{
	return scan_entry(scan, var) != NULL;
}

/*
 * Above a LEFT join an inner column is marked as nulled by it, while the
 * join's own clauses read it unmarked; the planner matches every Var of
 * custom_exprs against the scan tuple's one entry of its column, marks
 * included. The clauses' Vars take the entry's marks, which mean nothing
 * to the executor: it reads the scan tuple's column either way.
 */
static Node *
align_nullingrels(Node *node, List *scan)
{
#if TESS_PG_MAJOR < 16
	/* Before PostgreSQL 16 a Var carries no nulling relations to align. */
	(void) scan;
	return node;
#else
	if (node == NULL)
		return NULL;
	if (IsA(node, Var))
	{
		Var		   *entry = scan_entry(scan, (Var *) node);
		Var		   *var;

		if (entry == NULL ||
			bms_equal(entry->varnullingrels, ((Var *) node)->varnullingrels))
			return node;
		var = copyObject((Var *) node);
		var->varnullingrels = bms_copy(entry->varnullingrels);
		return (Node *) var;
	}
	return expression_tree_mutator(node, align_nullingrels, scan);
#endif
}

/*
 * The scan tuple is the join's columns, the outer side's first, then the
 * keys and the residual clauses' columns, which custom_exprs refers to; the node's targets are columns of it. Each entry is a column
 * of one child's batches, which the plan data records.
 */
/*
 * The path's decision of pruning a partitioned outer side (join_prune):
 * the key's number, -1 where none prunes, the three parameters the join
 * sets, and the two descriptions of the core's pruning.
 */
typedef struct JoinPrune
{
	int			key;
	List	   *params;
	Node	   *values;
	Node	   *range;
} JoinPrune;

/* A parameter of execution of the inner key's type, which the join sets. */
static Param *
prune_param(PlannerInfo *root, Node *inner)
{
#if TESS_MPP
	/*
	 * The Greenplum family dispatches every executor parameter a plan
	 * names with the type its statement records, which a special one
	 * lacks: the parameter is an ordinary one of the inner key's type, its
	 * value set on each segment by the join there.
	 */
	return generate_new_exec_param(root, exprType(inner), exprTypmod(inner),
								   exprCollation(inner));
#else
	Param	   *param = makeNode(Param);

	param->paramkind = PARAM_EXEC;
	param->paramid = assign_special_exec_param(root);
	param->paramtype = exprType(inner);
	param->paramtypmod = exprTypmod(inner);
	param->paramcollid = exprCollation(inner);
	param->location = -1;
	return param;
#endif
}

/* outer op param, op an operator of the given strategy of the family, or NULL. */
static Expr *
prune_clause(Oid opno, Var *outer, Param *param)
{
	Expr	   *clause;

	if (!OidIsValid(opno))
		return NULL;
	clause = make_opclause(opno, BOOLOID, false, (Expr *) copyObject(outer), (Expr *) param,
						   InvalidOid, param->paramcollid);
	set_opfuncid((OpExpr *) clause);
	return clause;
}

/*
 * The core's pruning description of the relation's partitions for
 * clauses, as prune_info of append.c makes it, taken off the planner's
 * list: setrefs registers the descriptions of Appends alone, so the node
 * keeps it in its plan data and makes its state itself (TessAppend's
 * prune_start, plan 4.30); NULL
 * where the clauses prune none.
 */
static PartitionPruneInfo *
prune_description(PlannerInfo *root, RelOptInfo *rel, const Path *append, List *clauses)
{
	List	   *children = ((const CustomPath *) append)->custom_paths;
#if TESS_PG_MAJOR < 14
	/*
	 * Before PostgreSQL 18 the planner returns the description and keeps no
	 * list of them; before 14 it takes the Append's partitioned tables, as
	 * TessAppend's own does (prune_info of append.c).
	 */
	List	   *partitioned_rels = tess_append_partitioned_rels(append);

	if (partitioned_rels == NIL)
		return NULL;
	return make_partition_pruneinfo(root, rel, children, partitioned_rels, clauses);
#elif TESS_PG_MAJOR < 18
#error "the pruning descriptions of PostgreSQL 14 to 17 are not written"
#else
	int			index = make_partition_pruneinfo(root, rel, children, clauses);
	PartitionPruneInfo *info;

	if (index < 0)
		return NULL;
	info = llast_node(PartitionPruneInfo, root->partPruneInfos);
	if (index != list_length(root->partPruneInfos) - 1 ||
		!bms_equal(info->relids, rel->relids))
		elog(ERROR, "TessHashJoin found another pruning description than its own");
	root->partPruneInfos = list_delete_last(root->partPruneInfos);
	return info;
#endif
}

/*
 * Pruning of a partitioned outer side by the inner side's keys: where the
 * outer path is TessAppend over a partitioned relation, the join keeps no
 * outer row without a pair (INNER, SEMI, RIGHT) and a key of words has the
 * partition key on its outer side, the core's pruning steps for
 * `key = $p` and for `key >= $lo AND key <= $hi` (where the key's btree
 * family compares the two types), for the key prune_key chooses, as the
 * planning of the path expects (expected_leaves), over parameters of execution the join
 * sets from its keys once built (docs/nodes.md). No change of the core's
 * pruning, which takes no column of another relation: the parameters stand
 * for the inner side's values. Its plan data: the key's number, the three
 * parameters and the two descriptions; -1 as the key where none prunes.
 */
static JoinPrune
join_prune(PlannerInfo *root, const TessPlanChild *outer, List *hash_clauses,
		   List *outer_keys, List *inner_keys, List *hashers, JoinType jointype,
		   bool lookup)
{
	RelOptInfo *rel = outer->path->parent;
	PartitionScheme scheme = NULL;
	int			key = -1;
	JoinPrune	prune = {.key = -1};

	/* An index join's table holds one outer batch's keys: it prunes nothing. */
	if (!lookup && enable_partition_pruning && tess_path_node(outer->path) == &tess_append_node &&
		IS_SIMPLE_REL(rel) && rel->part_scheme != NULL &&
		(jointype == JOIN_INNER || jointype == JOIN_SEMI || jointype == JOIN_RIGHT ||
		 jointype == JOIN_RIGHT_ANTI))
		key = prune_key(root, rel, hash_clauses, outer_keys, hashers, &scheme);
	if (key >= 0)
	{
		OpExpr	   *clause = list_nth_node(OpExpr, hash_clauses, key);
		Var		   *outer_var = copyObject(list_nth_node(Var, outer_keys, key));
		Node	   *inner_var = list_nth(inner_keys, key);
		Param	   *value = prune_param(root, inner_var);
		Param	   *low = prune_param(root, inner_var);
		Param	   *high = prune_param(root, inner_var);
		Oid			family = scheme->partopfamily[0];
		Oid			type = scheme->partopcintype[0];
		Expr	   *lower;
		Expr	   *upper;
		PartitionPruneInfo *values;
		PartitionPruneInfo *range = NULL;

		/* The partition key as the relation's scan sees it, below any outer join. */
#if TESS_PG_MAJOR >= 16
		outer_var->varnullingrels = NULL;
#endif
		values = prune_description(root, rel, outer->path,
								   list_make1(prune_clause(outer_operator(clause, outer_var),
														   outer_var, value)));
		if (values != NULL)
		{
			lower = prune_clause(get_opfamily_member(family, type, exprType(inner_var),
													 BTGreaterEqualStrategyNumber),
								 outer_var, low);
			upper = prune_clause(get_opfamily_member(family, type, exprType(inner_var),
													 BTLessEqualStrategyNumber),
								 outer_var, high);
			if (lower != NULL && upper != NULL)
				range = prune_description(root, rel, outer->path, list_make2(lower, upper));
			prune.key = key;
			prune.params = list_make3_int(value->paramid, low->paramid, high->paramid);
			prune.values = (Node *) values;
			prune.range = (Node *) range;
		}
	}
	return prune;
}

/*
 * A hash join's description, from which join_build builds its plan: its
 * targets; the columns its relation gives beyond those its targets,
 * keys and clauses read; the relations of its outer side, which tell a
 * column's side; its hash clauses with their keys on each side, its
 * residual join clauses and an outer join's filters, each in evaluation
 * order; the path's data; and the path's decision of pruning.
 */
typedef struct TessHashJoinPlan
{
	List	   *targets;
	List	   *columns;
	Relids		outer_relids;
	List	   *hash_clauses;
	List	   *outer_keys;
	List	   *inner_keys;
	List	   *residual;
	List	   *filters;
	List	   *outer_kinds;
	List	   *inner_kinds;
	List	   *hashers;
	List	   *collations;
	int			jointype;
	int			inner_unique;
	int			inner_rows;
	int			shared;
	bool		dedup;
	int			lookup_key;
	int			lookup_type;
	const char *lookup_estimate;
	JoinPrune	prune;
} TessHashJoinPlan;

/*
 * The plan of a hash join from its description and its children's plans,
 * through tess_plan_create where its path is given, else through
 * tess_plan_build.
 */
static Plan *
join_build(const TessHashJoinPlan *plan, List *child_plans, CustomPath *path)
{
	TessPlanConfig config = TESS_STRUCT_INITIALIZER(TessPlanConfig);
	TessPlanChild outer = TESS_STRUCT_INITIALIZER(TessPlanChild);
	TessPlanChild inner = TESS_STRUCT_INITIALIZER(TessPlanChild);
	TessLayout	layout = TESS_STRUCT_INITIALIZER(TessLayout);
	TessPlanWriter *writer;
	List	   *residual_batch = NIL;
	List	   *filter_batch = NIL;
	List	   *outer_columns = NIL;
	List	   *inner_columns = NIL;
	List	   *scan = NIL;
	List	   *sides = NIL;
	List	   *columns = NIL;

	if (!tess_nodes_child(path, child_plans, JOIN_OUTER_CHILD, &outer) ||
		!tess_nodes_child(path, child_plans, JOIN_INNER_CHILD, &inner))
		elog(ERROR, "TessHashJoin expected two batch children");
	/* In evaluation order, each in batches if the compiler takes it, else by rows. */
	foreach_ptr(Node, clause, plan->residual)
		residual_batch = lappend_int(residual_batch,
									 tess_expr_supports_filter(clause, 0) ? 1 : 0);
	foreach_ptr(Node, clause, plan->filters)
		filter_batch = lappend_int(filter_batch,
								   tess_expr_supports_filter(clause, 0) ? 1 : 0);
	for (int side = 0; side < 2; side++)
	{
		List	   *wanted = NIL;

		/*
		 * The join's columns: the targets above read them, and PostgreSQL
		 * plans the node without a target list when it puts a projection
		 * into the node's plan afterwards. The targets' own columns too,
		 * when an expression target came down with the path.
		 */
		foreach_node(Var, var, pull_var_clause((Node *) plan->columns, 0))
			wanted = lappend(wanted, makeTargetEntry((Expr *) var, 0, NULL, true));
		foreach_node(Var, var, pull_var_clause((Node *) plan->targets, 0))
			wanted = lappend(wanted, makeTargetEntry((Expr *) var, 0, NULL, true));
		foreach_ptr(Node, key, side == 0 ? plan->outer_keys : plan->inner_keys)
			foreach_node(Var, var, pull_var_clause(key, 0))
				wanted = lappend(wanted, makeTargetEntry((Expr *) var, 0, NULL, true));
		/* The clauses' columns, which the quals refer to. */
		foreach_node(Var, var, pull_var_clause((Node *) list_make2(plan->residual,
																   plan->filters), 0))
			wanted = lappend(wanted, makeTargetEntry((Expr *) var, 0, NULL, true));
		foreach_ptr(TargetEntry, entry, wanted)
		{
			Var		   *var = (Var *) entry->expr;

			if (!IsA(var, Var))
				elog(ERROR, "TessHashJoin expected columns in its scan tuple");
			/* A finished plan's reference names its side. */
			if ((var->varno == OUTER_VAR ||
				 (var->varno != INNER_VAR && bms_is_member(var->varno, plan->outer_relids))) !=
				(side == 0) || scan_has(scan, var))
				continue;
			scan = lappend(scan, makeTargetEntry((Expr *) copyObject(var),
												 list_length(scan) + 1, NULL,
												 false));
			sides = lappend_int(sides, side);
			columns = lappend_int(columns,
								  child_column(side == 0 ? &outer : &inner, (Node *) var));
		}
	}
#if TESS_MPP
	/*
	 * A row id a child computed (dedup_join): its column, carried with
	 * each pair, as the core's setrefs reads an expression a child has. A
	 * dedup join's side always computes it: computed over the pairs, every
	 * pair would get an id of its own, and the Unique above would keep
	 * them all. Another join computes the one no child has, for its rows.
	 */
	foreach_node(TargetEntry, target, plan->targets)
	{
		Expr	   *expr = target->expr;
		int			side;

		if (!IsA(expr, RowIdExpr) || tlist_member(expr, scan) != NULL)
			continue;
		side = tess_plan_child_column(&outer, expr) >= 0 ? 0 :
			tess_plan_child_column(&inner, expr) >= 0 ? 1 : -1;
		if (side < 0 && plan->dedup)
			elog(ERROR, "TessHashJoin found a row id that neither child computes");
		if (side < 0)
			continue;
		scan = lappend(scan, makeTargetEntry((Expr *) copyObject(expr),
											 list_length(scan) + 1, NULL, false));
		sides = lappend_int(sides, side);
		columns = lappend_int(columns,
							  tess_plan_child_column(side == 0 ? &outer : &inner, expr));
	}
#endif
	layout.ncolumns = list_length(scan);
	layout.ntargets = list_length(scan);

	writer = tess_plan_writer_create(TESS_HASH_JOIN_DATA,
									 TESS_HASH_JOIN_DATA_VERSION);
	tess_plan_write_int_list(writer, "sides", sides);
	tess_plan_write_int_list(writer, "child_columns", columns);
	foreach_ptr(Node, key, plan->outer_keys)
		outer_columns = lappend_int(outer_columns, child_column(&outer, key));
	foreach_ptr(Node, key, plan->inner_keys)
		inner_columns = lappend_int(inner_columns, child_column(&inner, key));
	tess_plan_write_int_list(writer, "outer_keys", outer_columns);
	tess_plan_write_int_list(writer, "inner_keys", inner_columns);
	tess_plan_write_int_list(writer, "outer_kinds", plan->outer_kinds);
	tess_plan_write_int_list(writer, "inner_kinds", plan->inner_kinds);
	tess_plan_write_int_list(writer, "key_hashers", plan->hashers);
	tess_plan_write_int_list(writer, "key_collations", plan->collations);
	tess_plan_write_int_list(writer, "residual_batch", residual_batch);
	tess_plan_write_int_list(writer, "filter_batch", filter_batch);
	tess_plan_write_int(writer, "jointype", plan->jointype);
	tess_plan_write_int(writer, "inner_unique", plan->inner_unique);
	tess_plan_write_int(writer, "inner_rows", plan->inner_rows);
	tess_plan_write_int(writer, "shared", plan->shared);
	tess_plan_write_int(writer, "prune_key", plan->prune.key);
	tess_plan_write_int_list(writer, "prune_params", plan->prune.params);
	tess_plan_write_node(writer, "prune_values", plan->prune.values);
	tess_plan_write_node(writer, "prune_range", plan->prune.range);
	/* Index join mode: the key looked up and the type of its arrays. */
	tess_plan_write_int(writer, "lookup_key", plan->lookup_key);
	tess_plan_write_int(writer, "lookup_type", plan->lookup_type);
	tess_plan_write_string(writer, "lookup_estimate", plan->lookup_estimate);

	config.methods = &tess_hash_join_scan_methods;
	config.layout_policy = TESS_LAYOUT_PROJECTED;
	config.explicit_layout = &layout;
	/*
	 * The key clauses, the residual join clauses and the filters of an
	 * outer join, each in evaluation order: the node shows and applies
	 * them all, and a plan qual would also be shown by EXPLAIN as a filter.
	 */
	config.qual = NIL;
	config.expressions = (List *)
		align_nullingrels((Node *) list_concat(list_concat_copy(plan->hash_clauses,
																 plan->residual),
											   plan->filters), scan);
	config.node_data = (Node *) tess_plan_writer_finish(writer);
	config.scan_targetlist = scan;
	config.scanrelid = 0;
	return tess_nodes_build(&tess_hash_join_node, JOIN_FLAGS, path, plan->targets,
							child_plans, &config);
}

/* The description of a path's join: its data and the relations it reads. */
static Plan *
join_plan(PlannerInfo *root, RelOptInfo *rel, CustomPath *best_path,
		  List *tlist, List *clauses, List *custom_plans)
{
	TessPathInfo info = TESS_STRUCT_INITIALIZER(TessPathInfo);
	TessPlanChild outer = TESS_STRUCT_INITIALIZER(TessPlanChild);
	TessHashJoinPlan plan = {0};
	List	   *data;
	List	   *flags;

	tess_path_get_info(best_path, &info);
	if (!tess_plan_child(best_path, custom_plans, JOIN_OUTER_CHILD, &outer) ||
		list_length(info.expressions) != 5)
		elog(ERROR, "TessHashJoin expected two batch children");
	data = (List *) info.node_data;
	flags = lthird(data);
	plan.targets = tlist;
	plan.columns = rel->reltarget->exprs;
	plan.outer_relids = outer.path->parent->relids;
	plan.hash_clauses = linitial(info.expressions);
	plan.outer_keys = lsecond(info.expressions);
	plan.inner_keys = lthird(info.expressions);
	plan.residual = lfourth(info.expressions);
	plan.filters = list_nth(info.expressions, 4);
	plan.outer_kinds = linitial(data);
	plan.inner_kinds = lsecond(data);
	plan.hashers = list_nth(data, 3);
	plan.collations = list_nth(data, 4);
	plan.jointype = lthird_int(flags);
	plan.inner_unique = linitial_int(flags);
	plan.inner_rows = lsecond_int(flags);
	plan.shared = list_length(flags) > 3 ? lfourth_int(flags) : 0;
	plan.dedup = list_length(flags) > 4 && list_nth_int(flags, 4) != 0;
	plan.lookup_key = list_length(data) > 5 ? linitial_int(list_nth(data, 5)) : -1;
	plan.lookup_type = list_length(data) > 5 ? lsecond_int(list_nth(data, 5)) : 0;
	plan.lookup_estimate = list_length(data) > 6 ? strVal(list_nth(data, 6)) : "";
	plan.prune = join_prune(root, &outer, plan.hash_clauses, plan.outer_keys,
							plan.inner_keys, plan.hashers, (JoinType) plan.jointype,
							list_length(data) > 5);
	return join_build(&plan, custom_plans, best_path);
}

void
tess_hash_join_planner_init(void)
{
	previous_set_join_pathlist_hook = set_join_pathlist_hook;
	set_join_pathlist_hook = join_pathlist;
}

#if TESS_MPP
/*
 * The side whose columns a finished plan's expression reads: 0 the outer,
 * 1 the inner, -1 both or neither.
 */
static int
core_side(Node *node)
{
	int			side = -1;

	foreach_node(Var, var, pull_var_clause(node, 0))
	{
		int			own = var->varno == OUTER_VAR ? 0 : var->varno == INNER_VAR ? 1 : -1;

		if (own < 0 || (side >= 0 && own != side))
			return -1;
		side = own;
	}
	return side;
}

/*
 * An integer widened to a wider type, as GPORCA compares two integers of
 * different types: the integer, whose key the table keeps as the wider
 * type's of the same value.
 */
Node *
tess_join_unwidened(Node *node)
{
	FuncExpr   *cast = (FuncExpr *) node;

	if (IsA(node, FuncExpr) && list_length(cast->args) == 1 &&
		(cast->funcid == F_I2TOI4 || cast->funcid == F_INT28 || cast->funcid == F_INT48))
		return linitial(cast->args);
	return node;
}

/*
 * The description of a hash join of GPORCA's, as join_plan fills one
 * from a path: its targets its sides' columns, by position as OUTER_VAR
 * and INNER_VAR, whose Hash passes its input's in their order, and
 * expressions over them; as keys the hash clauses take_key takes of a
 * column of each side, an integer widened as itself, each other one and
 * the join's conditions as residual clauses, and the condition over an
 * outer join's rows as its filter. NOT IN where its key's columns are
 * never NULL (never_null), its one clause all of the join. False where
 * the node does not take it, by the checks of the paths.
 */
static bool
core_join(HashJoin *join, bool never_null, TessHashJoinPlan *plan)
{
	JoinType	type = join->join.jointype;
	JoinType	pairs = type == JOIN_LASJ_NOTIN ? JOIN_ANTI : type;
	Plan	   *hash = join->join.plan.righttree;
	List	   *residual = NIL;
	List	   *filters = NIL;
	Bitmapset  *inner = NULL;
	JoinKeys	keys;

	memset(&keys, 0, sizeof(keys));
	if (join->hashqualclauses != NIL || hash == NULL || tess_runtime_kernels() == NULL ||
		(pairs != JOIN_INNER && pairs != JOIN_SEMI && pairs != JOIN_ANTI &&
		 pairs != JOIN_LEFT && pairs != JOIN_RIGHT && pairs != JOIN_FULL) ||
		(type == JOIN_LASJ_NOTIN &&
		 (!never_null || list_length(join->hashclauses) != 1 ||
		  join->join.joinqual != NIL || join->join.plan.qual != NIL)) ||
		(pairs == JOIN_SEMI && join->join.plan.qual != NIL))
		return false;
	/*
	 * A column of one side, or an expression over the sides' columns that
	 * GPORCA put into the join, which the node computes over its pairs.
	 */
	foreach_node(TargetEntry, entry, join->join.plan.targetlist)
	{
		Node	   *expr = (Node *) entry->expr;

		if (plain_var(expr) ? core_side(expr) < 0 :
			contain_subplans(expr) || !residual_clause(expr))
			return false;
	}
	foreach_ptr(Node, clause, join->hashclauses)
	{
		OpExpr	   *op = (OpExpr *) clause;
		Node	   *args[2];
		bool		hashed = false;
		int			side;

		if (IsA(op, OpExpr) && list_length(op->args) == 2 && keys.nkeys < TESS_TABLE_MAX_KEYS &&
			plain_var(strip_relabel(args[0] = tess_join_unwidened(linitial(op->args)))) &&
			plain_var(strip_relabel(args[1] = tess_join_unwidened(lsecond(op->args)))) &&
			(side = core_side(args[0])) >= 0 && core_side(args[1]) == 1 - side)
		{
			set_opfuncid(op);
			if (take_key(clause, op, args[side], args[1 - side], &keys, &hashed))
			{
				/* One hash for two values: the equality decides. */
				if (hashed)
					residual = lappend(residual, clause);
				continue;
			}
		}
		if (!residual_clause(clause))
			return false;
		residual = lappend(residual, clause);
	}
	foreach_ptr(Node, clause, join->join.joinqual)
	{
		if (!residual_clause(clause))
			return false;
		residual = lappend(residual, clause);
	}
	foreach_ptr(Node, clause, join->join.plan.qual)
	{
		if (!residual_clause(clause))
			return false;
		if (IS_OUTER_JOIN(pairs))
			filters = lappend(filters, clause);
		else
			residual = lappend(residual, clause);
	}
	/* The inner columns the node keeps, at most as many as the payload takes. */
	foreach_node(Var, var, pull_var_clause((Node *) list_make4(join->join.plan.targetlist,
															   keys.inner, residual, filters),
										   0))
	{
		if (var->varno == INNER_VAR)
			inner = bms_add_member(inner, var->varattno);
	}
	if (keys.nkeys == 0 || bms_num_members(inner) > JOIN_MAX_INNER_COLUMNS)
		return false;
	memset(plan, 0, sizeof(*plan));
	plan->targets = join->join.plan.targetlist;
	plan->hash_clauses = keys.clauses;
	plan->outer_keys = keys.outer;
	plan->inner_keys = keys.inner;
	plan->residual = residual;
	plan->filters = filters;
	plan->outer_kinds = keys.outer_kinds;
	plan->inner_kinds = keys.inner_kinds;
	plan->hashers = keys.hashers;
	plan->collations = keys.collations;
	plan->jointype = type;
	plan->inner_unique = join->join.inner_unique ? 1 : 0;
	plan->inner_rows = (int) Min(hash->plan_rows, (double) PG_INT32_MAX);
	plan->lookup_key = -1;
	plan->lookup_estimate = "";
	plan->prune.key = -1;
	return true;
}

bool
tess_join_takes(HashJoin *join, bool never_null)
{
	TessHashJoinPlan plan;

	return core_join(join, never_null, &plan);
}

Plan *
tess_join_rewrite(HashJoin *join, bool never_null, Plan *outer, Plan *inner)
{
	TessHashJoinPlan plan;

	if (!core_join(join, never_null, &plan))
		elog(ERROR, "TessHashJoin does not take GPORCA's join");
	return join_build(&plan, JOIN_OUTER_CHILD == 0 ? list_make2(outer, inner) :
					  list_make2(inner, outer), NULL);
}
#endif

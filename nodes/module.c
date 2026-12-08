#include "postgres.h"

#include "fmgr.h"
#include "utils/guc.h"
#if TESS_MPP
#include "cdb/cdbvars.h"
#include "optimizer/planner.h"
#endif

#include "tessera/runtime.h"

#include "internal.h"
#include "limit.h"

PG_MODULE_MAGIC_EXT(.name = "tessera_nodes", .version = TESS_VERSION);

PGDLLEXPORT void _PG_init(void);

#if TESS_MPP
static planner_hook_type previous_planner_hook = NULL;

/*
 * With optimizer on, the family's coordinator gives a query to GPORCA,
 * which calls none of the path hooks that add Tessera's paths: the two
 * settings together are refused, not left to do nothing. The test is the
 * one standard_planner makes before it calls GPORCA, so a query the core
 * keeps from GPORCA, such as a parallel retrieve cursor's, is planned. A
 * query GPORCA hands back to the PostgreSQL planner is refused all the
 * same: which ones it does is GPORCA's to decide.
 */
static PlannedStmt *
refuse_orca_planner(Query *parse, int cursorOptions, ParamListInfo boundParams)
{
	if (tess_enabled() && optimizer && Gp_role == GP_ROLE_DISPATCH && IS_QUERY_DISPATCHER() &&
		(cursorOptions & CURSOR_OPT_SKIP_FOREIGN_PARTITIONS) == 0 &&
		(cursorOptions & CURSOR_OPT_PARALLEL_RETRIEVE) == 0)
		ereport(ERROR,
				(errcode(ERRCODE_FEATURE_NOT_SUPPORTED),
				 errmsg("tessera.enable conflicts with optimizer"),
				 errdetail("Tessera adds its nodes to the plans of the PostgreSQL planner only."),
				 errhint("Set optimizer to off to run Tessera, or tessera.enable to off to plan with GPORCA.")));
	return previous_planner_hook != NULL ?
		previous_planner_hook(parse, cursorOptions, boundParams) :
		standard_planner(parse, cursorOptions, boundParams);
}
#endif

double		tess_scan_cost_factor = 0.9;
double		tess_agg_key_share = 0.25;
double		tess_agg_dictionary_share = 0.65;
double		tess_agg_kernel_share = 0.25;
double		tess_agg_generic_share = 0.9;
double		tess_setop_word_share = 0.5;
double		tess_setop_dictionary_share = 0.9;
double		tess_gather_tuple_share = 0.25;
double		tess_pack_value_share = 0.4;
double		tess_scan_page_cost = 1.0;
double		tess_scan_tuple_cost = 0.0077;
double		tess_index_only_tuple_cost = 0.058;
double		tess_index_tuple_cost = 0.112;
double		tess_bitmap_page_cost = 0.665;
double		tess_bitmap_tuple_cost = 0.075;
double		tess_bitmap_scatter_cost = 0.031;
double		tess_scan_parallel_setup_cost = 7000.0;
double		tess_scan_worker_page_cost = 3.15;
double		tess_filter_clause_cost = 0.0053;
double		tess_filter_row_clause_cost = 0.022;
double		tess_filter_row_operator_cost = 0.018;
double		tess_deform_varlena_cost = 0.017;
double		tess_bitmap_build_cost = 0.038;
double		tess_bitmap_build_scatter_cost = 0.054;
double		tess_index_worker_share = 0.5;
double		tess_join_build_cost = 0.107;
double		tess_join_probe_cost = 0.0072;
double		tess_join_pair_cost = 0.0046;
double		tess_join_batch_cost = 0.31;
double		tess_join_gather_cost = 0.0097;
double		tess_join_text_value_cost = 0.035;
double		tess_join_hashed_key_cost = 0.069;
double		tess_join_compact_pair_cost = 0.020;
double		tess_join_bloom_test_cost = 0.0027;
double		tess_join_spill_row_cost = 0.015;
double		tess_join_cost_unit = 17.9;
double		tess_join_lookup_batch_cost = 1.07;
double		tess_join_lookup_descent_cost = 4.70;
double		tess_join_lookup_key_cost = 0.40;
double		tess_join_loop_key_cost = 1.45;
double		tess_join_loop_descent_cost = 2.94;
double		tess_join_loop_row_cost = 0.177;
double		tess_join_lookup_copy_cost = 0.015;
double		tess_join_bloom_ratio = 0.5;
double		tess_bitmap_page_rows = 2.0;
double		tess_index_min_correlation = 0.8;
double		tess_index_min_rows = 1000.0;
bool		tess_batch_gather = true;
/* The weights of the rule that sends a spill's partitions to disk (docs/spill.md). */
double		tess_agg_spill_start = 0.875;
double		tess_agg_spill_target = 0.5;
double		tess_agg_spill_spilled_weight = 1.0;
double		tess_agg_spill_split_room = 1.0;
double		tess_join_spill_start = 1.0;
double		tess_join_spill_target = 1.0;
double		tess_join_spill_spilled_weight = 0.0;
double		tess_join_spill_tail_weight = 1.0;
double		tess_join_spill_resident_share = 0.25;
double		tess_join_spill_split_room = 2.0 / 3.0;
double		tess_join_spill_split_key_share = 0.9;
int			tess_join_shared_spill_evictions = 1;
/* Read by their names by the kernels' module (kernels/regexp.c), which loads after this one. */
static int	tess_regexp_compile_rows = 1024;
static int	tess_regexp_call_budget = 125506;

/*
 * The module registers its node kinds and scan methods. The pack and heap
 * scan nodes are created by batch parents and need no hook; the filter
 * node offers its path to base relations through the set_rel_pathlist
 * hook, the aggregate node to the grouping stage through the
 * create_upper_paths hook, the hash join node to joins through the
 * set_join_pathlist hook, the sort node to the ordered stage through the
 * create_upper_paths hook. The append node stands in for an Append under
 * a batch parent, through tess_batch_input_path, and needs no hook either.
 * The limit node takes the final relation's limits through the
 * create_upper_paths hook: the core's ExecSetTupleBound reaches no custom
 * scan, so a sort below gets its bound for a top-N heap from it alone.
 */
void
_PG_init(void)
{
	/* Raises ERROR without the bridge, which must be loaded first. */
	const TessApi *api = tess_runtime_api();

	RegisterCustomScanMethods(&tess_pack_scan_methods);
	api->nodes->add(&tess_pack_node);
	RegisterCustomScanMethods(&tess_heap_scan_scan_methods);
	api->nodes->add(&tess_heap_scan_node);
	RegisterCustomScanMethods(&tess_filter_scan_methods);
	api->nodes->add(&tess_filter_node);
	tess_filter_planner_init();
	RegisterCustomScanMethods(&tess_agg_scan_methods);
	api->nodes->add(&tess_agg_node);
	tess_agg_planner_init();
	RegisterCustomScanMethods(&tess_hash_join_scan_methods);
	api->nodes->add(&tess_hash_join_node);
	tess_hash_join_planner_init();
	RegisterCustomScanMethods(&tess_sort_scan_methods);
	api->nodes->add(&tess_sort_node);
	tess_sort_planner_init();
#if !TESS_MPP
	/* The Greenplum family runs no parallel query (mpp_stubs.c). */
	RegisterCustomScanMethods(&tess_gather_scan_methods);
	api->nodes->add(&tess_gather_node);
	RegisterCustomScanMethods(&tess_send_scan_methods);
	api->nodes->add(&tess_send_node);
	RegisterCustomScanMethods(&tess_gather_merge_scan_methods);
	api->nodes->add(&tess_gather_merge_node);
	tess_gather_planner_init();
#endif
	RegisterCustomScanMethods(&tess_append_scan_methods);
	api->nodes->add(&tess_append_node);
	/*
	 * The limit last: its hook runs after the others' and takes the final
	 * relation's limits over the paths they made (the scan methods it
	 * registers itself).
	 */
	api->nodes->add(&tess_limit_node);
	tess_limit_planner_init();
#if TESS_MPP
	previous_planner_hook = planner_hook;
	planner_hook = refuse_orca_planner;
#endif
	DefineCustomRealVariable("tessera.join_bloom_ratio",
							 "Share of probe rows with a pair below which a hash join builds a Bloom filter.",
							 "After its first probe rows a join builds a Bloom filter of its keys when "
							 "fewer of them than this share found a pair: 0 never builds one, 1 builds "
							 "one at once, whatever the sizes.",
							 &tess_join_bloom_ratio, 0.5, 0.0, 1.0,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomRealVariable("tessera.bitmap_page_rows",
							 "Rows a page of a bitmap must give for the batch scan of its pages.",
							 "The node reads a bitmap's pages in place of the core's bitmap heap scan "
							 "when the planner expects at least this many rows of each page: below, a "
							 "page's pin of the node's own costs more than its batches save. 0 always.",
							 &tess_bitmap_page_rows, 2.0, 0.0, 1000.0,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomRealVariable("tessera.index_min_correlation",
							 "Correlation of an index's order with the table's for the batch scan of its rows.",
							 "The node takes the rows of the core's index scan in place of it when the "
							 "index's order follows the table's at least this much: its rows then come "
							 "in runs of a page, which a batch pins once. 0 always.",
							 &tess_index_min_correlation, 0.8, 0.0, 1.0,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomRealVariable("tessera.index_min_rows",
							 "Rows an index scan must give for the batch scan of its rows.",
							 "The node takes the rows of the core's index scan in place of it when the "
							 "planner expects at least this many of them, a limit counted: its setup "
							 "costs a query a few microseconds more. 0 always.",
							 &tess_index_min_rows, 1000.0, 0.0, 1e15,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	/*
	 * The planner's calibration of the nodes' costs against the core's,
	 * each measured where the node's code says. Every setting here changes
	 * plans: EXPLAIN (SETTINGS) shows the ones not at their defaults.
	 */
	DefineCustomRealVariable("tessera.scan_cost_factor",
							 "Share of the core's cost of a scan that the node's scan costs.",
							 "TessHeapScan, with TessFilter above for the relation's clauses, in "
							 "place of the core's sequential, bitmap, index or index-only scan.",
							 &tess_scan_cost_factor, 0.9, 0.0, 10.0,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomRealVariable("tessera.agg_key_share",
							 "Share of cpu_operator_cost TessAgg costs a key of a row it groups.",
							 NULL,
							 &tess_agg_key_share, 0.25, 0.0, 10.0,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomRealVariable("tessera.agg_dictionary_share",
							 "Share of cpu_operator_cost TessAgg costs a row's key through a dictionary, past agg_key_share.",
							 NULL,
							 &tess_agg_dictionary_share, 0.65, 0.0, 10.0,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomRealVariable("tessera.agg_kernel_share",
							 "Share of the core's transition cost a row of TessAgg's own aggregates costs.",
							 NULL,
							 &tess_agg_kernel_share, 0.25, 0.0, 10.0,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomRealVariable("tessera.agg_generic_share",
							 "Share of the core's transition cost TessAgg costs a row of an aggregate its kernels do not fold.",
							 "Measured over the same batch scan: max of a text at 0.80 of the core's "
							 "Aggregate, three aggregates with it at 0.87.",
							 &tess_agg_generic_share, 0.9, 0.0, 10.0,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomRealVariable("tessera.setop_word_share",
							 "Share of the core's own cost of INTERSECT or EXCEPT TessAgg costs with keys of words.",
							 NULL,
							 &tess_setop_word_share, 0.5, 0.0, 10.0,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomRealVariable("tessera.setop_dictionary_share",
							 "Share of the core's own cost of INTERSECT or EXCEPT TessAgg costs with a key through a dictionary.",
							 NULL,
							 &tess_setop_dictionary_share, 0.9, 0.0, 10.0,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomRealVariable("tessera.gather_tuple_share",
							 "Share of parallel_tuple_cost a row costs through TessGather.",
							 NULL,
							 &tess_gather_tuple_share, 0.25, 0.0, 10.0,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomRealVariable("tessera.pack_value_share",
							 "Share of cpu_operator_cost TessPack costs a value it copies into a batch.",
							 NULL,
							 &tess_pack_value_share, 0.4, 0.0, 10.0,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	/*
	 * The model of the node's scans, by which the planner orders them
	 * against one another (bench/pg/scancost fits it): a full scan's page is
	 * the unit.
	 */
	DefineCustomRealVariable("tessera.scan_page_cost",
							 "The node's time to read a page of a full scan, the model's unit.",
							 NULL,
							 &tess_scan_page_cost, 1.0, 0.0, 1e10,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomRealVariable("tessera.scan_tuple_cost",
							 "The node's time for a row of a full scan with its filter.",
							 NULL,
							 &tess_scan_tuple_cost, 0.0077, 0.0, 1e10,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomRealVariable("tessera.index_only_tuple_cost",
							 "The node's time for a row of an index-only scan.",
							 NULL,
							 &tess_index_only_tuple_cost, 0.058, 0.0, 1e10,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomRealVariable("tessera.index_tuple_cost",
							 "The node's time for a row of an index scan.",
							 NULL,
							 &tess_index_tuple_cost, 0.112, 0.0, 1e10,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomRealVariable("tessera.bitmap_page_cost",
							 "The node's time to read a page of a bitmap.",
							 NULL,
							 &tess_bitmap_page_cost, 0.665, 0.0, 1e10,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomRealVariable("tessera.bitmap_tuple_cost",
							 "The node's time for a row of a bitmap.",
							 NULL,
							 &tess_bitmap_tuple_cost, 0.075, 0.0, 1e10,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomRealVariable("tessera.bitmap_scatter_cost",
							 "The node's time a row of a bitmap takes more for an index out of the table's order.",
							 "Scaled by 1 - c * c for the correlation c of the index's first column.",
							 &tess_bitmap_scatter_cost, 0.031, 0.0, 1e10,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomRealVariable("tessera.scan_parallel_setup_cost",
							 "The time a parallel scan of the node takes to start and finish its workers.",
							 "Part of a partial scan's time, which the planner weighs against the "
							 "relation's fastest serial scan.",
							 &tess_scan_parallel_setup_cost, 7000.0, 0.0, 1e10,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomRealVariable("tessera.scan_worker_page_cost",
							 "The time a parallel worker takes more for a page it reads first.",
							 "A worker begun for the query maps every page of the shared buffers it "
							 "reads; near zero with huge pages.",
							 &tess_scan_worker_page_cost, 3.15, 0.0, 1e10,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomRealVariable("tessera.filter_clause_cost",
							 "The node's time for a row of a batch clause past the filter's first.",
							 NULL,
							 &tess_filter_clause_cost, 0.0053, 0.0, 1e10,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomRealVariable("tessera.filter_row_clause_cost",
							 "The node's time for a row of a clause the filter evaluates row by row.",
							 NULL,
							 &tess_filter_row_clause_cost, 0.022, 0.0, 1e10,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomRealVariable("tessera.filter_row_operator_cost",
							 "The node's time for a row of an operator of a clause evaluated row by row.",
							 "Counted as the core's cost of the clause over cpu_operator_cost.",
							 &tess_filter_row_operator_cost, 0.018, 0.0, 1e10,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomRealVariable("tessera.deform_varlena_cost",
							 "The node's time for a row to deform a column past one of varying length.",
							 NULL,
							 &tess_deform_varlena_cost, 0.017, 0.0, 1e10,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomRealVariable("tessera.bitmap_build_cost",
							 "The node's time for a row to build a bitmap, which one participant does.",
							 "A partial bitmap shares only the reading of its pages among the participants.",
							 &tess_bitmap_build_cost, 0.038, 0.0, 1e10,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomRealVariable("tessera.bitmap_build_scatter_cost",
							 "What building a bitmap takes more a row for an index out of the table's order.",
							 "Scaled by 1 - c * c for the correlation c of the index's first column.",
							 &tess_bitmap_build_scatter_cost, 0.054, 0.0, 1e10,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomRealVariable("tessera.index_worker_share",
							 "The share of the leader's pace a worker of a parallel index or index-only scan reads at.",
							 "The leader reads alone while the workers start, half of tessera.scan_parallel_setup_cost.",
							 &tess_index_worker_share, 0.5, 0.0, 10.0,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	/*
	 * The model of the hash join's own time, in the same units
	 * (join_planner.c, join_cost); bench/pg/joincost fits them.
	 */
	DefineCustomRealVariable("tessera.join_build_cost",
							 "The hash join's time for a row of the inner side built into its table.",
							 NULL,
							 &tess_join_build_cost, 0.107, 0.0, 1e10,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomRealVariable("tessera.join_probe_cost",
							 "The hash join's time for a row of the outer side probed.",
							 NULL,
							 &tess_join_probe_cost, 0.0072, 0.0, 1e10,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomRealVariable("tessera.join_pair_cost",
							 "The hash join's time for a pair it returns.",
							 NULL,
							 &tess_join_pair_cost, 0.0046, 0.0, 1e10,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomRealVariable("tessera.join_batch_cost",
							 "The time a batch the hash join publishes costs its parent.",
							 "An outer batch with a pair goes out as a round, whatever the share of "
							 "its rows selected.",
							 &tess_join_batch_cost, 0.31, 0.0, 1e10,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomRealVariable("tessera.join_gather_cost",
							 "The hash join's time for an inner value gathered for a pair.",
							 NULL,
							 &tess_join_gather_cost, 0.0097, 0.0, 1e10,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomRealVariable("tessera.join_text_value_cost",
							 "The hash join's time for a by-reference inner value copied into the table or gathered.",
							 NULL,
							 &tess_join_text_value_cost, 0.035, 0.0, 1e10,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomRealVariable("tessera.join_hashed_key_cost",
							 "The hash join's time to hash a key a word does not hold, a row of either side.",
							 NULL,
							 &tess_join_hashed_key_cost, 0.069, 0.0, 1e10,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomRealVariable("tessera.join_compact_pair_cost",
							 "What a pair of a compact batch costs the hash join more, where the inner side has several records a key.",
							 NULL,
							 &tess_join_compact_pair_cost, 0.020, 0.0, 1e10,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomRealVariable("tessera.join_bloom_test_cost",
							 "The hash join's time to test a probe row against its Bloom filter.",
							 "In place of the probe of each row the filter rejects, where the planner "
							 "expects the filter (tessera.join_bloom_ratio).",
							 &tess_join_bloom_test_cost, 0.0027, 0.0, 1e10,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomRealVariable("tessera.join_spill_row_cost",
							 "What a row of either side costs the hash join more once its table outgrows hash_mem.",
							 NULL,
							 &tess_join_spill_row_cost, 0.015, 0.0, 1e10,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomRealVariable("tessera.join_cost_unit",
							 "The node's time that a unit of the core's hash join cost stands for.",
							 "The planner weighs the node's hash join against the core's, whose cost "
							 "is nominal: the node's own time, in the units above, is divided by this "
							 "(4.9 µs of the core's time a unit here, 0.27 µs a unit of the node's).",
							 &tess_join_cost_unit, 17.9, 1e-3, 1e10,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	/*
	 * The model of the hash join's lookup mode, and of the core's nested
	 * loop over the index it replaces, in the same units (join_planner.c,
	 * lookup_cost; docs/costs.md); bench/pg/lookupcost fits them.
	 */
	DefineCustomRealVariable("tessera.join_lookup_batch_cost",
							 "The hash join's time for an outer batch whose keys it looks up in an index.",
							 "The array of the keys, the rescan, the btree's preprocessing of the "
							 "array, and the batch's table reset and indexed.",
							 &tess_join_lookup_batch_cost, 1.07, 0.0, 1e10,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomRealVariable("tessera.join_lookup_descent_cost",
							 "The hash join's time for a key whose rows the index lookup reaches by a descent of the btree.",
							 NULL,
							 &tess_join_lookup_descent_cost, 4.70, 0.0, 1e10,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomRealVariable("tessera.join_lookup_key_cost",
							 "The hash join's time for a key the index lookup finds on a leaf page it has already reached.",
							 NULL,
							 &tess_join_lookup_key_cost, 0.40, 0.0, 1e10,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomRealVariable("tessera.join_loop_key_cost",
							 "The core's nested loop's time for an outer key it looks up in an index, weighed against the index lookup.",
							 NULL,
							 &tess_join_loop_key_cost, 1.45, 0.0, 1e10,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomRealVariable("tessera.join_loop_descent_cost",
							 "What the core's nested loop takes more for a key far from the one before in the index.",
							 "Counted on the descents the index lookup makes for the same keys.",
							 &tess_join_loop_descent_cost, 2.94, 0.0, 1e10,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomRealVariable("tessera.join_loop_row_cost",
							 "The core's nested loop's time for an inner row it fetches, weighed against the index lookup.",
							 NULL,
							 &tess_join_loop_row_cost, 0.177, 0.0, 1e10,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomRealVariable("tessera.join_lookup_copy_cost",
							 "The hash join's time to copy an outer column of a row into a gathered batch.",
							 "The join's input copies the rows of sparse outer batches into full ones "
							 "(runtime_input.h), whose keys the index lookup then looks up together.",
							 &tess_join_lookup_copy_cost, 0.015, 0.0, 1e10,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomBoolVariable("tessera.batch_gather",
							 "Gathers a parallel batch subtree's rows in batches.",
							 "TessGather stands in for the core's Gather over a batch path: the workers "
							 "send batches of rows instead of a tuple each.",
							 &tess_batch_gather, true, PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	/*
	 * The weights of the one rule that sends a spill's partitions to disk
	 * (docs/spill.md, "The weights"): the defaults are each node's rules.
	 */
	DefineCustomRealVariable("tessera.agg_spill_start",
							 "Share of hash_mem past which TessAgg sends its first partition of a check to disk.",
							 "The rest is left for a batch's new chunks and index.",
							 &tess_agg_spill_start, 0.875, 0.0, 10.0,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomRealVariable("tessera.agg_spill_target",
							 "Share of hash_mem past which TessAgg sends each further partition of a check to disk.",
							 "Going well below the start makes the index anew once for many partitions.",
							 &tess_agg_spill_target, 0.5, 0.0, 10.0,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomRealVariable("tessera.agg_spill_spilled_weight",
							 "Weight of the bytes in memory of a TessAgg partition on disk when the largest goes next.",
							 "A partition on disk takes new groups into memory, and goes again.",
							 &tess_agg_spill_spilled_weight, 1.0, 0.0, 10.0,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomRealVariable("tessera.agg_spill_split_room",
							 "Share of hash_mem left by the rest of a TessAgg spill that a partition's groups must pass to split.",
							 "A partition's groups, by an estimate of them, take their records and index merged.",
							 &tess_agg_spill_split_room, 1.0, 0.0, 10.0,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomRealVariable("tessera.join_spill_start",
							 "Share of hash_mem past which TessHashJoin sends its first partition of a check to disk.",
							 "The memory counts with the outer tails reserved for the partitions on disk.",
							 &tess_join_spill_start, 1.0, 0.0, 10.0,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomRealVariable("tessera.join_spill_target",
							 "Share of hash_mem past which TessHashJoin sends each further partition of a check to disk.",
							 NULL,
							 &tess_join_spill_target, 1.0, 0.0, 10.0,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomRealVariable("tessera.join_spill_spilled_weight",
							 "Weight of the bytes in memory of a TessHashJoin partition on disk when the largest goes next.",
							 "0 sends only partitions still in memory.",
							 &tess_join_spill_spilled_weight, 0.0, 0.0, 10.0,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomRealVariable("tessera.join_spill_tail_weight",
							 "Share of an outer tail TessHashJoin reserves for each partition on disk.",
							 "A tail is a chunk of records, one of values when the outer side keeps a "
							 "by-reference column, and a file's buffer.",
							 &tess_join_spill_tail_weight, 1.0, 0.0, 10.0,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomRealVariable("tessera.join_spill_resident_share",
							 "Share of the inner rows below which TessHashJoin sends all its partitions in memory to disk.",
							 "Probing a few rows costs every outer batch the whole probe.",
							 &tess_join_spill_resident_share, 0.25, 0.0, 1.0,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomRealVariable("tessera.join_spill_split_room",
							 "Share of hash_mem left by the rest of a TessHashJoin spill that a partition's file must pass to split.",
							 "The rest of it is left for the partition's index.",
							 &tess_join_spill_split_room, 2.0 / 3.0, 0.0, 10.0,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomRealVariable("tessera.join_spill_split_key_share",
							 "Share of its level's inner rows a TessHashJoin partition must hold fewer of to split.",
							 "A partition of more is one key, which no split parts: it is joined in pieces. 0 splits any.",
							 &tess_join_spill_split_key_share, 0.9, 0.0, 1.0,
							 PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	DefineCustomIntVariable("tessera.join_shared_spill_evictions",
							"Partitions a participant of a shared TessHashJoin table sends to disk at a check, 0 for any.",
							"The others write their chunks of them at their next batch.",
							&tess_join_shared_spill_evictions, 1, 0, 1024,
							PGC_USERSET, GUC_EXPLAIN | TESS_GUC_SYNC, NULL, NULL, NULL);
	/*
	 * Defined here, before the prefix is reserved, so that a value of the
	 * configuration file or of ALTER SYSTEM is kept: the kernels' module,
	 * which reads it, loads after this one. It changes no plan, so it is
	 * not marked for EXPLAIN (SETTINGS).
	 */
	DefineCustomIntVariable("tessera.regexp_compile_rows",
							"Rows of a pattern of a regular expression, for each use of it, the core's function computes in a process before the crate pg-regex compiles it.",
							"The crate then computes the pattern's rows in batches; at least 1, so the core computes a row of each pattern first and raises its errors.",
							&tess_regexp_compile_rows, 1024, 1, INT_MAX,
							PGC_USERSET, TESS_GUC_SYNC, NULL, NULL, NULL);

	/*
	 * tessera.regexp_call_budget: the most work one call of pg-regex
	 * may do over a word of 64 rows, in thousands of the steps the
	 * crate counts (a byte a walk reads, a word of the scratch area a
	 * division clears or passes, a part of a replacement, a byte of a
	 * replaced string). A call does at most this budget and one unit
	 * of work and returns; Tessera checks for interrupts before the
	 * next call. A row that a whole budget does not finish alone goes
	 * to the core's function. Results never depend on the value: only
	 * how soon a cancel takes effect, and which long rows the core
	 * computes.
	 *
	 * The time of the budget:
	 *
	 *     seconds = budget * 1000 * cycles_a_step / clock_hz
	 *
	 * A call adds at most one unit of work past it: the larger of a
	 * walk of its longest string, a step a byte and one more, and the
	 * replacement's longest literal piece, up to 4 000 bytes. A walk
	 * costs some 2 cycles a byte, not the cycles a step of the
	 * costliest patterns below: on the M5 Pro some 0.12 s for the
	 * longest string the core takes, 268 435 454 bytes.
	 *
	 * cycles_a_step was 17.17 at most on an Apple M5 Pro, over the
	 * costliest patterns counted (32 groups that may be empty,
	 * matching at every byte); common patterns take 2 to 5. The
	 * default is half a second of the M5 Pro at the 4.309 GHz of that
	 * count, over its 17.1664 cycles a step:
	 *
	 *     0.5 * 4.309e9 / 17.1664 / 1000 = 125 506
	 *
	 * For another machine, take its clock and the time a cancel may
	 * wait for the budget of one call, and keep 17.17 until the
	 * machine's own cycles a step are counted (pg-regex-check count,
	 * in steps and in cycles):
	 *
	 *     budget = seconds * clock_hz / 17.17 / 1000
	 *
	 * For example, on a server core of 3.0 GHz:
	 *   - at the default, the budget of a call over the costliest
	 *     patterns takes 125 506 * 1000 * 17.17 / 3.0e9 = 0.72 s, and
	 *     its last unit up to some 0.18 s more;
	 *   - for half a second, budget = 0.5 * 3.0e9 / 17.17 / 1000
	 *     = 87 361.
	 * A larger budget gives fewer rows to the core and keeps a cancel
	 * waiting longer; a smaller one does the reverse.
	 */
	DefineCustomIntVariable("tessera.regexp_call_budget",
							"Work of one call of the crate pg-regex over a word of 64 rows, in thousands of the steps it counts.",
							"Tessera checks for interrupts between the calls; a row a whole budget does not finish alone goes to the core's function. Results do not depend on it.",
							&tess_regexp_call_budget, 125506, 1, INT_MAX,
							PGC_USERSET, TESS_GUC_SYNC, NULL, NULL, NULL);

	/*
	 * Every tessera.* setting is defined now (tessera.enable by the bridge,
	 * the rest above), so each took the value given for it before this
	 * module loaded; a name no module defines is removed with a WARNING, and
	 * a new one is refused from now on.
	 */
	MarkGUCPrefixReserved("tessera");
}

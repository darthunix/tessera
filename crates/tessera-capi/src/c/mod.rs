//! The C entry points, declared in `include/tessera/kernels.h`,
//! `include/tessera/decimal.h`, `include/tessera/calendar.h`,
//! `include/tessera/text.h`,
//! `include/tessera/table.h`,
//! `include/tessera/spill.h` and `include/tessera/sort.h`.
//!
//! Every entry point takes its inputs as the C structures of the batch
//! contract ([`DatumColumn`], [`Mask`]), runs a kernel under a panic guard,
//! and returns a [`Code`] that it also stores in the caller's [`Status`].
//! The rules of the boundary are in the crate documentation; the C-side
//! contract, in `docs/kernels.md`.

mod args;
mod calendar;
mod cast;
mod column;
mod count;
mod decimal;
mod float;
mod int;
mod mask;
mod pieces;
mod regex;
mod set;
mod shared_spill;
mod sort;
mod source;
mod spill;
mod spill_group;
mod spill_join;
mod spill_set;
mod spill_shared;
mod spill_sort;
mod status;
mod table;
mod text;
mod varlena;

pub use calendar::{
    CalendarArg, tess_date_add_interval, tess_date_arith, tess_date_extract,
    tess_date_timestamp_filter, tess_date_to_timestamp, tess_timestamp_add_interval,
    tess_timestamp_extract, tess_timestamp_to_date, tess_timestamp_trunc,
    tess_timestamp_trunc_local,
};
pub use cast::{tess_int4_to_int8, tess_int8_to_int4};
pub use column::{BytesColumn, DatumColumn};
pub use count::tess_count;
pub use decimal::{
    DecimalArg, DecimalExtreme, DecimalSum, tess_decimal_compute, tess_decimal_extreme,
    tess_decimal_filter, tess_decimal_read, tess_decimal_read_datum, tess_decimal_sum,
    tess_decimal_to_int4, tess_decimal_to_int8, tess_decimal_write, tess_decimal_write_datum,
};
pub use float::{FloatArg, tess_float_arith, tess_float_cast, tess_float_compare};
pub use int::{
    tess_int2_arith_columns, tess_int2_arith_scalar, tess_int2_arith_scalar_left,
    tess_int4_arith_columns, tess_int4_arith_scalar, tess_int4_arith_scalar_left,
    tess_int4_compare_columns, tess_int4_filter, tess_int4_hash, tess_int4_hash_next,
    tess_int4_max, tess_int4_min, tess_int4_sum, tess_int8_arith_columns, tess_int8_arith_scalar,
    tess_int8_arith_scalar_left, tess_int8_compare_columns, tess_int8_filter, tess_int8_hash,
    tess_int8_hash_next, tess_int8_max, tess_int8_min, tess_kernels_abi_version,
    tess_kernels_probe, tess_kernels_test_panic,
};
pub use mask::Mask;
pub use regex::{
    REGEX_CASE_INSENSITIVE, REGEX_CASES_MAX, REGEX_CLASS_ROWS_MAX, REGEX_CLASSES,
    REGEX_CLASSES_ASCII, RegexCollation, TessRegex, tess_regex_compile, tess_regex_compile_filter,
    tess_regex_free, tess_text_regexp_filter, tess_text_regexp_find, tess_text_regexp_find_from,
    tess_text_regexp_match, tess_text_regexp_write, tess_text_regexp_write_from,
};
pub use set::{tess_int4_in_set, tess_int8_in_set};
pub use shared_spill::{
    SpillWeights, tess_bloom_add_atomic, tess_round_step, tess_table_spill_add_bytes,
    tess_table_spill_evict, tess_table_spill_evictions, tess_table_spill_flags,
    tess_table_spill_init, tess_table_spill_partitions, tess_table_spill_records,
    tess_table_spill_split, tess_table_spill_splits, tess_table_spill_start,
    tess_table_spill_take_alone, tess_table_spill_take_file, tess_table_spill_words,
};
/// The `TESS_SORT_*` flags of a sort key.
pub mod sort_flags {
    pub use super::sort::{DESCENDING, NULLABLE, NULLS_FIRST};
}
pub use sort::{
    CSortKey, tess_sort, tess_sort_item_words, tess_sort_items, tess_sort_key_lanes,
    tess_sort_layout, tess_sort_merge, tess_sort_run_words, tess_sort_top_candidates,
    tess_sort_top_push,
};
pub use spill::{
    SpillHeader, SpillLevel, SpillPlan, SpillShape, tess_spill_columns_append,
    tess_spill_columns_append_partitioned, tess_spill_columns_check, tess_spill_columns_init,
    tess_spill_columns_layout, tess_spill_columns_pack, tess_spill_columns_pair,
    tess_spill_columns_shape, tess_spill_columns_unpack, tess_spill_columns_window,
    tess_spill_expected, tess_spill_header_read, tess_spill_header_size, tess_spill_header_write,
    tess_spill_pack, tess_spill_plan, tess_spill_unpack, value_ends,
};
pub use spill_group::{
    GROUP_ACTION_BELOW_OFFSET, GROUP_ACTION_SIZE, GROUP_ADD_CHUNK, GROUP_BELOW_SHIFT_OFFSET,
    GROUP_BELOW_SIZE, GROUP_DONE, GROUP_EMIT, GROUP_EVENT_ROWS_OFFSET, GROUP_EVENT_SIZE,
    GROUP_FLUSH, GROUP_FULL, GROUP_GROWN, GROUP_HOST_NDISK_OFFSET, GROUP_HOST_SIZE, GROUP_INNER,
    GROUP_INPUT_END, GROUP_LEVEL_DONE, GROUP_MACHINE_SIZE, GROUP_MADE, GROUP_MERGE, GROUP_NEXT,
    GROUP_PARAMS_SIZE, GROUP_PARAMS_SPLIT_ROOM_OFFSET, GROUP_PARTIAL, GROUP_SENT, GROUP_SPILL,
    GROUP_SPLIT, GROUP_START, GROUP_WEIGH, GROUP_WEIGHED, GROUP_WRITE, GroupAction, GroupBelow,
    GroupEvent, GroupHost, GroupParams, ROWS_ACTION_SIZE, ROWS_ACTION_TABLE_OFFSET, ROWS_DONE,
    ROWS_EVENT_SIZE, ROWS_FREEZE, ROWS_GROWN, ROWS_HOST_SIZE, ROWS_LEVEL_DONE, ROWS_MACHINE_SIZE,
    ROWS_NEXT, ROWS_PARAMS_LEAST_OFFSET, ROWS_PARAMS_SIZE, ROWS_READ, ROWS_WRITTEN, RowsAction,
    RowsEvent, RowsHost, RowsParams, RowsTable, tess_group_below, tess_group_init,
    tess_group_layout, tess_group_step, tess_rows_init, tess_rows_layout, tess_rows_read,
    tess_rows_step,
};
pub use spill_join::{
    JOIN_ACTION_BELOW_OFFSET, JOIN_ACTION_OUTER_LEN_OFFSET, JOIN_ACTION_PLAN_OFFSET,
    JOIN_ACTION_SIZE, JOIN_ADD_CHUNK, JOIN_BELOW_SHIFT_OFFSET, JOIN_BELOW_SIZE, JOIN_BLOCK,
    JOIN_BUILD_END, JOIN_CARRY, JOIN_DEMOTE, JOIN_DONE, JOIN_EVENT_LEN_OFFSET,
    JOIN_EVENT_MEMORY_OFFSET, JOIN_EVENT_SIZE, JOIN_EVICT, JOIN_FILE_END, JOIN_FINAL_PASS,
    JOIN_FLUSH, JOIN_FULL, JOIN_GROWN, JOIN_HOLD, JOIN_HOST_NROUTES_OFFSET, JOIN_HOST_SIZE,
    JOIN_INNER, JOIN_LEVEL_DONE, JOIN_LOAD, JOIN_MACHINE_SIZE, JOIN_MADE, JOIN_NEXT,
    JOIN_NEXT_PIECE, JOIN_OPEN, JOIN_OUTER_END, JOIN_PARAMS_SIZE, JOIN_PARAMS_TAIL_OFFSET,
    JOIN_PASS_END, JOIN_PIECE, JOIN_RELEASE, JOIN_SENT, JOIN_SPLIT, JOIN_START, JOIN_TABLE_END,
    JOIN_TAIL, JOIN_TAIL_END, JOIN_TAKE, JoinAction, JoinBelow, JoinEvent, JoinHost, JoinParams,
    tess_join_below, tess_join_given, tess_join_init, tess_join_layout, tess_join_step,
};
pub use spill_set::{
    READ_BLOCK, READ_EMPTY, READ_END, READ_FOUND, READ_HEADER, READ_PAGE, READ_READY, REGION_BODY,
    REGION_BUFFER, REGION_LIST, REGION_SCRATCH, STEP_AGAIN, STEP_DONE, STEP_LIST, STEP_SCRATCH,
    SpillList, SpillRange, SpillReadStep, SpillStep, tess_spill_reader_body,
    tess_spill_reader_file, tess_spill_reader_next, tess_spill_reader_open, tess_spill_reader_seek,
    tess_spill_set_drop, tess_spill_set_finish, tess_spill_set_init, tess_spill_set_layout,
    tess_spill_set_stats, tess_spill_set_write, tess_spill_set_written,
};
pub use spill_shared::{
    SHARED_ACTION_SIZE, SHARED_ALONE, SHARED_ARRIVE_AND_DETACH, SHARED_ARRIVE_AND_WAIT,
    SHARED_ARRIVED, SHARED_ATTACH, SHARED_ATTACHED, SHARED_BATCH, SHARED_BUILD, SHARED_DEMOTE,
    SHARED_DETACH, SHARED_DONE, SHARED_EVENT_BYTES_OFFSET, SHARED_EVENT_SIZE, SHARED_FINISHED,
    SHARED_FLUSH_END, SHARED_FREE, SHARED_HOST_NRESIDENT_OFFSET, SHARED_HOST_SIZE, SHARED_KEEP,
    SHARED_LEFT, SHARED_LINK, SHARED_MACHINE_SIZE, SHARED_NEXT, SHARED_NOTHING, SHARED_OUTER,
    SHARED_PARAMS_PER_CHECK_OFFSET, SHARED_PARAMS_SIZE, SHARED_PLANNED, SHARED_PROBE, SHARED_ROUND,
    SHARED_SEND, SHARED_SENT, SHARED_SIZE, SHARED_SPLIT, SHARED_SWITCH, SHARED_VISIT,
    SHARED_VISITED, SHARED_WALKED, SHARED_WEIGH, SHARED_WEIGHED, SHARED_WRITE, SharedBuildAction,
    SharedBuildEvent, SharedBuildHost, SharedBuildParams, tess_shared_build_init,
    tess_shared_build_layout, tess_shared_build_step, tess_shared_build_stop,
};
pub use spill_sort::{
    RUNS_ACTION_PLACE_OFFSET, RUNS_ACTION_SIZE, RUNS_BLOCKS_SIZE, RUNS_DONE,
    RUNS_EVENT_LIMIT_OFFSET, RUNS_EVENT_SIZE, RUNS_GROWN, RUNS_INPUT_END, RUNS_KEEP,
    RUNS_MACHINE_SIZE, RUNS_MERGE, RUNS_NEXT, RUNS_PARAMS_BACKWARD_OFFSET, RUNS_PARAMS_SIZE,
    RUNS_PASS, RUNS_PASS_END, RUNS_READ, RUNS_RESCAN, RUNS_RUN, RunsAction, RunsBlocks, RunsEvent,
    RunsParams, RunsPlace, tess_runs_init, tess_runs_layout, tess_runs_step,
};
pub use status::{Code, MESSAGE_SIZE, Status};
pub use table::{
    PASS_STATE_WORDS, TableKey, TableKeys, TableRecord, TableRef, TableStats, TableSumArg,
    tess_bloom_add, tess_bloom_probe, tess_bloom_shared_init, tess_bloom_shared_probe,
    tess_bloom_shared_ready, tess_bloom_shared_words, tess_build_add_duplicates,
    tess_build_counters_init, tess_build_report, tess_build_step, tess_build_stop,
    tess_build_stopped, tess_build_take_chunk, tess_build_totals, tess_counts_add_counters,
    tess_counts_add_twice, tess_counts_counters_bytes, tess_counts_probe_counters,
    tess_counts_probe_twice, tess_counts_twice_words, tess_table_accumulate,
    tess_table_accumulate_extremes, tess_table_accumulate_sums, tess_table_append,
    tess_table_append_columns, tess_table_append_partitioned_columns, tess_table_bloom,
    tess_table_bloom_words, tess_table_bloom_words_within, tess_table_chunk_init,
    tess_table_chunk_used, tess_table_clear_key, tess_table_combine, tess_table_create,
    tess_table_find_or_insert, tess_table_find_or_insert_partitioned, tess_table_fingerprint,
    tess_table_format_version, tess_table_gather, tess_table_gather_key,
    tess_table_gather_scattered, tess_table_gather_words, tess_table_layout, tess_table_link,
    tess_table_link_grouped, tess_table_mark, tess_table_mark_words, tess_table_next_in_group,
    tess_table_next_match, tess_table_next_unmarked, tess_table_payloads, tess_table_probe,
    tess_table_record, tess_table_record_size, tess_table_regrow, tess_table_scan, tess_table_size,
    tess_table_split, tess_table_stats, tess_table_try_build_bloom,
};
pub use text::{
    TextArg, tess_text_compare, tess_text_lengths, tess_text_like, tess_text_pieces,
    tess_text_sort_words, tess_text_starts_with,
};

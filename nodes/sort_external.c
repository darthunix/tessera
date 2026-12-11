/*
 * TessSort past work_mem: sorted runs written to files and merged, pass
 * after pass, into the output. See "External sort" in docs/nodes.md.
 */
#include "postgres.h"

#include "catalog/pg_collation_d.h"
#include "commands/explain_format.h"
#include "executor/executor.h"
#include "miscadmin.h"
#include "lib/binaryheap.h"
#include "utils/builtins.h"
#include "utils/datum.h"
#include "utils/lsyscache.h"
#include "utils/ruleutils.h"

#include "tessera/plan.h"
#include "tessera/runtime.h"

#include "internal.h"
#include "sort_node.h"

/* The words of a run's chunk of columns: NULL bits, the columns, the item's words. */
int
sort_run_words(TessSortState *state)
{
	return state->ncolumns + state->ext_words;
}

/* The set runs are written into ends its writes; its runs can be read. */
void
sort_set_finish(TessSortState *state)
{
	if (state->writing == NULL)
		return;
	tess_spill_finish(state->writing->file);
	state->writing->finished = true;
	state->writing = NULL;
}

/* The bytes of a run's chunk of columns: block_rows rows of the run's words. */
static Size
run_chunk_len(TessSortState *state)
{
	return TESS_SPILL_COLUMNS_HEADER + sizeof(uint64) * (Size) state->block_rows *
		(tess_spill_columns_null_lanes(sort_run_words(state)) + sort_run_words(state));
}

/* A run of no blocks yet, at the place the runs' machine gave it. */
static SortRun *
run_create(TessSortState *state, const TessRunsPlace *place)
{
	MemoryContext context = state->css.ss.ps.state->es_query_cxt;
	SortRun    *run = MemoryContextAllocZero(context, sizeof(SortRun));

	if (place->create)
	{
		TessSpillConfig config = TESS_STRUCT_INITIALIZER(TessSpillConfig);
		RunSet	   *set = MemoryContextAllocZero(context, sizeof(RunSet));

		config.parent_context = context;
		config.kernels = state->kernels;
		config.npartitions = SORT_SET_RUNS;
		config.level = 0;
		config.fingerprint = ((uint64) state->ncolumns << 32) | (uint64) state->ext_words;
		config.max_chunk = run_chunk_len(state);
		config.buffer_len = TESS_SPILL_BUFFER_LEN(TESS_NODE_WORK_LIMIT(state));
		sort_set_finish(state);
		set->file = tess_spill_create(&config);
		state->writing = set;
	}
	/* A set's runs one after another, as many as its file has partitions. */
	if (state->writing == NULL || place->partition != (uint32) state->writing->used ||
		place->partition >= SORT_SET_RUNS)
		elog(ERROR, "TessSort run placed at partition %u of a set of %d",
			 place->partition, state->writing == NULL ? -1 : state->writing->used);
	run->set = state->writing;
	run->partition = state->writing->used++;
	run->set->alive++;
	if (state->nruns == state->run_slots)
	{
		state->run_slots = Max(state->run_slots * 2, 8);
		state->runs = state->runs == NULL ?
			MemoryContextAlloc(context, sizeof(SortRun *) * state->run_slots) :
			repalloc(state->runs, sizeof(SortRun *) * state->run_slots);
	}
	return run;
}

/* Forget a run; its set goes with its last run. */
static void
run_free(SortRun *run)
{
	RunSet	   *set = run->set;

	tess_spill_drop(set->file, run->partition);
	if (--set->alive == 0 && set->finished)
	{
		tess_spill_free(set->file);
		pfree(set);
	}
	if (run->positions != NULL)
	{
		pfree(run->positions);
		pfree(run->block_rows);
		pfree(run->block_first);
	}
	pfree(run);
}

static void
writer_start(TessSortState *state, RunWriter *writer, SortRun *run)
{
	MemoryContext context = state->css.ss.ps.state->es_query_cxt;

	writer->run = run;
	tess_columns_writer_init(&writer->columns, state->kernels, context, run_chunk_len(state),
							 sort_run_words(state), state->ncolumns,
							 state->rows_config.typbyvals, state->rows_config.typlens,
							 state->block_values);
	writer->datums = MemoryContextAllocZero(context,
											sizeof(TessDatumColumn) * Max(state->ncolumns, 1));
	for (int column = 0; column < state->ncolumns; column++)
		writer->datums[column].struct_size = sizeof(TessDatumColumn);
}

/* Write the block pair the writer holds, numbered as the run's block it makes. */
static void
writer_flush(TessSortState *state, RunWriter *writer)
{
	SortRun    *run = writer->run;
	uint32		rows = tess_columns_writer_rows(&writer->columns);
	TessSpillPosition position;

	if (rows == 0)
		return;
	if (run->nblocks == run->slots)
	{
		MemoryContext context = state->css.ss.ps.state->es_query_cxt;

		run->slots = Max(run->slots * 2, 16);
		run->positions = run->positions == NULL ?
			MemoryContextAlloc(context, sizeof(TessSpillPosition) * run->slots) :
			repalloc(run->positions, sizeof(TessSpillPosition) * run->slots);
		run->block_rows = run->block_rows == NULL ?
			MemoryContextAlloc(context, sizeof(uint32) * run->slots) :
			repalloc(run->block_rows, sizeof(uint32) * run->slots);
		run->block_first = run->block_first == NULL ?
			MemoryContextAlloc(context, sizeof(uint64) * run->slots) :
			repalloc(run->block_first, sizeof(uint64) * run->slots);
	}
	state->disk_bytes += tess_columns_writer_write(&writer->columns, run->set->file,
												   run->partition, (uint32) run->nblocks,
												   &position);
	run->positions[run->nblocks] = position;
	run->block_rows[run->nblocks] = rows;
	run->block_first[run->nblocks] = run->rows;
	run->rows += rows;
	run->nblocks++;
}

static void
writer_finish(TessSortState *state, RunWriter *writer)
{
	writer_flush(state, writer);
	tess_columns_writer_free(&writer->columns);
	pfree(writer->datums);
	state->runs[state->nruns++] = writer->run;
	state->runs_written++;
}

/*
 * Append n rows (up to SORT_ROWS) to the run: column c of row r is
 * values[c][r] unless isnull[c][r], and its item's words are at keys[r].
 * The writer appends the columns, a by-reference value copied into the
 * block's values, and the keys' words follow; a block fills with rows or
 * values, and a row's values larger than the block's room grow it.
 */
static void
writer_add(TessSortState *state, RunWriter *writer, int n, Datum *const *values,
		   bool *const *isnull, const uint64 *const *keys)
{
	uint64		word = n == 64 ? ~UINT64CONST(0) : (UINT64CONST(1) << n) - 1;
	TessRowMask rows = {n, &word};
	int			row = 0;

	Assert(n <= SORT_ROWS);
	for (int column = 0; column < state->ncolumns; column++)
	{
		writer->datums[column].values = values[column];
		writer->datums[column].isnull = isnull[column];
		writer->datums[column].nrows = n;
	}
	for (;;)
	{
		uint32		first = tess_columns_writer_rows(&writer->columns);
		int			appended = tess_columns_writer_add(&writer->columns, writer->datums, &rows);

		for (int word_at = 0; word_at < state->ext_words; word_at++)
		{
			uint64	   *lane = tess_spill_columns_word(writer->columns.chunk,
													   state->ncolumns + word_at) + first;

			for (int at = 0; at < appended; at++)
				lane[at] = keys[row + at][word_at];
		}
		row += appended;
		if (row == n)
			break;
		/* The block is full of rows or values: it goes, and the rest follow. */
		writer_flush(state, writer);
	}
}

/*
 * The rows in memory go to a run at place, sorted, and memory is freed
 * for the next: their items with every key's bit for NULL, the reference
 * in the last word's low bits left out of the run's lanes.
 */
void
sort_spill_run(TessSortState *state, const TessRunsPlace *place)
{
	uint64		count = tess_rows_count(state->rows);
	uint32	   *refs;
	uint64	   *items;
	int			words;
	RunWriter	writer;
	Datum	  **values = state->values;
	bool	  **nulls = state->isnull;
	const uint64 *keys[SORT_ROWS];
	uint64		copies[SORT_ROWS][TESS_SORT_MAX_ITEM_WORDS];

	if (count == 0)
		return;
	refs = MemoryContextAllocExtended(state->css.ss.ps.state->es_query_cxt,
									  mul_size(sizeof(uint32), count), MCXT_ALLOC_HUGE);
	items = tess_rows_sort_items(state->rows, state->ext_keys, refs, &words);
	if (words != state->item_words)
		elog(ERROR, "TessSort items of %d words, not %d", words, state->item_words);
	if (state->generic >= 0)
		sort_ties(state, &items, words, refs, count, false);
	sort_note_memory(state, mul_size(count, sizeof(uint32) + sizeof(uint64) * words));
	writer_start(state, &writer, run_create(state, place));
	for (uint64 first = 0; first < count; first += SORT_ROWS)
	{
		int			n = (int) Min((uint64) SORT_ROWS, count - first);
		uint64		bits[1] = {n == 64 ? ~UINT64CONST(0) : (UINT64CONST(1) << n) - 1};
		TessRowMask mask = {n, bits};

		tess_rows_gather_columns(state->rows, &refs[first], &mask, values, nulls);
		/* The reference left out: its word dropped, or its bits zeroed in a copy. */
		for (int row = 0; row < n; row++)
		{
			const uint64 *item = &items[(first + row) * words];

			if (state->ext_words < words)
			{
				keys[row] = item;
				continue;
			}
			memcpy(copies[row], item, sizeof(uint64) * words);
			copies[row][words - 1] &= ~UINT64CONST(0xFFFFFFFF);
			keys[row] = copies[row];
		}
		writer_add(state, &writer, n, values, nulls, keys);
		tess_loop_turn("run write");
	}
	writer_finish(state, &writer);
	pfree(items);
	pfree(refs);
	tess_rows_reset(state->rows);
}

/*
 * What an external sort would take: the keys of every run's items, each
 * with its bit for NULL, so that every run's items have one width, and
 * the blocks' size.
 */
void
sort_plan_external(TessSortState *state)
{
	TessStatus	status = TESS_STRUCT_INITIALIZER(TessStatus);
	TessRunsBlocks blocks;
	Size		row_bytes;

	for (int key = 0; key < state->nkernel; key++)
	{
		state->ext_keys[key] = state->keys[key];
		state->ext_keys[key].flags |= TESS_SORT_NULLABLE;
	}
	tess_status_check(state->kernels->sort_item_words(state->nkernel, state->ext_keys,
													  &state->item_words, &status),
					  &status);
	/*
	 * A run keeps its items' words without the reference: the last word
	 * goes when it holds no key's bits, as an int4 key's 33 bits leave it,
	 * and the merge compares one word, not two.
	 */
	tess_status_check(state->kernels->sort_run_words(state->nkernel, state->ext_keys,
													 &state->ext_words, &status),
					  &status);
	/*
	 * The blocks and the runs a merge reads are the runs' machine's: a
	 * block of a 128th of work_mem, so that a work_mem of 4 MB merges 64
	 * runs at once.
	 */
	row_bytes = sizeof(uint64) *
		(tess_spill_columns_null_lanes(sort_run_words(state)) + sort_run_words(state));
	state->runs_params = (TessRunsParams) {
		.limit = TESS_NODE_WORK_LIMIT(state),
		.row = row_bytes,
		.item = sizeof(uint32) + sizeof(uint64) * (Size) state->item_words,
		.chunk = state->rows_config.chunk_len,
		.set_runs = SORT_SET_RUNS,
		.max_merge = TESS_SORT_MAX_MERGE_RUNS,
		.batch_rows = SORT_ROWS,
		.backward = (state->eflags & EXEC_FLAG_BACKWARD) != 0,
	};
	tess_status_check(state->kernels->runs_init(&state->runs_machine, &state->runs_params,
											   &blocks, &status),
					  &status);
	state->block_rows = blocks.rows;
	state->block_values = blocks.values;
}

/* A new input: the runs' machine before it. */
void
sort_runs_begin(TessSortState *state)
{
	TessStatus	status = TESS_STRUCT_INITIALIZER(TessStatus);
	TessRunsBlocks blocks;

	tess_status_check(state->kernels->runs_init(&state->runs_machine, &state->runs_params,
											   &blocks, &status),
					  &status);
}

/* Step the runs' machine with event. */
TessRunsAction
sort_runs_step(TessSortState *state, TessRunsEvent event)
{
	TessStatus	status = TESS_STRUCT_INITIALIZER(TessStatus);
	TessRunsAction action;

	tess_status_check(state->kernels->runs_step(&state->runs_machine, &event, &action, &status),
					  &status);
	return action;
}

/* Blocks rows put out may point into, freed now that those rows are done with. */
static void
free_retired(TessSortState *state)
{
	foreach_ptr(void, block, state->retired)
		pfree(block);
	list_free(state->retired);
	state->retired = NIL;
}

/* The input's block pair, its buffers retired: rows given out may point into it. */
static void
input_retire(TessSortState *state, MergeInput *input)
{
	MemoryContext old = MemoryContextSwitchTo(state->css.ss.ps.state->es_query_cxt);
	void	   *chunk;
	char	   *values;

	tess_columns_reader_detach(&input->columns, &chunk, &values);
	if (values != NULL)
		state->retired = lappend(state->retired, values);
	if (chunk != NULL)
		state->retired = lappend(state->retired, chunk);
	MemoryContextSwitchTo(old);
}

/*
 * The run's block pair numbered block into the input, read and checked as
 * written, its rows the run's record of them; an end of the file before it
 * is damaged data.
 */
static void
input_read(TessSortState *state, MergeInput *input, int block)
{
	input_retire(state, input);
	if (!tess_columns_reader_load(&input->columns, input->reader, (uint32) block,
								  input->run->block_rows[block]))
		ereport(ERROR,
				errcode(ERRCODE_DATA_CORRUPTED),
				errmsg("TessSort run lost its pair %d", block));
	input->rows = input->columns.rows;
	input->place = 0;
}

/* The input's next block pair, or false at the run's end; its last one retires. */
static bool
input_load(TessSortState *state, MergeInput *input)
{
	input_retire(state, input);
	input->rows = 0;
	input->place = 0;
	if (input->block >= input->run->nblocks)
		return false;
	input_read(state, input, input->block);
	input->block++;
	return true;
}

/* A reader of the run's block pairs, at none yet. */
static void
input_init(TessSortState *state, MergeInput *input, SortRun *run)
{
	memset(input, 0, sizeof(MergeInput));
	input->run = run;
	tess_columns_reader_init(&input->columns, state->kernels,
							 state->css.ss.ps.state->es_query_cxt, sort_run_words(state),
							 state->ncolumns, state->rows_config.typbyvals,
							 state->rows_config.typlens);
}

static void
input_open(TessSortState *state, MergeInput *input, SortRun *run)
{
	input_init(state, input, run);
	input->reader = tess_spill_open(run->set->file, 0, run->partition);
	if (input->reader == NULL && run->nblocks > 0)
		ereport(ERROR,
				errcode(ERRCODE_DATA_CORRUPTED),
				errmsg("TessSort lost a run"));
	if (input->reader != NULL)
		(void) input_load(state, input);
}

static void
input_close(MergeInput *input)
{
	if (input->reader != NULL)
		tess_spill_close(input->reader);
	tess_columns_reader_free(&input->columns);
	memset(input, 0, sizeof(MergeInput));
}

/* Row place of the input's block into the columns' arrays at out, and its item's words. */
static void
input_take(TessSortState *state, MergeInput *input, uint32 place, int out,
		   Datum *const *values, bool *const *isnull, uint64 *keys)
{
	const bool *typbyvals = state->rows_config.typbyvals;
	void	   *chunk = input->columns.chunk;
	const char *block_values = input->columns.values;
	Size		capacity = tess_spill_columns_capacity(chunk);
	const uint64 *nulls = tess_spill_columns_lane(chunk, 0) + place;
	const uint64 *words = tess_spill_columns_word(chunk, 0) + place;

	for (int column = 0; column < state->ncolumns; column++)
	{
		uint64		word = words[capacity * column];

		isnull[column][out] = tess_spill_columns_is_null(nulls[capacity * tess_spill_columns_null_lane(column)], column);
		if (isnull[column][out])
			values[column][out] = (Datum) 0;
		else if (typbyvals[column])
			values[column][out] = (Datum) word;
		else
		{
			/* Checked whole when the block was loaded. */
			Assert(tess_spill_value_in(block_values, input->columns.values_used, word) != NULL);
			values[column][out] = PointerGetDatum(block_values + tess_spill_value_byte(word));
		}
	}
	if (keys != NULL)
		for (int word = 0; word < state->ext_words; word++)
			keys[word] = words[capacity * (state->ncolumns + word)];
}

/* Column `column` of the input's row place, as input_take reads it. */
static inline Datum
input_value(MergeInput *input, int column, bool *isnull)
{
	return tess_columns_reader_datum(&input->columns, column, input->place, isnull);
}

/*
 * The order of two inputs' next rows for a merge of a generic key: their
 * items' words, then the comparisons of the keys from the first generic
 * one on; the binary heap keeps the greatest first, so the result is
 * reversed.
 */
static int
compare_inputs(bh_node_type a, bh_node_type b, void *arg)
{
	TessSortState *state = arg;
	MergeInput *left = &state->merging[DatumGetInt32(a)];
	MergeInput *right = &state->merging[DatumGetInt32(b)];
	Size		left_capacity = tess_spill_columns_capacity(left->columns.chunk);
	Size		right_capacity = tess_spill_columns_capacity(right->columns.chunk);
	const uint64 *left_words = tess_spill_columns_word(left->columns.chunk, state->ncolumns);
	const uint64 *right_words = tess_spill_columns_word(right->columns.chunk, state->ncolumns);

	for (int word = 0; word < state->ext_words; word++)
	{
		uint64		x = left_words[left_capacity * word + left->place];
		uint64		y = right_words[right_capacity * word + right->place];

		if (x != y)
			return x < y ? 1 : -1;
	}
	for (int key = state->generic; key < state->nkeys; key++)
	{
		int			column = state->key_columns[key];
		bool		left_null;
		bool		right_null;
		Datum		x = input_value(left, column, &left_null);
		Datum		y = input_value(right, column, &right_null);
		int			result = ApplySortComparator(x, left_null, y, right_null,
												 &state->ssup[key]);

		if (result != 0)
			return -result;
	}
	return 0;
}

/*
 * merge_rows for a generic key: the kernels' merge compares words only,
 * so the inputs' next rows are kept in a binary heap by compare_inputs,
 * which is made anew at every call.
 */
static int
merge_rows_generic(TessSortState *state, MergeInput *inputs, int ninputs, int max,
				   Datum *const *values, bool *const *isnull,
				   uint64 (*keys)[TESS_SORT_MAX_ITEM_WORDS])
{
	binaryheap *heap;
	int			taken = 0;

	if (state->merge_heap == NULL || state->merge_heap->bh_space < ninputs)
	{
		MemoryContext old = MemoryContextSwitchTo(state->css.ss.ps.state->es_query_cxt);

		if (state->merge_heap != NULL)
			binaryheap_free(state->merge_heap);
		state->merge_heap = binaryheap_allocate(ninputs, compare_inputs, state);
		MemoryContextSwitchTo(old);
	}
	heap = state->merge_heap;
	binaryheap_reset(heap);
	state->merging = inputs;
	for (int input = 0; input < ninputs; input++)
	{
		MergeInput *in = &inputs[input];

		if (in->place == in->rows && in->reader != NULL)
			(void) input_load(state, in);
		if (in->place < in->rows)
			binaryheap_add_unordered(heap, Int32GetDatum(input));
	}
	binaryheap_build(heap);
	while (taken < max && !binaryheap_empty(heap))
	{
		int			input = DatumGetInt32(binaryheap_first(heap));
		MergeInput *in = &inputs[input];

		input_take(state, in, in->place++, taken, values, isnull,
				   keys == NULL ? NULL : keys[taken]);
		taken++;
		/* A block given out whole: the next one of the run, if any. */
		if (in->place == in->rows &&
			(in->reader == NULL || !input_load(state, in)))
			(void) binaryheap_remove_first(heap);
		else
			binaryheap_replace_first(heap, Int32GetDatum(input));
	}
	return taken;
}

/*
 * Up to max rows in order from the inputs into the columns' arrays, and
 * their items' words when keys is not NULL; 0 once every input is done.
 */
static int
merge_rows(TessSortState *state, MergeInput *inputs, int ninputs, uint32 *tree, int max,
		   Datum *const *values, bool *const *isnull,
		   uint64 (*keys)[TESS_SORT_MAX_ITEM_WORDS])
{
	const uint64 *lanes[TESS_SORT_MAX_MERGE_RUNS * TESS_SORT_MAX_ITEM_WORDS];
	uint32		left[TESS_SORT_MAX_MERGE_RUNS];
	bool		more[TESS_SORT_MAX_MERGE_RUNS];
	uint32		order[SORT_ROWS];
	int			taken = 0;

	free_retired(state);
	if (state->generic >= 0)
		return merge_rows_generic(state, inputs, ninputs, max, values, isnull, keys);
	while (taken < max)
	{
		TessStatus	status = TESS_STRUCT_INITIALIZER(TessStatus);
		int			count;
		int			refill;

		for (int input = 0; input < ninputs; input++)
		{
			MergeInput *in = &inputs[input];

			/* A block given out whole: the next one of the run. */
			if (in->place == in->rows && in->reader != NULL)
				(void) input_load(state, in);
			left[input] = in->rows - in->place;
			more[input] = in->reader != NULL && in->block < in->run->nblocks;
			for (int word = 0; word < state->ext_words; word++)
				lanes[input * state->ext_words + word] = left[input] == 0 ? NULL :
					tess_spill_columns_word(in->columns.chunk, state->ncolumns + word) + in->place;
		}
		tess_status_check(state->kernels->sort_merge(ninputs, state->ext_words, lanes, left, more,
													 tree, order, max - taken, &count, &refill,
													 &status),
						  &status);
		for (int row = 0; row < count; row++)
		{
			MergeInput *in = &inputs[order[row]];

			input_take(state, in, in->place++, taken + row, values, isnull,
					   keys == NULL ? NULL : keys[taken + row]);
		}
		taken += count;
		if (count == 0 && refill < 0)
			break;
	}
	return taken;
}

/* Merge count runs into one run, and free them. */
static void
merge_pass(TessSortState *state, SortRun **runs, int count, RunWriter *writer)
{
	MergeInput *inputs = palloc0_array(MergeInput, count);
	Datum	  **values = state->values;
	bool	  **nulls = state->isnull;
	uint64		keys[SORT_ROWS][TESS_SORT_MAX_ITEM_WORDS];
	const uint64 *pointers[SORT_ROWS];
	uint32		tree[TESS_SORT_MERGE_STATE_WORDS] = {0};

	for (int row = 0; row < SORT_ROWS; row++)
		pointers[row] = keys[row];
	for (int input = 0; input < count; input++)
		input_open(state, &inputs[input], runs[input]);
	for (;;)
	{
		int			n = merge_rows(state, inputs, count, tree, SORT_ROWS, values, nulls, keys);

		if (n == 0)
			break;
		writer_add(state, writer, n, values, nulls, pointers);
		tess_loop_turn("merge rows");
	}
	free_retired(state);
	for (int input = 0; input < count; input++)
	{
		input_close(&inputs[input]);
		run_free(runs[input]);
	}
	pfree(inputs);
}

/*
 * After the input: the runs merge, pass after pass, as the runs' machine
 * says from action on, into longer runs until one merge takes them all;
 * for a scan backward, into one run, read by blocks. Then the last
 * merge's inputs open.
 */
void
sort_merge_runs(TessSortState *state, TessRunsAction action)
{
	SortRun   **pass = NULL;
	int			npass = 0;

	for (;; action = sort_runs_step(state, (TessRunsEvent) {.kind = TESS_RUNS_NEXT}))
	{
		RunWriter	writer;

		tess_loop_turn("merge steps");
		switch (action.kind)
		{
			case TESS_RUNS_PASS:
				sort_set_finish(state);
				npass = state->nruns;
				pass = palloc_array(SortRun *, Max(npass, 1));
				memcpy(pass, state->runs, sizeof(SortRun *) * npass);
				state->nruns = 0;
				continue;
			case TESS_RUNS_MERGE:
				if (pass == NULL || action.count > (uint32) npass ||
					action.first > (uint32) npass - action.count ||
					action.count > TESS_SORT_MAX_MERGE_RUNS)
					elog(ERROR, "TessSort merges runs %u to %u of %d",
						 action.first, action.first + action.count, npass);
				writer_start(state, &writer, run_create(state, &action.place));
				merge_pass(state, &pass[action.first], (int) action.count, &writer);
				writer_finish(state, &writer);
				continue;
			case TESS_RUNS_KEEP:
				if (pass == NULL || action.first >= (uint32) npass)
					elog(ERROR, "TessSort keeps run %u of %d", action.first, npass);
				state->runs[state->nruns++] = pass[action.first];
				continue;
			case TESS_RUNS_PASS_END:
				if (pass != NULL)
					pfree(pass);
				pass = NULL;
				state->merge_passes++;
				continue;
			case TESS_RUNS_READ:
				break;
			default:
				elog(ERROR, "TessSort runs' action %u after the input", action.kind);
		}
		break;
	}
	sort_set_finish(state);
	if ((int) action.runs != state->nruns ||
		(action.runs > 1 && action.runs > TESS_SORT_MAX_MERGE_RUNS))
		elog(ERROR, "TessSort reads %u runs of %d", action.runs, state->nruns);
	state->single = state->nruns == 1;
	if (state->single)
	{
		input_init(state, &state->shown, state->runs[0]);
		state->shown.reader = tess_spill_open(state->runs[0]->set->file, 0,
											  state->runs[0]->partition);
		state->shown.block = -1;
		return;
	}
	state->merge_state[0] = 0;
	state->ninputs = state->nruns;
	state->inputs = MemoryContextAllocZero(state->css.ss.ps.state->es_query_cxt,
										   sizeof(MergeInput) * state->ninputs);
	for (int input = 0; input < state->ninputs; input++)
		input_open(state, &state->inputs[input], state->runs[input]);
}

/* The last merge from the first row again, for a rescan. */
void
sort_restart_merge(TessSortState *state)
{
	TessRunsAction action = sort_runs_step(state, (TessRunsEvent) {.kind = TESS_RUNS_RESCAN});

	if (action.kind != TESS_RUNS_READ || (int) action.runs != state->nruns)
		elog(ERROR, "TessSort rescans %u runs of %d", action.runs, state->nruns);
	free_retired(state);
	if (state->single)
	{
		tess_columns_reader_free(&state->shown.columns);
		state->shown.block = -1;
		return;
	}
	state->merge_state[0] = 0;
	for (int input = 0; input < state->ninputs; input++)
	{
		input_close(&state->inputs[input]);
		input_open(state, &state->inputs[input], state->runs[input]);
	}
}

/* Free every run and input of an external sort, for the end or a new read. */
void
sort_free_external(TessSortState *state)
{
	/* A set cut short by an error or a new read is finished, to go with its runs. */
	sort_set_finish(state);
	free_retired(state);
	for (int input = 0; input < state->ninputs; input++)
		input_close(&state->inputs[input]);
	if (state->inputs != NULL)
		pfree(state->inputs);
	state->inputs = NULL;
	state->ninputs = 0;
	if (state->single)
	{
		input_close(&state->shown);
	}
	/* The runs number the input over work_mem: a turn every run. */
	for (int run = 0; run < state->nruns; run++)
	{
		tess_loop_turn("run free");
		run_free(state->runs[run]);
	}
	state->nruns = 0;
	state->external = false;
	state->single = false;
	state->merge_passes = 0;
	state->runs_written = 0;
	state->disk_bytes = 0;
}

/* The single run's block holding row place, in memory. */
void
sort_show_block_of(TessSortState *state, uint64 place)
{
	SortRun    *run = state->shown.run;
	int			low = 0;
	int			high = run->nblocks - 1;

	while (low < high)
	{
		int			middle = (low + high + 1) / 2;

		if (run->block_first[middle] <= place)
			low = middle;
		else
			high = middle - 1;
	}
	if (state->shown.block == low)
		return;
	/* The block of the rows shown so far goes with the next rows. */
	tess_spill_seek(state->shown.reader, run->positions[low]);
	input_read(state, &state->shown, low);
	state->shown.block = low;
}

/*
 * The external sort's rows from place start into the batch: from the
 * single run's block that holds it, the rows of that block from there; or
 * the next rows of the last merge. Returns the rows, 0 at the end.
 */
int
sort_external_window(TessSortState *state, uint64 start, bool backward)
{
	int			n;

	if (!state->single)
		n = merge_rows(state, state->inputs, state->ninputs, state->merge_state, SORT_ROWS,
					   state->values, state->isnull, NULL);
	else
	{
		SortRun    *run = state->shown.run;
		uint64		first;
		uint64		end;

		free_retired(state);
		if (start >= run->rows)
			return 0;
		sort_show_block_of(state, start);
		first = run->block_first[state->shown.block];
		end = first + state->shown.rows;
		n = (int) Min((uint64) SORT_ROWS, end - start);
		(void) backward;
		for (int row = 0; row < n; row++)
			input_take(state, &state->shown, (uint32) (start - first + row), row,
					   state->values, state->isnull, NULL);
	}
	state->start = start;
	state->window_bits[0] = n == 64 ? ~UINT64CONST(0) : (UINT64CONST(1) << n) - 1;
	state->batch.rows.nrows = n;
	state->batch.rows.bits = state->window_bits;
	memset(state->gathered, true, sizeof(bool) * state->ncolumns);
	/*
	 * The rows of a window are in order, and so are two windows one after
	 * the other read forward from the first, of a merge or of the single
	 * run; a window read elsewhere is checked by itself.
	 */
	if (start == 0 || start != state->check_next)
		state->check_has_last = false;
	sort_check_bytes(state, state->values, state->isnull, n);
	state->check_next = start + n;
	return n;
}

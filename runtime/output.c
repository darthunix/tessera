#include "postgres.h"

#include "executor/executor.h"
#include "executor/instrument.h"
#include "utils/injection_point.h"
#include "utils/memutils.h"

#include "tessera/runtime.h"

struct TessOutput
{
	const TessBindingOps *ops;
	/* The node, for the instrumentation the executor allocates after Begin. */
	PlanState  *ps;
	TupleTableSlot *slot;
	TessBinding *binding;
	/* The batch column of each slot attribute, as a layout of the slot. */
	int		   *batch_columns;
	TessLayout	layout;
	/*
	 * Row mode: every attribute's column for the selected rows of the
	 * published batch, taken at its first row and forgotten when another
	 * batch is published or the batch is released.
	 */
	TessDatumColumn *columns;
	bool		columns_ready;
};

void
tess_batch_target_columns(TessBatch *batch, const TessLayout *layout, int ntargets,
						  TessDatumColumn *columns)
{
	for (int target = 0; target < ntargets; target++)
	{
		TessDatumColumn *column = &columns[target];

		*column = (TessDatumColumn) TESS_STRUCT_INITIALIZER(TessDatumColumn);
		batch->ops->get_datum_column(batch, tess_layout_column(layout, target),
									 &batch->rows, TESS_COLUMN_FOR_PROJECTION, column);
		if (column->values == NULL || column->isnull == NULL ||
			column->nrows != batch->rows.nrows)
			elog(ERROR, "Tessera batch returned an invalid column");
	}
}

/*
 * Show one selected row of the batch in the slot: the attributes' columns
 * are read once for all the batch's selected rows, then copied row by row.
 */
static void
select_row(TessOutput *output, TessBatch *batch, int row)
{
	TupleTableSlot *slot = output->slot;
	int			natts = output->layout.ntargets;

	if (row < 0 || row >= batch->rows.nrows ||
		!tess_row_mask_contains(&batch->rows, row))
		elog(ERROR, "Tessera output row %d is not selected", row);
	if (!output->columns_ready)
	{
		tess_batch_target_columns(batch, &output->layout, natts, output->columns);
		output->columns_ready = true;
	}
	ExecClearTuple(slot);
	for (int attribute = 0; attribute < natts; attribute++)
	{
		slot->tts_values[attribute] = output->columns[attribute].values[row];
		slot->tts_isnull[attribute] = output->columns[attribute].isnull[row];
	}
	slot->tts_tableOid = batch->table_oid;
	ExecStoreVirtualTuple(slot);
}

TessOutput *
tess_output_create(MemoryContext parent_context, PlanState *ps,
				   TupleTableSlot *slot, const TessLayout *layout)
{
	const TessApi *api = tess_runtime_api();
	TessOutput *output;
	int			natts;
	int			attribute;

	if (parent_context == NULL || slot == NULL || layout == NULL)
		elog(ERROR, "Tessera output requires a context, slot and layout");
	if (layout->struct_size < TESS_LAYOUT_MIN_SIZE)
		elog(ERROR, "Tessera output received an incompatible layout");
	if (slot->tts_ops != &TTSOpsVirtual)
		elog(ERROR, "Tessera output requires a virtual slot");
	natts = slot->tts_tupleDescriptor->natts;
	if (layout->ntargets < natts)
		elog(ERROR, "Tessera output layout describes %d targets but the slot has %d attributes",
			 layout->ntargets, natts);
	output = MemoryContextAllocZero(parent_context, sizeof(*output));
	output->ops = api->binding_ops;
	output->ps = ps;
	output->slot = slot;
	output->batch_columns = MemoryContextAlloc(parent_context,
											   mul_size(sizeof(int), natts));
	for (attribute = 0; attribute < natts; attribute++)
	{
		int			column = tess_layout_column(layout, attribute);

		if (column < 0 || column >= layout->ncolumns)
			elog(ERROR, "Tessera output target %d has no batch column",
				 attribute + 1);
		output->batch_columns[attribute] = column;
	}
	output->layout = (TessLayout) TESS_STRUCT_INITIALIZER(TessLayout);
	output->layout.ncolumns = layout->ncolumns;
	output->layout.ntargets = natts;
	output->layout.target_columns = output->batch_columns;
	output->columns = MemoryContextAllocZero(parent_context,
											 mul_size(sizeof(TessDatumColumn), Max(natts, 1)));
	output->binding = output->ops->attach(slot, layout);
	return output;
}

TessBinding *
tess_output_binding(TessOutput *output)
{
	return output->binding;
}

const TessRequest *
tess_output_request(TessOutput *output)
{
	return output->ops->freeze_request(output->binding);
}

/* Return a finished batch to its owner and clear the slot. */
static void
recycle(TessOutput *output, bool require_consumed)
{
	output->columns_ready = false;
	if (output->ops->get_batch(output->binding) == NULL)
		return;
	if (require_consumed && !output->ops->is_consumed(output->binding))
		elog(ERROR, "Tessera parent requested a new batch too early");
	output->ops->release_batch(output->binding);
	ExecClearTuple(output->slot);
}

void
tess_output_release(TessOutput *output)
{
	recycle(output, true);
}

TupleTableSlot *
tess_output_publish(TessOutput *output, TessBatch *batch)
{
	const TessRequest *request;
	int			first;

	if (batch == NULL)
		elog(ERROR, "Tessera output cannot publish a null batch");
	first = tess_row_mask_next(&batch->rows, -1);
	if (first < 0)
		elog(ERROR, "Tessera output cannot publish an empty selection");
	/*
	 * The boundary of a batch from the child's side: the next batch made,
	 * the last one perhaps still held, for a parent of Tessera or of the
	 * core. The point of the pull (tess_input_next), so that a test's
	 * error comes in a node's output too, where its input is done, as a
	 * sort's or a spilled grouping's, and below a parent of the core.
	 */
	INJECTION_POINT("tessera-batch", "publish");
	recycle(output, true);
	output->columns_ready = false;
	output->ops->publish_batch(output->binding, batch);
	request = output->ops->freeze_request(output->binding);
	if (request->output_mode == TESS_OUTPUT_BATCH)
	{
		/*
		 * A batch-aware parent reads the batch through the binding and never
		 * looks at the slot's values, which would cost a lazy provider the
		 * whole first row; the slot only has to be non-empty. One
		 * ExecProcNode call carries the whole batch, which the executor's
		 * instrumentation counts as one row.
		 */
		TupleTableSlot *slot = output->slot;

		ExecClearTuple(slot);
		memset(slot->tts_isnull, true, slot->tts_tupleDescriptor->natts);
		slot->tts_tableOid = batch->table_oid;
		ExecStoreVirtualTuple(slot);
		if (output->ps != NULL && output->ps->instrument != NULL)
			output->ps->instrument->tuplecount += tess_row_mask_count(&batch->rows) - 1;
	}
	else
		select_row(output, batch, first);
	return output->slot;
}

TupleTableSlot *
tess_output_select(TessOutput *output, int row)
{
	TessBatch  *batch = output->ops->get_batch(output->binding);

	if (batch == NULL)
		elog(ERROR, "Tessera output has no active batch");
	select_row(output, batch, row);
	return output->slot;
}

void
tess_output_finish(TessOutput *output)
{
	if (output->ops->get_batch(output->binding) != NULL &&
		!output->ops->is_consumed(output->binding))
		output->ops->mark_consumed(output->binding);
}

bool
tess_output_finished(TessOutput *output)
{
	return output->ops->is_consumed(output->binding);
}

void
tess_output_clear(TessOutput *output)
{
	recycle(output, false);
}

void
tess_output_end(TessOutput *output)
{
	recycle(output, false);
	output->ops->detach(output->binding);
	output->binding = NULL;
}

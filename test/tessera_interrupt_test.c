#include "postgres.h"

#include "fmgr.h"
#include "lib/stringinfo.h"
#include "miscadmin.h"
#include "utils/builtins.h"
#include "utils/injection_point.h"

#include "tessera/runtime_loop.h"
#include "tessera/status.h"

#include "injection_library.h"

PG_MODULE_MAGIC;

PG_FUNCTION_INFO_V1(tessera_test_interrupt_after);
PG_FUNCTION_INFO_V1(tessera_test_interrupt_probe);
PG_FUNCTION_INFO_V1(tessera_test_interrupt_calls);
PG_FUNCTION_INFO_V1(tessera_test_interrupt_loop);
PG_FUNCTION_INFO_V1(tessera_test_interrupt_turns);
PG_FUNCTION_INFO_V1(tessera_test_interrupt_pieces);
PG_FUNCTION_INFO_V1(tessera_test_interrupt_piece_calls);
PG_FUNCTION_INFO_V1(tessera_test_interrupt_after_pieces);
PG_FUNCTION_INFO_V1(tessera_test_batch_error);
PG_FUNCTION_INFO_V1(tessera_test_batch_sides);

/* The probe's call that asks to cancel, 0 for none, and its calls so far. */
static int32 interrupt_at = 0;
static int32 calls = 0;

/* Arm the probe: its n-th call from now on cancels the statement; 0 disarms it. */
Datum
tessera_test_interrupt_after(PG_FUNCTION_ARGS)
{
	interrupt_at = PG_GETARG_INT32(0);
	calls = 0;
	PG_RETURN_VOID();
}

/*
 * A condition never true that, on its armed call, does what the SIGINT
 * handler does: marks a query cancel pending, which the next
 * CHECK_FOR_INTERRUPTS acts on. Neither ExecQual nor a function call
 * checks for interrupts, so only a node's own check ends the statement
 * before its loop returns to the executor.
 */
Datum
tessera_test_interrupt_probe(PG_FUNCTION_ARGS)
{
	if (++calls == interrupt_at)
	{
		QueryCancelPending = true;
		InterruptPending = true;
	}
	PG_RETURN_BOOL(false);
}

/* The probe's calls since it was armed. */
Datum
tessera_test_interrupt_calls(PG_FUNCTION_ARGS)
{
	PG_RETURN_INT32(calls);
}

/*
 * The loop whose turns the callback of the injection point
 * "tessera-loop" counts, in backend pid or, for 0, in every process; the
 * turn that marks a cancel pending, 0 for none; and whether every turn
 * sets InterruptPending alone, those before the cancel too.
 */
typedef struct LoopWatch
{
	int			pid;
	int32		cancel_at;
	bool		flag;
	char		loop[32];
} LoopWatch;

/* The turns of the loop watched since the watch was set. */
static int32 turns = 0;

PGDLLEXPORT void tessera_test_interrupt_turn(const char *name, const void *private_data,
											 void *arg);

/*
 * The callback of "tessera-loop", given the loop's name. The turn the
 * watch cancels at does what the SIGINT handler does, and a loop that
 * checks for a cancel each turn then takes no further one. The mode of
 * the flag sets InterruptPending alone, as when a signal of no interest
 * to the query came: the next check clears it and raises nothing, and a
 * call in pieces, which looks at the flag, stops after its piece.
 */
void
tessera_test_interrupt_turn(const char *name, const void *private_data, void *arg)
{
	const LoopWatch *watch = private_data;

	if ((watch->pid != 0 && watch->pid != MyProcPid) || strcmp(arg, watch->loop) != 0)
		return;
	if (watch->flag)
		InterruptPending = true;
	if (++turns == watch->cancel_at)
	{
		QueryCancelPending = true;
		InterruptPending = true;
	}
}

/*
 * Watch the loop named loop in this backend from now on, or in every
 * process with everywhere, cancelling the statement at its turn
 * cancel_at, 0 for never, and with flag setting InterruptPending alone
 * at every turn; with loop NULL, no longer. A process counts only its
 * own turns. The callback is loaded from module, this module's file
 * without its suffix.
 */
Datum
tessera_test_interrupt_loop(PG_FUNCTION_ARGS)
{
	LoopWatch	watch = {
		.pid = PG_GETARG_BOOL(4) ? 0 : MyProcPid,
		.cancel_at = PG_GETARG_INT32(2),
		.flag = PG_GETARG_BOOL(3),
	};

	InjectionPointDetach("tessera-loop");
	turns = 0;
	if (PG_ARGISNULL(1))
		PG_RETURN_VOID();
	strlcpy(watch.loop, text_to_cstring(PG_GETARG_TEXT_PP(1)), sizeof(watch.loop));
	InjectionPointAttach("tessera-loop",
						 module_from_pkglib(text_to_cstring(PG_GETARG_TEXT_PP(0))),
						 "tessera_test_interrupt_turn", &watch, sizeof(watch));
	PG_RETURN_VOID();
}

/* The turns of the loop watched since the watch was set. */
Datum
tessera_test_interrupt_turns(PG_FUNCTION_ARGS)
{
	PG_RETURN_INT32(turns);
}

/*
 * The calls of the test's call in pieces since the last run, and the
 * count of runs that went past the macro, up to the check of their own.
 */
static int32 piece_calls = 0;
static int32 after_pieces = 0;

/*
 * A call in pieces of the test's own, made as the kernels' are: one step
 * a piece, pieces in all, done counting those done so far. The piece at
 * fail_at, 0 for none, fails; the last one marks a cancel pending, as
 * SIGINT does, when cancel_last is set. The call does pieces until the
 * work is done or, after a piece that leaves work to do, it finds
 * pending set.
 */
static TessStatusCode
test_pieces(int32 *steps, int32 pieces, int32 fail_at, bool cancel_last,
			const volatile sig_atomic_t *pending, bool *done)
{
	piece_calls++;
	for (;;)
	{
		int32		piece = ++*steps;

		if (piece == fail_at)
			return TESS_ERROR_INVALID_ARGUMENT;
		if (piece >= pieces)
		{
			if (cancel_last)
			{
				QueryCancelPending = true;
				InterruptPending = true;
			}
			*done = true;
			return TESS_OK;
		}
		if (*pending)
		{
			*done = false;
			return TESS_OK;
		}
	}
}

/* Raise the error of a test call in pieces that failed. */
static void
test_pieces_check(TessStatusCode code)
{
	if (code != TESS_OK)
		ereport(ERROR,
				(errcode(ERRCODE_INTERNAL_ERROR),
				 errmsg("the test's call in pieces failed with status %d", (int) code)));
}

/*
 * Run the test's call in pieces through tess_loop_pieces, under the
 * loop name "test pieces": pieces of it, failing at fail_at, 0 for none,
 * its last one marking a cancel pending with cancel_last. Right after
 * the macro a counter, then a check of its own: a cancel that the
 * macro's last check raises leaves the counter as it was. Its pieces
 * done.
 */
Datum
tessera_test_interrupt_pieces(PG_FUNCTION_ARGS)
{
	int32		pieces = PG_GETARG_INT32(0);
	int32		fail_at = PG_GETARG_INT32(1);
	bool		cancel_last = PG_GETARG_BOOL(2);
	int32		steps = 0;
	bool		done;

	piece_calls = 0;
	after_pieces = 0;
	tess_loop_pieces("test pieces", done,
					 test_pieces_check(test_pieces(&steps, pieces, fail_at, cancel_last,
												   &InterruptPending, &done)));
	after_pieces++;
	CHECK_FOR_INTERRUPTS();
	PG_RETURN_INT32(steps);
}

/* The calls of the last run of the test's call in pieces. */
Datum
tessera_test_interrupt_piece_calls(PG_FUNCTION_ARGS)
{
	PG_RETURN_INT32(piece_calls);
}

/* Whether the last run of the test's call in pieces went past its macro. */
Datum
tessera_test_interrupt_after_pieces(PG_FUNCTION_ARGS)
{
	PG_RETURN_INT32(after_pieces);
}

/*
 * The pass of the injection point "tessera-batch", a pull, a publish or
 * a join's round of rows, at which its callback raises an error, counted
 * in backend pid or, for 0, in every process, each process its own
 * passes.
 */
typedef struct BatchWatch
{
	int			pid;
	int32		error_at;
} BatchWatch;

/* The passes of the point since the watch was set, in this process. */
static int32 passes = 0;

/*
 * The sides of the point, its argument, at whose passes this process
 * raised an error since tessera_test_batch_sides last told them.
 */
static const char *const batch_sides[] = {"pull", "publish", "rows"};
static bool batch_failed[lengthof(batch_sides)];

PGDLLEXPORT void tessera_test_batch_pass(const char *name, const void *private_data,
										 void *arg);

/* The callback of "tessera-batch": an error at the pass watched. */
void
tessera_test_batch_pass(const char *name, const void *private_data, void *arg)
{
	const BatchWatch *watch = private_data;

	if (watch->pid != 0 && watch->pid != MyProcPid)
		return;
	if (++passes != watch->error_at)
		return;
	for (int side = 0; side < lengthof(batch_sides); side++)
		if (arg != NULL && strcmp(arg, batch_sides[side]) == 0)
			batch_failed[side] = true;
	ereport(ERROR,
			(errcode(ERRCODE_RAISE_EXCEPTION),
			 errmsg("an error at pass %d of a boundary of a batch", passes)));
}

/*
 * The sides of the point at whose passes this backend raised an error
 * since the last call, in the order of batch_sides, joined by ", "; the
 * next call starts afresh.
 */
Datum
tessera_test_batch_sides(PG_FUNCTION_ARGS)
{
	StringInfoData sides;

	initStringInfo(&sides);
	for (int side = 0; side < lengthof(batch_sides); side++)
	{
		if (batch_failed[side])
			appendStringInfo(&sides, "%s%s", sides.len > 0 ? ", " : "",
							 batch_sides[side]);
		batch_failed[side] = false;
	}
	PG_RETURN_TEXT_P(cstring_to_text(sides.data));
}

/*
 * Raise an error at the pass error_at of "tessera-batch" from now on, in
 * this backend or, with everywhere, in every process, counting the
 * passes afresh; with error_at 0, no longer. The callback is loaded from
 * module, this module's file without its suffix.
 */
Datum
tessera_test_batch_error(PG_FUNCTION_ARGS)
{
	BatchWatch	watch = {
		.pid = PG_GETARG_BOOL(2) ? 0 : MyProcPid,
		.error_at = PG_GETARG_INT32(1),
	};

	InjectionPointDetach("tessera-batch");
	passes = 0;
	if (watch.error_at == 0)
		PG_RETURN_VOID();
	InjectionPointAttach("tessera-batch",
						 module_from_pkglib(text_to_cstring(PG_GETARG_TEXT_PP(0))),
						 "tessera_test_batch_pass", &watch, sizeof(watch));
	PG_RETURN_VOID();
}

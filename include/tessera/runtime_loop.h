/*
 * The turn of a loop that can run long, and the loop of a call in
 * pieces. Part of tessera/runtime.h.
 */
#ifndef TESSERA_RUNTIME_LOOP_H
#define TESSERA_RUNTIME_LOOP_H

#include "postgres.h"

#include "miscadmin.h"
#include "utils/injection_point.h"

/*
 * A turn of a loop in C whose turns grow with an input, over rows,
 * chunks, blocks, partitions, runs, files or the steps of a machine: a
 * cancel ends the loop at its next turn. The injection point
 * "tessera-loop" is given the loop's name, so that a test can mark a
 * cancel pending at one of its turns (a build without injection points
 * has none, and the turn is CHECK_FOR_INTERRUPTS() alone).
 */
#define tess_loop_turn(loop) \
	do { \
		CHECK_FOR_INTERRUPTS(); \
		INJECTION_POINT("tessera-loop", (loop)); \
	} while (0)

/*
 * Run a call in pieces to its end: the turn of loop before every call,
 * the first too, so that a test reaches the call by its name even when
 * it ends its work at once; the call again while it writes false to
 * done; and last a check, which raises a cancel that came during the
 * last piece before the work that follows. call is one statement that
 * makes the call, passing it &InterruptPending, and raises the error of
 * a status other than TESS_OK, as tess_status_check does: the macro
 * then ends at once, and done, which a failed call leaves undefined, is
 * not read.
 */
#define tess_loop_pieces(loop, done, call) \
	do { \
		do { \
			tess_loop_turn(loop); \
			call; \
		} while (!(done)); \
		CHECK_FOR_INTERRUPTS(); \
	} while (0)

#endif							/* TESSERA_RUNTIME_LOOP_H */

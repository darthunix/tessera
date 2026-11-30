/* The turn of a loop that can run long. Part of tessera/runtime.h. */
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

#endif							/* TESSERA_RUNTIME_LOOP_H */

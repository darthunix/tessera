/* The turn of a node's loop that can run long. Part of tessera/runtime.h. */
#ifndef TESSERA_RUNTIME_LOOP_H
#define TESSERA_RUNTIME_LOOP_H

#include "postgres.h"

#include "miscadmin.h"
#include "utils/injection_point.h"

/*
 * A turn of a spill's loop that can run long, over every chunk in memory
 * or every block of a file: a cancel ends the loop at its next turn. The
 * injection point "tessera-loop" is given the loop's name, so that a test
 * can mark a cancel pending in its first turn (a build without injection
 * points has none).
 */
#define tess_loop_turn(loop) \
	do { \
		CHECK_FOR_INTERRUPTS(); \
		INJECTION_POINT("tessera-loop", (loop)); \
	} while (0)

#endif							/* TESSERA_RUNTIME_LOOP_H */

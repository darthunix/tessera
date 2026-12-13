/*
 * Before PostgreSQL 15 a core has no pg_prng: the draws come from
 * random(), which the backend seeds at its start and the core's ANALYZE
 * of that age draws its samples from too.
 */
#ifndef TESS_COMPAT_PG_PRNG_H
#define TESS_COMPAT_PG_PRNG_H

#include "port/pg_bitutils.h"

typedef struct pg_prng_state
{
	int			unused;
} pg_prng_state;

static pg_prng_state pg_global_prng_state;

/*
 * A value drawn uniformly from rmin..rmax, both included: rmin when the
 * range is empty, as PostgreSQL 15's. random() gives 31 bits a call; the
 * bits the span needs are taken from three calls, and a value past the
 * span is drawn again.
 */
static inline uint64
pg_prng_uint64_range(pg_prng_state *state, uint64 rmin, uint64 rmax)
{
	uint64		span = rmax - rmin;
	uint64		mask;
	uint64		value;

	(void) state;
	if (rmax <= rmin)
		return rmin;
	mask = PG_UINT64_MAX >> (63 - pg_leftmost_one_pos64(span));
	do
	{
		value = ((uint64) random() << 62) ^ ((uint64) random() << 31) ^ (uint64) random();
		value &= mask;
	} while (value > span);
	return rmin + value;
}

#endif							/* TESS_COMPAT_PG_PRNG_H */

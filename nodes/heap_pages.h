/* The page loop of a plain heap scan, shared by the nodes that read heap. */
#ifndef TESSERA_NODES_HEAP_PAGES_H
#define TESSERA_NODES_HEAP_PAGES_H

#include "access/relscan.h"
#include "executor/tuptable.h"
#include "utils/rel.h"

#include "tessera/runtime.h"

/*
 * A heap scan read a page at a time (heapscan.c): the core's scan brings
 * a page in, prunes it, decides which of its tuples are visible and lists
 * them, and a batch takes the listed tuples, the page pinned by the batch.
 * TessHeapScan reads its relation so; TessDynamicScan reads each heap
 * partition so. The caller begins the scan, makes the landing slot and
 * the heap batch, resets the batch before each fill and finishes it after,
 * and ends the scan.
 */
typedef struct TessHeapPages
{
	TableScanDesc scan;
	/* The slot the core's scan returns its page's first tuple in. */
	TupleTableSlot *landing;
	TessHeapBatch *heap;
	/* The scan collects a page's visible tuples; otherwise one at a time. */
	bool		pagemode;
	bool		page_active;
	/* The next entry of the page's visible tuples to take. */
	int			page_cursor;
	/* Pages read, for EXPLAIN. */
	uint64		pages;
} TessHeapPages;

/* Take a scan begun for the loop: in page mode where its snapshot allows. */
extern void tess_heap_pages_begin(TessHeapPages *loop, TableScanDesc scan);

/*
 * Up to limit rows of the scan into the heap batch: the rest of a page's
 * visible tuples, or of the next page with any, never of two pages; one
 * tuple at a time where the scan is not in page mode. False at the end of
 * the scan: in page mode the batch then holds no row, otherwise the rows
 * taken before it.
 */
extern bool tess_heap_pages_fill(TessHeapPages *loop, Relation rel, int limit);

#endif							/* TESSERA_NODES_HEAP_PAGES_H */

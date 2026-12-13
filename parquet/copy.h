/*
 * The parts of COPY ... TO ... (FORMAT parquet) that the receiver of a
 * statement's rows (copy.c) and the node that writes groups in each
 * process of a copy in parallel share.
 */
#ifndef TESSERA_PARQUET_COPY_H
#define TESSERA_PARQUET_COPY_H

#include "postgres.h"

#include "access/tupdesc.h"
#include "executor/tuptable.h"
#include "nodes/execnodes.h"
#include "nodes/plannodes.h"
#include "tcop/dest.h"

#include "tessera_parquet_writer.h"

/* A column of a portion: words, or the bytes of strings in an arena. */
typedef struct PortionColumn
{
	bool		bytes;			/* text, varchar or bytea */
	uint64_t   *values;			/* a word a row */
	uint64_t   *nulls;			/* the mask of the NULL rows */
	uint32	   *offsets;		/* rows + 1 offsets into the arena */
	char	   *arena;
	size_t		arena_len;
	size_t		arena_cap;
} PortionColumn;

/*
 * Rows packed by column into a portion for the writer: at most
 * rows_cap rows, and no more bytes than a portion holds but for a
 * single row.
 */
typedef struct CopyPortion
{
	int			ncolumns;
	char	  **names;			/* the columns' names, for messages */
	PortionColumn *columns;
	TessParquetPortionColumn *given;
	struct varlena **detoasted;	/* the next row's strings */
	size_t		row_bytes;		/* the next row's bytes */
	uint32		rows_cap;		/* the most rows of a portion */
	uint32		rows;
	size_t		bytes;
	MemoryContext arena_context;	/* reset after each portion */
	MemoryContext row_context;	/* reset at each row */
} CopyPortion;

/* portion.c */
extern bool copy_column_bytes(Oid base);
extern CopyPortion *copy_portion_make(TupleDesc desc);
extern bool copy_portion_full(CopyPortion *portion, TupleTableSlot *slot);
extern void copy_portion_add(CopyPortion *portion, TupleTableSlot *slot);
extern const TessParquetPortionColumn *copy_portion_columns(CopyPortion *portion);
extern void copy_portion_reset(CopyPortion *portion);
extern TessParquetField *copy_fields(TupleDesc desc);
extern void copy_check_columns(TupleDesc desc, const TessParquetField *fields);

/* copy.c */
extern DestReceiver *copy_file_begin(TupleDesc desc, const char *target, int32 compression);
extern void copy_file_flush(DestReceiver *dest);
extern uint64_t copy_file_end(DestReceiver *dest);
pg_noreturn extern void copy_raise_writer(const TessParquetStatus *status, int32 column,
										 const char *const *names, TupleDesc desc,
										 bool name_row, uint64_t first_row);

/* write_node.c */
extern void parquet_write_rewrite(Gather *gather, int32 compression);
extern void parquet_write_attach(PlanState *planstate, int fd, const char *path,
								 uint64_t device, uint64_t inode);
extern uint64_t parquet_write_groups(PlanState *planstate);
#if TESS_MPP
extern void parquet_write_on_segments(PlannedStmt *plan, const char *target,
									  int32 compression);
#endif

#endif							/* TESSERA_PARQUET_COPY_H */

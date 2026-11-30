/* A node's temporary files of spilled blocks. Part of tessera/runtime.h. */
#ifndef TESSERA_RUNTIME_SPILL_H
#define TESSERA_RUNTIME_SPILL_H

#include "postgres.h"

#include "storage/dsm.h"
#include "storage/sharedfileset.h"
#include "varatt.h"

#include "tessera/abi.h"
#include "tessera/spill.h"
#include "tessera/status.h"

/* Declared in tessera/kernel_ops.h. */
typedef struct TessKernelOps TessKernelOps;

/*
 * Temporary files of a node that spills (docs/spill.md): one set per level
 * of partitioning, one file per set, created on its first block, into
 * which the blocks of every partition go one after another through the
 * set's write buffer; the set keeps each partition's list of blocks. A
 * block is a header (tessera/spill.h) and a chunk of the node's table. A
 * serial set writes a PostgreSQL temporary file, deleted when the set
 * frees it or the query's resources are released; a shared set writes
 * the participant's file of a SharedFileSet in the query's shared
 * memory, named "<name>.<participant>", with its lists at the end, which
 * every participant reads once the writer finished it and which is
 * deleted when the last participant detaches the segment. temp_file_limit and
 * temp_tablespaces apply as to every temporary file. A set writes, then,
 * after tess_spill_finish, reads; the files are this module's only calls
 * of PostgreSQL's file layer.
 */
typedef struct TessSpill TessSpill;
typedef struct TessSpillReader TessSpillReader;

typedef struct TessSpillConfig
{
	Size		struct_size;
	/* Owns the set, its readers and the files' buffers. */
	MemoryContext parent_context;
	/* Lay out and check the blocks' headers. */
	const TessKernelOps *kernels;
	int			npartitions;
	/* The level of partitioning, below 32, written into every header. */
	uint32		level;
	/* The table's layout fingerprint (tess_table_fingerprint). */
	uint64		fingerprint;
	/*
	 * The longest body of a chunk of records or of columns, by the plan of
	 * the node's level: a longer one is an error. A chunk of values is
	 * bounded by the longest one written (tess_spill_bounds).
	 */
	uint64		max_chunk;
	/* NULL for a serial set; else the query's file set and the names. */
	SharedFileSet *shared;
	/* This participant's number in the shared set's file names. */
	int			participant;
	/* The prefix of the shared set's names, unique in its file set. */
	const char *name;
	/*
	 * The bytes of the set's write buffer, through which every block goes
	 * to its file in large writes; 0 for 64 kB.
	 */
	Size		buffer_len;
} TessSpillConfig;

#define TESS_SPILL_CONFIG_MIN_SIZE \
	TESS_ABI_SIZE_INCLUDING_FIELD(TessSpillConfig, name)

/*
 * A write buffer for a set of a node whose memory is limit bytes: a
 * sixteenth of it, from a block of PostgreSQL, 8 kB, to 256 kB. Past a
 * few blocks a larger one gains
 * little: what a write costs goes with its bytes.
 */
#define TESS_SPILL_BUFFER_LEN(limit) \
	((Size) Min(Max((Size) (limit) / 16, (Size) BLCKSZ), (Size) 256 * 1024))

/* Where a block starts in its file, which is one file of 64-bit offsets. */
typedef struct TessSpillPosition
{
	int64		offset;
} TessSpillPosition;

/*
 * The query's file set of shared sets, in the node's chunk of shared
 * memory: the leader lays it out in InitializeDSMCustomScan, a worker
 * attaches in InitializeWorkerCustomScan; the files are deleted when the
 * last participant detaches the segment.
 */
extern void tess_spill_shared_init(SharedFileSet *shared,
								   dsm_segment *segment);
extern void tess_spill_shared_attach(SharedFileSet *shared,
									 dsm_segment *segment);

/*
 * Before the file set is used again by a node that runs anew (a rescan):
 * delete every participant's file. A set takes "no file" for "this
 * participant wrote no block", so a file of the use before must not stay.
 * No participant may hold a set or a reader of the file set.
 */
extern void tess_spill_shared_reset(SharedFileSet *shared);

/*
 * In a build of PostgreSQL with injection points, a test may damage what a
 * node reads back, past the reader's own checks, to show that the node's
 * checks refuse it. The point "tessera-spill-header" is given the
 * TessSpillHeader that tess_spill_read_header read; "tessera-spill-body"
 * the body that tess_spill_read_body read, as below. Other builds have no
 * such points.
 */
typedef struct TessSpillBodyRead
{
	TessSpillKind kind;
	void	   *body;
	Size		len;
} TessSpillBodyRead;

/* A row read back refers to a value outside its chunk of values: damaged data. */
pg_noreturn extern void tess_spill_value_damaged(void);

/*
 * What a node expects of a block it read back, checked before it uses the
 * bytes: a block it did not write so is damaged data (XX001). The reader
 * checks a block against itself (tess_spill_read_header and _body); these
 * check it against the node.
 */

/* The block whose header was read is of kind. */
extern void tess_spill_expect_kind(const TessSpillHeader *header, TessSpillKind kind);

/* The block's number is below count, the chunks of its kind written. */
extern void tess_spill_expect_number(const TessSpillHeader *header, uint64 count);

/*
 * Raise the ERROR a call of the hash table over chunks of records read
 * back stored in status. The table refuses bytes that are no table as it
 * refuses a wrong call, TESS_ERROR_INVALID_ARGUMENT; over chunks read
 * back either is taken as damaged data, its message kept. Another failure
 * is raised as tess_status_report raises it.
 */
pg_noreturn extern void tess_spill_table_report(const TessStatus *status);

/* tess_status_check for a call of the hash table over chunks of records read back. */
static inline void
tess_spill_table_check(TessStatusCode code, const TessStatus *status)
{
	if (code != TESS_OK)
		tess_spill_table_report(status);
}


/* tess_spill_value_fits of a C string and of a TOAST pointer, out of line. */
extern bool tess_spill_value_fits_other(const char *value, Size room, int16 typlen);

/*
 * Whether a value of typlen (-1 a varlena, -2 a C string) that starts at
 * value, room bytes before the end of its chunk, ends within them. A
 * varlena's header is read by bytes, as a damaged one may lie at any
 * byte; a compressed one holds its header of 8 bytes.
 */
static inline bool
tess_spill_value_fits(const char *value, Size room, int16 typlen)
{
	/* VARSIZE_4B reads it as a varattrib_4b, which is 8 bytes. */
	varattrib_4b header;

	if (typlen > 0)
		return (Size) typlen <= room;
	if (typlen == -1 && room >= VARHDRSZ && !VARATT_IS_1B(value))
	{
		memcpy(&header, value, VARHDRSZ);
		return VARSIZE_4B(&header) >=
			(VARATT_IS_4B_C(&header) ? VARHDRSZ_COMPRESSED : VARHDRSZ) &&
			VARSIZE_4B(&header) <= room;
	}
	if (typlen == -1 && room > 0 && VARATT_IS_1B(value) && !VARATT_IS_1B_E(value))
		return VARSIZE_1B(value) <= room;
	return tess_spill_value_fits_other(value, room, typlen);
}

/*
 * The value of typlen at byte of a chunk of values of len bytes read back,
 * which must be there (not NULL) and hold the value from its start to its
 * end; anything else is damaged data.
 */
static inline const char *
tess_spill_value_of(const char *chunk, Size len, uint64 byte, int16 typlen)
{
	if (chunk == NULL || byte >= len ||
		!tess_spill_value_fits(chunk + byte, len - byte, typlen))
		tess_spill_value_damaged();
	return chunk + byte;
}

/*
 * The value of typlen that ref, a word of a chunk of columns read back
 * with its one chunk of values, number 0, refers to in the len bytes at
 * values (tess_spill_value_of); a reference to another chunk is damaged
 * data.
 */
static inline const char *
tess_spill_value_read(const char *values, Size len, uint64 ref, int16 typlen)
{
	if ((ref >> TESS_SPILL_VALUE_BYTE_BITS) != 1)
		tess_spill_value_damaged();
	return tess_spill_value_of(values, len, tess_spill_value_byte(ref), typlen);
}

/*
 * The value of typlen that ref, a word read back, refers to in chunk
 * (ref >> TESS_SPILL_VALUE_BYTE_BITS) - 1 of the nchunks at bases, of lens
 * bytes (tess_spill_value_of); a chunk past them is damaged data.
 */
static inline const char *
tess_spill_value_at(char *const *bases, const Size *lens, uint64 nchunks,
					uint64 ref, int16 typlen)
{
	uint64		number = (ref >> TESS_SPILL_VALUE_BYTE_BITS) - 1;

	if (number >= nchunks)
		tess_spill_value_damaged();
	return tess_spill_value_of(bases[number], lens[number],
							   tess_spill_value_byte(ref), typlen);
}

/* A set of no files yet. */
extern TessSpill *tess_spill_create(const TessSpillConfig *config);

/*
 * Write a block of len bytes at body to the set's file, into the list of
 * the partition's blocks, its header naming kind and number; its start
 * into position unless that is NULL. A chunk of records is stored packed
 * when that makes it shorter (tess_spill_pack), a chunk of columns
 * always, and both read back whole. Returns the bytes on disk, header
 * included.
 */
extern Size tess_spill_write(TessSpill *spill, int partition,
							 TessSpillKind kind, uint32 number,
							 const void *body, Size len,
							 TessSpillPosition *position);

/*
 * End the writes: a shared set's files become readable by every
 * participant. Each step of the finish, and each portion of 4096
 * entries, 64 kB, of a partition's list it writes past the first,
 * takes a turn of the runtime's loop (tessera/runtime_loop.h), at which a cancel raises its
 * error: the set is then left unfinished, its file holding a part of
 * its lists, and no reader may open it; the end of the query frees it
 * with its resources.
 */
extern void tess_spill_finish(TessSpill *spill);

/*
 * After tess_spill_finish: a reader of the partition's blocks in the
 * file that the participant wrote, at the first of them, or NULL when
 * that participant wrote no block to the partition. A serial set reads
 * only its own participant's; a shared set another participant's only
 * after tess_spill_agree. Each page of the partition's list it reads
 * takes a turn of the runtime's loop, at which a cancel raises its
 * error: the set is left as it was, with no reader of the partition, and
 * a file of another participant opened for it is closed with the
 * query's resources.
 */
extern TessSpillReader *tess_spill_open(TessSpill *spill, int participant,
										int partition);

/*
 * The next block's header, checked against the set's fingerprint and
 * the bounds of its kind; false at the end of the file. A damaged header
 * is an ERROR.
 */
extern bool tess_spill_read_header(TessSpillReader *reader,
								   TessSpillHeader *header);

/* The body of the block whose header was just read, header->len bytes. */
extern void tess_spill_read_body(TessSpillReader *reader, void *body,
								 Size len);

/* Move to the block written at position; the next read is its header. */
extern void tess_spill_seek(TessSpillReader *reader,
							TessSpillPosition position);

/* Release the reader; the file stays. */
extern void tess_spill_close(TessSpillReader *reader);

/*
 * Forget this participant's blocks of the partition, which no reader of
 * it may be reading any more; they stay counted, and their bytes stay in
 * the file until the set goes. A shared set's other participants still
 * find them, by the list its finish writes: a shared set refuses a drop
 * before it is finished.
 */
extern void tess_spill_drop(TessSpill *spill, int partition);

/*
 * The blocks and bytes this participant wrote and the partitions of it
 * that have blocks and were not dropped.
 */
extern void tess_spill_stats(const TessSpill *spill, uint64 *blocks,
							 uint64 *bytes, int *files);

/*
 * The bounds of this participant's blocks: the set's max_chunk, and the
 * longest body of values written so far. A reader of the participant's
 * own file takes them.
 */
extern void tess_spill_bounds(const TessSpill *spill, uint64 *max_chunk,
							  uint64 *max_values);

/*
 * The bounds a reader of another participant's file of a shared set
 * takes: the largest of every participant's tess_spill_bounds, gathered
 * once every participant finished its writes. Bounds below this
 * participant's own, when it wrote a block, or a serial set, are an
 * ERROR.
 */
extern void tess_spill_agree(TessSpill *spill, uint64 max_chunk,
							 uint64 max_values);

/* The bytes of memory the set's buffers take now, its readers' included; 0 for NULL. */
extern Size tess_spill_memory(const TessSpill *spill);

/* Delete this participant's files and release the set. */
extern void tess_spill_free(TessSpill *spill);

/*
 * Release the set, closing this participant's files: a shared set's files
 * stay for the other participants to read until the file set is deleted
 * (SharedFileSetDeleteAll, or its segment's last detach); a serial set's
 * are deleted, as tess_spill_free does.
 */
extern void tess_spill_release(TessSpill *spill);

/*
 * The one writer of chunks of columns of a node: a chunk of words words,
 * the first ncolumns of them columns of the given types and the rest the
 * node's, and the chunk of values its rows' values by reference are
 * copied into (tess_spill_columns_append). The node flattens an expanded
 * value before it appends (tess_value_flatten_column), writes the chunk
 * out as its pair of blocks when an append leaves rows, and the writer
 * starts the chunk anew. The writer owns its chunk and its values, in the
 * context it was made in.
 */
typedef struct TessColumnsWriter
{
	const TessKernelOps *kernels;
	void	   *chunk;
	Size		chunk_len;
	char	   *values;
	Size		values_len;
	Size		values_used;
	int			words;
	int			ncolumns;
	const bool *byvals;
	const int16 *typlens;
} TessColumnsWriter;

/*
 * A writer of chunks of chunk_len bytes and values of values_len bytes to
 * start, in context; byvals and typlens, of ncolumns entries, stay the
 * caller's for the writer's life.
 */
extern void tess_columns_writer_init(TessColumnsWriter *writer,
									 const TessKernelOps *kernels, MemoryContext context,
									 Size chunk_len, int words, int ncolumns,
									 const bool *byvals, const int16 *typlens,
									 Size values_len);

/*
 * Append the rows of pending, from columns (ncolumns of them, of pending's
 * row count), in their order: the rows appended leave pending, and their
 * count is returned. It stops when the chunk is full of rows or of values
 * and holds rows: the node writes it out and appends the rest. A row whose
 * values outgrow an empty chunk's values grows them, for the rows after
 * it and the chunks after it too.
 */
extern int	tess_columns_writer_add(TessColumnsWriter *writer,
									const TessDatumColumn *columns, TessRowMask *pending);

/* The rows the writer's chunk holds. */
static inline uint32
tess_columns_writer_rows(const TessColumnsWriter *writer)
{
	return tess_spill_columns_rows(writer->chunk);
}

/*
 * Write the chunk out to the partition of spill as its pair of blocks
 * numbered number, the values first, or its rows alone when it has no
 * values, and start it anew; position, unless NULL, gets the place of the
 * pair. Returns the bytes on disk.
 */
extern Size tess_columns_writer_write(TessColumnsWriter *writer, TessSpill *spill,
									  int partition, uint32 number,
									  TessSpillPosition *position);

/*
 * Start the chunk anew, its rows and values dropped, as a write does: for
 * a caller that sent them elsewhere than a set, such as a worker's
 * message to the leader.
 */
extern void tess_columns_writer_reset(TessColumnsWriter *writer);

/* Release the writer's chunk and values. */
extern void tess_columns_writer_free(TessColumnsWriter *writer);

/*
 * The one reader of chunks of columns a writer wrote: the pair of blocks
 * at a reader of a partition, read into its own chunk and values, grown
 * as they need, and checked once, each value by its type too
 * (tess_spill_columns_check), so that its rows are read unchecked after,
 * by windows of Datums; or a chunk a writer of this query filled in
 * memory, shown as it is (tess_columns_reader_show).
 */
typedef struct TessColumnsReader
{
	const TessKernelOps *kernels;
	/* The chunk and values the window and datum read, and the chunk's rows. */
	void	   *chunk;
	Size		chunk_used;
	char	   *values;
	Size		values_used;
	uint32		rows;
	/* The reader's own chunk and values a load reads into, and their bytes. */
	void	   *own_chunk;
	Size		own_chunk_len;
	char	   *own_values;
	Size		own_values_len;
	int			words;
	int			ncolumns;
	const bool *byvals;
	const int16 *typlens;
	MemoryContext context;
} TessColumnsReader;

/* A reader of chunks of words words, its first ncolumns columns of the given types, in context. */
extern void tess_columns_reader_init(TessColumnsReader *reader,
									 const TessKernelOps *kernels, MemoryContext context,
									 int words, int ncolumns, const bool *byvals,
									 const int16 *typlens);

/*
 * The next pair of blocks of file, numbered number, read and checked, rows
 * rows unless -1, or the rows alone of a chunk of no values; false at the
 * end of the partition. A pair of other blocks, a pair cut short or a
 * chunk that fails its check is an ERROR, SQLSTATE XX001.
 */
extern bool tess_columns_reader_load(TessColumnsReader *reader, TessSpillReader *file,
									 uint32 number, int64 rows);

/*
 * Show the chunk of columns at chunk, of chunk_len bytes, and its values,
 * of values_len bytes, through the window and the datum, unchecked: a
 * chunk a writer of this query filled, such as a worker's message, whose
 * shape the caller checked. They stay the caller's; the next load reads
 * into the reader's own again.
 */
extern void tess_columns_reader_show(TessColumnsReader *reader, void *chunk,
									 Size chunk_len, char *values, Size values_len);

/*
 * The count rows from first on of the reader's chunk, each column c of its
 * first ncolumns into values[c] and isnull[c]; a value by reference as a
 * pointer into the reader's values, valid until its next load or show.
 */
extern void tess_columns_reader_window(TessColumnsReader *reader, uint32 first,
									   uint32 count, Datum *const *values,
									   bool *const *isnull);

/*
 * Column column, among the first ncolumns, of row place of the reader's
 * chunk, and whether it is NULL into *isnull: a value by reference as a
 * pointer into the reader's values, valid until its next load or show.
 * Checked whole at the load, or shown as trusted, so read unchecked here.
 */
static inline Datum
tess_columns_reader_datum(const TessColumnsReader *reader, int column, uint32 place,
						  bool *isnull)
{
	Size		capacity = tess_spill_columns_capacity(reader->chunk);
	uint64		nulls = tess_spill_columns_lane(reader->chunk, 0)
		[capacity * tess_spill_columns_null_lane(column) + place];
	uint64		word = tess_spill_columns_word(reader->chunk, column)[place];

	*isnull = tess_spill_columns_is_null(nulls, column);
	if (*isnull)
		return (Datum) 0;
	if (reader->byvals[column])
		return (Datum) word;
	Assert(tess_spill_value_in(reader->values, reader->values_used, word) != NULL);
	return PointerGetDatum(reader->values + tess_spill_value_byte(word));
}

/*
 * Hand the reader's own chunk and values over to the caller, who frees
 * them when no value given out points into them any more; the next load
 * reads into new ones. Either is NULL before a load.
 */
extern void tess_columns_reader_detach(TessColumnsReader *reader, void **chunk,
									   char **values);

/* Release the reader's chunk and values. */
extern void tess_columns_reader_free(TessColumnsReader *reader);

#endif							/* TESSERA_RUNTIME_SPILL_H */

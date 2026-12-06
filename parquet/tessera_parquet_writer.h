/*
 * The entry points of the writer of Parquet files, the Rust crate
 * crates/tessera-parquet, for COPY ... TO ... (FORMAT parquet).
 *
 * The conventions of the reader's header hold: an entry point that can
 * fail returns true on success and false with its status filled, which
 * the caller raises after the call has returned; a panic is caught and
 * comes back as XX000; the writer calls no function of PostgreSQL and
 * does no input or output. It gives the bytes of the file, which the
 * caller writes. Masks are arrays of 64-bit words, bit i % 64 of word
 * i / 64 for row i.
 *
 * A failure of tess_parquet_writer_new or tess_parquet_writer_append
 * writes into column, where it is not NULL, the index of the column it
 * failed on, or -1 when it names none; the row of its status is the
 * row's place in the portion. A writer whose call failed is good only to
 * be freed.
 */
#ifndef TESSERA_PARQUET_WRITER_H
#define TESSERA_PARQUET_WRITER_H

#include "tessera_parquet_reader.h"

typedef struct TessParquetWriter TessParquetWriter;

/* A column of the rows written. */
typedef struct TessParquetField
{
	const char *name;			/* its bytes in UTF-8, not terminated */
	size_t		name_len;
	uint32_t	type_oid;		/* a domain's base type for a domain */
	int32_t		typmod;
} TessParquetField;

/*
 * A column of a portion of rows. Where offsets is NULL, values holds a
 * Datum word a row. Otherwise row r is the bytes arena[offsets[r]] up to
 * arena[offsets[r + 1]], without a header of length: rows + 1 offsets
 * that never go down and end inside the arena's arena_len bytes. nulls
 * is the mask of the NULL rows, (rows + 63) / 64 words, no bit set past
 * the rows; a NULL row's word is any word, and its bytes none.
 */
typedef struct TessParquetPortionColumn
{
	const uint64_t *values;
	const uint8_t *arena;
	size_t		arena_len;
	const uint32_t *offsets;
	const uint64_t *nulls;
} TessParquetPortionColumn;

/* The values of the option COMPRESSION. */
#define TESS_PARQUET_COMPRESSION_SNAPPY			0
#define TESS_PARQUET_COMPRESSION_UNCOMPRESSED	1

/*
 * Makes a writer of the nfields columns of fields. 0A000 for a type the
 * writer does not take, for text in a database that is not in UTF-8 and
 * for no column; 42701 for a name a column before took.
 */
extern bool tess_parquet_writer_new(const TessParquetField *fields,
									size_t nfields, int32_t compression,
									bool server_utf8,
									TessParquetWriter **out,
									int32_t *column,
									TessParquetStatus *status);

/*
 * Writes a portion of rows rows, a column of columns for each of the
 * writer's, and gives the bytes of the file the call made, none or the
 * groups of rows it closed, valid until the next call on the writer.
 * 22008 for a date or a time a file cannot hold; 22021 for a string that
 * is not UTF-8 or holds a zero byte; 54000 for a group past the 32,768th.
 */
extern bool tess_parquet_writer_append(TessParquetWriter *writer,
									   const TessParquetPortionColumn *columns,
									   size_t rows,
									   const uint8_t **bytes, size_t *len,
									   int32_t *column,
									   TessParquetStatus *status);

/*
 * Closes the last group of rows and writes the footer, and gives the
 * file's last bytes, valid until the writer is freed. 54000 for a group
 * past the 32,768th or a footer past 4 GiB.
 */
extern bool tess_parquet_writer_finish(TessParquetWriter *writer,
									   const uint8_t **bytes, size_t *len,
									   TessParquetStatus *status);

/* Frees a writer, finished or not; NULL is ignored. */
extern void tess_parquet_writer_free(TessParquetWriter *writer);

/*
 * A copy written by several processes. Each process that writes groups
 * of rows has a writer of fragments, which closes each group as a
 * Parquet file of its own: the body, its column chunks, goes into a
 * range of the temporary file that the process reserves in the piece of
 * shared memory the processes share; the tail, the group's page indexes
 * and footer, goes to the backend in pieces, each one value, of at most
 * TESS_PARQUET_PIECE_HEAD + TESS_PARQUET_PIECE_BYTES bytes. The
 * backend's merger joins the pieces, moves each group's offsets to its
 * range, and makes the file's page indexes and footer. The writers of
 * fragments and the mergers count with the writers.
 */
typedef struct TessParquetFragments TessParquetFragments;
typedef struct TessParquetMerger TessParquetMerger;

#define TESS_PARQUET_PIECE_HEAD		40
#define TESS_PARQUET_PIECE_BYTES	32768

/* As tess_parquet_writer_new, a writer of fragments. */
extern bool tess_parquet_fragments_new(const TessParquetField *fields,
									   size_t nfields, int32_t compression,
									   bool server_utf8,
									   TessParquetFragments **out,
									   int32_t *column,
									   TessParquetStatus *status);

/*
 * Writes a portion as tess_parquet_writer_append does, and gives in
 * closed the count of fragments the call closed, which the two calls
 * below read until the next call on the writer.
 */
extern bool tess_parquet_fragments_append(TessParquetFragments *writer,
										  const TessParquetPortionColumn *columns,
										  size_t rows, size_t *closed,
										  int32_t *column,
										  TessParquetStatus *status);

/* Closes the last group: closed is 0 where the writer holds no row. */
extern bool tess_parquet_fragments_finish(TessParquetFragments *writer,
										  size_t *closed,
										  TessParquetStatus *status);

/* The body of fragment index of the last call, and its lengths. */
extern bool tess_parquet_fragment_body(const TessParquetFragments *writer,
									   size_t index, const uint8_t **body,
									   uint64_t *body_len,
									   uint64_t *tail_len,
									   TessParquetStatus *status);

/*
 * Writes into out, of TESS_PARQUET_PIECE_HEAD + TESS_PARQUET_PIECE_BYTES
 * bytes, the piece of fragment index's tail that starts at its byte at,
 * sent by participant (ParallelWorkerNumber, -1 in the backend) for a
 * body placed at base, and gives its length: the next piece starts
 * len - TESS_PARQUET_PIECE_HEAD bytes later, and the last one ends at
 * the tail's length.
 */
extern bool tess_parquet_fragment_piece(const TessParquetFragments *writer,
										size_t index, int32_t participant,
										uint64_t base, uint64_t at,
										uint8_t *out, size_t *len,
										TessParquetStatus *status);

/* Frees a writer of fragments, finished or not; NULL is ignored. */
extern void tess_parquet_fragments_free(TessParquetFragments *writer);

/* As tess_parquet_writer_new, a merger of the tails of fragments. */
extern bool tess_parquet_merger_new(const TessParquetField *fields,
									size_t nfields, bool server_utf8,
									TessParquetMerger **out,
									int32_t *column,
									TessParquetStatus *status);

/*
 * Takes a piece of a tail. 54000 for the group past the 32,768th or a
 * tail whose footer alone passes 4 GiB; XX000 for pieces that do not
 * join.
 */
extern bool tess_parquet_merger_take(TessParquetMerger *merger,
									 const uint8_t *piece, size_t len,
									 TessParquetStatus *status);

/* The file's last bytes, valid until the merger is freed. */
typedef struct TessParquetFooter
{
	const uint8_t *bytes;		/* page indexes, footer, length, PAR1 */
	size_t		len;
	uint64_t	at;				/* the file's offset they go at */
	uint64_t	rows;
	uint64_t	groups;
	uint64_t	pieces;			/* the pieces of tails taken */
} TessParquetFooter;

/*
 * Checks that the groups' ranges cover the file from byte 4, and makes
 * its page indexes and footer. 54000 for a footer past 4 GiB.
 */
extern bool tess_parquet_merger_finish(TessParquetMerger *merger,
									   TessParquetFooter *out,
									   TessParquetStatus *status);

/* Frees a merger, finished or not; NULL is ignored. */
extern void tess_parquet_merger_free(TessParquetMerger *merger);

/*
 * The bytes of the shared piece for a temporary file whose path has
 * path_len bytes, which goes at an address aligned to 8 bytes; 0 for a
 * path longer than 4096 bytes.
 */
extern size_t tess_parquet_shared_size(size_t path_len);

/* Fills a piece of that size before any worker starts. */
extern bool tess_parquet_shared_init(void *piece, size_t size,
									 uint64_t device, uint64_t inode,
									 const char *path, size_t path_len,
									 TessParquetStatus *status);

/*
 * The file a whole piece names, its size read from its head; path ends
 * with a zero byte.
 */
extern bool tess_parquet_shared_file(const void *piece, uint64_t *device,
									 uint64_t *inode, const char **path,
									 TessParquetStatus *status);

/*
 * Reserves a range of len bytes of the file and gives its first byte;
 * 54000 past the format's largest offset.
 */
extern bool tess_parquet_shared_reserve(void *piece, uint64_t len,
										uint64_t *start,
										TessParquetStatus *status);

#endif							/* TESSERA_PARQUET_WRITER_H */

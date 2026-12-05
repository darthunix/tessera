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

#endif							/* TESSERA_PARQUET_WRITER_H */

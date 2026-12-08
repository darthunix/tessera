/*
 * The entry points of the reader of Parquet files, the Rust crate
 * crates/tessera-parquet, which the module tessera_parquet links as a
 * static library.
 *
 * Every entry point that can fail returns true on success and false with
 * its status filled; the caller raises the error after the call has
 * returned, so that no Rust frame is on the stack when PostgreSQL's error
 * unwinds. A panic inside the reader is caught and comes back as a
 * status: XX001 while a file is decoded, XX000 otherwise. The reader
 * calls no function of PostgreSQL. Its objects are the reader's own,
 * freed by the entry points of their type; memory the caller gives it,
 * such as an arena of text, it only fills. Masks are arrays of 64-bit
 * words, bit i % 64 of word i / 64 for row i.
 *
 * On a failure an entry point writes its status; it writes no output of
 * one value, such as a handle or a count, and no mask of NULL rows,
 * while an array of values or an arena it was writing holds values of
 * no meaning. An output of one value, such as a handle, a count or the
 * status, may be memory the caller has not initialized; an array the
 * caller gives, a mask or values, must be initialized, and no two
 * arrays of a call may overlap. The row of a status is the position of
 * the value among the window's rows held, not the group's row; for the
 * entries of a group, its place among the rows asked.
 */
#ifndef TESSERA_PARQUET_READER_H
#define TESSERA_PARQUET_READER_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#define TESS_PARQUET_MESSAGE_SIZE 256

/* The status of a call that failed. */
typedef struct TessParquetStatus
{
	char		sqlstate[6];	/* five characters and a terminator */
	int64_t		row;			/* the row of the value that failed, or -1 */
	char		message[TESS_PARQUET_MESSAGE_SIZE];
} TessParquetStatus;

/* What fstat said of a file when it was opened. */
typedef struct TessParquetIdentity
{
	uint64_t	size;
	int64_t		mtime_sec;
	int64_t		mtime_nsec;
	uint64_t	dev;
	uint64_t	ino;
} TessParquetIdentity;

typedef struct TessParquetFile TessParquetFile;
typedef struct TessParquetColumn TessParquetColumn;
typedef struct TessParquetReader TessParquetReader;
typedef struct TessParquetGroup TessParquetGroup;

/* The values of the option unit, and of the option utf8. */
#define TESS_PARQUET_UNIT_NONE			(-1)
#define TESS_PARQUET_UNIT_DAYS			0
#define TESS_PARQUET_UNIT_SECONDS		1
#define TESS_PARQUET_UNIT_MILLISECONDS	2
#define TESS_PARQUET_UNIT_MICROSECONDS	3
#define TESS_PARQUET_UTF8_NONE			(-1)
#define TESS_PARQUET_UTF8_CHECK			0
#define TESS_PARQUET_UTF8_TRUST			1

/*
 * Opens the file at the path of path_len bytes and reads its footer;
 * where expected is not NULL, refuses a file of another identity, 55000.
 * 58P01 for a file that does not exist, 58030 for one that cannot be read,
 * XX001 for a footer the format cannot decode.
 */
extern bool tess_parquet_open(const char *path, size_t path_len,
							  const TessParquetIdentity *expected,
							  TessParquetFile **out,
							  TessParquetStatus *status);
/* Frees a file; its descriptor is closed once no reader of it is left. */
extern void tess_parquet_file_free(TessParquetFile *file);
extern bool tess_parquet_file_info(const TessParquetFile *file,
								   TessParquetIdentity *identity,
								   size_t *groups, uint64_t *rows,
								   TessParquetStatus *status);
extern bool tess_parquet_group_rows(const TessParquetFile *file, size_t group,
									uint64_t *rows,
									TessParquetStatus *status);
/* 55000 where the open file's size or time changed. */
extern bool tess_parquet_check(const TessParquetFile *file,
							   TessParquetStatus *status);

/*
 * Maps a column of a foreign table to the file column named name, of the
 * declared type type_oid and typmod, with the options unit and utf8 and
 * the database's encoding: 42703, 0A000, 22023, 42804, 54000 in the
 * order of the spec's requirement "The columns and their types".
 */
extern bool tess_parquet_column(const TessParquetFile *file,
								const char *name, size_t name_len,
								uint32_t type_oid, int32_t typmod,
								int32_t unit, int32_t utf8,
								bool server_utf8,
								TessParquetColumn **out,
								TessParquetStatus *status);
extern void tess_parquet_column_free(TessParquetColumn *column);

/* What the wrapper needs of a mapped column. */
typedef struct TessParquetColumnInfo
{
	bool		gives_datums;	/* by tess_parquet_values, else as text */
	bool		nullable;		/* the file column may hold NULL */
	uint64_t	bytes;			/* the bytes of its chunks, compressed */
} TessParquetColumnInfo;

extern bool tess_parquet_column_info(const TessParquetColumn *column,
									 TessParquetColumnInfo *info,
									 TessParquetStatus *status);

/*
 * A reader of a column of one group of rows, for the rows of a selection
 * of selection_words words over the group; its arrays hold batch
 * selected rows.
 */
extern bool tess_parquet_reader(const TessParquetFile *file,
								const TessParquetColumn *column,
								size_t group, const uint64_t *selection,
								size_t selection_words, size_t batch,
								TessParquetReader **out,
								TessParquetStatus *status);
extern void tess_parquet_reader_free(TessParquetReader *reader);

/*
 * Reads the window of len rows from the group's row start. Where it
 * starts where the last forward window ended or after it, or is the
 * first, every selected row of it is read; otherwise, for a window behind
 * the forward ones, the rows the mask rows asks for.
 * Writes the mask of the rows the window holds, over the window, and
 * their count; the window is the reader's until the next read.
 */
extern bool tess_parquet_read(TessParquetReader *reader, size_t start,
							  size_t len, const uint64_t *rows,
							  size_t rows_words, uint64_t *held,
							  size_t held_words, size_t *count,
							  TessParquetStatus *status);

/*
 * Converts the rows the mask asked asks of the window's rows held, in
 * their order, into Datum words, for a type passed by value; values holds
 * at least the window's count. The bits of the rows asked are set or
 * cleared in nulls; the bits of the other rows stay as an earlier call
 * left them. For a plain column of integers, floating-point numbers,
 * dates, times or booleans, the place in values of a row not asked may be
 * written: with its own value where it converts, so that a value made
 * before stays, and otherwise with a value of no meaning.
 */
extern bool tess_parquet_values(TessParquetReader *reader,
								const uint64_t *asked, size_t asked_words,
								uint64_t *values, size_t values_len,
								uint64_t *nulls, size_t nulls_words,
								TessParquetStatus *status);

/*
 * A clause's test of a column's stored values, made once from the clause's
 * values: as a Datum of the column's type gives them, widened to 64 bits
 * (days since 2000-01-01 for a date, microseconds since 2000-01-01 for a
 * time), each NULL where nulls says; one for a comparison, any number for
 * IN, none for the tests of NULL. A comparison with NULL passes no row.
 */
typedef struct TessParquetTest TessParquetTest;

#define TESS_PARQUET_TEST_EQ 0
#define TESS_PARQUET_TEST_NE 1
#define TESS_PARQUET_TEST_LT 2
#define TESS_PARQUET_TEST_LE 3
#define TESS_PARQUET_TEST_GT 4
#define TESS_PARQUET_TEST_GE 5
#define TESS_PARQUET_TEST_IN 6
#define TESS_PARQUET_TEST_IS_NULL 7
#define TESS_PARQUET_TEST_IS_NOT_NULL 8
#define TESS_PARQUET_TEST_BYTES_EQ 9
#define TESS_PARQUET_TEST_BYTES_NE 10
#define TESS_PARQUET_TEST_LIKE 11
#define TESS_PARQUET_TEST_NOT_LIKE 12

/*
 * The kind of test, TESS_PARQUET_TEST_EQ to TESS_PARQUET_TEST_GE, of a
 * clause that compares a column of type column with a side of type side,
 * column op side, or side op column where commuted: strategy is the
 * operator's strategy in the column type's B-tree family, 0 where the
 * operator is not of it, and negator that of its negator. -1 for a clause
 * the source does not check: types whose values are not of one unit, or
 * an operator neither a comparison of the family nor <>.
 */
extern int32_t tess_parquet_comparison(uint32_t column, uint32_t side,
									   int32_t strategy, int32_t negator,
									   bool commuted);

/*
 * The test of column's stored values that keeps a clause of kind
 * TESS_PARQUET_TEST_EQ to TESS_PARQUET_TEST_IS_NOT_NULL with the nvalues
 * values as TessParquetTest says. The values of TESS_PARQUET_TEST_IN that
 * are not NULL come in ascending order with no repeat, their NULLs
 * anywhere among them: the call checks that in one pass and refuses
 * others with SQLSTATE 22023, so that its work stays linear in an array
 * of any size. A test is freed by tess_parquet_test_free.
 */
extern bool tess_parquet_test(const TessParquetColumn *column, int32_t kind,
							  const int64_t *values, const bool *nulls,
							  size_t nvalues, TessParquetTest **out,
							  TessParquetStatus *status);
extern void tess_parquet_test_free(TessParquetTest *test);

/*
 * Whether the source checks LIKE with the len bytes of pattern on a
 * string's bytes: fixed parts and % signs, without _ or the escape
 * character.
 */
extern bool tess_parquet_like_checked(const uint8_t *pattern, size_t len);

/*
 * The test of a string column's stored bytes that keeps a clause of kind
 * TESS_PARQUET_TEST_BYTES_EQ to TESS_PARQUET_TEST_NOT_LIKE with the len
 * bytes of value, the string compared or the pattern, or NULL where
 * isnull, which passes no row. A pattern must be one
 * tess_parquet_like_checked takes.
 */
extern bool tess_parquet_bytes_test(const TessParquetColumn *column, int32_t kind,
									const uint8_t *value, size_t len, bool isnull,
									TessParquetTest **out, TessParquetStatus *status);

/*
 * Sets *out where group group of file holds no row that passes test, by
 * what the footer says of column's chunk: its statistics, or, with
 * dictionary, its dictionary page read alone where every data page is
 * encoded through it. The test must be made for the column.
 */
extern bool tess_parquet_group_ruled_out(const TessParquetFile *file,
										 const TessParquetColumn *column,
										 size_t group, const TessParquetTest *test,
										 bool dictionary, bool *out,
										 TessParquetStatus *status);

/*
 * Writes a bit for each row the reader's last window holds, in their
 * order, set where the row passes the test; no value is made.
 */
extern bool tess_parquet_window_test(const TessParquetReader *reader,
									 const TessParquetTest *test,
									 uint64_t *passed, size_t passed_words,
									 TessParquetStatus *status);

/*
 * Checks the text of the rows asked asks of the window (22021, 22001,
 * 54000 at the first row that fails), sets or clears their bits in nulls
 * as tess_parquet_values does, and writes the bytes of the arena their
 * values need; then tess_parquet_text writes each value with its header
 * into the arena, aligned to 4 bytes, and its Datum, the value's address,
 * into values, leaving the places of the other rows as they were. A read
 * or a check that fails drops the text sized: tess_parquet_text then
 * fails.
 */
extern bool tess_parquet_text_size(TessParquetReader *reader,
								   const uint64_t *asked, size_t asked_words,
								   uint64_t *nulls, size_t nulls_words,
								   size_t *bytes, TessParquetStatus *status);
extern bool tess_parquet_text(TessParquetReader *reader, uint8_t *arena,
							  size_t arena_len, uint64_t *values,
							  size_t values_len, TessParquetStatus *status);

/*
 * Where a window's bytes form goes: arrays of len entries, a row of the
 * window each, which tess_parquet_bytes fills for each row asked that is
 * not NULL, indexes only for a window read through a dictionary (it may be
 * NULL otherwise); then the window's count of dictionary values and the
 * reader's number of its array of values, 1 first and anew for each other
 * array, both 0 for a plain window.
 */
typedef struct TessParquetBytes
{
	const uint8_t **data;
	uint32_t   *lengths;
	int32_t    *indexes;
	size_t		len;
	uint32_t	nvalues;
	uint64_t	number;
} TessParquetBytes;

/* A reference to a window's array, which keeps its bytes where they are. */
typedef struct TessParquetHold TessParquetHold;

/*
 * Gives the rows asked asks of the window in the bytes form, checked as
 * tess_parquet_text_size checks them (22021, 22001, 54000 at the first row
 * that fails, and no row not asked): each row's place of its bytes in the
 * window's buffers, never NULL, its count and, through a dictionary, its
 * index; sets or clears their bits in nulls as tess_parquet_values does;
 * and writes into hold a reference that keeps those bytes where they are,
 * whatever the reader reads after, until tess_parquet_hold_free frees it.
 * The caller sets the arrays and len of bytes and initializes the arrays'
 * entries, as it does nulls; nvalues and number are written. On a failure
 * no output is written and no hold made. Every hold is the caller's to
 * free, after an error too: a caller arranges the freeing before the call,
 * as by a callback of the memory context the hold lives for.
 */
extern bool tess_parquet_bytes(TessParquetReader *reader,
							   const uint64_t *asked, size_t asked_words,
							   uint64_t *nulls, size_t nulls_words,
							   TessParquetBytes *bytes, TessParquetHold **hold,
							   TessParquetStatus *status);
extern void tess_parquet_hold_free(TessParquetHold *hold);

/*
 * The reading of the groups of rows of a file, a group at a time, for the
 * ncolumns mapped columns columns, which the calls name by their places
 * in the array; a window holds at most window_rows rows, 4096 at most.
 * The group keeps its own references to the file and the columns, which
 * the caller may free after the call. Each column gets its reader at its
 * first ask in a group, and keeps the arrays of a window across groups.
 */
extern bool tess_parquet_group(const TessParquetFile *file,
							   const TessParquetColumn *const *columns,
							   size_t ncolumns, size_t window_rows,
							   TessParquetGroup **out,
							   TessParquetStatus *status);
extern void tess_parquet_group_free(TessParquetGroup *group);

/*
 * Aims the group at the file's group number, to read the rows a selection
 * of selection_words words over the group sets, copied, or every row
 * where selection is NULL. What it read of the group before is dropped.
 * Any call of the group that fails leaves it aimed at no group: every
 * call but this one and the free fails then, XX000. A group read with no
 * selection, past the rows whose mask one allocation of PostgreSQL's
 * holds, fails at the first ask of a column, 54000.
 */
extern bool tess_parquet_group_start(TessParquetGroup *group, size_t number,
									 const uint64_t *selection,
									 size_t selection_words,
									 TessParquetStatus *status);

/*
 * The rows a call asks of a window: the window's first row in the group
 * and its rows, at most the group's window; n rows, at the places places
 * of the window, or, where places is NULL, at the n places that follow
 * from first; and need, a mask of need_words words over the n rows, set
 * for the rows whose values to make. The outputs of a row not needed stay
 * as they were. A row needed must be one the group's selection sets.
 */
typedef struct TessParquetRows
{
	uint64_t	window;
	size_t		len;
	const uint16_t *places;
	size_t		first;
	size_t		n;
	const uint64_t *need;
	size_t		need_words;
} TessParquetRows;

/*
 * Makes the rows asked of column, for a type passed by value, into Datum
 * words: of each row needed, in the order asked, its word into values and
 * whether it is NULL into isnull, a word of 0 for a NULL row; arrays of
 * at least n entries, of len. Reads the window where the column's reader
 * does not hold those rows, and sets *read then.
 */
extern bool tess_parquet_group_values(TessParquetGroup *group, size_t column,
									  const TessParquetRows *rows,
									  uint64_t *values, bool *isnull,
									  size_t len, bool *read,
									  TessParquetStatus *status);

/*
 * Checks the text of the rows asked of column (22021, 22001, 54000 at the
 * first row that fails), writes of each row needed whether it is NULL
 * into isnull, and the bytes of the arena their values need into bytes;
 * reads as tess_parquet_group_values does. Then tess_parquet_group_text
 * writes each value with its header into the arena, aligned to 4 bytes,
 * and of each row needed, in the order asked, its Datum, the value's
 * address, 0 for a NULL row, into values. Any other call on the column,
 * or a failure, drops the text sized: tess_parquet_group_text then fails.
 */
extern bool tess_parquet_group_text_size(TessParquetGroup *group,
										 size_t column,
										 const TessParquetRows *rows,
										 bool *isnull, size_t len,
										 size_t *bytes, bool *read,
										 TessParquetStatus *status);
extern bool tess_parquet_group_text(TessParquetGroup *group, size_t column,
									uint8_t *arena, size_t arena_len,
									uint64_t *values, size_t len,
									TessParquetStatus *status);

/*
 * Gives the rows asked of column in the bytes form, checked as
 * tess_parquet_group_text_size checks them: of each row needed, in the
 * order asked, whether it is NULL into isnull, and into the arrays of
 * bytes, of len entries at least n, indexes among them, the place of its
 * bytes in the window's buffers, never NULL, their count and, through a
 * dictionary, its index; a NULL row gets NULL, 0 and 0. Writes nvalues
 * and number as tess_parquet_bytes does, and into hold a reference that
 * keeps those bytes where they are until tess_parquet_hold_free frees
 * it, or NULL where no row is needed; reads as tess_parquet_group_values
 * does. On a failure no output is written and no hold made. Every hold is the caller's to free, as
 * tess_parquet_bytes says.
 */
extern bool tess_parquet_group_bytes(TessParquetGroup *group, size_t column,
									 const TessParquetRows *rows,
									 bool *isnull, TessParquetBytes *bytes,
									 TessParquetHold **hold, bool *read,
									 TessParquetStatus *status);

/*
 * Forgets the window column holds, so that its next ask reads it again,
 * behind the reader where it went past it: for the suites, which so
 * replace the arrays an earlier ask's bytes point into.
 */
extern bool tess_parquet_group_test_forget(TessParquetGroup *group,
										   size_t column,
										   TessParquetStatus *status);

/*
 * The references of tess_parquet_bytes the calling thread, a backend, made
 * and has not freed, for the tests of their lifetime.
 */
extern uint64_t tess_parquet_test_holds(void);

/* Raises a panic inside the reader, for the test of the boundary. */
extern bool tess_parquet_test_panic(TessParquetStatus *status);

#endif							/* TESSERA_PARQUET_READER_H */

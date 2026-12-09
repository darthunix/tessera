/*
 * Strings as the text functions read them: the C entry points of the Rust
 * kernels (tessera_kernels::text) for kernels/text.c, and those of
 * regular expressions over the crate pg-regex for kernels/regexp.c, a
 * word of 64 rows a call. A string is read in
 * place behind its Datum, a varlena of either header, or from a column in
 * the bytes form (tessera/batch.h), whose strings are all in place; a
 * compressed or external value is left in rest, for the caller to unpack
 * and hand back as a column of its own. Characters count as the database encoding counts
 * them: a byte each or UTF-8 (TessTextChars); other multibyte encodings
 * stay with the core's functions.
 *
 * The calls follow tessera/kernels.h: they never raise ERROR nor call
 * PostgreSQL, and return a status. They read the selected rows alone,
 * whose NULL flags and non-NULL values must be initialized; a scalar
 * argument must be read in place (unpacked by the caller). Every mask has
 * the selection's row count, and so has every array but those of a word.
 */
#ifndef TESSERA_TEXT_H
#define TESSERA_TEXT_H

#include "postgres.h"

#include "tessera/kernels.h"

/*
 * An argument: a column of Datum values, a column in the bytes form, or a
 * scalar Datum with neither; never both columns.
 */
typedef struct TessTextArg
{
	const TessDatumColumn *column;
	Datum		scalar;
	const TessBytesColumn *bytes;
} TessTextArg;

/* How the database encoding counts characters. */
typedef enum TessTextChars
{
	TESS_CHARS_BYTES = 0,
	TESS_CHARS_UTF8 = 1
} TessTextChars;

/* A length of tess_text_lengths. */
typedef enum TessTextLength
{
	TESS_LENGTH_CHARS = 0,
	/* A bpchar's characters without its trailing spaces. */
	TESS_LENGTH_BPCHAR_CHARS = 1,
	TESS_LENGTH_OCTETS = 2
} TessTextLength;

/* A piece of tess_text_pieces. */
typedef enum TessTextPiece
{
	/* substring(s, first[, second]), the length when has_second */
	TESS_PIECE_SUBSTRING = 0,
	/* left(s, first) */
	TESS_PIECE_LEFT = 1,
	/* right(s, first) */
	TESS_PIECE_RIGHT = 2,
	/* rtrim, ltrim and btrim of spaces */
	TESS_PIECE_RTRIM = 3,
	TESS_PIECE_LTRIM = 4,
	TESS_PIECE_BTRIM = 5
} TessTextPiece;

/*
 * Narrow rows to the rows where two strings are equal (equal) or not, a
 * bpchar's without its trailing spaces; a row with a NULL leaves, a row
 * with a string not in place leaves too and is set in rest, whose other
 * bits are cleared.
 */
extern TessStatusCode tess_text_compare(bool equal, bool bpchar,
										const TessTextArg *left,
										const TessTextArg *right,
										TessRowMask *rows,
										TessRowMask *rest,
										TessStatus *status);

/*
 * starts_with of a column, of either form, and len bytes of prefix, rest
 * as above. So for every function below that takes a column.
 */
extern TessStatusCode tess_text_starts_with(const TessTextArg *column,
											const char *prefix,
											Size len,
											TessRowMask *rows,
											TessRowMask *rest,
											TessStatus *status);

/*
 * LIKE (or, negate, NOT LIKE) of a column and len bytes of a pattern of
 * literals and %, matched by its pieces, rest as above; *simple false, and
 * nothing done, for a pattern with _ or an escape, or of too many pieces,
 * which the core's function matches.
 */
extern TessStatusCode tess_text_like(const TessTextArg *column,
									 const char *pattern,
									 Size len,
									 bool negate,
									 TessRowMask *rows,
									 TessRowMask *rest,
									 bool *simple,
									 TessStatus *status);

/*
 * The lengths of the selected rows' strings into values: non_nulls gets
 * the rows without NULL, rest those of them whose string is not in place.
 */
extern TessStatusCode tess_text_lengths(TessTextLength length,
										TessTextChars chars,
										const TessTextArg *column,
										const TessRowMask *rows,
										int32 *values,
										TessRowMask *non_nulls,
										TessRowMask *rest,
										TessStatus *status);

/*
 * The bounds of a piece of the selected rows' strings, as the core's
 * text_substring, text_left, text_right and trims take them: the first
 * byte in starts and the bytes in lengths, the masks as above; a
 * substring of negative length fails with TESS_ERROR_DATA_EXCEPTION,
 * 22011 "negative substring length not allowed", at the first row
 * without NULL.
 */
extern TessStatusCode tess_text_pieces(TessTextPiece piece,
									   int32 first,
									   int32 second,
									   bool has_second,
									   TessTextChars chars,
									   const TessTextArg *column,
									   const TessRowMask *rows,
									   int32 *starts,
									   int32 *lengths,
									   TessRowMask *non_nulls,
									   TessRowMask *rest,
									   TessStatus *status);

/*
 * The sort words of the selected rows' strings into words: a string's
 * first eight bytes as a big-endian integer, padded with zero bytes, its
 * top bit flipped, so that words compare as signed integers as the
 * strings' starts do as unsigned bytes; two strings of equal words order
 * by their bytes after the eighth, then by length. non_nulls gets the
 * rows without NULL, rest those of them whose string is not in place,
 * whose words are not written.
 */
extern TessStatusCode tess_text_sort_words(const TessTextArg *column,
										   const TessRowMask *rows,
										   int64 *words,
										   TessRowMask *non_nulls,
										   TessRowMask *rest,
										   TessStatus *status);

/*
 * A pattern and a replacement of regexp_replace(text, text, text)
 * compiled by the crate pg-regex, with the room of the answers of one
 * word's strings: memory of Rust's allocator, not of a memory context. A
 * filter and a match compile an empty replacement, which nothing reads.
 */
typedef struct TessRegex TessRegex;

/*
 * The bits of the flags of tess_regex_compile and tess_regex_compile_filter:
 * TESS_REGEX_CASE_INSENSITIVE compiles a pattern without regard to case, by
 * the table of cases of a TessRegexCollation, and TESS_REGEX_CLASSES by the
 * characters of the classes its table of classes gives.
 * TESS_REGEX_CLASSES_ASCII, set beside TESS_REGEX_CLASSES, says that the
 * table gives alnum over U+0000 to U+007F alone, as Tessera gives it for a
 * bound of a word outside the C character type: the crate reads it for the
 * bounds of a word alone, gives up a string with a character past ASCII
 * where its search would walk it, and refuses a pattern that reads alnum
 * past ASCII, as \w does; the description has no field of it. They
 * combine; a flags word with any other bit fails the call.
 */
#define TESS_REGEX_CASE_INSENSITIVE 0x1
#define TESS_REGEX_CLASSES 0x2
#define TESS_REGEX_CLASSES_ASCII 0x4

/*
 * The classes of a row of a table of classes, whose characters PostgreSQL
 * takes from the collation; the class c is the bit 1 << c of given.
 */
#define TESS_REGEX_CLASS_ALNUM 0
#define TESS_REGEX_CLASS_ALPHA 1
#define TESS_REGEX_CLASS_DIGIT 2
#define TESS_REGEX_CLASS_GRAPH 3
#define TESS_REGEX_CLASS_LOWER 4
#define TESS_REGEX_CLASS_PRINT 5
#define TESS_REGEX_CLASS_PUNCT 6
#define TESS_REGEX_CLASS_SPACE 7
#define TESS_REGEX_CLASS_UPPER 8

/*
 * The most rows of a table of classes, of all its classes together: nine
 * times 4 096, the most ranges of a class that Tessera gives the crate.
 */
#define TESS_REGEX_CLASS_ROWS_MAX 36864

/*
 * The most rows of a table of cases: the characters of a pattern of 4 000
 * bytes and the 128 of ASCII.
 */
#define TESS_REGEX_CASES_MAX 4128

/*
 * The facts of the collation a pattern is compiled by, borrowed for the
 * call alone, as the spec of regexp-functions draws it. Without regard to
 * case, cases points to ncases rows of three uint32, at most
 * TESS_REGEX_CASES_MAX: a character, its lower case and its upper case
 * under the collation, each a Unicode scalar value, the rows ascending
 * strictly by the character; NULL only for no rows. A pattern that needs a
 * character the rows lack is refused. With TESS_REGEX_CLASSES, classes
 * points to nclasses rows of three uint32, at most
 * TESS_REGEX_CLASS_ROWS_MAX: a class given holds, the first and the last
 * character of a range of it, Unicode scalar values, the first not after
 * the last, the rows ascending by the class and then by the first
 * character, the ranges of a class apart; NULL only for no rows. given
 * holds the bit 1 << c of each class c the rows give, a class given with
 * no row holding no character; a pattern that names a class given lacks is
 * refused. Fields after these may come in later versions: struct_size, at
 * least TESS_REGEX_COLLATION_MIN_SIZE, and with TESS_REGEX_CLASSES at least
 * TESS_REGEX_COLLATION_CLASSES_SIZE, says which the caller fills.
 */
typedef struct TessRegexCollation
{
	Size		struct_size;
	const uint32 (*cases)[3];
	Size		ncases;
	const uint32 (*classes)[3];
	Size		nclasses;
	uint32		given;
} TessRegexCollation;

#define TESS_REGEX_COLLATION_MIN_SIZE \
	TESS_ABI_SIZE_INCLUDING_FIELD(TessRegexCollation, ncases)

/* The size through given, 44, which a caller may allocate exactly. */
#define TESS_REGEX_COLLATION_CLASSES_SIZE \
	TESS_ABI_SIZE_INCLUDING_FIELD(TessRegexCollation, given)

/*
 * Compile pattern_len bytes of pattern and replacement_len bytes of
 * replacement into *regex, which the caller owns until it gives it to
 * tess_regex_free, and the bytes it holds into *memory; a NULL *regex
 * and a *memory of 0 when either is longer than 4 000 bytes or is not
 * UTF-8, or the crate refuses the pattern. With TESS_REGEX_CASE_INSENSITIVE
 * in flags, the pattern is read without regard to case by the table of
 * cases of collation, and with TESS_REGEX_CLASSES by its classes, each read
 * only while compiling; without TESS_REGEX_CLASSES no field after ncases is
 * read, and a pattern that names a class whose characters depend on the
 * collation is refused; with no bit, collation is not read and may be
 * NULL. Another bit; TESS_REGEX_CLASSES_ASCII without TESS_REGEX_CLASSES;
 * with a bit a collation that is NULL, not aligned or smaller than
 * TESS_REGEX_COLLATION_MIN_SIZE, or with TESS_REGEX_CLASSES than
 * TESS_REGEX_COLLATION_CLASSES_SIZE; with TESS_REGEX_CASE_INSENSITIVE a
 * count past TESS_REGEX_CASES_MAX, a table NULL or not aligned for a count
 * above 0 or a value that is not a Unicode scalar value; with
 * TESS_REGEX_CLASSES a bit of given past the nine classes, with
 * TESS_REGEX_CLASSES_ASCII a given without alnum, a count past
 * TESS_REGEX_CLASS_ROWS_MAX, a table NULL or not aligned for a count above
 * 0, a row of a class given does not hold, a row that is not a range of
 * Unicode scalar values or, with TESS_REGEX_CLASSES_ASCII, a row of alnum
 * past U+007F; and rows of cases out of order, and rows of
 * classes out of order or ranges of a class that overlap, fail the call in
 * this order, which then writes and keeps nothing. A count is checked
 * before any row is read, and a row's class against the nine before it is
 * used.
 * The one call of these that allocates, once a pattern: Rust's allocator
 * aborts the process when memory runs out, and the bound of 4 000 bytes,
 * those of the rows and the crate's limits bound what compiling asks.
 */
extern TessStatusCode tess_regex_compile(const char *pattern,
										 Size pattern_len,
										 const char *replacement,
										 Size replacement_len,
										 uint32 flags,
										 const TessRegexCollation *collation,
										 TessRegex **regex,
										 Size *memory,
										 TessStatus *status);

/*
 * Compile pattern_len bytes of pattern for a filter, its groups read as
 * groups that do not capture, as the core compiles the pattern of ~, !~
 * and regexp_like, with an empty replacement, into *regex, which the
 * caller owns until it gives it to tess_regex_free, and the bytes it
 * holds into *memory; a NULL *regex and a *memory of 0 when the pattern
 * is longer than 4 000 bytes or is not UTF-8, or the crate refuses it.
 * It reads flags and collation, fails, and allocates as tess_regex_compile
 * does.
 */
extern TessStatusCode tess_regex_compile_filter(const char *pattern,
												Size pattern_len,
												uint32 flags,
												const TessRegexCollation *collation,
												TessRegex **regex,
												Size *memory,
												TessStatus *status);

/*
 * Free a value of tess_regex_compile or of tess_regex_compile_filter;
 * NULL does nothing.
 */
extern void tess_regex_free(TessRegex *regex);

/*
 * The answers of the strings of word `word` of rows, its rows 64 * word
 * to 64 * word + 63, put into regex within budget steps of the crate, and
 * the bytes of their results into *length, measured within the same
 * budget. Word `word` of non_nulls gets the selected rows without NULL,
 * that of rest those of them whose string is not in place, that of
 * unfinished the rows whose strings the budget did not let the call answer
 * and measure, the strings from the first such on, whose results are not
 * counted, and that of given_up the rows whose string the crate gave up,
 * as it holds a byte past ASCII that a bound of a word cannot read, all
 * before the first row not finished, whose results are not counted
 * either; the other words of the four masks are left as they were. The
 * answers kept, of the strings answered and not given up, are packed in
 * regex in the order of their rows. The rows the call answered, in
 * non_nulls but in none of rest, unfinished and given_up, are those
 * tess_text_regexp_write then writes. The call does
 * at most budget steps and one unit of the crate's work: a unit is at most
 * one more step than the longest string has bytes, or the replacement's
 * longest run of text. scratch holds scratch_words words, written before
 * the call to any value: one for each 64 bytes of the longest string in
 * place, and one more. A shorter scratch, or a word past the mask, fails
 * the call, which then writes nothing. A call that succeeds takes no
 * memory.
 */
extern TessStatusCode tess_text_regexp_find(TessRegex *regex,
											const TessTextArg *column,
											const TessRowMask *rows,
											uint32 word,
											uint64 *scratch,
											Size scratch_words,
											Size budget,
											Size *length,
											TessRowMask *non_nulls,
											TessRowMask *rest,
											TessRowMask *unfinished,
											TessRowMask *given_up,
											TessStatus *status);

/*
 * The results of rows, the rows the last tess_text_regexp_find of regex
 * answered with the same column and word, written one after another into
 * buffer within budget steps of the crate, and the end of each, in bytes
 * from the buffer's start, into ends[i], i the row's place in the word:
 * ends has 64 slots, and those of the other rows are left as they were.
 * length is the length that find gave, which buffer, buffer_len bytes
 * written before the call to any value, must hold: the call checks it
 * before it writes a byte, and each piece against the buffer as it copies
 * it. Given the find's rows, length and budget, the write takes the steps
 * the find's sizing took, and so writes every row: the k-th of the rows
 * is the k-th answered and not given up, whose answer the find packed
 * k-th. A buffer shorter than
 * length, or a word past the mask, fails the call, which then writes
 * nothing; other rows, another length or a smaller budget may fail it
 * after a part of the results is written, the buffer then undefined, but
 * it never writes past the buffer. A call that succeeds takes no memory.
 */
extern TessStatusCode tess_text_regexp_write(const TessRegex *regex,
											 const TessTextArg *column,
											 const TessRowMask *rows,
											 uint32 word,
											 Size budget,
											 Size length,
											 char *buffer,
											 Size buffer_len,
											 Size *ends,
											 TessStatus *status);

/*
 * As tess_text_regexp_find, for the matches searched from `start`, the
 * characters of each string before its first search, and of them for
 * match `n`, 1 for the first, or for every match for 0, within budget
 * steps of the crate. Of regexp_replace, start is the function's start
 * less one and n its count: every value of either is valid here, so the
 * caller rejects a start below 1 and a negative count before the call,
 * as the core does. The first string is searched and sized before any
 * other, so a call whose lowest row in unfinished is the first string it
 * searched has spent its whole budget on that string; a row given up
 * before it took a part of the budget. For n of 1 the strings go in
 * parts of 1, 1, 2, 4 and on, each searched together and then sized
 * together, as tess_text_regexp_find does, until a part is not finished;
 * for any other n each string is searched and sized in turn. For
 * n of 1 or more the answers of the strings answered are kept in regex;
 * for 0 each string's length is counted by replacing every match, which
 * the write does again. Word `word` of given_up gets the rows whose
 * string the crate gave up, past its own budget of work or past ASCII,
 * which no budget of a call finishes, all before the first row not
 * finished; their results are not counted, nor those of the rows in
 * unfinished, and neither are kept for the write, the answers kept
 * packed in the order of their rows. The rows the call answered, in
 * non_nulls but in none of rest, unfinished and given_up, are those
 * tess_text_regexp_write_from then writes. scratch as for
 * tess_text_regexp_find; a shorter scratch, or a word past the mask,
 * fails the call, which then writes nothing. A call that succeeds takes
 * no memory.
 */
extern TessStatusCode tess_text_regexp_find_from(TessRegex *regex,
												 const TessTextArg *column,
												 const TessRowMask *rows,
												 uint32 word,
												 Size start,
												 Size n,
												 uint64 *scratch,
												 Size scratch_words,
												 Size budget,
												 Size *length,
												 TessRowMask *non_nulls,
												 TessRowMask *rest,
												 TessRowMask *unfinished,
												 TessRowMask *given_up,
												 TessStatus *status);

/*
 * The results of rows, the rows the last tess_text_regexp_find_from of
 * regex answered with the same column and word, written as
 * tess_text_regexp_write writes them, given the same start, n and budget,
 * a scratch area as the find's, and the length it found: for n of 1 or
 * more from the answers kept in regex, for 0 by replacing every match
 * again over scratch. A buffer shorter than length, a scratch area
 * shorter than the find's must be, or a word past the mask fails the
 * call before a byte is written.
 *
 * The write trusts its arguments to be the find's: neither the start nor
 * n can be checked without state kept between the two calls. It checks
 * each piece against buffer_len as it copies it, so it never writes past
 * the buffer: with other arguments it fails with a status where its
 * results do not fit the buffer or the budget, the buffer then undefined,
 * and gives results of no meaning where they fit. A call that succeeds
 * takes no memory.
 */
extern TessStatusCode tess_text_regexp_write_from(const TessRegex *regex,
												  const TessTextArg *column,
												  const TessRowMask *rows,
												  uint32 word,
												  Size start,
												  Size n,
												  uint64 *scratch,
												  Size scratch_words,
												  Size budget,
												  Size length,
												  char *buffer,
												  Size buffer_len,
												  Size *ends,
												  TessStatus *status);

/*
 * Narrow word `word` of rows, its rows 64 * word to 64 * word + 63, to
 * the rows whose string holds a match of regex, a value of
 * tess_regex_compile_filter, or, negate, holds none, found within budget
 * steps of the crate as tess_text_regexp_find bounds its search: a row
 * with NULL leaves, a row whose string is not in place leaves and is set
 * in word `word` of rest, a row whose string the budget did not let the
 * call answer, the strings from the first such on, leaves and is set in
 * word `word` of unfinished, and a row whose string the crate gave up
 * past ASCII, before the first row not finished, leaves and is set in
 * word `word` of given_up; the other words of the four masks are left as
 * they were. scratch as for tess_text_regexp_find; a shorter
 * scratch, or a word past the mask, fails the call, which then writes
 * nothing. The answers are put into regex. A call that succeeds takes no
 * memory.
 */
extern TessStatusCode tess_text_regexp_filter(TessRegex *regex,
											  const TessTextArg *column,
											  bool negate,
											  TessRowMask *rows,
											  uint32 word,
											  uint64 *scratch,
											  Size scratch_words,
											  Size budget,
											  TessRowMask *rest,
											  TessRowMask *unfinished,
											  TessRowMask *given_up,
											  TessStatus *status);

/*
 * The pieces regexp_match returns for the strings of word `word` of rows,
 * regex a value of tess_regex_compile with an empty replacement, found
 * within budget steps of the crate as tess_text_regexp_find bounds its
 * search: *pieces gets the pattern's pieces, p, its groups or 1 without
 * groups. Word `word` of matched gets the selected rows whose string
 * holds a match, that of rest those whose string is not in place, that of
 * unfinished those whose string the budget did not let the call answer,
 * the strings from the first such on, and that of given_up those whose
 * string the crate gave up past ASCII, before the first row not finished,
 * neither of the last two in matched nor with bounds written; the other
 * words of the four masks are left as they were. The bounds
 * of the pieces of each row that matched go to bounds, of bounds_len
 * slots, at least 128 * p, as the spec of regexp-functions draws them:
 * for the row at place i of the word, the start of piece k, in bytes of
 * its string, at slot 2 * (p * i + k) and its end at the next, both
 * SIZE_MAX for a group that takes no part in the match; the slots of the
 * other rows are left as they were. A piece is the match for a pattern
 * without groups, else the group of its number, from 1. scratch as for
 * tess_text_regexp_find; a shorter scratch, fewer slots of bounds, or a
 * word past the mask fails the call, which then writes nothing. The
 * answers are put into regex. A call that succeeds takes no memory.
 */
extern TessStatusCode tess_text_regexp_match(TessRegex *regex,
											 const TessTextArg *column,
											 const TessRowMask *rows,
											 uint32 word,
											 uint64 *scratch,
											 Size scratch_words,
											 Size budget,
											 Size *bounds,
											 Size bounds_len,
											 uint32 *pieces,
											 TessRowMask *matched,
											 TessRowMask *rest,
											 TessRowMask *unfinished,
											 TessRowMask *given_up,
											 TessStatus *status);

#endif							/* TESSERA_TEXT_H */

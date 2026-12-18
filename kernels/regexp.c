/*
 * Regular expressions as batch functions, over a string column and a
 * pattern that is a scalar, under a deterministic collation
 * (TESS_FUNCTION_DETERMINISTIC_COLLATION), the column read in the bytes
 * form where the expression gives it: regexp_replace(text, text, text), a
 * value of text with a replacement that is a scalar too, and its forms with
 * flags, a start and a count, (text, text, text, text), (text, text, text,
 * int4), (text, text, text, int4, int4) and (text, text, text, int4, int4,
 * text), whose flags, start and count are scalars too; regexp_match(text,
 * text) and regexp_match(text, text, text), whose flags are a scalar too,
 * values of text[], and their subscript by a constant, (regexp_match(s,
 * p))[n], a value of text (TESS_FUNCTION_SUBSCRIPT); substring(text,
 * text), substring(s FROM p), a value of text; and the filters, ~, !~,
 * ~* and !~* of text and of char(n), regexp_like(text, text) and
 * regexp_like(text, text, text), predicates. The flags of a call are read
 * for each batch (read_flags): g, of regexp_replace alone, i and c; ~* and
 * !~* are calls without regard to case.
 *
 * The crate pg-regex computes them through the entry points of
 * tessera/text.h: a pattern compiled once into a TessRegex, by
 * tess_regex_compile with its replacement for regexp_replace and with an
 * empty one for regexp_match and substring, which share it, by
 * tess_regex_compile_filter, its groups read as groups that do not capture
 * as the core compiles a filter's, for a filter; the forms of regexp_replace
 * share the value of regexp_replace(text, text, text), and the forms of
 * regexp_like and regexp_match with flags those without, as the core
 * compiles the pattern alike for empty flags, for g and for flags whose
 * last of i and c is c, and ~* and !~* the value of regexp_like with i. A
 * pattern without regard to case is compiled by its table of cases, the
 * lower and upper case of its characters and of ASCII under the call's
 * collation, built once a compiling (regex_cases), on PostgreSQL 18 by a
 * copy of its strategies. A pattern that names a class whose characters
 * depend on the collation, \d, \s, \w, their complements or [:name:] of
 * one of the nine, or a bound of a word, which reads alnum, as a scan of
 * its bytes finds (regex_classes_named), is compiled first with no class,
 * and, where the crate refuses it so, again by the characters of the
 * classes it names under the call's collation, built once a compiling by
 * the core's test of one character over every character, or alnum over
 * ASCII alone for a bound outside the C character type, with the bit
 * TESS_REGEX_CLASSES_ASCII (regex_classes), on PostgreSQL 18 by a copy of
 * its strategies, and given neither on 18 under ICU nor past
 * REGEXP_CLASS_RANGES ranges, where the crate refuses the pattern. Then,
 * for each word of 64
 * rows, regexp_replace finds into the compiled value and writes the results
 * into a buffer, copied here into text values of the call's context: the
 * first match from the string's start by the find of today, any other
 * start and count by the find from a start (replace_form), which gives up
 * a string past its own budget of work to the core's function, as every
 * call of the crate gives it a string past ASCII of a pattern whose bounds
 * of a word read an alnum that holds characters past it;
 * regexp_match gets the bounds of the pieces of each row that matched, of
 * which the array is made here as the core makes it, or of which the
 * subscript copies the text of piece n, the array's size checked first in
 * either case as the core checks it, or once for the word where an array
 * of its longest string could not pass the limit, and substring that of
 * the first piece; a filter narrows the word of its rows. Each call of the
 * crate works within a budget of its steps, tessera.regexp_call_budget
 * thousands, which the nodes' module defines and the step reads once a
 * call, found by its name once a backend (regex_call_budget), and says
 * which rows it did not finish: the step calls again from the first of
 * them, each row alone once a call over several rows has
 * finished none, and gives the core's function a row that a call over it
 * alone does not finish, or, of the find from a start, which takes its
 * first string alone first, the first string of a call that finished none
 * (crate_word). It checks for interrupts before each call of the
 * crate, a write among them ("regexp word"), before each row it gives the
 * core's function ("regexp core row"), before it unpacks each compressed or
 * external value ("regexp unpack"), and before it makes each row's result
 * ("regexp results"), and before each REGEXP_CLASS_BLOCK characters of a
 * class it builds ("regexp class"), so that a cancel waits for one of
 * these at most. The
 * compiled values are
 * kept for the process in a cache of entries found by the collation, the
 * use of the pattern (the calls it serves, which says how the crate
 * compiles it), whether case matters, and the bytes of the pattern and of
 * the replacement, bounded by the memory of its entries.
 *
 * The call's own core function (textregexreplace_noopt, textregexreplace,
 * textregexreplace_extended under its three names, regexp_match_no_flags
 * or regexp_match, with array_get_element for a subscript,
 * textregexsubstr, textregexeq, textregexne, texticregexeq,
 * texticregexne, regexp_like_no_flags or regexp_like) under the call's
 * collation, with every argument of the call but a subscript, computes
 * rows a row at a time: all of a call when the server is not in UTF-8,
 * when the call has no collation, for a pattern or a replacement past
 * REGEXP_KEY_LONGEST bytes, for flags with a letter other than g, i and c,
 * or with g but of regexp_replace, a start below 1 and a count below 0, of
 * which it raises the errors, for a pattern the crate refused, for a
 * pattern without regard to case whose cases Tessera does not give the
 * crate, on PostgreSQL 18 under ICU, marked as its entry is made, and where
 * a case is not a Unicode scalar value, marked as it compiles
 * (regex_cases), and while the core has
 * computed fewer rows of the entry than the setting
 * tessera.regexp_compile_rows says; a string past its own budget of work in
 * the crate, a string that a whole budget of a call does not finish alone,
 * and a string the crate gives up as it holds a character past ASCII, of a
 * pattern whose bounds of a word read an alnum that holds characters past
 * it; and a word with a string longer than
 * the core takes, or, of regexp_replace, the rows of a word from the call
 * whose results bring the word's past one allocation. So the core
 * compiles every pattern first, with the
 * call's own flags, and raises its errors at the first row it evaluates. It
 * runs through a call frame of the step's own, in a scratch context reset
 * after each row of a value, whose result is copied into the call's
 * context, and, of a predicate, after the rows of a word it computes
 * together or a row that leaves it past REGEXP_SCRATCH_KEPT.
 *
 * A compressed or external value the crate leaves: it is detoasted here
 * for its row and computed as a column of that one row, in calls of its
 * own. In builds with
 * assertions each row the crate computes is compared with the core's
 * function.
 *
 * The call's context of a filter lives for the whole query, so every step
 * frees what it takes there before the call returns: its scratch area, its
 * scratch context and the values it makes of a row.
 *
 * The lookup of a call's entry (regex_step_start), the step's scratch
 * context (step_scratch), the rows of the core (core_call, core_reset,
 * core_row, core_word, core_rows), the longest string of a word
 * (longest_in_place), the calls of the crate over a word (crate_word), the
 * unpacking of a compressed value (unpacked_rows) and the rows of a call
 * (step_rows) are the parts every step of a regular expression shares;
 * each function gives them its call of the crate over the rows of a word
 * (replace_call, match_call, filter_call).
 */
#include "postgres.h"

#if PG_VERSION_NUM < 190000
#include <wctype.h>
#endif

#include "catalog/pg_collation_d.h"
#include "catalog/pg_type_d.h"
#include "common/hashfn.h"
#include "common/int.h"
#if PG_VERSION_NUM < 190000 && TESS_PG_MAJOR >= 18
#include "common/unicode_case.h"
#include "common/unicode_category.h"
#endif
#include "fmgr.h"
#include "lib/ilist.h"
#include "mb/pg_wchar.h"
#include "miscadmin.h"
#include "port/pg_bitutils.h"
#include "utils/array.h"
#include "utils/builtins.h"
#include "utils/datum.h"
#include "utils/fmgroids.h"
#include "utils/fmgrprotos.h"
#include "utils/guc.h"
#include "utils/guc_tables.h"
#include "utils/hsearch.h"
#include "utils/lsyscache.h"
#include "utils/memutils.h"
#include "utils/pg_locale.h"

#include "tessera/runtime_loop.h"
#include "tessera/text.h"

#include "internal.h"

/*
 * The longest pattern or replacement the cache keeps: the crate refuses a
 * pattern past 1 000 characters anyway.
 */
#define REGEXP_KEY_LONGEST 4000

/*
 * The longest string the core's function takes: it turns the string, and
 * one character more, into 4-byte characters in one allocation.
 */
#define REGEXP_STRING_LONGEST (MaxAllocSize / sizeof(pg_wchar) - 1)

/* The bound of the cache's memory, but for a test (tess_regexp_test_bound). */
#define REGEXP_CACHE_BOUND ((Size) 64 * 1024 * 1024)

/* The rows of an entry the core computes first, when the setting is not defined. */
#define REGEXP_COMPILE_ROWS 1024

/* The budget of a call of the crate, in thousands of its steps, when the setting is not defined. */
#define REGEXP_CALL_BUDGET 125506

/* A batch's rows whose mask the call keeps on its stack. */
#define REGEXP_STACK_ROWS 1024

/* The most arguments of a call whose core's function a step calls: regexp_replace's six. */
#define REGEXP_CORE_ARGS 6

/* The most pieces of a match: the crate takes at most 32 groups. */
#define REGEXP_PIECES 32

/* The slots of the bounds of a word's matches, two a piece of 64 rows. */
#define REGEXP_BOUNDS (2 * 64 * REGEXP_PIECES)

/* The most a predicate's rows of the core keep in the scratch context between rows. */
#define REGEXP_SCRATCH_KEPT ((Size) 1024 * 1024)

/*
 * The use of a pattern, a part of an entry's key: which way the crate
 * compiles the pattern and which calls the entry serves. The core compiles
 * a pattern with the flags of the call's function, so each use counts its
 * own rows of the core before the crate compiles the pattern for it.
 */
typedef enum RegexUse
{
	/* regexp_replace: the pattern with the call's replacement. */
	REGEX_USE_REPLACE,
	/* ~, !~ and regexp_like: the pattern without its groups, no replacement. */
	REGEX_USE_FILTER,
	/* regexp_match and substring: the pattern with its groups, no replacement. */
	REGEX_USE_MATCH
} RegexUse;

/*
 * The key of an entry: the call's collation, the use of the pattern,
 * whether case matters, as the core compiles a pattern with REG_ICASE
 * apart, and the bytes of the pattern and of the replacement, empty but
 * for a replacement's use; of the caller for a lookup, and the entry's own
 * copies, in one allocation, in the cache.
 */
typedef struct RegexKey
{
	uint32		hash;
	Oid			collation;
	RegexUse	use;
	bool		icase;
	uint32		pattern_len;
	uint32		replacement_len;
	const char *pattern;
	const char *replacement;
} RegexKey;

typedef struct RegexEntry
{
	/* First, as the hash table wants it. */
	RegexKey	key;
	/* Its place in regex_order, the most recently used first. */
	dlist_node	order;
	/* The rows of the entry the core's function computed. */
	int64		core_rows;
	/* The compiled value, or NULL: not compiled yet, or refused. */
	TessRegex  *regex;
	bool		refused;
	/* The entry itself, the bytes of its key and its compiled value's. */
	Size		memory;
} RegexEntry;

/*
 * A step's state over one call, on the step's stack. regex_step_start
 * fills it: the call and its column, the entry of its pattern, the copies
 * of its scalars it detoasted into the current context, and the core's
 * function with its count of arguments, the call's own, which a step whose
 * core path differs sets after the start. step_scratch makes the scratch
 * context, a child of the call's context, at the first row that needs it;
 * core_call finds the core's function at the first row of the core;
 * match_call takes the bounds from the call's context at its first call.
 * regex_step_end frees the copies and the bounds and deletes the scratch
 * context before the call returns; an error raised in between frees the
 * scratch context with the call's context, its parent. The entry belongs
 * to the cache, and the arena's blocks are the call's results.
 */
typedef struct RegexStep
{
	TessFunctionCall *call;
	TessTextArg arg;
	/* The entry, or NULL: the crate's answers are not the core's here. */
	RegexEntry *entry;
	struct varlena *pattern_copy;
	struct varlena *replacement_copy;
	/* Text results, in blocks of the call's context. */
	TextArena	arena;
	/* NULL until step_scratch. */
	MemoryContext scratch;
	/* The core's function, over the column's row and the first scalars. */
	Oid			core_function;
	int			core_nargs;
	/* Found at the first row of the core: fn_addr is NULL until then. */
	FmgrInfo	core;
	/* The value core_call made of a row of the bytes form, until core_reset. */
	struct varlena *made;
	/* The bounds of a word's matches, REGEXP_BOUNDS slots, or NULL. */
	Size	   *bounds;
	/* The piece match_call gives each row that matched, counted from 1. */
	int			piece;
	/* A subscript's call: the core's result is an array, its element piece the row's. */
	bool		subscript;
	/* The steps of the crate each call takes (regex_call_budget), once the crate computes. */
	Size		budget;
	/*
	 * Of regexp_replace (replace_form): the characters before the first
	 * search and the match to replace, 0 for every one; from, whether the
	 * find from a start takes them, which searches and sizes its first
	 * string before any other, rather than the find of today, which takes
	 * the first match from the string's start.
	 */
	Size		start;
	Size		n;
	bool		from;
} RegexStep;

/*
 * The counts of the cache: its entries and their memory, and, since the
 * process began, the patterns compiled, those the crate refused, the rows
 * the crate computed, the strings it gave up to the core's function, past
 * their own budget of work or as strings a whole budget of a call did not
 * finish alone, and its calls over the rows of a word that search, a find,
 * a filter or a match, a write aside. The kernels' test module reads them.
 */
typedef enum RegexCount
{
	REGEX_ENTRIES,
	REGEX_MEMORY,
	REGEX_COMPILED,
	REGEX_REFUSED,
	REGEX_CRATE_ROWS,
	REGEX_GIVEN_UP,
	REGEX_CALLS,
	REGEX_COUNTS
} RegexCount;

static HTAB *regex_cache = NULL;
static dlist_head regex_order = DLIST_STATIC_INIT(regex_order);
static Size regex_bound = REGEXP_CACHE_BOUND;
static int64 regex_counts[REGEX_COUNTS];
/* The largest array of regexp_match, as one allocation holds, but for a test. */
static Size array_limit = MaxAllocSize;
/* The most bytes of a word's results the crate makes, one allocation's, but for a test. */
static Size results_limit = MaxAllocSize;

static TessStatusCode regexp_replace_evaluate(TessFunctionCall *call);
static TessStatusCode regexp_match_evaluate(TessFunctionCall *call);
static TessStatusCode regexp_filter_evaluate(TessFunctionCall *call);

#define REGEXP_FLAGS (TESS_FUNCTION_STRICT | TESS_FUNCTION_DETERMINISTIC_COLLATION | \
					  TESS_FUNCTION_BYTES)

/* regexp_replace, without flags and in its forms with flags, a start and a count. */
#define REGEXP_REPLACE(oid) \
	{TESS_ABI_INITIALIZER(TESS_FUNCTION_ABI_VERSION, TessFunction), \
	 .funcid = (oid), .kind = TESS_FUNCTION_VALUE, \
	 .result_format = TESS_RESULT_DATUM, .flags = REGEXP_FLAGS, \
	 .evaluate = regexp_replace_evaluate}

static const TessFunction regexp_replace_functions[] = {
	REGEXP_REPLACE(F_REGEXP_REPLACE_TEXT_TEXT_TEXT),
	REGEXP_REPLACE(F_REGEXP_REPLACE_TEXT_TEXT_TEXT_TEXT),
#if TESS_PG_MAJOR >= 15
	/* A start, a count and flags came with PostgreSQL 15. */
	REGEXP_REPLACE(F_REGEXP_REPLACE_TEXT_TEXT_TEXT_INT4),
	REGEXP_REPLACE(F_REGEXP_REPLACE_TEXT_TEXT_TEXT_INT4_INT4),
	REGEXP_REPLACE(F_REGEXP_REPLACE_TEXT_TEXT_TEXT_INT4_INT4_TEXT),
#endif
};

/*
 * regexp_match(text, text) and regexp_match(text, text, text), and with
 * one more argument than their own their subscript.
 */
#define REGEXP_MATCH(oid) \
	{TESS_ABI_INITIALIZER(TESS_FUNCTION_ABI_VERSION, TessFunction), \
	 .funcid = (oid), .kind = TESS_FUNCTION_VALUE, \
	 .result_format = TESS_RESULT_DATUM, .flags = REGEXP_FLAGS | TESS_FUNCTION_SUBSCRIPT, \
	 .evaluate = regexp_match_evaluate}

static const TessFunction regexp_match_functions[] = {
	REGEXP_MATCH(F_REGEXP_MATCH_TEXT_TEXT),
	REGEXP_MATCH(F_REGEXP_MATCH_TEXT_TEXT_TEXT),
};

/* substring(text FROM text), whose step is regexp_match's (regexp_match_evaluate). */
static const TessFunction substring_function = {
	TESS_ABI_INITIALIZER(TESS_FUNCTION_ABI_VERSION, TessFunction),
	.funcid = F_SUBSTRING_TEXT_TEXT,
	.kind = TESS_FUNCTION_VALUE,
	.result_format = TESS_RESULT_DATUM,
	.flags = REGEXP_FLAGS,
	.evaluate = regexp_match_evaluate,
};

/*
 * A filter: a string column, text or char(n) with its trailing spaces as
 * the core reads it, and a pattern; of regexp_like(text, text, text), the
 * flags.
 */
#define REGEXP_FILTER(oid) \
	{TESS_ABI_INITIALIZER(TESS_FUNCTION_ABI_VERSION, TessFunction), \
	 .funcid = (oid), .kind = TESS_FUNCTION_PREDICATE, \
	 .result_format = TESS_RESULT_DATUM, .flags = REGEXP_FLAGS, \
	 .evaluate = regexp_filter_evaluate}

static const TessFunction regexp_filter_functions[] = {
	REGEXP_FILTER(F_TEXTREGEXEQ),
	REGEXP_FILTER(F_TEXTREGEXNE),
	REGEXP_FILTER(F_BPCHARREGEXEQ),
	REGEXP_FILTER(F_BPCHARREGEXNE),
	REGEXP_FILTER(F_TEXTICREGEXEQ),
	REGEXP_FILTER(F_TEXTICREGEXNE),
	REGEXP_FILTER(F_BPCHARICREGEXEQ),
	REGEXP_FILTER(F_BPCHARICREGEXNE),
#if TESS_PG_MAJOR >= 15
	/* regexp_like came with PostgreSQL 15. */
	REGEXP_FILTER(F_REGEXP_LIKE_TEXT_TEXT),
	REGEXP_FILTER(F_REGEXP_LIKE_TEXT_TEXT_TEXT),
#endif
};

/*
 * For the kernels' test module, which reaches them by
 * load_external_function, as no module of Tessera links another: the
 * counts in the order of RegexCount, a bound of the cache's memory for a
 * test, a limit of the size of regexp_match's array for a test
 * (match_array_size), and a limit of the bytes of a word's results of
 * regexp_replace for a test (replace_call), 0 for the default of each.
 * None is a function of SQL nor a field of an API table.
 */
PGDLLEXPORT void tess_regexp_test_counts(int64 *counts);
PGDLLEXPORT void tess_regexp_test_bound(Size bound);
PGDLLEXPORT void tess_regexp_test_array_limit(Size limit);
PGDLLEXPORT void tess_regexp_test_results_limit(Size limit);
PGDLLEXPORT bool tess_regexp_test_cases(Oid collation, const char *pattern, int pattern_len,
										uint32 (**rows)[3], Size *nrows);
PGDLLEXPORT bool tess_regexp_test_classes(Oid collation, uint32 named, Size ranges,
										  uint32 (**rows)[3], Size *nrows, uint32 *given);

void
tess_regexp_test_counts(int64 *counts)
{
	memcpy(counts, regex_counts, sizeof(regex_counts));
}

void
tess_regexp_test_bound(Size bound)
{
	regex_bound = bound != 0 ? bound : REGEXP_CACHE_BOUND;
}

void
tess_regexp_test_array_limit(Size limit)
{
	array_limit = limit != 0 ? limit : MaxAllocSize;
}

void
tess_regexp_test_results_limit(Size limit)
{
	results_limit = limit != 0 ? limit : MaxAllocSize;
}

/* A row of a table of cases: a character, its lower case and its upper case. */
typedef uint32 RegexCase[3];

#if PG_VERSION_NUM < 190000
/*
 * PostgreSQL 18 keeps its mapping of one character and its test of a
 * character's class static in regc_pg_locale.c: pg_set_regex_collation
 * chooses a strategy by the collation's ctype_is_c and provider, and
 * pg_wc_tolower, pg_wc_toupper, pg_wc_isalnum and its siblings map and
 * test by it. This is a copy of those strategies a server in UTF-8
 * reaches, over 18's exports and the fields of its pg_locale_t. ICU's,
 * u_tolower, u_isalnum and their siblings, would need ICU linked into this
 * module, which the rule "No collation library of Tessera's own" of
 * string-bytes forbids: its patterns stay with the core
 * (regex_cases_given, regex_classes).
 */
typedef enum CaseStrategy
{
	CASES_C,
	CASES_BUILTIN,
	CASES_LIBC,
	CASES_ICU
} CaseStrategy;

static CaseStrategy
case_strategy(Oid collation, pg_locale_t *locale)
{
#if TESS_PG_MAJOR >= 18
	*locale = pg_newlocale_from_collation(collation);
	if ((*locale)->ctype_is_c)
		return CASES_C;
	if ((*locale)->provider == COLLPROVIDER_BUILTIN)
		return CASES_BUILTIN;
#else
	/*
	 * PostgreSQL 12's pg_set_regex_collation, for a server in UTF-8: the
	 * database's default collation has no pg_locale_t there, and its
	 * strategy is the process's wide functions.
	 */
	*locale = 0;
	if (lc_ctype_is_c(collation))
		return CASES_C;
	if (collation != DEFAULT_COLLATION_OID)
		*locale = pg_newlocale_from_collation(collation);
#endif
	if (*locale != 0 && (*locale)->provider == COLLPROVIDER_ICU)
		return CASES_ICU;
	return CASES_LIBC;
}

/*
 * 18's pg_wc_toupper, or pg_wc_tolower, of c under strategy: libc's wide
 * functions keep the rules of C up to 127 for the default collation, and,
 * where wchar_t is narrower, fall through to its one-byte functions, which
 * leave c past 0xFFFF as it is.
 */
static pg_wchar
case_of(pg_wchar c, pg_locale_t locale, CaseStrategy strategy, bool upper)
{
	switch (strategy)
	{
		case CASES_C:
			break;
		case CASES_BUILTIN:
#if TESS_PG_MAJOR >= 18
			return upper ? unicode_uppercase_simple(c) : unicode_lowercase_simple(c);
#else
			pg_unreachable();
#endif
		case CASES_LIBC:
#if TESS_PG_MAJOR >= 18
			if (locale->is_default && c <= (pg_wchar) 127)
				break;
#else
			/* 12 keeps the rules of C up to 127 for the default collation only. */
			if (locale == 0 && c <= (pg_wchar) 127)
				break;
			if (locale == 0 && (sizeof(wchar_t) >= 4 || c <= (pg_wchar) 0xFFFF))
				return upper ? towupper((wint_t) c) : towlower((wint_t) c);
#endif
			if (sizeof(wchar_t) >= 4 || c <= (pg_wchar) 0xFFFF)
				return upper ? towupper_l((wint_t) c, locale->info.lt) :
					towlower_l((wint_t) c, locale->info.lt);
			return c;
		case CASES_ICU:
			pg_unreachable();
	}
	if (c > (pg_wchar) 127)
		return c;
	return upper ? pg_ascii_toupper((unsigned char) c) : pg_ascii_tolower((unsigned char) c);
}
#endif

/*
 * Whether Tessera gives the crate the cases of collation: on PostgreSQL 18
 * not under ICU (case_strategy), whose entries without regard to case are
 * marked left to the core's function when they are made.
 */
static bool
regex_cases_given(Oid collation)
{
#if PG_VERSION_NUM >= 190000
	return true;
#else
	pg_locale_t locale;

	return case_strategy(collation, &locale) != CASES_ICU;
#endif
}

static int
regex_case_cmp(const void *a, const void *b)
{
	/* A case's first word, read with no cast: gcc's -Wcast-qual takes a
	 * cast to a pointer to a const array as one that drops the const. */
	const uint32 *x = a;
	const uint32 *y = b;

	return pg_cmp_u32(x[0], y[0]);
}

/* Whether c is a Unicode scalar value: not a surrogate, nor past U+10FFFF. */
static inline bool
unicode_scalar(pg_wchar c)
{
	return c <= 0x10FFFF && (c < 0xD800 || c > 0xDFFF);
}

/*
 * The table of cases of a pattern compiled without regard to case, the
 * one place that reaches a collation's rules of characters: the code
 * points of pattern, where it is valid UTF-8, and the 128 of ASCII, which
 * the crate's ranges of letters and digits lie in, ascending with no
 * repeat, each with its lower and its upper case by the collation's
 * mapping of one character, the one the core's allcases and range fold
 * by: pg_towlower and pg_towupper on PostgreSQL 19 and later, the copy of
 * 18's strategies on 18 (case_of). The rows are made in context, *nrows of
 * them, at most TESS_REGEX_CASES_MAX for a pattern of REGEXP_KEY_LONGEST
 * bytes; the caller frees them once the pattern is compiled. False, with
 * no rows, where Tessera does not give the crate the collation's cases
 * (regex_cases_given) or the mapping gives a case that is not a Unicode
 * scalar value, which the C API refuses and no library known gives: the
 * entry's rows are then the core's, which answers by its own sets.
 */
static bool
regex_cases(Oid collation, const char *pattern, int pattern_len, MemoryContext context,
			RegexCase **rows, Size *nrows)
{
	pg_locale_t locale;
	RegexCase  *table;
	Size		n = 0;
	Size		kept = 0;

#if PG_VERSION_NUM < 190000
	CaseStrategy strategy = case_strategy(collation, &locale);

	if (strategy == CASES_ICU)
		return false;
#else
	locale = pg_newlocale_from_collation(collation);
#endif
	table = MemoryContextAlloc(context, (128 + pattern_len) * sizeof(RegexCase));
	for (pg_wchar c = 0; c < 128; c++)
		table[n++][0] = c;
	if (pg_verifymbstr(pattern, pattern_len, true))
		for (int at = 0; at < pattern_len; at += pg_utf_mblen((const unsigned char *) pattern + at))
			table[n++][0] = utf8_to_unicode((const unsigned char *) pattern + at);
	qsort(table, n, sizeof(RegexCase), regex_case_cmp);
	for (Size i = 0; i < n; i++)
	{
		pg_wchar	c = table[i][0];
		pg_wchar	lower;
		pg_wchar	upper;

		if (kept > 0 && table[kept - 1][0] == c)
			continue;
#if PG_VERSION_NUM >= 190000
		lower = pg_towlower(c, locale);
		upper = pg_towupper(c, locale);
#else
		lower = case_of(c, locale, strategy, false);
		upper = case_of(c, locale, strategy, true);
#endif
		if (!unicode_scalar(lower) || !unicode_scalar(upper))
		{
			pfree(table);
			return false;
		}
		table[kept][0] = c;
		table[kept][1] = lower;
		table[kept][2] = upper;
		kept++;
	}
	Assert(kept <= TESS_REGEX_CASES_MAX);
	*rows = table;
	*nrows = kept;
	return true;
}

/*
 * For the kernels' test module: the table of cases of pattern under
 * collation (regex_cases), in the current context, or false.
 */
bool
tess_regexp_test_cases(Oid collation, const char *pattern, int pattern_len, uint32 (**rows)[3],
					   Size *nrows)
{
	return regex_cases(collation, pattern, pattern_len, CurrentMemoryContext, rows, nrows);
}

/* A row of a table of classes: a class, the first and the last character of a range of it. */
typedef uint32 RegexClass[3];

/* The most ranges of a class the step gives the crate: a class of more is not given. */
#define REGEXP_CLASS_RANGES (TESS_REGEX_CLASS_ROWS_MAX / (TESS_REGEX_CLASS_UPPER + 1))

/* The characters of a class tested between two turns of the loop "regexp class". */
#define REGEXP_CLASS_BLOCK 65536

/*
 * A bit of the classes named past the nine: alnum, whose bit is named too,
 * named for a bound of a word alone outside the C character type, built
 * over ASCII alone (regex_classes_named, regex_classes).
 */
#define REGEXP_ALNUM_ASCII (1 << (TESS_REGEX_CLASS_UPPER + 1))

#if PG_VERSION_NUM < 190000
/*
 * The nine classes of 18's static table of ASCII, pg_char_properties, as
 * ranges, ascending by class: the classes of the C character type, which
 * hold no character past U+007F.
 */
static const RegexClass ascii_classes[] = {
	{TESS_REGEX_CLASS_ALNUM, '0', '9'}, {TESS_REGEX_CLASS_ALNUM, 'A', 'Z'},
	{TESS_REGEX_CLASS_ALNUM, 'a', 'z'},
	{TESS_REGEX_CLASS_ALPHA, 'A', 'Z'}, {TESS_REGEX_CLASS_ALPHA, 'a', 'z'},
	{TESS_REGEX_CLASS_DIGIT, '0', '9'},
	{TESS_REGEX_CLASS_GRAPH, '!', '~'},
	{TESS_REGEX_CLASS_LOWER, 'a', 'z'},
	{TESS_REGEX_CLASS_PRINT, ' ', '~'},
	{TESS_REGEX_CLASS_PUNCT, '!', '/'}, {TESS_REGEX_CLASS_PUNCT, ':', '@'},
	{TESS_REGEX_CLASS_PUNCT, '[', '`'}, {TESS_REGEX_CLASS_PUNCT, '{', '~'},
	{TESS_REGEX_CLASS_SPACE, '\t', '\r'}, {TESS_REGEX_CLASS_SPACE, ' ', ' '},
	{TESS_REGEX_CLASS_UPPER, 'A', 'Z'},
};
#endif

/*
 * Whether the class `class` holds the scalar value c under locale, as the
 * core's engine tests one character: by pg_iswalnum and its siblings on
 * PostgreSQL 19 and later; on 18 by the copy of its pg_wc_isalnum and
 * siblings under the collation's strategy (case_strategy), but ICU's, of
 * which Tessera gives no class (regex_classes): the table of ASCII, the
 * builtin provider's properties of Unicode, in POSIX's form where
 * casemap_full is not set, and libc's wide functions, which, where
 * wchar_t is narrower, fall through for c past U+FFFF to its one-byte
 * functions, and these take no character past 255.
 */
#if PG_VERSION_NUM >= 190000
static bool
class_test(int class, pg_wchar c, pg_locale_t locale)
#else
static bool
class_test(int class, pg_wchar c, pg_locale_t locale, CaseStrategy strategy)
#endif
{
#if PG_VERSION_NUM >= 190000
	switch (class)
	{
		case TESS_REGEX_CLASS_ALNUM:
			return pg_iswalnum(c, locale);
		case TESS_REGEX_CLASS_ALPHA:
			return pg_iswalpha(c, locale);
		case TESS_REGEX_CLASS_DIGIT:
			return pg_iswdigit(c, locale);
		case TESS_REGEX_CLASS_GRAPH:
			return pg_iswgraph(c, locale);
		case TESS_REGEX_CLASS_LOWER:
			return pg_iswlower(c, locale);
		case TESS_REGEX_CLASS_PRINT:
			return pg_iswprint(c, locale);
		case TESS_REGEX_CLASS_PUNCT:
			return pg_iswpunct(c, locale);
		case TESS_REGEX_CLASS_SPACE:
			return pg_iswspace(c, locale);
		case TESS_REGEX_CLASS_UPPER:
			return pg_iswupper(c, locale);
	}
#else
#if TESS_PG_MAJOR >= 18
	bool		posix;
#endif

	switch (strategy)
	{
		case CASES_C:
			for (int i = 0; i < lengthof(ascii_classes); i++)
				if (ascii_classes[i][0] == (uint32) class && c >= ascii_classes[i][1] &&
					c <= ascii_classes[i][2])
					return true;
			return false;
		case CASES_BUILTIN:
#if TESS_PG_MAJOR >= 18
			posix = !locale->info.builtin.casemap_full;
			switch (class)
			{
				case TESS_REGEX_CLASS_ALNUM:
					return pg_u_isalnum(c, posix);
				case TESS_REGEX_CLASS_ALPHA:
					return pg_u_isalpha(c);
				case TESS_REGEX_CLASS_DIGIT:
					return pg_u_isdigit(c, posix);
				case TESS_REGEX_CLASS_GRAPH:
					return pg_u_isgraph(c);
				case TESS_REGEX_CLASS_LOWER:
					return pg_u_islower(c);
				case TESS_REGEX_CLASS_PRINT:
					return pg_u_isprint(c);
				case TESS_REGEX_CLASS_PUNCT:
					return pg_u_ispunct(c, posix);
				case TESS_REGEX_CLASS_SPACE:
					return pg_u_isspace(c);
				case TESS_REGEX_CLASS_UPPER:
					return pg_u_isupper(c);
			}
			break;
#else
			pg_unreachable();
#endif
		case CASES_LIBC:
			if (sizeof(wchar_t) < 4 && c > (pg_wchar) 0xFFFF)
				return false;
#if TESS_PG_MAJOR < 18
			/* 12 tests the default collation by the process's wide functions. */
			if (locale == 0)
				switch (class)
				{
					case TESS_REGEX_CLASS_ALNUM:
						return iswalnum((wint_t) c);
					case TESS_REGEX_CLASS_ALPHA:
						return iswalpha((wint_t) c);
					case TESS_REGEX_CLASS_DIGIT:
						return iswdigit((wint_t) c);
					case TESS_REGEX_CLASS_GRAPH:
						return iswgraph((wint_t) c);
					case TESS_REGEX_CLASS_LOWER:
						return iswlower((wint_t) c);
					case TESS_REGEX_CLASS_PRINT:
						return iswprint((wint_t) c);
					case TESS_REGEX_CLASS_PUNCT:
						return iswpunct((wint_t) c);
					case TESS_REGEX_CLASS_SPACE:
						return iswspace((wint_t) c);
					case TESS_REGEX_CLASS_UPPER:
						return iswupper((wint_t) c);
				}
#endif
			switch (class)
			{
				case TESS_REGEX_CLASS_ALNUM:
					return iswalnum_l((wint_t) c, locale->info.lt);
				case TESS_REGEX_CLASS_ALPHA:
					return iswalpha_l((wint_t) c, locale->info.lt);
				case TESS_REGEX_CLASS_DIGIT:
					return iswdigit_l((wint_t) c, locale->info.lt);
				case TESS_REGEX_CLASS_GRAPH:
					return iswgraph_l((wint_t) c, locale->info.lt);
				case TESS_REGEX_CLASS_LOWER:
					return iswlower_l((wint_t) c, locale->info.lt);
				case TESS_REGEX_CLASS_PRINT:
					return iswprint_l((wint_t) c, locale->info.lt);
				case TESS_REGEX_CLASS_PUNCT:
					return iswpunct_l((wint_t) c, locale->info.lt);
				case TESS_REGEX_CLASS_SPACE:
					return iswspace_l((wint_t) c, locale->info.lt);
				case TESS_REGEX_CLASS_UPPER:
					return iswupper_l((wint_t) c, locale->info.lt);
			}
			break;
		case CASES_ICU:
			break;
	}
#endif
	pg_unreachable();
}

/*
 * The classes whose characters depend on the collation that a pattern
 * names, as the bits 1 << c of the classes c, by a scan of its bytes that
 * does not parse it: \d and \D name digit, \s and \S space, and \w and \W
 * alnum, each an escape after an odd run of backslashes, so that \\d names
 * none; [:name:] names the class of each of the nine names, and [:word:]
 * alnum, which word is with _; read without regard to case, icase, upper
 * and lower name alpha alone, as the crate reads them so. A name outside a
 * bracket expression, as in [:alpha:]x, names its class too: the first
 * try, with no class, takes such a pattern (regex_compile). No class the
 * pattern names is missed, each being written out in its bytes.
 *
 * A bound of a word reads alnum, whose characters and _ are those of a
 * word: the escapes \y, \Y, \m and \M after an odd run of backslashes, and
 * [:<:] and [:>:], the inside of [[:<:]] and [[:>:]], name alnum. Under a
 * collation of the C character type, ctype_c, regex_classes probes it over
 * ASCII alone, a turn of the loop "regexp class", as every class there,
 * and gives it whole. Elsewhere, unless the pattern names alnum by a \w,
 * \W, [:alnum:] or [:word:], which read it whole, they name it over ASCII
 * alone too, REGEXP_ALNUM_ASCII beside its bit, with no probe of alnum
 * over Unicode: the crate reads it for the bounds alone, by the bit
 * TESS_REGEX_CLASSES_ASCII. Either way the crate takes the bound, read on
 * ASCII, and where alnum may hold characters past ASCII, given whole past
 * it or over ASCII alone, gives up a string with a character past ASCII
 * where its search would walk it, for the core's function. The crate's
 * test of alnum, not this scan, scopes the bounds.
 */
static uint32
regex_classes_named(const char *pattern, int pattern_len, bool icase, bool ctype_c)
{
	static const struct
	{
		const char *name;
		int			class;
	}			names[] = {
		{"alnum", TESS_REGEX_CLASS_ALNUM}, {"alpha", TESS_REGEX_CLASS_ALPHA},
		{"digit", TESS_REGEX_CLASS_DIGIT}, {"graph", TESS_REGEX_CLASS_GRAPH},
		{"lower", TESS_REGEX_CLASS_LOWER}, {"print", TESS_REGEX_CLASS_PRINT},
		{"punct", TESS_REGEX_CLASS_PUNCT}, {"space", TESS_REGEX_CLASS_SPACE},
		{"upper", TESS_REGEX_CLASS_UPPER}, {"word", TESS_REGEX_CLASS_ALNUM},
	};
	const uint32 cased = 1 << TESS_REGEX_CLASS_UPPER | 1 << TESS_REGEX_CLASS_LOWER;
	const uint32 alnum = 1 << TESS_REGEX_CLASS_ALNUM;
	uint32		named = 0;
	bool		escaped = false;
	bool		bound = false;

	for (int at = 0; at < pattern_len; at++)
	{
		if (escaped)
		{
			escaped = false;
			if (pattern[at] == 'd' || pattern[at] == 'D')
				named |= 1 << TESS_REGEX_CLASS_DIGIT;
			else if (pattern[at] == 's' || pattern[at] == 'S')
				named |= 1 << TESS_REGEX_CLASS_SPACE;
			else if (pattern[at] == 'w' || pattern[at] == 'W')
				named |= alnum;
			else if (pattern[at] == 'y' || pattern[at] == 'Y' || pattern[at] == 'm' ||
					 pattern[at] == 'M')
				bound = true;
		}
		else if (pattern[at] == '\\')
			escaped = true;
		else if (pattern[at] == '[' && at + 1 < pattern_len && pattern[at + 1] == ':')
		{
			for (int k = 0; k < lengthof(names); k++)
			{
				int			len = strlen(names[k].name);

				if (pattern_len - at - 2 >= len + 2 &&
					memcmp(pattern + at + 2, names[k].name, len) == 0 &&
					memcmp(pattern + at + 2 + len, ":]", 2) == 0)
					named |= 1 << names[k].class;
			}
			if (pattern_len - at >= 5 &&
				(memcmp(pattern + at, "[:<:]", 5) == 0 || memcmp(pattern + at, "[:>:]", 5) == 0))
				bound = true;
		}
	}
	if (icase && (named & cased) != 0)
		named = (named & ~cased) | 1 << TESS_REGEX_CLASS_ALPHA;
	if (bound)
		named |= ctype_c || (named & alnum) != 0 ? alnum : alnum | REGEXP_ALNUM_ASCII;
	return named;
}

/*
 * The table of classes of the classes named, bits 1 << c of the classes
 * c, the other place beside regex_cases that reaches a collation's rules
 * of characters: the characters of each class under collation, by the
 * core's test of one character (class_test), over every Unicode scalar
 * value but U+0000, which no text holds, or over U+0001 to U+007F under the
 * C character type, where the core's own probe stops and its test holds
 * nothing past, and for alnum named over ASCII alone, REGEXP_ALNUM_ASCII,
 * one turn, which the caller gives with the bit TESS_REGEX_CLASSES_ASCII
 * as a class known over ASCII alone; as the ranges of the characters the
 * test holds, made in one pass that closes a range where the test says no
 * or the surrogates come, the rows ascending by the class and then by the
 * first character, as TessRegexCollation takes them. A turn of the loop
 * "regexp class" comes before each REGEXP_CLASS_BLOCK characters of a
 * class, so that a cancel waits for one block. A class of more than
 * `ranges` ranges, which the step gives as REGEXP_CLASS_RANGES and a test
 * lower, is not given, nor are its rows, so that the crate refuses a
 * pattern that names it. The rows are made in context, *nrows of them,
 * and *given the classes they give; the caller frees them once the
 * pattern is compiled. False, with no rows, where Tessera gives the crate
 * no class of the collation: on PostgreSQL 18 under ICU (class_test).
 */
static bool
regex_classes(Oid collation, uint32 named, Size ranges, MemoryContext context, RegexClass **rows,
			  Size *nrows, uint32 *given)
{
	pg_locale_t locale;
	pg_wchar	last;
	RegexClass *table;
	Size		n = 0;

#if PG_VERSION_NUM < 190000
	CaseStrategy strategy = case_strategy(collation, &locale);

	if (strategy == CASES_ICU)
		return false;
	last = strategy == CASES_C ? 0x7F : 0x10FFFF;
#else
	locale = pg_newlocale_from_collation(collation);
	last = locale->ctype_is_c ? 0x7F : 0x10FFFF;
#endif
	Assert(ranges >= 1 && ranges <= REGEXP_CLASS_RANGES);
	table = MemoryContextAlloc(context, pg_popcount32(named & ~REGEXP_ALNUM_ASCII) * ranges *
							   sizeof(RegexClass));
	*given = 0;
	for (int class = TESS_REGEX_CLASS_ALNUM; class <= TESS_REGEX_CLASS_UPPER; class++)
	{
		Size		first = n;
		bool		past = false;
		pg_wchar	top = class == TESS_REGEX_CLASS_ALNUM && (named & REGEXP_ALNUM_ASCII) != 0 ?
			0x7F : last;

		if ((named >> class & 1) == 0)
			continue;
		for (pg_wchar block = 0; block <= top && !past; block += REGEXP_CLASS_BLOCK)
		{
			pg_wchar	end = Min(top, block + REGEXP_CLASS_BLOCK - 1);

			tess_loop_turn("regexp class");
			for (pg_wchar c = Max(block, 1); c <= end; c++)
			{
#if PG_VERSION_NUM >= 190000
				if (!unicode_scalar(c) || !class_test(class, c, locale))
#else
				if (!unicode_scalar(c) || !class_test(class, c, locale, strategy))
#endif
					continue;
				if (n > first && table[n - 1][2] == c - 1)
					table[n - 1][2] = c;
				else if (n - first == ranges)
				{
					past = true;
					break;
				}
				else
				{
					table[n][0] = class;
					table[n][1] = c;
					table[n][2] = c;
					n++;
				}
			}
		}
		if (past)
			n = first;
		else
			*given |= 1 << class;
	}
	*rows = table;
	*nrows = n;
	return true;
}

/*
 * For the kernels' test module: the table of classes of the classes
 * named under collation, each of at most `ranges` ranges (regex_classes),
 * in the current context, or false.
 */
bool
tess_regexp_test_classes(Oid collation, uint32 named, Size ranges, uint32 (**rows)[3],
						 Size *nrows, uint32 *given)
{
	return regex_classes(collation, named, ranges, CurrentMemoryContext, rows, nrows, given);
}

static uint32
regex_key_hash(const void *key, Size keysize)
{
	return ((const RegexKey *) key)->hash;
}

static int
regex_key_match(const void *left, const void *right, Size keysize)
{
	const RegexKey *a = left;
	const RegexKey *b = right;

	return a->hash != b->hash || a->collation != b->collation || a->use != b->use ||
		a->icase != b->icase || a->pattern_len != b->pattern_len ||
		a->replacement_len != b->replacement_len ||
		memcmp(a->pattern, b->pattern, a->pattern_len) != 0 ||
		memcmp(a->replacement, b->replacement, a->replacement_len) != 0;
}

/* An entry out of the cache, its compiled value and its key freed. */
static void
regex_forget(RegexEntry *entry)
{
	char	   *copy = unconstify(char *, entry->key.pattern);

	dlist_delete(&entry->order);
	tess_regex_free(entry->regex);
	regex_counts[REGEX_ENTRIES]--;
	regex_counts[REGEX_MEMORY] -= entry->memory;
	hash_search_with_hash_value(regex_cache, &entry->key, entry->key.hash, HASH_REMOVE, NULL);
	pfree(copy);
}

/*
 * The least recently used entries out while the memory passes the bound,
 * but keep, the entry of the call, the most recently used.
 */
static void
regex_evict(RegexEntry *keep)
{
	while ((Size) regex_counts[REGEX_MEMORY] > regex_bound &&
		   dlist_tail_node(&regex_order) != &keep->order)
		regex_forget(dlist_tail_element(RegexEntry, order, &regex_order));
}

/*
 * The entry of a pattern and a replacement for a use under a collation,
 * with regard to case or without it (icase), made when missing, the most
 * recently used now; one without regard to case under a collation whose
 * cases Tessera does not give the crate marked left to the core's
 * function as it is made (regex_cases_given). The mark and the copies of
 * its key come first, and the copies are freed if the hash table cannot
 * take the entry, so a failure leaks nothing.
 */
static RegexEntry *
regex_entry(Oid collation, RegexUse use, bool icase, const char *pattern, int pattern_len,
			const char *replacement, int replacement_len)
{
	RegexKey	key;
	RegexEntry *entry;
	char	   *copy;
	bool		left;

	if (regex_cache == NULL)
	{
		HASHCTL		ctl;

		ctl.keysize = sizeof(RegexKey);
		ctl.entrysize = sizeof(RegexEntry);
		ctl.hash = regex_key_hash;
		ctl.match = regex_key_match;
		ctl.hcxt = TopMemoryContext;
		regex_cache = hash_create("Tessera patterns of regular expressions", 64, &ctl,
								  HASH_ELEM | HASH_FUNCTION | HASH_COMPARE | HASH_CONTEXT);
	}
	key.hash = hash_combine(hash_combine(murmurhash32(collation),
										 murmurhash32((uint32) use << 1 | icase)),
							hash_combine(hash_bytes((const unsigned char *) pattern, pattern_len),
										 hash_bytes((const unsigned char *) replacement,
													replacement_len)));
	key.collation = collation;
	key.use = use;
	key.icase = icase;
	key.pattern_len = pattern_len;
	key.replacement_len = replacement_len;
	key.pattern = pattern;
	key.replacement = replacement;
	entry = hash_search_with_hash_value(regex_cache, &key, key.hash, HASH_FIND, NULL);
	if (entry != NULL)
	{
		dlist_move_head(&regex_order, &entry->order);
		return entry;
	}
	left = icase && !regex_cases_given(collation);
	copy = MemoryContextAlloc(TopMemoryContext, Max(pattern_len + replacement_len, 1));
	memcpy(copy, pattern, pattern_len);
	memcpy(copy + pattern_len, replacement, replacement_len);
	key.pattern = copy;
	key.replacement = copy + pattern_len;
	entry = hash_search_with_hash_value(regex_cache, &key, key.hash, HASH_ENTER_NULL, NULL);
	if (entry == NULL)
	{
		pfree(copy);
		ereport(ERROR,
				(errcode(ERRCODE_OUT_OF_MEMORY),
				 errmsg("out of memory")));
	}
	entry->core_rows = 0;
	entry->regex = NULL;
	entry->refused = left;
	entry->memory = sizeof(RegexEntry) + pattern_len + replacement_len;
	dlist_push_head(&regex_order, &entry->order);
	regex_counts[REGEX_ENTRIES]++;
	regex_counts[REGEX_MEMORY] += entry->memory;
	regex_evict(entry);
	return entry;
}

/*
 * One try at compiling the entry's pattern as its use compiles it, a
 * match's with its empty replacement, by flags and collation.
 */
static TessStatusCode
regex_try(const RegexEntry *entry, uint32 flags, const TessRegexCollation *collation,
		  TessRegex **regex, Size *memory, TessStatus *status)
{
	if (entry->key.use == REGEX_USE_FILTER)
		return tess_regex_compile_filter(entry->key.pattern, entry->key.pattern_len, flags,
										 collation, regex, memory, status);
	return tess_regex_compile(entry->key.pattern, entry->key.pattern_len,
							  entry->key.replacement, entry->key.replacement_len, flags,
							  collation, regex, memory, status);
}

/*
 * Whether the collation's character type is C: a field of its locale from
 * PostgreSQL 18, and the core's call before, where the default collation
 * has no pg_locale_t.
 */
static bool
regex_ctype_is_c(Oid collation)
{
#if TESS_PG_MAJOR >= 18
	return pg_newlocale_from_collation(collation)->ctype_is_c;
#else
	return lc_ctype_is_c(collation);
#endif
}

/*
 * The entry's compiled value (regex_try), or its mark that the crate
 * refused the pattern. Without regard to case, the pattern is compiled by
 * its table of cases under the entry's collation (regex_cases); where the
 * table has a case that is not a Unicode scalar value, the entry is marked
 * left to the core's function with no value compiled. A pattern that names
 * a class whose characters depend on the collation (regex_classes_named)
 * is compiled in up to two tries: first with no class, which takes a
 * pattern that only seems to name one, as [:alpha:]x, and refuses at once
 * one that does; then, only where that is refused and Tessera gives the
 * collation's classes, by the table of the classes it names under the
 * entry's collation (regex_classes), whose probe runs with the entry
 * still without a value, with TESS_REGEX_CLASSES_ASCII where alnum is
 * built over ASCII alone for a bound. Only the last try's outcome is
 * stored and counted. The tables are made in context and freed once
 * compiled, so the compiled value keeps nothing of them, and a cancel or
 * an error of the probe, at its last turn too, leaves the entry and the
 * counts as they were, for a later call to compile it. The value is
 * compiled first and stored after, with no call between that can fail, so
 * a failure leaks nothing.
 */
static TessStatusCode
regex_compile(RegexEntry *entry, MemoryContext context, TessStatus *status)
{
	TessRegexCollation collation = {.struct_size = sizeof(TessRegexCollation)};
	RegexCase  *cases = NULL;
	RegexClass *classes = NULL;
	uint32		named = regex_classes_named(entry->key.pattern, entry->key.pattern_len,
											entry->key.icase,
											regex_ctype_is_c(entry->key.collation));
	uint32		flags = 0;
	TessRegex  *regex;
	Size		memory;
	TessStatusCode code;

	/*
	 * The crate's compiling recurses over the pattern. The core's check
	 * raises its own error where the stack is already past
	 * max_stack_depth, as its next check would; below it, PostgreSQL keeps
	 * 512 KiB to the system's limit where it knows that limit. A release
	 * build relies on the bound of the stack the crate documents at
	 * Regex::new, the entry points' frames within it, which leaves most of
	 * the 512 KiB to the frames below this check; debug kernels, built by
	 * the workspace's dev profile, on the bound the stack test of
	 * tessera-capi holds for that profile, 384 KiB, which leaves 128 KiB.
	 */
	check_stack_depth();
	if (entry->key.icase)
	{
		if (!regex_cases(entry->key.collation, entry->key.pattern, entry->key.pattern_len, context,
						 &cases, &collation.ncases))
		{
			entry->refused = true;
			return TESS_OK;
		}
		collation.cases = (const uint32 (*)[3]) cases;
		flags = TESS_REGEX_CASE_INSENSITIVE;
	}
	code = regex_try(entry, flags, &collation, &regex, &memory, status);
	if (code == TESS_OK && regex == NULL && named != 0 &&
		regex_classes(entry->key.collation, named, REGEXP_CLASS_RANGES, context, &classes,
					  &collation.nclasses, &collation.given))
	{
		/* A cancel marked at the probe's last turn, before the try it would keep. */
		CHECK_FOR_INTERRUPTS();
		collation.classes = (const uint32 (*)[3]) classes;
		flags |= TESS_REGEX_CLASSES;
		/* alnum built over ASCII alone, for the bounds alone. */
		if ((named & REGEXP_ALNUM_ASCII) != 0 &&
			(collation.given & 1 << TESS_REGEX_CLASS_ALNUM) != 0)
			flags |= TESS_REGEX_CLASSES_ASCII;
		code = regex_try(entry, flags, &collation, &regex, &memory, status);
		pfree(classes);
	}
	if (cases != NULL)
		pfree(cases);
	if (code != TESS_OK)
		return code;
	entry->regex = regex;
	entry->refused = regex == NULL;
	entry->memory += memory;
	regex_counts[regex != NULL ? REGEX_COMPILED : REGEX_REFUSED]++;
	regex_counts[REGEX_MEMORY] += memory;
	regex_evict(entry);
	return TESS_OK;
}

/*
 * The rows of an entry the core computes before the crate compiles it:
 * tessera.regexp_compile_rows, which the nodes' module defines, read by
 * its name; REGEXP_COMPILE_ROWS without it.
 */
static int64
regex_compile_rows(void)
{
	const char *value = GetConfigOption("tessera.regexp_compile_rows", true, false);
	char	   *end;
	long		rows;

	if (value == NULL)
		return REGEXP_COMPILE_ROWS;
	rows = strtol(value, &end, 10);
	return *end == '\0' && rows >= 1 ? rows : REGEXP_COMPILE_ROWS;
}

/*
 * The integer of tessera.regexp_call_budget, the nodes' module's, found
 * once a backend (regex_call_budget); NULL until then.
 */
static const int *call_budget = NULL;

/*
 * The steps of the crate a call over the rows of a word may take:
 * tessera.regexp_call_budget thousands, which the nodes' module defines,
 * its value read at each call, so that a SET takes effect at the next. Its
 * name is looked up until it is found as an integer, the address of which
 * is kept, as a variable of a module lives for the process;
 * REGEXP_CALL_BUDGET thousands until then, without the nodes' module or
 * while the name is a placeholder, which the module's definition replaces.
 */
static Size
regex_call_budget(void)
{
	if (call_budget == NULL)
	{
#if TESS_PG_MAJOR >= 14
		struct config_generic *option = find_option("tessera.regexp_call_budget", false, true,
													ERROR);
#else
		/* Before 14 an unknown name is NULL without the flag skip_errors. */
		struct config_generic *option = find_option("tessera.regexp_call_budget", false, ERROR);
#endif

		if (option == NULL || option->vartype != PGC_INT)
			return (Size) REGEXP_CALL_BUDGET * 1000;
#if PG_VERSION_NUM >= 190000
		call_budget = option->_int.variable;
#else
		call_budget = ((struct config_int *) option)->variable;
#endif
	}
	return (Size) *call_budget * 1000;
}

/*
 * Start a step over a call whose column is argument 0 and pattern argument
 * 1, and, for a replacement's use, whose replacement is argument 2: the
 * entry of the pattern for the use, with regard to case or without it
 * (icase), made when missing, and compiled once the core has computed the
 * setting's rows of it. No entry where the crate's answers are not the
 * core's, a server not in UTF-8 or a call without a collation, nor for a
 * key past REGEXP_KEY_LONGEST bytes, nor where the call's other arguments
 * leave it to the core's function, taken false. A failure to compile is the
 * code returned, with the call's status; regex_step_end follows in either
 * case.
 */
static TessStatusCode
regex_step_start(RegexStep *step, TessFunctionCall *call, RegexUse use, bool icase, bool taken)
{
	const char *pattern;
	const char *replacement = "";
	int			pattern_len;
	int			replacement_len = 0;

	*step = (RegexStep) {.call = call, .arg = tess_text_column(call, 0)};
	step->arena.context = call->context;
	step->core_function = call->function->funcid;
	step->core_nargs = call->nargs;
	step->pattern_copy = tess_string_bytes(call->args[1].scalar, &pattern, &pattern_len);
	if (use == REGEX_USE_REPLACE)
		step->replacement_copy = tess_string_bytes(call->args[2].scalar, &replacement,
												   &replacement_len);
	if (!taken || GetDatabaseEncoding() != PG_UTF8 || !OidIsValid(call->inputcollid) ||
		pattern_len > REGEXP_KEY_LONGEST || replacement_len > REGEXP_KEY_LONGEST)
		return TESS_OK;
	step->entry = regex_entry(call->inputcollid, use, icase, pattern, pattern_len, replacement,
							  replacement_len);
	if (step->entry->regex == NULL && !step->entry->refused &&
		step->entry->core_rows >= regex_compile_rows())
		return regex_compile(step->entry, call->context, call->status);
	return TESS_OK;
}

/*
 * The end of a step's call: its scratch context deleted, its copies and its
 * bounds freed.
 */
static void
regex_step_end(RegexStep *step)
{
	if (step->scratch != NULL)
		MemoryContextDelete(step->scratch);
	if (step->bounds != NULL)
		pfree(step->bounds);
	tess_string_free(step->pattern_copy);
	tess_string_free(step->replacement_copy);
}

/* The step's scratch context, a child of the call's, made at its first use. */
static MemoryContext
step_scratch(RegexStep *step)
{
	if (step->scratch == NULL)
		step->scratch = AllocSetContextCreate(step->call->context, "Tessera regexp scratch",
											  ALLOCSET_DEFAULT_SIZES);
	return step->scratch;
}

/*
 * The step's core function over row `row` of arg, the call's first
 * scalars after it, core_nargs arguments in all, through a call frame of
 * the step's own, which reads into *isnull whether the result is NULL
 * (DirectFunctionCall raises an error on a NULL). It runs in the step's
 * scratch context. Its result, which may be the row's value itself, lives
 * until core_reset, which follows each call: a step reads or copies what
 * it needs of the result first. Of a subscript's call, the result is the
 * element of the core's array the executor's fetch gives, NULL outside its
 * bounds, which points into the array. The core's errors are raised here.
 */
static Datum
core_call(RegexStep *step, const TessTextArg *arg, int row, bool *isnull)
{
	TessFunctionCall *call = step->call;
	LOCAL_FCINFO(fcinfo, REGEXP_CORE_ARGS);
	MemoryContext old;
	Datum		result;

	Assert(step->core_nargs <= Min(call->nargs, REGEXP_CORE_ARGS) && step->made == NULL);
	if (step->core.fn_addr == NULL)
		fmgr_info_cxt(step->core_function, &step->core, call->context);
	InitFunctionCallInfoData(*fcinfo, &step->core, step->core_nargs, call->inputcollid, NULL,
							 NULL);
	fcinfo->args[0].value = tess_core_value(arg, row, call, &step->made);
	fcinfo->args[0].isnull = false;
	for (int position = 1; position < step->core_nargs; position++)
	{
		fcinfo->args[position].value = call->args[position].scalar;
		fcinfo->args[position].isnull = false;
	}
	old = MemoryContextSwitchTo(step_scratch(step));
	result = FunctionCallInvoke(fcinfo);
	*isnull = fcinfo->isnull;
	if (step->subscript && !*isnull)
		result = array_get_element(result, 1, &step->piece, -1, -1, false, TYPALIGN_INT, isnull);
	MemoryContextSwitchTo(old);
	return result;
}

/*
 * The end of a row of core_call: its value freed; the scratch context
 * reset after a value's row, and of a predicate after the rows of a word
 * it computes together instead (core_word, check_word), or after its row
 * where the context holds more than REGEXP_SCRATCH_KEPT. A predicate's
 * function needs nothing of a row after it, and the core's regular
 * expressions take memory past the context's first block at each row and
 * free it, which a reset each row would give back to malloc and take
 * again: some 800 instructions a row. What the core does not free, a
 * compressed or external string it detoasts, the bound keeps from piling
 * up over a word.
 */
static void
core_reset(RegexStep *step)
{
	tess_string_free(step->made);
	step->made = NULL;
	if (step->call->function->kind != TESS_FUNCTION_PREDICATE ||
		MemoryContextMemAllocated(step->scratch, false) > REGEXP_SCRATCH_KEPT)
		MemoryContextReset(step->scratch);
	Assert(MemoryContextMemAllocated(step->scratch, false) <= REGEXP_SCRATCH_KEPT);
}

/*
 * A row of the core (core_call), ended by core_reset: a predicate's
 * result is a bool; a value's, by reference, is copied first into the
 * call's context, where the call's results live.
 */
static Datum
core_row(RegexStep *step, const TessTextArg *arg, int row, bool *isnull)
{
	Datum		result = core_call(step, arg, row, isnull);

	if (!*isnull && step->call->function->kind != TESS_FUNCTION_PREDICATE)
	{
		MemoryContext old = MemoryContextSwitchTo(step->call->context);

		result = datumCopy(result, false, -1);
		MemoryContextSwitchTo(old);
	}
	core_reset(step);
	return result;
}

/*
 * The rows `rows` of word `word` of arg that are not NULL computed by the
 * core's function, a row at a time (core_row), each after a turn of the
 * loop "regexp core row", so that a cancel waits for one row of the core:
 * a value's results go into the call's values from base on. The rows
 * whose result is not NULL, or, of a predicate, where it is true; the rows
 * computed are added to *computed.
 */
static uint64
core_word(RegexStep *step, const TessTextArg *arg, uint64 rows, int word, int base,
		  int64 *computed)
{
	TessFunctionCall *call = step->call;
	uint64		present = 0;

	for (uint64 look = rows; look != 0; look &= look - 1)
	{
		int			bit = pg_rightmost_one_pos64(look);
		int			row = word * 64 + bit;
		Datum		result;
		bool		isnull;

		if (tess_text_row_null(arg, row))
			continue;
		tess_loop_turn("regexp core row");
		result = core_row(step, arg, row, &isnull);
		(*computed)++;
		if (isnull)
			continue;
		if (call->function->kind == TESS_FUNCTION_PREDICATE)
		{
			if (!DatumGetBool(result))
				continue;
		}
		else
			((Datum *) call->values)[base + row] = result;
		present |= UINT64CONST(1) << bit;
	}
	if (step->scratch != NULL)
		MemoryContextReset(step->scratch);
	return present;
}

/*
 * Every selected row of the call computed by the core's function
 * (core_word), out's words the rows whose result is not NULL, a
 * predicate's out its call's rows; the rows computed are counted to the
 * entry, if any.
 */
static void
core_rows(RegexStep *step, TessRowMask *out)
{
	const TessRowMask *rows = step->call->rows;
	int			nwords = tess_row_mask_word_count(rows->nrows);
	int64		computed = 0;

	for (int word = 0; word < nwords; word++)
		out->bits[word] = core_word(step, &step->arg, rows->bits[word], word, 0, &computed);
	if (step->entry != NULL)
		step->entry->core_rows += computed;
}

/*
 * The longest string in place among the selected rows of word `word` of
 * arg that are not NULL, and those rows into *in_place: a compressed or
 * external value is not in place, and the crate leaves it.
 */
static Size
longest_in_place(const TessTextArg *arg, uint64 selected, int word, uint64 *in_place)
{
	Size		longest = 0;

	*in_place = 0;
	for (uint64 look = selected; look != 0; look &= look - 1)
	{
		int			bit = pg_rightmost_one_pos64(look);
		int			row = word * 64 + bit;
		struct varlena *string;

		if (tess_text_row_null(arg, row))
			continue;
		if (arg->bytes != NULL)
			longest = Max(longest, arg->bytes->lengths[row]);
		else
		{
			string = (struct varlena *) DatumGetPointer(arg->column->values[row]);
			if (VARATT_IS_COMPRESSED(string) || VARATT_IS_EXTERNAL(string))
				continue;
			longest = Max(longest, VARSIZE_ANY_EXHDR(string));
		}
		*in_place |= UINT64CONST(1) << bit;
	}
	return longest;
}

/* The bytes of row `row` of arg, a string in place. */
static inline void
row_string(const TessTextArg *arg, int row, const char **data, int *len)
{
	if (arg->bytes != NULL)
	{
		*data = arg->bytes->data[row];
		*len = arg->bytes->lengths[row];
	}
	else
	{
		*data = VARDATA_ANY(DatumGetPointer(arg->column->values[row]));
		*len = VARSIZE_ANY_EXHDR(DatumGetPointer(arg->column->values[row]));
	}
}

#ifdef USE_ASSERT_CHECKING
/*
 * The rows done of word `word` of a column, which the crate computed,
 * against the core's function (core_call), but a string that is not valid
 * UTF-8 or holds a zero byte, for which the crate does not promise the
 * core's answer. kept holds the rows done that a predicate keeps, which
 * the core's function finds true, or whose value is not NULL, which has
 * the bytes of the core's result, a text value or an array. A difference
 * raises an internal error naming the function and the row.
 */
static void
check_word(RegexStep *step, const TessTextArg *arg, int word, uint64 done, uint64 kept, int base)
{
	TessFunctionCall *call = step->call;

	for (uint64 look = done; look != 0; look &= look - 1)
	{
		int			bit = pg_rightmost_one_pos64(look);
		int			row = word * 64 + bit;
		bool		ours = (kept >> bit & 1) != 0;
		const char *data;
		int			len;
		Datum		result;
		bool		isnull;
		bool		differs;

		row_string(arg, row, &data, &len);
		if (!pg_verifymbstr(data, len, true))
			continue;
		result = core_call(step, arg, row, &isnull);
		if (call->function->kind == TESS_FUNCTION_PREDICATE)
			differs = ours != (!isnull && DatumGetBool(result));
		else
		{
			/* Ours is NULL where the core's is not, or the other way. */
			differs = ours == isnull;
			if (!differs && ours)
			{
				struct varlena *mine =
					(struct varlena *) DatumGetPointer(((Datum *) call->values)[base + row]);
				struct varlena *core = (struct varlena *) DatumGetPointer(result);

				differs = VARSIZE_ANY_EXHDR(core) != VARSIZE_ANY_EXHDR(mine) ||
					memcmp(VARDATA_ANY(core), VARDATA_ANY(mine), VARSIZE_ANY_EXHDR(mine)) != 0;
			}
		}
		core_reset(step);
		if (differs)
			elog(ERROR, "%s of row %d by the crate pg-regex differs from the core's function",
				 get_func_name(call->function->funcid), base + row);
	}
	if (step->scratch != NULL)
		MemoryContextReset(step->scratch);
}
#endif

/*
 * The masks a call of the crate over the rows of a word takes, of the rows
 * of its column: each call reads and sets word `word` alone.
 */
typedef struct CallMasks
{
	/* The rows of the call; a filter narrows them to the rows it keeps. */
	TessRowMask rows;
	/* The rows of a find without NULL, or the rows a match matched. */
	TessRowMask out;
	/* The rows whose string the crate leaves, compressed or external. */
	TessRowMask rest;
	/* The rows the call did not finish within its budget. */
	TessRowMask unfinished;
	/*
	 * The rows whose string the crate gave up: past its own budget of work,
	 * of the find from a start, or, of every call, past ASCII, for a pattern
	 * whose bounds of a word read an alnum that holds characters past it.
	 */
	TessRowMask given_up;
} CallMasks;

/* Word `word` of a column, from base on in the call's values, which the crate computes in calls. */
typedef struct CallWord
{
	const TessTextArg *arg;
	int			word;
	int			base;
	/* The selected rows whose string is in place, not NULL, and the longest of them. */
	uint64		in_place;
	Size		longest;
	/* The scratch area of the word's calls, a bit for each byte of its longest string. */
	uint64	   *scratch;
	Size		nscratch;
	CallMasks  *masks;
	/* The bytes of the results of a replacement's calls over the word so far. */
	Size		results;
} CallWord;

/*
 * A step's call of the crate over the rows `rows` of a word, after a turn
 * of the loop "regexp word", within the step's budget: the rows it
 * answered into *done, and those of them whose result is not NULL, or
 * that a filter keeps, added to *out, their results made into the call's
 * values; the masks of the word as the call set them. *to_core, with no
 * result made, where the results of a replacement would bring the word's
 * past one allocation.
 */
typedef TessStatusCode (*RegexCall) (RegexStep *step, CallWord *word, uint64 rows,
									 uint64 *done, uint64 *out, bool *to_core);

/*
 * The selected rows of word `word` of arg computed by the crate in calls
 * (call), each after a turn of the loop "regexp word" and within a new
 * budget: a call over the word, then again from the first row a call did
 * not finish. Once a call over several strings has finished none, as a
 * find whose searches spend the budget before it sizes any, every later
 * call of the word is over its first row alone, so that no call spends a
 * budget again on searches it cannot size: a word ends after one call a
 * string and one more at most. A row that a call over it alone leaves
 * unfinished, which a whole budget does not finish, is computed by the
 * core's function (core_word), the word's other rows kept, and counted as
 * given up. The find from a start (step->from) searches and sizes its
 * first string before any other, so a call of it that finished none of
 * its strings and gave none up spent its whole budget on its first
 * string alone, which goes to the core's function with no call over it
 * alone. The rows every call gives up, in the mask given_up, go there
 * too, each counted as given up: past their own budget of work, of the
 * find from a start, and past ASCII, of a pattern whose bounds of a word
 * read an alnum that holds characters past it, as \y\w+\y does under a
 * collation of Unicode's classes. They lie before the call's first row
 * not finished, so a row is given up once. *out gets the rows whose
 * result is not NULL, or that a filter keeps, and *rest the rows whose
 * string the crate leaves, compressed or external, whose results are not
 * made. A word with a string longer than the core takes is computed by
 * the core's function, with no call, and so are a replacement's rows from
 * the call whose results would bring the word's past one allocation on,
 * the rows of its earlier calls kept: neither keeps a count.
 */
static TessStatusCode
crate_word(RegexStep *step, const TessTextArg *arg, uint64 selected, int word, int base,
		   CallMasks *masks, RegexCall call, uint64 *out, uint64 *rest)
{
	CallWord	w = {.arg = arg, .word = word, .base = base, .masks = masks};
	Size		longest = w.longest = longest_in_place(arg, selected, word, &w.in_place);
	uint64		todo = selected;
	bool		alone = false;
	int64		computed = 0;
	TessStatusCode code = TESS_OK;

	*out = 0;
	*rest = 0;
	if (longest > REGEXP_STRING_LONGEST)
	{
		*out = core_word(step, arg, selected, word, base, &computed);
		return TESS_OK;
	}
	/* A bit for each byte of the longest string, and one for its end. */
	w.nscratch = longest / 64 + 1;
	w.scratch = MemoryContextAllocZero(step->call->context, w.nscratch * sizeof(uint64));
	while (code == TESS_OK && todo != 0)
	{
		/* Every row left, or the first of them alone. */
		uint64		rows = alone ? todo & (~todo + 1) : todo;
		uint64		done = 0;
		uint64		unfinished;
		uint64		given;
		bool		to_core = false;

		tess_loop_turn("regexp word");
		masks->given_up.bits[word] = 0;
		code = call(step, &w, rows, &done, out, &to_core);
		if (code != TESS_OK)
			break;
		regex_counts[REGEX_CALLS]++;
		if (to_core)
		{
			/* The call's rows among them, whose rows in rest, if any, the core computes too. */
			*out |= core_word(step, arg, todo, word, base, &computed);
			break;
		}
		*rest |= masks->rest.bits[word];
		unfinished = masks->unfinished.bits[word];
		given = masks->given_up.bits[word];
		todo = (todo & ~rows) | unfinished;
		if (given != 0)
		{
			/* Past their own budget or ASCII, past any budget of a call. */
			*out |= core_word(step, arg, given, word, base, &computed);
			regex_counts[REGEX_GIVEN_UP] += pg_popcount64(given);
		}
		if (unfinished == 0 || done != 0 || given != 0)
			continue;
		if (step->from || (unfinished & (unfinished - 1)) == 0)
		{
			/* The call's first string took a whole budget alone, which does not finish it. */
			uint64		first = unfinished & (~unfinished + 1);

			*out |= core_word(step, arg, first, word, base, &computed);
			regex_counts[REGEX_GIVEN_UP]++;
			todo &= ~first;
		}
		/* A call of the find of today that finished none of its strings: each row alone from now on. */
		alone = !step->from;
	}
	pfree(w.scratch);
	return code;
}

/*
 * The rows of word `word` in rest, whose strings the crate left
 * compressed or external: each detoasted after a turn of the loop "regexp
 * unpack", as PostgreSQL's decompressor checks nothing, computed as a
 * column of its one row in calls of its own (crate_word), its row set in
 * word `word` of out where its result is not NULL or a filter keeps it,
 * and its copy freed after. The first failure stops them and is returned.
 */
static TessStatusCode
unpacked_rows(RegexStep *step, int word, uint64 rest, RegexCall call, TessRowMask *out)
{
	TessStatusCode code = TESS_OK;

	for (uint64 look = rest; code == TESS_OK && look != 0; look &= look - 1)
	{
		int			bit = pg_rightmost_one_pos64(look);
		int			row = word * 64 + bit;
		uint64		words[5] = {0};
		CallMasks	masks = {{1, &words[0]}, {1, &words[1]}, {1, &words[2]}, {1, &words[3]},
		{1, &words[4]}};
		OneRow		one;
		uint64		kept;
		uint64		left;

		tess_loop_turn("regexp unpack");
		tess_one_row_of(&one, &step->arg, row, step->call);
		code = crate_word(step, &one.arg, 1, 0, row, &masks, call, &kept, &left);
		/* A value detoasted is in place. */
		Assert(code != TESS_OK || left == 0);
		if (kept != 0)
			out->bits[word] |= UINT64CONST(1) << bit;
		tess_one_row_free(&one);
	}
	return code;
}

/*
 * The rows of a call once its step has started: by the core's function, a
 * row at a time, where the crate does not apply; else by the crate, each
 * word in calls (crate_word) within the budget the step reads once a call,
 * and the values it leaves in rest each as a column of its one row
 * (unpacked_rows). A value's rows whose result is not NULL go to the
 * call's non_nulls; a predicate narrows the call's rows.
 */
static TessStatusCode
step_rows(RegexStep *step, RegexCall each)
{
	TessFunctionCall *call = step->call;
	TessRowMask *out = call->function->kind == TESS_FUNCTION_PREDICATE ? call->rows :
		call->non_nulls;
	int			nrows = call->rows->nrows;
	int			nwords = tess_row_mask_word_count(nrows);
	uint64		local[5][REGEXP_STACK_ROWS / 64];
	CallMasks	masks;
	TessStatusCode code = TESS_OK;

	if (step->entry == NULL || step->entry->regex == NULL)
	{
		core_rows(step, out);
		return TESS_OK;
	}
	step->budget = regex_call_budget();
	masks.rows = tess_scratch_mask(local[0], sizeof(local[0]), nrows);
	masks.out = tess_scratch_mask(local[1], sizeof(local[1]), nrows);
	masks.rest = tess_scratch_mask(local[2], sizeof(local[2]), nrows);
	masks.unfinished = tess_scratch_mask(local[3], sizeof(local[3]), nrows);
	masks.given_up = tess_scratch_mask(local[4], sizeof(local[4]), nrows);
	for (int word = 0; code == TESS_OK && word < nwords; word++)
	{
		uint64		selected = call->rows->bits[word];
		uint64		rest;

		out->bits[word] = 0;
		if (selected == 0)
			continue;
		code = crate_word(step, &step->arg, selected, word, 0, &masks, each, &out->bits[word],
						  &rest);
		if (code == TESS_OK)
			code = unpacked_rows(step, word, rest, each, out);
	}
	tess_scratch_release(masks.given_up.bits, local[4]);
	tess_scratch_release(masks.unfinished.bits, local[3]);
	tess_scratch_release(masks.rest.bits, local[2]);
	tess_scratch_release(masks.out.bits, local[1]);
	tess_scratch_release(masks.rows.bits, local[0]);
	return code;
}

/*
 * A call of regexp_replace over the rows `rows` of a word (RegexCall): the
 * find within the step's budget, then, after a turn of the loop "regexp
 * word", the write of the rows it answered within a new budget, given the
 * length it found, a pair over the rows of the call: the find and the write
 * of today, or, step->from, the find from a start and its write, given the
 * step's start and count and the word's scratch area, which the find leaves
 * set as the write needs it, the rows either find gave up in the word's
 * mask given_up for crate_word to give the core's function; each result made a
 * text value into the call's values after a turn of the loop "regexp
 * results". A find that answered no row has no write. The buffer is
 * zeroed, as the entry point reads only initialized bytes, and freed after
 * the call. Results that would bring the word's past results_limit, the
 * gigabyte one allocation holds, give the call's rows and the word's rest
 * to the core's function (*to_core), so that the bytes the crate makes for
 * a word's strings in place stay within one allocation's however many
 * calls it takes; a compressed or external value is a word of its own
 * (unpacked_rows).
 */
static TessStatusCode
replace_call(RegexStep *step, CallWord *w, uint64 rows, uint64 *done, uint64 *out, bool *to_core)
{
	TessFunctionCall *call = step->call;
	TessRegex  *regex = step->entry->regex;
	CallMasks  *masks = w->masks;
	Datum	   *values = (Datum *) call->values + w->base;
	Size		length;
	char	   *buffer;
	Size		ends[64];
	Size		start = 0;
	TessStatusCode code;

	/* A replacement's value, never a filter's, which has no replacement. */
	Assert(step->entry->key.use == REGEX_USE_REPLACE);
	masks->rows.bits[w->word] = rows;
	if (step->from)
		code = tess_text_regexp_find_from(regex, w->arg, &masks->rows, w->word, step->start,
										  step->n, w->scratch, w->nscratch, step->budget, &length,
										  &masks->out, &masks->rest, &masks->unfinished,
										  &masks->given_up, call->status);
	else
		code = tess_text_regexp_find(regex, w->arg, &masks->rows, w->word, w->scratch, w->nscratch,
									 step->budget, &length, &masks->out, &masks->rest,
									 &masks->unfinished, &masks->given_up, call->status);
	if (code != TESS_OK)
		return code;
	*done = masks->out.bits[w->word] & ~(masks->rest.bits[w->word] |
										 masks->unfinished.bits[w->word] |
										 masks->given_up.bits[w->word]);
	if (*done == 0)
		return TESS_OK;
	/* Within the limit, as the results of the word's earlier calls are. */
	if (length > results_limit - w->results)
	{
		*to_core = true;
		return TESS_OK;
	}
	w->results += length;
	tess_loop_turn("regexp word");
	buffer = MemoryContextAllocZero(call->context, Max(length, 1));
	masks->rows.bits[w->word] = *done;
	if (step->from)
		code = tess_text_regexp_write_from(regex, w->arg, &masks->rows, w->word, step->start,
										   step->n, w->scratch, w->nscratch, step->budget, length,
										   buffer, length, ends, call->status);
	else
		code = tess_text_regexp_write(regex, w->arg, &masks->rows, w->word, step->budget, length,
									  buffer, length, ends, call->status);
	for (uint64 look = *done; code == TESS_OK && look != 0; look &= look - 1)
	{
		int			bit = pg_rightmost_one_pos64(look);

		tess_loop_turn("regexp results");
		values[w->word * 64 + bit] = PointerGetDatum(tess_arena_text(&step->arena, buffer + start,
																	 ends[bit] - start));
		start = ends[bit];
	}
	pfree(buffer);
	if (code != TESS_OK)
		return code;
	*out |= *done;
	regex_counts[REGEX_CRATE_ROWS] += pg_popcount64(*done);
#ifdef USE_ASSERT_CHECKING
	check_word(step, w->arg, w->word, *done, *done, w->base);
#endif
	return TESS_OK;
}

/* The arguments of a form of regexp_replace, by its function's OID: 0 for none. */
static int
replace_nargs(Oid funcid)
{
	switch (funcid)
	{
		case F_REGEXP_REPLACE_TEXT_TEXT_TEXT:
			return 3;
		case F_REGEXP_REPLACE_TEXT_TEXT_TEXT_TEXT:
#if TESS_PG_MAJOR >= 15
		case F_REGEXP_REPLACE_TEXT_TEXT_TEXT_INT4:
#endif
			return 4;
#if TESS_PG_MAJOR >= 15
		case F_REGEXP_REPLACE_TEXT_TEXT_TEXT_INT4_INT4:
			return 5;
		case F_REGEXP_REPLACE_TEXT_TEXT_TEXT_INT4_INT4_TEXT:
			return 6;
#endif
	}
	return 0;
}

/*
 * The flags of a call, a scalar, read a byte at a time as the core's
 * parse_re_flags reads them, for the letters the step takes: g, every
 * match, into *every, for regexp_replace alone, whose step passes it; i,
 * case does not matter, and c, it matters, the last of the two deciding,
 * into *icase; any number of each, in any order. False for any other byte,
 * and for g where every is NULL: the core's function computes the call's
 * rows and raises its error where it has one, for a letter outside its
 * list, flags that begin with a digit, and g of regexp_like and
 * regexp_match, and computes the letters it takes but the step does not,
 * as x or n.
 */
static bool
read_flags(Datum flags, bool *every, bool *icase)
{
	const char *bytes;
	int			len;
	struct varlena *copy = tess_string_bytes(flags, &bytes, &len);
	bool		taken = true;

	*icase = false;
	for (int i = 0; taken && i < len; i++)
	{
		if (bytes[i] == 'g' && every != NULL)
			*every = true;
		else if (bytes[i] == 'i' || bytes[i] == 'c')
			*icase = bytes[i] == 'i';
		else
			taken = false;
	}
	tess_string_free(copy);
	return taken;
}

/*
 * The search a call of regexp_replace asks, read from its scalars as its
 * core function reads them (textregexreplace, textregexreplace_extended):
 * *start, the characters before the first search, the start less one, and
 * *n, the match to replace, 0 for every one: the count where the form has
 * one, else 0 for the flag g and 1 without it; and *icase, whether its
 * flags make case not matter. False where the core's function computes the
 * rows: flags the step does not take (read_flags), a start below 1 and a
 * count below 0, of which it raises the errors.
 */
static bool
replace_form(const TessFunctionCall *call, Size *start, Size *n, bool *icase)
{
	Oid			funcid = call->function->funcid;
	int32		first = 1;
	int32		count = 1;

	if (funcid != F_REGEXP_REPLACE_TEXT_TEXT_TEXT && funcid != F_REGEXP_REPLACE_TEXT_TEXT_TEXT_TEXT)
	{
		first = DatumGetInt32(call->args[3].scalar);
		if (call->nargs > 4)
			count = DatumGetInt32(call->args[4].scalar);
	}
	if (first < 1 || count < 0)
		return false;
	if (funcid == F_REGEXP_REPLACE_TEXT_TEXT_TEXT_TEXT
#if TESS_PG_MAJOR >= 15
		|| funcid == F_REGEXP_REPLACE_TEXT_TEXT_TEXT_INT4_INT4_TEXT
#endif
		)
	{
		bool		every = false;

		if (!read_flags(call->args[call->nargs - 1].scalar, &every, icase))
			return false;
		/* Of the form without a count; a count given wins over g. */
		if (funcid == F_REGEXP_REPLACE_TEXT_TEXT_TEXT_TEXT && every)
			count = 0;
	}
	*start = first - 1;
	*n = count;
	return true;
}

/*
 * regexp_replace of a string column by a pattern and a replacement that
 * are scalars, and its forms with flags, a start and a count that are
 * scalars too, the count of the call's arguments its function's: by the
 * crate, a word at a time, once the entry's pattern is compiled, with
 * regard to case or, of flags whose last of i and c is i, without it,
 * where the form's arguments are taken (replace_form), as they always are of
 * regexp_replace(text, text, text), whose call reads none; by the core's
 * function, a row at a time, otherwise.
 */
static TessStatusCode
regexp_replace_evaluate(TessFunctionCall *call)
{
	RegexStep	step;
	Size		start = 0;
	Size		n = 1;
	bool		icase = false;
	bool		taken = true;
	TessStatusCode code;

	if (call == NULL || call->struct_size < TESS_FUNCTION_CALL_MIN_SIZE ||
		call->nargs != replace_nargs(call->function->funcid) || call->args == NULL ||
		call->rows == NULL || call->values == NULL || call->non_nulls == NULL ||
		call->context == NULL)
		return tess_call_invalid(call, "regexp_replace takes a column and scalars: a pattern, "
								 "a replacement and the flags, start and count of its form");
	for (int position = 0; position < call->nargs; position++)
		if (call->args[position].struct_size < TESS_FUNCTION_ARG_MIN_SIZE ||
			tess_text_is_column(call, position) != (position == 0))
			return tess_call_invalid(call, "regexp_replace takes a column and scalars: a pattern, "
									 "a replacement and the flags, start and count of its form");
	if (call->function->funcid != F_REGEXP_REPLACE_TEXT_TEXT_TEXT)
		taken = replace_form(call, &start, &n, &icase);
	code = regex_step_start(&step, call, REGEX_USE_REPLACE, icase, taken);
	step.start = start;
	step.n = n;
	/* A start of 1 and the first match: the find of today, with its check of a held literal. */
	step.from = start != 0 || n != 1;
	if (code == TESS_OK)
		code = step_rows(&step, replace_call);
	regex_step_end(&step);
	return code;
}

/*
 * The size of the array regexp_match makes of a row's pieces from their
 * bounds, summed before a piece is made as construct_md_array sums it:
 * each piece a text value with its header of 4 bytes, aligned as text is,
 * then the array's header. Past array_limit, the most one allocation
 * holds, the core's error there: construct_md_array's own where the
 * elements' sum passes it, with the core's message of each version, so its
 * translation applies; else the allocation's where the array's header
 * takes the whole past it. The core builds the whole array of a subscript
 * too, so a subscript raises it at every n.
 */
static void
match_array_size(const Size *bounds, int pieces)
{
	Size		nbytes = 0;

	for (int piece = 0; piece < pieces; piece++)
	{
		/* The crate refuses a group that may take no part, so no element is NULL. */
		Assert(bounds[2 * piece] != SIZE_MAX);
		nbytes = INTALIGN(nbytes + VARHDRSZ + bounds[2 * piece + 1] - bounds[2 * piece]);
		if (nbytes > array_limit)
			ereport(ERROR,
					(errcode(ERRCODE_PROGRAM_LIMIT_EXCEEDED),
#if PG_VERSION_NUM >= 190000
					 errmsg("array size exceeds the maximum allowed (%zu)", array_limit)));
#else
					 errmsg("array size exceeds the maximum allowed (%d)", (int) array_limit)));
#endif
	}
	/* No bitmap: regexp-group-repetition, which takes such groups, adds its bytes and test. */
	nbytes += ARR_OVERHEAD_NONULLS(1);
	if (nbytes > array_limit)
		elog(ERROR, "invalid memory alloc request size %zu", nbytes);
}

/*
 * Whether no array of `pieces` pieces of a string of at most `longest`
 * bytes can pass array_limit, so that match_array_size could raise no
 * error for any row of a word whose longest string it is: each piece as
 * long as the string, its header and alignment summed as there.
 */
static inline bool
array_fits(Size longest, int pieces)
{
	return pieces * INTALIGN(VARHDRSZ + longest) + ARR_OVERHEAD_NONULLS(1) <= array_limit;
}

/*
 * The array regexp_match gives row `row` of arg, which matched, from the
 * bounds of its pieces, its size checked first by the caller
 * (match_array_size): as the core's build_regexp_match_result makes it, by
 * construct_md_array, in
 * the call's context, of text values of the pieces made in the step's
 * scratch context, a piece of SIZE_MAX a NULL element; the scratch context
 * is reset after.
 */
static Datum
match_array(RegexStep *step, const TessTextArg *arg, int row, const Size *bounds, int pieces)
{
	Datum		elements[REGEXP_PIECES];
	bool		nulls[REGEXP_PIECES];
	int			dims[1] = {pieces};
	int			lbs[1] = {1};
	const char *data;
	int			len;
	MemoryContext old;
	ArrayType  *array;

	row_string(arg, row, &data, &len);
	old = MemoryContextSwitchTo(step_scratch(step));
	for (int piece = 0; piece < pieces; piece++)
	{
		Size		start = bounds[2 * piece];
		Size		end = bounds[2 * piece + 1];

		nulls[piece] = start == SIZE_MAX;
		elements[piece] = nulls[piece] ? (Datum) 0 :
			PointerGetDatum(cstring_to_text_with_len(data + start, end - start));
	}
	MemoryContextSwitchTo(step->call->context);
	array = construct_md_array(elements, nulls, 1, dims, lbs, TEXTOID, -1, false, TYPALIGN_INT);
	MemoryContextSwitchTo(old);
	MemoryContextReset(step->scratch);
	return PointerGetDatum(array);
}

/*
 * A call of regexp_match, of its subscript or of substring over the rows
 * `rows` of a word (RegexCall): the bounds of the pieces of the rows that
 * matched, by the crate within the step's budget, into the step's bounds,
 * as tess_text_regexp_match lays them out, then each row's result after a
 * turn of the loop "regexp results". regexp_match makes each row's array
 * (match_array), its size checked first. The subscript and substring copy
 * the text of piece step->piece of each row once from its string, with no
 * array made; a row without a match, a piece outside 1 to the pattern's,
 * as the executor's fetch of an element outside the array's bounds, and a
 * group that takes no part are NULL. Of a subscript, the size of the array
 * of each row of the call that matched is checked first
 * (match_array_size), at every n, as the core makes the whole array before
 * it takes an element; substring's core function, textregexsubstr, makes
 * no array. Where no array of the word's longest string can pass the limit
 * (array_fits), no row's can, and the sizes are not summed row by row.
 */
static TessStatusCode
match_call(RegexStep *step, CallWord *w, uint64 rows, uint64 *done, uint64 *out, bool *to_core)
{
	TessFunctionCall *call = step->call;
	CallMasks  *masks = w->masks;
	Datum	   *values = (Datum *) call->values + w->base;
	bool		piece = step->subscript || call->function->funcid == F_SUBSTRING_TEXT_TEXT;
	uint32		pieces;
	uint64		matched;
	uint64		made = 0;
	bool		fits;
	TessStatusCode code;

	/* A match's value, with its groups, never a filter's. */
	Assert(step->entry->key.use == REGEX_USE_MATCH);
	if (step->bounds == NULL)
		step->bounds = MemoryContextAlloc(call->context, REGEXP_BOUNDS * sizeof(Size));
	masks->rows.bits[w->word] = rows;
	code = tess_text_regexp_match(step->entry->regex, w->arg, &masks->rows, w->word, w->scratch,
								  w->nscratch, step->budget, step->bounds, REGEXP_BOUNDS, &pieces,
								  &masks->out, &masks->rest, &masks->unfinished, &masks->given_up,
								  call->status);
	if (code != TESS_OK)
		return code;
	Assert(pieces >= 1 && pieces <= REGEXP_PIECES);
	/* The rows given up are crate_word's to give the core's function. */
	*done = rows & w->in_place & ~(masks->unfinished.bits[w->word] |
									masks->given_up.bits[w->word]);
	matched = masks->out.bits[w->word];
	fits = array_fits(w->longest, pieces);
	if (step->subscript && !fits)
		for (uint64 look = matched; look != 0; look &= look - 1)
			match_array_size(step->bounds + 2 * pieces * pg_rightmost_one_pos64(look), pieces);
	for (uint64 look = matched; look != 0; look &= look - 1)
	{
		int			bit = pg_rightmost_one_pos64(look);
		int			row = w->word * 64 + bit;

		if (!piece)
		{
			tess_loop_turn("regexp results");
			if (!fits)
				match_array_size(step->bounds + 2 * pieces * bit, pieces);
			values[row] = match_array(step, w->arg, row, step->bounds + 2 * pieces * bit, pieces);
		}
		else
		{
			const Size *bounds;
			const char *data;
			int			len;

			if (step->piece < 1 || step->piece > (int) pieces)
				continue;
			bounds = step->bounds + 2 * (pieces * bit + step->piece - 1);
			if (bounds[0] == SIZE_MAX)
				continue;
			tess_loop_turn("regexp results");
			row_string(w->arg, row, &data, &len);
			values[row] = PointerGetDatum(tess_arena_text(&step->arena, data + bounds[0],
														  bounds[1] - bounds[0]));
		}
		made |= UINT64CONST(1) << bit;
	}
	*out |= made;
	regex_counts[REGEX_CRATE_ROWS] += pg_popcount64(*done);
#ifdef USE_ASSERT_CHECKING
	check_word(step, w->arg, w->word, *done, made, w->base);
#endif
	return TESS_OK;
}

/*
 * regexp_match, its form with flags, the call's third argument, their
 * subscript by a scalar, the argument after their own, and
 * substring(text FROM text), of a string column by a pattern that is a
 * scalar, an entry they share: by the crate, a word at a time, once the
 * entry's pattern is compiled with its groups, with regard to case or,
 * of flags whose last of i and c is i, without it, where the flags are
 * taken (read_flags), regexp_match each row's array, its
 * subscript the text of piece n and substring that of its first piece,
 * the group 1 or the match of a pattern without groups; by the core's
 * function, a row at a time, otherwise: regexp_match_no_flags or
 * regexp_match, of whose array a subscript takes element n by
 * array_get_element, or textregexsubstr.
 */
static TessStatusCode
regexp_match_evaluate(TessFunctionCall *call)
{
	RegexStep	step;
	int			own;
	bool		icase = false;
	bool		taken;
	TessStatusCode code;

	if (call == NULL || call->struct_size < TESS_FUNCTION_CALL_MIN_SIZE)
		return tess_call_invalid(call, "regexp_match and substring take a column and a pattern, "
								 "regexp_match its flags and a subscript one more scalar");
	own = call->function->funcid == F_REGEXP_MATCH_TEXT_TEXT_TEXT ? 3 : 2;
	if ((call->nargs != own &&
		 (call->nargs != own + 1 || call->function->funcid == F_SUBSTRING_TEXT_TEXT)) ||
		call->args == NULL || call->rows == NULL || call->values == NULL ||
		call->non_nulls == NULL || call->context == NULL)
		return tess_call_invalid(call, "regexp_match and substring take a column and a pattern, "
								 "regexp_match its flags and a subscript one more scalar");
	for (int position = 0; position < call->nargs; position++)
		if (call->args[position].struct_size < TESS_FUNCTION_ARG_MIN_SIZE ||
			tess_text_is_column(call, position) != (position == 0))
			return tess_call_invalid(call, "regexp_match and substring take a column and a pattern, "
									 "regexp_match its flags and a subscript one more scalar");
	taken = own == 2 || read_flags(call->args[2].scalar, NULL, &icase);
	code = regex_step_start(&step, call, REGEX_USE_MATCH, icase, taken);
	/* substring's piece: the group 1, or the match of a pattern without groups. */
	step.piece = 1;
	if (call->nargs == own + 1)
	{
		/* The core's function stays the call's own, without n. */
		step.piece = DatumGetInt32(call->args[own].scalar);
		step.subscript = true;
		step.core_nargs = own;
	}
	if (code == TESS_OK)
		code = step_rows(&step, match_call);
	regex_step_end(&step);
	return code;
}

/*
 * A call of a filter over the rows `rows` of a word (RegexCall): the rows
 * narrowed by the crate within the step's budget to those whose string
 * holds a match of the pattern, or, of !~, holds none.
 */
static TessStatusCode
filter_call(RegexStep *step, CallWord *w, uint64 rows, uint64 *done, uint64 *out, bool *to_core)
{
	Oid			funcid = step->call->function->funcid;
	CallMasks  *masks = w->masks;
	uint64		kept;
	TessStatusCode code;

	/* A filter's value, compiled without its groups, never a replacement's. */
	Assert(step->entry->key.use == REGEX_USE_FILTER);
	masks->rows.bits[w->word] = rows;
	code = tess_text_regexp_filter(step->entry->regex, w->arg,
								   funcid == F_TEXTREGEXNE || funcid == F_BPCHARREGEXNE ||
								   funcid == F_TEXTICREGEXNE || funcid == F_BPCHARICREGEXNE,
								   &masks->rows, w->word, w->scratch, w->nscratch, step->budget,
								   &masks->rest, &masks->unfinished, &masks->given_up,
								   step->call->status);
	if (code != TESS_OK)
		return code;
	/* The rows given up are crate_word's to give the core's function. */
	*done = rows & w->in_place & ~(masks->unfinished.bits[w->word] |
									masks->given_up.bits[w->word]);
	kept = masks->rows.bits[w->word];
	*out |= kept;
	regex_counts[REGEX_CRATE_ROWS] += pg_popcount64(*done);
#ifdef USE_ASSERT_CHECKING
	check_word(step, w->arg, w->word, *done, kept, w->base);
#endif
	return TESS_OK;
}

/*
 * ~, !~, ~* and !~* of a string column and regexp_like by a pattern that
 * is a scalar, and regexp_like's form with flags, a scalar too: by the
 * crate, a word at a time, once the entry's pattern is compiled for a
 * filter, with regard to case or, of ~*, !~* and flags whose last of i and
 * c is i, without it, where the flags are taken (read_flags); by the
 * core's function, a row at a time, otherwise.
 */
static TessStatusCode
regexp_filter_evaluate(TessFunctionCall *call)
{
	RegexStep	step;
	Oid			funcid;
	bool		icase;
	bool		taken;
	TessStatusCode code;

	if (call == NULL || call->struct_size < TESS_FUNCTION_CALL_MIN_SIZE ||
#if TESS_PG_MAJOR >= 15
		call->nargs != (call->function->funcid == F_REGEXP_LIKE_TEXT_TEXT_TEXT ? 3 : 2) ||
#else
		call->nargs != 2 ||
#endif
		call->args == NULL || call->rows == NULL || call->context == NULL)
		return tess_call_invalid(call, "a filter by a regular expression takes a column and a "
								 "pattern, regexp_like its flags too");
	for (int position = 0; position < call->nargs; position++)
		if (call->args[position].struct_size < TESS_FUNCTION_ARG_MIN_SIZE ||
			tess_text_is_column(call, position) != (position == 0))
			return tess_call_invalid(call, "a filter by a regular expression takes a column and a "
									 "pattern, regexp_like its flags too");
	funcid = call->function->funcid;
	icase = funcid == F_TEXTICREGEXEQ || funcid == F_TEXTICREGEXNE ||
		funcid == F_BPCHARICREGEXEQ || funcid == F_BPCHARICREGEXNE;
	taken = call->nargs == 2 || read_flags(call->args[2].scalar, NULL, &icase);
	code = regex_step_start(&step, call, REGEX_USE_FILTER, icase, taken);
	if (code == TESS_OK)
		code = step_rows(&step, filter_call);
	regex_step_end(&step);
	return code;
}

/* Register regexp_replace and its forms, regexp_match and its form, substring and the filters. */
void
tess_register_regexp_functions(const TessFunctionRegistryOps *functions)
{
	for (int i = 0; i < lengthof(regexp_replace_functions); i++)
		functions->add(&regexp_replace_functions[i]);
	for (int i = 0; i < lengthof(regexp_match_functions); i++)
		functions->add(&regexp_match_functions[i]);
	functions->add(&substring_function);
	for (int i = 0; i < lengthof(regexp_filter_functions); i++)
		functions->add(&regexp_filter_functions[i]);
}

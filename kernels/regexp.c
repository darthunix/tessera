/*
 * Regular expressions as batch functions, over a string column and a
 * pattern that is a scalar, under a deterministic collation
 * (TESS_FUNCTION_DETERMINISTIC_COLLATION), the column read in the bytes
 * form where the expression gives it: regexp_replace(text, text, text), a
 * value of text with a replacement that is a scalar too; regexp_match(text,
 * text), a value of text[], and its subscript by a constant,
 * (regexp_match(s, p))[n], a value of text (TESS_FUNCTION_SUBSCRIPT);
 * substring(text, text), substring(s FROM p), a value of text; and the
 * filters, ~ and !~ of text and of char(n), and regexp_like(text, text),
 * predicates.
 *
 * The crate pg-regex computes them through the entry points of
 * tessera/text.h: a pattern compiled once into a TessRegex, by
 * tess_regex_compile with its replacement for regexp_replace and with an
 * empty one for regexp_match and substring, which share it, by
 * tess_regex_compile_filter, its groups read as groups that do not capture
 * as the core compiles a filter's, for a filter. Then, for each word of 64
 * rows, regexp_replace finds into the compiled value and writes the results
 * into a buffer, copied here into text values of the call's context;
 * regexp_match gets the bounds of the pieces of each row that matched, of
 * which the array is made here as the core makes it, or of which the
 * subscript copies the text of piece n, the array's size checked first in
 * either case as the core checks it, and substring that of the first
 * piece; a filter narrows the word of its rows. The compiled values are
 * kept for the process in a cache of entries found by the collation, the
 * use of the pattern (the calls it serves, which says how the crate
 * compiles it) and the bytes of the pattern and of the replacement, bounded
 * by the memory of its entries.
 *
 * The call's own core function (textregexreplace_noopt,
 * regexp_match_no_flags, with array_get_element for a subscript,
 * textregexsubstr, textregexeq, textregexne or regexp_like_no_flags) under
 * the call's collation computes rows a row at a time: all of a call when
 * the server is not in UTF-8, when the call has no collation, for a pattern
 * or a replacement past REGEXP_KEY_LONGEST bytes, for a pattern the crate
 * refused, and while the core has computed fewer rows of the entry than the
 * setting tessera.regexp_compile_rows says; and a word with a string longer
 * than the core takes, or, of regexp_replace, whose results pass one
 * allocation together. So the core compiles every pattern first, with the
 * call's own flags, and raises its errors at the first row it evaluates. It
 * runs through a call frame of the step's own, in a scratch context reset
 * after each row, and a value's result is copied into the call's context.
 *
 * A compressed or external value the crate leaves: it is detoasted here
 * for its row and computed as a column of that one row. In builds with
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
 * (longest_in_place), the unpacking of a compressed value (unpacked_rows)
 * and the rows of a value's call (value_rows) are the parts every step of a
 * regular expression shares.
 */
#include "postgres.h"

#include "catalog/pg_type_d.h"
#include "common/hashfn.h"
#include "fmgr.h"
#include "lib/ilist.h"
#include "mb/pg_wchar.h"
#include "port/pg_bitutils.h"
#include "utils/array.h"
#include "utils/builtins.h"
#include "utils/datum.h"
#include "utils/fmgroids.h"
#include "utils/fmgrprotos.h"
#include "utils/guc.h"
#include "utils/hsearch.h"
#include "utils/lsyscache.h"
#include "utils/memutils.h"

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

/* A batch's rows whose mask the call keeps on its stack. */
#define REGEXP_STACK_ROWS 1024

/* The most arguments of a call whose core's function a step calls. */
#define REGEXP_CORE_ARGS 3

/* The most pieces of a match: the crate takes at most 32 groups. */
#define REGEXP_PIECES 32

/* The slots of the bounds of a word's matches, two a piece of 64 rows. */
#define REGEXP_BOUNDS (2 * 64 * REGEXP_PIECES)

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
 * The key of an entry: the call's collation, the use of the pattern, and
 * the bytes of the pattern and of the replacement, empty but for a
 * replacement's use; of the caller for a lookup, and the entry's own
 * copies, in one allocation, in the cache.
 */
typedef struct RegexKey
{
	uint32		hash;
	Oid			collation;
	RegexUse	use;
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
 * match_bounds takes the bounds from the call's context at its first word.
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
	/* The piece piece_word gives each row that matched, counted from 1. */
	int			piece;
	/* A subscript's call: the core's result is an array, its element piece the row's. */
	bool		subscript;
} RegexStep;

/*
 * The counts of the cache: its entries and their memory, and, since the
 * process began, the patterns compiled, those the crate refused and the
 * rows the crate computed. The kernels' test module reads them.
 */
typedef enum RegexCount
{
	REGEX_ENTRIES,
	REGEX_MEMORY,
	REGEX_COMPILED,
	REGEX_REFUSED,
	REGEX_CRATE_ROWS,
	REGEX_COUNTS
} RegexCount;

static HTAB *regex_cache = NULL;
static dlist_head regex_order = DLIST_STATIC_INIT(regex_order);
static Size regex_bound = REGEXP_CACHE_BOUND;
static int64 regex_counts[REGEX_COUNTS];
/* The largest array of regexp_match, as one allocation holds, but for a test. */
static Size array_limit = MaxAllocSize;

static TessStatusCode regexp_replace_evaluate(TessFunctionCall *call);
static TessStatusCode regexp_match_evaluate(TessFunctionCall *call);
static TessStatusCode regexp_filter_evaluate(TessFunctionCall *call);

#define REGEXP_FLAGS (TESS_FUNCTION_STRICT | TESS_FUNCTION_DETERMINISTIC_COLLATION | \
					  TESS_FUNCTION_BYTES)

static const TessFunction regexp_replace_function = {
	TESS_ABI_INITIALIZER(TESS_FUNCTION_ABI_VERSION, TessFunction),
	.funcid = F_REGEXP_REPLACE_TEXT_TEXT_TEXT,
	.kind = TESS_FUNCTION_VALUE,
	.result_format = TESS_RESULT_DATUM,
	.flags = REGEXP_FLAGS,
	.evaluate = regexp_replace_evaluate,
};

/* regexp_match(text, text), and with a third argument its subscript. */
static const TessFunction regexp_match_function = {
	TESS_ABI_INITIALIZER(TESS_FUNCTION_ABI_VERSION, TessFunction),
	.funcid = F_REGEXP_MATCH_TEXT_TEXT,
	.kind = TESS_FUNCTION_VALUE,
	.result_format = TESS_RESULT_DATUM,
	.flags = REGEXP_FLAGS | TESS_FUNCTION_SUBSCRIPT,
	.evaluate = regexp_match_evaluate,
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
 * the core reads it, and a pattern.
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
	REGEXP_FILTER(F_REGEXP_LIKE_TEXT_TEXT),
};

/*
 * For the kernels' test module, which reaches them by
 * load_external_function, as no module of Tessera links another: the
 * counts in the order of RegexCount, a bound of the cache's memory for a
 * test, and a limit of the size of regexp_match's array for a test
 * (match_array_size), 0 for the default of each. None is a function of SQL
 * nor a field of an API table.
 */
PGDLLEXPORT void tess_regexp_test_counts(int64 *counts);
PGDLLEXPORT void tess_regexp_test_bound(Size bound);
PGDLLEXPORT void tess_regexp_test_array_limit(Size limit);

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
		a->pattern_len != b->pattern_len || a->replacement_len != b->replacement_len ||
		memcmp(a->pattern, b->pattern, a->pattern_len) != 0 ||
		memcmp(a->replacement, b->replacement, a->replacement_len) != 0;
}

/* An entry out of the cache, its compiled value and its key freed. */
static void
regex_forget(RegexEntry *entry)
{
	char	   *copy = (char *) entry->key.pattern;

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
 * made when missing, the most recently used now. The copies of its key
 * come first and are freed if the hash table cannot take the entry, so a
 * failure leaks nothing.
 */
static RegexEntry *
regex_entry(Oid collation, RegexUse use, const char *pattern, int pattern_len,
			const char *replacement, int replacement_len)
{
	RegexKey	key;
	RegexEntry *entry;
	char	   *copy;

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
	key.hash = hash_combine(hash_combine(murmurhash32(collation), murmurhash32(use)),
							hash_combine(hash_bytes((const unsigned char *) pattern, pattern_len),
										 hash_bytes((const unsigned char *) replacement,
													replacement_len)));
	key.collation = collation;
	key.use = use;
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
	entry->refused = false;
	entry->memory = sizeof(RegexEntry) + pattern_len + replacement_len;
	dlist_push_head(&regex_order, &entry->order);
	regex_counts[REGEX_ENTRIES]++;
	regex_counts[REGEX_MEMORY] += entry->memory;
	regex_evict(entry);
	return entry;
}

/*
 * The entry's compiled value, as its use compiles it, a match's with its
 * empty replacement, or its mark that the crate refused the pattern. The
 * value is compiled first and stored after, with no call between that can
 * fail, so a failure leaks nothing.
 */
static TessStatusCode
regex_compile(RegexEntry *entry, TessStatus *status)
{
	TessRegex  *regex;
	Size		memory;
	TessStatusCode code;

	if (entry->key.use == REGEX_USE_FILTER)
		code = tess_regex_compile_filter(entry->key.pattern, entry->key.pattern_len, &regex,
										 &memory, status);
	else
		code = tess_regex_compile(entry->key.pattern, entry->key.pattern_len,
								  entry->key.replacement, entry->key.replacement_len,
								  &regex, &memory, status);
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
 * Start a step over a call whose column is argument 0 and pattern argument
 * 1, and, for a replacement's use, whose replacement is argument 2: the
 * entry of the pattern for the use, made when missing, and compiled once
 * the core has computed the setting's rows of it. No entry where the
 * crate's answers are not the core's, a server not in UTF-8 or a call
 * without a collation, nor for a key past REGEXP_KEY_LONGEST bytes. A
 * failure to compile is the code returned, with the call's status;
 * regex_step_end follows in either case.
 */
static TessStatusCode
regex_step_start(RegexStep *step, TessFunctionCall *call, RegexUse use)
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
	if (GetDatabaseEncoding() != PG_UTF8 || !OidIsValid(call->inputcollid) ||
		pattern_len > REGEXP_KEY_LONGEST || replacement_len > REGEXP_KEY_LONGEST)
		return TESS_OK;
	step->entry = regex_entry(call->inputcollid, use, pattern, pattern_len, replacement,
							  replacement_len);
	if (step->entry->regex == NULL && !step->entry->refused &&
		step->entry->core_rows >= regex_compile_rows())
		return regex_compile(step->entry, call->status);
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

/* The end of a row of core_call: its value freed, the scratch context reset. */
static void
core_reset(RegexStep *step)
{
	tess_string_free(step->made);
	step->made = NULL;
	MemoryContextReset(step->scratch);
}

/*
 * A row of the core (core_call), the scratch context reset after it: a
 * predicate's result is a bool; a value's, by reference, is copied first
 * into the call's context, where the call's results live.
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
 * The selected rows of word `word` of arg that are not NULL computed by
 * the core's function, a row at a time (core_row): a predicate's rows
 * where it is true stay in word `word` of out; a value's results go into
 * the call's values from base on, and its rows whose result is not NULL
 * into word `word` of out. The rows computed.
 */
static int
core_word(RegexStep *step, const TessTextArg *arg, uint64 selected, int word, int base,
		  TessRowMask *out)
{
	TessFunctionCall *call = step->call;
	uint64		present = 0;
	int			computed = 0;

	for (uint64 look = selected; look != 0; look &= look - 1)
	{
		int			bit = pg_rightmost_one_pos64(look);
		int			row = word * 64 + bit;
		Datum		result;
		bool		isnull;

		if (tess_text_row_null(arg, row))
			continue;
		result = core_row(step, arg, row, &isnull);
		computed++;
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
	out->bits[word] = present;
	return computed;
}

/*
 * Every selected row of the call computed by the core's function, out
 * written as core_word writes it, a predicate's out its call's rows; the
 * rows computed are counted to the entry, if any.
 */
static void
core_rows(RegexStep *step, TessRowMask *out)
{
	const TessRowMask *rows = step->call->rows;
	int			nwords = tess_row_mask_word_count(rows->nrows);
	int64		computed = 0;

	for (int word = 0; word < nwords; word++)
		computed += core_word(step, &step->arg, rows->bits[word], word, 0, out);
	if (step->entry != NULL)
		step->entry->core_rows += computed;
}

/* A step's computing of row `row` as a column of its one row. */
typedef TessStatusCode (*RegexOneRow) (RegexStep *step, OneRow *one, int row);

/*
 * The rows of word `word` in rest, whose strings the crate left
 * compressed or external: each detoasted, given to compute as a column of
 * its one row, which puts the row's result in its place, and its copy
 * freed after. The first failure stops them and is returned.
 */
static TessStatusCode
unpacked_rows(RegexStep *step, int word, uint64 rest, RegexOneRow compute)
{
	TessStatusCode code = TESS_OK;

	for (uint64 look = rest; code == TESS_OK && look != 0; look &= look - 1)
	{
		int			row = word * 64 + pg_rightmost_one_pos64(look);
		OneRow		one;

		tess_one_row_of(&one, &step->arg, row, step->call);
		code = compute(step, &one, row);
		tess_one_row_free(&one);
	}
	return code;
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
}
#endif

/*
 * Word `word` of a column computed by the crate with the entry's compiled
 * value, the results made text values into the call's values from base
 * on; word `word` of non_nulls gets the selected rows without NULL, and
 * that of rest those of them the crate leaves, compressed or external.
 * *to_core, with nothing computed, for a word the core's function takes: a
 * string longer than it takes, or results that pass one allocation
 * together.
 */
static TessStatusCode
crate_word(RegexStep *step, const TessTextArg *arg, const TessRowMask *rows, int word,
		   int base, TessRowMask *non_nulls, TessRowMask *rest, bool *to_core)
{
	TessFunctionCall *call = step->call;
	TessRegex  *regex = step->entry->regex;
	Datum	   *values = (Datum *) call->values + base;
	uint64		in_place;
	Size		longest = longest_in_place(arg, rows->bits[word], word, &in_place);
	Size		nscratch;
	uint64	   *scratch;
	Size		length;
	char	   *buffer;
	Size		ends[64];
	Size		start = 0;
	uint64		done;
	TessStatusCode code;

	/* A replacement's value, never a filter's, which has no replacement. */
	Assert(step->entry->key.use == REGEX_USE_REPLACE);
	*to_core = false;
	if (longest > REGEXP_STRING_LONGEST)
	{
		*to_core = true;
		return TESS_OK;
	}
	/* A bit for each byte of the longest string, and one for its end. */
	nscratch = longest / 64 + 1;
	scratch = MemoryContextAllocZero(call->context, nscratch * sizeof(uint64));
	code = tess_text_regexp_find(regex, arg, rows, word, scratch, nscratch, &length,
								 non_nulls, rest, call->status);
	pfree(scratch);
	if (code != TESS_OK)
		return code;
	if (length > MaxAllocSize)
	{
		*to_core = true;
		return TESS_OK;
	}
	buffer = MemoryContextAllocZero(call->context, Max(length, 1));
	code = tess_text_regexp_write(regex, arg, rows, word, buffer, length, ends, call->status);
	done = non_nulls->bits[word] & ~rest->bits[word];
	for (uint64 look = done; code == TESS_OK && look != 0; look &= look - 1)
	{
		int			bit = pg_rightmost_one_pos64(look);

		values[word * 64 + bit] = PointerGetDatum(tess_arena_text(&step->arena, buffer + start,
																  ends[bit] - start));
		start = ends[bit];
	}
	pfree(buffer);
	if (code != TESS_OK)
		return code;
	regex_counts[REGEX_CRATE_ROWS] += pg_popcount64(done);
#ifdef USE_ASSERT_CHECKING
	check_word(step, arg, word, done, done, base);
#endif
	return TESS_OK;
}

/*
 * Word `word` of a column replaced by the crate (crate_word), or, for a
 * word the core's function takes, by the core's function, which leaves no
 * row in rest.
 */
static TessStatusCode
replace_word(RegexStep *step, const TessTextArg *arg, const TessRowMask *rows, int word,
			 int base, TessRowMask *non_nulls, TessRowMask *rest)
{
	bool		to_core;
	TessStatusCode code;

	code = crate_word(step, arg, rows, word, base, non_nulls, rest, &to_core);
	if (code == TESS_OK && to_core)
	{
		rest->bits[word] = 0;
		core_word(step, arg, rows->bits[word], word, base, non_nulls);
	}
	return code;
}

/* A value the crate left, detoasted, replaced as a column of its one row. */
static TessStatusCode
replace_one(RegexStep *step, OneRow *one, int row)
{
	return replace_word(step, &one->arg, &one->rows, 0, row, &one->result, &one->rest);
}

/* A step's computing of word `word` of a value's column, from base on. */
typedef TessStatusCode (*RegexWord) (RegexStep *step, const TessTextArg *arg,
									 const TessRowMask *rows, int word, int base,
									 TessRowMask *non_nulls, TessRowMask *rest);

/*
 * The rows of a value's call, once its step has started: by the core's
 * function, a row at a time, where the crate does not apply; else by
 * compute a word at a time, and the values it leaves in rest by one, each
 * as a column of its one row.
 */
static TessStatusCode
value_rows(RegexStep *step, RegexWord compute, RegexOneRow one)
{
	TessFunctionCall *call = step->call;
	uint64		rest_local[REGEXP_STACK_ROWS / 64];
	TessRowMask rest;
	TessStatusCode code = TESS_OK;
	int			nwords;

	if (step->entry == NULL || step->entry->regex == NULL)
	{
		core_rows(step, call->non_nulls);
		return TESS_OK;
	}
	nwords = tess_row_mask_word_count(call->rows->nrows);
	rest = tess_scratch_mask(rest_local, sizeof(rest_local), call->rows->nrows);
	for (int word = 0; code == TESS_OK && word < nwords; word++)
	{
		call->non_nulls->bits[word] = 0;
		if (call->rows->bits[word] == 0)
			continue;
		code = compute(step, &step->arg, call->rows, word, 0, call->non_nulls, &rest);
		if (code == TESS_OK)
			code = unpacked_rows(step, word, rest.bits[word], one);
	}
	tess_scratch_release(rest.bits, rest_local);
	return code;
}

/*
 * regexp_replace of a string column by a pattern and a replacement that
 * are scalars: by the crate, a word at a time, once the entry's pattern is
 * compiled; by the core's function, a row at a time, otherwise.
 */
static TessStatusCode
regexp_replace_evaluate(TessFunctionCall *call)
{
	RegexStep	step;
	TessStatusCode code;

	if (call == NULL || call->struct_size < TESS_FUNCTION_CALL_MIN_SIZE || call->nargs != 3 ||
		call->args == NULL || call->rows == NULL || call->values == NULL ||
		call->non_nulls == NULL || call->context == NULL)
		return tess_call_invalid(call, "regexp_replace takes a column, a pattern and a replacement");
	for (int position = 0; position < call->nargs; position++)
		if (call->args[position].struct_size < TESS_FUNCTION_ARG_MIN_SIZE ||
			tess_text_is_column(call, position) != (position == 0))
			return tess_call_invalid(call, "regexp_replace takes a column, a pattern and a replacement");
	code = regex_step_start(&step, call, REGEX_USE_REPLACE);
	if (code == TESS_OK)
		code = value_rows(&step, replace_word, replace_one);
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
 * The array regexp_match gives row `row` of arg, which matched, from the
 * bounds of its pieces: its size checked first (match_array_size), then, as
 * the core's build_regexp_match_result makes it, by construct_md_array, in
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

	match_array_size(bounds, pieces);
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
 * The bounds of the pieces of the matches of word `word` of a column, by
 * the crate with the entry's compiled value, into the step's bounds, as
 * tess_text_regexp_match lays them out, and the pattern's pieces into
 * *pieces; word `word` of non_nulls gets the rows that matched, that of
 * rest the selected rows the crate leaves, compressed or external, and
 * *in_place the selected rows it reads. A word with a string longer than
 * the core takes is computed by the core's function into the call's values
 * from base on, which leaves no row in rest, and *pieces is 0.
 */
static TessStatusCode
match_bounds(RegexStep *step, const TessTextArg *arg, const TessRowMask *rows, int word,
			 int base, TessRowMask *non_nulls, TessRowMask *rest, uint32 *pieces,
			 uint64 *in_place)
{
	TessFunctionCall *call = step->call;
	Size		longest = longest_in_place(arg, rows->bits[word], word, in_place);
	Size		nscratch;
	uint64	   *scratch;
	TessStatusCode code;

	/* A match's value, with its groups, never a filter's. */
	Assert(step->entry->key.use == REGEX_USE_MATCH);
	*pieces = 0;
	if (longest > REGEXP_STRING_LONGEST)
	{
		rest->bits[word] = 0;
		core_word(step, arg, rows->bits[word], word, base, non_nulls);
		return TESS_OK;
	}
	if (step->bounds == NULL)
		step->bounds = MemoryContextAlloc(call->context, REGEXP_BOUNDS * sizeof(Size));
	/* A bit for each byte of the longest string, and one for its end. */
	nscratch = longest / 64 + 1;
	scratch = MemoryContextAllocZero(call->context, nscratch * sizeof(uint64));
	code = tess_text_regexp_match(step->entry->regex, arg, rows, word, scratch, nscratch,
								  step->bounds, REGEXP_BOUNDS, pieces, non_nulls, rest,
								  call->status);
	pfree(scratch);
	Assert(code != TESS_OK || (*pieces >= 1 && *pieces <= REGEXP_PIECES));
	return code;
}

/*
 * Word `word` of a column matched by the crate (match_bounds), the arrays
 * of the rows that matched made into the call's values from base on
 * (match_array).
 */
static TessStatusCode
match_word(RegexStep *step, const TessTextArg *arg, const TessRowMask *rows, int word,
		   int base, TessRowMask *non_nulls, TessRowMask *rest)
{
	Datum	   *values = (Datum *) step->call->values + base;
	uint64		in_place;
	uint32		pieces;
	TessStatusCode code = match_bounds(step, arg, rows, word, base, non_nulls, rest, &pieces,
									   &in_place);

	if (code != TESS_OK || pieces == 0)
		return code;
	for (uint64 look = non_nulls->bits[word]; look != 0; look &= look - 1)
	{
		int			bit = pg_rightmost_one_pos64(look);

		values[word * 64 + bit] = match_array(step, arg, word * 64 + bit,
											  step->bounds + 2 * pieces * bit, pieces);
	}
	regex_counts[REGEX_CRATE_ROWS] += pg_popcount64(in_place);
#ifdef USE_ASSERT_CHECKING
	check_word(step, arg, word, in_place, non_nulls->bits[word], base);
#endif
	return TESS_OK;
}

/*
 * A value the crate left, detoasted, matched as a column of its one row:
 * its row in the call's non_nulls where it matched.
 */
static TessStatusCode
match_one(RegexStep *step, OneRow *one, int row)
{
	TessStatusCode code = match_word(step, &one->arg, &one->rows, 0, row, &one->result,
									 &one->rest);

	if (code == TESS_OK && one->out != 0)
		step->call->non_nulls->bits[row / 64] |= UINT64CONST(1) << (row % 64);
	return code;
}

/*
 * Word `word` of a column matched by the crate (match_bounds), the text of
 * piece step->piece of each row that matched copied once from its string
 * into the call's values from base on, with no array made; word `word` of
 * non_nulls keeps the rows whose piece took part in the match, so a row
 * without a match, a piece outside 1 to the pattern's, as the executor's
 * fetch of an element outside the array's bounds, and a group that takes
 * no part are NULL. Of a subscript, the size of the array of each row that
 * matched is checked first (match_array_size), at every n, as the core
 * makes the whole array before it takes an element; substring's core
 * function, textregexsubstr, makes no array.
 */
static TessStatusCode
piece_word(RegexStep *step, const TessTextArg *arg, const TessRowMask *rows, int word,
		   int base, TessRowMask *non_nulls, TessRowMask *rest)
{
	Datum	   *values = (Datum *) step->call->values + base;
	uint64		in_place;
	uint32		pieces;
	TessStatusCode code = match_bounds(step, arg, rows, word, base, non_nulls, rest, &pieces,
									   &in_place);

	if (code != TESS_OK || pieces == 0)
		return code;
	if (step->subscript)
		for (uint64 look = non_nulls->bits[word]; look != 0; look &= look - 1)
			match_array_size(step->bounds + 2 * pieces * pg_rightmost_one_pos64(look), pieces);
	if (step->piece < 1 || step->piece > (int) pieces)
		non_nulls->bits[word] = 0;
	for (uint64 look = non_nulls->bits[word]; look != 0; look &= look - 1)
	{
		int			bit = pg_rightmost_one_pos64(look);
		const Size *bounds = step->bounds + 2 * (pieces * bit + step->piece - 1);
		const char *data;
		int			len;

		if (bounds[0] == SIZE_MAX)
		{
			non_nulls->bits[word] &= ~(UINT64CONST(1) << bit);
			continue;
		}
		row_string(arg, word * 64 + bit, &data, &len);
		values[word * 64 + bit] = PointerGetDatum(tess_arena_text(&step->arena, data + bounds[0],
																  bounds[1] - bounds[0]));
	}
	regex_counts[REGEX_CRATE_ROWS] += pg_popcount64(in_place);
#ifdef USE_ASSERT_CHECKING
	check_word(step, arg, word, in_place, non_nulls->bits[word], base);
#endif
	return TESS_OK;
}

/*
 * A value the crate left, detoasted, its piece taken as a column of its one
 * row: its row in the call's non_nulls where the piece took part.
 */
static TessStatusCode
piece_one(RegexStep *step, OneRow *one, int row)
{
	TessStatusCode code = piece_word(step, &one->arg, &one->rows, 0, row, &one->result,
									 &one->rest);

	if (code == TESS_OK && one->out != 0)
		step->call->non_nulls->bits[row / 64] |= UINT64CONST(1) << (row % 64);
	return code;
}

/*
 * regexp_match, its subscript by a scalar, the call's third argument, and
 * substring(text FROM text), of a string column by a pattern that is a
 * scalar, an entry they share: by the crate, a word at a time, once the
 * entry's pattern is compiled with its groups, regexp_match each row's
 * array, its subscript the text of piece n and substring that of its first
 * piece, the group 1 or the match of a pattern without groups; by the
 * core's function, a row at a time, otherwise: regexp_match_no_flags, of
 * whose array a subscript takes element n by array_get_element, or
 * textregexsubstr.
 */
static TessStatusCode
regexp_match_evaluate(TessFunctionCall *call)
{
	RegexStep	step;
	TessStatusCode code;

	if (call == NULL || call->struct_size < TESS_FUNCTION_CALL_MIN_SIZE ||
		(call->nargs != 2 && (call->nargs != 3 || call->function->funcid != F_REGEXP_MATCH_TEXT_TEXT)) ||
		call->args == NULL || call->rows == NULL || call->values == NULL ||
		call->non_nulls == NULL || call->context == NULL)
		return tess_call_invalid(call, "regexp_match and substring take a column and a pattern, "
								 "a subscript of regexp_match one more scalar");
	for (int position = 0; position < call->nargs; position++)
		if (call->args[position].struct_size < TESS_FUNCTION_ARG_MIN_SIZE ||
			tess_text_is_column(call, position) != (position == 0))
			return tess_call_invalid(call, "regexp_match and substring take a column and a pattern, "
									 "a subscript of regexp_match one more scalar");
	code = regex_step_start(&step, call, REGEX_USE_MATCH);
	/* substring's piece: the group 1, or the match of a pattern without groups. */
	step.piece = 1;
	if (call->nargs == 3)
	{
		/* The core's function stays the call's own, regexp_match_no_flags, without n. */
		step.piece = DatumGetInt32(call->args[2].scalar);
		step.subscript = true;
		step.core_nargs = 2;
	}
	if (code == TESS_OK && (step.subscript || call->function->funcid == F_SUBSTRING_TEXT_TEXT))
		code = value_rows(&step, piece_word, piece_one);
	else if (code == TESS_OK)
		code = value_rows(&step, match_word, match_one);
	regex_step_end(&step);
	return code;
}

/*
 * Word `word` of rows narrowed by the crate with the entry's compiled value
 * to the rows whose string holds a match of the pattern, or, of !~, holds
 * none; word `word` of rest gets the rows whose string the crate leaves,
 * compressed or external, which leave rows. A word with a string longer
 * than the core takes is narrowed by the core's function, which leaves no
 * row in rest.
 */
static TessStatusCode
filter_word(RegexStep *step, const TessTextArg *arg, TessRowMask *rows, int word, int base,
			TessRowMask *rest)
{
	TessFunctionCall *call = step->call;
	Oid			funcid = call->function->funcid;
	uint64		selected = rows->bits[word];
	uint64		in_place;
	Size		longest = longest_in_place(arg, selected, word, &in_place);
	Size		nscratch;
	uint64	   *scratch;
	TessStatusCode code;

	/* A filter's value, compiled without its groups, never a replacement's. */
	Assert(step->entry->key.use == REGEX_USE_FILTER);
	if (longest > REGEXP_STRING_LONGEST)
	{
		core_word(step, arg, selected, word, base, rows);
		return TESS_OK;
	}
	/* A bit for each byte of the longest string, and one for its end. */
	nscratch = longest / 64 + 1;
	scratch = MemoryContextAllocZero(call->context, nscratch * sizeof(uint64));
	code = tess_text_regexp_filter(step->entry->regex, arg,
								   funcid == F_TEXTREGEXNE || funcid == F_BPCHARREGEXNE, rows,
								   word, scratch, nscratch, rest, call->status);
	pfree(scratch);
	if (code != TESS_OK)
		return code;
	regex_counts[REGEX_CRATE_ROWS] += pg_popcount64(in_place);
#ifdef USE_ASSERT_CHECKING
	check_word(step, arg, word, in_place, rows->bits[word], base);
#endif
	return TESS_OK;
}

/*
 * A value the crate left, detoasted, filtered as a column of its one row:
 * its row back in the call's rows where it stays.
 */
static TessStatusCode
filter_one(RegexStep *step, OneRow *one, int row)
{
	TessStatusCode code = filter_word(step, &one->arg, &one->rows, 0, row, &one->rest);

	if (code == TESS_OK && one->selected != 0)
		step->call->rows->bits[row / 64] |= UINT64CONST(1) << (row % 64);
	return code;
}

/*
 * ~ and !~ of a string column and regexp_like by a pattern that is a
 * scalar: by the crate, a word at a time, once the entry's pattern is
 * compiled for a filter; by the core's function, a row at a time,
 * otherwise.
 */
static TessStatusCode
regexp_filter_evaluate(TessFunctionCall *call)
{
	RegexStep	step;
	uint64		rest_local[REGEXP_STACK_ROWS / 64];
	TessRowMask rest;
	TessStatusCode code;
	int			nwords;

	if (call == NULL || call->struct_size < TESS_FUNCTION_CALL_MIN_SIZE || call->nargs != 2 ||
		call->args == NULL || call->rows == NULL || call->context == NULL)
		return tess_call_invalid(call, "a filter by a regular expression takes a column and a pattern");
	for (int position = 0; position < call->nargs; position++)
		if (call->args[position].struct_size < TESS_FUNCTION_ARG_MIN_SIZE ||
			tess_text_is_column(call, position) != (position == 0))
			return tess_call_invalid(call, "a filter by a regular expression takes a column and a pattern");
	code = regex_step_start(&step, call, REGEX_USE_FILTER);
	if (code == TESS_OK && (step.entry == NULL || step.entry->regex == NULL))
		core_rows(&step, call->rows);
	else if (code == TESS_OK)
	{
		nwords = tess_row_mask_word_count(call->rows->nrows);
		rest = tess_scratch_mask(rest_local, sizeof(rest_local), call->rows->nrows);
		for (int word = 0; code == TESS_OK && word < nwords; word++)
		{
			if (call->rows->bits[word] == 0)
				continue;
			code = filter_word(&step, &step.arg, call->rows, word, 0, &rest);
			if (code == TESS_OK)
				code = unpacked_rows(&step, word, rest.bits[word], filter_one);
		}
		tess_scratch_release(rest.bits, rest_local);
	}
	regex_step_end(&step);
	return code;
}

/* Register regexp_replace, regexp_match, substring and the filters. */
void
tess_register_regexp_functions(const TessFunctionRegistryOps *functions)
{
	functions->add(&regexp_replace_function);
	functions->add(&regexp_match_function);
	functions->add(&substring_function);
	for (int i = 0; i < lengthof(regexp_filter_functions); i++)
		functions->add(&regexp_filter_functions[i]);
}

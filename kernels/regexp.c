/*
 * regexp_replace(text, text, text) as a batch function: a string column,
 * and a pattern and a replacement that are scalars, under a deterministic
 * collation (TESS_FUNCTION_DETERMINISTIC_COLLATION), the column read in the
 * bytes form where the expression gives it.
 *
 * The crate pg-regex computes it through the entry points of
 * tessera/text.h: a pattern and its replacement compiled once into a
 * TessRegex, then, for each word of 64 rows, a find into the compiled value
 * and a write of the results into a buffer, copied here into text values
 * of the call's context. The compiled values are kept for the process in
 * a cache of entries found by the collation and the bytes of the pattern
 * and of the replacement, bounded by the memory of its entries.
 *
 * The core's function, textregexreplace_noopt under the call's collation,
 * computes rows a row at a time: all of a call when the server is not in
 * UTF-8, when the call has no collation, for a pattern or a replacement
 * past REGEXP_KEY_LONGEST bytes, for a pattern the crate refused, and while
 * the core has computed fewer rows of the entry than the setting
 * tessera.regexp_compile_rows says; and a word with a string longer than
 * the core takes, or whose results pass one allocation together. So the
 * core compiles every pattern first, and raises its errors at the first
 * row it evaluates.
 *
 * A compressed or external value the crate leaves: it is detoasted here
 * for its row and computed as a column of that one row. In builds with
 * assertions each row the crate computes is compared with the core's
 * function.
 */
#include "postgres.h"

#include "common/hashfn.h"
#include "fmgr.h"
#include "lib/ilist.h"
#include "mb/pg_wchar.h"
#include "port/pg_bitutils.h"
#include "utils/builtins.h"
#include "utils/fmgroids.h"
#include "utils/fmgrprotos.h"
#include "utils/guc.h"
#include "utils/hsearch.h"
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

/*
 * The key of an entry: the call's collation and the bytes of the pattern
 * and of the replacement, of the caller for a lookup and the entry's own
 * copies, in one allocation, in the cache.
 */
typedef struct RegexKey
{
	uint32		hash;
	Oid			collation;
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

static TessStatusCode regexp_replace_evaluate(TessFunctionCall *call);

static const TessFunction regexp_replace_function = {
	TESS_ABI_INITIALIZER(TESS_FUNCTION_ABI_VERSION, TessFunction),
	.funcid = F_REGEXP_REPLACE_TEXT_TEXT_TEXT,
	.kind = TESS_FUNCTION_VALUE,
	.result_format = TESS_RESULT_DATUM,
	.flags = TESS_FUNCTION_STRICT | TESS_FUNCTION_DETERMINISTIC_COLLATION | TESS_FUNCTION_BYTES,
	.evaluate = regexp_replace_evaluate,
};

/*
 * For the kernels' test module, which reaches them by
 * load_external_function, as no module of Tessera links another: the
 * counts in the order of RegexCount, and a bound of the cache's memory for
 * a test, 0 for the default. Neither is a function of SQL nor a field of
 * an API table.
 */
PGDLLEXPORT void tess_regexp_test_counts(int64 *counts);
PGDLLEXPORT void tess_regexp_test_bound(Size bound);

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

	return a->hash != b->hash || a->collation != b->collation ||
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
 * The entry of a pattern and a replacement under a collation, made when
 * missing, the most recently used now. The copies of its key come first
 * and are freed if the hash table cannot take the entry, so a failure
 * leaks nothing.
 */
static RegexEntry *
regex_entry(Oid collation, const char *pattern, int pattern_len,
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
		regex_cache = hash_create("Tessera regexp_replace patterns", 64, &ctl,
								  HASH_ELEM | HASH_FUNCTION | HASH_COMPARE | HASH_CONTEXT);
	}
	key.hash = hash_combine(murmurhash32(collation),
							hash_combine(hash_bytes((const unsigned char *) pattern, pattern_len),
										 hash_bytes((const unsigned char *) replacement,
													replacement_len)));
	key.collation = collation;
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
 * The entry's compiled value, or its mark that the crate refused the
 * pattern. The value is compiled first and stored after, with no call
 * between that can fail, so a failure leaks nothing.
 */
static TessStatusCode
regex_compile(RegexEntry *entry, TessStatus *status)
{
	TessRegex  *regex;
	Size		memory;
	TessStatusCode code;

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

/* The core's function over a value of a row, in the current memory context. */
static Datum
regexp_core(const TessFunctionCall *call, Datum value)
{
	return DirectFunctionCall3Coll(textregexreplace_noopt, call->inputcollid, value,
								   call->args[1].scalar, call->args[2].scalar);
}

/*
 * The selected rows of word `word` of a column computed by the core's
 * function, a row at a time, into the call's values from base on, in the
 * call's context; word `word` of non_nulls gets those without NULL. The
 * rows computed.
 */
static int
core_word(TessFunctionCall *call, const TessTextArg *arg, uint64 selected, int word,
		  int base, TessRowMask *non_nulls)
{
	Datum	   *values = (Datum *) call->values + base;
	uint64		present = 0;
	MemoryContext old = MemoryContextSwitchTo(call->context);

	for (uint64 look = selected; look != 0; look &= look - 1)
	{
		int			bit = pg_rightmost_one_pos64(look);
		int			row = word * 64 + bit;
		struct varlena *made;

		if (tess_text_row_null(arg, row))
			continue;
		values[row] = regexp_core(call, tess_core_value(arg, row, call, &made));
		tess_string_free(made);
		present |= UINT64CONST(1) << bit;
	}
	MemoryContextSwitchTo(old);
	non_nulls->bits[word] = present;
	return pg_popcount64(present);
}

#ifdef USE_ASSERT_CHECKING
/*
 * The rows done of word `word` of a column, which the crate computed,
 * against the core's function, but a string that is not valid UTF-8 or
 * holds a zero byte, for which the crate does not promise the core's
 * answer; a difference raises an internal error naming the row.
 */
static void
check_word(TessFunctionCall *call, const TessTextArg *arg, int word, uint64 done, int base)
{
	Datum	   *values = (Datum *) call->values + base;

	for (uint64 look = done; look != 0; look &= look - 1)
	{
		int			row = word * 64 + pg_rightmost_one_pos64(look);
		text	   *ours = (text *) DatumGetPointer(values[row]);
		const char *data;
		int			len;
		struct varlena *made;
		text	   *core;

		if (arg->bytes != NULL)
		{
			data = arg->bytes->data[row];
			len = arg->bytes->lengths[row];
		}
		else
		{
			data = VARDATA_ANY(DatumGetPointer(arg->column->values[row]));
			len = VARSIZE_ANY_EXHDR(DatumGetPointer(arg->column->values[row]));
		}
		if (!pg_verifymbstr(data, len, true))
			continue;
		core = DatumGetTextPP(regexp_core(call, tess_core_value(arg, row, call, &made)));
		if (VARSIZE_ANY_EXHDR(core) != VARSIZE_ANY_EXHDR(ours) ||
			memcmp(VARDATA_ANY(core), VARDATA_ANY(ours), VARSIZE_ANY_EXHDR(ours)) != 0)
			elog(ERROR, "regexp_replace of row %d by the crate pg-regex differs from the core's function",
				 base + row);
		pfree(core);
		tess_string_free(made);
	}
}
#endif

/*
 * Word `word` of a column computed by the crate with a compiled value, the
 * results made text values into the call's values from base on; word
 * `word` of non_nulls gets the selected rows without NULL, and that of rest
 * those of them the crate leaves, compressed or external. *to_core, with
 * nothing computed, for a word the core's function takes: a string longer
 * than it takes, or results that pass one allocation together.
 */
static TessStatusCode
crate_word(TessFunctionCall *call, TessRegex *regex, const TessTextArg *arg,
		   const TessRowMask *rows, int word, int base, TessRowMask *non_nulls,
		   TessRowMask *rest, TextArena *arena, bool *to_core)
{
	Datum	   *values = (Datum *) call->values + base;
	Size		longest = 0;
	Size		nscratch;
	uint64	   *scratch;
	Size		length;
	char	   *buffer;
	Size		ends[64];
	Size		start = 0;
	uint64		done;
	TessStatusCode code;

	*to_core = false;
	for (uint64 look = rows->bits[word]; look != 0; look &= look - 1)
	{
		int			row = word * 64 + pg_rightmost_one_pos64(look);
		struct varlena *string;

		if (tess_text_row_null(arg, row))
			continue;
		if (arg->bytes != NULL)
		{
			longest = Max(longest, arg->bytes->lengths[row]);
			continue;
		}
		string = (struct varlena *) DatumGetPointer(arg->column->values[row]);
		if (!VARATT_IS_COMPRESSED(string) && !VARATT_IS_EXTERNAL(string))
			longest = Max(longest, VARSIZE_ANY_EXHDR(string));
	}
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

		values[word * 64 + bit] = PointerGetDatum(tess_arena_text(arena, buffer + start,
																  ends[bit] - start));
		start = ends[bit];
	}
	pfree(buffer);
	if (code != TESS_OK)
		return code;
	regex_counts[REGEX_CRATE_ROWS] += pg_popcount64(done);
#ifdef USE_ASSERT_CHECKING
	check_word(call, arg, word, done, base);
#endif
	return TESS_OK;
}

/*
 * regexp_replace of a string column by a pattern and a replacement that
 * are scalars: by the crate, a word at a time, once the entry's pattern is
 * compiled; by the core's function, a row at a time, otherwise.
 */
static TessStatusCode
regexp_replace_evaluate(TessFunctionCall *call)
{
	TessTextArg arg;
	const char *pattern;
	const char *replacement;
	int			pattern_len;
	int			replacement_len;
	struct varlena *pattern_copy;
	struct varlena *replacement_copy;
	RegexEntry *entry = NULL;
	TextArena	arena = {0};
	uint64		rest_local[REGEXP_STACK_ROWS / 64];
	TessRowMask rest;
	TessStatusCode code = TESS_OK;
	int			nwords;

	if (call == NULL || call->struct_size < TESS_FUNCTION_CALL_MIN_SIZE || call->nargs != 3 ||
		call->args == NULL || call->rows == NULL || call->values == NULL ||
		call->non_nulls == NULL || call->context == NULL)
		return tess_call_invalid(call, "regexp_replace takes a column, a pattern and a replacement");
	for (int position = 0; position < call->nargs; position++)
		if (call->args[position].struct_size < TESS_FUNCTION_ARG_MIN_SIZE ||
			tess_text_is_column(call, position) != (position == 0))
			return tess_call_invalid(call, "regexp_replace takes a column, a pattern and a replacement");
	arg = tess_text_column(call, 0);
	arena.context = call->context;
	nwords = tess_row_mask_word_count(call->rows->nrows);
	pattern_copy = tess_string_bytes(call->args[1].scalar, &pattern, &pattern_len);
	replacement_copy = tess_string_bytes(call->args[2].scalar, &replacement, &replacement_len);
	/* The crate's answers are the core's for UTF-8 and under a collation. */
	if (GetDatabaseEncoding() == PG_UTF8 && OidIsValid(call->inputcollid) &&
		pattern_len <= REGEXP_KEY_LONGEST && replacement_len <= REGEXP_KEY_LONGEST)
	{
		entry = regex_entry(call->inputcollid, pattern, pattern_len, replacement,
							replacement_len);
		if (entry->regex == NULL && !entry->refused &&
			entry->core_rows >= regex_compile_rows())
			code = regex_compile(entry, call->status);
	}
	if (code == TESS_OK && (entry == NULL || entry->regex == NULL))
	{
		int64		computed = 0;

		for (int word = 0; word < nwords; word++)
			computed += core_word(call, &arg, call->rows->bits[word], word, 0, call->non_nulls);
		if (entry != NULL)
			entry->core_rows += computed;
	}
	else if (code == TESS_OK)
	{
		rest = tess_scratch_mask(rest_local, sizeof(rest_local), call->rows->nrows);
		for (int word = 0; code == TESS_OK && word < nwords; word++)
		{
			bool		to_core;

			call->non_nulls->bits[word] = 0;
			if (call->rows->bits[word] == 0)
				continue;
			code = crate_word(call, entry->regex, &arg, call->rows, word, 0, call->non_nulls,
							  &rest, &arena, &to_core);
			if (code == TESS_OK && to_core)
			{
				core_word(call, &arg, call->rows->bits[word], word, 0, call->non_nulls);
				continue;
			}
			/* A value the crate left, detoasted, as a column of its one row. */
			for (uint64 look = code == TESS_OK ? rest.bits[word] : 0; look != 0; look &= look - 1)
			{
				int			row = word * 64 + pg_rightmost_one_pos64(look);
				OneRow		one;

				tess_one_row_of(&one, &arg, row, call);
				code = crate_word(call, entry->regex, &one.arg, &one.rows, 0, row, &one.result,
								  &one.rest, &arena, &to_core);
				if (code == TESS_OK && to_core)
					core_word(call, &one.arg, one.selected, 0, row, &one.result);
				tess_one_row_free(&one);
				if (code != TESS_OK)
					break;
			}
		}
		tess_scratch_release(rest.bits, rest_local);
	}
	tess_string_free(pattern_copy);
	tess_string_free(replacement_copy);
	return code;
}

/* Register regexp_replace. */
void
tess_register_regexp_functions(const TessFunctionRegistryOps *functions)
{
	functions->add(&regexp_replace_function);
}

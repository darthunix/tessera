/*
 * COPY ... TO ... (FORMAT parquet): the module's hook of utility
 * statements takes a COPY whose options name the format parquet before
 * the core does, keeps the core's checks of COPY TO in their order, and
 * writes the rows through the writer of crates/tessera-parquet into a
 * file that replaces the target whole. Every other statement goes on to
 * the previous hook or to the core as it came.
 *
 * The rows come through a receiver of the executor, which keeps them by
 * column in portions and gives each portion to the writer; the bytes the
 * writer gives back go to a temporary file beside the target, which a
 * rename publishes once it is whole. The writer and the temporary file
 * belong to a resource of the statement's resource owner, so that an
 * abort, a cancel or the end of the backend frees the one and removes
 * the other.
 */
#include "postgres.h"

#include <fcntl.h>
#include <sys/stat.h>
#include <unistd.h>

#include "access/sysattr.h"
#include "access/table.h"
#include "access/tupdesc.h"
#include "access/xlog.h"
#include "catalog/pg_authid.h"
#include "catalog/pg_inherits.h"
#include "catalog/pg_type.h"
#include "commands/copy.h"
#include "commands/defrem.h"
#include "executor/executor.h"
#include "mb/pg_wchar.h"
#include "miscadmin.h"
#include "nodes/makefuncs.h"
#include "nodes/parsenodes.h"
#include "parser/parse_node.h"
#include "parser/parse_relation.h"
#include "storage/fd.h"
#include "tcop/tcopprot.h"
#include "tcop/utility.h"
#include "utils/acl.h"
#include "utils/builtins.h"
#include "utils/lsyscache.h"
#include "utils/memutils.h"
#include "utils/rel.h"
#include "utils/resowner.h"
#include "utils/rls.h"
#include "utils/snapmgr.h"

#include "tessera_parquet.h"
#include "tessera_parquet_writer.h"

static ProcessUtility_hook_type previous_utility = NULL;

/* A portion ends at these rows, or before a row that would carry its
 * bytes, a word a value and the strings' bytes, past these bytes. */
#define PORTION_ROWS 8192
#define PORTION_BYTES ((size_t) 16 * 1024 * 1024)
/* The bytes written between two turns of the loop that writes them. */
#define WRITE_CHUNK ((size_t) 1024 * 1024)
/* The names tried for a temporary file. */
#define TEMP_TRIES 10

/* The number of the backend's next temporary file. */
static uint32 temp_counter = 0;

/*
 * The writer of a statement and its temporary file, in TopMemoryContext,
 * owned by a resource of the statement's resource owner. Its release, at
 * an abort or at the backend's exit, frees the writer and the name
 * `temp` holds, and removes the file once `created` says the module made
 * it.
 */
typedef struct CopyFile
{
	TessParquetWriter *writer;
	char	   *temp;
	bool		created;
	mode_t		mode;			/* the bits the file gets when it is whole */
	ResourceOwner owner;
} CopyFile;

static void release_copy_file(Datum resource);

static const ResourceOwnerDesc copy_file_desc = {
	.name = "tessera_parquet COPY file",
	.release_phase = RESOURCE_RELEASE_AFTER_LOCKS,
	.release_priority = RELEASE_PRIO_FIRST,
	.ReleaseResource = release_copy_file,
	.DebugPrint = NULL,
};

/* A column of a portion: words, or the bytes of strings in an arena. */
typedef struct PortionColumn
{
	bool		bytes;			/* text, varchar or bytea */
	uint64	   *values;			/* a word a row */
	uint64	   *nulls;			/* the mask of the NULL rows */
	uint32	   *offsets;		/* rows + 1 offsets into the arena */
	char	   *arena;
	size_t		arena_len;
	size_t		arena_cap;
} PortionColumn;

/* The receiver of the rows of a statement. */
typedef struct CopyReceiver
{
	DestReceiver pub;
	int			ncolumns;
	char	  **names;			/* the columns' names, for messages */
	PortionColumn *columns;
	TessParquetPortionColumn *given;
	struct varlena **detoasted;	/* a row's strings */
	uint32		rows_cap;		/* the most rows of a portion */
	uint32		rows;
	size_t		bytes;
	uint64		processed;		/* the rows given to the writer */
	MemoryContext arena_context;	/* reset after each portion */
	MemoryContext row_context;	/* reset at each row */
	CopyFile   *file;
	int			fd;
} CopyReceiver;

/* The options of the core's formats, refused with the format parquet. */
static const char *const core_options[] = {
	"freeze", "delimiter", "null", "default", "header", "quote", "escape",
	"force_quote", "force_not_null", "force_null", "convert_selectively",
	"encoding",
#if PG_VERSION_NUM >= 190000
	"force_array",
#endif
	"on_error", "log_verbosity", "reject_limit",
};

/* The codecs of the format that the wrapper does not read back. */
static const char *const other_codecs[] = {
	"gzip", "lzo", "brotli", "lz4", "lz4_raw", "zstd",
};

/* What a statement's options ask. */
typedef struct CopyOptions
{
	int32		compression;	/* TESS_PARQUET_COMPRESSION_* */
} CopyOptions;

/*
 * Whether a statement's first option of the format names parquet, as the
 * core compares a format's name: the option's value, as written, against
 * the format's name in lower case. The core checks the options in their
 * order, so a statement whose first format is another one is the core's,
 * which refuses that format or the second one as the core does.
 */
static bool
names_parquet(const CopyStmt *stmt)
{
	ListCell   *lc;

	foreach(lc, stmt->options)
	{
		DefElem    *def = lfirst_node(DefElem, lc);

		if (strcmp(def->defname, "format") == 0)
			return def->arg != NULL && IsA(def->arg, String) &&
				strcmp(strVal(def->arg), "parquet") == 0;
	}
	return false;
}

static bool
listed(const char *name, const char *const *names, int count)
{
	for (int i = 0; i < count; i++)
		if (strcmp(name, names[i]) == 0)
			return true;
	return false;
}

/*
 * The options, checked as the core's ProcessCopyOptions checks its own:
 * one at a time, in their order, an option given twice refused where it
 * comes again.
 */
static CopyOptions
parse_options(ParseState *pstate, const List *options)
{
	CopyOptions result = {TESS_PARQUET_COMPRESSION_SNAPPY};
	bool		format_seen = false;
	bool		compression_seen = false;
	ListCell   *lc;

	foreach(lc, options)
	{
		DefElem    *def = lfirst_node(DefElem, lc);

		if (strcmp(def->defname, "format") == 0)
		{
			if (format_seen)
				errorConflictingDefElem(def, pstate);
			format_seen = true;
		}
		else if (strcmp(def->defname, "compression") == 0)
		{
			char	   *codec;

			if (compression_seen)
				errorConflictingDefElem(def, pstate);
			compression_seen = true;
			codec = defGetString(def);
			if (strcmp(codec, "snappy") == 0)
				result.compression = TESS_PARQUET_COMPRESSION_SNAPPY;
			else if (strcmp(codec, "uncompressed") == 0)
				result.compression = TESS_PARQUET_COMPRESSION_UNCOMPRESSED;
			else if (listed(codec, other_codecs, lengthof(other_codecs)))
				ereport(ERROR,
						(errcode(ERRCODE_FEATURE_NOT_SUPPORTED),
						 errmsg("COPY compression \"%s\" is not supported", codec),
						 errhint("A Parquet file is written with \"snappy\" or \"uncompressed\"."),
						 parser_errposition(pstate, def->location)));
			else
				ereport(ERROR,
						(errcode(ERRCODE_INVALID_PARAMETER_VALUE),
						 errmsg("COPY compression \"%s\" not recognized", codec),
						 parser_errposition(pstate, def->location)));
		}
		else if (listed(def->defname, core_options, lengthof(core_options)))
			ereport(ERROR,
					(errcode(ERRCODE_FEATURE_NOT_SUPPORTED),
					 errmsg("COPY option \"%s\" is not supported with FORMAT parquet",
							def->defname),
					 parser_errposition(pstate, def->location)));
		else
			ereport(ERROR,
					(errcode(ERRCODE_SYNTAX_ERROR),
					 errmsg("option \"%s\" not recognized", def->defname),
					 parser_errposition(pstate, def->location)));
	}
	return result;
}

/*
 * The target, checked before any row is read: nothing, or a regular file
 * the server may write and, in a directory with the sticky bit, one it
 * may also replace. Sets *exists and, for a file, *mode, its permission
 * bits.
 */
static void
check_target(const char *path, bool *exists, mode_t *mode)
{
	struct stat st;
	struct stat dir_st;
	char	   *dir;
	int			fd;

	*exists = false;
	if (lstat(path, &st) != 0)
	{
		if (errno == ENOENT)
			return;
		ereport(ERROR,
				(errcode_for_file_access(),
				 errmsg("could not stat file \"%s\": %m", path)));
	}
	if (S_ISDIR(st.st_mode))
		ereport(ERROR,
				(errcode(ERRCODE_WRONG_OBJECT_TYPE),
				 errmsg("\"%s\" is a directory", path)));
	if (!S_ISREG(st.st_mode))
		ereport(ERROR,
				(errcode(ERRCODE_WRONG_OBJECT_TYPE),
				 errmsg("\"%s\" is not a regular file", path),
				 errdetail("COPY TO a Parquet file replaces the file at the path with a new one.")));

	/*
	 * Opened as the core opens it, to write, but not truncated; a link or
	 * a pipe put there since is refused, not followed or waited on.
	 */
	fd = OpenTransientFile(path, O_WRONLY | O_NOFOLLOW | O_NONBLOCK | PG_BINARY);
	if (fd < 0)
		ereport(ERROR,
				(errcode_for_file_access(),
				 errmsg("could not open file \"%s\" for writing: %m", path)));
	CloseTransientFile(fd);

	/*
	 * In a directory with the sticky bit only the owner of a file, or of
	 * the directory, may replace it.
	 */
	dir = pstrdup(path);
	get_parent_directory(dir);
	if (dir[0] == '\0')
		dir = pstrdup("/");
	if (stat(dir, &dir_st) != 0)
		ereport(ERROR,
				(errcode_for_file_access(),
				 errmsg("could not stat directory \"%s\": %m", dir)));
	if ((dir_st.st_mode & S_ISVTX) != 0 && st.st_uid != geteuid() &&
		dir_st.st_uid != geteuid())
		ereport(ERROR,
				(errcode(ERRCODE_INSUFFICIENT_PRIVILEGE),
				 errmsg("could not replace file \"%s\": it belongs to another user",
						path),
				 errdetail("Its directory has the sticky bit.")));
	*exists = true;
	/*
	 * The bits of the owner, the group and others: the core writes over
	 * the file, and a write clears its setuid and setgid bits.
	 */
	*mode = st.st_mode & 0777;
}

/* Frees the writer and removes the temporary file, if made. */
static void
drop_copy_file(CopyFile *file)
{
	if (file->writer != NULL)
		tess_parquet_writer_free(file->writer);
	if (file->temp != NULL)
	{
		if (file->created && unlink(file->temp) != 0 && errno != ENOENT)
			ereport(WARNING,
					(errcode_for_file_access(),
					 errmsg("could not remove file \"%s\": %m", file->temp)));
		pfree(file->temp);
	}
	pfree(file);
}

static void
release_copy_file(Datum resource)
{
	drop_copy_file((CopyFile *) DatumGetPointer(resource));
}

/*
 * Raises the error of a call into the writer that failed: its message,
 * UTF-8, in the database's encoding, the column it names, with its type
 * where `desc` is given and a hint to cast a type refused, and the row's
 * place among the rows written.
 */
static void
raise_writer(const TessParquetStatus *status, int32 column, const char *const *names,
			 TupleDesc desc, uint64 first_row)
{
	const char *s = status->sqlstate;
	int			code = MAKE_SQLSTATE(s[0], s[1], s[2], s[3], s[4]);
	char	   *message = pg_any_to_server(status->message, strlen(status->message),
										   PG_UTF8);
	Form_pg_attribute attr = desc != NULL && column >= 0 ? TupleDescAttr(desc, column) : NULL;

	if (column < 0)
		ereport(ERROR, (errcode(code), errmsg("%s", message)));
	ereport(ERROR,
			(errcode(code),
			 errmsg("column \"%s\": %s", names[column], message),
			 attr != NULL ?
			 errdetail("The column is of type %s.",
					   format_type_with_typemod(attr->atttypid, attr->atttypmod)) : 0,
			 attr != NULL && code == ERRCODE_FEATURE_NOT_SUPPORTED ?
			 errhint("Copy a query that casts the column to a type a Parquet file holds.") : 0,
			 status->row >= 0 ?
			 errdetail("The value is in row %llu of the rows written.",
					   (unsigned long long) (first_row + (uint64) status->row + 1)) : 0));
	pg_unreachable();
}

/* Writes bytes to the temporary file, with a turn every mebibyte. */
static void
write_bytes(const CopyReceiver *r, const uint8 *bytes, size_t len)
{
	while (len > 0)
	{
		size_t		chunk = Min(len, WRITE_CHUNK);
		ssize_t		done;

		tess_loop_turn("parquet copy write");
		errno = 0;
		done = write(r->fd, bytes, chunk);
		if (done < 0 && errno == EINTR)
			continue;
		if (done <= 0)
		{
			/* A write that wrote nothing without an error is a full disk. */
			if (errno == 0)
				errno = ENOSPC;
			ereport(ERROR,
					(errcode_for_file_access(),
					 errmsg("could not write file \"%s\": %m", r->file->temp)));
		}
		bytes += done;
		len -= (size_t) done;
	}
}

/* The portion to the writer, its bytes to the file, and a new portion. */
static void
write_portion(CopyReceiver *r)
{
	const uint8 *bytes;
	size_t		len;
	int32		column = -1;
	TessParquetStatus status;

	for (int c = 0; c < r->ncolumns; c++)
	{
		PortionColumn *col = &r->columns[c];
		TessParquetPortionColumn *given = &r->given[c];

		given->nulls = col->nulls;
		if (col->bytes)
		{
			given->values = NULL;
			given->arena = (const uint8 *) col->arena;
			given->arena_len = col->arena_len;
			given->offsets = col->offsets;
		}
		else
		{
			given->values = col->values;
			given->arena = NULL;
			given->arena_len = 0;
			given->offsets = NULL;
		}
	}
	if (!tess_parquet_writer_append(r->file->writer, r->given, r->rows, &bytes, &len,
									&column, &status))
		raise_writer(&status, column, (const char *const *) r->names, NULL, r->processed);
	write_bytes(r, bytes, len);
	r->processed += r->rows;
	r->rows = 0;
	r->bytes = 0;
	MemoryContextReset(r->arena_context);
	for (int c = 0; c < r->ncolumns; c++)
	{
		PortionColumn *col = &r->columns[c];

		memset(col->nulls, 0, sizeof(uint64) * ((r->rows_cap + 63) / 64));
		if (col->bytes)
		{
			col->offsets[0] = 0;
			col->arena = NULL;
			col->arena_len = 0;
			col->arena_cap = 0;
		}
	}
}

/* Room for len more bytes in a column's arena. */
static void
arena_reserve(CopyReceiver *r, PortionColumn *col, size_t len)
{
	size_t		need = col->arena_len + len;
	size_t		cap;

	if (need <= col->arena_cap)
		return;
	/*
	 * A portion's arena holds 16 MiB or one value, below the gigabyte; a
	 * small start keeps a portion of many columns of strings small.
	 */
	cap = Max(need, Max(col->arena_cap * 2, (size_t) 1024));
	if (cap > MaxAllocSize)
		cap = need;
	if (col->arena == NULL)
		col->arena = MemoryContextAlloc(r->arena_context, cap);
	else
		col->arena = repalloc(col->arena, cap);
	col->arena_cap = cap;
}

static bool
copy_receive(TupleTableSlot *slot, DestReceiver *self)
{
	CopyReceiver *r = (CopyReceiver *) self;
	size_t		row_bytes = sizeof(uint64) * r->ncolumns;
	uint32		row;
	MemoryContext old;

	slot_getallattrs(slot);
	MemoryContextReset(r->row_context);
	old = MemoryContextSwitchTo(r->row_context);
	for (int c = 0; c < r->ncolumns; c++)
	{
		r->detoasted[c] = NULL;
		if (r->columns[c].bytes && !slot->tts_isnull[c])
		{
			r->detoasted[c] = pg_detoast_datum_packed((struct varlena *)
													  DatumGetPointer(slot->tts_values[c]));
			row_bytes += VARSIZE_ANY_EXHDR(r->detoasted[c]);
		}
	}
	MemoryContextSwitchTo(old);

	if (r->rows == r->rows_cap ||
		(r->rows > 0 && r->bytes + row_bytes > PORTION_BYTES))
		write_portion(r);

	row = r->rows;
	for (int c = 0; c < r->ncolumns; c++)
	{
		PortionColumn *col = &r->columns[c];

		if (slot->tts_isnull[c])
			col->nulls[row / 64] |= UINT64CONST(1) << (row % 64);
		if (!col->bytes)
			col->values[row] = slot->tts_isnull[c] ? 0 : (uint64) slot->tts_values[c];
		else
		{
			if (!slot->tts_isnull[c])
			{
				size_t		len = VARSIZE_ANY_EXHDR(r->detoasted[c]);

				/* An empty value copies nothing: the arena may not exist yet. */
				if (len > 0)
				{
					arena_reserve(r, col, len);
					memcpy(col->arena + col->arena_len, VARDATA_ANY(r->detoasted[c]), len);
					col->arena_len += len;
				}
			}
			col->offsets[row + 1] = (uint32) col->arena_len;
		}
	}
	r->rows++;
	r->bytes += row_bytes;
	return true;
}

static void
copy_startup(DestReceiver *self, int operation, TupleDesc typeinfo)
{
}

static void
copy_shutdown(DestReceiver *self)
{
}

static void
copy_destroy(DestReceiver *self)
{
}

/*
 * The receiver of the columns of desc, with the arrays of a portion:
 * rows enough that the columns' words fit in a portion's bytes.
 */
static CopyReceiver *
make_receiver(TupleDesc desc)
{
	CopyReceiver *r = palloc0_object(CopyReceiver);
	int			n = desc->natts;

	r->pub.receiveSlot = copy_receive;
	r->pub.rStartup = copy_startup;
	r->pub.rShutdown = copy_shutdown;
	r->pub.rDestroy = copy_destroy;
	r->pub.mydest = DestCopyOut;
	r->ncolumns = n;
	r->rows_cap = (uint32) Max(1, Min((size_t) PORTION_ROWS,
									  PORTION_BYTES / (sizeof(uint64) * Max(n, 1))));
	r->names = palloc_array(char *, Max(n, 1));
	r->columns = palloc0_array(PortionColumn, Max(n, 1));
	r->given = palloc0_array(TessParquetPortionColumn, Max(n, 1));
	r->detoasted = palloc0_array(struct varlena *, Max(n, 1));
	r->arena_context = AllocSetContextCreate(CurrentMemoryContext, "COPY TO Parquet arenas",
											 ALLOCSET_DEFAULT_SIZES);
	r->row_context = AllocSetContextCreate(CurrentMemoryContext, "COPY TO Parquet row",
										   ALLOCSET_DEFAULT_SIZES);
	r->fd = -1;
	for (int c = 0; c < n; c++)
	{
		Form_pg_attribute attr = TupleDescAttr(desc, c);
		int32		typmod = attr->atttypmod;
		Oid			base = getBaseTypeAndTypmod(attr->atttypid, &typmod);
		PortionColumn *col = &r->columns[c];

		r->names[c] = pstrdup(NameStr(attr->attname));
		col->bytes = base == TEXTOID || base == VARCHAROID || base == BYTEAOID;
		col->nulls = palloc0_array(uint64, (r->rows_cap + 63) / 64);
		if (col->bytes)
			col->offsets = palloc0_array(uint32, r->rows_cap + 1);
		else
			col->values = palloc_array(uint64, r->rows_cap);
	}
	return r;
}

/*
 * The writer of the columns of desc, owned by a resource of the current
 * resource owner from the moment it exists; a column the writer refuses
 * is refused before any file is made.
 */
static CopyFile *
make_writer(TupleDesc desc, const CopyReceiver *r, int32 compression)
{
	TessParquetField *fields = palloc0_array(TessParquetField, Max(desc->natts, 1));
	CopyFile   *file;
	TessParquetWriter *writer = NULL;
	int32		column = -1;
	TessParquetStatus status;

	for (int c = 0; c < desc->natts; c++)
	{
		Form_pg_attribute attr = TupleDescAttr(desc, c);
		int32		typmod = attr->atttypmod;
		Oid			base = getBaseTypeAndTypmod(attr->atttypid, &typmod);
		const char *name = NameStr(attr->attname);

		fields[c].name = pg_server_to_any(name, strlen(name), PG_UTF8);
		fields[c].name_len = strlen(fields[c].name);
		fields[c].type_oid = base;
		fields[c].typmod = typmod;
	}
	ResourceOwnerEnlarge(CurrentResourceOwner);
	file = MemoryContextAllocZero(TopMemoryContext, sizeof(CopyFile));
	if (!tess_parquet_writer_new(fields, desc->natts, compression,
								 GetDatabaseEncoding() == PG_UTF8, &writer, &column,
								 &status))
	{
		pfree(file);
		raise_writer(&status, column, (const char *const *) r->names, desc, 0);
	}
	file->writer = writer;
	file->owner = CurrentResourceOwner;
	ResourceOwnerRemember(file->owner, PointerGetDatum(file), &copy_file_desc);

	/* A type the writer takes is one of words or one of bytes. */
	for (int c = 0; c < desc->natts; c++)
	{
		int16		typlen;
		bool		byval;

		get_typlenbyval(fields[c].type_oid, &typlen, &byval);
		if (!r->columns[c].bytes && !byval)
			elog(ERROR, "column \"%s\" is neither of words nor of bytes", r->names[c]);
	}
	return file;
}

/*
 * The temporary file beside the target, created new: a name taken is
 * left as it is and the next tried, ten in all. It stays readable and
 * writable by the server's user alone until it is whole, so that no
 * other user reads its rows and the workers of a copy in parallel may
 * open it for writing; publish gives it its bits, the old file's or
 * those of a new file of the core's COPY.
 */
static int
make_temp(CopyFile *file, const char *target, bool exists, mode_t mode)
{
	char	   *dir = pstrdup(target);
	const char *base = last_dir_separator(target);
	int			fd = -1;
	int			save_errno;

	get_parent_directory(dir);
	base = base != NULL ? base + 1 : target;
	for (int i = 0; i < TEMP_TRIES; i++)
	{
		/* Owned by the file before the open, which may raise an ERROR. */
		file->temp = MemoryContextStrdup(TopMemoryContext,
										 psprintf("%s/.%s.tmp.%d.%u",
												  strcmp(dir, "/") == 0 ? "" : dir,
												  base, MyProcPid, temp_counter++));
		fd = OpenTransientFilePerm(file->temp, O_WRONLY | O_CREAT | O_EXCL | PG_BINARY,
								   S_IRUSR | S_IWUSR);
		if (fd >= 0)
		{
			file->created = true;
			break;
		}
		save_errno = errno;
		pfree(file->temp);
		file->temp = NULL;
		errno = save_errno;
		if (errno != EEXIST || i == TEMP_TRIES - 1)
			ereport(ERROR,
					(errcode_for_file_access(),
					 errmsg("could not create a temporary file beside \"%s\": %m",
							target)));
	}
	file->mode = exists ? mode : (S_IRUSR | S_IWUSR | S_IRGRP | S_IROTH);
	return fd;
}

/*
 * The whole file given its bits, made durable and renamed over the
 * target, then its directory synced: an error before the rename leaves
 * the old target, one after it the new file, whole.
 */
static void
publish(CopyFile *file, int fd, const char *target)
{
	char	   *dir = pstrdup(target);
	int			dfd;

	if (fchmod(fd, file->mode) != 0)
		ereport(ERROR,
				(errcode_for_file_access(),
				 errmsg("could not change the mode of file \"%s\": %m", file->temp)));
	if (pg_fsync(fd) != 0)
		ereport(ERROR,
				(errcode_for_file_access(),
				 errmsg("could not fsync file \"%s\": %m", file->temp)));
	if (CloseTransientFile(fd) != 0)
		ereport(ERROR,
				(errcode_for_file_access(),
				 errmsg("could not close file \"%s\": %m", file->temp)));
	/* A cancel that came while the last bytes were written ends it here. */
	CHECK_FOR_INTERRUPTS();
	if (rename(file->temp, target) != 0)
		ereport(ERROR,
				(errcode_for_file_access(),
				 errmsg("could not rename file \"%s\" to \"%s\": %m",
						file->temp, target)));
	pfree(file->temp);
	file->temp = NULL;
	file->created = false;

	/*
	 * The directory, as fsync_fname syncs one, but with an ERROR of its
	 * own: one it may not open for reading, or a system that does not
	 * sync directories, is let be.
	 */
	get_parent_directory(dir);
	if (dir[0] == '\0')
		dir = pstrdup("/");
	dfd = OpenTransientFile(dir, O_RDONLY | PG_BINARY);
	if (dfd < 0)
	{
		if (errno != EACCES && errno != EISDIR)
			ereport(ERROR,
					(errcode_for_file_access(),
					 errmsg("could not open directory \"%s\": %m", dir)));
		return;
	}
	if (pg_fsync(dfd) != 0 && errno != EBADF && errno != EINVAL)
	{
		int			saved = errno;

		CloseTransientFile(dfd);
		errno = saved;
		ereport(ERROR,
				(errcode_for_file_access(),
				 errmsg("could not fsync directory \"%s\": %m", dir)));
	}
	CloseTransientFile(dfd);
}

/*
 * The query of a statement, analyzed and rewritten, checked as
 * BeginCopyTo checks it.
 */
static Query *
analyze_query(ParseState *pstate, RawStmt *raw)
{
	List	   *rewritten;
	Query	   *query;

	rewritten = pg_analyze_and_rewrite_fixedparams(raw, pstate->p_sourcetext, NULL, 0, NULL);
	if (rewritten == NIL)
		ereport(ERROR,
				(errcode(ERRCODE_FEATURE_NOT_SUPPORTED),
				 errmsg("DO INSTEAD NOTHING rules are not supported for COPY")));
	if (list_length(rewritten) > 1)
	{
		foreach_node(Query, q, rewritten)
		{
			if (q->querySource == QSRC_QUAL_INSTEAD_RULE)
				ereport(ERROR,
						(errcode(ERRCODE_FEATURE_NOT_SUPPORTED),
						 errmsg("conditional DO INSTEAD rules are not supported for COPY")));
			if (q->querySource == QSRC_NON_INSTEAD_RULE)
				ereport(ERROR,
						(errcode(ERRCODE_FEATURE_NOT_SUPPORTED),
						 errmsg("DO ALSO rules are not supported for COPY")));
		}
		ereport(ERROR,
				(errcode(ERRCODE_FEATURE_NOT_SUPPORTED),
				 errmsg("multi-statement DO INSTEAD rules are not supported for COPY")));
	}
	query = linitial_node(Query, rewritten);
	if (query->utilityStmt != NULL && IsA(query->utilityStmt, CreateTableAsStmt))
		ereport(ERROR,
				(errcode(ERRCODE_FEATURE_NOT_SUPPORTED),
				 errmsg("COPY (SELECT INTO) is not supported")));
	if (query->utilityStmt != NULL)
		ereport(ERROR,
				(errcode(ERRCODE_FEATURE_NOT_SUPPORTED),
				 errmsg("COPY query must not be a utility command")));
	if (query->commandType != CMD_SELECT && query->returningList == NIL)
		ereport(ERROR,
				(errcode(ERRCODE_FEATURE_NOT_SUPPORTED),
				 errmsg("COPY query must have a RETURNING clause")));
	return query;
}

/*
 * Runs the plan into a new file at the target and returns the rows
 * written: the plan started, the path checked, the writer made, the
 * target checked, the temporary file created, the rows written, the file
 * published.
 */
static uint64
run_into_file(PlannedStmt *plan, const char *source, const char *target,
			  const CopyOptions *options)
{
	QueryDesc  *desc;
	CopyReceiver *r;
	CopyFile   *file;
	const uint8 *bytes;
	size_t		len;
	TessParquetStatus status;
	bool		exists;
	mode_t		mode = 0;
	uint64		processed;

	PushCopiedSnapshot(GetActiveSnapshot());
	UpdateActiveSnapshotCommandId();
	desc = CreateQueryDesc(plan, source, GetActiveSnapshot(), InvalidSnapshot,
						   None_Receiver, NULL, NULL, 0);
	ExecutorStart(desc, 0);

	/* The path, as BeginCopyTo checks it after the plan. */
	if (!is_absolute_path(target))
		ereport(ERROR,
				(errcode(ERRCODE_INVALID_NAME),
				 errmsg("relative path not allowed for COPY to file")));

	r = make_receiver(desc->tupDesc);
	desc->dest = (DestReceiver *) r;
	file = make_writer(desc->tupDesc, r, options->compression);
	r->file = file;
	check_target(target, &exists, &mode);
	r->fd = make_temp(file, target, exists, mode);

	ExecutorRun(desc, ForwardScanDirection, 0);
	if (r->rows > 0)
		write_portion(r);
	ExecutorFinish(desc);
	ExecutorEnd(desc);
	FreeQueryDesc(desc);
	PopActiveSnapshot();

	if (!tess_parquet_writer_finish(file->writer, &bytes, &len, &status))
		raise_writer(&status, -1, (const char *const *) r->names, NULL, r->processed);
	write_bytes(r, bytes, len);
	publish(file, r->fd, target);
	processed = r->processed;
	ResourceOwnerForget(file->owner, PointerGetDatum(file), &copy_file_desc);
	drop_copy_file(file);
	MemoryContextDelete(r->arena_context);
	MemoryContextDelete(r->row_context);
	return processed;
}

/*
 * The kinds of relation BeginCopyTo refuses for a table read without row
 * security, by the core's version: a partitioned table is copied with its
 * partitions on PostgreSQL 19 and later, unless one is a foreign table,
 * and refused on 18.
 */
static void
refuse_relation(Relation rel)
{
	const char *name = RelationGetRelationName(rel);
	char		relkind = rel->rd_rel->relkind;

	if (relkind == RELKIND_VIEW)
		ereport(ERROR,
				(errcode(ERRCODE_WRONG_OBJECT_TYPE),
				 errmsg("cannot copy from view \"%s\"", name),
				 errhint("Try the COPY (SELECT ...) TO variant.")));
	if (relkind == RELKIND_MATVIEW && !RelationIsPopulated(rel))
		ereport(ERROR,
				(errcode(ERRCODE_FEATURE_NOT_SUPPORTED),
				 errmsg("cannot copy from unpopulated materialized view \"%s\"", name),
				 errhint("Use the REFRESH MATERIALIZED VIEW command.")));
	if (relkind == RELKIND_FOREIGN_TABLE)
		ereport(ERROR,
				(errcode(ERRCODE_WRONG_OBJECT_TYPE),
				 errmsg("cannot copy from foreign table \"%s\"", name),
				 errhint("Try the COPY (SELECT ...) TO variant.")));
	if (relkind == RELKIND_SEQUENCE)
		ereport(ERROR,
				(errcode(ERRCODE_WRONG_OBJECT_TYPE),
				 errmsg("cannot copy from sequence \"%s\"", name)));
	if (relkind == RELKIND_PARTITIONED_TABLE)
	{
#if PG_VERSION_NUM >= 190000
		foreach_oid(child, find_all_inheritors(RelationGetRelid(rel), AccessShareLock, NULL))
		{
			char		child_kind = get_rel_relkind(child);

			if (child_kind == RELKIND_FOREIGN_TABLE)
			{
				char	   *child_name = get_rel_name(child);

				ereport(ERROR,
						(errcode(ERRCODE_WRONG_OBJECT_TYPE),
						 errmsg("cannot copy from foreign table \"%s\"", child_name),
						 errdetail("Partition \"%s\" is a foreign table in partitioned table \"%s\".",
								   child_name, name),
						 errhint("Try the COPY (SELECT ...) TO variant.")));
			}
			if (RecoveryInProgress() &&
				get_rel_persistence(child) == RELPERSISTENCE_UNLOGGED)
			{
				char	   *child_name = get_rel_name(child);

				ereport(ERROR,
						(errcode(ERRCODE_FEATURE_NOT_SUPPORTED),
						 errmsg("cannot access temporary or unlogged relations during recovery"),
						 errdetail("Partition \"%s\" is an unlogged table in partitioned table \"%s\".",
								   child_name, name)));
			}
		}
#else
		ereport(ERROR,
				(errcode(ERRCODE_WRONG_OBJECT_TYPE),
				 errmsg("cannot copy from partitioned table \"%s\"", name),
				 errhint("Try the COPY (SELECT ...) TO variant.")));
#endif
	}
	else if (relkind != RELKIND_RELATION && relkind != RELKIND_MATVIEW)
		ereport(ERROR,
				(errcode(ERRCODE_WRONG_OBJECT_TYPE),
				 errmsg("cannot copy from non-table relation \"%s\"", name)));
	if (!RelationIsPermanent(rel) && RecoveryInProgress())
		ereport(ERROR,
				(errcode(ERRCODE_FEATURE_NOT_SUPPORTED),
				 errmsg("cannot access temporary or unlogged relations during recovery")));
}

/* A column of a target list, by its name. */
static ResTarget *
column_target(Node *field)
{
	ColumnRef  *ref = makeNode(ColumnRef);
	ResTarget  *target = makeNode(ResTarget);

	ref->fields = list_make1(field);
	ref->location = -1;
	target->val = (Node *) ref;
	target->location = -1;
	return target;
}

/*
 * The query of a table, checked as DoCopy and BeginCopyTo check it: the
 * table locked, the privileges of the columns CopyGetAttnums lists, row
 * security, and without it the kinds of relation refused. Under row
 * security the query is the one DoCopy builds, SELECT * or the list;
 * without it, SELECT of the columns CopyGetAttnums gave. Both read the
 * table qualified by its schema, ONLY but for a partitioned table on 19
 * and later. The table stays locked; its OID goes to relid.
 */
static RawStmt *
table_query(ParseState *pstate, const CopyStmt *stmt, const PlannedStmt *pstmt, Oid *relid)
{
	Relation	rel = table_openrv(stmt->relation, AccessShareLock);
	TupleDesc	desc = RelationGetDescr(rel);
	ParseNamespaceItem *nsitem;
	RTEPermissionInfo *perminfo;
	List	   *attnums;
	List	   *targets = NIL;
	SelectStmt *select = makeNode(SelectStmt);
	RangeVar   *from;
	RawStmt    *raw = makeNode(RawStmt);

	*relid = RelationGetRelid(rel);
	nsitem = addRangeTableEntryForRelation(pstate, rel, AccessShareLock, NULL, false, false);
	perminfo = nsitem->p_perminfo;
	perminfo->requiredPerms = ACL_SELECT;
	attnums = CopyGetAttnums(desc, rel, stmt->attlist);
	foreach_int(attnum, attnums)
		perminfo->selectedCols = bms_add_member(perminfo->selectedCols,
												attnum - FirstLowInvalidHeapAttributeNumber);
	ExecCheckPermissions(pstate->p_rtable, list_make1(perminfo), true);

	if (check_enable_rls(*relid, InvalidOid, false) == RLS_ENABLED)
	{
		if (stmt->attlist == NIL)
		{
			ResTarget  *star = column_target((Node *) makeNode(A_Star));

			targets = list_make1(star);
		}
		else
			foreach_node(String, name, stmt->attlist)
				targets = lappend(targets, column_target((Node *) name));
	}
	else
	{
		refuse_relation(rel);
		foreach_int(attnum, attnums)
		{
			char	   *name = NameStr(TupleDescAttr(desc, attnum - 1)->attname);

			targets = lappend(targets, column_target((Node *) makeString(pstrdup(name))));
		}
	}

	from = makeRangeVar(get_namespace_name(RelationGetNamespace(rel)),
						pstrdup(RelationGetRelationName(rel)), -1);
#if PG_VERSION_NUM >= 190000
	from->inh = rel->rd_rel->relkind == RELKIND_PARTITIONED_TABLE;
#else
	from->inh = false;
#endif
	select->targetList = targets;
	select->fromClause = list_make1(from);
	raw->stmt = (Node *) select;
	raw->stmt_location = pstmt->stmt_location;
	raw->stmt_len = pstmt->stmt_len;
	table_close(rel, NoLock);
	return raw;
}

/* The statement, in the core's order of checks. */
static void
parquet_copy(ParseState *pstate, const CopyStmt *stmt, const PlannedStmt *pstmt,
			 QueryCompletion *qc)
{
	CopyOptions options;
	RawStmt    *raw = NULL;
	Oid			relid = InvalidOid;
	Query	   *query;
	PlannedStmt *plan;
	uint64		processed;

	check_stack_depth();

	/* The forms the module does not take, refused first. */
	if (stmt->is_from)
		ereport(ERROR,
				(errcode(ERRCODE_FEATURE_NOT_SUPPORTED),
				 errmsg("COPY FROM is not supported with FORMAT parquet")));
	if (stmt->filename == NULL)
		ereport(ERROR,
				(errcode(ERRCODE_FEATURE_NOT_SUPPORTED),
				 errmsg("COPY TO STDOUT is not supported with FORMAT parquet"),
				 errhint("Write the file on the server with COPY TO a path.")));
	if (stmt->is_program)
		ereport(ERROR,
				(errcode(ERRCODE_FEATURE_NOT_SUPPORTED),
				 errmsg("COPY TO PROGRAM is not supported with FORMAT parquet")));

	/* The right to write a file, as DoCopy checks it. */
	if (!has_privs_of_role(GetUserId(), ROLE_PG_WRITE_SERVER_FILES))
		ereport(ERROR,
				(errcode(ERRCODE_INSUFFICIENT_PRIVILEGE),
				 errmsg("permission denied to COPY to a file"),
				 errdetail("Only roles with privileges of the \"%s\" role may COPY to a file.",
						   "pg_write_server_files"),
				 errhint("Anyone can COPY to stdout or from stdin. "
						 "psql's \\copy command also works for anyone.")));

	if (stmt->relation != NULL)
		raw = table_query(pstate, stmt, pstmt, &relid);

	options = parse_options(pstate, stmt->options);

	if (raw == NULL)
	{
		/* The query, copied: its analysis changes it. */
		raw = makeNode(RawStmt);
		raw->stmt = copyObject(stmt->query);
		raw->stmt_location = pstmt->stmt_location;
		raw->stmt_len = pstmt->stmt_len;
	}
	query = analyze_query(pstate, raw);
#if PG_VERSION_NUM >= 190000
	plan = pg_plan_query(query, pstate->p_sourcetext, CURSOR_OPT_PARALLEL_OK, NULL, NULL);
#else
	plan = pg_plan_query(query, pstate->p_sourcetext, CURSOR_OPT_PARALLEL_OK, NULL);
#endif

	/*
	 * The plan reads the table locked, as the core checks it of a table
	 * under row security: the query names the table again, by its schema.
	 */
	if (OidIsValid(relid) && !list_member_oid(plan->relationOids, relid))
		ereport(ERROR,
				(errcode(ERRCODE_OBJECT_NOT_IN_PREREQUISITE_STATE),
				 errmsg("relation referenced by COPY statement has changed")));
	processed = run_into_file(plan, pstate->p_sourcetext, stmt->filename, &options);
	if (qc != NULL)
		SetQueryCompletion(qc, CMDTAG_COPY, processed);
}

static void
parquet_utility(PlannedStmt *pstmt, const char *query_string,
				bool read_only_tree, ProcessUtilityContext context,
				ParamListInfo params, QueryEnvironment *query_env,
				DestReceiver *dest, QueryCompletion *qc)
{
	Node	   *tree = pstmt->utilityStmt;

	if (IsA(tree, CopyStmt) && names_parquet((const CopyStmt *) tree))
	{
		ParseState *pstate;

		/*
		 * A statement given read only, as one of a cached plan, is worked
		 * on in a copy: its analysis changes the tree.
		 */
		if (read_only_tree)
			tree = copyObject(tree);
		pstate = make_parsestate(NULL);
		pstate->p_sourcetext = query_string;
		pstate->p_queryEnv = query_env;
		parquet_copy(pstate, (const CopyStmt *) tree, pstmt, qc);
		free_parsestate(pstate);
		return;
	}
	if (previous_utility != NULL)
		previous_utility(pstmt, query_string, read_only_tree, context, params,
						 query_env, dest, qc);
	else
		standard_ProcessUtility(pstmt, query_string, read_only_tree, context,
								params, query_env, dest, qc);
}

void
parquet_copy_init(void)
{
	previous_utility = ProcessUtility_hook;
	ProcessUtility_hook = parquet_utility;
}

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
#include "nodes/nodeFuncs.h"
#include "mb/pg_wchar.h"
#include "miscadmin.h"
#include "nodes/makefuncs.h"
#include "nodes/parsenodes.h"
#include "nodes/plannodes.h"
#include "parser/parse_node.h"
#include "parser/parse_relation.h"
#include "storage/fd.h"
#include "tcop/tcopprot.h"
#include "tcop/utility.h"
#include "utils/acl.h"
#include "utils/builtins.h"
#include "utils/guc.h"
#include "utils/lsyscache.h"
#include "utils/memutils.h"
#include "utils/rel.h"
#include "utils/resowner.h"
#include "utils/rls.h"
#include "utils/snapmgr.h"

#include "copy.h"
#include "tessera_parquet.h"

static ProcessUtility_hook_type previous_utility = NULL;

/* The bytes written between two turns of the loop that writes them. */
#define WRITE_CHUNK ((size_t) 1024 * 1024)
/* The names tried for a temporary file. */
#define TEMP_TRIES 10

/* The number of the backend's next temporary file. */
static uint32 temp_counter = 0;

/*
 * How the backend's last copy was written: in parallel, or by the
 * backend alone and why, for the suite's test module.
 */
static bool last_parallel = false;
static const char *last_reason = NULL;
static int	last_workers = 0;
static uint64_t last_worker_groups = 0;
static uint64_t last_backend_groups = 0;
static uint64_t last_pieces = 0;

/*
 * The writer of a statement and its temporary file, in TopMemoryContext,
 * owned by a resource of the statement's resource owner. Its release, at
 * an abort or at the backend's exit, frees the writer and the name
 * `temp` holds, and removes the file once `created` says the module made
 * it.
 */
typedef struct CopyFile
{
	TessParquetWriter *writer;	/* of a copy by the backend alone */
	TessParquetMerger *merger;	/* of a copy in parallel */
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

/* The receiver of the rows of a statement. */
typedef struct CopyReceiver
{
	DestReceiver pub;
	CopyPortion *portion;
	uint64_t	processed;		/* the rows given to the writer */
	CopyFile   *file;
	const char *target;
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
#if TESS_MPP
	/* The family's own, but on_segment. */
	"fill_missing_fields", "newline", "sreh", "skip_foreign_partitions",
#endif
};

/* The codecs of the format that the wrapper does not read back. */
static const char *const other_codecs[] = {
	"gzip", "lzo", "brotli", "lz4", "lz4_raw", "zstd",
};

/* What a statement's options ask. */
typedef struct CopyOptions
{
	int32		compression;	/* TESS_PARQUET_COMPRESSION_* */
	bool		on_segment;		/* each segment of the family its file */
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
	CopyOptions result = {TESS_PARQUET_COMPRESSION_SNAPPY, false};
	bool		format_seen = false;
	bool		compression_seen = false;
	bool		on_segment_seen = false;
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
		else if (TESS_MPP && strcmp(def->defname, "on_segment") == 0)
		{
			if (on_segment_seen)
				errorConflictingDefElem(def, pstate);
			on_segment_seen = true;
			/* As the core takes it: by its presence, whatever its value. */
			result.on_segment = true;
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
	if (file->merger != NULL)
		tess_parquet_merger_free(file->merger);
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
void
copy_raise_writer(const TessParquetStatus *status, int32 column, const char *const *names,
				  TupleDesc desc, bool name_row, uint64_t first_row)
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
			 name_row && status->row >= 0 ?
			 errdetail("The value is in row %llu of the rows written.",
					   (unsigned long long) (first_row + (uint64_t) status->row + 1)) : 0));
	pg_unreachable();
}

/* Writes bytes to the temporary file, with a turn every mebibyte. */
static void
write_bytes(int fd, const char *path, const uint8 *bytes, size_t len)
{
	while (len > 0)
	{
		size_t		chunk = Min(len, WRITE_CHUNK);
		ssize_t		done;

		tess_loop_turn("parquet copy write");
		errno = 0;
		done = write(fd, bytes, chunk);
		if (done < 0 && errno == EINTR)
			continue;
		if (done <= 0)
		{
			/* A write that wrote nothing without an error is a full disk. */
			if (errno == 0)
				errno = ENOSPC;
			ereport(ERROR,
					(errcode_for_file_access(),
					 errmsg("could not write file \"%s\": %m", path)));
		}
		bytes += done;
		len -= (size_t) done;
	}
}

/* The portion to the writer, its bytes to the file, and a new portion. */
static void
write_portion(CopyReceiver *r)
{
	CopyPortion *p = r->portion;
	const uint8 *bytes;
	size_t		len;
	int32		column = -1;
	TessParquetStatus status;

	if (!tess_parquet_writer_append(r->file->writer, copy_portion_columns(p), p->rows,
									&bytes, &len, &column, &status))
		copy_raise_writer(&status, column, (const char *const *) p->names, NULL, true,
						  r->processed);
	write_bytes(r->fd, r->file->temp, bytes, len);
	r->processed += p->rows;
	copy_portion_reset(p);
}

static bool
copy_receive(TupleTableSlot *slot, DestReceiver *self)
{
	CopyReceiver *r = (CopyReceiver *) self;

	if (copy_portion_full(r->portion, slot))
		write_portion(r);
	copy_portion_add(r->portion, slot);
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

/* The receiver of the columns of desc, with the arrays of a portion. */
static CopyReceiver *
make_receiver(TupleDesc desc)
{
	CopyReceiver *r = palloc0_object(CopyReceiver);

	r->pub.receiveSlot = copy_receive;
	r->pub.rStartup = copy_startup;
	r->pub.rShutdown = copy_shutdown;
	r->pub.rDestroy = copy_destroy;
	r->pub.mydest = DestCopyOut;
	r->portion = copy_portion_make(desc);
	r->fd = -1;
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
	TessParquetField *fields = copy_fields(desc);
	CopyFile   *file;
	TessParquetWriter *writer = NULL;
	int32		column = -1;
	TessParquetStatus status;

	ResourceOwnerEnlarge(CurrentResourceOwner);
	file = MemoryContextAllocZero(TopMemoryContext, sizeof(CopyFile));
	if (!tess_parquet_writer_new(fields, desc->natts, compression,
								 GetDatabaseEncoding() == PG_UTF8, &writer, &column,
								 &status))
	{
		pfree(file);
		copy_raise_writer(&status, column, (const char *const *) r->portion->names, desc,
						  true, 0);
	}
	file->writer = writer;
	file->owner = CurrentResourceOwner;
	ResourceOwnerRemember(file->owner, PointerGetDatum(file), &copy_file_desc);
	copy_check_columns(desc, fields);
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
 * The receiver of rows of `desc` that writes them into a new file at the
 * absolute path `target`: the writer made, the target checked, the
 * temporary file created. copy_file_end publishes the file.
 */
DestReceiver *
copy_file_begin(TupleDesc desc, const char *target, int32 compression)
{
	CopyReceiver *r = make_receiver(desc);
	bool		exists;
	mode_t		mode = 0;

	r->file = make_writer(desc, r, compression);
	r->target = pstrdup(target);
	check_target(target, &exists, &mode);
	r->fd = make_temp(r->file, target, exists, mode);
	return (DestReceiver *) r;
}

/* The rows a receiver of copy_file_begin holds, given to its writer. */
void
copy_file_flush(DestReceiver *dest)
{
	CopyReceiver *r = (CopyReceiver *) dest;

	if (r->portion->rows > 0)
		write_portion(r);
}

/* The rows of a receiver of copy_file_begin written, the file published:
 * returns the rows. */
uint64_t
copy_file_end(DestReceiver *dest)
{
	CopyReceiver *r = (CopyReceiver *) dest;
	CopyFile   *file = r->file;
	const uint8 *bytes;
	size_t		len;
	TessParquetStatus status;
	uint64_t	processed;

	copy_file_flush(dest);
	if (!tess_parquet_writer_finish(file->writer, &bytes, &len, &status))
		copy_raise_writer(&status, -1, NULL, NULL, true, r->processed);
	write_bytes(r->fd, file->temp, bytes, len);
	publish(file, r->fd, r->target);
	processed = r->processed;
	ResourceOwnerForget(file->owner, PointerGetDatum(file), &copy_file_desc);
	drop_copy_file(file);
	MemoryContextDelete(r->portion->arena_context);
	MemoryContextDelete(r->portion->row_context);
	return processed;
}

/*
 * Runs the plan into a new file at the target and returns the rows
 * written: the plan started, the path checked, the writer made, the
 * target checked, the temporary file created, the rows written, the file
 * published.
 */
static uint64_t
run_into_file(PlannedStmt *plan, const char *source, const char *target,
			  const CopyOptions *options)
{
	QueryDesc  *desc;
	DestReceiver *r;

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

	r = copy_file_begin(desc->tupDesc, target, options->compression);
	desc->dest = r;
	tess_executor_run(desc, ForwardScanDirection, 0);
	/* The last rows written before the triggers of a change run. */
	copy_file_flush(r);
	ExecutorFinish(desc);
	ExecutorEnd(desc);
	FreeQueryDesc(desc);
	PopActiveSnapshot();
	return copy_file_end(r);
}


/* The receiver of the tails the Gather collects, in pieces. */
typedef struct TailReceiver
{
	DestReceiver pub;
	CopyFile   *file;
} TailReceiver;

/* A piece to the merger; a NULL, a turn of the backend's own share, passed. */
static bool
tail_receive(TupleTableSlot *slot, DestReceiver *self)
{
	TailReceiver *r = (TailReceiver *) self;
	bool		isnull;
	Datum		value = slot_getattr(slot, 1, &isnull);
	struct varlena *piece;
	TessParquetStatus status;

	if (isnull)
		return true;
	piece = pg_detoast_datum_packed((struct varlena *) DatumGetPointer(value));
	if (!tess_parquet_merger_take(r->file->merger, (const uint8 *) VARDATA_ANY(piece),
								  VARSIZE_ANY_EXHDR(piece), &status))
		copy_raise_writer(&status, -1, NULL, NULL, false, 0);
	if (piece != (struct varlena *) DatumGetPointer(value))
		pfree(piece);
	return true;
}

/*
 * The merger of the columns of desc, owned by a resource of the current
 * resource owner from the moment it exists; a column the writer refuses
 * is refused before any file is made, as the copy by the backend alone
 * refuses it.
 */
static CopyFile *
make_merger(TupleDesc desc)
{
	TessParquetField *fields = copy_fields(desc);
	char	  **names = palloc_array(char *, Max(desc->natts, 1));
	CopyFile   *file;
	TessParquetMerger *merger = NULL;
	int32		column = -1;
	TessParquetStatus status;

	for (int c = 0; c < desc->natts; c++)
		names[c] = NameStr(TupleDescAttr(desc, c)->attname);
	ResourceOwnerEnlarge(CurrentResourceOwner);
	file = MemoryContextAllocZero(TopMemoryContext, sizeof(CopyFile));
	if (!tess_parquet_merger_new(fields, desc->natts, GetDatabaseEncoding() == PG_UTF8,
								 &merger, &column, &status))
	{
		pfree(file);
		copy_raise_writer(&status, column, (const char *const *) names, desc, true, 0);
	}
	file->merger = merger;
	file->owner = CurrentResourceOwner;
	ResourceOwnerRemember(file->owner, PointerGetDatum(file), &copy_file_desc);
	copy_check_columns(desc, fields);
	return file;
}

/*
 * The largest id of a node of the plan, -1 for none. The plan's nodes,
 * not its states: a node the backend prunes at its start has no state
 * there, and a worker may still run it.
 */
static int
largest_id(Plan *plan)
{
	List	   *children = NIL;
	int			largest;
	int			left;
	int			right;

	if (plan == NULL)
		return -1;
	/* Each child walked once: Max takes its arguments twice. */
	left = largest_id(plan->lefttree);
	right = largest_id(plan->righttree);
	largest = Max(plan->plan_node_id, Max(left, right));
	switch (nodeTag(plan))
	{
		case T_Append:
			children = ((Append *) plan)->appendplans;
			break;
		case T_MergeAppend:
			children = ((MergeAppend *) plan)->mergeplans;
			break;
		case T_BitmapAnd:
			children = ((BitmapAnd *) plan)->bitmapplans;
			break;
		case T_BitmapOr:
			children = ((BitmapOr *) plan)->bitmapplans;
			break;
		case T_SubqueryScan:
			children = list_make1(((SubqueryScan *) plan)->subplan);
			break;
		case T_CustomScan:
			children = ((CustomScan *) plan)->custom_plans;
			break;
		default:
			break;
	}
	foreach_ptr(Plan, child, children)
	{
		int			child_largest = largest_id(child);

		largest = Max(largest, child_largest);
	}
	return largest;
}

/*
 * Runs a plan that qualifies into a new file at the target, written in
 * parallel, and returns its rows. The write node goes under the Gather,
 * with an id one past the largest of the plan's nodes and subplans,
 * since the core keys the nodes' shared memory by it; after ExecutorStart
 * the backend makes the temporary file, writes its first four bytes and
 * hands the file to its node; the Gather's first call then fills the
 * node's shared piece and starts the workers. The merger takes the tails as
 * they come and writes the footer once every participant is done.
 */
static uint64_t
run_in_parallel(PlannedStmt *plan, const char *source, const char *target,
				const CopyOptions *options)
{
	TupleDesc	columns = ExecCleanTypeFromTL(plan->planTree->targetlist);
	QueryDesc  *desc;
	TailReceiver *r;
	CopyFile   *file;
	PlanState  *node;
	TessParquetFooter footer;
	TessParquetStatus status;
	bool		exists;
	mode_t		mode = 0;
	int			fd;
	int			largest;
	struct stat st;

	parquet_write_rewrite((Gather *) plan->planTree, options->compression);
	largest = largest_id(plan->planTree);
	foreach_ptr(Plan, subplan, plan->subplans)
	{
		int			subplan_largest = largest_id(subplan);

		largest = Max(largest, subplan_largest);
	}
	outerPlan(plan->planTree)->plan_node_id = largest + 1;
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

	r = palloc0_object(TailReceiver);
	r->pub.receiveSlot = tail_receive;
	r->pub.rStartup = copy_startup;
	r->pub.rShutdown = copy_shutdown;
	r->pub.rDestroy = copy_destroy;
	r->pub.mydest = DestCopyOut;
	desc->dest = (DestReceiver *) r;
	file = make_merger(columns);
	r->file = file;
	check_target(target, &exists, &mode);
	fd = make_temp(file, target, exists, mode);
	write_bytes(fd, file->temp, (const uint8 *) "PAR1", 4);
	if (fstat(fd, &st) != 0)
		ereport(ERROR,
				(errcode_for_file_access(),
				 errmsg("could not stat file \"%s\": %m", file->temp)));
	node = outerPlanState(desc->planstate);
	parquet_write_attach(node, fd, file->temp, (uint64_t) st.st_dev, (uint64_t) st.st_ino);

	tess_executor_run(desc, ForwardScanDirection, 0);
	last_workers = ((GatherState *) desc->planstate)->nworkers_launched;
	last_backend_groups = parquet_write_groups(node);
	ExecutorFinish(desc);
	ExecutorEnd(desc);
	FreeQueryDesc(desc);
	PopActiveSnapshot();

	if (!tess_parquet_merger_finish(file->merger, &footer, &status))
		copy_raise_writer(&status, -1, NULL, NULL, false, 0);
	if (lseek(fd, (off_t) footer.at, SEEK_SET) < 0)
		ereport(ERROR,
				(errcode_for_file_access(),
				 errmsg("could not seek in file \"%s\": %m", file->temp)));
	write_bytes(fd, file->temp, footer.bytes, footer.len);
	publish(file, fd, target);
	last_worker_groups = footer.groups - last_backend_groups;
	last_pieces = footer.pieces;
	ResourceOwnerForget(file->owner, PointerGetDatum(file), &copy_file_desc);
	drop_copy_file(file);
	return footer.rows;
}

#if TESS_MPP
/*
 * Runs a copy's plan on every segment of the Greenplum family and returns
 * the rows the segments wrote: the write node on top of the plan, each
 * segment its whole file, its rows added to the executor's count, which
 * the coordinator sums as for the core's copy on every segment. The
 * node's id is one past the largest of the plan's.
 */
static uint64_t
run_on_segments(PlannedStmt *plan, const char *source, const char *target,
				const CopyOptions *options)
{
	QueryDesc  *desc;
	uint64_t	processed;
	int			largest = largest_id(plan->planTree);

	foreach_ptr(Plan, subplan, plan->subplans)
	{
		int			subplan_largest = largest_id(subplan);

		largest = Max(largest, subplan_largest);
	}
	parquet_write_on_segments(plan, target, options->compression);
	plan->planTree->plan_node_id = largest + 1;
	PushCopiedSnapshot(GetActiveSnapshot());
	UpdateActiveSnapshotCommandId();
	desc = CreateQueryDesc(plan, source, GetActiveSnapshot(), InvalidSnapshot,
						   None_Receiver, NULL, NULL, 0);
	ExecutorStart(desc, 0);
	tess_executor_run(desc, ForwardScanDirection, 0);
	ExecutorFinish(desc);
	ExecutorEnd(desc);
	processed = desc->es_processed;
	FreeQueryDesc(desc);
	PopActiveSnapshot();
	return processed;
}
#endif

/*
 * The kinds of relation BeginCopyTo refuses for a table read without row
 * security, by the core's version: a partitioned table is copied with its
 * partitions on PostgreSQL 19 and later and in the Greenplum family,
 * unless one is a foreign table, and refused on 18; the family refuses a
 * materialized view.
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
#if TESS_MPP
	if (relkind == RELKIND_MATVIEW)
		ereport(ERROR,
				(errcode(ERRCODE_WRONG_OBJECT_TYPE),
				 errmsg("cannot copy from materialized view \"%s\"", name),
				 errhint("Try the COPY (SELECT ...) TO variant.")));
#endif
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
#if PG_VERSION_NUM >= 190000 || TESS_MPP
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
 * and later and in the Greenplum family. The table stays locked; its OID
 * goes to relid.
 */
static RawStmt *
table_query(ParseState *pstate, const CopyStmt *stmt, const PlannedStmt *pstmt, Oid *relid)
{
	Relation	rel = table_openrv(stmt->relation, AccessShareLock);
	TupleDesc	desc = RelationGetDescr(rel);
#if TESS_PG_MAJOR >= 16
	ParseNamespaceItem *nsitem;
	RTEPermissionInfo *perminfo;
#else
	RangeTblEntry *perminfo;
#endif
	List	   *attnums;
	List	   *targets = NIL;
	SelectStmt *select = makeNode(SelectStmt);
	RangeVar   *from;
	RawStmt    *raw = makeNode(RawStmt);

	*relid = RelationGetRelid(rel);
#if TESS_PG_MAJOR >= 16
	nsitem = addRangeTableEntryForRelation(pstate, rel, AccessShareLock, NULL, false, false);
	perminfo = nsitem->p_perminfo;
#else
	/* The rights in the entry of the range table (PostgreSQL 12). */
	perminfo = addRangeTableEntryForRelation(pstate, rel, AccessShareLock, NULL, false, false);
#endif
	perminfo->requiredPerms = ACL_SELECT;
	attnums = CopyGetAttnums(desc, rel, stmt->attlist);
	foreach_int(attnum, attnums)
		perminfo->selectedCols = bms_add_member(perminfo->selectedCols,
												attnum - FirstLowInvalidHeapAttributeNumber);
#if TESS_PG_MAJOR >= 16
	ExecCheckPermissions(pstate->p_rtable, list_make1(perminfo), true);
#else
	ExecCheckRTPerms(pstate->p_rtable, true);
#endif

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
#if PG_VERSION_NUM >= 190000 || TESS_MPP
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

/* The query planned as the core plans the query of a COPY. */
static PlannedStmt *
plan_query(Query *query, const char *source)
{
#if PG_VERSION_NUM >= 190000
	return pg_plan_query(query, source, CURSOR_OPT_PARALLEL_OK, NULL, NULL);
#elif TESS_PG_MAJOR >= 13
	return pg_plan_query(query, source, CURSOR_OPT_PARALLEL_OK, NULL);
#else
	(void) source;
	return pg_plan_query(query, CURSOR_OPT_PARALLEL_OK, NULL);
#endif
}

/*
 * Why a plan is not written in parallel, or NULL where it is: its top is
 * the core's Gather of more than one worker, whose columns are its
 * input's, in their order, each a plain reference.
 */
static const char *
not_parallel(const PlannedStmt *plan)
{
	const Gather *gather = (const Gather *) plan->planTree;
	int			position = 0;

	if (!IsA(gather, Gather))
		return "no Gather";
	if (gather->single_copy)
		return "a Gather of one worker";
	if (list_length(gather->plan.targetlist) != list_length(gather->plan.lefttree->targetlist))
		return "a Gather that computes";
	foreach_node(TargetEntry, entry, gather->plan.targetlist)
	{
		const Var  *var = (const Var *) entry->expr;

		position++;
		if (entry->resjunk || !IsA(var, Var) || var->varno != OUTER_VAR ||
			var->varattno != position)
			return "a Gather that computes";
	}
	return NULL;
}

/*
 * The plan of a copy. A query with ORDER BY is planned with the
 * session's settings and written by the backend alone. Any other is
 * planned in a nested level of settings, which its end or an error
 * undoes: Tessera's TessGather off, where Tessera defines it, so that the
 * core's Gather stands at the top, and for a table the cost of a row
 * through a Gather at 0, since only a group's description passes there.
 * A plan that does not qualify is planned again with the session's
 * settings. The planner changes its query, so the first planning takes a
 * copy.
 */
static PlannedStmt *
plan_copy(Query *query, const char *source, bool table, bool *parallel)
{
	PlannedStmt *plan;
	const char *reason = "an ORDER BY";
	int			nest;

	if (!TESS_PARALLEL_QUERY)
	{
		plan = plan_query(query, source);
		reason = "a core without parallel query";
	}
	else if (query->sortClause != NIL)
		plan = plan_query(query, source);
	else
	{
		nest = NewGUCNestLevel();
		if (GetConfigOption("tessera.batch_gather", true, false) != NULL)
			(void) set_config_option("tessera.batch_gather", "off", PGC_USERSET,
									 PGC_S_SESSION, GUC_ACTION_SAVE, true, 0, false);
		if (table)
			(void) set_config_option("parallel_tuple_cost", "0", PGC_USERSET, PGC_S_SESSION,
									 GUC_ACTION_SAVE, true, 0, false);
		plan = plan_query(copyObject(query), source);
		AtEOXact_GUC(true, nest);
		reason = not_parallel(plan);
		if (reason != NULL)
			plan = plan_query(query, source);
	}
	/* Kept and reported after the planning, which may run another copy. */
	*parallel = reason == NULL;
	last_parallel = *parallel;
	last_reason = reason;
	last_workers = 0;
	last_worker_groups = 0;
	last_backend_groups = 0;
	last_pieces = 0;
	return plan;
}

/*
 * How the backend's last copy to Parquet was written: in parallel, or
 * by the backend alone and why; in parallel, the workers started, the
 * groups the workers and the backend wrote, and the pieces of their
 * descriptions. The suite's test module reads it.
 */
PGDLLEXPORT void tessera_parquet_last_copy(bool *parallel, const char **reason, int *workers,
										   uint64_t *worker_groups, uint64_t *backend_groups,
										   uint64_t *pieces);

void
tessera_parquet_last_copy(bool *parallel, const char **reason, int *workers,
						  uint64_t *worker_groups, uint64_t *backend_groups, uint64_t *pieces)
{
	*parallel = last_parallel;
	*reason = last_reason;
	*workers = last_workers;
	*worker_groups = last_worker_groups;
	*backend_groups = last_backend_groups;
	*pieces = last_pieces;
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
	uint64_t	processed;
	bool		parallel;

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
#if TESS_MPP
	/* The family's errors of a row skipped, of COPY FROM alone. */
	if (stmt->sreh != NIL)
		ereport(ERROR,
				(errcode(ERRCODE_FEATURE_NOT_SUPPORTED),
				 errmsg("COPY single row error handling only available using COPY FROM")));
#endif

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
#if TESS_MPP
	/* Each segment's path, absolute there, checked before any row is read. */
	if (options.on_segment)
	{
		if (!is_absolute_path(stmt->filename) && !parquet_in_data_dir(stmt->filename))
			ereport(ERROR,
					(errcode(ERRCODE_INVALID_NAME),
					 errmsg("relative path not allowed for COPY to file")));
		parquet_check_segment_path(stmt->filename);
	}
#endif

	if (raw == NULL)
	{
		/* The query, copied: its analysis changes it. */
		raw = makeNode(RawStmt);
		raw->stmt = copyObject(stmt->query);
		raw->stmt_location = pstmt->stmt_location;
		raw->stmt_len = pstmt->stmt_len;
	}
	query = analyze_query(pstate, raw);
#if TESS_MPP
	/*
	 * Planned as the core plans the query of its copy on every segment: its
	 * top slice runs on every segment, with no Motion to the coordinator.
	 * The core's planner places so a query that only reads: the rows of a
	 * change go to the coordinator, and those of a change in a WITH query
	 * are counted in a slice of their own.
	 */
	if (options.on_segment)
	{
		if (query->commandType != CMD_SELECT || query->hasModifyingCTE)
			ereport(ERROR,
					(errcode(ERRCODE_FEATURE_NOT_SUPPORTED),
					 errmsg("COPY with on_segment and FORMAT parquet is not supported for a query that changes rows"),
					 errhint("Copy the rows it returns to one file, without on_segment.")));
		query->parentStmtType = PARENTSTMTTYPE_COPY;
		plan = plan_query(query, pstate->p_sourcetext);
		parallel = false;
	}
	else
#endif
		plan = plan_copy(query, pstate->p_sourcetext, stmt->relation != NULL, &parallel);

	/*
	 * The plan reads the table locked, as the core checks it of a table
	 * under row security: the query names the table again, by its schema.
	 */
	if (OidIsValid(relid) && !list_member_oid(plan->relationOids, relid))
		ereport(ERROR,
				(errcode(ERRCODE_OBJECT_NOT_IN_PREREQUISITE_STATE),
				 errmsg("relation referenced by COPY statement has changed")));
#if TESS_MPP
	if (options.on_segment)
		processed = run_on_segments(plan, pstate->p_sourcetext, stmt->filename, &options);
	else
#endif
	if (parallel)
		processed = run_in_parallel(plan, pstate->p_sourcetext, stmt->filename, &options);
	else
		processed = run_into_file(plan, pstate->p_sourcetext, stmt->filename, &options);
	if (qc != NULL)
		SetQueryCompletion(qc, CMDTAG_COPY, processed);
}

/*
 * The hook of utility statements. Before PostgreSQL 14 the core passes no
 * read_only_tree, and a statement is copied always.
 */
static void
parquet_utility(PlannedStmt *pstmt, const char *query_string,
#if TESS_PG_MAJOR >= 14
				bool read_only_tree,
#endif
				ProcessUtilityContext context,
				ParamListInfo params, QueryEnvironment *query_env,
				DestReceiver *dest, QueryCompletion *qc)
{
#if TESS_PG_MAJOR < 14
	bool		read_only_tree = true;
#endif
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
#if TESS_PG_MAJOR < 14
	if (previous_utility != NULL)
		previous_utility(pstmt, query_string, context, params, query_env, dest, qc);
	else
		standard_ProcessUtility(pstmt, query_string, context, params, query_env, dest, qc);
#else
	if (previous_utility != NULL)
		previous_utility(pstmt, query_string, read_only_tree, context, params,
						 query_env, dest, qc);
	else
		standard_ProcessUtility(pstmt, query_string, read_only_tree, context,
								params, query_env, dest, qc);
#endif
}

void
parquet_copy_init(void)
{
	previous_utility = ProcessUtility_hook;
	ProcessUtility_hook = parquet_utility;
}

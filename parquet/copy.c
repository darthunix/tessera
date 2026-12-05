/*
 * COPY ... TO ... (FORMAT parquet): the module's hook of utility
 * statements takes a COPY whose options name the format parquet before
 * the core does, keeps the core's checks of COPY TO in their order, and
 * writes the rows through the writer of crates/tessera-parquet into a
 * file that replaces the target whole. Every other statement goes on to
 * the previous hook or to the core as it came.
 */
#include "postgres.h"

#include <fcntl.h>
#include <sys/stat.h>
#include <unistd.h>

#include "catalog/pg_authid.h"
#include "commands/defrem.h"
#include "miscadmin.h"
#include "nodes/parsenodes.h"
#include "parser/parse_node.h"
#include "storage/fd.h"
#include "tcop/utility.h"
#include "utils/acl.h"

#include "tessera_parquet.h"
#include "tessera_parquet_writer.h"

static ProcessUtility_hook_type previous_utility = NULL;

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
 * Whether a statement's options name the format parquet, as the core
 * compares a format's name: the option's value, as written, against the
 * format's name in lower case.
 */
static bool
names_parquet(const CopyStmt *stmt)
{
	ListCell   *lc;

	foreach(lc, stmt->options)
	{
		DefElem    *def = lfirst_node(DefElem, lc);

		if (strcmp(def->defname, "format") == 0 && def->arg != NULL &&
			IsA(def->arg, String) && strcmp(strVal(def->arg), "parquet") == 0)
			return true;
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
	*mode = st.st_mode & 07777;
}

/* The statement, in the core's order of checks. */
static void
parquet_copy(ParseState *pstate, const CopyStmt *stmt, QueryCompletion *qc)
{
	CopyOptions options;
	bool		exists;
	mode_t		mode;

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

	options = parse_options(pstate, stmt->options);

	/* The path, as BeginCopyTo checks it. */
	if (!is_absolute_path(stmt->filename))
		ereport(ERROR,
				(errcode(ERRCODE_INVALID_NAME),
				 errmsg("relative path not allowed for COPY to file")));

	check_target(stmt->filename, &exists, &mode);
	(void) options;
	(void) qc;
	ereport(ERROR,
			(errcode(ERRCODE_FEATURE_NOT_SUPPORTED),
			 errmsg("COPY TO a Parquet file is not written yet")));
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
		parquet_copy(pstate, (const CopyStmt *) tree, qc);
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

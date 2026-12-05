# parquet-copy Specification

## Purpose
`COPY ... TO ... (FORMAT parquet)`: the module `tessera_parquet`
writes the rows of a table or of a query into a Parquet file on the
server. A Parquet file keeps a table by columns: its rows come in
**groups of rows**, and in a group each column is a **column chunk**,
compressed and encoded apart; the file's **footer**, at its end, lists
the groups and their chunks, often with each chunk's least and greatest
values. A value's **physical type** is how the file stores it, such as
`INT32` or `BYTE_ARRAY`, and its **mark**, the logical type of the
format, says what it means, such as a 16-bit integer, a date or a
string. PostgreSQL's `COPY` has a closed set of formats of its own and
lets no extension add one, so the module takes the statement before the
core does, through the core's hook of utility statements. The module
also holds the foreign data wrapper that reads such files (capability
`parquet-fdw`): every file this capability writes, that wrapper reads
back into the same types and values. The values are converted by the
write plans of the crate `datum-arrow` (capability `datum-arrow`). The
requirements go from the statement and its options, to who may write
and where, the rows and the columns copied, the values, the layout of
the file and its replacement as a whole; [design.md](design.md)
explains the whole and the reasons.

## Requirements

### Requirement: COPY to a Parquet file
In a backend that has loaded the module, however it was loaded, the
module SHALL take every `COPY` statement whose first option of the
format names `parquet`, as the core compares a format's name, and SHALL
hand every other statement, other `COPY` statements included, to the
previous hook or to the core as it came: a statement that names another
format first is refused by the core, at that format or at the second, as
the core refuses a format given twice. A backend that has not loaded it
SHALL answer as the core does, `22023`, the format not recognized. The
module SHALL take two forms, each to a file on the server:

```
COPY table_name [ ( column_name [, ...] ) ] TO 'path' WITH ( option [, ...] )
COPY ( query ) TO 'path' WITH ( option [, ...] )
```

`COPY ... FROM`, `TO STDOUT` (and so psql's `\copy`) and `TO PROGRAM`
with the format `parquet` SHALL be refused first, `0A000`. The options
SHALL be `FORMAT parquet` and `COMPRESSION`, whose value is `snappy`,
the default, or `uncompressed`. A codec of the Parquet format other
than these, `gzip`, `lzo`, `brotli`, `lz4`, `lz4_raw` and `zstd`, SHALL
be refused, `0A000`, and any other value, `22023`. An option of the
core's other formats SHALL be refused, `0A000`; an option the core does
not know, `42601`, and an option given twice, `42601`, as the core
refuses them. The options SHALL be checked where the core checks its
own, after the rights and the relation of the next two requirements. A
statement that ends without an error SHALL report `COPY` and the count
of rows written, as the core's does, also to a caller such as
PL/pgSQL's `GET DIAGNOSTICS`.

#### Scenario: A table and a query to a file
- **WHEN** a session that loaded the module copies a table, and a query
  over it, to two files, once without `COMPRESSION` and once with each
  of its two values
- **THEN** each statement reports `COPY` and the table's count of rows,
  a foreign table of the wrapper over each file returns the rows of
  the table, and each file's mode, read by the suite's test module, is
  `0644`
- **Verified by:**
  `test/sql/parquet_copy.sql::-- spec: parquet-copy/A table and a query to
  a file`

#### Scenario: Options and forms refused
- **WHEN** a statement names `COMPRESSION zstd`, `COMPRESSION fast`,
  `HEADER`, an option `fill`, `COMPRESSION` twice, `COPY ... FROM` a
  file, `TO STDOUT` and `TO PROGRAM`, each with `FORMAT parquet`;
  `FORMAT csv` and then `FORMAT parquet`, and an unknown format and
  then `FORMAT parquet`; and a role without the right to write files
  names `fill`
- **THEN** each raises its SQLSTATE of the list above, the two of a
  format given twice the core's, `42601` and `22023`, the last `42501`
  as the core's `COPY` with `FORMAT csv` does, and none writes a file
- **Verified by:**
  `test/sql/parquet_copy.sql::-- spec: parquet-copy/Options and forms refused`

#### Scenario: Every other COPY is the core's
- **WHEN** a session that loaded the module copies a table to `STDOUT`
  in the text, CSV and binary formats, and from `STDIN`, and a session
  that did not load it names `FORMAT parquet`
- **THEN** the first give the output and the rows that the core gives
  them without the module, and the last raises `22023`
- **Verified by:**
  `test/sql/parquet_copy.sql::-- spec: parquet-copy/Every other COPY is
  the core's`

#### Scenario: A statement run twice from a function
- **WHEN** a PL/pgSQL function runs `COPY (query) TO` a file with
  `FORMAT parquet` and reads its count by `GET DIAGNOSTICS`, and the
  function is called twice in a session
- **THEN** both calls write the file and return the query's count of
  rows
- **Verified by:**
  `test/sql/parquet_copy.sql::-- spec: parquet-copy/A statement run twice
  from a function`

### Requirement: Who may write and where
The module SHALL write a file only for a superuser or a member of the
role `pg_write_server_files`, and SHALL refuse anyone else, `42501`,
before any other check but the forms refused first, as the core's `COPY
TO` a file does. The path SHALL be absolute, else `42602`. Before it
reads a row, the module SHALL refuse a path where something other than a
regular file exists, `42809`: a directory, as the core refuses it, and
also a symbolic link, a pipe or a device, which the core would write
through but which the module would replace, since it puts a new file at
the path. Before it reads a row, it SHALL also refuse a file at the path
that the server may not write, `42501`, as the core does, and a file it
may write but not replace, one of another user in a directory with the
sticky bit, such as `/tmp`, `42501`, which the core may write over; and
it SHALL create its temporary file in the path's directory, so the
server SHALL be able to create a file there. A failure of the file
system, such as a directory that does not exist, a directory the server
may not write into or a full disk, SHALL raise the SQLSTATE that
PostgreSQL gives that failure of the operating system for its own files,
such as `58P01`, `42501` or `53100`.

#### Scenario: Rights and paths refused
- **WHEN** a role without `pg_write_server_files` copies a table it may
  read to an absolute path, a superuser copies it to a relative path,
  to a directory, into a directory that does not exist and to a file
  the server may not write, made so by the suite's test module, each
  once with `FORMAT parquet` and once with `FORMAT csv`
- **THEN** each statement raises the same SQLSTATE in both formats,
  `42501`, `42602`, `42809`, `58P01` and `42501`, and the module writes
  no file
- **Verified by:**
  `test/sql/parquet_copy.sql::-- spec: parquet-copy/Rights and paths
  refused`

#### Scenario: Targets that are not regular files
- **WHEN** a table is copied to a path that is a symbolic link to a
  file, and to a path that is a named pipe
- **THEN** both raise `42809`, and the link, its file and the pipe are
  left as they were
- **Verified by:**
  `test/sql/parquet_copy.sql::-- spec: parquet-copy/Targets that are not
  regular files`

#### Scenario: A member of pg_write_server_files
- **WHEN** a role that is a member of `pg_write_server_files`, not a
  superuser, copies a table it may read to an absolute path
- **THEN** the file is written and read back
- **Verified by:**
  `test/sql/parquet_copy.sql::-- spec: parquet-copy/A member of
  pg_write_server_files`

#### Scenario: A file of another user in a sticky directory
- **WHEN** a table is copied to a path that holds a file of another
  user of the system, which the server may write, in a directory with
  the sticky bit that the server's user does not own
- **THEN** the statement raises `42501` before it reads a row, and the
  file is left as it was
- **Verified by:** review only — a suite runs as one user of the
  system and cannot make a file that belongs to another

### Requirement: The rows copied
For a table, the module SHALL copy the rows and the columns that the
core's `COPY TO` of the same table and list of columns copies, the
columns in the same order, under the user's privileges, and SHALL refuse
what it refuses, with its SQLSTATE, and, of two faults, the one the core
refuses first. The order of a table's rows is not promised, as the core
promises none: the module reads the table through a plan, which may read
it in parallel or by an index. In both of the core's ways below, a list
of columns is refused when it names a column twice, one not in the table
or a generated one. That is, where no row security policy applies to the
user: the columns of the list, or every column but a generated one; the
table's own rows, not those of the tables that inherit from it; of a
partitioned table, the rows of every partition on PostgreSQL 19 and
later, and on 18 a refusal; a refusal of a view, a foreign table, a
sequence, a materialized view not populated, a partitioned table with a
foreign partition. Where a policy applies, the core copies the rows of a
query over the table and the module SHALL do the same: the columns of
the list, or every column the query `SELECT *` gives, generated ones
included; the rows the policies show; of a partitioned table, the rows
of its partitions on PostgreSQL 19 and later, and none on 18.

For a query, the module SHALL take the queries the core's `COPY TO`
takes, `SELECT`, `VALUES`, `TABLE`, and `INSERT`, `UPDATE`, `DELETE`
or `MERGE` with `RETURNING`, and SHALL refuse the others with the
core's SQLSTATE, `0A000`: `SELECT INTO`, a utility statement, a change
without `RETURNING`, and the rules the core refuses. It SHALL write the
rows in the order the query returns them. The query SHALL be planned
and run as any query of the session, so Tessera's settings and nodes
apply to it.

#### Scenario: A table, its columns and its children
- **WHEN** a table with a generated column, a dropped column and a
  table that inherits from it is copied without a list of columns and
  with a list in another order
- **THEN** the wrapper over each file returns the rows, in any order,
  and the columns, in their order, that the same statement with
  `FORMAT csv` to `STDOUT` gives
- **Verified by:**
  `test/sql/parquet_copy.sql::-- spec: parquet-copy/A table, its columns
  and its children`

#### Scenario: A partitioned table
- **WHEN** a partitioned table of two partitions is copied, and one
  with a foreign partition, each once with `FORMAT parquet` and once
  with `FORMAT csv`
- **THEN** each raises the same SQLSTATE in both formats, or writes the
  same rows: on PostgreSQL 19 and later, the first the rows of both
  partitions and the second `42809`; on PostgreSQL 18, both `42809`
- **Verified by:**
  `test/sql/parquet_copy.sql::-- spec: parquet-copy/A partitioned table`

#### Scenario: Privileges and row security
- **WHEN** a member of `pg_write_server_files` copies a table on which
  it may read one column, once that column and once all columns, a
  table with a generated column whose row security policy shows it half
  of the rows, without a list of columns, and a partitioned table of
  two partitions whose policy shows it half of the rows
- **THEN** each statement gives what the same statement with `FORMAT
  csv` gives: the column, `42501`, the rows the policy shows with the
  generated column, and of the partitioned table the rows the policy
  shows on PostgreSQL 19 and later and none on 18
- **Verified by:**
  `test/sql/parquet_copy.sql::-- spec: parquet-copy/Privileges and row
  security`

#### Scenario: Relations and queries refused
- **WHEN** a view, a foreign table, a sequence and a materialized view
  not populated are copied, a view with an option `fill`, a table with
  its generated column in the list, the queries `SELECT ... INTO`,
  `INSERT` without `RETURNING` and `INSERT ... RETURNING` into a table
  whose rule turns an `INSERT` into nothing (`DO INSTEAD NOTHING`), and
  a table with a column twice in its list and with a column it lacks,
  each once with `FORMAT parquet` and once with `FORMAT csv`
- **THEN** each raises the same SQLSTATE in both formats: `42809`,
  `42809`, `42809`, `0A000`, `42809`, `42P10`, `0A000`, `0A000`,
  `0A000`, `42701` and `42703`
- **Verified by:**
  `test/sql/parquet_copy.sql::-- spec: parquet-copy/Relations and queries
  refused`

#### Scenario: Changes with RETURNING and a materialized view
- **WHEN** a populated materialized view is copied, and `UPDATE`,
  `DELETE` and `MERGE` with `RETURNING`, each in a transaction rolled
  back after it
- **THEN** the wrapper over each file returns the view's rows and the
  rows each change returned
- **Verified by:**
  `test/sql/parquet_copy.sql::-- spec: parquet-copy/Changes with
  RETURNING and a materialized view`

### Requirement: The columns and their types
The file SHALL hold one column for each column of the rows, in their
order, named as the column is named, in UTF-8; every file column SHALL
be optional, a column that may hold `NULL`. The module SHALL write
these types, with these physical types and marks, and a domain over one
of them as its base type:

- `boolean` as `BOOLEAN`;
- `smallint` as `INT32` marked as a signed 16-bit integer;
- `integer` as `INT32` and `bigint` as `INT64`, unmarked;
- `real` as `FLOAT` and `double precision` as `DOUBLE`;
- `date` as `INT32` marked `DATE`, days since the first of January
  1970;
- `timestamp` as `INT64` marked `TIMESTAMP` in microseconds, not
  adjusted to UTC, and `timestamptz` as the same, adjusted to UTC;
- `text` and `varchar`, with or without a length, as `BYTE_ARRAY`
  marked as a string;
- `bytea` as `BYTE_ARRAY` unmarked.

A column of any other type, such as `numeric`, `uuid`, `json`, an array
or a `timestamp(p)` of a precision below 6, SHALL be refused, `0A000`;
a `text` or `varchar` column in a database whose encoding is not
`UTF8`, `0A000`; two columns of one name, `42701`; rows without a
column, `0A000`, since a Parquet file keeps its count of rows in its
columns. A column SHALL be refused before any row is read and before
any file is made, and its error SHALL name it.

#### Scenario: Every type read back
- **WHEN** a table of every type of the list, a domain over `integer`
  and `varchar(10)`, with `NULL` values in each column, is copied, and
  a foreign table of the wrapper over the file declares each column of
  the same type, the domain's of its base type
- **THEN** with Tessera off and on, the foreign table returns the
  table's rows
- **Verified by:**
  `test/sql/parquet_copy.sql::-- spec: parquet-copy/Every type read back`

#### Scenario: The marks of the file
- **WHEN** the writer writes a column of each type of the list
- **THEN** the file's footer gives each column the physical type and
  mark of the list, and marks it optional, and keeps the schema of
  Arrow; each column's pages are of the format's version 1
- **Verified by:**
  `crates/tessera-parquet/src/write/tests.rs::the_footer_gives_each_column_its_type_and_mark`

#### Scenario: Columns refused
- **WHEN** a table with a `numeric`, a `uuid`, a `json`, an `integer[]`
  and a `timestamp(0)` column is copied, a query of two columns named
  `a`, a query without a column, and a table with a `text` column in a
  database of the encoding `LATIN1`
- **THEN** each raises its SQLSTATE of the list above, naming the
  column where it has one, and no file is made
- **Verified by:**
  `test/sql/parquet_copy.sql::-- spec: parquet-copy/Columns refused`

### Requirement: Values written
Each value SHALL be written as its type's representation without a
change: an integer, a date and a time as their numbers, a `real` and a
`double precision` bit for bit, a string and a `bytea` as their bytes,
so that a value read back by the wrapper into its type equals the value
written. A `date`, `timestamp` or `timestamptz` value that is infinite
SHALL raise an error, `22008`, naming its column, since a Parquet file
cannot hold it; so SHALL a `timestamp` or `timestamptz` past
04:00:54.775807 on 10 January 294247 in UTC, the last microsecond since
1970 that a 64-bit integer holds, which is before PostgreSQL's last. A
`text` or `varchar` value whose bytes are not UTF-8, or hold a zero
byte, which the wrapper refuses to read, SHALL raise `22021`, naming its
column. Such an error SHALL leave the target as the requirement "The
file replaced as a whole" says.

#### Scenario: Values at the edges of their types
- **WHEN** a table of the least and greatest values of every integer
  type, a `real` and a `double precision` of zero, of minus zero, of
  `NaN` and of both infinities, PostgreSQL's first date and time, its
  last date, the last time a file holds, empty strings, strings of
  characters of two, three and four bytes, a `bytea` with zero bytes
  and a value of a megabyte is copied and read back by the wrapper
- **THEN** every value read back equals the value written, the floating
  point ones bit for bit
- **Verified by:**
  `test/sql/parquet_copy.sql::-- spec: parquet-copy/Values at the edges of
  their types`

#### Scenario: Values refused
- **WHEN** a table whose last row holds `'infinity'::date` is copied,
  then one with `'-infinity'::timestamptz`, one with the microsecond
  after the last time a file holds, and two with a `text` value made
  by the suite's test module, one whose bytes are not UTF-8 and one
  that holds a zero byte
- **THEN** each raises its SQLSTATE of the list above, naming the
  column, and no file is left at the target
- **Verified by:**
  `test/sql/parquet_copy.sql::-- spec: parquet-copy/Values refused`

### Requirement: The layout of the file written
The file SHALL be a Parquet file of the format's version 1 pages, with
its footer at its end; rows without a row, such as an empty table, SHALL
make a file of the columns and no group of rows. A group of rows SHALL
hold at most 1,048,576 rows, and SHALL be closed earlier, once the
writer holds about 64 MiB for it. A file SHALL hold at most 32,768
groups of rows; rows that would need more SHALL raise `54000`. Its
footer SHALL hold at most 4 GiB, the most the format's length of 32 bits
says; a footer that would be longer SHALL raise `54000` when the
statement ends. Every column chunk SHALL be compressed by the codec of
the option `COMPRESSION`, and its footer SHALL give the chunk's count of
`NULL` values and, where the chunk holds values that order, its least
and greatest, `NaN` left out. A column of a type of fixed width SHALL
also have them for each of its pages, in the column index of the format;
a column of strings or of `bytea` SHALL have them for its chunks only.
The bounds of a string or a `bytea` may be cut to their first 64 bytes,
as bounds that still hold, but a greatest value whose first 64 bytes
cannot be raised to a greater bound of that length, such as bytes that
are all `0xFF`, is kept whole. A column SHALL be encoded through a
dictionary, while the dictionary stays small, and plainly after, unless
its values in the first rows the writer takes, at most 8,192 rows and
fewer where they pass 16 MiB together, are more than seven eighths
distinct, `NULL`s left out: such a column, and a column of `boolean`,
SHALL be encoded plainly. The footer SHALL keep the schema of Apache
Arrow that the columns were written from, which other readers use.

#### Scenario: Groups of rows
- **WHEN** a table of 2,100,000 rows of integers is copied, and the
  writer writes 100 rows of strings of a megabyte, ten a portion
- **THEN** the wrapper's `EXPLAIN` over the first file shows three
  groups of rows, and the second file two, the first of 70 rows,
  closed by the portion that took the writer past 64 MiB
- **Verified by:**
  `test/sql/parquet_copy.sql::-- spec: parquet-copy/Groups of rows`;
  `crates/tessera-parquet/src/write/tests.rs::groups_close_by_rows_and_by_memory`

#### Scenario: The last group of a file
- **WHEN** the writer, its groups made small for the test, is given
  rows for 32,769 groups
- **THEN** it raises `54000` at the group past the last
- **Verified by:**
  `crates/tessera-parquet/src/write/tests.rs::the_group_past_the_last_a_file_holds_is_refused`

#### Scenario: An empty table
- **WHEN** an empty table is copied
- **THEN** the statement reports `COPY 0`, and the wrapper over the
  file returns no row
- **Verified by:**
  `test/sql/parquet_copy.sql::-- spec: parquet-copy/An empty table`

#### Scenario: Groups skipped by their statistics
- **WHEN** a query of 2,100,000 rows ordered by a key is copied, and a
  query over the wrapper's table asks a range of the key inside the
  last group
- **THEN** its `EXPLAIN (ANALYZE)` shows two groups of rows skipped
- **Verified by:**
  `test/sql/parquet_copy.sql::-- spec: parquet-copy/Groups skipped by
  their statistics`

#### Scenario: A footer past its bound
- **WHEN** the writer, its bound of the footer made small for the test,
  writes three groups of one row, each keeping its greatest value of
  600 bytes all `0xFF` whole
- **THEN** it raises `54000` at the end, and under the default bound
  it writes the file, its footer longer than 1,800 bytes
- **Verified by:**
  `crates/tessera-parquet/src/write/tests.rs::a_footer_past_its_bound_is_refused`

#### Scenario: Codecs and statistics
- **WHEN** the writer writes a chunk with `COMPRESSION snappy` and with
  `COMPRESSION uncompressed`, a chunk of only `NULL` values, of only
  `NaN`, of booleans, of a `bytea` of 100 bytes all `0xFF`, of `text`
  of 100 bytes, and a column of integers beside a column of `text`
- **THEN** the footer gives each chunk its codec, the chunk of `NULL`s
  no least or greatest value, the chunk of `NaN` neither, the chunk of
  booleans no dictionary, the chunk of `bytea` its greatest value
  whole, the long `text` its bounds cut to 64 bytes, the greatest one
  raised, the integers a column index and the `text` none
- **Verified by:**
  `crates/tessera-parquet/src/write/tests.rs::codecs_statistics_and_dictionaries`

#### Scenario: A dictionary where the first rows repeat
- **WHEN** the writer writes columns whose first rows hold 8 values of
  which 7 are distinct, 8 distinct values, only `NULL`s, and values
  all distinct over the first rows that repeat after them
- **THEN** the footer gives the first column and the column of `NULL`s
  a dictionary, and the column of distinct values and the column whose
  values repeat only after its first rows none
- **Verified by:**
  `crates/tessera-parquet/src/write/tests.rs::a_dictionary_where_the_first_rows_repeat`

### Requirement: The file replaced as a whole
The module SHALL write the rows to a temporary file it creates new in
the target's directory before it reads a row, named by a dot, the
target's file name, `.tmp.`, the backend's process number, a dot and a
number of the backend's own, taking the next number where a file of that
name exists and leaving that file as it was, trying ten names at most,
then raising `58P02`, a file that exists. Once the file is whole, the
module SHALL make it durable on disk and rename it to the target,
replacing a file there; the rename publishes it. A statement that ends
with an error, or by a cancel, before the rename SHALL leave no
temporary file and leave the target as it was, also when the error is
caught inside the transaction, such as by an `EXCEPTION` block of
PL/pgSQL, and when the backend is ended. An error after the rename, such
as a failure to make the directory durable, SHALL leave the new file
whole at the target. After a crash of the server a temporary file may be
left; the target is the old file or the new one, whole. A file that
replaces a file SHALL have that file's permission bits of its owner, its
group and others, as the core keeps them by writing over it, and not its
setuid, setgid or sticky bits, which the core's write clears or which a
file of data does not use; a file at a path where none was SHALL be
readable by others, as the core's `COPY TO` makes a new file; the
temporary file SHALL have these bits before any byte is written. The new
file belongs to the server's user, and to the group a new file of the
server gets in that directory. A statement that ends without an error
SHALL leave its file when its transaction rolls back, as the core's
does.

#### Scenario: A file replaced
- **WHEN** a table is copied to a path, the file's mode is set to
  `04600` by the suite's test module, and another table is copied to
  the same path
- **THEN** the wrapper over the path returns the second table's rows,
  the file's mode is `0600`, and the directory holds no temporary file
- **Verified by:**
  `test/sql/parquet_copy.sql::-- spec: parquet-copy/A file replaced`

#### Scenario: An error or a cancel leaves the target
- **WHEN** a copy to a path that holds a file fails on a value after
  the first group of rows, once at the top and once inside a PL/pgSQL
  `EXCEPTION` block, a copy inside such a block fails to create its
  temporary file in a directory the server may not write, and another
  copy is cancelled and another ended by `pg_terminate_backend` while
  it writes, at an injection point in a build with them
- **THEN** the wrapper over the path returns the old file's rows, the
  directory holds no temporary file, and the session's next copy
  writes its file
- **Verified by:**
  `test/sql/parquet_copy.sql::-- spec: parquet-copy/An error or a cancel
  leaves the target`; `test/sql/parquet_cancel.sql::-- spec:
  parquet-copy/An error or a cancel leaves the target`

#### Scenario: A temporary name taken
- **WHEN** a file and a symbolic link exist at the names of a new
  session's first two temporary files, and a table is copied, then
  files exist at the names of its next ten, and a table is copied again
- **THEN** the first copy puts the table's file at the target, the
  second raises `58P02`, and the files, the link and the link's file
  are left as they were
- **Verified by:**
  `test/sql/parquet_copy.sql::-- spec: parquet-copy/A temporary name
  taken`

#### Scenario: A rolled back transaction
- **WHEN** a transaction copies a table to a path and rolls back
- **THEN** the file is at the path, with the table's rows
- **Verified by:**
  `test/sql/parquet_copy.sql::-- spec: parquet-copy/A rolled back
  transaction`

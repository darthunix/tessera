CREATE EXTENSION tessera;
-- The nodes' module defines tessera.regexp_compile_rows.
LOAD 'tessera_nodes';
LOAD 'tessera_kernels';

\getenv libdir PG_LIBDIR
\getenv dlsuffix PG_DLSUFFIX
\set module_test :libdir '/tessera_kernels_module_test' :dlsuffix
LOAD :'module_test';

CREATE FUNCTION tessera_test_kernels_module_registry()
RETURNS boolean
AS :'module_test', 'tessera_test_kernels_module_registry'
LANGUAGE C STRICT;

CREATE FUNCTION tessera_test_kernels_module_arithmetic()
RETURNS boolean
AS :'module_test', 'tessera_test_kernels_module_arithmetic'
LANGUAGE C STRICT;

CREATE FUNCTION tessera_test_kernels_module_predicate()
RETURNS boolean
AS :'module_test', 'tessera_test_kernels_module_predicate'
LANGUAGE C STRICT;

CREATE FUNCTION tessera_test_kernels_module_errors()
RETURNS boolean
AS :'module_test', 'tessera_test_kernels_module_errors'
LANGUAGE C STRICT;

CREATE FUNCTION tessera_test_kernels_module_aggregates()
RETURNS boolean
AS :'module_test', 'tessera_test_kernels_module_aggregates'
LANGUAGE C STRICT;

CREATE FUNCTION tessera_test_kernels_module_int8()
RETURNS boolean
AS :'module_test', 'tessera_test_kernels_module_int8'
LANGUAGE C STRICT;

CREATE FUNCTION tessera_test_kernels_module_table()
RETURNS boolean
AS :'module_test', 'tessera_test_kernels_module_table'
LANGUAGE C STRICT;

CREATE FUNCTION tessera_test_kernels_module_regexp()
RETURNS boolean
AS :'module_test', 'tessera_test_kernels_module_regexp'
LANGUAGE C STRICT;

CREATE FUNCTION tessera_test_kernels_module_regexp_filter()
RETURNS boolean
AS :'module_test', 'tessera_test_kernels_module_regexp_filter'
LANGUAGE C STRICT;

CREATE FUNCTION tessera_test_kernels_module_regexp_match()
RETURNS boolean
AS :'module_test', 'tessera_test_kernels_module_regexp_match'
LANGUAGE C STRICT;

CREATE FUNCTION tessera_test_kernels_module_regexp_bound()
RETURNS boolean
AS :'module_test', 'tessera_test_kernels_module_regexp_bound'
LANGUAGE C STRICT;

CREATE FUNCTION tessera_test_kernels_module_regexp_array_size()
RETURNS text
AS :'module_test', 'tessera_test_kernels_module_regexp_array_size'
LANGUAGE C STRICT;

CREATE FUNCTION tessera_test_kernels_module_regexp_budget()
RETURNS boolean
AS :'module_test', 'tessera_test_kernels_module_regexp_budget'
LANGUAGE C STRICT;

CREATE FUNCTION tessera_test_kernels_module_regexp_forms()
RETURNS boolean
AS :'module_test', 'tessera_test_kernels_module_regexp_forms'
LANGUAGE C STRICT;

SELECT tessera_test_kernels_module_registry() AS registry \gset
\echo :registry
SELECT tessera_test_kernels_module_arithmetic() AS arithmetic \gset
\echo :arithmetic
SELECT tessera_test_kernels_module_predicate() AS predicate \gset
\echo :predicate
SELECT tessera_test_kernels_module_errors() AS errors \gset
\echo :errors
SELECT tessera_test_kernels_module_aggregates() AS aggregates \gset
\echo :aggregates
SELECT tessera_test_kernels_module_int8() AS int8 \gset
\echo :int8
SELECT tessera_test_kernels_module_table() AS table_ops \gset
\echo :table_ops
-- regexp_replace's step over a column built in C of 200 rows, four
-- words, against the core's function at each row, and the counts of its
-- cache, which the kernels' library gives the test module: the core
-- computes a pattern's rows until they pass the setting, and the crate
-- computes every row of a pattern it compiled, a compressed value and
-- the bytes form among them, and none of a pattern it refused.
SET tessera.regexp_compile_rows = 300;
SELECT tessera_test_kernels_module_regexp() AS regexp_rows \gset
\echo :regexp_rows
-- The filters ~ and !~ of text and of char(n) and regexp_like, which
-- share the entry of a pattern compiled for a filter, over the same
-- column against the core's functions: the core computes a pattern's
-- rows until they pass the setting, and the crate every row of a pattern
-- it compiled, by each filter and in either form, a pattern with a
-- quantified group that captures among them, which regexp_replace's use
-- of the same pattern gets a new entry for and refuses; and none of a
-- pattern it refused.
SELECT tessera_test_kernels_module_regexp_filter() AS regexp_filter_rows \gset
\echo :regexp_filter_rows
-- regexp_match, its subscript and substring, which share the entry of a
-- pattern, over the same column against the core's functions, their NULL
-- rows and the bytes of their arrays and texts: the core computes a
-- pattern's rows until they pass the setting, and the crate every row of
-- a pattern it compiled, by each form of the call and in either form of
-- the column, of one to ten groups and without groups, the subscript by
-- 1, by the pattern's pieces, by 0, by -1 and by one past them, against
-- the core's element; a pattern the subscript brings past the setting
-- gets the core's elements until then; a pattern substring has computed
-- past the setting is the crate's for regexp_match at once; a pattern a
-- filter has computed past the setting starts with the core's function
-- in an entry of its own; and none of a pattern it refused.
SELECT tessera_test_kernels_module_regexp_match() AS regexp_match_rows \gset
\echo :regexp_match_rows
-- With the cache's bound lowered for the test, patterns whose entries
-- are made first and gain their compiled values after, past the bound:
-- the memory kept stays within it, and the entry in use never leaves,
-- of regexp_replace, of a filter and of regexp_match.
SET tessera.regexp_compile_rows = 1;
SELECT tessera_test_kernels_module_regexp_bound() AS regexp_bound \gset
\echo :regexp_bound
-- With the limit of an array's size lowered for the test, regexp_match
-- over two strings of x one byte past 1 MiB with three pieces, each
-- aligned: one byte below the sum of the elements the core's error of
-- construct_md_array, 54000, one below the whole array with its header
-- the allocation's, XX000, each with the number the core prints there
-- and raised before a piece is made, and at the whole the core's rows;
-- for the array and for the subscripts 0, 1 and one past the pieces, of
-- which the core makes the whole array too; at the default of
-- tessera.regexp_call_budget, one call for both strings, and at a value
-- that takes a call a string.
SELECT tessera_test_kernels_module_regexp_array_size() AS regexp_array_size \gset
\echo :regexp_array_size
-- The budget of a call, tessera.regexp_call_budget, over the column of
-- 200 rows, for regexp_replace, a filter, regexp_match, its subscript
-- and substring, each row against the core's function: at 1 the long
-- string goes to the core's function; at a value where the long string
-- finishes alone, none goes to the core and the word that holds it takes
-- several calls; at the default, a call a word. The crate computes every
-- other row.
SELECT tessera_test_kernels_module_regexp_budget() AS regexp_budget \gset
\echo :regexp_budget
-- The forms of regexp_replace with flags, a start and a count over the
-- same column, against the core's function of each form at every row:
-- the core computes a pattern's rows until they pass the setting, then
-- the crate every row but a string of 64 x in place and one of 2 000 x
-- compressed, which every match of x[^y]*z|x gives up past their own
-- budget of work to the core's function; and a call of the find from a
-- start that finished none gives its first string to the core's function
-- with no call over it alone.
SELECT tessera_test_kernels_module_regexp_forms() AS regexp_forms \gset
\echo :regexp_forms
RESET tessera.regexp_compile_rows;

DROP FUNCTION tessera_test_kernels_module_regexp_forms();
DROP FUNCTION tessera_test_kernels_module_regexp_budget();
DROP FUNCTION tessera_test_kernels_module_regexp_array_size();
DROP FUNCTION tessera_test_kernels_module_regexp_bound();
DROP FUNCTION tessera_test_kernels_module_regexp_match();
DROP FUNCTION tessera_test_kernels_module_regexp_filter();
DROP FUNCTION tessera_test_kernels_module_regexp();
DROP FUNCTION tessera_test_kernels_module_table();
DROP FUNCTION tessera_test_kernels_module_int8();
DROP FUNCTION tessera_test_kernels_module_aggregates();
DROP FUNCTION tessera_test_kernels_module_errors();
DROP FUNCTION tessera_test_kernels_module_predicate();
DROP FUNCTION tessera_test_kernels_module_arithmetic();
DROP FUNCTION tessera_test_kernels_module_registry();
DROP EXTENSION tessera;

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

CREATE FUNCTION tessera_test_kernels_module_regexp_stack()
RETURNS boolean
AS :'module_test', 'tessera_test_kernels_module_regexp_stack'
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

CREATE FUNCTION tessera_test_kernels_module_regexp_case()
RETURNS boolean
AS :'module_test', 'tessera_test_kernels_module_regexp_case'
LANGUAGE C STRICT;

CREATE FUNCTION tessera_test_kernels_module_regexp_classes(text)
RETURNS boolean
AS :'module_test', 'tessera_test_kernels_module_regexp_classes'
LANGUAGE C STRICT;

CREATE FUNCTION tessera_test_kernels_module_regexp_constraints()
RETURNS boolean
AS :'module_test', 'tessera_test_kernels_module_regexp_constraints'
LANGUAGE C STRICT;

CREATE FUNCTION tessera_test_kernels_module_regexp_class_ranges(regcollation, text)
RETURNS int8
AS :'module_test', 'tessera_test_kernels_module_regexp_class_ranges'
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
-- The check of the stack before the crate compiles an entry: a filter's
-- call that would compile a new entry while the stack looks deeper than
-- max_stack_depth, its base put far above the current frame, raises the
-- core's error, 54001, and leaves the entry without a value and the
-- cache's counts as they were; with the base restored, the same call
-- compiles it, its rows the crate's, equal to the core's function's.
SELECT tessera_test_kernels_module_regexp_stack() AS regexp_stack \gset
\echo :regexp_stack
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
-- Without regard to case, under "C", pg_c_utf8, "und-x-icu" and a
-- collation of libc for a language, en_US.UTF-8 or, where the machine
-- lacks it, C.UTF-8: the step of each function over the same column,
-- whose strings hold both cases and letters whose cases differ by
-- collation, against the core's function under the collation at every
-- row, the crate computing every row of a pattern of ASCII and of one
-- with é and ſ, but on PostgreSQL 18 under ICU, which the core computes;
-- and the table of cases Tessera gives the crate under each of them and
-- a Turkish collation of libc, made where the machine has it, against the
-- core's folding of the characters of the worlds of case, of i, I, ı and
-- İ and of ASCII. In CI a collation missing fails the test.
DO $$ BEGIN CREATE COLLATION kernels_lc (provider = libc, locale = 'en_US.UTF-8');
EXCEPTION WHEN OTHERS THEN CREATE COLLATION kernels_lc (provider = libc, locale = 'C.UTF-8');
END $$;
DO $$ BEGIN CREATE COLLATION kernels_tr (provider = libc, locale = 'tr_TR.UTF-8');
EXCEPTION WHEN OTHERS THEN NULL;
END $$;
SELECT tessera_test_kernels_module_regexp_case() AS regexp_case \gset
\echo :regexp_case
-- With classes, over the same column, whose strings hold words between
-- runs of white space, digits, signs and characters that the classes and
-- the providers tell apart, against the core's function under the
-- collation at every row: the step of each function under "C" and
-- pg_c_utf8, and of each filter under pg_unicode_fast, "und-x-icu" and
-- the collation of libc for a language, the crate computing every row of
-- \d+, \s+, \w+ and of a pattern of [[:alpha:]], [[:upper:]] and
-- [[:lower:]], but on PostgreSQL 18 under ICU, which the core computes,
-- and under libc as the crate's bounds decide; the nine classes Tessera
-- builds under each of them against the core's whole class, the
-- characters its regexp_replace keeps of a string of every character, but
-- on 18 under ICU, where it builds none; and the classes of "C" built with
-- a most of two ranges a class, of which alnum and punct, of more, are not
-- given. Where the build has injection points, the turns of the loop
-- "regexp class" counted through the injection point "tessera-loop":
-- [:alpha:]x, which names no class outside a bracket expression, compiled
-- at the first try with no probe of a class; a pattern of one class and
-- one of two compiled after the turns of one and two probes; \\\d and
-- \\d after a back reference, which the crate refuses, probing digit
-- after an odd run of backslashes and nothing after an even run; and a
-- cancel at the first turn of a probe and at its last, then the same call
-- again: the entry compiles, its rows the core's, the cache's counts those
-- of one compiling, and the table of classes freed. The callback is
-- loaded from this module's file.
\set kernels_module :libdir '/tessera_kernels_module_test'
SELECT tessera_test_kernels_module_regexp_classes(:'kernels_module') AS regexp_classes \gset
\echo :regexp_classes
-- spec: regexp-functions/The rows the crate computes with constraints
-- With anchors and bounds of a word, over the same column, whose strings
-- hold white space at both ends, at one and inside alone, paths, lists of
-- numbers, words beside _ and digits, and characters past ASCII, against
-- the core's function under the collation at every row: the step of each
-- filter, of regexp_match, its subscript and substring, and of
-- regexp_replace without flags and with g, under "C" and pg_c_utf8, by
-- ^\s+|\s+$, (^|/)[a-z]+, ([0-9]+)(,|$), ^$ and \y\w+\y, and under "C" by
-- \y[a-z]+\y and \yphoto\y, the crate computing every row and giving none
-- up, but for \y\w+\y under pg_c_utf8, whose rows past ASCII it gives up,
-- counted, to the core's function.
SELECT tessera_test_kernels_module_regexp_constraints() AS regexp_constraints \gset
\echo :regexp_constraints
-- The builder alone, as the measurement plan counts it under pg_pmu: the
-- ranges of alnum, and of the nine, under "C".
SELECT tessera_test_kernels_module_regexp_class_ranges('"C"', 'alnum') AS alnum,
       tessera_test_kernels_module_regexp_class_ranges('"C"', 'all') AS nine;
RESET tessera.regexp_compile_rows;
-- spec: regexp-functions/A Turkish default and a Turkish collation
-- In a database whose locale is libc's tr_TR.UTF-8, made where the
-- machine has that locale: ~* of i and of I over i, I, ı and İ, under the
-- default collation and under a Turkish collation of libc, computed by
-- the crate with Tessera on and by the core with it off, the same; and the
-- table of cases Tessera gives the crate under both against the core's
-- folding, which with glibc's data pairs i with I under the default, whose
-- rules up to 127 are C's, and with İ under the explicit one. The block
-- prints nothing when it passes, so that this output does not depend on
-- the machine; CI makes the locale, and the test above fails without it.
SELECT EXISTS (SELECT FROM pg_collation WHERE collname = 'kernels_tr') AS turkish \gset
\if :turkish
\set main_database :DBNAME
CREATE DATABASE kernels_turkish TEMPLATE template0 ENCODING 'UTF8'
    LOCALE_PROVIDER libc LOCALE 'tr_TR.UTF-8';
\connect kernels_turkish
CREATE EXTENSION tessera;
LOAD 'tessera_nodes';
LOAD 'tessera_kernels';
LOAD :'module_test';
CREATE COLLATION kernels_tr (provider = libc, locale = 'tr_TR.UTF-8');
CREATE FUNCTION tessera_test_kernels_module_regexp_turkish()
RETURNS boolean
AS :'module_test', 'tessera_test_kernels_module_regexp_turkish'
LANGUAGE C STRICT;
CREATE FUNCTION tessera_test_kernels_module_regexp_crate_rows()
RETURNS int8
AS :'module_test', 'tessera_test_kernels_module_regexp_crate_rows'
LANGUAGE C STRICT;
SET tessera.regexp_compile_rows = 1;
CREATE TABLE kernels_i AS
SELECT i AS id, (ARRAY['i', 'I', 'ı', 'İ', 'Iı', 'iİ', ''])[i % 7 + 1] AS s
FROM generate_series(1, 200) AS i;
-- Each filter twice with Tessera on, the second computed by the crate,
-- then with it off: an error where they differ.
CREATE FUNCTION kernels_turkish_same() RETURNS boolean
LANGUAGE plpgsql AS $$
DECLARE
    query text;
    before int8;
    with_tessera text;
    without_tessera text;
BEGIN
    FOREACH query IN ARRAY ARRAY[
        $q$SELECT string_agg(id::text, ',' ORDER BY id) FROM kernels_i WHERE s ~* 'i'$q$,
        $q$SELECT string_agg(id::text, ',' ORDER BY id) FROM kernels_i WHERE s ~* 'I'$q$,
        $q$SELECT string_agg(id::text, ',' ORDER BY id) FROM kernels_i WHERE s COLLATE kernels_tr ~* 'i'$q$,
        $q$SELECT string_agg(id::text, ',' ORDER BY id) FROM kernels_i WHERE s COLLATE kernels_tr ~* 'I'$q$] LOOP
        EXECUTE query;
        before := tessera_test_kernels_module_regexp_crate_rows();
        EXECUTE query INTO with_tessera;
        IF tessera_test_kernels_module_regexp_crate_rows() = before THEN
            RAISE EXCEPTION '%: no row by the crate', query;
        END IF;
        PERFORM set_config('tessera.enable', 'off', true);
        EXECUTE query INTO without_tessera;
        PERFORM set_config('tessera.enable', 'on', true);
        IF with_tessera IS DISTINCT FROM without_tessera THEN
            RAISE EXCEPTION '%: % against the core''s %', query, with_tessera, without_tessera;
        END IF;
    END LOOP;
    RETURN true;
END $$;
SELECT kernels_turkish_same() AND tessera_test_kernels_module_regexp_turkish() AS turkish_same \gset
\connect :main_database
DROP DATABASE kernels_turkish WITH (FORCE);
DROP COLLATION kernels_tr;
\endif
DROP COLLATION kernels_lc;

DROP FUNCTION tessera_test_kernels_module_regexp_class_ranges(regcollation, text);
DROP FUNCTION tessera_test_kernels_module_regexp_constraints();
DROP FUNCTION tessera_test_kernels_module_regexp_classes(text);
DROP FUNCTION tessera_test_kernels_module_regexp_case();
DROP FUNCTION tessera_test_kernels_module_regexp_forms();
DROP FUNCTION tessera_test_kernels_module_regexp_budget();
DROP FUNCTION tessera_test_kernels_module_regexp_array_size();
DROP FUNCTION tessera_test_kernels_module_regexp_stack();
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

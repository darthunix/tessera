-- Tessera's kernels of regular expressions on the segments: filters by
-- ~, !~ and ~*, regexp_replace and regexp_match, with classes of
-- characters ([[:alpha:]], \d, \w, \s and the rest), whose characters
-- Tessera takes from the collation as PostgreSQL 12's engine tests one:
-- the process's wide functions for the database's default collation,
-- those of the collation's locale for another of libc, the table of
-- ASCII for "C". Each query runs with Tessera off, then on: the digest
-- of its rows is the same, and the plan shows Tessera's nodes. The
-- strings hold Latin, Greek and Cyrillic letters, which every libc
-- classifies alike, so that the counts do not depend on the platform.
SET optimizer = off;
-- The crate compiles a pattern once the core's function has computed
-- this many of its rows in the process; the default of 1024 would leave
-- nearly all the suite's rows to the core. In builds with assertions
-- each row the crate computes is compared with the core's function.
SET tessera.regexp_compile_rows = 1;
\set ECHO none
\i sql/include/helpers.sql
\set ECHO all

CREATE COLLATION rx_en (LOCALE = 'en_US.UTF-8');
CREATE TABLE rx (k int, t text) DISTRIBUTED BY (k);
INSERT INTO rx
SELECT i, (ARRAY['abc123', 'ABC def', 'Été 2020', 'straße', 'ΩMEGA λ', 'Жук да 7',
	'x_y-z!', '   ', '', NULL, E'tab\there', '42', 'Ñandú?', 'MiXeD Case', 'end.',
	'ПРИВЕТ мир', 'αβγ_δ 9'])[1 + i % 17]
FROM generate_series(1, 3400) i;
ANALYZE rx;

\set q 'SELECT count(*), sum(hashtext(t)::bigint) FROM rx WHERE t ~ ''[[:alpha:]]{3}'''
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q') ORDER BY n;
\set q 'SELECT count(*), sum(hashtext(t)::bigint) FROM rx WHERE t ~ ''^\\w+\\s+\\d+$'''
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
\set q 'SELECT count(*), sum(hashtext(t)::bigint) FROM rx WHERE t !~ ''[[:upper:]]'' AND t ~ ''[[:lower:]][[:punct:]]|[[:space:]]$'''
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
\set q 'SELECT count(*), sum(hashtext(t)::bigint) FROM rx WHERE t ~* ''STRASSE|ÉTÉ|ω|жук|mixed'''
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
-- "C": the classes hold ASCII alone.
\set q 'SELECT count(*), sum(hashtext(t)::bigint) FROM rx WHERE t COLLATE "C" ~ ''[[:alpha:]]{3}'''
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
-- A collation of libc other than the default, by its locale.
\set q 'SELECT count(*), sum(hashtext(t)::bigint) FROM rx WHERE t COLLATE rx_en ~ ''[[:upper:]][[:lower:]]+'''
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
-- The replacement and the match in a scan's output, where the kernels
-- compute them: tess_same_rows hashes the rows of both modes. A hash in
-- the query itself would have the core compute all of it, for the hash
-- has no kernel.
SELECT tess_same_rows('SELECT k, regexp_replace(t, ''[[:digit:][:space:]]+'', ''#'', ''g'') FROM rx');
SELECT tess_same_rows('SELECT k, regexp_match(t, ''([[:alpha:]]+)\W*(\d*)'') FROM rx');
-- Constraints: the bounds of a word, \A and \Z, and anchors inside a
-- pattern, under the default collation and under "C". The kernels learn
-- whether a collation's character type is C by the core's call on
-- PostgreSQL 12, where the default collation has no locale of its own.
SELECT tess_same_rows('SELECT k, regexp_replace(t, ''\y'', ''|'', ''g'') FROM rx');
SELECT tess_same_rows('SELECT k, regexp_match(t COLLATE "C", ''\m(\w+)\M\s*(\d*)\Z'') FROM rx');
SELECT tess_same_rows('SELECT k, regexp_replace(t, ''\A\s+|(^|x)_'', ''#'', ''g'') FROM rx');

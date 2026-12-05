-- An error at a boundary of a batch, where a node is done with a batch
-- of its child and asks for the next, or has made its own next batch and
-- hands it out, while the nodes below it hold their memory, tables and
-- files: the injection point "tessera-batch", whose callback raises an
-- error at the pass it counts. Each query runs with the error at its
-- first pass, then at its second, and so on until a run ends with no
-- pass left to fail, each run in a subtransaction: every node's cleanup
-- after an error runs at every boundary of the plan, and the session
-- goes on to the next. Under the sanitizers a cleanup that frees too
-- early, or a later query that reads what an error left behind, is
-- reported; here each query gives, at the end, the rows of its run with
-- no error. Without injection points the suite ends here.
\getenv libdir PG_LIBDIR
\getenv dlsuffix PG_DLSUFFIX
\set spill_test :libdir '/tessera_spill_test' :dlsuffix
\set interrupt_test :libdir '/tessera_interrupt_test' :dlsuffix
\set batch_module :libdir '/tessera_interrupt_test'
CREATE FUNCTION tessera_test_spill_injection()
RETURNS boolean
AS :'spill_test', 'tessera_test_spill_injection'
LANGUAGE C STRICT;
SELECT NOT tessera_test_spill_injection() AS skip \gset
\if :skip
DROP FUNCTION tessera_test_spill_injection();
\quit
\endif

CREATE EXTENSION tessera;
LOAD 'tessera_nodes';
LOAD 'tessera_kernels';

CREATE FUNCTION batch_error(text, integer, boolean) RETURNS void
AS :'interrupt_test', 'tessera_test_batch_error' LANGUAGE C;
CREATE FUNCTION batch_sides() RETURNS text
AS :'interrupt_test', 'tessera_test_batch_sides' LANGUAGE C;

-- The query with an error at each pass of the point in turn, in this
-- backend or, with everywhere, in every process: at which of the
-- point's places passes failed, pull, publish or a join's rows, and
-- whether the run with no pass left to fail gave the rows of a run with
-- no error. The count of passes is not told, as it varies with the
-- memory a build counts, nor the places with workers, which vary from
-- run to run with the process that fails first.
CREATE FUNCTION batch_errors(library text, query text, everywhere boolean DEFAULT false)
RETURNS text LANGUAGE plpgsql AS $$
DECLARE
    rows_query text := format('SELECT md5(string_agg(q::text, %L ORDER BY q::text)) FROM (%s) AS q',
        ',', query);
    expected text;
    got text;
    at integer := 0;
    sides text;
BEGIN
    EXECUTE rows_query INTO expected;
    PERFORM batch_sides();
    LOOP
        at := at + 1;
        IF at > 10000 THEN
            PERFORM batch_error(library, 0, false);
            RETURN 'an error at every pass up to 10000';
        END IF;
        PERFORM batch_error(library, at, everywhere);
        BEGIN
            EXECUTE rows_query INTO got;
            EXIT;
        EXCEPTION WHEN raise_exception THEN
            NULL;
        END;
    END LOOP;
    PERFORM batch_error(library, 0, false);
    sides := batch_sides();
    RETURN CASE
        WHEN got IS DISTINCT FROM expected THEN 'other rows after the errors'
        WHEN at = 1 THEN 'no pass failed'
        WHEN everywhere THEN 'errors, then the same rows'
        ELSE format('errors at %s, then the same rows', sides) END;
END $$;

-- Whether the query spills: the lines of its plan that say so, their
-- numbers left out.
CREATE FUNCTION batch_spills(query text) RETURNS SETOF text
LANGUAGE plpgsql AS $$
DECLARE
    line text;
BEGIN
    FOR line IN EXECUTE 'EXPLAIN (ANALYZE, COSTS OFF, TIMING OFF, SUMMARY OFF, BUFFERS OFF) ' || query LOOP
        IF line ~* '(spill|disk|external)' THEN
            RETURN NEXT regexp_replace(trim(line), '[0-9]+', 'N', 'g');
        END IF;
    END LOOP;
END $$;

-- 20000 rows with text, and 10000 that join every other of them.
CREATE TABLE batch_t (a int, b int, t text) WITH (autovacuum_enabled = off);
INSERT INTO batch_t SELECT i, i % 10, repeat('t', 20) || i FROM generate_series(1, 20000) AS i;
CREATE TABLE batch_u (a int, t text) WITH (autovacuum_enabled = off);
INSERT INTO batch_u SELECT 2 * i, repeat('u', 20) || i FROM generate_series(1, 10000) AS i;
ANALYZE batch_t, batch_u;
SET max_parallel_workers_per_gather = 0;

-- A filter over a scan.
EXPLAIN (COSTS OFF) SELECT a, t FROM batch_t WHERE a % 7 = 0;
SELECT batch_errors(:'batch_module', $$SELECT a, t FROM batch_t WHERE a % 7 = 0$$);
-- A grouping in memory, and one that spills.
EXPLAIN (COSTS OFF) SELECT b, count(*), max(t) FROM batch_t GROUP BY b;
SELECT batch_errors(:'batch_module', $$SELECT b, count(*), max(t) FROM batch_t GROUP BY b$$);
SET work_mem = '64kB';
EXPLAIN (COSTS OFF) SELECT a % 5000 AS k, count(*), max(t) FROM batch_t GROUP BY 1;
SELECT batch_spills($$SELECT a % 5000 AS k, count(*), max(t) FROM batch_t GROUP BY 1$$);
SELECT batch_errors(:'batch_module', $$SELECT a % 5000 AS k, count(*), max(t) FROM batch_t GROUP BY 1$$);
-- A join whose table spills, with text on both sides.
EXPLAIN (COSTS OFF) SELECT count(*), sum(length(t.t)), sum(length(u.t)) FROM batch_t t JOIN batch_u u ON t.a = u.a;
SELECT batch_spills($$SELECT count(*), sum(length(t.t)), sum(length(u.t)) FROM batch_t t JOIN batch_u u ON t.a = u.a$$);
SELECT batch_errors(:'batch_module', $$SELECT count(*), sum(length(t.t)), sum(length(u.t)) FROM batch_t t JOIN batch_u u ON t.a = u.a$$);
-- The join's rows to a parent of the core, and a full join's, whose
-- spilled partitions and unmatched inner rows come after its children
-- are done.
EXPLAIN (COSTS OFF) SELECT t.a, u.t FROM batch_t t JOIN batch_u u ON t.a = u.a;
SELECT batch_spills($$SELECT t.a, u.t FROM batch_t t JOIN batch_u u ON t.a = u.a$$);
SELECT batch_errors(:'batch_module', $$SELECT t.a, u.t FROM batch_t t JOIN batch_u u ON t.a = u.a$$);
EXPLAIN (COSTS OFF) SELECT t.a, u.a FROM batch_t t FULL JOIN batch_u u ON t.a = u.a + 1;
SELECT batch_spills($$SELECT t.a, u.a FROM batch_t t FULL JOIN batch_u u ON t.a = u.a + 1$$);
SELECT batch_errors(:'batch_module', $$SELECT t.a, u.a FROM batch_t t FULL JOIN batch_u u ON t.a = u.a + 1$$);
-- A sort whose runs go to disk, and a limit over a sort.
EXPLAIN (COSTS OFF) SELECT a, t FROM batch_t ORDER BY t;
SELECT batch_spills($$SELECT a, t FROM batch_t ORDER BY t$$);
SELECT batch_errors(:'batch_module', $$SELECT a, t FROM batch_t ORDER BY t$$);
EXPLAIN (COSTS OFF) SELECT a, t FROM batch_t ORDER BY t DESC LIMIT 10;
SELECT batch_errors(:'batch_module', $$SELECT a, t FROM batch_t ORDER BY t DESC LIMIT 10$$);
RESET work_mem;
-- The branches of a union.
EXPLAIN (COSTS OFF) SELECT a FROM batch_t WHERE a < 1000 UNION ALL SELECT a FROM batch_u WHERE a > 19000;
SELECT batch_errors(:'batch_module', $$SELECT a FROM batch_t WHERE a < 1000 UNION ALL SELECT a FROM batch_u WHERE a > 19000$$);

-- Workers: a grouping in each and above the gather, the error in every
-- process.
SET max_parallel_workers_per_gather = 2;
SET parallel_setup_cost = 0;
SET parallel_tuple_cost = 0;
SET min_parallel_table_scan_size = 0;
SET tessera.scan_parallel_setup_cost = 0;
SET tessera.scan_worker_page_cost = 0;
EXPLAIN (COSTS OFF) SELECT b, count(*), sum(a) FROM batch_t GROUP BY b;
SELECT batch_errors(:'batch_module', $$SELECT b, count(*), sum(a) FROM batch_t GROUP BY b$$, true);
SET work_mem = '64kB';
EXPLAIN (COSTS OFF) SELECT count(*), sum(length(t.t)), sum(length(u.t)) FROM batch_t t JOIN batch_u u ON t.a = u.a;
SELECT batch_spills($$SELECT count(*), sum(length(t.t)), sum(length(u.t)) FROM batch_t t JOIN batch_u u ON t.a = u.a$$);
SELECT batch_errors(:'batch_module', $$SELECT count(*), sum(length(t.t)), sum(length(u.t)) FROM batch_t t JOIN batch_u u ON t.a = u.a$$, true);
RESET work_mem;
RESET tessera.scan_worker_page_cost;
RESET tessera.scan_parallel_setup_cost;
RESET min_parallel_table_scan_size;
RESET parallel_tuple_cost;
RESET parallel_setup_cost;
RESET max_parallel_workers_per_gather;

DROP TABLE batch_t, batch_u;
DROP FUNCTION batch_spills(text), batch_errors(text, text, boolean),
    batch_error(text, integer, boolean), batch_sides();
DROP FUNCTION tessera_test_spill_injection();
DROP EXTENSION tessera;

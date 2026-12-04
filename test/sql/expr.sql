CREATE EXTENSION tessera;
LOAD 'tessera_kernels';

\getenv libdir PG_LIBDIR
\getenv dlsuffix PG_DLSUFFIX
\set expr_test :libdir '/tessera_expr_test' :dlsuffix
LOAD :'expr_test';

CREATE FUNCTION tessera_test_expr_supports()
RETURNS boolean
AS :'expr_test', 'tessera_test_expr_supports'
LANGUAGE C STRICT;

CREATE FUNCTION tessera_test_expr_values()
RETURNS boolean
AS :'expr_test', 'tessera_test_expr_values'
LANGUAGE C STRICT;

CREATE FUNCTION tessera_test_expr_filters()
RETURNS boolean
AS :'expr_test', 'tessera_test_expr_filters'
LANGUAGE C STRICT;

CREATE FUNCTION tessera_test_expr_errors(integer)
RETURNS void
AS :'expr_test', 'tessera_test_expr_errors'
LANGUAGE C STRICT;

SELECT tessera_test_expr_supports() AS supports \gset
\echo :supports
SELECT tessera_test_expr_values() AS values \gset
\echo :values
SELECT tessera_test_expr_filters() AS filters \gset
\echo :filters

\set VERBOSITY terse
SELECT tessera_test_expr_errors(0);
SELECT tessera_test_expr_errors(1);
SELECT tessera_test_expr_errors(2);
SELECT tessera_test_expr_errors(3);
SELECT tessera_test_expr_errors(4);
SELECT tessera_test_expr_errors(5);
SELECT tessera_test_expr_errors(6);
SELECT tessera_test_expr_errors(7);
SELECT tessera_test_expr_errors(8);
SELECT tessera_test_expr_errors(9);
SELECT tessera_test_expr_errors(10);
SELECT tessera_test_expr_errors(11);
SELECT tessera_test_expr_errors(12);
\set VERBOSITY default

-- A deep expression ends with the core's error 54001, "stack depth limit
-- exceeded", where its evaluation passes max_stack_depth. Here the right
-- operand of each level is computed, so the evaluation recurses a level
-- for each level of the expression. A statement is prepared and planned
-- once at the default limit: without parameters it keeps that generic
-- plan, so nothing below plans again. Then, under a low limit, EXPLAIN
-- ANALYZE EXECUTE initializes the expression at the node's start, the
-- core's projection and Tessera's compile, and evaluates it; EXPLAIN
-- EXECUTE only initializes it. A level of evaluation takes more stack
-- than a level of that initialization, so at the first depth where
-- EXPLAIN ANALYZE EXECUTE fails, EXPLAIN EXECUTE still succeeds. The two
-- run at the same depth of the stack. Without the check in the
-- evaluation, only the initialization stops a deep expression, and both
-- fail at the same depth. The result depends only on a level of
-- evaluation taking more stack than a level of the initialization, the
-- core's and Tessera's together.
LOAD 'tessera_nodes';
CREATE TABLE expr_deep (a int) WITH (autovacuum_enabled = off);
INSERT INTO expr_deep SELECT generate_series(1, 10);
-- Tessera's scan computes the expression.
EXPLAIN (COSTS OFF, VERBOSE)
SELECT (a + 0) + ((a + 0) + (a + 0)) FROM expr_deep;

-- Whether a statement fails because the stack is too deep, under a low
-- limit that holds while the function runs.
CREATE FUNCTION expr_too_deep(statement text) RETURNS boolean
LANGUAGE plpgsql SET max_stack_depth = '100kB' AS $$
BEGIN
    EXECUTE statement;
    RETURN false;
EXCEPTION WHEN statement_too_complex THEN
    RETURN true;
END $$;

DO $$
DECLARE
    expr text;
    evaluated boolean;
    compiled boolean;
BEGIN
    FOR depth IN 1..2000 LOOP
        expr := repeat('(a + 0) + (', depth) || 'a + 0' || repeat(')', depth);
        EXECUTE format('PREPARE expr_deep_q AS SELECT %s FROM expr_deep', expr);
        EXECUTE 'EXPLAIN EXECUTE expr_deep_q';
        evaluated := expr_too_deep('EXPLAIN ANALYZE EXECUTE expr_deep_q');
        compiled := evaluated AND expr_too_deep('EXPLAIN EXECUTE expr_deep_q');
        EXECUTE 'DEALLOCATE expr_deep_q';
        EXIT WHEN evaluated;
    END LOOP;
    RAISE NOTICE 'evaluation fails first: %', evaluated AND NOT compiled;
END $$;

-- The walks that bind an expression to each batch are checked too. A
-- branch of COALESCE that no row reaches is bound to each batch but
-- never evaluated. A cursor plans and compiles the query at the default
-- limit; its FETCH, under the low limit, binds the branch, and fails
-- once the branch is deep enough. Without the check in the binding, no
-- FETCH fails, and the loop ends at 3000 levels, short of the 3300 at
-- which the parser gives up. This depends only on the binding of 3000
-- levels passing the low limit while their planning fits the default.
CREATE FUNCTION expr_fetch_too_deep(portal refcursor) RETURNS boolean
LANGUAGE plpgsql SET max_stack_depth = '100kB' AS $$
DECLARE
    value int;
BEGIN
    FETCH portal INTO value;
    RETURN false;
EXCEPTION WHEN statement_too_complex THEN
    RETURN true;
END $$;

DO $$
DECLARE
    expr text;
    portal refcursor;
    bound boolean := false;
BEGIN
    FOR depth IN 100..3000 BY 100 LOOP
        expr := repeat('(a + 0) + (', depth) || 'a + 0' || repeat(')', depth);
        BEGIN
            OPEN portal FOR EXECUTE
                format('SELECT coalesce(a, %s) FROM expr_deep', expr);
        EXCEPTION WHEN statement_too_complex THEN
            EXIT;
        END;
        bound := expr_fetch_too_deep(portal);
        CLOSE portal;
        EXIT WHEN bound;
    END LOOP;
    RAISE NOTICE 'binding fails: %', bound;
END $$;

DROP FUNCTION expr_fetch_too_deep(refcursor);
DROP FUNCTION expr_too_deep(text);
DROP TABLE expr_deep;
DROP FUNCTION tessera_test_expr_errors(integer);
DROP FUNCTION tessera_test_expr_filters();
DROP FUNCTION tessera_test_expr_values();
DROP FUNCTION tessera_test_expr_supports();
DROP EXTENSION tessera;

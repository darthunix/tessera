-- The watch of a loop's turns, over the test module
-- tessera_interrupt_test, whose path the including suite sets in
-- interrupt_test: each turn of a loop in C checks for a cancel and then
-- passes the loop's name to the injection point "tessera-loop", whose
-- callback, for the loop named, counts the turns, marks a cancel pending
-- at one of them, as SIGINT does, or sets InterruptPending alone at
-- every turn, which the next check clears with no error. The suite drops
-- what this file makes.
CREATE FUNCTION interrupt_loop(text, text, integer, boolean, boolean) RETURNS void
AS :'interrupt_test', 'tessera_test_interrupt_loop' LANGUAGE C;
CREATE FUNCTION interrupt_turns() RETURNS integer
AS :'interrupt_test', 'tessera_test_interrupt_turns' LANGUAGE C STRICT;

-- The turns of a loop in a query that runs to its end, every call of the
-- loop counted.
CREATE FUNCTION loop_turns(library text, loop text, query text) RETURNS integer
LANGUAGE plpgsql AS $$
DECLARE
    turns integer;
BEGIN
    PERFORM interrupt_loop(library, loop, 0, false, false);
    EXECUTE query;
    turns := interrupt_turns();
    PERFORM interrupt_loop(library, NULL, 0, false, false);
    RETURN turns;
END $$;

-- The query, cancelled at the loop's turn at, the first by default, and
-- with flag InterruptPending set alone at every turn: its SQLSTATE and
-- the turns the loop took.
CREATE FUNCTION loop_cancelled(library text, loop text, query text,
    at integer DEFAULT 1, flag boolean DEFAULT false) RETURNS text
LANGUAGE plpgsql AS $$
DECLARE
    turns integer;
BEGIN
    PERFORM interrupt_loop(library, loop, at, flag, false);
    BEGIN
        EXECUTE query;
    EXCEPTION WHEN query_canceled THEN
        turns := interrupt_turns();
        PERFORM interrupt_loop(library, NULL, 0, false, false);
        RETURN format('%s after %s turn%s', SQLSTATE, turns,
            CASE WHEN turns = 1 THEN '' ELSE 's' END);
    END;
    turns := interrupt_turns();
    PERFORM interrupt_loop(library, NULL, 0, false, false);
    RETURN format('no cancel, %s turns', turns);
END $$;

-- The query run to its end, then again with InterruptPending set alone
-- at every turn of the loop: whether it gives the same result in the
-- same turns, more than one.
CREATE FUNCTION loop_flagged(library text, loop text, query text) RETURNS text
LANGUAGE plpgsql AS $$
DECLARE
    plain text;
    plain_turns integer;
    flagged text;
    flagged_turns integer;
BEGIN
    PERFORM interrupt_loop(library, loop, 0, false, false);
    EXECUTE format('SELECT q::text FROM (%s) AS q', query) INTO plain;
    plain_turns := interrupt_turns();
    PERFORM interrupt_loop(library, loop, 0, true, false);
    EXECUTE format('SELECT q::text FROM (%s) AS q', query) INTO flagged;
    flagged_turns := interrupt_turns();
    PERFORM interrupt_loop(library, NULL, 0, false, false);
    IF flagged = plain AND flagged_turns = plain_turns AND plain_turns > 1 THEN
        RETURN 'the same result in the same turns';
    END IF;
    RETURN format('%s in %s turns, flagged %s in %s turns',
        plain, plain_turns, flagged, flagged_turns);
END $$;

-- The query, its loop cancelled in the first turn of every process that
-- takes it, workers too: its SQLSTATE.
CREATE FUNCTION loop_cancelled_everywhere(library text, loop text, query text) RETURNS text
LANGUAGE plpgsql AS $$
BEGIN
    PERFORM interrupt_loop(library, loop, 1, false, true);
    BEGIN
        EXECUTE query;
    EXCEPTION WHEN query_canceled THEN
        PERFORM interrupt_loop(library, NULL, 0, false, false);
        RETURN SQLSTATE;
    END;
    PERFORM interrupt_loop(library, NULL, 0, false, false);
    RETURN 'no cancel';
END $$;

-- The workers a query's Gather launched.
CREATE FUNCTION workers_launched(query text) RETURNS integer
LANGUAGE plpgsql AS $$
DECLARE
    plan jsonb;
BEGIN
    EXECUTE format('EXPLAIN (ANALYZE, FORMAT JSON, TIMING OFF, SUMMARY OFF, BUFFERS OFF, COSTS OFF) %s', query)
        INTO plan;
    RETURN jsonb_path_query_first(plan, '$.**."Workers Launched"')::integer;
END $$;

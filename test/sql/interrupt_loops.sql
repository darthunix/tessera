-- A cancel ends a spill's loop that can run long at its next turn, in
-- a join and in a grouping: the first split of a table, the demotion
-- and the eviction of a partition, the writing of its value chunks and
-- of the tails, the links of a table's chunks, a round's load. Each turn
-- checks for a cancel and then passes the loop's name to the injection
-- point "tessera-loop", whose callback marks a cancel pending at a turn
-- of the loop, the first unless a case names another, as SIGINT does:
-- the query ends after that turn, where without the check the loop
-- would run on first. The callback can also set InterruptPending alone
-- at every turn, which the next check clears with no error: the loop
-- then gives its result in its count of turns. Without injection points
-- the suite ends here.
\getenv libdir PG_LIBDIR
\getenv dlsuffix PG_DLSUFFIX
\set spill_test :libdir '/tessera_spill_test' :dlsuffix
\set interrupt_test :libdir '/tessera_interrupt_test' :dlsuffix
\set loop_module :libdir '/tessera_interrupt_test'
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
\getenv abs_srcdir PG_ABS_SRCDIR
\set loop_watch :abs_srcdir '/sql/include/loop_watch.sql'
\set ECHO none
\i :loop_watch
\set ECHO all

-- The loop of a call in pieces, over the test module's own call, of
-- its pieces in all, failing at the piece fail_at, 0 for none, its last
-- piece marking a cancel pending with cancel_last; with flag,
-- InterruptPending set alone at every turn, so that the call stops
-- after every piece. Each run gives its outcome, the calls and the
-- turns it took, and whether the code right after the loop ran: a
-- cancel of the last piece is raised by the loop's last check, before
-- that code.
CREATE FUNCTION interrupt_pieces(integer, integer, boolean) RETURNS integer
AS :'interrupt_test', 'tessera_test_interrupt_pieces' LANGUAGE C STRICT;
CREATE FUNCTION interrupt_piece_calls() RETURNS integer
AS :'interrupt_test', 'tessera_test_interrupt_piece_calls' LANGUAGE C STRICT;
CREATE FUNCTION interrupt_after_pieces() RETURNS integer
AS :'interrupt_test', 'tessera_test_interrupt_after_pieces' LANGUAGE C STRICT;
CREATE FUNCTION pieces_run(library text, pieces integer, fail_at integer,
    cancel_last boolean, flag boolean) RETURNS text
LANGUAGE plpgsql AS $$
DECLARE
    outcome text;
BEGIN
    PERFORM interrupt_loop(library, 'test pieces', 0, flag, false);
    BEGIN
        outcome := format('done in %s pieces', interrupt_pieces(pieces, fail_at, cancel_last));
    EXCEPTION
        WHEN query_canceled THEN
            outcome := SQLSTATE;
        WHEN others THEN
            outcome := SQLSTATE;
    END;
    outcome := format('%s, %s calls, %s turns, after the loop %s', outcome,
        interrupt_piece_calls(), interrupt_turns(), interrupt_after_pieces());
    PERFORM interrupt_loop(library, NULL, 0, false, false);
    RETURN outcome;
END $$;
-- One piece, then several in one call, then a call a piece with the
-- flag.
SELECT pieces_run(:'loop_module', 1, 0, false, false);
SELECT pieces_run(:'loop_module', 5, 0, false, false);
SELECT pieces_run(:'loop_module', 5, 0, false, true);
-- A piece that fails ends the loop at once, in the first call and in
-- the third.
SELECT pieces_run(:'loop_module', 5, 3, false, false);
SELECT pieces_run(:'loop_module', 5, 3, false, true);
-- A cancel during the last piece, of a call of one piece, of a call of
-- several and of the last of several calls: the loop's last check
-- raises it.
SELECT pieces_run(:'loop_module', 1, 0, true, false);
SELECT pieces_run(:'loop_module', 5, 0, true, false);
SELECT pieces_run(:'loop_module', 5, 0, true, true);
-- A cancel at the first turn, which the call sees after its first
-- piece, and at the third, the flag set at the turns before it.
SELECT loop_cancelled(:'loop_module', 'test pieces', 'SELECT interrupt_pieces(5, 0, false)');
SELECT loop_cancelled(:'loop_module', 'test pieces', 'SELECT interrupt_pieces(5, 0, false)', 3, true);
SELECT interrupt_piece_calls();
DROP FUNCTION pieces_run(text, integer, integer, boolean, boolean),
    interrupt_after_pieces(), interrupt_piece_calls(),
    interrupt_pieces(integer, integer, boolean);

-- A call in pieces of a kernel in a query, a turn of its loop a call:
-- the query run with InterruptPending set alone at every turn, which
-- stops each call after one piece, against a run without, by its result
-- and its turns; then cancelled at the first turn, at the second, whose
-- call does one piece, and at the last, whose call ends the last pass,
-- which the loop's last check raises. The last turn is the count of
-- turns of the run with the flag.
CREATE FUNCTION pieces_cases(library text, loop text, query text) RETURNS SETOF text
LANGUAGE plpgsql AS $$
DECLARE
    plain text;
    plain_turns integer;
    flagged text;
    turns integer;
    last text;
BEGIN
    PERFORM interrupt_loop(library, loop, 0, false, false);
    EXECUTE format('SELECT q::text FROM (%s) AS q', query) INTO plain;
    plain_turns := interrupt_turns();
    PERFORM interrupt_loop(library, loop, 0, true, false);
    EXECUTE format('SELECT q::text FROM (%s) AS q', query) INTO flagged;
    turns := interrupt_turns();
    PERFORM interrupt_loop(library, NULL, 0, false, false);
    RETURN NEXT CASE
        WHEN flagged = plain AND plain_turns > 0 AND turns > plain_turns
            THEN 'flag alone: the same result in more turns'
        ELSE format('flag alone: %s in %s turns, flagged %s in %s turns',
            plain, plain_turns, flagged, turns) END;
    RETURN NEXT 'first: ' || loop_cancelled(library, loop, query);
    RETURN NEXT 'one piece: ' || loop_cancelled(library, loop, query, 2, true);
    last := loop_cancelled(library, loop, query, turns, true);
    RETURN NEXT 'last: ' || CASE WHEN last = format('57014 after %s turns', turns)
        THEN '57014 after the last turn' ELSE last END;
END $$;

-- 20000 keys, each once on the inner side and twice on the outer, with
-- text on both; and 200000 groups.
CREATE TABLE loop_inner (k int, t text) WITH (autovacuum_enabled = off);
INSERT INTO loop_inner SELECT i, repeat('i', 30) || i FROM generate_series(1, 20000) AS i;
CREATE TABLE loop_outer (k int, t text) WITH (autovacuum_enabled = off);
INSERT INTO loop_outer SELECT i % 20000 + 1, repeat('o', 30) || i FROM generate_series(1, 40000) AS i;
CREATE TABLE loop_groups (k int) WITH (autovacuum_enabled = off);
INSERT INTO loop_groups SELECT i FROM generate_series(1, 200000) AS i;
-- And 20000 rows of one key, which two outer rows join.
CREATE TABLE loop_skew (k int, t text) WITH (autovacuum_enabled = off);
INSERT INTO loop_skew SELECT 1, repeat('s', 30) || i FROM generate_series(1, 20000) AS i;
ANALYZE loop_inner, loop_outer, loop_groups, loop_skew;
SET max_parallel_workers_per_gather = 0;

-- The join: its first split, of every chunk of the table built so far;
-- the demotion of a partition kept in memory, chunk by chunk to disk.
SET work_mem = '512kB';
SELECT loop_turns(:'loop_module', 'split', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$) > 1 AS turns;
SELECT loop_cancelled(:'loop_module', 'split', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$);
SET work_mem = '64kB';
SELECT loop_turns(:'loop_module', 'demote', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$) > 1 AS turns;
SELECT loop_cancelled(:'loop_module', 'demote', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$);
-- The writing of a partition's value chunks, as it is demoted, evicted
-- or flushed.
SET work_mem = '1MB';
SELECT loop_turns(:'loop_module', 'values', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$) > 1 AS turns;
SELECT loop_cancelled(:'loop_module', 'values', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$);
-- The value chunks a partition in memory forgets as it goes to disk,
-- and the values read back for a partition, cleared at its end, for a
-- level that split it, at the level's end, and for a piece of a
-- partition of one key, which no split can share out, at the piece's
-- end.
SET work_mem = '1MB';
SELECT loop_turns(:'loop_module', 'values forget', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$) > 1 AS turns;
SELECT loop_cancelled(:'loop_module', 'values forget', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$);
SET work_mem = '512kB';
SELECT loop_turns(:'loop_module', 'partition loaded', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$) > 1 AS turns;
SELECT loop_cancelled(:'loop_module', 'partition loaded', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$);
SET work_mem = '64kB';
SELECT loop_turns(:'loop_module', 'level loaded', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$) > 1 AS turns;
SELECT loop_cancelled(:'loop_module', 'level loaded', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$);
-- The split's own: the values of a group of a partition read back, done
-- when its records are.
SELECT loop_turns(:'loop_module', 'group loaded', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$) > 1 AS turns;
SELECT loop_cancelled(:'loop_module', 'group loaded', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$);
SET work_mem = '256kB';
SELECT loop_turns(:'loop_module', 'piece loaded', $$SELECT count(*), sum(length(s.t)) FROM loop_outer o JOIN loop_skew s ON o.k = s.k$$) > 1 AS turns;
SELECT loop_cancelled(:'loop_module', 'piece loaded', $$SELECT count(*), sum(length(s.t)) FROM loop_outer o JOIN loop_skew s ON o.k = s.k$$);

-- The tails of every partition, written as its level starts joining.
SET work_mem = '64kB';
SELECT loop_turns(:'loop_module', 'tails', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$) > 1 AS turns;
SELECT loop_cancelled(:'loop_module', 'tails', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$);
-- The same loop over the partitions, cancelled at its third turn, alone
-- and with the flag set at the two turns before; and the flag alone.
SELECT loop_cancelled(:'loop_module', 'tails', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$, 3);
SELECT loop_cancelled(:'loop_module', 'tails', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$, 3, true);
SELECT loop_flagged(:'loop_module', 'tails', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$);

-- A shared table, with no worker started: the leader links its chunks,
-- splits them as the table spills, and loads a partition on disk block
-- by block into the query's shared memory.
SET work_mem = '256kB';
SET max_parallel_workers_per_gather = 2;
SET max_parallel_workers = 0;
SET parallel_setup_cost = 0;
SET parallel_tuple_cost = 0;
SET min_parallel_table_scan_size = 0;
SET tessera.scan_parallel_setup_cost = 0;
SET tessera.scan_worker_page_cost = 0;
SELECT loop_turns(:'loop_module', 'link', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$) > 1 AS turns;
SELECT loop_cancelled(:'loop_module', 'link', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$);
SELECT loop_turns(:'loop_module', 'shared split', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$) > 1 AS turns;
SELECT loop_cancelled(:'loop_module', 'shared split', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$);
SELECT loop_turns(:'loop_module', 'load', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$) > 1 AS turns;
SELECT loop_cancelled(:'loop_module', 'load', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$);
-- The partitions of a shared table at the end of its build, those on
-- disk with their tails written.
SELECT loop_turns(:'loop_module', 'shared flush', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$) > 1 AS turns;
SELECT loop_cancelled(:'loop_module', 'shared flush', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$);
-- The shared table as it is sized: every participant's record chunks
-- numbered, before the limit of chunks is checked, and the directory of
-- the value chunks made, checked and attached; a partition's value
-- chunks handed on to the table's lists, the lists freed as the last
-- participant leaves, a participant's own value chunks freed as the
-- table splits; the tails of the outer rows; the walk of the partitions
-- on disk, each visit an open of its files; and a round's chunks and
-- values attached and freed, and the chunks and values of a level that
-- a shared side still holds, freed with the level: one chunk here, the
-- side compacted before, so that its case shows the turn, not a stop
-- within its loop.
SELECT loop_turns(:'loop_module', 'chunk numbers', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$) > 1 AS turns;
SELECT loop_cancelled(:'loop_module', 'chunk numbers', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$);
SELECT loop_turns(:'loop_module', 'value directory', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$) > 1 AS turns;
SELECT loop_cancelled(:'loop_module', 'value directory', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$);
SELECT loop_turns(:'loop_module', 'value attach', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$) > 1 AS turns;
SELECT loop_cancelled(:'loop_module', 'value attach', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$);
SELECT loop_turns(:'loop_module', 'value hand', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$) > 1 AS turns;
SELECT loop_cancelled(:'loop_module', 'value hand', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$);
SELECT loop_turns(:'loop_module', 'table free', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$) > 1 AS turns;
SELECT loop_cancelled(:'loop_module', 'table free', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$);
SELECT loop_turns(:'loop_module', 'split values', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$) > 1 AS turns;
SELECT loop_cancelled(:'loop_module', 'split values', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$);
SELECT loop_turns(:'loop_module', 'shared tails', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$) > 1 AS turns;
SELECT loop_cancelled(:'loop_module', 'shared tails', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$);
SELECT loop_turns(:'loop_module', 'round attach', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$) > 1 AS turns;
SELECT loop_cancelled(:'loop_module', 'round attach', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$);
SELECT loop_turns(:'loop_module', 'round values', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$) > 1 AS turns;
SELECT loop_cancelled(:'loop_module', 'round values', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$);
SELECT loop_turns(:'loop_module', 'round release', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$) > 1 AS turns;
SELECT loop_cancelled(:'loop_module', 'round release', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$);
SELECT loop_turns(:'loop_module', 'round values release', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$) > 1 AS turns;
SELECT loop_cancelled(:'loop_module', 'round values release', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$);
SELECT loop_turns(:'loop_module', 'level values', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$) > 1 AS turns;
SELECT loop_cancelled(:'loop_module', 'level values', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$);
SELECT loop_turns(:'loop_module', 'level chunks', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$) > 0 AS turns;
SELECT loop_cancelled(:'loop_module', 'level chunks', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$);
SET work_mem = '1MB';
SELECT loop_turns(:'loop_module', 'value check', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$) > 1 AS turns;
SELECT loop_cancelled(:'loop_module', 'value check', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$);
SET work_mem = '64kB';
SELECT loop_turns(:'loop_module', 'partition visit', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$) > 1 AS turns;
SELECT loop_cancelled(:'loop_module', 'partition visit', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$);
SET work_mem = '256kB';
-- With workers that take the build and the rounds, and no leader: one
-- cancelled in its load of a round, or in its link of a table that fits
-- in memory, where each worker links the chunks it built, fails the
-- query, and the others, at the barrier or past it, end with it.
RESET max_parallel_workers;
SET parallel_leader_participation = off;
SELECT workers_launched($$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$) AS workers;
SELECT loop_cancelled_everywhere(:'loop_module', 'load', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$);
SET work_mem = '1MB';
SELECT workers_launched($$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$) AS workers;
SELECT loop_cancelled_everywhere(:'loop_module', 'link', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$);
RESET parallel_leader_participation;
RESET tessera.scan_worker_page_cost;
RESET tessera.scan_parallel_setup_cost;
RESET min_parallel_table_scan_size;
RESET parallel_tuple_cost;
RESET parallel_setup_cost;
RESET max_parallel_workers;
SET max_parallel_workers_per_gather = 0;

-- The grouping, by hash: its first split; the links of the partitions
-- kept in memory into the table it goes on with; the eviction of a
-- partition, chunk by chunk to disk; the chunks in memory of the
-- partitions with records on disk, written as a level is given out; and
-- the links of a partition wholly in memory as it is given out.
SET enable_sort = off;
SET work_mem = '512kB';
SELECT loop_turns(:'loop_module', 'group split', $$SELECT count(*), sum(s) FROM (SELECT k, sum(k) AS s FROM loop_outer GROUP BY k) AS q$$) > 1 AS turns;
SELECT loop_cancelled(:'loop_module', 'group split', $$SELECT count(*), sum(s) FROM (SELECT k, sum(k) AS s FROM loop_outer GROUP BY k) AS q$$);
SET work_mem = '128kB';
SELECT loop_turns(:'loop_module', 'group link', $$SELECT count(*), sum(s) FROM (SELECT k, sum(k) AS s FROM loop_outer GROUP BY k) AS q$$) > 1 AS turns;
SELECT loop_cancelled(:'loop_module', 'group link', $$SELECT count(*), sum(s) FROM (SELECT k, sum(k) AS s FROM loop_outer GROUP BY k) AS q$$);
SET work_mem = '64kB';
SELECT loop_turns(:'loop_module', 'evict', $$SELECT count(*), sum(s) FROM (SELECT k, sum(k) AS s FROM loop_outer GROUP BY k) AS q$$) > 1 AS turns;
SELECT loop_cancelled(:'loop_module', 'evict', $$SELECT count(*), sum(s) FROM (SELECT k, sum(k) AS s FROM loop_outer GROUP BY k) AS q$$);
SET work_mem = '256kB';
SELECT loop_turns(:'loop_module', 'flush', $$SELECT count(*), sum(s) FROM (SELECT k, sum(k) AS s FROM loop_outer GROUP BY k) AS q$$) > 1 AS turns;
SELECT loop_cancelled(:'loop_module', 'flush', $$SELECT count(*), sum(s) FROM (SELECT k, sum(k) AS s FROM loop_outer GROUP BY k) AS q$$);
SET work_mem = '4MB';
SELECT loop_turns(:'loop_module', 'merge link', $$SELECT count(*), sum(s) FROM (SELECT k, sum(k) AS s FROM loop_groups GROUP BY k) AS q$$) > 1 AS turns;
SELECT loop_cancelled(:'loop_module', 'merge link', $$SELECT count(*), sum(s) FROM (SELECT k, sum(k) AS s FROM loop_groups GROUP BY k) AS q$$);
-- The set of a spill: the steps of its finish, and the lists of its
-- partitions written there a portion of 4096 entries at a time, which
-- needs a list longer than a portion, here a grouping of a million
-- groups; and the open of a partition's list, a page at a time.
SET work_mem = '64kB';
SELECT loop_turns(:'loop_module', 'spill finish', $$SELECT count(*), sum(s) FROM (SELECT k, sum(k) AS s FROM loop_groups GROUP BY k) AS q$$) > 1 AS turns;
SELECT loop_cancelled(:'loop_module', 'spill finish', $$SELECT count(*), sum(s) FROM (SELECT k, sum(k) AS s FROM loop_groups GROUP BY k) AS q$$);
CREATE TABLE loop_lists (k int) WITH (autovacuum_enabled = off);
INSERT INTO loop_lists SELECT i FROM generate_series(1, 1000000) AS i;
ANALYZE loop_lists;
SELECT loop_turns(:'loop_module', 'spill list', $$SELECT count(*), sum(s) FROM (SELECT k, sum(k) AS s FROM loop_lists GROUP BY k) AS q$$) > 1 AS turns;
SELECT loop_cancelled(:'loop_module', 'spill list', $$SELECT count(*), sum(s) FROM (SELECT k, sum(k) AS s FROM loop_lists GROUP BY k) AS q$$);
DROP TABLE loop_lists;
SELECT loop_turns(:'loop_module', 'spill open', $$SELECT count(*), sum(s) FROM (SELECT k, sum(k) AS s FROM loop_groups GROUP BY k) AS q$$) > 1 AS turns;
SELECT loop_cancelled(:'loop_module', 'spill open', $$SELECT count(*), sum(s) FROM (SELECT k, sum(k) AS s FROM loop_groups GROUP BY k) AS q$$);

RESET enable_sort;

-- A sort: the heap of a top-N made anew when every row beats the rows
-- kept, its references copied and its rows compacted, a turn every 64;
-- the ties of a key whose abbreviations are all equal, one group of
-- every row: the marks of the groups' starts, the scan for a group's
-- end, the gathering of its values and the copy back of its references;
-- and the runs of an external sort, their rows counted as their merge
-- ends and their files freed with the node.
SET work_mem = '4MB';
SELECT loop_turns(:'loop_module', 'top copy', $$SELECT k FROM loop_groups ORDER BY k DESC LIMIT 1000$$) > 1 AS turns;
SELECT loop_cancelled(:'loop_module', 'top copy', $$SELECT k FROM loop_groups ORDER BY k DESC LIMIT 1000$$);
SELECT loop_turns(:'loop_module', 'top compaction', $$SELECT k FROM loop_groups ORDER BY k DESC LIMIT 1000$$) > 1 AS turns;
SELECT loop_cancelled(:'loop_module', 'top compaction', $$SELECT k FROM loop_groups ORDER BY k DESC LIMIT 1000$$);
SELECT loop_turns(:'loop_module', 'tie marks', $$SELECT t FROM loop_inner ORDER BY t OFFSET 19999$$) > 1 AS turns;
SELECT loop_cancelled(:'loop_module', 'tie marks', $$SELECT t FROM loop_inner ORDER BY t OFFSET 19999$$);
SELECT loop_turns(:'loop_module', 'tie scan', $$SELECT t FROM loop_inner ORDER BY t OFFSET 19999$$) > 1 AS turns;
SELECT loop_cancelled(:'loop_module', 'tie scan', $$SELECT t FROM loop_inner ORDER BY t OFFSET 19999$$);
SELECT loop_turns(:'loop_module', 'tie values', $$SELECT t FROM loop_inner ORDER BY t OFFSET 19999$$) > 1 AS turns;
SELECT loop_cancelled(:'loop_module', 'tie values', $$SELECT t FROM loop_inner ORDER BY t OFFSET 19999$$);
SELECT loop_turns(:'loop_module', 'tie refs', $$SELECT t FROM loop_inner ORDER BY t OFFSET 19999$$) > 1 AS turns;
SELECT loop_cancelled(:'loop_module', 'tie refs', $$SELECT t FROM loop_inner ORDER BY t OFFSET 19999$$);
SET work_mem = '64kB';
SELECT loop_turns(:'loop_module', 'run rows', $$SELECT k FROM loop_groups ORDER BY k OFFSET 199999$$) > 1 AS turns;
SELECT loop_cancelled(:'loop_module', 'run rows', $$SELECT k FROM loop_groups ORDER BY k OFFSET 199999$$);
SELECT loop_turns(:'loop_module', 'run free', $$SELECT k FROM loop_groups ORDER BY k OFFSET 199999$$) > 1 AS turns;
SELECT loop_cancelled(:'loop_module', 'run free', $$SELECT k FROM loop_groups ORDER BY k OFFSET 199999$$);
-- The steps of the merge of the runs, a pass after another.
SELECT loop_turns(:'loop_module', 'merge steps', $$SELECT k FROM loop_groups ORDER BY k OFFSET 199999$$) > 1 AS turns;
SELECT loop_cancelled(:'loop_module', 'merge steps', $$SELECT k FROM loop_groups ORDER BY k OFFSET 199999$$);

-- The set of an IN condition over a constant array of 100,000 elements
-- that has no small limit: the copy of its elements into the set's keys
-- and the removal of their repeats, a turn every 1024 elements; and the
-- same array's values for a Parquet scan's clause, copied and cleared of
-- their repeats as the scan starts.
RESET work_mem;
SELECT array_agg(i % 50000) AS elements FROM generate_series(1, 100000) AS i \gset
SELECT loop_turns(:'loop_module', 'set keys', format($$SELECT count(*) FROM loop_groups WHERE k = ANY (%L::int[])$$, :'elements')) > 1 AS turns;
SELECT loop_cancelled(:'loop_module', 'set keys', format($$SELECT count(*) FROM loop_groups WHERE k = ANY (%L::int[])$$, :'elements'));
SELECT loop_turns(:'loop_module', 'set repeats', format($$SELECT count(*) FROM loop_groups WHERE k = ANY (%L::int[])$$, :'elements')) > 1 AS turns;
SELECT loop_cancelled(:'loop_module', 'set repeats', format($$SELECT count(*) FROM loop_groups WHERE k = ANY (%L::int[])$$, :'elements'));
CREATE EXTENSION tessera_parquet;
\set parquet_test :libdir '/tessera_parquet_test' :dlsuffix
CREATE FUNCTION parquet_test_write(text, text) RETURNS void
    AS :'parquet_test', 'tessera_parquet_test_write' LANGUAGE C STRICT;
\getenv abs_builddir PG_ABS_BUILDDIR
\set loop_file :abs_builddir '/results/parquet_files/loops.parquet'
SELECT parquet_test_write(:'loop_file',
    '{"group_rows": 1000, "columns": [{"name": "i", "type": "int64", "range": 100000}]}');
CREATE SERVER loop_pq FOREIGN DATA WRAPPER tessera_parquet;
CREATE FOREIGN TABLE loop_parquet (i bigint) SERVER loop_pq OPTIONS (files :'loop_file');
SELECT loop_turns(:'loop_module', 'in values', format($$SELECT count(*) FROM loop_parquet WHERE i = ANY (%L::bigint[])$$, :'elements')) > 1 AS turns;
SELECT loop_cancelled(:'loop_module', 'in values', format($$SELECT count(*) FROM loop_parquet WHERE i = ANY (%L::bigint[])$$, :'elements'));
SELECT loop_turns(:'loop_module', 'in repeats', format($$SELECT count(*) FROM loop_parquet WHERE i = ANY (%L::bigint[])$$, :'elements')) > 1 AS turns;
SELECT loop_cancelled(:'loop_module', 'in repeats', format($$SELECT count(*) FROM loop_parquet WHERE i = ANY (%L::bigint[])$$, :'elements'));
DROP FOREIGN TABLE loop_parquet;
DROP SERVER loop_pq;
DROP FUNCTION parquet_test_write(text, text);
DROP EXTENSION tessera_parquet;

-- The loops whose check had no name: a join's rounds, its build over
-- the chunks read back, the blocks of a partition read back and the
-- steps of its machine, the outer rows read back; a grouping's output
-- that HAVING rejects, its machine, the blocks it merges and splits, the
-- chunks of a level below that it merges in, which a split of every
-- partition read back makes, and the windows of rows a generic
-- grouping reads back; a sort's input, the runs it writes and merges,
-- and its groups of ties; a shared join's sending of its partitions,
-- the files of a round, and a worker's sending of its batches to the
-- gathering. Each is cancelled at its first turn.
SET work_mem = '64kB';
SELECT loop, loop_cancelled(:'loop_module', loop, $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$)
FROM unnest(ARRAY['build chunks', 'next round', 'output rounds', 'part blocks',
    'join steps', 'outer back']) AS loop;
SELECT loop, loop_cancelled(:'loop_module', loop, $$SELECT count(*) FROM loop_outer o WHERE EXISTS (SELECT FROM loop_inner i WHERE i.k = o.k AND i.t <> o.t)$$)
FROM unnest(ARRAY['match batches', 'match rounds']) AS loop;
SET enable_sort = off;
SELECT loop, loop_cancelled(:'loop_module', loop, $$SELECT count(*), sum(s) FROM (SELECT k, sum(k) AS s FROM loop_groups GROUP BY k) AS q$$)
FROM unnest(ARRAY['group output', 'group steps', 'merge blocks', 'split blocks']) AS loop;
SELECT loop_cancelled(:'loop_module', 'reader blocks', $$SELECT count(*), sum(s) FROM (SELECT t, sum(k) AS s FROM loop_outer GROUP BY t) AS q$$);
SET tessera.agg_spill_split_room = 0;
SELECT loop_cancelled(:'loop_module', 'merge combine', $$SELECT count(*), sum(s) FROM (SELECT k, sum(k) AS s FROM loop_groups GROUP BY k) AS q$$);
RESET tessera.agg_spill_split_room;
RESET enable_sort;
SELECT loop, loop_cancelled(:'loop_module', loop, $$SELECT k FROM loop_groups ORDER BY k OFFSET 199999$$)
FROM unnest(ARRAY['sort input', 'run write', 'merge rows']) AS loop;
RESET work_mem;
SELECT loop_cancelled(:'loop_module', 'tie groups', $$SELECT t FROM loop_inner ORDER BY t OFFSET 19999$$);
SET work_mem = '256kB';
SET max_parallel_workers_per_gather = 2;
SET max_parallel_workers = 0;
SET parallel_setup_cost = 0;
SET parallel_tuple_cost = 0;
SET min_parallel_table_scan_size = 0;
SET tessera.scan_parallel_setup_cost = 0;
SET tessera.scan_worker_page_cost = 0;
SELECT loop_cancelled(:'loop_module', 'shared send', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$);
RESET max_parallel_workers;
SET parallel_leader_participation = off;
SELECT loop_cancelled_everywhere(:'loop_module', 'round files', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$);
RESET work_mem;
SELECT loop_cancelled_everywhere(:'loop_module', 'gather send', $$SELECT count(*), sum(k) FROM loop_groups$$);
RESET parallel_leader_participation;
RESET tessera.scan_worker_page_cost;
RESET tessera.scan_parallel_setup_cost;
RESET min_parallel_table_scan_size;
RESET parallel_tuple_cost;
RESET parallel_setup_cost;
SET max_parallel_workers_per_gather = 0;

-- The planner's walk over the common values of a join's inner key, the
-- bounds by which it expects the join to prune the partitions of its
-- outer side; the statistics hold no more than their target only when
-- ANALYZE made them. And an index-only scan's candidates, which a lossy
-- index's recheck may refuse, so that the batch's 64 rows bound them not.
CREATE TABLE loop_parts (k int, v int) PARTITION BY RANGE (k);
CREATE TABLE loop_parts_1 PARTITION OF loop_parts FOR VALUES FROM (0) TO (1000);
CREATE TABLE loop_parts_2 PARTITION OF loop_parts FOR VALUES FROM (1000) TO (2000);
INSERT INTO loop_parts SELECT i % 2000, i FROM generate_series(1, 20000) AS i;
CREATE TABLE loop_keys (k int) WITH (autovacuum_enabled = off);
INSERT INTO loop_keys SELECT i % 10 FROM generate_series(1, 1000) AS i;
ANALYZE loop_parts, loop_keys;
SELECT loop_turns(:'loop_module', 'mcv bounds', $$EXPLAIN (COSTS OFF) SELECT count(*) FROM loop_parts p JOIN loop_keys k ON p.k = k.k$$) > 1 AS turns;
SELECT loop_cancelled(:'loop_module', 'mcv bounds', $$EXPLAIN (COSTS OFF) SELECT count(*) FROM loop_parts p JOIN loop_keys k ON p.k = k.k$$);
CREATE TABLE loop_points AS SELECT point(g % 100, g / 100) AS p FROM generate_series(1, 20000) AS g;
CREATE INDEX loop_points_p ON loop_points USING gist (p);
VACUUM ANALYZE loop_points;
SET tessera.index_min_rows = 0;
SET enable_bitmapscan = off;
EXPLAIN (COSTS OFF) SELECT count(*) FROM loop_points WHERE p <@ circle '((50,100),40)';
SELECT loop_turns(:'loop_module', 'index candidates', $$SELECT count(*) FROM loop_points WHERE p <@ circle '((50,100),40)'$$) > 1 AS turns;
SELECT loop_cancelled(:'loop_module', 'index candidates', $$SELECT count(*) FROM loop_points WHERE p <@ circle '((50,100),40)'$$);
RESET tessera.index_min_rows;
RESET enable_bitmapscan;
DROP TABLE loop_points, loop_keys, loop_parts;

-- spec: regexp-functions/A cancel between the calls of a word
-- The loops of the batch functions of regular expressions, over one batch
-- of 40 addresses, a word, and a compressed value, which the crate
-- leaves and the step unpacks and computes as a column of its one row;
-- each pattern computed first over a table of one row, the setting
-- tessera.regexp_compile_rows at 1, so that the crate computes the rows
-- under test. The turns of the loop "regexp word" a query takes: two for
-- a replacement's find and its write over the word and as many again for
-- the value, one for a filter's or a match's call and one again for the
-- value. A cancel marked at the turn before the word's find ends the query
-- at the turn before its write, which does not run: the crate's count of
-- rows, made after the write, stays. The loop "regexp results", a turn
-- before each row's result: 41 for the replacement and the match, and a
-- cancel marked at the first ending the query at the second. The loop
-- "regexp core row" over the first rows of a pattern of
-- regexp_replace(text, text, text) kept in the cache, which the core's
-- function computes: a turn a row, counted alone, as that function
-- checks for interrupts itself and a cancel could not tell the two. And
-- the loop "regexp unpack", a turn before the compressed value is
-- unpacked, counted apart, and a cancel marked there ending the query at
-- the next turn, of "regexp word" before that value's find, which does
-- not run: the crate's count grows by the word's 40 rows alone.
CREATE TABLE loop_re (u text) WITH (autovacuum_enabled = off);
INSERT INTO loop_re SELECT 'https://www.site' || i || '.ru/path/' || i FROM generate_series(1, 40) AS i;
INSERT INTO loop_re VALUES ('https://www.long.ru/' || repeat('ab', 5000));
CREATE TABLE loop_re_warm AS SELECT 'https://www.warm.ru/x'::text AS u;
ANALYZE loop_re, loop_re_warm;
SELECT count(*) AS compressed FROM loop_re WHERE pg_column_compression(u) IS NOT NULL;
\set kernels_module_test :libdir '/tessera_kernels_module_test' :dlsuffix
CREATE FUNCTION regexp_crate_rows() RETURNS int8
AS :'kernels_module_test', 'tessera_test_kernels_module_regexp_crate_rows'
LANGUAGE C STRICT;
SET tessera.regexp_compile_rows = 1;
SELECT count(*) FROM (SELECT regexp_replace(u, '^https?://(?:www\.)?([^/]+)/.*$', '\1'), count(*)
                      FROM loop_re_warm GROUP BY 1) AS q;
SELECT count(*) FROM loop_re_warm WHERE u ~ '^https?://(www\.)?site[0-9]';
SELECT count(*) FROM (SELECT regexp_match(u, '^https?://(?:www\.)?([^/]+)/'), count(*)
                      FROM loop_re_warm GROUP BY 1) AS q;
EXPLAIN (COSTS OFF) SELECT regexp_replace(u, '^https?://(?:www\.)?([^/]+)/.*$', '\1') AS k, count(*) FROM loop_re GROUP BY 1;
EXPLAIN (COSTS OFF) SELECT count(*) FROM loop_re WHERE u ~ '^https?://(www\.)?site[0-9]';
EXPLAIN (COSTS OFF) SELECT regexp_match(u, '^https?://(?:www\.)?([^/]+)/') AS k, count(*) FROM loop_re GROUP BY 1;
SELECT loop_turns(:'loop_module', 'regexp word', $$SELECT regexp_replace(u, '^https?://(?:www\.)?([^/]+)/.*$', '\1') AS k, count(*) FROM loop_re GROUP BY 1$$) AS replacement_turns;
SELECT loop_turns(:'loop_module', 'regexp word', $$SELECT count(*) FROM loop_re WHERE u ~ '^https?://(www\.)?site[0-9]'$$) AS filter_turns;
SELECT loop_turns(:'loop_module', 'regexp word', $$SELECT regexp_match(u, '^https?://(?:www\.)?([^/]+)/') AS k, count(*) FROM loop_re GROUP BY 1$$) AS match_turns;
SELECT regexp_crate_rows() AS crate_before \gset
SELECT loop_cancelled(:'loop_module', 'regexp word', $$SELECT regexp_replace(u, '^https?://(?:www\.)?([^/]+)/.*$', '\1') AS k, count(*) FROM loop_re GROUP BY 1$$);
SELECT regexp_crate_rows() - :crate_before AS crate_rows;
SELECT loop_turns(:'loop_module', 'regexp results', $$SELECT regexp_replace(u, '^https?://(?:www\.)?([^/]+)/.*$', '\1') AS k, count(*) FROM loop_re GROUP BY 1$$) AS replacement_results;
SELECT loop_turns(:'loop_module', 'regexp results', $$SELECT regexp_match(u, '^https?://(?:www\.)?([^/]+)/') AS k, count(*) FROM loop_re GROUP BY 1$$) AS match_results;
SELECT loop_cancelled(:'loop_module', 'regexp results', $$SELECT regexp_replace(u, '^https?://(?:www\.)?([^/]+)/.*$', '\1') AS k, count(*) FROM loop_re GROUP BY 1$$);
SELECT loop_turns(:'loop_module', 'regexp core row', $$SELECT regexp_replace(u, '^https?://(?:www\.)?([^/]+)/', '<\1>') AS k, count(*) FROM loop_re GROUP BY 1$$) AS core_turns;
SELECT loop_turns(:'loop_module', 'regexp unpack', $$SELECT regexp_replace(u, '^https?://(?:www\.)?([^/]+)/.*$', '\1') AS k, count(*) FROM loop_re GROUP BY 1$$) AS unpack_turns;
SELECT regexp_crate_rows() AS crate_before \gset
SELECT loop_cancelled(:'loop_module', 'regexp unpack', $$SELECT regexp_replace(u, '^https?://(?:www\.)?([^/]+)/.*$', '\1') AS k, count(*) FROM loop_re GROUP BY 1$$);
SELECT regexp_crate_rows() - :crate_before AS crate_rows;
RESET tessera.regexp_compile_rows;
-- spec: regexp-functions/A cancel before a row of the core
-- The loop "regexp core row" over the first rows of a pattern kept in the
-- cache, with tessera.regexp_compile_rows at its default, so that the
-- core's function computes the rows tested: regexp_replace(u, 'x', '-',
-- 2147483647), whose start is past every string, so that its function
-- turns the whole string into characters of 4 bytes and returns it
-- unchanged, checking nothing. The same statement first runs to its end,
-- a turn a row, which warms PostgreSQL's own cache of compiled patterns in
-- this backend with the same pattern, flags and collation, as its
-- compiling of a pattern not in that cache checks for interrupts; then a
-- cancel marked at the first row's turn ends the query at the second's,
-- which only Tessera's check can do there.
EXPLAIN (COSTS OFF) SELECT regexp_replace(u, 'x', '-', 2147483647) AS k, count(*) FROM loop_re GROUP BY 1;
SELECT loop_turns(:'loop_module', 'regexp core row', $$SELECT regexp_replace(u, 'x', '-', 2147483647) AS k, count(*) FROM loop_re GROUP BY 1$$) AS core_turns;
SELECT loop_cancelled(:'loop_module', 'regexp core row', $$SELECT regexp_replace(u, 'x', '-', 2147483647) AS k, count(*) FROM loop_re GROUP BY 1$$);
DROP FUNCTION regexp_crate_rows();
DROP TABLE loop_re, loop_re_warm;

-- The passes in pieces over a whole table, each in memory: the regrowth
-- of a grouping's index, the planner expecting few groups of a table
-- analyzed before it was filled, and of a DISTINCT set's; the clearing of
-- a sort's key, whose abbreviated values under an ICU collation tell no
-- row apart; a join's Bloom filter, wanted at once at a ratio of 1; and
-- the shared filter of a parallel join, with no worker started, so that
-- the leader claims and builds it.
SET work_mem = '64MB';
CREATE TABLE loop_unknown (k int, v int) WITH (autovacuum_enabled = off);
ANALYZE loop_unknown;
INSERT INTO loop_unknown SELECT g, g % 7 FROM generate_series(1, 200000) AS g;
SELECT pieces_cases(:'loop_module', 'regrow', $$SELECT count(*), sum(s) FROM (SELECT k % 100000 AS g, sum(v) AS s FROM loop_unknown GROUP BY k % 100000) AS q$$);
CREATE TABLE loop_dset AS SELECT 0 AS g, i AS v FROM generate_series(1, 20000) AS i;
ANALYZE loop_dset;
SELECT pieces_cases(:'loop_module', 'distinct regrow', $$SELECT g, count(DISTINCT v) FROM loop_dset GROUP BY g$$);
CREATE TABLE loop_prefix AS
SELECT 'customer#' || lpad((i * 7919 % 3000)::text, 9, '0') AS p, i AS v
FROM generate_series(1, 3000) AS i;
ANALYZE loop_prefix;
SELECT pieces_cases(:'loop_module', 'clear key', $$SELECT md5(string_agg(v::text, ',')) FROM (SELECT v FROM loop_prefix ORDER BY p COLLATE "und-x-icu", v OFFSET 0) AS s$$);
SET tessera.join_bloom_ratio = 1;
SELECT pieces_cases(:'loop_module', 'bloom', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$);
SET max_parallel_workers_per_gather = 2;
SET max_parallel_workers = 0;
SET parallel_setup_cost = 0;
SET parallel_tuple_cost = 0;
SET min_parallel_table_scan_size = 0;
SET tessera.scan_parallel_setup_cost = 0;
SET tessera.scan_worker_page_cost = 0;
SELECT pieces_cases(:'loop_module', 'shared bloom', $$SELECT count(*), sum(length(i.t)), sum(length(o.t)) FROM loop_outer o JOIN loop_inner i ON o.k = i.k$$);
RESET tessera.scan_worker_page_cost;
RESET tessera.scan_parallel_setup_cost;
RESET min_parallel_table_scan_size;
RESET parallel_tuple_cost;
RESET parallel_setup_cost;
RESET max_parallel_workers;
RESET tessera.join_bloom_ratio;
DROP TABLE loop_prefix, loop_dset, loop_unknown;

RESET work_mem;
RESET max_parallel_workers_per_gather;
DROP TABLE loop_skew, loop_groups, loop_outer, loop_inner;
DROP FUNCTION pieces_cases(text, text, text);
DROP FUNCTION workers_launched(text), loop_cancelled_everywhere(text, text, text),
    loop_flagged(text, text, text), loop_cancelled(text, text, text, integer, boolean),
    loop_turns(text, text, text);
DROP FUNCTION interrupt_loop(text, text, integer, boolean, boolean), interrupt_turns();
DROP FUNCTION tessera_test_spill_injection();
DROP EXTENSION tessera;

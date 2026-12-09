-- The regexp family: regexp_replace(text, text, text) with a pattern and
-- a replacement that are not columns, over URLs as ClickBench's Referer
-- and short strings; one case of 40 patterns that take turns, given by
-- the outer side of a nested loop; regexp_replace with the flag g, a
-- start and N; filters by ~, !~ and regexp_like;
-- regexp_match, a piece of it and substring by a pattern as a grouping's
-- key; matching without regard to case by ~* and the flag i, each case
-- beside a twin: read with case, or under another collation or pattern;
-- classes of characters, \d, \s, \w and named classes, each case naming
-- its collation, as a class's characters follow it, beside a twin: the
-- same characters written out, or the same case under "C"; constraints,
-- ^ and $ beside a | or in a group, \A and \Z and the bounds of a word,
-- each case naming its collation but regexp_q29_az, beside a twin: the
-- same work by patterns the crate takes, or the same case under "C"; and
-- guards whose pattern the crate pg-regex refuses, or whose flags Tessera
-- leaves to the core, which the core's function computes in every mode.
-- A ratio below one is the win. A whole run at the default repetitions
-- passes five minutes: a count runs the family by groups of cases (CASES
-- of run.sh), each within five minutes, and a whole run needs fewer
-- repetitions.
\set ON_ERROR_STOP on
\if :{?repetitions}
\else
\set repetitions 31
\endif
\if :{?workers}
\else
\set workers 0
\endif
SET jit = off;
-- Parallel workers per Gather, for both modes; none unless asked for.
SET max_parallel_workers_per_gather = :workers;

-- The family's own table, made once: 200 000 rows, few enough that a
-- run of a group of cases where the core's function computes every row
-- fits in five minutes, of a URL u of 60 to 100 bytes, 73 on average,
-- http or https, with www. or without, a host of 5 003, a path of three
-- words and a hash; and a string x of 8 to 16 characters, digits among
-- letters.
CREATE TABLE IF NOT EXISTS bench_regexp AS
SELECT left(CASE WHEN g % 3 = 0 THEN 'http://' ELSE 'https://' END ||
            CASE WHEN g % 4 = 0 THEN '' ELSE 'www.' END ||
            'site' || g % 5003 || '.ru' ||
            '/' || w[1 + abs(hashint8(g::bigint * 16 + 13)) % 20] ||
            '/' || w[1 + abs(hashint8(g::bigint * 16 + 14)) % 20] ||
            '-' || w[1 + abs(hashint8(g::bigint * 16 + 15)) % 20] ||
            '/' || md5(g::text) || '.html', 60 + g % 41) AS u,
       left(md5((g * 31)::text), 8 + g % 9) AS x
FROM generate_series(1, 200000) AS g,
     LATERAL (SELECT ARRAY['news', 'search', 'catalog', 'photo', 'video', 'forum',
                           'blog', 'shop', 'cart', 'item', 'user', 'profile',
                           'mail', 'maps', 'music', 'games', 'sport', 'auto',
                           'travel', 'weather'] AS w) AS words;
VACUUM (ANALYZE) bench_regexp;

-- The inner side of the case of patterns that take turns: 128 rows; and
-- its outer side, 40 patterns, each twenty times, in turns.
CREATE TABLE IF NOT EXISTS bench_regexp_turn_rows AS
SELECT u FROM bench_regexp ORDER BY u LIMIT 128;
CREATE TABLE IF NOT EXISTS bench_regexp_turns AS
SELECT turn * 40 + n AS place,
       '^https?://(?:www\.)?site' || n || '([0-9]*)\.ru/' AS pattern
FROM generate_series(0, 19) AS turn, generate_series(1, 40) AS n;
VACUUM (ANALYZE) bench_regexp_turn_rows, bench_regexp_turns;

-- The table of the cases beyond ASCII, made once: bench_regexp's URLs
-- with the host's site written in turn as ſite, Site, SITE and site, so
-- that letters whose cases differ in length in UTF-8 occur and match. No
-- word of the paths and no hash holds site, so the host alone changes.
CREATE TABLE IF NOT EXISTS bench_regexp_cases AS
SELECT replace(u, 'site', (ARRAY['ſite', 'Site', 'SITE', 'site'])[1 + (n - 1) % 4]) AS v
FROM (SELECT u, row_number() OVER (ORDER BY u COLLATE "C", x COLLATE "C") AS n
      FROM bench_regexp) AS r;
VACUUM (ANALYZE) bench_regexp_cases;

-- The tables of the cases of classes, made once. bench_regexp's URLs
-- with each / written as two spaces and each - as three, so that runs of
-- white space occur, some five a string; no tab, so that \copy writes
-- the strings as they are, with no escape.
CREATE TABLE IF NOT EXISTS bench_regexp_spaces AS
SELECT replace(replace(u, '/', '  '), '-', '   ') AS w FROM bench_regexp;
-- Strings of five to eight words, each a word of Latin with accents,
-- Greek, Cyrillic, Arabic, Devanagari or Han, or one time in six a
-- number in the digits of one of five scripts, between spaces and signs,
-- one string in four led by a sign, so that a walk under a collation of
-- Unicode visits the states of its classes; no tab and no backslash, so
-- that \copy writes the strings as they are.
CREATE TABLE IF NOT EXISTS bench_regexp_scripts AS
SELECT (CASE WHEN g % 4 = 0 THEN l[1 + g / 4 % 4] ELSE '' END) ||
       (SELECT string_agg(CASE WHEN h % 6 = 0
                               THEN translate((h / 9000 % 100000)::text, '0123456789',
                                              d[1 + h / 180 % 5])
                               ELSE w[1 + h / 6 % 30] END ||
                          CASE WHEN i < n THEN p[1 + h / 900 % 10] ELSE '' END,
                          '' ORDER BY i)
        FROM generate_series(1, n) AS i,
             LATERAL (SELECT abs(hashint8(g::bigint * 16 + i)::bigint) AS h) AS hashes) AS s
FROM generate_series(1, 200000) AS g,
     LATERAL (SELECT 5 + g % 4 AS n) AS words,
     LATERAL (SELECT ARRAY['café', 'naïve', 'façade', 'señor', 'Zürich', 'crème',
                           'λόγος', 'Ελλάδα', 'θάλασσα', 'φως', 'ήλιος',
                           'привет', 'Москва', 'слово', 'ёжик', 'Україна',
                           'مرحبا', 'كتاب', 'سلام', 'العربية', 'مدينة',
                           'नमस्ते', 'भारत', 'हिन्दी', 'संस्कृत',
                           '中文', '漢字', '北京', '東京', '日本語'] AS w,
                     ARRAY['0123456789', '٠١٢٣٤٥٦٧٨٩', '०१२३४५६७८९', '০১২৩৪৫৬৭৮৯',
                           '０１２３４５６７８９'] AS d,
                     ARRAY[' ', ', ', ' — ', '; ', ': ', ' «', '» ', '. ', ' - ', '! '] AS p,
                     ARRAY['«', '(', '¿', '— '] AS l) AS lists;
VACUUM (ANALYZE) bench_regexp_spaces, bench_regexp_scripts;

-- The table of the cases of constraints, made once: bench_regexp's x as
-- p and its URL u as v, each with none to three spaces before it and
-- none to three after, by its row's number, so that 15 strings in 16
-- have a run to trim; no tab, so that \copy writes the strings as they
-- are.
CREATE TABLE IF NOT EXISTS bench_regexp_padded AS
SELECT repeat(' ', (n % 4)::int) || x || repeat(' ', (n / 4 % 4)::int) AS p,
       repeat(' ', (n % 4)::int) || u || repeat(' ', (n / 4 % 4)::int) AS v
FROM (SELECT u, x, row_number() OVER (ORDER BY u COLLATE "C", x COLLATE "C") AS n
      FROM bench_regexp) AS r;
VACUUM (ANALYZE) bench_regexp_padded;

\ir reading.sql

/*
 * A prepared statement without parameters is planned at its first
 * execution and cached, so the mode set here decides its plan for good:
 * every statement is prepared twice, once per mode.
 */
CREATE FUNCTION pg_temp.measure(test_name text, mode text,
                                statement_name text, repetitions integer)
RETURNS void
LANGUAGE plpgsql
AS $function$
BEGIN
    PERFORM set_config('tessera.enable', mode, false);
    FOR warmup IN 1..5 LOOP
        PERFORM pg_temp.reading(format('EXECUTE %I', statement_name));
    END LOOP;
    FOR sample IN 1..repetitions LOOP
        INSERT INTO timings
        VALUES (test_name, mode, sample,
                pg_temp.reading(format('EXECUTE %I', statement_name)));
    END LOOP;
END
$function$;

CREATE FUNCTION pg_temp.measure_pair(test_name text, sql text,
                                     repetitions integer)
RETURNS void
LANGUAGE plpgsql
AS $function$
BEGIN
    EXECUTE format('PREPARE on_%I AS %s', test_name, sql);
    EXECUTE format('PREPARE off_%I AS %s', test_name, sql);
    -- run.sh measure with CASES: only the cases it matches are timed.
    IF test_name !~ coalesce(nullif(current_setting('bench.cases', true), ''), '.') THEN
        RETURN;
    END IF;
    PERFORM pg_temp.measure(test_name, 'on', 'on_' || test_name, repetitions);
    PERFORM pg_temp.measure(test_name, 'off', 'off_' || test_name, repetitions);
END
$function$;

-- ClickBench's query 29's key: the host of each URL by \1, grouped.
SELECT pg_temp.measure_pair('regexp_q29',
    $q$SELECT count(*) FROM (SELECT regexp_replace(u, '^https?://(?:www\.)?([^/]+)/.*$', '\1') AS k,
                                    count(*)
                             FROM bench_regexp GROUP BY 1) AS g$q$, :repetitions);
-- The host and the scheme by \1, without a tail, in an output.
SELECT pg_temp.measure_pair('regexp_host',
    $q$SELECT max(regexp_replace(u, '^https?://([^/]+)', '\1')) FROM bench_regexp$q$, :repetitions);
-- Digits without a literal over the short strings; under "C", as its
-- twin regexp_class_digits.
SELECT pg_temp.measure_pair('regexp_digits',
    $q$SELECT max(regexp_replace(x COLLATE "C", '[0-9]+', '#')) FROM bench_regexp$q$, :repetitions);
-- 40 patterns that take turns, each over the inner side's 128 rows a
-- turn, given by the outer side as a parameter of the inner.
SELECT pg_temp.measure_pair('regexp_turns',
    $q$SELECT sum((SELECT count(*) FROM bench_regexp_turn_rows AS r
                   WHERE regexp_replace(r.u, t.pattern, '\1') <> r.u))
       FROM (SELECT pattern FROM bench_regexp_turns ORDER BY place) AS t$q$, :repetitions);
-- A guard: the director ***:, which says the rest is an advanced
-- expression, as it is by default, so the core reads [0-9]+ and does its
-- work; the crate refuses a director and no entry of the roadmap takes
-- one, so the core's function computes it in every mode. It held \d+
-- before the crate took classes.
SELECT pg_temp.measure_pair('guard_refused',
    $q$SELECT max(regexp_replace(x, '***:[0-9]+', '#')) FROM bench_regexp$q$, :repetitions);
-- The forms of regexp_replace. The flag g: digits without a literal
-- over the short strings, several matches a string.
SELECT pg_temp.measure_pair('regexp_g_digits',
    $q$SELECT max(regexp_replace(x, '[0-9]+', '#', 'g')) FROM bench_regexp$q$, :repetitions);
-- g over the URLs: each run of what is not a small letter, a dozen
-- matches and more a string; under "C", as its twin regexp_ci_g_path,
-- so that both take max by the same comparison.
SELECT pg_temp.measure_pair('regexp_g_path',
    $q$SELECT max(regexp_replace(u COLLATE "C", '[^a-z]+', ' ', 'g')) FROM bench_regexp$q$, :repetitions);
-- g by a literal that one URL in twenty holds, so that most strings are
-- searched for nothing.
SELECT pg_temp.measure_pair('regexp_g_word',
    $q$SELECT max(regexp_replace(u, '/photo/', '/p/', 'g')) FROM bench_regexp$q$, :repetitions);
-- A start: the first word from the ninth character, the first after
-- https://.
SELECT pg_temp.measure_pair('regexp_start',
    $q$SELECT max(regexp_replace(u, '[a-z]+', 'w', 9)) FROM bench_regexp$q$, :repetitions);
-- N: the second run of digits.
SELECT pg_temp.measure_pair('regexp_nth',
    $q$SELECT max(regexp_replace(u, '[0-9]+', '#', 1, 2)) FROM bench_regexp$q$, :repetitions);
-- A guard of flags: g with x, the expanded syntax, a letter Tessera
-- leaves to the core under every collation, so the core's function
-- computes it in every mode. x reads [0-9]+ alike: it holds no space.
SELECT pg_temp.measure_pair('guard_flags_refused',
    $q$SELECT max(regexp_replace(x, '[0-9]+', '#', 'gx')) FROM bench_regexp$q$, :repetitions);
-- Filters, each counting the rows it keeps. The host by ^ and a literal
-- start, some 2 per cent of the rows kept.
SELECT pg_temp.measure_pair('regexp_filter_host',
    $q$SELECT count(*) FROM bench_regexp
       WHERE u ~ '^https?://(?:www\.)?site1[0-9]{2}\.ru/'$q$, :repetitions);
-- The same with (www\.)?, a quantified group that captures.
SELECT pg_temp.measure_pair('regexp_filter_capture',
    $q$SELECT count(*) FROM bench_regexp
       WHERE u ~ '^https?://(www\.)?site1[0-9]{2}\.ru/'$q$, :repetitions);
-- A word of the path, without an anchor, some 10 per cent kept; under
-- "C", as its twin regexp_ci_filter_path, so that the two differ by case
-- alone, as regexp_like_q29, regexp_g_path and regexp_match_piece do.
SELECT pg_temp.measure_pair('regexp_filter_path',
    $q$SELECT count(*) FROM bench_regexp WHERE u COLLATE "C" ~ '/(?:photo|video)/'$q$, :repetitions);
-- Three digits running, without a literal, negated, over the short
-- strings; under "C", as its twin regexp_class_not_digits.
SELECT pg_temp.measure_pair('regexp_filter_not_digits',
    $q$SELECT count(*) FROM bench_regexp WHERE x COLLATE "C" !~ '[0-9]{3}'$q$, :repetitions);
-- regexp_like by query 29's pattern, which keeps every row; under "C",
-- as its twin regexp_ci_like_q29.
SELECT pg_temp.measure_pair('regexp_like_q29',
    $q$SELECT count(*) FROM bench_regexp
       WHERE regexp_like(u COLLATE "C", '^https?://(?:www\.)?([^/]+)/.*$')$q$, :repetitions);
-- Matches as a grouping's key, as query 29's key is grouped: the array
-- of the scheme and the first word of the path, a walk over the host
-- between them, 40 groups, so that neither side spills.
SELECT pg_temp.measure_pair('regexp_match_host',
    $q$SELECT count(*) FROM (SELECT regexp_match(u, '^(https?)://(?:www\.)?[^/]+/([a-z]+)') AS k,
                                    count(*)
                             FROM bench_regexp GROUP BY 1) AS g$q$, :repetitions);
-- Piece 2 of the same, the first word of the path; under "C", as its
-- twin regexp_ci_match_piece.
SELECT pg_temp.measure_pair('regexp_match_piece',
    $q$SELECT count(*) FROM (SELECT (regexp_match(u COLLATE "C", '^(https?)://(?:www\.)?[^/]+/([a-z]+)'))[2] AS k,
                                    count(*)
                             FROM bench_regexp GROUP BY 1) AS g$q$, :repetitions);
-- The host by substring.
SELECT pg_temp.measure_pair('regexp_substring_host',
    $q$SELECT count(*) FROM (SELECT substring(u FROM '^https?://(?:www\.)?([^/]+)/') AS k,
                                    count(*)
                             FROM bench_regexp GROUP BY 1) AS g$q$, :repetitions);
-- A guard of a filter: the director ***: before [0-9]{3}, which the
-- crate refuses, so the core's function computes it in every mode, as
-- guard_refused. It held \d{3} before the crate took classes.
SELECT pg_temp.measure_pair('guard_filter_refused',
    $q$SELECT count(*) FROM bench_regexp WHERE x ~ '***:[0-9]{3}'$q$, :repetitions);
-- Without regard to case, each case naming its collation, as the cases
-- of a letter follow it, beside a twin: read with case, or under another
-- collation or pattern. A word of the path by ~* under "C", the twin
-- regexp_filter_path.
SELECT pg_temp.measure_pair('regexp_ci_filter_path',
    $q$SELECT count(*) FROM bench_regexp WHERE u COLLATE "C" ~* '/(?:PHOTO|VIDEO)/'$q$, :repetitions);
-- regexp_like with i by query 29's pattern, the twin regexp_like_q29.
SELECT pg_temp.measure_pair('regexp_ci_like_q29',
    $q$SELECT count(*) FROM bench_regexp
       WHERE regexp_like(u COLLATE "C", '^HTTPS?://(?:WWW\.)?([^/]+)/.*$', 'i')$q$, :repetitions);
-- gi: each run of what is not a letter, the twin regexp_g_path.
SELECT pg_temp.measure_pair('regexp_ci_g_path',
    $q$SELECT max(regexp_replace(u COLLATE "C", '[^A-Z]+', ' ', 'gi')) FROM bench_regexp$q$, :repetitions);
-- Piece 2 of regexp_match with i, the twin regexp_match_piece.
SELECT pg_temp.measure_pair('regexp_ci_match_piece',
    $q$SELECT count(*) FROM (SELECT (regexp_match(u COLLATE "C", '^(HTTPS?)://(?:WWW\.)?[^/]+/([A-Z]+)', 'i'))[2] AS k,
                                    count(*)
                             FROM bench_regexp GROUP BY 1) AS g$q$, :repetitions);
-- A literal of five letters, 32 literals to search once folded; and its
-- twin regexp_word, one literal.
SELECT pg_temp.measure_pair('regexp_ci_word',
    $q$SELECT count(*) FROM bench_regexp WHERE u COLLATE "C" ~* 'PHOTO'$q$, :repetitions);
SELECT pg_temp.measure_pair('regexp_word',
    $q$SELECT count(*) FROM bench_regexp WHERE u COLLATE "C" ~ 'photo'$q$, :repetitions);
-- The pattern of regexp_ci_filter_path under the builtin provider's
-- C.UTF-8, its twin.
SELECT pg_temp.measure_pair('regexp_ci_c_utf8',
    $q$SELECT count(*) FROM bench_regexp WHERE u COLLATE "pg_c_utf8" ~* '/(?:PHOTO|VIDEO)/'$q$, :repetitions);
-- Beyond ASCII: ſ folds to ſ and S, of two bytes and one, so ſite1
-- keeps the hosts ſite1, Site1 and SITE1, three of the four spellings of
-- the hosts that begin so; its twin regexp_ci_cases_ascii.
SELECT pg_temp.measure_pair('regexp_ci_beyond_ascii',
    $q$SELECT count(*) FROM bench_regexp_cases WHERE v COLLATE "pg_c_utf8" ~* 'ſite1'$q$, :repetitions);
-- The same with Site1, S folding to s and S, literals of one length,
-- which keeps site1, Site1 and SITE1, as many rows.
SELECT pg_temp.measure_pair('regexp_ci_cases_ascii',
    $q$SELECT count(*) FROM bench_regexp_cases WHERE v COLLATE "pg_c_utf8" ~* 'Site1'$q$, :repetitions);
-- A guard of flags: regexp_like with i and x, which Tessera leaves to the
-- core, so the core's function computes it in every mode; the pattern
-- holds no space, so x changes nothing of it.
SELECT pg_temp.measure_pair('guard_ci_flags',
    $q$SELECT count(*) FROM bench_regexp
       WHERE regexp_like(u COLLATE "C", '/(?:photo|video)/', 'ix')$q$, :repetitions);
-- Classes of characters, each case naming its collation, as a class's
-- characters follow it, beside a twin: the same characters written out,
-- or the same case under "C". \d+ over the short strings, its twin
-- regexp_digits.
SELECT pg_temp.measure_pair('regexp_class_digits',
    $q$SELECT max(regexp_replace(x COLLATE "C", '\d+', '#')) FROM bench_regexp$q$, :repetitions);
-- [[:digit:]]{3} negated, its twin regexp_filter_not_digits.
SELECT pg_temp.measure_pair('regexp_class_not_digits',
    $q$SELECT count(*) FROM bench_regexp WHERE x COLLATE "C" !~ '[[:digit:]]{3}'$q$, :repetitions);
-- g: each run of white space written as one space, over the URLs whose /
-- and - are runs of spaces, its twin regexp_space_g.
SELECT pg_temp.measure_pair('regexp_class_space_g',
    $q$SELECT max(regexp_replace(w COLLATE "C", '\s+', ' ', 'g')) FROM bench_regexp_spaces$q$, :repetitions);
-- The same by the six characters of \s under "C" written out, a bracket
-- expression the crate takes.
SELECT pg_temp.measure_pair('regexp_space_g',
    $q$SELECT max(regexp_replace(w COLLATE "C", E'[ \t\n\x0B\f\r]+', ' ', 'g')) FROM bench_regexp_spaces$q$, :repetitions);
-- regexp_class_space_g under the builtin provider's pg_c_utf8, whose \s
-- holds Unicode's white space, its twin regexp_class_space_g.
SELECT pg_temp.measure_pair('regexp_class_space_utf8_g',
    $q$SELECT max(regexp_replace(w COLLATE "pg_c_utf8", '\s+', ' ', 'g')) FROM bench_regexp_spaces$q$, :repetitions);
-- Piece 2 of regexp_match by \w+, the first word of the path, its twin
-- regexp_match_piece, whose pieces are the same over these URLs.
SELECT pg_temp.measure_pair('regexp_class_word_piece',
    $q$SELECT count(*) FROM (SELECT (regexp_match(u COLLATE "C", '^(\w+)://(?:www\.)?[^/]+/(\w+)'))[2] AS k,
                                    count(*)
                             FROM bench_regexp GROUP BY 1) AS g$q$, :repetitions);
-- The same under pg_c_utf8, a \w of Unicode's letters, its twin
-- regexp_class_word_piece.
SELECT pg_temp.measure_pair('regexp_class_word_utf8',
    $q$SELECT count(*) FROM (SELECT (regexp_match(u COLLATE "pg_c_utf8", '^(\w+)://(?:www\.)?[^/]+/(\w+)'))[2] AS k,
                                    count(*)
                             FROM bench_regexp GROUP BY 1) AS g$q$, :repetitions);
-- The same under ICU's root, und-x-icu, its twin regexp_class_word_piece.
SELECT pg_temp.measure_pair('regexp_class_word_icu',
    $q$SELECT count(*) FROM (SELECT (regexp_match(u COLLATE "und-x-icu", '^(\w+)://(?:www\.)?[^/]+/(\w+)'))[2] AS k,
                                    count(*)
                             FROM bench_regexp GROUP BY 1) AS g$q$, :repetitions);
-- g: each run of what is not a letter, its twin regexp_g_path, the same
-- over URLs without capitals.
SELECT pg_temp.measure_pair('regexp_class_alpha_g',
    $q$SELECT max(regexp_replace(u COLLATE "C", '[^[:alpha:]]+', ' ', 'g')) FROM bench_regexp$q$, :repetitions);
-- The same under pg_c_utf8, a class of Unicode's letters with no anchor,
-- its twin regexp_class_alpha_g.
SELECT pg_temp.measure_pair('regexp_class_alpha_utf8_g',
    $q$SELECT max(regexp_replace(u COLLATE "pg_c_utf8", '[^[:alpha:]]+', ' ', 'g')) FROM bench_regexp$q$, :repetitions);
-- The groups by the first word of each string of many scripts, by ^\W*
-- under pg_c_utf8, whose walks cross Unicode's letters; its twin
-- regexp_class_word_scripts_c.
SELECT pg_temp.measure_pair('regexp_class_word_scripts',
    $q$SELECT count(*) FROM (SELECT substring(s COLLATE "pg_c_utf8" FROM '^\W*(\w+)') AS k,
                                    count(*)
                             FROM bench_regexp_scripts GROUP BY 1) AS g$q$, :repetitions);
-- The same under "C", whose \w is of ASCII: the same strings walked by
-- small tables.
SELECT pg_temp.measure_pair('regexp_class_word_scripts_c',
    $q$SELECT count(*) FROM (SELECT substring(s COLLATE "C" FROM '^\W*(\w+)') AS k,
                                    count(*)
                             FROM bench_regexp_scripts GROUP BY 1) AS g$q$, :repetitions);
-- Constraints, each case naming its collation but regexp_q29_az, beside
-- a twin: the same work by patterns the crate takes, or the same case
-- under "C". The trim of white space at both ends by g, over the short
-- strings with none to three spaces at each end, its twin
-- regexp_trim_twice.
SELECT pg_temp.measure_pair('regexp_trim_g',
    $q$SELECT max(regexp_replace(p COLLATE "C", '^\s+|\s+$', '', 'g')) FROM bench_regexp_padded$q$, :repetitions);
-- The same strings by two calls, each tied to an end, which the crate
-- takes.
SELECT pg_temp.measure_pair('regexp_trim_twice',
    $q$SELECT max(regexp_replace(regexp_replace(p COLLATE "C", '^\s+', ''), '\s+$', '')) FROM bench_regexp_padded$q$, :repetitions);
-- The same two over the URLs, the long strings, the trim's twin
-- regexp_trim_url_twice.
SELECT pg_temp.measure_pair('regexp_trim_url_g',
    $q$SELECT max(regexp_replace(v COLLATE "C", '^\s+|\s+$', '', 'g')) FROM bench_regexp_padded$q$, :repetitions);
SELECT pg_temp.measure_pair('regexp_trim_url_twice',
    $q$SELECT max(regexp_replace(regexp_replace(v COLLATE "C", '^\s+', ''), '\s+$', '')) FROM bench_regexp_padded$q$, :repetitions);
-- regexp_trim_g under pg_c_utf8, whose \s holds Unicode's white space,
-- its twin regexp_trim_g.
SELECT pg_temp.measure_pair('regexp_trim_utf8_g',
    $q$SELECT max(regexp_replace(p COLLATE "pg_c_utf8", '^\s+|\s+$', '', 'g')) FROM bench_regexp_padded$q$, :repetitions);
-- photo between bounds of a word over the URLs, its twin regexp_word.
SELECT pg_temp.measure_pair('regexp_word_bound',
    $q$SELECT count(*) FROM bench_regexp WHERE u COLLATE "C" ~ '\yphoto\y'$q$, :repetitions);
-- The same under pg_c_utf8, whose alnum goes past ASCII, over URLs all
-- of ASCII, its twin regexp_word_bound.
SELECT pg_temp.measure_pair('regexp_word_bound_utf8',
    $q$SELECT count(*) FROM bench_regexp WHERE u COLLATE "pg_c_utf8" ~ '\yphoto\y'$q$, :repetitions);
-- A number between bounds of a word under pg_c_utf8, over strings that
-- each hold characters past ASCII, by a pattern with no literal the
-- crate searches.
SELECT pg_temp.measure_pair('regexp_word_bound_scripts',
    $q$SELECT count(*) FROM bench_regexp_scripts WHERE s COLLATE "pg_c_utf8" ~ '\y[0-9]+\y'$q$, :repetitions);
-- photo between bounds over the same strings, none of which holds
-- photo, its twin regexp_word_absent.
SELECT pg_temp.measure_pair('regexp_word_bound_absent',
    $q$SELECT count(*) FROM bench_regexp_scripts WHERE s COLLATE "pg_c_utf8" ~ '\yphoto\y'$q$, :repetitions);
-- The same search of photo with no bound.
SELECT pg_temp.measure_pair('regexp_word_absent',
    $q$SELECT count(*) FROM bench_regexp_scripts WHERE s COLLATE "pg_c_utf8" ~ 'photo'$q$, :repetitions);
-- An anchor in a group: www. at the start or after a /, its twin
-- regexp_slash_www.
SELECT pg_temp.measure_pair('regexp_anchor_branch',
    $q$SELECT max(regexp_replace(u COLLATE "C", '(^|/)www\.', '\1')) FROM bench_regexp$q$, :repetitions);
-- www. after a /: the same strings, as no URL begins with www.
SELECT pg_temp.measure_pair('regexp_slash_www',
    $q$SELECT max(regexp_replace(u COLLATE "C", '/www\.', '/')) FROM bench_regexp$q$, :repetitions);
-- Query 29's key by \A and \Z, the anchors of the string whatever the
-- flags, its twin regexp_q29, the same parsed pattern; like its twin, it
-- names no collation.
SELECT pg_temp.measure_pair('regexp_q29_az',
    $q$SELECT count(*) FROM (SELECT regexp_replace(u, '\Ahttps?://(?:www\.)?([^/]+)/.*\Z', '\1') AS k,
                                    count(*)
                             FROM bench_regexp GROUP BY 1) AS g$q$, :repetitions);

\copy timings TO 'timings.csv' CSV HEADER

\o summary.txt
SELECT test, mode, count(*) AS runs,
       round(min(reading), 3) AS min,
       round(percentile_disc(0.5) WITHIN GROUP (ORDER BY reading), 3) AS median,
       round(percentile_disc(0.1) WITHIN GROUP (ORDER BY reading), 3) AS p10,
       round(percentile_disc(0.9) WITHIN GROUP (ORDER BY reading), 3) AS p90
FROM timings
GROUP BY test, mode
ORDER BY test, mode DESC;
\o

-- The cached plans of both modes.
\o plans.txt
SET tessera.enable = on;
SELECT format('EXPLAIN (ANALYZE, VERBOSE, COSTS OFF, TIMING OFF, SUMMARY OFF, BUFFERS OFF) EXECUTE on_%s', name)
FROM unnest(ARRAY['regexp_q29', 'regexp_host', 'regexp_digits', 'regexp_turns', 'guard_refused',
                  'regexp_g_digits', 'regexp_g_path', 'regexp_g_word', 'regexp_start',
                  'regexp_nth', 'guard_flags_refused',
                  'regexp_filter_host', 'regexp_filter_capture', 'regexp_filter_path',
                  'regexp_filter_not_digits', 'regexp_like_q29', 'regexp_match_host',
                  'regexp_match_piece', 'regexp_substring_host', 'guard_filter_refused',
                  'regexp_ci_filter_path', 'regexp_ci_like_q29', 'regexp_ci_g_path',
                  'regexp_ci_match_piece', 'regexp_ci_word', 'regexp_word', 'regexp_ci_c_utf8',
                  'regexp_ci_beyond_ascii', 'regexp_ci_cases_ascii', 'guard_ci_flags',
                  'regexp_class_digits', 'regexp_class_not_digits', 'regexp_class_space_g',
                  'regexp_space_g', 'regexp_class_space_utf8_g', 'regexp_class_word_piece',
                  'regexp_class_word_utf8', 'regexp_class_word_icu', 'regexp_class_alpha_g',
                  'regexp_class_alpha_utf8_g', 'regexp_class_word_scripts',
                  'regexp_class_word_scripts_c', 'regexp_trim_g', 'regexp_trim_twice',
                  'regexp_trim_url_g', 'regexp_trim_url_twice', 'regexp_trim_utf8_g',
                  'regexp_word_bound', 'regexp_word_bound_utf8', 'regexp_word_bound_scripts',
                  'regexp_word_bound_absent', 'regexp_word_absent', 'regexp_anchor_branch',
                  'regexp_slash_www', 'regexp_q29_az']) AS name
WHERE name ~ coalesce(nullif(current_setting('bench.cases', true), ''), '.') \gexec
SET tessera.enable = off;
SELECT format('EXPLAIN (ANALYZE, VERBOSE, COSTS OFF, TIMING OFF, SUMMARY OFF, BUFFERS OFF) EXECUTE off_%s', name)
FROM unnest(ARRAY['regexp_q29', 'regexp_host', 'regexp_digits', 'regexp_turns', 'guard_refused',
                  'regexp_g_digits', 'regexp_g_path', 'regexp_g_word', 'regexp_start',
                  'regexp_nth', 'guard_flags_refused',
                  'regexp_filter_host', 'regexp_filter_capture', 'regexp_filter_path',
                  'regexp_filter_not_digits', 'regexp_like_q29', 'regexp_match_host',
                  'regexp_match_piece', 'regexp_substring_host', 'guard_filter_refused',
                  'regexp_ci_filter_path', 'regexp_ci_like_q29', 'regexp_ci_g_path',
                  'regexp_ci_match_piece', 'regexp_ci_word', 'regexp_word', 'regexp_ci_c_utf8',
                  'regexp_ci_beyond_ascii', 'regexp_ci_cases_ascii', 'guard_ci_flags',
                  'regexp_class_digits', 'regexp_class_not_digits', 'regexp_class_space_g',
                  'regexp_space_g', 'regexp_class_space_utf8_g', 'regexp_class_word_piece',
                  'regexp_class_word_utf8', 'regexp_class_word_icu', 'regexp_class_alpha_g',
                  'regexp_class_alpha_utf8_g', 'regexp_class_word_scripts',
                  'regexp_class_word_scripts_c', 'regexp_trim_g', 'regexp_trim_twice',
                  'regexp_trim_url_g', 'regexp_trim_url_twice', 'regexp_trim_utf8_g',
                  'regexp_word_bound', 'regexp_word_bound_utf8', 'regexp_word_bound_scripts',
                  'regexp_word_bound_absent', 'regexp_word_absent', 'regexp_anchor_branch',
                  'regexp_slash_www', 'regexp_q29_az']) AS name
WHERE name ~ coalesce(nullif(current_setting('bench.cases', true), ''), '.') \gexec
\o
DEALLOCATE ALL;

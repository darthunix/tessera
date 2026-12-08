-- The probe of the classes, task 3.1 of regexp-class-escapes: the builder
-- of kernels/regexp.c alone, by the test module's function, counted by
-- pg_pmu. Each collation in a session of its own, its first call holding
-- the opening of the collation's locale; three calls of alnum, then three
-- of the nine.
\set ON_ERROR_STOP on
SELECT :'coll' AS collation, rce31_probe.class_ranges(:'coll', 'alnum') AS alnum,
       rce31_probe.class_ranges(:'coll', 'all') AS nine;

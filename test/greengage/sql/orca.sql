-- GPORCA calls none of the hooks that add Tessera's paths: on Greengage
-- tessera.enable is off by default, and a query planned with it and
-- optimizer both on is refused.
SELECT boot_val FROM pg_settings WHERE name = 'tessera.enable';

SET optimizer = on;
SET tessera.enable = on;
SELECT 1;
-- Queries the core keeps from GPORCA are planned.
BEGIN;
DECLARE c PARALLEL RETRIEVE CURSOR FOR SELECT 1;
ROLLBACK;
COPY (SELECT 1) TO STDOUT IGNORE EXTERNAL PARTITIONS;

SET optimizer = off;
SELECT 1;

SET optimizer = on;
SET tessera.enable = off;
SELECT 1;

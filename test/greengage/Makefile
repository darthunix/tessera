# The suites of Greengage, run on a running cluster where Tessera is
# installed and preloaded: `make installcheck` at the root runs them on
# such a core (docs/greengage.md). The test database gets the extension
# tessera, so that its installed files are checked too.
REGRESS = ao_reader orca orca_partition settings scan index agg join sort_limit rescan memory setop regexp parquet
REGRESS_OPTS = --load-extension=tessera

PG_CONFIG ?= pg_config
PGXS := $(shell $(PG_CONFIG) --pgxs)
include $(PGXS)

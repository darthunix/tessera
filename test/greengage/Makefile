# The suites of the Greenplum family's own tables, which PostgreSQL has
# not: run them against a running Greengage cluster where Tessera is
# installed and preloaded,
#   make -C test/greengage installcheck PG_CONFIG=<greengage pg_config>
REGRESS = ao_reader orca

PG_CONFIG ?= pg_config
PGXS := $(shell $(PG_CONFIG) --pgxs)
include $(PGXS)

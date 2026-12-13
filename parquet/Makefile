MODULE_big = tessera_parquet
OBJS = analyze.o copy.o fdw.o files.o node.o options.o portion.o scan.o write_node.o
PG_CPPFLAGS = -I$(srcdir)/../include $(TESS_HOST_CPPFLAGS)

EXTENSION = tessera_parquet
DATA = tessera_parquet--0.1.sql
PG_CONFIG ?= pg_config
include ../host.mk
PGXS := $(shell $(PG_CONFIG) --pgxs)
include $(PGXS)

# The module links the runtime library and the reader of Parquet files
# statically.
RUNTIME_LIB = $(srcdir)/../runtime/libtessera_runtime.a
$(RUNTIME_LIB):
	$(MAKE) -C $(srcdir)/../runtime PG_CONFIG="$(PG_CONFIG)"
include $(srcdir)/../rust.mk
SHLIB_LINK += $(RUNTIME_LIB) $(RUST_PARQUET_LIB) $(RUST_PARQUET_SYSTEM_LIBS)
$(shlib): $(RUNTIME_LIB) $(RUST_PARQUET_LIB) $(RUST_PROFILE_STAMP)

$(OBJS): $(srcdir)/tessera_parquet.h $(srcdir)/tessera_parquet_reader.h \
	$(srcdir)/tessera_parquet_writer.h $(srcdir)/copy.h \
	$(wildcard $(srcdir)/../include/tessera/*.h)

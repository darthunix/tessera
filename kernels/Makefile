MODULE_big = tessera_kernels
OBJS = int.o table.o text.o regexp.o date.o numeric.o float.o
PG_CPPFLAGS = -I$(srcdir)/../include $(TESS_HOST_CPPFLAGS)

PG_CONFIG ?= pg_config
include ../host.mk
PGXS := $(shell $(PG_CONFIG) --pgxs)
include $(PGXS)

# The module links the Rust kernels statically.
include $(srcdir)/../rust.mk
SHLIB_LINK += $(RUST_LIB)
$(shlib): $(RUST_LIB) $(RUST_PROFILE_STAMP)

$(OBJS): $(srcdir)/internal.h $(wildcard $(srcdir)/../include/tessera/*.h)

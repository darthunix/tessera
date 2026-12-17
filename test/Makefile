MODULES = tessera_batch_test tessera_binding_test tessera_bridge_test \
	tessera_builder_test tessera_consumer_test tessera_expr_test \
	tessera_function_test tessera_heap_batch_test tessera_heap_deform_test \
	tessera_input_test tessera_interrupt_test tessera_kernel_ops_test tessera_kernels_test \
	tessera_kernels_module_test \
	tessera_node_test tessera_output_test tessera_pack_test tessera_parquet_test \
	tessera_plan_test tessera_planner_test tessera_producer_test \
	tessera_project_test \
	tessera_request_test tessera_row_mask_test tessera_rows_test \
	tessera_scan_source_test tessera_shared_stats_test \
	tessera_source_test tessera_spill_test tessera_table_test tessera_transfer_test \
	tessera_unary_test
REGRESS = agg batch batch_errors binding bridge builder coverage expr filter forward function heap_batch \
	heap_deform index index_join input interrupt_loops interrupts join kernel_ops kernels kernels_module \
	limit modules node output pack parallel parquet parquet_cancel parquet_copy plan planner project project_provider request \
	row_mask rows settings shared_stats sort source source_scan spill spill_damage table transfer types \
	union union_parallel unary
# The suites use ICU collations, which need a UTF-8 database, and expect
# the plans of a database whose collation is not C (where a LIKE prefix
# makes no index range): a temporary instance takes the environment's
# locale, C.UTF-8 or another UTF-8 one. That instance runs without
# autovacuum (regress.conf).
REGRESS_OPTS = --dlpath=$(CURDIR) --encoding=UTF8 --temp-config=$(srcdir)/regress.conf
PG_CPPFLAGS = -I$(srcdir)/../include
NO_INSTALL = 1

PG_CONFIG ?= pg_config
PGXS := $(shell $(PG_CONFIG) --pgxs)
include $(PGXS)

# Every module is rebuilt when a public header or a header of the tests
# changes.
$(MODULES:%=%.o): $(wildcard $(srcdir)/../include/tessera/*.h) $(wildcard $(srcdir)/*.h)

# The tests below link the Rust static library of the kernels or the
# runtime library: the module rule of PGXS for the platform takes
# LDFLAGS_SL after the object, so the library joins it for those targets.
include $(srcdir)/../rust.mk
RUNTIME_LIB = $(srcdir)/../runtime/libtessera_runtime.a
$(RUNTIME_LIB):
	$(MAKE) -C $(srcdir)/../runtime PG_CONFIG="$(PG_CONFIG)"

RUST_TESTS = tessera_kernels_test tessera_table_test \
	tessera_kernel_ops_test tessera_spill_test tessera_rows_test
RUNTIME_TESTS = tessera_builder_test tessera_output_test tessera_input_test \
	tessera_plan_test tessera_planner_test tessera_pack_test tessera_unary_test \
	tessera_source_test tessera_scan_source_test tessera_expr_test tessera_heap_batch_test tessera_project_test \
	tessera_shared_stats_test \
	tessera_kernel_ops_test tessera_spill_test tessera_rows_test
# The test module of the suite parquet links the writer of its files.
tessera_parquet_test$(DLSUFFIX): $(RUST_PARQUET_TESTING_LIB) $(RUST_PROFILE_STAMP) $(RUNTIME_LIB)
tessera_parquet_test$(DLSUFFIX): LDFLAGS_SL += $(RUST_PARQUET_TESTING_LIB) $(RUST_PARQUET_SYSTEM_LIBS) \
	$(RUNTIME_LIB)
# The writer carries a copy of the Parquet reader, whose entries the module
# would export: loaded before tessera_parquet, it would take the node's
# calls on an ELF system, where a module's symbols join the global scope,
# and the reader's counts would be its copy's. They stay inside the module.
ifneq ($(filter linux freebsd netbsd openbsd,$(PORTNAME)),)
tessera_parquet_test$(DLSUFFIX): LDFLAGS_SL += -Wl,--exclude-libs,ALL
endif
$(RUST_TESTS:%=%$(DLSUFFIX)): $(RUST_LIB) $(RUST_PROFILE_STAMP)
$(RUST_TESTS:%=%$(DLSUFFIX)): LDFLAGS_SL += $(RUST_LIB)
$(RUNTIME_TESTS:%=%$(DLSUFFIX)): $(RUNTIME_LIB)
$(RUNTIME_TESTS:%=%$(DLSUFFIX)): LDFLAGS_SL += $(RUNTIME_LIB)
# The test of a table's directory links the nodes' helper of it.
NODES_TABLE_CHUNKS = $(srcdir)/../nodes/table_chunks.o
$(NODES_TABLE_CHUNKS): $(srcdir)/../nodes/table_chunks.c $(srcdir)/../nodes/table_chunks.h
	$(MAKE) -C $(srcdir)/../nodes PG_CONFIG="$(PG_CONFIG)" table_chunks.o
tessera_table_test$(DLSUFFIX): $(NODES_TABLE_CHUNKS) $(RUNTIME_LIB)
tessera_table_test$(DLSUFFIX): LDFLAGS_SL += $(NODES_TABLE_CHUNKS) $(RUNTIME_LIB)

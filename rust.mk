# The Rust static library of the kernels, built by Cargo. Cargo decides
# whether a rebuild is needed, so the rule always runs, and a module that
# links the library is linked again only when Cargo changed it; RUST_PROFILE
# selects the debug or the release library, and both must pass the tests.
CARGO ?= cargo
RUST_PROFILE ?= release
# A core that writes varlena headers in network byte order (host.mk) gets
# kernels and a reader of Parquet files built with the feature that
# reads and writes them so, in a target directory of their own.
ifdef TESS_NETWORK_VARLENA
RUST_CAPI_TARGET = target/network-varlena
RUST_FEATURES = --features network-varlena
else
RUST_CAPI_TARGET = target
endif
ifeq ($(RUST_PROFILE),release)
RUST_BUILD_FLAGS = --release
endif
# RUST_SANITIZER=address builds the libraries with ASan, for the jobs of
# the sanitizers, by a nightly (RUSTUP_TOOLCHAIN); PostgreSQL's executable
# gives them the runtime. The host's target is named, so that the build
# scripts and the procedural macros, which rustc itself loads, are built
# without it, and Cargo puts the libraries under the target's name.
ifdef RUST_SANITIZER
RUST_TARGET := $(shell rustc -vV | sed -n 's/^host: //p')
RUST_BUILD_FLAGS += --target $(RUST_TARGET)
export RUSTFLAGS += -Zsanitizer=$(RUST_SANITIZER)
ifeq ($(PORTNAME),darwin)
# Apple's runtime names its check of the version after Apple's clang.
RUSTFLAGS += -Cllvm-args=-asan-guard-against-version-mismatch=0
endif
RUST_DIR = $(srcdir)/../target/$(RUST_TARGET)/$(RUST_PROFILE)
RUST_LIB = $(srcdir)/../$(RUST_CAPI_TARGET)/$(RUST_TARGET)/$(RUST_PROFILE)/libtessera_capi.a
else
RUST_DIR = $(srcdir)/../target/$(RUST_PROFILE)
RUST_LIB = $(srcdir)/../$(RUST_CAPI_TARGET)/$(RUST_PROFILE)/libtessera_capi.a
endif
# RUST_COVERAGE=1 measures the libraries' coverage, for the jobs of the
# sanitizers (.github/scripts/coverage-report.sh). A static library of
# Rust does not carry the profiler's runtime, so each module links the
# toolchain's own, and asks for it by name, ahead of a runtime of another
# LLVM, which would read these counts wrong; PGXS overrides LDFLAGS_SL.
# On ELF a module's symbols join the global scope, where the runtime of
# the first module loaded would write its counts in place of every
# other's, so the runtime's stay inside each module.
ifdef RUST_COVERAGE
export RUSTFLAGS += -Cinstrument-coverage
RUST_PROFILER := $(wildcard $(shell rustc --print target-libdir)/libprofiler_builtins-*.rlib)
ifeq ($(PORTNAME),darwin)
override LDFLAGS_SL += -Wl,-u,___llvm_profile_runtime $(RUST_PROFILER)
else
override LDFLAGS_SL += -Wl,-u,__llvm_profile_runtime \
	-Wl,--exclude-libs,$(notdir $(RUST_PROFILER)) $(RUST_PROFILER)
endif
endif

$(RUST_LIB): FORCE
	cd $(srcdir)/.. && CARGO_TARGET_DIR=$(RUST_CAPI_TARGET) $(CARGO) build -p tessera-capi --locked \
		$(RUST_BUILD_FLAGS) $(RUST_FEATURES)

# The reader of Parquet files, which the module tessera_parquet links, in
# the kernels' target directory with their features, and its writer of
# test files, which the suite's test module links.
RUST_PARQUET_LIB = $(dir $(RUST_LIB))libtessera_parquet.a
RUST_PARQUET_TESTING_LIB = $(RUST_DIR)/libtessera_parquet_testing.a
$(RUST_PARQUET_LIB): FORCE
	cd $(srcdir)/.. && CARGO_TARGET_DIR=$(RUST_CAPI_TARGET) $(CARGO) build -p tessera-parquet \
		--locked $(RUST_BUILD_FLAGS) $(RUST_FEATURES)
$(RUST_PARQUET_TESTING_LIB): FORCE
	cd $(srcdir)/.. && $(CARGO) build -p tessera-parquet-testing --locked $(RUST_BUILD_FLAGS)
# What the reader needs of the system: Apache Arrow's time zones read the
# system's through CoreFoundation on macOS.
ifeq ($(PORTNAME),darwin)
RUST_PARQUET_SYSTEM_LIBS = -framework CoreFoundation
endif

# The profile the modules link: a module that links the library depends
# on this file too, which changes only when the profile does, so switching
# the profile links the modules again even when the other profile's library
# is older than them.
RUST_PROFILE_STAMP = $(srcdir)/../target/tessera-rust-profile
$(RUST_PROFILE_STAMP): FORCE
	@mkdir -p $(@D)
	@echo $(RUST_PROFILE) | cmp -s - $@ 2>/dev/null || echo $(RUST_PROFILE) > $@

# PostgreSQL's Makefile.global declares .SECONDARY: with no prerequisites,
# under which a missing prerequisite without a recipe forces nothing; a
# phony one does, so Cargo runs on every build and decides itself.
.PHONY: FORCE
FORCE:

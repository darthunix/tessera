# The Rust static library of the kernels, built by Cargo. Cargo decides
# whether a rebuild is needed, so the rule always runs, and a module that
# links the library is linked again only when Cargo changed it; RUST_PROFILE
# selects the debug or the release library, and both must pass the tests.
CARGO ?= cargo
RUST_PROFILE ?= release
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
else
RUST_DIR = $(srcdir)/../target/$(RUST_PROFILE)
endif
RUST_LIB = $(RUST_DIR)/libtessera_capi.a

$(RUST_LIB): FORCE
	cd $(srcdir)/.. && $(CARGO) build -p tessera-capi --locked $(RUST_BUILD_FLAGS)

# The reader of Parquet files, which the module tessera_parquet links, and
# its writer of test files, which the suite's test module links.
RUST_PARQUET_LIB = $(RUST_DIR)/libtessera_parquet.a
RUST_PARQUET_TESTING_LIB = $(RUST_DIR)/libtessera_parquet_testing.a
$(RUST_PARQUET_LIB): FORCE
	cd $(srcdir)/.. && $(CARGO) build -p tessera-parquet --locked $(RUST_BUILD_FLAGS)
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

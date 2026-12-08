SUBDIRS = bridge kernels runtime nodes parquet test
PG_CONFIG ?= pg_config
CARGO ?= cargo
# A core of the Greenplum family (host.mk) builds the modules alone: the
# Parquet wrapper and PostgreSQL's suites are not ported there, and its
# own suites run on a running cluster (docs/greengage.md).
TESS_MPP := $(if $(shell $(PG_CONFIG) --gp_version 2>/dev/null),1)
ifdef TESS_MPP
SUBDIRS := $(filter-out parquet test,$(SUBDIRS))
endif

.PHONY: all clean install installcheck $(SUBDIRS) \
	rust rust-release rust-check rust-mutants rust-loom rust-clean \
	tpch tpch-check tpch-stop crosscheck

all: $(SUBDIRS)

$(SUBDIRS):
	$(MAKE) -C $@ PG_CONFIG="$(PG_CONFIG)"

# Modules link the runtime archive and the tests link it and the Rust
# library, so a parallel make must build those first.
nodes: runtime
parquet: runtime
test: runtime kernels nodes parquet

clean:
	@for dir in $(SUBDIRS); do \
		$(MAKE) -C $$dir PG_CONFIG="$(PG_CONFIG)" clean || exit; \
	done
ifdef TESS_MPP
	$(MAKE) -C test/greengage PG_CONFIG="$(PG_CONFIG)" clean
endif

install:
	$(MAKE) -C bridge PG_CONFIG="$(PG_CONFIG)" install
	$(MAKE) -C kernels PG_CONFIG="$(PG_CONFIG)" install
	$(MAKE) -C runtime PG_CONFIG="$(PG_CONFIG)" install
	$(MAKE) -C nodes PG_CONFIG="$(PG_CONFIG)" install
ifneq ($(filter parquet,$(SUBDIRS)),)
	$(MAKE) -C parquet PG_CONFIG="$(PG_CONFIG)" install
endif

installcheck: all
ifdef TESS_MPP
	$(MAKE) -C test/greengage PG_CONFIG="$(PG_CONFIG)" installcheck
else
	$(MAKE) -C test PG_CONFIG="$(PG_CONFIG)" installcheck
	$(MAKE) -C test/installed PG_CONFIG="$(PG_CONFIG)" installcheck
endif

rust:
	$(CARGO) build --workspace --locked

rust-release:
	$(CARGO) build --workspace --locked --release

rust-check:
	$(CARGO) fmt --all -- --check
	$(CARGO) clippy --workspace --all-targets --locked -- -D warnings
	$(CARGO) test --workspace --locked
	$(CARGO) test --workspace --locked --release
	$(CARGO) test --locked -p relhash --no-default-features
	RUSTDOCFLAGS="-D warnings" $(CARGO) doc --locked -p relhash --no-default-features --no-deps
	$(CARGO) test --locked -p pmu --features serde
	$(CARGO) clippy --locked -p pg-regex-check --all-targets --features steps -- -D warnings
	$(CARGO) test --locked -p pg-regex-check --features steps
	RUSTDOCFLAGS="-D warnings" $(CARGO) doc --locked -p pmu --all-features --no-deps

# Every mutant of the Rust crates (.cargo/mutants.toml): hours; CI runs
# the mutants of a pull request's changed lines, and all of them on request.
rust-mutants:
	$(CARGO) mutants --workspace --jobs 4

# The loom models of the hash table's concurrent protocol, in relhash, of
# the phases, rounds and words of a spill over it, in relspill, and of the
# ranges of a Parquet file that processes reserve, in tessera-parquet; a
# target directory of its own, since --cfg loom rebuilds every crate.
rust-loom:
	RUSTFLAGS="--cfg loom" LOOM_MAX_PREEMPTIONS=3 CARGO_TARGET_DIR=target/loom \
		$(CARGO) test -p relhash -p relspill -p tessera-parquet --lib --release --locked loom::

rust-clean:
	$(CARGO) clean

# Queries derived from TPC-H on a cluster of their own, with Tessera on and
# off (bench/tpch/README.md). TPCH_SF is the scale factor; TPCH_FLAGS adds
# flags, such as --queries core or --workers 2.
TPCH_SF ?= 1
TPCH = PG_CONFIG="$(PG_CONFIG)" $(CARGO) run --release --locked -p tessera-tpch --

tpch:
	$(TPCH) run --sf $(TPCH_SF) $(TPCH_FLAGS)

tpch-check:
	$(TPCH) check --sf $(TPCH_SF) $(TPCH_FLAGS)

tpch-stop:
	$(TPCH) stop --sf $(TPCH_SF)

# Random queries with Tessera on and off (tools/tessera-crosscheck): a new
# seed unless SEED is given, after the seeds of seeds.txt.
QUERIES ?= 200
crosscheck:
	PG_CONFIG="$(PG_CONFIG)" $(CARGO) run --release --locked -p tessera-crosscheck -- \
		--queries $(QUERIES) $(if $(SEED),--seed $(SEED))

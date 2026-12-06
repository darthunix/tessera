# relhash: the architecture contract

`relhash` is a hash table for the engines of relational databases, kept
in memory the caller gives, or in a table that owns its memory for tests
and simple uses. These rules keep it a small box that an engine can take
as it is, and that its checks cover whole. Each rule says what must not
happen and why; how the code is laid out is left to the work.

## Rules

### Free of Tessera
The crate builds without any crate of Tessera and without PostgreSQL,
so that it can be used, and checked, alone.
- **Checked by:**
  `.github/workflows/ci.yml::cargo test --locked -p relhash`;
  `.github/workflows/ci.yml::cargo publish --dry-run --locked -p relhash`;
  `.github/workflows/ci.yml::relhash needs a target whose pointers
  are 64 bits wide`;
  `Makefile::test --locked -p relhash --no-default-features`

### One way to memory
Every read and write of a table's blocks goes through one layer of
memory, so that the list of the places where the table trusts its own
bytes is complete, and one proof covers every access.
- **Checked by:**
  `.github/scripts/check-trust.sh::a read of the region without a
  trust mark`;
  `.github/scripts/check-trust.sh::marked nowhere`;
  `.github/scripts/check-trust.sh::is neither a read nor another
  method`

### Unsafe code where it is proven
Unsafe code lives only where a proof covers it, and every other module
forbids it, so that no unsafe code goes unproven.
- **Checked by:**
  `.github/scripts/check-trust.sh::does not forbid unsafe code`;
  `.github/scripts/check-trust.sh::allows unsafe code but is not in`;
  `.github/scripts/check-trust.sh::holds no unsafe code`;
  `.github/workflows/ci.yml::cargo kani -p relhash`

### References checked by the crate
Every reference into a table, whether the caller passed it or the call
read it, is checked by the crate before it is followed, and code
outside the crate reaches a table's bytes only through the crate's
calls and the records and payloads they return, but that it may read a
chunk, and write a chunk it makes before a table links it, taking each
field at the offset and in the unit the crate publishes, copying other
bytes without a meaning, and following and checking no reference; so
the checks of references live, and are proven, in one place, none is
skipped or done twice, and a change of the layout reaches every reader
and writer.
- **Checked by:** agent review — list every place outside the crate
  that reads or writes a table's index, chunks or records other than
  through the crate's calls and what they return, and every check of a
  reference there; each one fails the rule, but for a read of a chunk,
  or a write of a chunk made before a table links it, field by field at
  the offsets and in the units the crate publishes (in C, by macros
  that the check of the layout ties to the crate) with no reference
  followed or checked, and for a test that damages a table on purpose
  to show a check of the crate, at the offsets the crate publishes
  where its language has them

### The masks of rows are the crate's
The masks that choose the rows of a batch are defined once, in the
crate: no other crate of Tessera defines a mask of its own, and the C
API describes the same layout, turned into the crate's type at its
edge, so that one type, with one set of checks, crosses the boundary
of the crate.
- **Checked by:**
  `.github/scripts/check-masks.sh::no crate but relhash defines a mask of rows`

### No memory taken
A call over the blocks the caller gives allocates nothing, also when it
fails, so that an engine keeps its memory in its own hands.
- **Checked by:**
  `crates/relhash/src/table/tests/world.rs::a call of the crate took memory`

### A small surface
The public API grows only with a reason the change gives, so that what
callers rely on, and what must be proven, stays small.
- **Checked by:**
  `.github/workflows/ci.yml::diff -u
  openspec/specs/relhash/public-api.txt target/public-api.txt`

### No cost to Tessera
A hot loop of Tessera compiles no longer through the crate's API than
before the change, but for the instructions of a prefetch hint given
only to a table larger than the bound from which the counters show
that the hint pays, so that the box costs its first user nothing it
does not earn back.
- **Checked by:** agent review — run `tessera-bench --base <base>
  --disasm` on every benchmark program and with `--module`, and list
  every loop longer than the base's, each with its reason; for a loop
  that grew by a prefetch hint, name the hint's bound of table size
  and the runs that show it pays: on every measured size above the
  bound, minimum and median cycles lower by more than 3 % and by more
  than the spread of identical sides, in two runs on each machine;
  and under the bound, the loop without the hint

### SQL stays outside
No rule of SQL, of PostgreSQL's types or of Tessera's executor lives in
the crate, so that a change of those rules never touches it.
- **Checked by:** agent review — list every invariant the change adds
  to the crate, and for each say whether a rule of SQL, of
  PostgreSQL's types or of Tessera's executor decides it; any that one
  does fails the rule

## Forecast

### A prefetch hint for x86-64
The probe of a batch asks the processor to fetch the next memory early
on AArch64 alone. Adding the hint for x86-64 touches the crate's own
copy of the hint, and nothing else: no interface, and no code of
Tessera.

### Keys of more kinds
The table keeps a key as words of 64 bits compared bit for bit, so a
key of another kind, such as short text kept whole, is slots of it and
touches no module of the crate. On Tessera's side it touches the kinds
of the C API's keys, their reading from a column, and the nodes'
header of key kinds: one interface, and no other code of a node.

### Wider counters
The filter of counters counts in bytes, to 255. Counters of more bits,
or a byte that counts by steps, touch the module of the filters of
counts, its sizes and its C entry points, and the node that sizes and
probes them: no table, no other filter and no format.

### Removing records
Records are only appended. Removing them by one writer touches the
crate's calls of one writer, its chunks, which gain free places, the one
check of a chunk's places that every walk takes, and the format of a
record, which marks a free place; and only the node of Tessera that
removes: no other call, and no format of a spill.

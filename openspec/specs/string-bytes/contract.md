# string-bytes: the architecture contract

The bytes form lets a consumer read a string column where its producer
keeps it, without a `Datum` made for each row. It crosses the boundary
between a producer's memory, the Parquet reader's in Rust among them,
and a consumer's in C, and it gives a second way to a result the
`Datum` path already gives. These rules keep that memory safe, keep the
check of the bytes in one place, and keep the results of the two ways
the same. Each rule says what must not happen and why; how the code is
laid out is left to the work.

## Rules

### No pointer of the form past its batch
The bytes a batch gives in the bytes form stay where they are until the
batch is released, whatever is read in between, and no consumer keeps a
pointer to them past the release, so that no read of the form touches
memory that a later read, a reset or an error has freed.
- **Checked by:**
  `test/sql/parquet_cancel.sql::-- contract: string-bytes/bytes past a batch`

### One owner of the check
A producer checks the bytes of a column by the column's rule before it
gives them in the bytes form, and no consumer checks them again or
gives them on unchecked, so that the rule is written once and no path
lets a string through that its column promised to check.
- **Checked by:** agent review — list every producer of the form and,
  for each, the place where it checks the bytes it gives and the
  column's rule it reads there, and every consumer that passes the form
  on; a byte given before its check, a check of a consumer, or a
  consumer that passes the form of a column it computed fails the rule

### The same results by either form
A query returns the same rows, and fails with the same SQLSTATE,
whichever form each of its consumers reads, so that a batch's offer of
the form never changes a result.
- **Checked by:**
  `test/sql/source_scan.sql::-- spec: string-bytes/A column or a batch
  without the form`
  and `test/sql/parquet.sql::-- spec: string-bytes/Groups by bytes`,
  a query over batches of either form against the same over a heap
  table or with Tessera off;
  `test/sql/parquet.sql::-- spec: string-bytes/Bytes that are not UTF-8`
  and `test/sql/parquet.sql::-- spec: string-bytes/A value longer than
  its varchar`, the SQLSTATEs of groupings through the form against
  those with Tessera off;
  `.github/workflows/ci.yml::cargo run --release --locked -p
  tessera-crosscheck`, random queries over a Parquet twin, whose
  strings its batches offer as bytes, with Tessera on against its heap
  table with Tessera off

### Structures that grow at their end
The structures by which one module gives the form to another, the
form's own, a batch's operations, Tessera's API and a batch function's
call, gain fields only at their end and are read by the size their
caller gives, so that a module built against an older header reads them
as it did.
- **Checked by:** `test/installed/layouts.c::TessBytesColumn is 56 bytes`;
  `test/sql/source_scan.sql::-- spec: string-bytes/A column or a batch
  without the form`, batch operations of the size before the form,
  which no consumer reads past; `test/sql/bridge.sql::-- spec:
  string-bytes/Identities of one backend`, a root of Tessera's API of
  the size before its operation

### No collation library of Tessera's own
No module of Tessera links a library of collations, ICU among them, and
no crate of its Rust code orders strings by a language's rules, so that
every comparison under a collation in a backend is made by the one
library the server loaded, and a node of Tessera inside a plan of the
core orders rows as the core's nodes above and below it do.
- **Checked by:** `.github/scripts/check-collation.sh::libicu`

### Strings by their bytes only where PostgreSQL does
A node orders strings by their bytes only under a collation that
PostgreSQL itself orders by bytes, `C`, `POSIX` and the builtin
provider's, and hashes or compares them for equality by their bytes only
under a deterministic collation, and leaves every other to PostgreSQL's
comparator and hash, so that its order and its groups are the core's
under every collation and every version of ICU and of the C library.
- **Checked by:** agent review — list every place that orders, hashes
  or compares strings by their bytes and, for each, the gate it passes:
  `collate_is_c` for an order, a deterministic collation for equality
  and a hash; a place without its gate fails the rule

## Forecast

- **The heap source's form.** Pointers into the pages the heap batch
  pins, for the values stored in place: the heap batch and its
  operations; not the consumers, nor the structures of the form.
- **The form through TessAppend.** Its batches' operations pass the
  form of its children's batches on, their identities as they are:
  TessAppend's operations alone; not the producers, nor the consumers.
- **The form through a parallel plan's gather.** The leader gets a
  worker's rows as copies, not its batches: a view of the form over the
  copies, without dictionaries, since an identity stays in its process;
  the gather's batches and the copies' layout; not the producers.
- **Joins by a string's bytes.** The hash join's keys read the form:
  the join's key hashing; not the producers, nor the form.
- **Another columnar source, such as Arrow's own files.** Its node gives
  the form from its own arrays: that node and its reader; not the
  structures of the form, nor its consumers.
- **A core older than 18**, as Greengage 7 on PostgreSQL 12: the rule
  of a key's bytes, which asks the catalog whether a collation is
  deterministic where the core's locale does not say; not the
  producers, the form or its consumers.

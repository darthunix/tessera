# Spec Delta

## Purpose

How long a query waits before it notices a cancel. PostgreSQL ends a
query that a user cancels, or that passes `statement_timeout`, at its
next check for interrupts, `CHECK_FOR_INTERRUPTS()`. A **check** can
happen only in C: between two calls into Tessera's Rust libraries, and
at the turns of Tessera's loops in C. This capability promises that the
work between two checks is bounded, by a batch, a chunk, a fixed piece
or a capacity the caller sets, and not by a whole input, but for a
closed list of accepted bounds. A call whose input can be large works
in **pieces**, and keeps its place in a **state** that the caller
holds. After a piece it looks at PostgreSQL's flag of a pending
interrupt, and returns when the flag is set, so that the caller can
check. The requirements go from the bound of every entry point, to the
protocol of a call in pieces and the flag, to the sort in pieces, and
to what a query shows. [design.md](design.md) explains the whole and
the reasons.

## ADDED Requirements

### Requirement: Every entry point has a bound
The work of one call of each C entry point of the Rust libraries that
Tessera links, `tessera-capi`, `tessera-parquet` and
`tessera-parquet-testing`, SHALL be of one of these classes:

- `constant`: bounded by a constant of the format or of the call, such
  as the most keys of a table;
- `batch`: bounded by the rows of one batch or mask the caller passes;
- `chunk`: bounded by one chunk of a hash table, one block of a spill
  or one page of a file;
- `capacity`: bounded by the capacity of an output the caller passes;
- `pieces`: a call in pieces, as the next requirement says;
- `accepted`: bounded by one of the accepted bounds below.

A class bounds the count of rows, records, chunks, values or pieces
that one call takes; the work on each of them MAY rest on an accepted
bound, such as the chain of a probe's row, named beside the class.

The accepted bounds SHALL be only these:

- zeroing or filling, in one go, memory a node allocated for a table:
  a new index, the words of a join's Bloom filter or of a shared one,
  the marks of a RIGHT or FULL join;
- one unit of a Parquet file read or written, which the file's writer
  sizes: its footer and the mapping of its columns, one dictionary
  page, or the selection, the pages or the writing of one row group;
- the chain of one bucket of a hash table, for one row or one record;
- one value of a row: a comparison or a LIKE over it, its length in
  characters, its substring, its left and right parts, its trimming,
  and a regular expression of the crate `pg-regex` over it, the string
  that replaces its match, and the compiling of its pattern within the
  crate's limits;
- a few words for each record chunk of a table, for at most 32,768
  chunks;
- a few words for each partition of a level of a spill, for at most
  65,536 partitions;
- one mark bit for each record of a table, in a walk of the marks of a
  RIGHT or FULL join;
- the values of the array of an `IN` or `ANY` clause, up to the size of
  one PostgreSQL value, given in ascending order with no repeat, which
  the call checks, in one linear pass for each file a Parquet scan
  opens, as the core walks every element of such an array for each
  row;
- the retries of an atomic update of a shared word, each of which
  follows another participant's update that succeeded;
- work done only by a debug build;
- an entry point of `tessera-parquet-testing`, which only a test
  module calls.

#### Scenario: Every entry point has its class
- **WHEN** the libraries are built
- **THEN** every entry point they define is of one of these classes
- **Verified by:** pending

#### Scenario: A pass over a whole input in one call
- **WHEN** an entry point's work grows with a whole input, every record
  of a table or every item of a sort, and no accepted bound covers it
- **THEN** its class is `pieces`, and it works as a call in pieces
- **Verified by:** review only — whether a call's work grows with a
  whole input is read in its code; the contract's review lists each
  entry point with its class

### Requirement: A call in pieces
A call in pieces SHALL take its state as `uint64 *state` and its count
of words, `Size state_words`; the caller SHALL pass that many words,
aligned to 8 bytes, which overlap no input and no output, zeroed before
the first call, and passed again unchanged, with the same input, to
every call until one reports that the work is done. The caller SHALL
treat the words as opaque. A call SHALL end in one of these ways,
checked in this order:

- a count of words other than its header's constant: status
  `TESS_ERROR_INVALID_ARGUMENT`, and no word read;
- words that fail the call's check of a state, which no zeroed state
  and no state a call wrote fails: `TESS_ERROR_INVALID_ARGUMENT`, before
  any piece;
- a piece that fails: that piece's status;
- a piece that ends the work: `TESS_OK` and `true` written to `done`,
  whatever the flag of the next requirement says;
- a piece that leaves work to do, and the flag set: `TESS_OK` and
  `false` written to `done`;
- else the next piece.

So a call that passes these checks, and whose count of pieces leaves
room for one more, SHALL do at least one piece. A piece SHALL do at most
a fixed count of the unit that the call's header names, but for the
pieces that the call's spec bounds by an accepted bound, such as a
zeroing; and the work SHALL end after at most the count of pieces that
the call's header or its spec gives for the size of its input. Under the
caller's promise that nothing else writes the input or the state between
the first call and the last, the result and every output after the last
call SHALL be the same, wherever the calls stopped, as after a call that
never stopped. Whatever the words of a state, a call SHALL read and
write nothing outside its input, its outputs and its state, and SHALL
end the work, or fail with `TESS_ERROR_INVALID_ARGUMENT`, after a
bounded count of pieces, within one call too; its result may then be
wrong. After a call that fails, `done` SHALL hold nothing the caller may
read, its state SHALL be used by no other call, what the call leaves of
its input is said by the spec of the call, and its work starts again
only from a zeroed state.

#### Scenario: Stops anywhere, same result
- **WHEN** a call in pieces runs over any input within the bounds of
  its proof, and stops after any count of pieces at every call
- **THEN** the result and every output after the last call are those of
  a run that never stopped
- **Verified by:** pending

#### Scenario: A state no call wrote
- **WHEN** a call in pieces is given a count of words other than its
  constant, or words of any value
- **THEN** it fails with an invalid argument, or ends its work after a
  bounded count of pieces, and reads and writes nothing outside its
  input, its outputs and its state
- **Verified by:** pending

#### Scenario: An empty input
- **WHEN** a call in pieces is given an empty input and a zeroed state
- **THEN** its calls end the work with `TESS_OK` and `true` written to
  `done` after the pieces its phases need, one for a sort
- **Verified by:** pending

### Requirement: The flag of a pending interrupt
A call in pieces SHALL take `const volatile sig_atomic_t *pending`, the
address of PostgreSQL's flag of a pending interrupt, `InterruptPending`,
or a null pointer for none. The call SHALL read the flag only after a
piece that leaves work to do, and SHALL never write it, call PostgreSQL,
or keep its address after it returns. A caller that passes the flag
SHALL run `CHECK_FOR_INTERRUPTS()` before each call and after the call
that ends the work, and SHALL call again after each call that writes
`false` to `done`, unless the check raised an error. A flag that stays
set, as it does while PostgreSQL holds interrupts off, SHALL NOT keep
the work from ending.

#### Scenario: A flag seen after a piece
- **WHEN** the flag is set before a call, or while it works
- **THEN** the call returns after its first piece, or after the piece
  during which the flag was set, with `done` false; or with `done` true
  when that piece ended the work
- **Verified by:** pending

#### Scenario: A flag that stays set
- **WHEN** the flag is set before the first call and is never cleared
- **THEN** every call does one piece and returns, and the work ends
  after as many calls as it has pieces
- **Verified by:** pending

### Requirement: The sort in pieces
`tess_sort` SHALL be a call in pieces over items of `w` words of 64
bits, `w` from 1 to 17, laid out one after the other:

```
 item i, at word i * w of the items
 +----------+----------+-- ... --+---------------------------------+
 | word 0   | word 1   |         | word w - 1                      |
 | keys     | keys     |         | keys or 0: 63..32 | ref: 31..0  |
 +----------+----------+-- ... --+---------------------------------+
   8 bytes    8 bytes               8 bytes
```

The items SHALL be ordered by their words as unsigned numbers, word 0
first; the low 32 bits of the last word are the reference of the
item's record. After the last call the items SHALL be in that order,
equal items next to each other in any order, and a permutation of the
items given, and the references SHALL be written, one for each item,
in the same order. A piece SHALL compare
and move at most a fixed count of words of items, whatever the count
and the order of the items, and the sort SHALL take no memory but its
items, its references and its state.

#### Scenario: Any items, sorted
- **WHEN** the sort runs in pieces over any items within the bounds of
  its proof, stopped anywhere
- **THEN** the items end sorted by their words and a permutation of the
  items given, the references follow them, and no call allocated
  memory
- **Verified by:** pending

#### Scenario: The worst order of items
- **WHEN** the items come in an order that makes a quicksort choose its
  worst pivots
- **THEN** no piece compares or moves more words than the fixed count,
  and the sort ends within the count of pieces its header gives, which
  grows as the count of items times its logarithm
- **Verified by:** pending

### Requirement: The items of a sort in pieces
`tess_sort_items`, which writes the item of the sort above for every
record of a table, SHALL be a call in pieces. A piece SHALL read at
most a fixed count of records, within one chunk, and an empty chunk
SHALL be a piece of its own. After the last call the items SHALL be
those a call that never stopped writes, in the order of the table's
records.

#### Scenario: The items of a table in pieces
- **WHEN** the items of a table of many chunks, some of them empty, are
  written in pieces, stopped anywhere
- **THEN** each piece reads at most one chunk and the fixed count of
  records, and the items are those a call that never stopped writes
- **Verified by:** pending

### Requirement: A cancel during long work
A statement SHALL end with SQLSTATE 57014, once PostgreSQL can process
the cancel, within one piece or one turn after a cancel becomes pending
in any of these parts of Tessera's work: a sort in memory, a run of an
external sort and the free of its runs, the last sort of a top-N and the
remaking of its heap, the sort of the groups of equal abbreviated keys,
the clearing of a sort's key, the regrowth of a grouping's table, the
Bloom filter of a join and the shared filter of a parallel join, the
open and the finish of a spill's files, the walk of a parallel join's
partitions, the numbering of its chunks when its shared table is sized,
the handing on of its value chunks and the free of its
shared table and of its rounds, the release of a join's spilled values,
every loop over a Parquet table's files or row groups, at planning, in a
scan, in the setup of a parallel scan and in ANALYZE, the making of the
rows ANALYZE samples, and the making of the set of an `IN` or `ANY`
condition, in an expression and in a Parquet scan's clause. Where such
work calls the core's own sort, the cancel SHALL come as soon as that
sort checks.

#### Scenario: A cancel at the first turn of long work
- **WHEN** a statement runs one of these over an input of many pieces
  or turns, and a cancel becomes pending at its first piece or turn
- **THEN** the statement fails with SQLSTATE 57014 after that piece or
  turn
- **Verified by:** pending

#### Scenario: A cancel during the last piece
- **WHEN** a cancel becomes pending during the last piece of a call in
  pieces, or during the one piece of a call over a small input
- **THEN** the statement fails with SQLSTATE 57014 before the work
  that follows the call
- **Verified by:** pending

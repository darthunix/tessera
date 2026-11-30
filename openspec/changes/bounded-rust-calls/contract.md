# bounded-calls: the architecture contract

`bounded-calls` bounds the work that Tessera does between two checks
for interrupts, so that a query ends soon after a cancel. A check can
happen only in C, so Rust's calls and C's loops must come back to one
often. These rules keep every long work in one mechanism that its
proofs cover, and keep the list of entry points whole. Each rule says
what must not happen and why; how the code is laid out is left to the
work.

## Rules

### Every entry point is listed
Every C entry point that the built Rust libraries define is named, with
its class, in the list of entry points, and the list names no other, so
that no entry point escapes the question of its bound.
- **Checked by:**
  `.github/scripts/check-entry-points.sh::defined by a library, not in`

### A class is read in the code
No entry point holds a class that its code does not keep, so that a
call over a whole input is not hidden behind the class of a batch.
- **Checked by:** agent review — for the whole list at its first
  commit, and after for every entry point whose line, code, or code it
  calls a change touches, read that code and report the entry point's
  class with the loop or the argument that bounds it, as a path and a
  line; report each one whose class the code does not keep

### One way to work in pieces
Every call in pieces among Tessera's entry points runs through the one
driver of `tessera-core`, and is run by its C callers through the one
loop macro, so that what the proofs show of the driver holds for every
call. A crate meant for use outside Tessera keeps its own resumable
forms and their loop in one call, which depend on no crate of Tessera.
- **Checked by:** agent review — list every entry point of class
  `pieces`, with the machine and the driver it runs, and every C caller
  of it, with its use of the loop macro; report each one that loops by
  itself, or is called outside the macro

### A turn at every turn
A loop in C whose count of turns grows with an input checks for
interrupts at each turn, through the runtime's turn and its loop's
name, so that a cancel ends it and a test can reach it by name; the
work of one turn is bounded too. A loop needs no turn of its own when
its turns are bounded by a batch, a chunk, a page or another unit the
spec names, when every turn calls a node of the executor, whose call
checks, or when the map of the design accepts it for a reason of its
closed list; a turn never hides a pass over a whole input that the map
does not name.
- **Checked by:** agent review — for every loop in `nodes/`,
  `runtime/`, `parquet/`, `bridge/` and `kernels/` at the first commit
  of the list, and after
  for every loop a change adds or changes, report its bound, and its
  turn with its loop name or the accepted bound that makes a turn
  needless, as a path and a line; report each loop with neither, and
  each turn whose own work grows with an input

### Rust looks, C checks
Rust reads the flag of a pending interrupt only through the pointer a
call is given, by a volatile read after a piece, never writes it, and
never calls PostgreSQL to check, so that an error never leaves through
Rust's frames.
- **Checked by:** agent review — list every use of a pending flag in
  `crates/`, each with the call it is in; report any read that is not a
  volatile read of the call's own argument after a piece, any
  reference made to the flag, and any write

## Forecast

### A new long call
A new kernel that works over a whole input, such as a window function or
a new pass over a table, touches its own machine, its line in the list
of entry points, its entry point, its header's constant of words and
its caller in C: no
change of the driver, the loop macro or the protocol.

### A smaller unit of a Parquet file
Pieces inside one row group of a Parquet file touch the reader of
`tessera-parquet`, its entry point and the scan of the Parquet module;
the driver and the loop macro serve it as they are.

### Interrupts on another platform
A platform where a check reads more than `InterruptPending`, as Windows
does, touches the C side that passes the flag and the loop macro; the
Rust side still reads one flag.

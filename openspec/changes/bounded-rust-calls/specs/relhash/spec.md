# Spec Delta

## ADDED Requirements

### Requirement: The passes over a whole table in pieces
The regrowth, the clearing of a key, and the filling and the shared
build of a Bloom filter SHALL each have a resumable form, one bounded
piece a call over a cursor its caller holds, which takes no memory; the
pass in one call SHALL be that form run to its end. The scan of a
table's records SHALL also have a form that stops at the end of a
chunk, of which the scan of today is the run to its end with the same
cursor. The documentation
of [`Pass`](../../../crates/relhash/src/table/pass.rs),
[`TableMut`](../../../crates/relhash/src/table/mod.rs),
[`Table`](../../../crates/relhash/src/table/mod.rs) and
[`SharedFilter`](../../../crates/relhash/src/table/bloom.rs) SHALL hold
the rules of each form: its cursor, its pieces and their bounds, what
may run between two pieces, and what a pass left half done leaves.

#### Scenario: Pieces give the result of the pass in one call
- **WHEN** a resumable pass, or the scan that stops at a chunk's end,
  runs over any table within the bounds of its proof, one piece a call
- **THEN** the table, its index, its filter and the records visited end
  as a model of the pass says, written apart from the code, and as the
  pass in one call leaves them
- **Verified by:** pending

#### Scenario: A cursor no pass wrote
- **WHEN** a resumable pass is given a cursor of any value
- **THEN** it fails with a wrong call, or ends after a count of pieces
  bounded by the table's chunks and bytes, and reads and writes no
  memory but the table's blocks, the cursor and the outputs its caller
  gives
- **Verified by:** pending

#### Scenario: A shared filter built in pieces in the model
- **WHEN** the participant that claimed a shared filter adds, in two
  pieces, records whose hashes set different bits, while another
  participant probes; and when the claimant stops after the first piece
- **THEN** the other never finds the filter ready before the second
  piece, and both hashes pass once it is; and a filter whose claimant
  stopped is never ready
- **Verified by:** pending

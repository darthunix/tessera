# relkernels

The inner loops of a relational engine that runs a query a batch at a
time, where a batch is a group of rows kept by columns. The functions,
called kernels, filter, compute, add up, hash and look up integers,
compute exactly with decimals of at most 18 digits, and compare, match
and cut strings. Integers go through vector code, NEON or AVX2, 64 rows
at once, where a column's storage allows it.

- **The caller's columns.** A kernel of integers reads a column through
  the trait `ColumnReader`, which the caller implements over its own
  storage. One value a row is enough; a column that keeps its values in
  an array can hand over 64 of them for the vector code. The kernels of
  decimals and of strings ask for a row's value through small traits of
  their own.
- **Masks of rows.** Which rows a call looks at, and which of them are
  not NULL, are masks with a bit a row. A filter clears the bits of the
  rows that fail it.
- **No guesses.** A decimal of more digits, or a string the caller
  cannot give in place, is left to the caller, and a mask tells which
  rows those are. An overflow of integers or a zero divisor fails the
  call, with an error of a type of its own.
- **No memory allocated.** The results go to arrays of the caller. Only
  an error and the parsing or the copy of a LIKE pattern may allocate.

Where SQL engines differ, such as in the rounding of a decimal or in the
trailing spaces of `char(n)`, the results are PostgreSQL's, and the text
of the function says so.

relkernels holds the kernels of [Tessera], batch execution for
PostgreSQL, that any engine can use. It depends on nothing of Tessera
but its hash table, [relhash], whose masks of rows it takes. Like it, it
builds for targets of 64-bit pointers alone.

## An example

`SELECT sum(price) ... WHERE quantity >= 10` over a batch of four rows,
in columns of the caller's own form: an `Option` a row, `None` for NULL.

```rust
use anyhow::{Context, Result};
use relkernels::int32::{CompareOp, filter, sum};
use relkernels::{ColumnReader, RowMask, WordValues};

struct Column(Vec<Option<i32>>);

impl ColumnReader for Column {
    type Value = i32;

    fn nrows(&self) -> usize {
        self.0.len()
    }

    fn get(&self, row: usize) -> Result<Option<i32>> {
        self.0.get(row).copied().context("a row past the column")
    }

    // The rows of one word of 64 whose bits `selected` has. Every row of
    // this column is ready to be read, which the full mask says.
    fn word_values(
        &self,
        word: usize,
        selected: u64,
    ) -> Result<impl Iterator<Item = (usize, Option<i32>)>> {
        WordValues::try_new(self.nrows(), word, selected, u64::MAX, |row| self.0[row])
    }
}

fn main() -> Result<()> {
    let quantity = Column(vec![Some(12), Some(3), None, Some(40)]);
    let price = Column(vec![Some(100), Some(7), Some(9), Some(250)]);

    // Every row of the batch, and then those that pass the filter.
    let mut words = [0b1111];
    let mut rows = RowMask::try_new(4, &mut words)?;
    filter(&quantity, &mut rows, CompareOp::Ge, 10)?;
    assert_eq!(rows.as_view().selected_rows().collect::<Vec<_>>(), [0, 3]);

    assert_eq!(sum(&price, &rows.as_view())?, Some(350));
    Ok(())
}
```

[Tessera]: https://github.com/darthunix/tessera
[relhash]: https://github.com/darthunix/tessera/tree/main/crates/relhash

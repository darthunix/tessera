## MODIFIED Requirements

### Requirement: String functions over bytes
The kernels of `length`, `char_length`, `octet_length`, `LIKE`,
`NOT LIKE`, `starts_with`, `=`, `<>`, `substr`, `left`, `right`,
`ltrim`, `rtrim`, `btrim`, `regexp_replace` without flags and with its
flags, a start and a count, `~`, `!~`, `~*`, `!~*`, `regexp_like` and
`regexp_match` without flags and with them, a subscript of
`regexp_match` and `substring` by a pattern over `text` SHALL take a
string argument in the bytes form as well as a column of `Datum`
values, and SHALL give for it the results they give for the same values
as `Datum`s. An expression of Tessera SHALL pass a column
it reads unchanged from its input to such a kernel in the bytes form
where the input offers it.

#### Scenario: Functions of a Parquet column
- **WHEN** queries over the Parquet table compute each of these
  functions of a `text` column, holding ASCII and multibyte UTF-8,
  `NULL` rows and empty strings, in a grouping's aggregate, in a
  filter and in an output column
- **THEN** their results are those of the core
- **Verified by:**
  `test/sql/parquet.sql::-- spec: string-bytes/Functions of a Parquet column`

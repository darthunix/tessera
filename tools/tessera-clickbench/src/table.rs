//! The table `hits` kept in the database itself, `tbl.hits`, for a
//! server without the wrapper of Parquet, such as Greengage, or to
//! measure Tessera on a storage of the server's: made with the columns of
//! `bench/clickbench/create.sql` and loaded from ClickBench's files by
//! COPY, each value as the foreign table gives it.

use std::fmt::Write as _;
use std::fs::File;
use std::io::Write as _;
use std::path::PathBuf;
use std::time::Instant;

use anyhow::{Context, Result, bail, ensure};
use arrow_array::cast::AsArray;
use arrow_array::types::{
    Int8Type, Int16Type, Int32Type, Int64Type, UInt8Type, UInt16Type, UInt32Type, UInt64Type,
};
use arrow_array::{Array, RecordBatch};
use parquet::arrow::arrow_reader::{ArrowReaderOptions, ParquetRecordBatchReaderBuilder};

/// How the table keeps its rows: PostgreSQL's heap, or Greengage's
/// append-optimized tables by row or by column.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Storage {
    Heap,
    AoRow,
    AoColumn,
}

impl Storage {
    pub fn name(self) -> &'static str {
        match self {
            Storage::Heap => "heap",
            Storage::AoRow => "ao-row",
            Storage::AoColumn => "ao-column",
        }
    }

    /// The table access method that makes it.
    fn method(self) -> &'static str {
        match self {
            Storage::Heap => "heap",
            Storage::AoRow => "ao_row",
            Storage::AoColumn => "ao_column",
        }
    }
}

/// The version of the loader's conversion, part of the table's stamp:
/// raise it when a value is written otherwise, so that a table loaded
/// before is loaded anew.
pub const VERSION: u32 = 1;

/// What a value of the files' integers counts, as the option `unit` of
/// the foreign table says.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Unit {
    /// Seconds since 1970-01-01 00:00:00, a `timestamp`.
    Seconds,
    /// Days since 1970-01-01, a `date`.
    Days,
}

/// A column of the table: its name and type, and the file's column it is
/// read from.
#[derive(Debug, Clone, PartialEq)]
pub struct Column {
    pub name: String,
    pub sql_type: String,
    file_column: String,
    unit: Option<Unit>,
}

/// The columns of the foreign table of `create.sql`: one a line, as
/// `name type OPTIONS (column 'Name'[, unit 'seconds'])`.
pub fn columns(create: &str) -> Result<Vec<Column>> {
    let mut columns = Vec::new();
    for line in create.lines() {
        let Some((head, options)) = line.split_once("OPTIONS (column '") else {
            continue;
        };
        let mut words = head.split_whitespace();
        let (Some(name), Some(sql_type)) = (words.next(), words.next()) else {
            bail!("a column of create.sql without its name and type: {line:?}");
        };
        let (file_column, rest) = options
            .split_once('\'')
            .with_context(|| format!("an unclosed column name in {line:?}"))?;
        let unit = match rest.split_once("unit '").map(|(_, unit)| unit) {
            None => None,
            Some(unit) if unit.starts_with("seconds'") => Some(Unit::Seconds),
            Some(unit) if unit.starts_with("days'") => Some(Unit::Days),
            Some(unit) => bail!("an unknown unit in {unit:?}"),
        };
        columns.push(Column {
            name: name.into(),
            sql_type: sql_type.into(),
            file_column: file_column.into(),
            unit,
        });
    }
    if columns.is_empty() {
        bail!("create.sql names no column");
    }
    Ok(columns)
}

/// The statements that make the table, spread over Greengage's segments
/// at random, as no query of ClickBench joins it; `partitioned`, by range
/// of `eventdate`, a partition a day of July 2013, the month every row of
/// ClickBench falls in (a row of another day fails the load).
pub fn create(columns: &[Column], storage: Storage, greengage: bool, partitioned: bool) -> String {
    let list = columns
        .iter()
        .map(|column| format!("    {} {}", column.name, column.sql_type))
        .collect::<Vec<_>>()
        .join(",\n");
    let spread = if greengage {
        " DISTRIBUTED RANDOMLY"
    } else {
        ""
    };
    if !partitioned {
        return format!(
            "CREATE TABLE tbl.hits (\n{list}\n) USING {}{spread}",
            storage.method()
        );
    }
    let mut sql =
        format!("CREATE TABLE tbl.hits (\n{list}\n){spread} PARTITION BY RANGE (eventdate)");
    for day in 1..=31 {
        let next = if day == 31 {
            "2013-08-01".to_string()
        } else {
            format!("2013-07-{:02}", day + 1)
        };
        sql += &format!(
            ";\nCREATE TABLE tbl.hits_2013_07_{day:02} PARTITION OF tbl.hits \
             FOR VALUES FROM ('2013-07-{day:02}') TO ('{next}') USING {}",
            storage.method()
        );
    }
    sql
}

/// Copies the rows of `files` into the table, a COPY a file, and returns
/// the rows copied.
pub fn load(client: &mut postgres::Client, columns: &[Column], files: &[PathBuf]) -> Result<u64> {
    let mut total = 0;
    for file in files {
        let start = Instant::now();
        // As the wrapper does: the Parquet types, not an Arrow schema
        // that the file may carry.
        let reader = ParquetRecordBatchReaderBuilder::try_new_with_options(
            File::open(file).with_context(|| format!("cannot open {}", file.display()))?,
            ArrowReaderOptions::new().with_skip_arrow_metadata(true),
        )?
        .with_batch_size(8192)
        .build()?;
        let mut writer = client.copy_in("COPY tbl.hits FROM STDIN")?;
        let mut buffer = Vec::with_capacity(1 << 20);
        let mut rows = 0u64;
        for batch in reader {
            let batch = batch?;
            rows += write_batch(&mut buffer, &batch, columns)?;
            if buffer.len() >= 1 << 20 {
                writer.write_all(&buffer)?;
                buffer.clear();
            }
        }
        writer.write_all(&buffer)?;
        let copied = writer.finish()?;
        if copied != rows {
            bail!("{}: copied {copied} rows of {rows}", file.display());
        }
        println!(
            "  {} rows of {} in {:.1} s",
            rows,
            file.display(),
            start.elapsed().as_secs_f64()
        );
        total += rows;
    }
    Ok(total)
}

/// A column of a batch, as it is read.
enum Values<'a> {
    I8(&'a arrow_array::PrimitiveArray<Int8Type>),
    I16(&'a arrow_array::PrimitiveArray<Int16Type>),
    I32(&'a arrow_array::PrimitiveArray<Int32Type>),
    I64(&'a arrow_array::PrimitiveArray<Int64Type>),
    U8(&'a arrow_array::PrimitiveArray<UInt8Type>),
    U16(&'a arrow_array::PrimitiveArray<UInt16Type>),
    U32(&'a arrow_array::PrimitiveArray<UInt32Type>),
    U64(&'a arrow_array::PrimitiveArray<UInt64Type>),
    Bytes(&'a arrow_array::BinaryArray),
    LargeBytes(&'a arrow_array::LargeBinaryArray),
    BytesView(&'a arrow_array::BinaryViewArray),
    Text(&'a arrow_array::StringArray),
    LargeText(&'a arrow_array::LargeStringArray),
    TextView(&'a arrow_array::StringViewArray),
}

impl<'a> Values<'a> {
    fn of(array: &'a dyn Array, name: &str) -> Result<Values<'a>> {
        Ok(if let Some(a) = array.as_primitive_opt::<Int8Type>() {
            Values::I8(a)
        } else if let Some(a) = array.as_primitive_opt::<Int16Type>() {
            Values::I16(a)
        } else if let Some(a) = array.as_primitive_opt::<Int32Type>() {
            Values::I32(a)
        } else if let Some(a) = array.as_primitive_opt::<Int64Type>() {
            Values::I64(a)
        } else if let Some(a) = array.as_primitive_opt::<UInt8Type>() {
            Values::U8(a)
        } else if let Some(a) = array.as_primitive_opt::<UInt16Type>() {
            Values::U16(a)
        } else if let Some(a) = array.as_primitive_opt::<UInt32Type>() {
            Values::U32(a)
        } else if let Some(a) = array.as_primitive_opt::<UInt64Type>() {
            Values::U64(a)
        } else if let Some(a) = array.as_binary_opt::<i32>() {
            Values::Bytes(a)
        } else if let Some(a) = array.as_binary_opt::<i64>() {
            Values::LargeBytes(a)
        } else if let Some(a) = array.as_binary_view_opt() {
            Values::BytesView(a)
        } else if let Some(a) = array.as_string_opt::<i32>() {
            Values::Text(a)
        } else if let Some(a) = array.as_string_opt::<i64>() {
            Values::LargeText(a)
        } else if let Some(a) = array.as_string_view_opt() {
            Values::TextView(a)
        } else {
            bail!("the column {name} is of {}", array.data_type())
        })
    }

    /// The integer of `row`, or none for bytes.
    fn integer(&self, row: usize) -> Option<i128> {
        Some(match self {
            Values::I8(a) => a.value(row).into(),
            Values::I16(a) => a.value(row).into(),
            Values::I32(a) => a.value(row).into(),
            Values::I64(a) => a.value(row).into(),
            Values::U8(a) => a.value(row).into(),
            Values::U16(a) => a.value(row).into(),
            Values::U32(a) => a.value(row).into(),
            Values::U64(a) => a.value(row).into(),
            _ => return None,
        })
    }

    fn bytes(&self, row: usize) -> &[u8] {
        match self {
            Values::Bytes(a) => a.value(row),
            Values::LargeBytes(a) => a.value(row),
            Values::BytesView(a) => a.value(row),
            Values::Text(a) => a.value(row).as_bytes(),
            Values::LargeText(a) => a.value(row).as_bytes(),
            Values::TextView(a) => a.value(row).as_bytes(),
            _ => &[],
        }
    }
}

/// Appends the rows of `batch` to `out` in COPY's text format, the
/// columns in the table's order; returns how many.
fn write_batch(out: &mut Vec<u8>, batch: &RecordBatch, columns: &[Column]) -> Result<u64> {
    let schema = batch.schema();
    let mut values = Vec::with_capacity(columns.len());
    for column in columns {
        let index = schema
            .index_of(&column.file_column)
            .with_context(|| format!("the files have no column {}", column.file_column))?;
        let array = batch.column(index);
        let value = Values::of(array.as_ref(), &column.file_column)?;
        // The wrapper's own rule: days of an integer of at most 32 bits,
        // seconds of a 64-bit one.
        let fits = match column.unit {
            None => true,
            Some(Unit::Days) => matches!(
                value,
                Values::I8(_)
                    | Values::I16(_)
                    | Values::I32(_)
                    | Values::U8(_)
                    | Values::U16(_)
                    | Values::U32(_)
            ),
            Some(Unit::Seconds) => matches!(value, Values::I64(_)),
        };
        ensure!(
            fits,
            "the column {} is of {}, which the wrapper counts no {:?} of",
            column.file_column,
            array.data_type(),
            column.unit
        );
        values.push((value, array, column.unit));
    }
    let mut text = String::new();
    for row in 0..batch.num_rows() {
        for (i, (value, array, unit)) in values.iter().enumerate() {
            if i > 0 {
                out.push(b'\t');
            }
            if array.is_null(row) {
                out.extend_from_slice(b"\\N");
                continue;
            }
            match (value.integer(row), unit) {
                (Some(n), None) => {
                    text.clear();
                    let _ = write!(text, "{n}");
                    out.extend_from_slice(text.as_bytes());
                }
                (Some(n), Some(unit)) => {
                    text.clear();
                    time(&mut text, n, *unit);
                    out.extend_from_slice(text.as_bytes());
                }
                (None, _) => escape(out, value.bytes(row)),
            }
        }
        out.push(b'\n');
    }
    Ok(batch.num_rows() as u64)
}

/// A count of seconds or days since 1970-01-01 as a `timestamp` or a
/// `date`, in the ISO form PostgreSQL reads.
fn time(out: &mut String, n: i128, unit: Unit) {
    let n = n as i64;
    let (days, seconds) = match unit {
        Unit::Seconds => (n.div_euclid(86_400), n.rem_euclid(86_400)),
        Unit::Days => (n, 0),
    };
    let (year, month, day) = civil(days);
    // PostgreSQL has no year 0: it is 1 BC.
    let era = if year > 0 { year } else { 1 - year };
    let _ = write!(out, "{era:04}-{month:02}-{day:02}");
    if unit == Unit::Seconds {
        let _ = write!(
            out,
            " {:02}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        );
    }
    if year <= 0 {
        out.push_str(" BC");
    }
}

/// The year, month and day of a day since 1970-01-01, in the proleptic
/// Gregorian calendar (Howard Hinnant's `civil_from_days`).
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// Appends bytes as a value of COPY's text format: a backslash, a tab, a
/// newline and a carriage return escaped.
fn escape(out: &mut Vec<u8>, bytes: &[u8]) {
    for &byte in bytes {
        match byte {
            b'\\' => out.extend_from_slice(b"\\\\"),
            b'\t' => out.extend_from_slice(b"\\t"),
            b'\n' => out.extend_from_slice(b"\\n"),
            b'\r' => out.extend_from_slice(b"\\r"),
            _ => out.push(byte),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    use arrow_array::{ArrayRef, BinaryArray, Int16Array, Int64Array, UInt16Array};

    #[test]
    fn the_columns_of_create_sql() {
        let create = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../bench/clickbench/create.sql"),
        )
        .unwrap();
        let columns = columns(&create).unwrap();
        assert_eq!(columns.len(), 105);
        assert_eq!(columns[0].name, "watchid");
        assert_eq!(columns[0].file_column, "WatchID");
        let time = columns.iter().find(|c| c.name == "eventtime").unwrap();
        assert_eq!(
            (time.sql_type.as_str(), time.unit),
            ("timestamp", Some(Unit::Seconds))
        );
        let date = columns.iter().find(|c| c.name == "eventdate").unwrap();
        assert_eq!(date.unit, Some(Unit::Days));
        let made = super::create(&columns, Storage::AoColumn, true, false);
        assert!(made.starts_with("CREATE TABLE tbl.hits (\n    watchid bigint,\n"));
        assert!(made.ends_with("    clid integer\n) USING ao_column DISTRIBUTED RANDOMLY"));
        let parted = super::create(&columns, Storage::AoRow, false, true);
        assert!(parted.contains("    clid integer\n) PARTITION BY RANGE (eventdate);\n"));
        assert_eq!(parted.matches("PARTITION OF tbl.hits").count(), 31);
        assert!(parted.contains(
            "tbl.hits_2013_07_01 PARTITION OF tbl.hits \
             FOR VALUES FROM ('2013-07-01') TO ('2013-07-02') USING ao_row;"
        ));
        assert!(parted.ends_with("FROM ('2013-07-31') TO ('2013-08-01') USING ao_row"));
    }

    #[test]
    fn times_read_as_postgresql_writes_them() {
        let text = |n, unit| {
            let mut out = String::new();
            time(&mut out, n, unit);
            out
        };
        // SELECT 'epoch'::timestamp + n * interval '1 second', and
        // '2013-07-15'::date - '1970-01-01'::date = 15901.
        assert_eq!(text(15_901, Unit::Days), "2013-07-15");
        assert_eq!(text(-25_508, Unit::Days), "1900-03-01");
        assert_eq!(text(1_373_878_925, Unit::Seconds), "2013-07-15 09:02:05");
        assert_eq!(text(-1, Unit::Seconds), "1969-12-31 23:59:59");
        assert_eq!(text(0, Unit::Seconds), "1970-01-01 00:00:00");
        // '0001-01-01 BC'::date - '1970-01-01'::date = -719528.
        assert_eq!(text(-719_528, Unit::Days), "0001-01-01 BC");
        assert_eq!(
            text(-719_528 * 86_400 - 1, Unit::Seconds),
            "0002-12-31 23:59:59 BC"
        );
    }

    #[test]
    fn a_batch_becomes_copy_text() {
        let columns = columns(
            "    a bigint OPTIONS (column 'A'),\n\
             \x20   t text OPTIONS (column 'T'),\n\
             \x20   d date OPTIONS (column 'D', unit 'days'),\n\
             \x20   s smallint OPTIONS (column 'S')",
        )
        .unwrap();
        let batch = RecordBatch::try_from_iter([
            (
                "S",
                Arc::new(Int16Array::from(vec![Some(-3), None])) as ArrayRef,
            ),
            (
                "A",
                Arc::new(Int64Array::from(vec![1, i64::MAX])) as ArrayRef,
            ),
            (
                "T",
                Arc::new(BinaryArray::from(vec![
                    &b"tab\there"[..],
                    &b"back\\slash\nline"[..],
                ])) as ArrayRef,
            ),
            (
                "D",
                Arc::new(UInt16Array::from(vec![15_901, 0])) as ArrayRef,
            ),
        ])
        .unwrap();
        let mut out = Vec::new();
        assert_eq!(write_batch(&mut out, &batch, &columns).unwrap(), 2);
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "1\ttab\\there\t2013-07-15\t-3\n\
             9223372036854775807\tback\\\\slash\\nline\t1970-01-01\t\\N\n"
        );
        let days = super::columns("    d date OPTIONS (column 'D', unit 'days')").unwrap();
        let wide =
            RecordBatch::try_from_iter([("D", Arc::new(Int64Array::from(vec![0])) as ArrayRef)])
                .unwrap();
        assert!(write_batch(&mut Vec::new(), &wide, &days).is_err());
    }
}

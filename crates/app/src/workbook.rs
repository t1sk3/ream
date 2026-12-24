//! Spreadsheets of Excel and LibreOffice, read for the values of their
//! cells. A linked table reads them through a CSV file that Ream writes
//! next to them; Ream never writes to a spreadsheet itself.

use std::{
    fs::{self, File},
    path::Path,
};

use anyhow::{Context as _, Result, bail, ensure};
use calamine::{Data, Range, Reader as _, open_workbook_auto};

/// What Ream reads as a spreadsheet.
pub const ENDINGS: [&str; 5] = ["xlsx", "xlsm", "xlsb", "xls", "ods"];
/// Spreadsheets come from others too, so they are not trusted to be small.
const MAX_FILE: u64 = 50 * 1024 * 1024;
/// What the parts of a packed spreadsheet may become, unpacked.
const MAX_UNPACKED: u64 = 400 * 1024 * 1024;
const MAX_ROWS: u32 = 200_000;
const MAX_COLUMNS: u32 = 200;

pub fn is_workbook(path: &Path) -> bool {
    path.extension().is_some_and(|it| {
        let ending = it.to_string_lossy().to_ascii_lowercase();
        ENDINGS.contains(&ending.as_str())
    })
}

/// The names of the sheets, in their order.
pub fn sheets(path: &Path) -> Result<Vec<String>> {
    check_size(path)?;
    let workbook = open_workbook_auto(path).with_context(|| tr!("It cannot be read"))?;
    Ok(workbook.sheet_names())
}

/// Cells of a sheet, from the first to the last, both included; counted
/// from 0, as `(row, column)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cells {
    pub first: (u32, u32),
    pub last: (u32, u32),
}

impl Cells {
    /// `A1:D20`, `b2:c3`, or one cell such as `C4`. Empty is `None`: all
    /// cells that have something.
    pub fn parse(text: &str) -> Result<Option<Self>> {
        let text = text.trim().replace('$', "");
        if text.is_empty() {
            return Ok(None);
        }
        let (first, last) = text.split_once(':').unwrap_or((&text, &text));
        let (first, last) = (cell(first)?, cell(last)?);
        let cells = Self {
            first: (first.0.min(last.0), first.1.min(last.1)),
            last: (first.0.max(last.0), first.1.max(last.1)),
        };
        Ok(Some(cells))
    }
}

/// `B3` as `(2, 1)`.
fn cell(text: &str) -> Result<(u32, u32)> {
    let text = text.trim();
    let split = text
        .find(|it: char| it.is_ascii_digit())
        .unwrap_or(text.len());
    let (letters, digits) = text.split_at(split);
    let bad = || anyhow::anyhow!(tr!("“{cell}” is not a cell such as B3", cell = text));
    ensure!(
        !letters.is_empty()
            && letters.len() <= 3
            && letters.chars().all(|it| it.is_ascii_alphabetic()),
        bad()
    );
    let row: u32 = digits.parse().map_err(|_| bad())?;
    ensure!(row >= 1, bad());
    let column = letters
        .to_ascii_uppercase()
        .bytes()
        .fold(0u32, |sum, it| sum * 26 + u32::from(it - b'A' + 1));
    Ok((row - 1, column - 1))
}

/// The values of `sheet` in `path`, as text, within `cells` or else all
/// that have something. Numbers have a decimal comma if `decimal_comma`.
/// Formulas give the value that was saved last: Ream calculates nothing.
pub fn read(
    path: &Path,
    sheet: &str,
    cells: Option<Cells>,
    decimal_comma: bool,
) -> Result<Vec<Vec<String>>> {
    check_size(path)?;
    let mut workbook = open_workbook_auto(path).with_context(|| tr!("It cannot be read"))?;
    let range = workbook
        .worksheet_range(sheet)
        .with_context(|| tr!("It has no sheet “{sheet}”", sheet = sheet))?;
    Ok(rows_of(&range, cells, decimal_comma))
}

fn rows_of(range: &Range<Data>, cells: Option<Cells>, decimal_comma: bool) -> Vec<Vec<String>> {
    let (Some(start), Some(end)) = (range.start(), range.end()) else {
        return Vec::new();
    };
    let Cells { first, last } = cells.unwrap_or(Cells {
        first: start,
        last: end,
    });
    let last = (
        last.0.min(first.0 + MAX_ROWS - 1),
        last.1.min(first.1 + MAX_COLUMNS - 1),
    );
    let mut rows: Vec<Vec<String>> = (first.0..=last.0)
        .map(|row| {
            (first.1..=last.1)
                .map(|column| {
                    range
                        .get_value((row, column))
                        .map_or(String::new(), |it| text_of(it, decimal_comma))
                })
                .collect()
        })
        .collect();
    // Empty rows and columns at the end are of no use in a table.
    while rows
        .last()
        .is_some_and(|it| it.iter().all(String::is_empty))
    {
        rows.pop();
    }
    let used = rows
        .iter()
        .map(|row| {
            row.iter()
                .rposition(|it| !it.is_empty())
                .map_or(0, |it| it + 1)
        })
        .max()
        .unwrap_or(0);
    for row in &mut rows {
        row.truncate(used);
    }
    rows
}

/// A cell as the spreadsheet would show it without its number format.
fn text_of(data: &Data, decimal_comma: bool) -> String {
    match data {
        Data::Empty => String::new(),
        Data::String(text) => text.clone(),
        Data::Int(number) => number.to_string(),
        Data::Float(number) => number_text(*number, decimal_comma),
        Data::Bool(true) => "TRUE".into(),
        Data::Bool(false) => "FALSE".into(),
        Data::DateTime(when) if when.is_duration() => {
            let seconds = (when.as_f64() * 86_400.0).round() as i64;
            let sign = if seconds < 0 { "-" } else { "" };
            let seconds = seconds.abs();
            format!(
                "{sign}{}:{:02}:{:02}",
                seconds / 3600,
                seconds / 60 % 60,
                seconds % 60
            )
        }
        Data::DateTime(when) => {
            let (year, month, day, hour, minute, second, _) = when.to_ymd_hms_milli();
            let date = format!("{year:04}-{month:02}-{day:02}");
            let time = if second > 0 {
                format!("{hour:02}:{minute:02}:{second:02}")
            } else {
                format!("{hour:02}:{minute:02}")
            };
            if when.as_f64() < 1.0 {
                time
            } else if (hour, minute, second) == (0, 0, 0) {
                date
            } else {
                format!("{date} {time}")
            }
        }
        Data::DateTimeIso(text) | Data::DurationIso(text) => text.clone(),
        Data::Error(error) => error.to_string(),
    }
}

/// With at most 15 significant digits, as Excel shows them, so that
/// `0.1 + 0.2` is `0.3`.
fn number_text(number: f64, decimal_comma: bool) -> String {
    if !number.is_finite() {
        return number.to_string();
    }
    let rounded: f64 = format!("{number:.14e}").parse().unwrap_or(number);
    let text = rounded.to_string();
    // `{}` never writes an exponent; very small or large numbers keep one.
    let text = if text.len() > 20 {
        format!("{rounded:e}")
    } else {
        text
    };
    if decimal_comma {
        text.replace('.', ",")
    } else {
        text
    }
}

/// The rows as a CSV file: separated by semicolons with a decimal comma,
/// as spreadsheets in such languages write it, and else by commas.
pub fn to_csv(rows: &[Vec<String>], decimal_comma: bool) -> Result<String> {
    let mut writer = csv::WriterBuilder::new()
        .delimiter(if decimal_comma { b';' } else { b',' })
        .flexible(true)
        .from_writer(Vec::new());
    for row in rows {
        writer.write_record(row)?;
    }
    Ok(String::from_utf8(writer.into_inner()?)?)
}

/// Refuses files that are too large to read safely, also once unpacked:
/// `.xlsx` and `.ods` files are ZIP archives.
fn check_size(path: &Path) -> Result<()> {
    let size = fs::metadata(path)?.len();
    if size > MAX_FILE {
        bail!(tr!(
            "It is larger than {size} MB, too large to read",
            size = MAX_FILE / 1024 / 1024
        ));
    }
    let Ok(mut archive) = zip::ZipArchive::new(File::open(path)?) else {
        // `.xls` is no archive.
        return Ok(());
    };
    let mut unpacked = 0u64;
    for index in 0..archive.len() {
        unpacked += archive.by_index_raw(index).map_or(0, |it| it.size());
    }
    if unpacked > MAX_UNPACKED {
        bail!(tr!(
            "Unpacked it would be larger than {size} MB, too large to read",
            size = MAX_UNPACKED / 1024 / 1024
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use calamine::{ExcelDateTime, ExcelDateTimeType};

    #[test]
    fn cells_are_read_as_excel_names_them() {
        assert_eq!(cell("A1").unwrap(), (0, 0));
        assert_eq!(cell("b3").unwrap(), (2, 1));
        assert_eq!(cell("AA10").unwrap(), (9, 26));
        for bad in ["", "A", "1", "A0", "ABCD1", "A-1", "Ä1"] {
            assert!(cell(bad).is_err(), "{bad}");
        }
        let cells = Cells::parse(" $D$20:a1 ").unwrap().unwrap();
        assert_eq!((cells.first, cells.last), ((0, 0), (19, 3)));
        assert_eq!(Cells::parse("").unwrap(), None);
        let one = Cells::parse("C4").unwrap().unwrap();
        assert_eq!(one.first, one.last);
    }

    #[test]
    fn values_are_shown_without_their_format() {
        assert_eq!(text_of(&Data::Float(0.1 + 0.2), false), "0.3");
        assert_eq!(text_of(&Data::Float(3.0), false), "3");
        assert_eq!(text_of(&Data::Float(-1234.5), true), "-1234,5");
        assert_eq!(text_of(&Data::Float(1e-12), false), "0.000000000001");
        assert_eq!(text_of(&Data::Float(2.5e-30), false), "2.5e-30");
        assert_eq!(text_of(&Data::Int(7), true), "7");
        assert_eq!(text_of(&Data::Bool(true), false), "TRUE");
        let date = ExcelDateTime::new(45943.5, ExcelDateTimeType::DateTime, false);
        assert_eq!(text_of(&Data::DateTime(date), false), "2025-10-13 12:00");
        let day = ExcelDateTime::new(45943.0, ExcelDateTimeType::DateTime, false);
        assert_eq!(text_of(&Data::DateTime(day), false), "2025-10-13");
        let time = ExcelDateTime::new(0.75, ExcelDateTimeType::DateTime, false);
        assert_eq!(text_of(&Data::DateTime(time), false), "18:00");
        let long = ExcelDateTime::new(1.5, ExcelDateTimeType::TimeDelta, false);
        assert_eq!(text_of(&Data::DateTime(long), false), "36:00:00");
    }

    #[test]
    fn csv_files_follow_the_decimal_sign() {
        let rows = vec![
            vec!["Name".to_owned(), "Mean".to_owned()],
            vec!["a; b".to_owned(), "0,5".to_owned()],
        ];
        assert_eq!(to_csv(&rows, true).unwrap(), "Name;Mean\n\"a; b\";0,5\n");
        assert_eq!(to_csv(&rows, false).unwrap(), "Name,Mean\na; b,\"0,5\"\n");
    }

    #[test]
    fn empty_rows_and_columns_at_the_end_go() {
        let mut range = Range::new((1, 1), (4, 4));
        range.set_value((1, 1), Data::String("x".into()));
        range.set_value((2, 2), Data::Float(2.5));
        let rows = rows_of(&range, None, false);
        assert_eq!(
            rows,
            [
                vec!["x".to_owned(), String::new()],
                vec![String::new(), "2.5".into()]
            ]
        );
        let some = Cells::parse("C3:F9").unwrap();
        assert_eq!(rows_of(&range, some, true), [vec!["2,5".to_owned()]]);
    }

    /// Made by LibreOffice from one sheet with formulas, an accent and a
    /// date, as Excel, as LibreOffice and as Excel before 2007.
    #[test]
    fn spreadsheets_of_each_kind_are_read() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../docs/how-to/examples/stata-and-excel/data");
        for ending in ["xlsx", "ods", "xls"] {
            let path = folder.join(format!("survey.{ending}"));
            assert!(is_workbook(&path));
            assert_eq!(sheets(&path).unwrap(), ["Results", "Notes"], "{ending}");
            let rows = read(&path, "Results", None, true).unwrap();
            assert_eq!(rows[0], ["Region", "Mean", "Count", "Total"], "{ending}");
            // The formula gives the value that was saved.
            assert_eq!(rows[1], ["Liège", "0,62", "120", "74,4"], "{ending}");
            assert_eq!(rows.len(), 3, "{ending}");
            let some = Cells::parse("A2:B3").unwrap();
            let rows = read(&path, "Results", some, false).unwrap();
            assert_eq!(rows, [["Liège", "0.62"], ["Gent", "0.585"]], "{ending}");
            let notes = read(&path, "Notes", None, false).unwrap();
            assert_eq!(notes, [["Collected", "2026-03-01"]], "{ending}");
            assert!(read(&path, "Elsewhere", None, false).is_err());
        }
        assert!(!is_workbook(Path::new("survey.csv")));
    }

    #[test]
    fn packed_files_that_are_no_spreadsheet_are_refused() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("big.xlsx");
        let file = File::create(&path).unwrap();
        let mut archive = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        archive.start_file("xl/a.xml", options).unwrap();
        std::io::Write::write_all(&mut archive, b"small").unwrap();
        archive.finish().unwrap();
        assert!(check_size(&path).is_ok());
        assert!(sheets(&path).is_err());
    }
}

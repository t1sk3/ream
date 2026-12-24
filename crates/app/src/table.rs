//! Tables from CSV files: reading, showing and writing them as code.

use std::{borrow::Cow, fs, path::Path, rc::Rc};

use anyhow::{Result, ensure};
use gpui_kit::{
    App, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, component::ActiveTheme as _, div,
    prelude::FluentBuilder as _, px, uniform_list,
};

const MAX_COLUMNS: usize = 200;
const MAX_ROWS: usize = 200_000;
/// A longer one does not belong into the text of a LaTeX document.
const MAX_LATEX_ROWS: usize = 200;

#[derive(Debug)]
pub struct Table {
    rows: Vec<Vec<SharedString>>,
    /// In letters.
    widths: Vec<usize>,
    /// Columns that only have numbers below their first row.
    numbers: Vec<bool>,
    delimiter: u8,
    /// Some rows have more cells than others.
    is_ragged: bool,
    is_cut: bool,
    /// It was read as Windows-1252, as it is not UTF-8.
    is_utf8: bool,
}

/// The text of a data file. Excel's plain "CSV" on Windows writes the
/// older Windows-1252, not UTF-8, so that is read when UTF-8 is not; a
/// file with the mark of UTF-16 is read as that.
pub fn decode(bytes: &[u8]) -> (Cow<'_, str>, bool) {
    let without_mark = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    match std::str::from_utf8(without_mark) {
        Ok(text) => (Cow::Borrowed(text), true),
        Err(_) => {
            let (text, _, _) = encoding_rs::WINDOWS_1252.decode(bytes);
            (text, false)
        }
    }
}

/// Writes a data file again as UTF-8, which Typst needs; returns whether
/// it was not UTF-8 before.
pub fn convert_to_utf8(path: &Path) -> anyhow::Result<bool> {
    let bytes = fs::read(path)?;
    let (text, is_utf8) = decode(&bytes);
    if !is_utf8 {
        fs::write(path, text.as_bytes())?;
    }
    Ok(!is_utf8)
}

impl Table {
    pub fn read(bytes: &[u8]) -> Result<Self> {
        let (text, is_utf8) = decode(bytes);
        let bytes = text.as_bytes();
        let delimiter = delimiter_of(bytes);
        let mut reader = csv::ReaderBuilder::new()
            .delimiter(delimiter)
            .has_headers(false)
            .flexible(true)
            .from_reader(bytes);
        let (mut rows, mut is_ragged, mut is_cut) = (Vec::new(), false, false);
        for record in reader.byte_records() {
            let record = record?;
            if rows.len() == MAX_ROWS {
                is_cut = true;
                break;
            }
            is_cut |= record.len() > MAX_COLUMNS;
            let cells = record.iter().take(MAX_COLUMNS);
            let cells =
                cells.map(|it| SharedString::from(String::from_utf8_lossy(it).into_owned()));
            let cells: Vec<_> = cells.collect();
            is_ragged |= rows
                .first()
                .is_some_and(|it: &Vec<_>| it.len() != cells.len());
            rows.push(cells);
        }
        ensure!(!rows.is_empty(), "it is empty");
        let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
        let mut widths = vec![1; columns];
        let mut numbers = vec![rows.len() > 1; columns];
        for (index, row) in rows.iter().enumerate() {
            for (column, cell) in row.iter().enumerate() {
                widths[column] = widths[column].max(cell.chars().count());
                if index > 0 && !cell.trim().is_empty() && !is_number(cell) {
                    numbers[column] = false;
                }
            }
        }
        Ok(Self {
            rows,
            widths,
            numbers,
            delimiter,
            is_ragged,
            is_cut,
            is_utf8,
        })
    }

    /// Whether the file was UTF-8, which Typst needs.
    pub fn is_utf8(&self) -> bool {
        self.is_utf8
    }

    /// What separates the columns.
    pub fn delimiter(&self) -> char {
        char::from(self.delimiter)
    }

    /// The cells as text, for the table creator.
    pub fn cells(&self) -> Vec<Vec<String>> {
        let rows = self
            .rows
            .iter()
            .map(|row| row.iter().map(|it| it.to_string()).collect());
        rows.collect()
    }

    pub fn info(&self) -> String {
        let (rows, columns) = (self.rows.len(), self.widths.len());
        let cut = if self.is_cut {
            tr!(", not all shown")
        } else {
            ""
        };
        tr!(
            "Table, {rows} rows × {columns} columns{cut}",
            rows = rows,
            columns = columns,
            cut = cut
        )
    }

    /// Code that puts it into a document, or why there is none.
    pub fn code_for(&self, path: &str, language: &str) -> Result<String, &'static str> {
        if self.is_ragged {
            return Err(tr!("Its rows are not equally long"));
        }
        match language {
            "typst" => Ok(self.typst(path)),
            "latex" if self.is_cut || self.rows.len() > MAX_LATEX_ROWS => {
                Err(tr!("It is too long for a LaTeX table"))
            }
            "latex" => Ok(self.latex()),
            _ => Err(tr!("Open a document first")),
        }
    }

    /// Reads the file, so that the document follows its changes.
    fn typst(&self, path: &str) -> String {
        let path = path.replace('\\', "\\\\").replace('"', "\\\"");
        let delimiter = match self.delimiter {
            b',' => "",
            b'\t' => ", delimiter: \"\\t\"",
            _ => ", delimiter: \";\"",
        };
        let align = self
            .numbers
            .iter()
            .map(|it| if *it { "right" } else { "left" });
        let align: Vec<_> = align.collect();
        format!(
            "#{{\n  let rows = csv(\"{path}\"{delimiter})\n  table(\n    columns: {},\n    \
             align: ({},),\n    table.header(..rows.first()),\n    \
             ..rows.slice(1).flatten(),\n  )\n}}",
            self.widths.len(),
            align.join(", ")
        )
    }

    /// LaTeX needs a package to read such files, so this copies the content.
    fn latex(&self) -> String {
        let align = self.numbers.iter().map(|it| if *it { 'r' } else { 'l' });
        let align: String = align.collect();
        let mut code = format!("\\begin{{tabular}}{{{align}}}\n  \\hline\n");
        for (index, row) in self.rows.iter().enumerate() {
            let cells: Vec<_> = row.iter().map(|it| escape_latex(it)).collect();
            code += &format!("  {} \\\\\n", cells.join(" & "));
            if index == 0 {
                code += "  \\hline\n";
            }
        }
        code + "  \\hline\n\\end{tabular}"
    }

    #[cfg(test)]
    pub fn size(&self) -> (usize, usize) {
        (self.rows.len(), self.widths.len())
    }
}

/// The one that is most common in the first line, outside of quotes.
fn delimiter_of(bytes: &[u8]) -> u8 {
    let mut counts = [(b',', 0), (b';', 0), (b'\t', 0)];
    let mut is_quoted = false;
    for byte in bytes {
        match byte {
            b'"' => is_quoted = !is_quoted,
            b'\n' if !is_quoted => break,
            _ if is_quoted => {}
            _ => {
                for (delimiter, count) in &mut counts {
                    *count += usize::from(delimiter == byte);
                }
            }
        }
    }
    // The first of several equally common ones.
    let best = counts.iter().rev().max_by_key(|it| it.1);
    best.map_or(b',', |it| it.0)
}

fn is_number(cell: &str) -> bool {
    let cell = cell.trim().trim_end_matches('%').replace(',', ".");
    cell.chars().any(|it| it.is_ascii_digit()) && cell.parse::<f64>().is_ok()
}

pub fn escape_latex(text: &str) -> String {
    let mut escaped = String::new();
    for char in text.trim().chars() {
        match char {
            '&' | '%' | '$' | '#' | '_' | '{' | '}' => escaped.extend(['\\', char]),
            '\\' => escaped += "\\textbackslash{}",
            '~' => escaped += "\\textasciitilde{}",
            '^' => escaped += "\\textasciicircum{}",
            // An empty line would end the cell's paragraph.
            '\n' | '\r' => escaped.push(' '),
            _ => escaped.push(char),
        }
    }
    escaped
}

pub fn is_table(path: &Path) -> bool {
    let ending = path.extension().and_then(|it| it.to_str());
    ending.is_some_and(|it| ["csv", "tsv"].contains(&it.to_ascii_lowercase().as_str()))
}

/// Only the rows on screen are drawn.
pub fn render(table: Rc<Table>, cx: &App) -> impl IntoElement + use<> {
    let widths = table.widths.iter();
    let widths: Rc<[_]> = widths
        .map(|it| px((*it).clamp(3, 40) as f32 * 9. + 28.))
        .collect();
    let total = widths.iter().fold(px(64.), |sum, it| sum + *it);
    let (border, muted) = (cx.theme().border, cx.theme().muted_foreground);
    let head = cx.theme().secondary;
    let count = table.rows.len();
    let rows = uniform_list("rows", count, move |range, _, _| {
        let row = |index: usize| {
            let cells = widths.iter().enumerate().map(|(column, width)| {
                let cell = table.rows[index].get(column).cloned().unwrap_or_default();
                // A line break would make this row higher than the others.
                let line = cell.lines().next().unwrap_or_default().to_string();
                div()
                    .w(*width)
                    .flex_none()
                    .px_3()
                    .truncate()
                    .when(table.numbers[column], |it| it.text_right())
                    .child(line)
            });
            let number = div()
                .w(px(64.))
                .flex_none()
                .px_3()
                .text_right()
                .text_color(muted)
                .child((index + 1).to_string());
            div()
                .flex()
                .h(px(26.))
                .items_center()
                .text_sm()
                .border_b_1()
                .border_color(border)
                .when(index == 0, |it| it.bg(head))
                .child(number)
                .children(cells)
        };
        range.map(row).collect::<Vec<_>>()
    });
    div()
        .id("table")
        .size_full()
        .overflow_x_scroll()
        .child(div().h_full().min_w_full().w(total).child(rows.size_full()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_are_read_and_written() {
        let table = Table::read(b"\xef\xbb\xbfName;Cost\n\"a;b & c\";1,5\nd;20%\n").unwrap();
        assert_eq!(table.size(), (3, 2));
        assert_eq!(table.numbers, [false, true]);
        assert_eq!(table.rows[1][0], "a;b & c");
        assert_eq!(
            table.code_for("", "latex").unwrap(),
            "\\begin{tabular}{lr}\n  \\hline\n  Name & Cost \\\\\n  \\hline\n  \
             a;b \\& c & 1,5 \\\\\n  d & 20\\% \\\\\n  \\hline\n\\end{tabular}"
        );
        let typst = table.code_for("x.csv", "typst").unwrap();
        assert!(
            typst.contains("csv(\"x.csv\", delimiter: \";\")"),
            "{typst}"
        );

        // Excel's plain "CSV" on Windows, with é in Windows-1252.
        let older = Table::read(b"Name;Caf\xe9\nx;1,5\n").unwrap();
        assert_eq!(older.rows[0][1], "Café");
        assert!(!older.is_utf8() && table.is_utf8());
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("older.csv");
        fs::write(&file, b"Caf\xe9\n").unwrap();
        assert!(convert_to_utf8(&file).unwrap());
        assert_eq!(fs::read_to_string(&file).unwrap(), "Café\n");
        assert!(!convert_to_utf8(&file).unwrap());

        assert_eq!(Table::read(b"a\tb\n").unwrap().delimiter, b'\t');
        assert_eq!(Table::read(b"one\n").unwrap().delimiter, b',');
        let ragged = Table::read(b"a,b\nc\n").unwrap();
        assert!(ragged.code_for("", "typst").is_err());
        assert!(Table::read(b"").is_err());
    }

    #[test]
    fn the_typst_code_compiles() {
        let folder = tempfile::tempdir().unwrap();
        let text = "a;b\n1;2\n3;4\n";
        std::fs::write(folder.path().join("x.csv"), text).unwrap();
        let code = Table::read(text.as_bytes()).unwrap();
        let code = code.code_for("x.csv", "typst").unwrap();
        let main = folder.path().join("main.typ");
        let mut compiler = ream_typeset::typst::Compiler::new(folder.path(), &main).unwrap();
        let output = compiler.compile(&[(main, code)]);
        assert_eq!(output.problems, []);
        assert!(output.pdf.is_some());
    }

    /// The examples of the guide to Stata and Excel, in
    /// `docs/how-to/examples/stata-and-excel`, read as the guide says.
    #[test]
    fn files_from_stata_and_excel_are_read() {
        macro_rules! example {
            ($name:literal) => {
                Table::read(include_bytes!(concat!(
                    "../../../docs/how-to/examples/stata-and-excel/",
                    $name
                )))
                .unwrap()
            };
        }
        // Excel with English settings.
        let survey = example!("data/survey.csv");
        assert_eq!((survey.size(), survey.delimiter()), ((4, 3), ','));
        assert_eq!(survey.cells()[1], ["Flanders", "412", "0.62"]);
        assert_eq!(survey.numbers, [false, true, true]);

        // Excel's "CSV UTF-8" with a decimal comma: semicolons, and a mark
        // at the start that is not part of the first cell.
        let belgian = example!("data/survey-semicolons.csv");
        assert_eq!((belgian.size(), belgian.delimiter()), ((4, 3), ';'));
        assert_eq!(belgian.cells()[0][0], "Region");
        assert_eq!(belgian.cells()[1], ["Flanders", "412", "0,62"]);
        assert_eq!(belgian.numbers, [false, true, true]);

        // esttab with plain: the quotes go.
        let plain = example!("tables/results.csv");
        assert_eq!((plain.size(), plain.delimiter()), ((8, 3), ','));
        assert_eq!(plain.cells()[0], ["", "Model 1", "Model 2"]);
        assert_eq!(plain.cells()[1], ["educ", "0.0812", "0.0745"]);

        // esttab without plain writes ="…" for Excel, which stays as it is.
        let for_excel = example!("tables/results-for-excel.csv");
        assert_eq!(for_excel.size(), (9, 3));
        assert_eq!(for_excel.cells()[2][1], "=\"0.0812***\"");
    }
}

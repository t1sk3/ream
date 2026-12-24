//! Tables: a grid of cells with header rows, alignment and width per
//! column, merged and coloured cells, a caption, a label and notes. LaTeX
//! gets booktabs rules, Typst the same lines; a full grid or no lines are
//! there too, and long tables go over several pages.

use serde::{Deserialize, Serialize};

use crate::{Code, Creator, Language, Need};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
    /// Numbers lined up at their decimal point.
    Decimal,
}

/// Lines of the whole table.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lines {
    /// Above and below the table and under the header, as booktabs draws.
    #[default]
    Booktabs,
    /// Around every cell.
    Grid,
    None,
}

/// Cells merged into one, from the cell at `row` and `column` on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Span {
    pub row: usize,
    pub column: usize,
    pub rows: usize,
    pub columns: usize,
}

/// The colour behind a cell, such as `#ffeeaa`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fill {
    pub row: usize,
    pub column: usize,
    pub color: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Table {
    /// Rows of cells, as typed. Short rows count as filled with empty cells.
    pub rows: Vec<Vec<String>>,
    /// How many of the first rows are the header.
    #[serde(default = "one")]
    pub header_rows: usize,
    /// Per column; missing ones are on the left.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub align: Vec<Align>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub caption: String,
    /// For references, such as `tab:results`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub spans: Vec<Span>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fills: Vec<Fill>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub lines: Lines,
    /// Per column, in centimetres; missing ones are as wide as their text.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub widths: Vec<Option<f32>>,
    /// A paragraph under the table, such as where the numbers come from.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notes: String,
    /// It may go over several pages, with the header on each.
    #[serde(default, skip_serializing_if = "is_default")]
    pub long: bool,
    /// The CSV file that the cells come from, relative to the folder of the
    /// table's own file, with forward slashes. Typst reads it itself; for
    /// LaTeX, Ream writes the cells again when it changes.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source: String,
    /// What separates the cells in [`Self::source`], if not a comma, such
    /// as the semicolon of spreadsheets with a decimal comma.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub delimiter: String,
    /// The spreadsheet that [`Self::source`] is made from. Ream writes the
    /// CSV file again when it changes; the spreadsheet itself is only read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheet: Option<FromSheet>,
}

/// Where in a spreadsheet of Excel or LibreOffice the cells are.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FromSheet {
    /// Relative to the folder of the table's own file, as
    /// [`Table::source`].
    pub workbook: String,
    pub sheet: String,
    /// Such as `A1:D20`; empty for all cells that have something.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub range: String,
    /// Numbers are written with a decimal comma, and the cells separated
    /// by semicolons.
    #[serde(default, skip_serializing_if = "is_default")]
    pub decimal_comma: bool,
}

fn one() -> usize {
    1
}

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

/// What is at a place of the grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// A cell, which may cover others.
    Cell { rows: usize, columns: usize },
    /// Part of the merged cell at this row and column.
    Covered { row: usize, column: usize },
}

impl Table {
    /// Empty, with a header row.
    pub fn new(rows: usize, columns: usize) -> Self {
        Self {
            rows: vec![vec![String::new(); columns]; rows],
            header_rows: 1,
            align: Vec::new(),
            caption: String::new(),
            label: String::new(),
            spans: Vec::new(),
            fills: Vec::new(),
            lines: Lines::default(),
            widths: Vec::new(),
            notes: String::new(),
            long: false,
            source: String::new(),
            delimiter: String::new(),
            sheet: None,
        }
    }

    pub fn columns(&self) -> usize {
        self.rows.iter().map(Vec::len).max().unwrap_or(0).max(1)
    }

    pub fn align_of(&self, column: usize) -> Align {
        self.align.get(column).copied().unwrap_or_default()
    }

    pub fn width_of(&self, column: usize) -> Option<f32> {
        self.widths
            .get(column)
            .copied()
            .flatten()
            .filter(|it| it.is_finite() && *it > 0.0)
    }

    /// The colour behind a cell, as six hexadecimal digits.
    pub fn fill_of(&self, row: usize, column: usize) -> Option<&str> {
        let fill = self
            .fills
            .iter()
            .rev()
            .find(|it| it.row == row && it.column == column)?;
        let hex = fill.color.trim().trim_start_matches('#');
        (hex.len() == 6 && hex.chars().all(|it| it.is_ascii_hexdigit())).then_some(hex)
    }

    /// Every row as long as the longest.
    fn grid(&self) -> Vec<Vec<&str>> {
        let columns = self.columns();
        let rows = self.rows.iter().map(|row| {
            let cells = row.iter().map(String::as_str);
            cells.chain(std::iter::repeat("")).take(columns).collect()
        });
        rows.collect()
    }

    /// The decimal sign of the numbers in a column, as the data writes it.
    /// When a number has both signs, the last is the decimal one; a comma
    /// alone, with no number that has only a point, is taken as decimal too.
    fn decimal_sign(&self, column: usize) -> DecimalSign {
        let numbers = self.rows.iter().skip(self.header_rows()).filter_map(|row| {
            let text = row.get(column)?.trim();
            is_number(text).then_some(text)
        });
        let (mut commas, mut points) = (false, false);
        for text in numbers {
            match (text.rfind(','), text.rfind('.')) {
                (Some(comma), Some(point)) => {
                    return if comma > point {
                        DecimalSign::Comma
                    } else {
                        DecimalSign::PointWithCommas
                    };
                }
                (Some(_), None) => commas = true,
                (None, Some(_)) => points = true,
                (None, None) => {}
            }
        }
        match (commas, points) {
            (true, false) => DecimalSign::Comma,
            (true, true) => DecimalSign::PointWithCommas,
            _ => DecimalSign::Point,
        }
    }

    fn header_rows(&self) -> usize {
        self.header_rows.min(self.rows.len())
    }

    /// Where merged cells are. Spans are cut to the grid and to the header
    /// or the body, which they cannot cross; one that overlaps an earlier
    /// span is left out.
    pub fn layout(&self) -> Vec<Vec<Place>> {
        let (height, width) = (self.rows.len(), self.columns());
        let mut places = vec![
            vec![
                Place::Cell {
                    rows: 1,
                    columns: 1
                };
                width
            ];
            height
        ];
        let header = self.header_rows();
        for span in &self.spans {
            let (row, column) = (span.row, span.column);
            if row >= height || column >= width {
                continue;
            }
            let end = if row < header { header } else { height };
            let rows = span.rows.clamp(1, end - row);
            let columns = span.columns.clamp(1, width - column);
            let is_free = (row..row + rows).all(|r| {
                (column..column + columns).all(|c| {
                    places[r][c]
                        == Place::Cell {
                            rows: 1,
                            columns: 1,
                        }
                })
            });
            if !is_free || (rows, columns) == (1, 1) {
                continue;
            }
            for cells in &mut places[row..row + rows] {
                cells[column..column + columns].fill(Place::Covered { row, column });
            }
            places[row][column] = Place::Cell { rows, columns };
        }
        places
    }

    fn typst(&self) -> Code {
        let mut lost = Vec::new();
        let columns = self.columns();
        let align: Vec<_> = (0..columns)
            .map(|it| match self.align_of(it) {
                Align::Left => "left",
                Align::Center => "center",
                Align::Right | Align::Decimal => "right",
            })
            .collect();
        if self.align.contains(&Align::Decimal) {
            lost.push(
                tr!(
                    "Typst cannot line numbers up at their decimal point, so they are on the right"
                )
                .to_owned(),
            );
        }
        let sizes = if (0..columns).any(|it| self.width_of(it).is_some()) {
            let sizes: Vec<_> = (0..columns)
                .map(|it| match self.width_of(it) {
                    Some(width) => format!("{}cm", number(width)),
                    None => "auto".to_owned(),
                })
                .collect();
            format!("({},)", sizes.join(", "))
        } else {
            columns.to_string()
        };
        let stroke = match self.lines {
            Lines::Grid => "0.5pt",
            Lines::Booktabs | Lines::None => "none",
        };
        let is_booktabs = self.lines == Lines::Booktabs;

        let grid = self.grid();
        let places = self.layout();
        let row = |index: usize| {
            let cells: Vec<_> = (0..columns)
                .filter_map(|column| {
                    let Place::Cell { rows, columns } = places[index][column] else {
                        return None;
                    };
                    let text = escape_typst(grid[index][column]);
                    let mut settings = Vec::new();
                    if columns > 1 {
                        settings.push(format!("colspan: {columns}"));
                        if self.align_of(column) == Align::Decimal {
                            settings.push("align: center".to_owned());
                        }
                    }
                    if rows > 1 {
                        settings.push(format!("rowspan: {rows}"));
                    }
                    if let Some(hex) = self.fill_of(index, column) {
                        settings.push(format!("fill: rgb(\"#{hex}\")"));
                    }
                    Some(if settings.is_empty() {
                        format!("[{text}]")
                    } else {
                        format!("table.cell({})[{text}]", settings.join(", "))
                    })
                })
                .collect();
            (!cells.is_empty()).then(|| cells.join(", ") + ",")
        };
        let header = self.header_rows();
        let mut table = format!(
            "table(\n  columns: {sizes},\n  align: ({},),\n  stroke: {stroke},\n",
            align.join(", ")
        );
        if is_booktabs {
            table += "  table.hline(),\n";
        }
        let is_linked = !self.source.is_empty();
        if is_linked && (!self.spans.is_empty() || !self.fills.is_empty()) {
            lost.push(
                tr!("Cells read from a file cannot be merged or coloured in Typst").to_owned(),
            );
        }
        if header > 0 {
            table += "  table.header(\n";
            if is_linked {
                table +=
                    &format!("    ..data.slice(0, calc.min({header}, data.len())).flatten(),\n");
            }
            for cells in (0..header).filter(|_| !is_linked).filter_map(row) {
                table += &format!("    {cells}\n");
            }
            table += "  ),\n";
            if is_booktabs {
                table += "  table.hline(stroke: 0.5pt),\n";
            }
        }
        if is_linked {
            table += &format!("  ..data.slice(calc.min({header}, data.len())).flatten(),\n");
        }
        for cells in (header..grid.len()).filter(|_| !is_linked).filter_map(row) {
            table += &format!("  {cells}\n");
        }
        if is_booktabs {
            table += "  table.hline(),\n";
        }
        table += ")";

        let label = if self.label.is_empty() {
            None
        } else if is_typst_label(&self.label) {
            Some(format!(" <{}>", self.label))
        } else {
            lost.push(tr!(
                "Typst cannot use {label} as a label: only letters, digits and the signs - _ : . are allowed",
                label = self.label.clone()
            ));
            None
        };
        let notes = escape_typst(&self.notes);
        let text = if self.caption.is_empty() && label.is_none() {
            let notes = if notes.is_empty() {
                String::new()
            } else {
                format!("#v(0.4em)\n#text(size: 0.85em)[{notes}]\n")
            };
            format!("#{table}\n{notes}")
        } else {
            let (kind, body) = if notes.is_empty() {
                ("", table)
            } else {
                let body = format!(
                    "{{\n  {}\n  v(0.4em)\n  text(size: 0.85em)[{notes}]\n}}",
                    indent(&table)
                );
                ("  kind: table,\n", body)
            };
            let caption = if self.caption.is_empty() {
                String::new()
            } else {
                format!("  caption: [{}],\n", escape_typst(&self.caption))
            };
            let breakable = if self.long {
                "#show figure.where(kind: table): set block(breakable: true)\n"
            } else {
                ""
            };
            format!(
                "{breakable}#figure(\n{kind}  {},\n{caption}){}\n",
                indent(&body),
                label.unwrap_or_default()
            )
        };
        let text = if is_linked {
            let source = self.source.replace('\\', "\\\\").replace('"', "\\\"");
            let delimiter = match self.delimiter.as_str() {
                "" | "," => String::new(),
                "\t" => ", delimiter: \"\\t\"".to_owned(),
                other => format!(", delimiter: \"{}\"", other.replace('"', "\\\"")),
            };
            format!("#let data = csv(\"{source}\"{delimiter})\n{text}")
        } else {
            text
        };
        Code {
            text,
            needs: Vec::new(),
            lost,
        }
    }

    /// The column's letters in the tabular's preamble.
    fn latex_column(&self, column: usize, needs: &mut Vec<Need>) -> String {
        let align = self.align_of(column);
        match self.width_of(column) {
            Some(width) => {
                let width = format!("p{{{}cm}}", number(width));
                let before = match align {
                    Align::Left => return width,
                    Align::Center => "\\centering",
                    Align::Right | Align::Decimal => "\\raggedleft",
                };
                add(needs, Need::package("array"));
                format!(">{{{before}\\arraybackslash}}{width}")
            }
            None => match align {
                Align::Left => "l".into(),
                Align::Center => "c".into(),
                Align::Right => "r".into(),
                Align::Decimal => {
                    add(needs, Need::package("siunitx"));
                    match self.decimal_sign(column) {
                        DecimalSign::Point => "S".into(),
                        // siunitx takes both as decimal signs, so a
                        // separator for thousands would make two.
                        DecimalSign::PointWithCommas => {
                            "S[input-decimal-markers={.},input-ignore={,}]".into()
                        }
                        DecimalSign::Comma => "S[input-decimal-markers={,},input-ignore={.},\
                                               output-decimal-marker={,}]"
                            .into(),
                    }
                }
            },
        }
    }

    fn latex(&self) -> Code {
        let mut needs = Vec::new();
        let columns = self.columns();
        let letters: Vec<_> = (0..columns)
            .map(|it| self.latex_column(it, &mut needs))
            .collect();
        let is_grid = self.lines == Lines::Grid;
        let spec = if is_grid {
            format!("|{}|", letters.join("|"))
        } else {
            letters.concat()
        };
        let (top, middle, bottom) = match self.lines {
            Lines::Booktabs => {
                add(&mut needs, Need::package("booktabs"));
                ("\\toprule", "\\midrule", "\\bottomrule")
            }
            Lines::Grid => ("\\hline", "", ""),
            Lines::None => ("", "", ""),
        };

        let grid = self.grid();
        let places = self.layout();
        let mut rows = Vec::new();
        for (index, row) in grid.iter().enumerate() {
            let mut cells = Vec::new();
            for column in 0..columns {
                let cell = match places[index][column] {
                    Place::Covered {
                        row: start,
                        column: first,
                    } => {
                        // Under a cell from above, the place stays, empty.
                        if start == index || first != column {
                            continue;
                        }
                        let Place::Cell { columns: wide, .. } = places[start][first] else {
                            continue;
                        };
                        if wide > 1 {
                            format!(
                                "\\multicolumn{{{wide}}}{{{}}}{{}}",
                                self.multicolumn_spec(column, wide)
                            )
                        } else {
                            String::new()
                        }
                    }
                    Place::Cell {
                        rows: high,
                        columns: wide,
                    } => {
                        let mut text = escape_latex(row[column]);
                        let is_decimal = self.align_of(column) == Align::Decimal
                            && self.width_of(column).is_none();
                        if is_decimal && !is_number(row[column]) && !text.is_empty() {
                            text = format!("{{{text}}}");
                        }
                        if let Some(hex) = self.fill_of(index, column) {
                            add(
                                &mut needs,
                                Need::Package {
                                    name: "xcolor".into(),
                                    options: vec!["table".into()],
                                },
                            );
                            text = format!("\\cellcolor[HTML]{{{}}}{text}", hex.to_uppercase());
                        }
                        if high > 1 {
                            add(&mut needs, Need::package("multirow"));
                            text = format!("\\multirow{{{high}}}{{*}}{{{text}}}");
                        }
                        if wide > 1 {
                            text = format!(
                                "\\multicolumn{{{wide}}}{{{}}}{{{text}}}",
                                self.multicolumn_spec(column, wide)
                            );
                        }
                        text
                    }
                };
                cells.push(cell);
            }
            let mut line = format!("{} \\\\", cells.join(" & "));
            if is_grid {
                line += &self.grid_rule_after(index, &places);
            }
            rows.push(line);
        }
        let header = self.header_rows();
        let (head, body) = rows.split_at(header);
        let rule = |rule: &str| {
            if rule.is_empty() {
                String::new()
            } else {
                format!("{rule}\n")
            }
        };

        let notes = if self.notes.trim().is_empty() {
            String::new()
        } else {
            format!("{{\\footnotesize {}\\par}}\n", escape_latex(&self.notes))
        };
        let text = if self.long {
            add(&mut needs, Need::package("longtable"));
            let mut table = format!("\\begin{{longtable}}{{{spec}}}\n");
            let caption = if self.caption.is_empty() {
                String::new()
            } else {
                format!("\\caption{{{}}}", escape_latex(&self.caption))
            };
            let label = if self.label.is_empty() {
                String::new()
            } else {
                format!("\\label{{{}}}", self.label)
            };
            if !caption.is_empty() || !label.is_empty() {
                table += &format!("  {caption}{label}\\\\\n");
            }
            table += &indent_by(&rule(top), "  ");
            for line in head {
                table += &format!("  {line}\n");
            }
            if !head.is_empty() {
                table += &indent_by(&rule(middle), "  ");
            }
            table += "  \\endhead\n";
            table += &indent_by(&rule(bottom), "  ");
            table += "  \\endfoot\n";
            for line in body {
                table += &format!("  {line}\n");
            }
            table += "\\end{longtable}\n";
            table + &notes
        } else {
            let mut tabular = format!("  \\begin{{tabular}}{{{spec}}}\n");
            tabular += &indent_by(&rule(top), "    ");
            for line in head {
                tabular += &format!("    {line}\n");
            }
            if !head.is_empty() {
                tabular += &indent_by(&rule(middle), "    ");
            }
            for line in body {
                tabular += &format!("    {line}\n");
            }
            tabular += &indent_by(&rule(bottom), "    ");
            tabular += "  \\end{tabular}\n";
            if !notes.is_empty() {
                tabular += &format!("  \\par\\smallskip\n  {notes}");
            }
            if self.caption.is_empty() && self.label.is_empty() {
                format!("\\begin{{center}}\n{tabular}\\end{{center}}\n")
            } else {
                let mut float = String::from("\\begin{table}[htbp]\n  \\centering\n");
                if !self.caption.is_empty() {
                    float += &format!("  \\caption{{{}}}\n", escape_latex(&self.caption));
                }
                if !self.label.is_empty() {
                    float += &format!("  \\label{{{}}}\n", self.label);
                }
                float + &tabular + "\\end{table}\n"
            }
        };
        Code {
            text,
            needs,
            lost: Vec::new(),
        }
    }

    /// How a cell over `wide` columns from `column` on is aligned.
    fn multicolumn_spec(&self, column: usize, wide: usize) -> String {
        let letter = match self.align_of(column) {
            Align::Left => "l",
            // Over decimal columns are headings, as a rule.
            Align::Center | Align::Decimal => "c",
            Align::Right => "r",
        };
        if self.lines != Lines::Grid {
            letter.to_owned()
        } else if column == 0 {
            format!("|{letter}|")
        } else {
            let _ = wide;
            format!("{letter}|")
        }
    }

    /// In a grid, the line under a row: across the table, or past the cells
    /// that go on into the next row.
    fn grid_rule_after(&self, index: usize, places: &[Vec<Place>]) -> String {
        let Some(next) = places.get(index + 1) else {
            return " \\hline".to_owned();
        };
        let goes_on =
            |column: usize| matches!(next[column], Place::Covered { row, .. } if row <= index);
        if !(0..next.len()).any(goes_on) {
            return " \\hline".to_owned();
        }
        let mut rules = String::new();
        let mut column = 0;
        while column < next.len() {
            if goes_on(column) {
                column += 1;
                continue;
            }
            let start = column;
            while column < next.len() && !goes_on(column) {
                column += 1;
            }
            rules += &format!(" \\cline{{{}-{}}}", start + 1, column);
        }
        rules
    }
}

pub(crate) fn add(needs: &mut Vec<Need>, need: Need) {
    if !needs.contains(&need) {
        needs.push(need);
    }
}

fn indent_by(text: &str, by: &str) -> String {
    text.lines().map(|it| format!("{by}{it}\n")).collect()
}

/// A length as both languages write it: `2.5`, not `2.50`.
pub(crate) fn number(value: f32) -> String {
    let text = format!("{:.2}", value);
    let text = text.trim_end_matches('0').trim_end_matches('.');
    // Also for what rounds to nothing below zero.
    if text == "-0" { "0" } else { text }.to_owned()
}

#[derive(Debug, PartialEq)]
enum DecimalSign {
    Point,
    /// A point, and commas between thousands.
    PointWithCommas,
    /// A comma, perhaps with points between thousands.
    Comma,
}

/// Whether siunitx reads it as a number.
fn is_number(text: &str) -> bool {
    let text = text.trim();
    !text.is_empty()
        && text.chars().any(|it| it.is_ascii_digit())
        && text
            .chars()
            .all(|it| it.is_ascii_digit() || ".,+-eE ".contains(it))
}

impl Creator for Table {
    const KIND: &'static str = "table";

    fn name() -> &'static str {
        tr!("table creator")
    }

    fn write(&self, language: Language) -> Code {
        match language {
            Language::Typst => self.typst(),
            Language::Latex => self.latex(),
        }
    }
}

pub(crate) fn indent(text: &str) -> String {
    text.replace('\n', "\n  ")
}

pub(crate) fn is_typst_label(label: &str) -> bool {
    label
        .chars()
        .all(|it| it.is_alphanumeric() || "-_:.".contains(it))
}

/// Text as Typst markup shows it, signs included; quotes stay, so that
/// Typst makes them curly. A line break would end the cell's paragraph, so
/// it becomes a space.
pub fn escape_typst(text: &str) -> String {
    let mut escaped = String::new();
    for char in text.trim().chars() {
        match char {
            '\\' | '#' | '[' | ']' | '*' | '_' | '`' | '$' | '<' | '>' | '@' | '~' | '=' | '-'
            | '+' | '/' => escaped.extend(['\\', char]),
            '\n' | '\r' => escaped.push(' '),
            _ => escaped.push(char),
        }
    }
    escaped
}

/// Text as LaTeX shows it, signs included.
pub fn escape_latex(text: &str) -> String {
    let mut escaped = String::new();
    for char in text.trim().chars() {
        match char {
            '&' | '%' | '$' | '#' | '_' | '{' | '}' => escaped.extend(['\\', char]),
            '\\' => escaped += "\\textbackslash{}",
            '~' => escaped += "\\textasciitilde{}",
            '^' => escaped += "\\textasciicircum{}",
            // The default font has ¡ and ¿ where these are.
            '<' => escaped += "\\textless{}",
            '>' => escaped += "\\textgreater{}",
            // An empty line would end the cell's paragraph.
            '\n' | '\r' => escaped.push(' '),
            _ => escaped.push(char),
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::*;

    fn span(row: usize, column: usize, rows: usize, columns: usize) -> Span {
        Span {
            row,
            column,
            rows,
            columns,
        }
    }

    #[test]
    fn spans_stay_in_the_grid_and_apart() {
        let mut table = Table::new(4, 3);
        table.spans = vec![
            // Into the body from the header: cut at the header's end.
            span(0, 0, 3, 2),
            // Over the first: left out.
            span(0, 1, 1, 2),
            // Past the edges: cut.
            span(2, 2, 9, 9),
            // Outside: left out.
            span(7, 0, 2, 2),
        ];
        let places = table.layout();
        assert_eq!(
            places[0][0],
            Place::Cell {
                rows: 1,
                columns: 2
            }
        );
        assert_eq!(places[0][1], Place::Covered { row: 0, column: 0 });
        assert_eq!(
            places[0][2],
            Place::Cell {
                rows: 1,
                columns: 1
            }
        );
        assert_eq!(
            places[2][2],
            Place::Cell {
                rows: 2,
                columns: 1
            }
        );
        assert_eq!(places[3][2], Place::Covered { row: 2, column: 2 });
    }

    #[test]
    fn simple_tables_are_saved_as_before() {
        let json = serde_json::to_string(&results()).unwrap();
        for field in ["spans", "fills", "lines", "widths", "notes", "long"] {
            assert!(!json.contains(field), "{json}");
        }
        let old = r#"{"rows":[["a"]],"header_rows":1}"#;
        let table: Table = serde_json::from_str(old).unwrap();
        assert_eq!((table.lines, table.long), (Lines::Booktabs, false));
    }

    #[test]
    fn merged_and_coloured_cells_are_written() {
        let mut table = Table::new(3, 3);
        table.rows[0] = vec!["Name".into(), "Values".into(), String::new()];
        table.spans = vec![span(0, 1, 1, 2), span(1, 0, 2, 1)];
        table.fills = vec![
            Fill {
                row: 1,
                column: 1,
                color: "#FFEEAA".into(),
            },
            Fill {
                row: 2,
                column: 2,
                color: "red".into(),
            },
        ];
        let typst = table.write(Language::Typst).text;
        assert!(typst.contains("table.cell(colspan: 2)[Values],"), "{typst}");
        assert!(typst.contains("table.cell(rowspan: 2)[],"), "{typst}");
        assert!(
            typst.contains("table.cell(fill: rgb(\"#FFEEAA\"))[]"),
            "{typst}"
        );
        assert!(!typst.contains("red"), "{typst}");
        let latex = table.latex();
        assert!(
            latex
                .text
                .contains("Name & \\multicolumn{2}{l}{Values} \\\\"),
            "{}",
            latex.text
        );
        assert!(latex.text.contains("\\multirow{2}{*}{}"), "{}", latex.text);
        assert!(
            latex.text.contains("\\cellcolor[HTML]{FFEEAA}"),
            "{}",
            latex.text
        );
        assert!(latex.needs.contains(&Need::package("multirow")));
    }

    #[test]
    fn decimal_columns_follow_the_sign_of_their_numbers() {
        let mut table = Table::new(1, 1);
        table.align = vec![Align::Decimal];
        let sign = |cells: &[&str]| {
            let mut table = table.clone();
            table.rows = std::iter::once("Mean")
                .chain(cells.iter().copied())
                .map(|it| vec![it.to_owned()])
                .collect();
            table.decimal_sign(0)
        };
        assert_eq!(sign(&["1.5", "12"]), DecimalSign::Point);
        assert_eq!(sign(&["0,62", "3"]), DecimalSign::Comma);
        assert_eq!(sign(&["1.234,5", "2.5"]), DecimalSign::Comma);
        assert_eq!(sign(&["1,234.5"]), DecimalSign::PointWithCommas);
        assert_eq!(sign(&["1,5", "2.5"]), DecimalSign::PointWithCommas);
        assert_eq!(sign(&["n/a"]), DecimalSign::Point);
        table.rows = vec![vec!["Mean".into()], vec!["0,5".into()]];
        assert!(
            table.latex().text.contains("output-decimal-marker={,}"),
            "{}",
            table.latex().text
        );
    }

    #[test]
    fn lines_widths_decimals_notes_and_long_tables() {
        let mut table = results();
        table.lines = Lines::Grid;
        table.align = vec![Align::Center, Align::Decimal];
        table.widths = vec![Some(2.5), None];
        table.notes = "From <here>".into();
        let latex = table.latex();
        assert!(
            latex
                .text
                .contains("{|>{\\centering\\arraybackslash}p{2.5cm}|S|}"),
            "{}",
            latex.text
        );
        assert!(latex.text.contains("{Score}"), "{}", latex.text);
        assert!(
            latex
                .text
                .contains("\\footnotesize From \\textless{}here\\textgreater{}")
        );
        assert!(!latex.needs.contains(&Need::package("booktabs")));
        let typst = table.typst();
        assert!(
            typst.text.contains("columns: (2.5cm, auto,)"),
            "{}",
            typst.text
        );
        assert!(typst.text.contains("stroke: 0.5pt"), "{}", typst.text);
        assert!(typst.text.contains("kind: table"), "{}", typst.text);
        assert_eq!(typst.lost.len(), 1);

        table.long = true;
        let latex = table.latex();
        assert!(
            latex.text.starts_with("\\begin{longtable}"),
            "{}",
            latex.text
        );
        assert!(latex.text.contains("\\endhead"), "{}", latex.text);
        assert!(latex.needs.contains(&Need::package("longtable")));
        assert!(table.typst().text.contains("breakable: true"));
    }

    fn results() -> Table {
        Table {
            rows: vec![
                vec!["Method".into(), "Score".into()],
                vec!["Ours".into(), "0.93".into()],
                vec!["50% & more".into()],
            ],
            align: vec![Align::Left, Align::Right],
            caption: "Results".into(),
            label: "tab:results".into(),
            ..Table::new(0, 0)
        }
    }

    #[test]
    fn latex_has_booktabs_rules() {
        let code = results().write(Language::Latex);
        assert_eq!(code.needs, vec![Need::package("booktabs")]);
        assert_eq!(
            code.text,
            "\\begin{table}[htbp]\n  \\centering\n  \\caption{Results}\n  \\label{tab:results}\n  \
             \\begin{tabular}{lr}\n    \\toprule\n    Method & Score \\\\\n    \\midrule\n    \
             Ours & 0.93 \\\\\n    50\\% \\& more &  \\\\\n    \\bottomrule\n  \\end{tabular}\n\\end{table}\n"
        );
    }

    #[test]
    fn typst_has_the_same_lines() {
        let code = results().write(Language::Typst);
        assert!(code.needs.is_empty() && code.lost.is_empty());
        assert_eq!(
            code.text,
            "#figure(\n  table(\n    columns: 2,\n    align: (left, right,),\n    stroke: none,\n    \
             table.hline(),\n    table.header(\n      [Method], [Score],\n    ),\n    \
             table.hline(stroke: 0.5pt),\n    [Ours], [0.93],\n    [50% & more], [],\n    \
             table.hline(),\n  ),\n  caption: [Results],\n) <tab:results>\n"
        );
    }

    #[test]
    fn without_caption_or_label_it_is_just_the_table() {
        let mut table = results();
        table.caption.clear();
        table.label.clear();
        assert!(table.write(Language::Typst).text.starts_with("#table("));
        assert!(
            table
                .write(Language::Latex)
                .text
                .starts_with("\\begin{center}")
        );
    }

    #[test]
    fn what_typst_cannot_show_is_said() {
        let mut table = results();
        table.label = "tab results".into();
        let code = table.write(Language::Typst);
        assert_eq!(code.lost.len(), 1);
        assert!(!code.text.contains("tab results"));
    }

    #[test]
    fn signs_are_shown_as_they_are() {
        assert_eq!(escape_typst("#1 *bold* $5"), "\\#1 \\*bold\\* \\$5");
        assert_eq!(escape_latex("a_b {c}"), "a\\_b \\{c\\}");
    }
}

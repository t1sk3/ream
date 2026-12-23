//! Tables: a grid of cells with header rows, alignment per column, a
//! caption and a label. LaTeX gets booktabs rules, Typst the same lines.

use serde::{Deserialize, Serialize};

use crate::{Code, Creator, Language, Need};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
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
}

fn one() -> usize {
    1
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
        }
    }

    pub fn columns(&self) -> usize {
        self.rows.iter().map(Vec::len).max().unwrap_or(0).max(1)
    }

    pub fn align_of(&self, column: usize) -> Align {
        self.align.get(column).copied().unwrap_or_default()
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

    fn header_rows(&self) -> usize {
        self.header_rows.min(self.rows.len())
    }

    fn typst(&self) -> Code {
        let mut lost = Vec::new();
        let columns = self.columns();
        let align: Vec<_> = (0..columns)
            .map(|it| match self.align_of(it) {
                Align::Left => "left",
                Align::Center => "center",
                Align::Right => "right",
            })
            .collect();
        let grid = self.grid();
        let (header, body) = grid.split_at(self.header_rows());
        let row = |cells: &Vec<&str>| {
            let cells: Vec<_> = cells
                .iter()
                .map(|it| format!("[{}]", escape_typst(it)))
                .collect();
            cells.join(", ") + ","
        };
        let mut table = format!(
            "table(\n  columns: {columns},\n  align: ({},),\n  stroke: none,\n  table.hline(),\n",
            align.join(", ")
        );
        if !header.is_empty() {
            table += "  table.header(\n";
            for cells in header {
                table += &format!("    {}\n", row(cells));
            }
            table += "  ),\n  table.hline(stroke: 0.5pt),\n";
        }
        for cells in body {
            table += &format!("  {}\n", row(cells));
        }
        table += "  table.hline(),\n)";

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
        let text = if self.caption.is_empty() && label.is_none() {
            format!("#{table}\n")
        } else {
            let table = indent(&table);
            let caption = if self.caption.is_empty() {
                String::new()
            } else {
                format!("  caption: [{}],\n", escape_typst(&self.caption))
            };
            format!(
                "#figure(\n  {table},\n{caption}){}\n",
                label.unwrap_or_default()
            )
        };
        Code {
            text,
            needs: Vec::new(),
            lost,
        }
    }

    fn latex(&self) -> Code {
        let columns: String = (0..self.columns())
            .map(|it| match self.align_of(it) {
                Align::Left => 'l',
                Align::Center => 'c',
                Align::Right => 'r',
            })
            .collect();
        let grid = self.grid();
        let (header, body) = grid.split_at(self.header_rows());
        let row = |cells: &Vec<&str>| {
            let cells: Vec<_> = cells.iter().map(|it| escape_latex(it)).collect();
            format!("    {} \\\\\n", cells.join(" & "))
        };
        let mut tabular = format!("  \\begin{{tabular}}{{{columns}}}\n    \\toprule\n");
        for cells in header {
            tabular += &row(cells);
        }
        if !header.is_empty() {
            tabular += "    \\midrule\n";
        }
        for cells in body {
            tabular += &row(cells);
        }
        tabular += "    \\bottomrule\n  \\end{tabular}\n";

        let text = if self.caption.is_empty() && self.label.is_empty() {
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
        };
        Code {
            text,
            needs: vec![Need::package("booktabs")],
            lost: Vec::new(),
        }
    }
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

fn indent(text: &str) -> String {
    text.replace('\n', "\n  ")
}

fn is_typst_label(label: &str) -> bool {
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

    fn results() -> Table {
        Table {
            rows: vec![
                vec!["Method".into(), "Score".into()],
                vec!["Ours".into(), "0.93".into()],
                vec!["50% & more".into()],
            ],
            header_rows: 1,
            align: vec![Align::Left, Align::Right],
            caption: "Results".into(),
            label: "tab:results".into(),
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

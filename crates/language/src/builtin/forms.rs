//! What goes around and behind the names that [`Builtin`](super::Builtin)
//! suggests, as the source of a [`Snippet`](crate::Snippet).

fn is_in(name: &str, words: &str) -> bool {
    words.split_whitespace().any(|it| it == name)
}

const ONE: &str = "section subsection subsubsection paragraph chapter part label ref eqref autoref \
pageref cref Cref nameref cite citep citet parencite textcite autocite footcite footnote caption \
includegraphics input include textbf textit emph underline texttt textsc textrm textsf usepackage \
documentclass title author date addbibresource bibliography bibliographystyle hspace vspace url \
color frametitle subfile sqrt hat bar vec tilde dot ddot overline overbrace underbrace mathbb mathbf \
mathcal mathfrak mathrm mathsf mathit boldsymbol operatorname text tag intertext substack \
lstinputlisting";
const TWO: &str = "newcommand renewcommand newtheorem setlength addtolength setcounter href \
textcolor colorbox frac dfrac tfrac binom";
const THREE: &str = "newenvironment multicolumn multirow";

pub fn latex_command(name: &str) -> Option<String> {
    let arguments = match name {
        "begin" | "end" => "{$1}",
        _ if is_in(name, ONE) => "{$1}",
        _ if is_in(name, TWO) => "{$1}{$2}",
        _ if is_in(name, THREE) => "{$1}{$2}{$3}",
        _ => return None,
    };
    Some(format!("{name}{arguments}$0"))
}

/// From its name to its end, for after `\begin{`.
pub fn environment(name: &str) -> String {
    let (arguments, body) = match name {
        "document" | "verbatim" | "lstlisting" => ("", "$0"),
        "minted" => ("{$1}", "$0"),
        "itemize" | "enumerate" => ("", "  \\item $0"),
        "description" => ("", "  \\item[$1] $0"),
        "thebibliography" => ("{99}", "  \\bibitem{$1} $0"),
        "tabular" | "array" | "longtable" | "frame" | "block" | "algorithmic" => ("{$1}", "  $0"),
        "tabular*" | "tabularx" => ("{\\linewidth}{$1}", "  $0"),
        "minipage" | "subfigure" | "column" => ("{${1:0.5\\linewidth}}", "  $0"),
        "wrapfigure" => ("{r}{${1:0.5\\linewidth}}", "  $0"),
        "multicols" => ("{${1:2}}", "  $0"),
        "figure" | "figure*" => (
            "",
            "  \\centering\n  \\includegraphics[width=${1:0.8\\linewidth}]{$2}\n  \\caption{$3}$0",
        ),
        "table" | "table*" => ("", "  \\centering\n  \\caption{$1}\n  $0"),
        _ => ("", "  $0"),
    };
    // Only the verbatim ones take the spaces literally.
    format!("{name}}}{arguments}\n{body}\n\\end{{{name}}}")
}

const TYPST_CALLS: &str = "figure grid table par stack numbering counter state query datetime rgb \
luma cmyk tiling rect square circle ellipse polygon curve path measure layout eval assert panic range \
lorem h v raw outline line repr type";
const TYPST_FILES: &str = "image bibliography csv json yaml toml xml read";
const TYPST_CONTENT: &str = "strong emph underline overline strike highlight smallcaps sub super \
upper lower quote footnote hide";
const TYPST_BOXES: &str = "block box pad move rotate scale text place";

pub fn typst(name: &str) -> Option<String> {
    let rest = match name {
        "let" => " $1 = $0",
        "import" => " \"$1\": $0",
        "include" => " \"$1\"$0",
        "if" | "while" => " $1 [\n  $0\n]",
        "for" => " ${1:it} in $2 [\n  $0\n]",
        "link" => "(\"$1\")[$2]$0",
        "label" => "(\"$1\")$0",
        "cite" | "ref" => "(<$1>)$0",
        "align" => "(${1:center})[$2]$0",
        "columns" => "(${1:2})[$2]$0",
        _ if is_in(name, TYPST_CALLS) => "($1)$0",
        _ if is_in(name, TYPST_FILES) => "(\"$1\")$0",
        _ if is_in(name, TYPST_CONTENT) => "[$1]$0",
        _ if is_in(name, TYPST_BOXES) => "($1)[$2]$0",
        _ => return None,
    };
    Some(format!("{name}{rest}"))
}

const MATH_CALLS: &str = "sqrt mat vec cases abs norm floor ceil round lr hat macron accent overline \
underline overbrace underbrace cancel bb cal frak sans bold italic upright mono op attach limits \
scripts stretch";

pub fn typst_math(name: &str) -> Option<String> {
    match name {
        "frac" | "root" | "binom" => Some(format!("{name}($1, $2)$0")),
        _ if is_in(name, MATH_CALLS) => Some(format!("{name}($1)$0")),
        _ => None,
    }
}

/// With the fields that an entry needs.
pub fn bibtex_entry(name: &str) -> Option<String> {
    let fields: &[&str] = match name {
        "article" => &["author", "title", "journal", "year"],
        "book" => &["author", "title", "publisher", "year"],
        "inproceedings" | "incollection" => &["author", "title", "booktitle", "year"],
        "phdthesis" | "mastersthesis" | "thesis" => &["author", "title", "school", "year"],
        "techreport" | "report" => &["author", "title", "institution", "year"],
        "online" => &["author", "title", "url", "year"],
        "string" | "preamble" | "comment" => return None,
        _ => &["author", "title", "year"],
    };
    let fields = fields.iter().zip(2..);
    let fields = fields.map(|(field, number)| format!("  {field} = {{${number}}},\n"));
    let fields: String = fields.collect();
    Some(format!("{name}{{$1,\n{fields}}}$0"))
}

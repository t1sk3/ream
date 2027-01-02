//! Completion without a language server: common commands, and what the project
//! itself has in labels, sources and files. It reads the text only roughly.

use std::{
    collections::BTreeSet,
    fs,
    ops::Range as Bytes,
    path::{Path, PathBuf},
};

use lsp_types::{CompletionItem, CompletionItemKind, CompletionTextEdit, Range, TextEdit};
use ream_project::encoding::read_text;

use crate::{
    MAX_COMPLETIONS, Snippet,
    structure::{self, Label, OwnCommands, Pattern, Source},
    text,
};

mod forms;

const MAX_FILES: usize = 3000;
const MAX_DEPTH: usize = 8;
pub(crate) const MAX_SOURCE: u64 = 4_000_000;

const LATEX: &str = "section subsection subsubsection paragraph chapter part begin end item \
label ref eqref autoref pageref cref Cref nameref cite citep citet parencite textcite autocite footcite \
footnote caption includegraphics input include textbf textit emph underline texttt textsc textrm textsf \
usepackage documentclass title author date maketitle tableofcontents listoffigures listoftables \
newcommand renewcommand newenvironment newtheorem setlength addtolength setcounter addbibresource \
printbibliography bibliography bibliographystyle centering raggedright hline toprule midrule bottomrule \
cmidrule multicolumn multirow linewidth textwidth columnwidth textheight hspace vspace hfill vfill noindent \
newpage clearpage pagebreak linebreak newline appendix frontmatter mainmatter backmatter today LaTeX TeX \
url href hyperref tiny scriptsize footnotesize small normalsize large Large LARGE huge Huge \
bfseries itshape color textcolor colorbox verb lstinputlisting frametitle pause titlepage subfile \
frac dfrac tfrac sqrt sum prod int iint oint lim infty partial nabla cdot cdots ldots vdots ddots times div \
pm mp leq geq neq approx equiv sim simeq cong propto ll gg subset subseteq supset supseteq in notin cup cap \
setminus emptyset forall exists neg land lor implies iff to mapsto rightarrow leftarrow Rightarrow \
Leftarrow leftrightarrow Leftrightarrow longrightarrow uparrow downarrow left right big Big bigg Bigg \
langle rangle lfloor rfloor lceil rceil hat bar vec tilde dot ddot overline overbrace underbrace \
mathbb mathbf mathcal mathfrak mathrm mathsf mathit boldsymbol operatorname text quad qquad \
sin cos tan arcsin arccos arctan sinh cosh tanh log ln exp min max sup inf det dim ker gcd arg deg \
alpha beta gamma delta epsilon varepsilon zeta eta theta vartheta iota kappa lambda mu nu xi pi rho sigma \
tau upsilon phi varphi chi psi omega Gamma Delta Theta Lambda Xi Pi Sigma Upsilon Phi Psi Omega ell hbar \
substack binom choose matrix tag notag nonumber intertext qedhere";

const ENVIRONMENTS: &str = "document itemize enumerate description figure figure* table table* tabular \
tabularx tabular* longtable equation equation* align align* gather gather* multline multline* split cases \
matrix pmatrix bmatrix vmatrix Vmatrix array subequations center flushleft flushright quote quotation \
verse abstract minipage verbatim lstlisting minted tikzpicture axis frame block columns column theorem lemma \
corollary proposition definition example remark proof thebibliography titlepage appendices algorithm \
algorithmic subfigure wrapfigure multicols landscape";

const PACKAGES: &str = "amsmath amssymb amsthm mathtools graphicx hyperref geometry babel fontenc inputenc \
fontspec unicode-math biblatex natbib csquotes booktabs tabularx longtable multirow multicol array \
caption subcaption float wrapfig xcolor tikz pgfplots siunitx cleveref enumitem fancyhdr titlesec setspace \
microtype lmodern listings minted algorithm2e algpseudocode url parskip todonotes lipsum pdfpages \
appendix tcolorbox mhchem chemfig circuitikz bm physics lscape rotating threeparttable glossaries";

const CLASSES: &str = "article report book letter beamer memoir standalone scrartcl scrreprt scrbook \
scrlttr2 extarticle IEEEtran acmart elsarticle llncs revtex4-2 moderncv";

const TYPST: &str = "set show let import include if else for while return context align block box stack \
grid table figure image text par page heading list enum terms link ref cite bibliography footnote outline \
columns colbreak pagebreak linebreak parbreak place pad move rotate scale hide repeat raw math equation \
strong emph underline overline strike highlight smallcaps sub super upper lower lorem quote smartquote \
numbering counter state locate query metadata label document datetime color rgb luma cmyk gradient \
tiling stroke line rect square circle ellipse polygon curve path h v measure layout read csv json \
yaml toml xml cbor eval assert panic repr type range array dictionary str int float calc sys none auto true \
false";

const TYPST_MATH: &str = "frac sqrt root sum product integral lim infinity partial nabla dot dots times \
div plus.minus lt.eq gt.eq eq.not approx equiv tilde prop subset subset.eq supset supset.eq in in.not union \
sect without emptyset forall exists not and or arrow.r arrow.l arrow.r.double arrow.l.r arrow.t arrow.b \
mat vec cases binom abs norm floor ceil round lr mid hat macron arrow tilde accent overline underline \
overbrace underbrace cancel bb cal frak sans bold italic upright mono op text quad thin \
sin cos tan arcsin arccos arctan sinh cosh tanh log ln exp min max sup inf det dim ker gcd arg deg \
alpha beta gamma delta epsilon epsilon.alt zeta eta theta theta.alt iota kappa lambda mu nu xi pi rho sigma \
tau upsilon phi phi.alt chi psi omega Gamma Delta Theta Lambda Xi Pi Sigma Upsilon Phi Psi Omega ell planck \
RR NN ZZ QQ CC dif Dif attach limits scripts stretch class";

const ENTRIES: &str = "article book inproceedings incollection phdthesis mastersthesis techreport misc \
online thesis report manual proceedings inbook booklet unpublished software dataset patent string \
preamble comment";

const FIELDS: &str = "author title year date journal journaltitle booktitle publisher editor volume number \
pages doi url urldate isbn issn eprint eprinttype archiveprefix primaryclass edition series chapter \
institution school organization address location month note howpublished type subtitle language abstract \
keywords translator crossref version";

/// What completion without a server needs to know.
#[derive(Debug, Clone)]
pub struct Builtin {
    /// The project. Without one, only files beside the document count.
    pub project: Option<PathBuf>,
    pub file: PathBuf,
    /// As the editor calls it: `latex`, `typst` or `bibtex`.
    pub language: &'static str,
}

/// What fits at the caret.
#[derive(Debug, PartialEq)]
enum Wanted {
    Words(&'static str, CompletionItemKind, &'static str),
    Environments {
        is_end: bool,
    },
    Labels,
    /// Through a command of the document's own, which adds text around them.
    OwnLabels(Pattern),
    Sources,
    LabelsAndSources,
    /// With one of these endings. `true` leaves the ending out.
    Files(&'static [&'static str], bool),
    /// The argument of another command, which may be one of the document's.
    Argument(String),
}

impl Builtin {
    fn wanted(&self, text: &str, offset: usize) -> Option<(Wanted, Bytes<usize>)> {
        match self.language {
            "latex" => match in_latex(text, offset)? {
                (Wanted::Argument(command), range) => {
                    let others = self.texts(&["tex"]);
                    let own = self.own_commands(text, &others);
                    let pattern = own.references.get(&command).filter(|it| it.argument == 0);
                    Some((Wanted::OwnLabels(pattern?.clone()), range))
                }
                wanted => Some(wanted),
            },
            "typst" => in_typst(text, offset),
            "bibtex" => in_bibtex(text, offset),
            _ => None,
        }
    }

    /// Whether only certain names fit here, such as those of labels or files.
    pub fn expects_name(&self, text: &str, offset: usize) -> bool {
        match self.wanted(text, offset) {
            Some((Wanted::Words(words, ..), _)) => [PACKAGES, CLASSES].contains(&words),
            wanted => wanted.is_some(),
        }
    }

    /// Suggestions for a caret in `text`, the best first. Reads files.
    pub fn completions(&self, text: &str, offset: usize) -> Vec<CompletionItem> {
        let Some((wanted, range)) = self.wanted(text, offset) else {
            return Vec::new();
        };
        let (names, kind, detail) = match wanted {
            Wanted::Words(words, kind, detail) => {
                let words = words.split_whitespace().map(str::to_string);
                (words.collect(), kind, detail)
            }
            Wanted::Environments { is_end } => {
                let open = open_environments(&text[..range.start]);
                let mut names: Vec<_> = open.into_iter().rev().collect();
                if !is_end {
                    names.clear();
                }
                names.extend(ENVIRONMENTS.split_whitespace().map(str::to_string));
                (names, CompletionItemKind::CLASS, "environment")
            }
            Wanted::Labels => (
                self.label_names(text),
                CompletionItemKind::REFERENCE,
                "label",
            ),
            Wanted::OwnLabels(ref pattern) => {
                let names = self.label_names(text).into_iter();
                let names = names.filter_map(|it| pattern.strip(&it).map(str::to_string));
                (names.collect(), CompletionItemKind::REFERENCE, "label")
            }
            Wanted::Argument(_) => return Vec::new(),
            Wanted::Sources => (
                self.source_keys(text),
                CompletionItemKind::REFERENCE,
                "source",
            ),
            Wanted::LabelsAndSources => {
                let mut names = self.label_names(text);
                names.extend(self.source_keys(text));
                (names, CompletionItemKind::REFERENCE, "label or source")
            }
            Wanted::Files(endings, short) => {
                let names = self.files_with(endings, short);
                (names, CompletionItemKind::FILE, "file")
            }
        };
        let typed = &text[range.start..offset];
        let mut seen = BTreeSet::new();
        let mut ranked: Vec<_> = names
            .into_iter()
            .filter(|name| seen.insert(name.clone()))
            .filter_map(|name| {
                let rank = text::rank(typed, &name)?;
                let form = form(&wanted, text, offset, &name);
                // What is typed in full needs no more help.
                (name != typed || form.is_some()).then_some((rank, name, form))
            })
            .collect();
        ranked.sort_by_key(|it| (it.0, it.1 != typed));
        ranked.truncate(MAX_COMPLETIONS);
        let detail = if matches!(wanted, Wanted::Words(LATEX, ..)) && typed == "ream" {
            ranked.insert(0, (0, typed.to_owned(), None));
            "500 sheets, no more, no less"
        } else {
            detail
        };
        let item = |(_, name, form): (u8, String, Option<Form>)| {
            let mut item = CompletionItem {
                label: name.clone(),
                kind: Some(kind),
                detail: Some(detail.to_string()),
                ..CompletionItem::default()
            };
            match form {
                Some(form) => form.write(&mut item, text, range.start),
                None => {
                    let place = Range::new(
                        text::to_editor(text, range.start),
                        text::to_editor(text, range.end),
                    );
                    item.text_edit = Some(CompletionTextEdit::Edit(TextEdit::new(place, name)));
                }
            }
            item
        };
        ranked.into_iter().map(item).collect()
    }

    /// Gives suggestions of a server the places to fill in that they lack.
    pub fn improve(&self, items: &mut [CompletionItem], text: &str, offset: usize) {
        let Some((wanted, range)) = self.wanted(text, offset) else {
            return;
        };
        for item in items {
            if let Some(form) = form(&wanted, text, offset, item.label.trim_start_matches('\\')) {
                form.write(item, text, range.start);
            }
        }
    }

    /// Other files of the project with one of these endings.
    pub(crate) fn files(&self, endings: &[&str]) -> Vec<PathBuf> {
        let parent = self.file.parent();
        let (root, depth) = match (&self.project, parent) {
            (Some(project), _) => (project.as_path(), MAX_DEPTH),
            (None, Some(parent)) => (parent, 0),
            _ => return Vec::new(),
        };
        let mut found = Vec::new();
        let mut folders = vec![(root.to_path_buf(), 0)];
        let mut left = MAX_FILES;
        while let Some((folder, level)) = folders.pop() {
            for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
                left = left.saturating_sub(1);
                if left == 0 {
                    return found;
                }
                let path = entry.path();
                let name = entry.file_name();
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                if name.as_encoded_bytes().starts_with(b".") {
                    continue;
                }
                let ending = path.extension().and_then(|it| it.to_str());
                let ending = ending.unwrap_or_default().to_lowercase();
                if kind.is_dir() {
                    let is_output = name == "target" || name == "node_modules";
                    if level < depth && !is_output {
                        folders.push((path, level + 1));
                    }
                } else if path != self.file && endings.contains(&ending.as_str()) {
                    found.push(path);
                }
            }
        }
        found.sort();
        found
    }

    pub(crate) fn texts(&self, endings: &[&str]) -> Vec<String> {
        let files = self.files(endings).into_iter();
        files
            .filter(|it| fs::metadata(it).is_ok_and(|it| it.len() < MAX_SOURCE))
            .filter_map(|it| read_text(&it).ok())
            .collect()
    }

    /// Those of this text and of the other files in the project.
    pub fn labels(&self, text: &str) -> Vec<Label> {
        let ending = if self.language == "typst" {
            "typ"
        } else {
            "tex"
        };
        let others = self.texts(&[ending]);
        let own = self.own_commands(text, &others);
        let mut labels = structure::labels_with(text, self.language, &own);
        for other in others {
            labels.extend(structure::labels_with(&other, self.language, &own));
        }
        labels
    }

    /// Commands that the project's LaTeX files define themselves.
    pub fn own_commands(&self, text: &str, others: &[String]) -> OwnCommands {
        match self.language {
            "latex" => {
                OwnCommands::of(std::iter::once(text).chain(others.iter().map(String::as_str)))
            }
            _ => OwnCommands::default(),
        }
    }

    /// Those of all bibliographies in the project.
    pub fn sources(&self, text: &str) -> Vec<Source> {
        let keys = between(text, "\\bibitem{", '}');
        let mut sources: Vec<_> = keys
            .map(|key| Source {
                key,
                ..Source::default()
            })
            .collect();
        for bibliography in self.texts(&["bib"]) {
            sources.extend(structure::sources(&bibliography));
        }
        // Typst also reads Hayagriva's YAML.
        for bibliography in self.texts(&["yml", "yaml"]) {
            sources.extend(crate::source::yaml_sources(&bibliography));
        }
        sources
    }

    /// What to write to cite a source or refer to a label at the caret, and
    /// which part of the text that replaces.
    pub fn reference(
        &self,
        text: &str,
        offset: usize,
        name: &str,
        is_source: bool,
    ) -> (Bytes<usize>, String) {
        let here = offset..offset;
        match self.wanted(text, offset) {
            Some((Wanted::Sources, range)) if is_source => {
                let typed = &text[range.clone()];
                // Behind another key, or while one is typed.
                let is_key =
                    !typed.is_empty() && self.source_keys(text).iter().any(|it| it == typed);
                let (range, before) = if is_key { (here, ", ") } else { (range, "") };
                let next = text[offset..].trim_start().chars().next();
                let is_last = next.is_none_or(|it| "},".contains(it));
                let after = if is_last { "" } else { ", " };
                return (range, format!("{before}{name}{after}"));
            }
            Some((Wanted::Labels, range)) if !is_source => return (range, name.to_string()),
            Some((Wanted::OwnLabels(pattern), range)) if !is_source => {
                if let Some(inside) = pattern.strip(name) {
                    return (range, inside.to_string());
                }
            }
            // With the sign that is there already.
            Some((Wanted::LabelsAndSources, range)) => {
                let range = range.start - 1..range.end;
                let code = self.new_reference(text, &range, name, is_source);
                return (range, code);
            }
            _ => {}
        }
        let code = self.new_reference(text, &here, name, is_source);
        (here, code)
    }

    fn new_reference(
        &self,
        text: &str,
        range: &Bytes<usize>,
        name: &str,
        is_source: bool,
    ) -> String {
        if self.language == "typst" {
            let fits = |it: char| it.is_alphanumeric() || "_-:.".contains(it);
            let is_free = !text[range.end..]
                .starts_with(|it: char| it.is_alphanumeric() || "_-[".contains(it))
                && !text[..range.start].ends_with(char::is_alphanumeric);
            return if is_free && name.chars().all(fits) && !name.ends_with([':', '.']) {
                format!("@{name}")
            } else if name.chars().all(fits) {
                let call = if is_source { "cite" } else { "ref" };
                format!("#{call}(<{name}>)")
            } else {
                let call = if is_source { "cite" } else { "ref" };
                format!("#{call}(label(\"{name}\"))")
            };
        }
        let commands: &[&str] = if is_source {
            &[
                "cite",
                "autocite",
                "parencite",
                "citep",
                "textcite",
                "citet",
                "footcite",
            ]
        } else if name.starts_with("eq") {
            &["eqref", "cref"]
        } else {
            &["ref", "autoref", "cref"]
        };
        // The one that is used most, or else the first.
        let count = |it: &&&str| {
            let uses = |open| text.matches(&format!("\\{it}{open}")).count();
            uses('{') + uses('[')
        };
        let command = commands.iter().rev().max_by_key(count).unwrap_or(&"ref");
        format!("\\{command}{{{name}}}")
    }

    fn label_names(&self, text: &str) -> Vec<String> {
        self.labels(text).into_iter().map(|it| it.name).collect()
    }

    fn source_keys(&self, text: &str) -> Vec<String> {
        self.sources(text).into_iter().map(|it| it.key).collect()
    }

    fn files_with(&self, endings: &[&str], short: bool) -> Vec<String> {
        // LaTeX looks from the main file, which is mostly at the top.
        let from = match (&self.project, self.language) {
            (Some(project), "latex") => Some(project.as_path()),
            _ => self.file.parent(),
        };
        let files = self.files(endings).into_iter();
        files
            .filter_map(|it| relative(&it, from?))
            .map(|it| match it.rsplit_once('.') {
                Some((stem, _)) if short => stem.to_string(),
                _ => it,
            })
            .collect()
    }
}

/// What to write for a name with places to fill in.
struct Form {
    /// The source of a [`Snippet`].
    source: String,
    /// It replaces the text up to here.
    end: usize,
}

impl Form {
    fn write(self, item: &mut CompletionItem, text: &str, start: usize) {
        let line = line_before(text, start);
        let indent = &line[..line.len() - line.trim_start().len()];
        let snippet = Snippet::parse_indented(&self.source, indent);
        snippet.attach(item);
        let place = Range::new(
            text::to_editor(text, start),
            text::to_editor(text, self.end),
        );
        let edit = TextEdit::new(place, snippet.text);
        item.text_edit = Some(CompletionTextEdit::Edit(edit));
    }
}

/// `None` if the name alone is right, or not known.
fn form(wanted: &Wanted, text: &str, offset: usize, name: &str) -> Option<Form> {
    let after = &text[offset..];
    if let Wanted::Environments { is_end: false } = wanted {
        let after = after.strip_prefix('}')?;
        let is_last = after.lines().next().unwrap_or_default().trim().is_empty();
        // The one at the caret is not complete and does not count.
        let count = |what| text.matches(&format!("\\{what}{{{name}}}")).count();
        let is_typed = text[..offset].ends_with(&format!("\\begin{{{name}"));
        let has_end = count("end") + usize::from(is_typed) > count("begin");
        return (is_last && !has_end).then(|| Form {
            source: forms::environment(name),
            end: offset + 1,
        });
    }
    let Wanted::Words(words, ..) = wanted else {
        return None;
    };
    // There are arguments already, or the caret is inside a word.
    if after.starts_with(|it: char| it.is_alphanumeric() || "{[(".contains(it)) {
        return None;
    }
    let source = match *words {
        LATEX => forms::latex_command(name),
        TYPST => forms::typst(name),
        TYPST_MATH => forms::typst_math(name),
        ENTRIES => forms::bibtex_entry(name),
        FIELDS => {
            let is_last = after.lines().next().unwrap_or_default().trim().is_empty();
            is_last.then(|| format!("{name} = {{$1}},$0"))
        }
        _ => None,
    };
    Some(Form {
        source: source?,
        end: offset,
    })
}

/// Only for files below or beside `folder`, or a few folders up.
fn relative(file: &Path, folder: &Path) -> Option<String> {
    let shared = file.iter().zip(folder.iter()).take_while(|it| it.0 == it.1);
    let shared = shared.count();
    let up = folder.iter().skip(shared).map(|_| Some(".."));
    let parts: Option<Vec<_>> = up
        .chain(file.iter().skip(shared).map(|it| it.to_str()))
        .collect();
    Some(parts?.join("/"))
}

fn between<'a>(text: &'a str, start: &'a str, end: char) -> impl Iterator<Item = String> + 'a {
    let pieces = text.split(start).skip(1);
    let names = pieces.filter_map(move |it| it.split_once(end).map(|it| it.0));
    names
        .filter(|it| !it.is_empty() && it.len() < 200 && !it.contains('\n'))
        .map(str::to_string)
}

/// Those that have begun and not ended, the innermost last.
pub(crate) fn open_environments(text: &str) -> Vec<String> {
    let mut open: Vec<String> = Vec::new();
    for line in text.lines().filter(|it| !it.trim_start().starts_with('%')) {
        for piece in line.split('\\').skip(1) {
            let name = |start| {
                let rest = piece.strip_prefix(start)?;
                Some(rest.split_once('}')?.0.to_string())
            };
            if let Some(name) = name("begin{") {
                open.push(name);
            } else if let Some(name) = name("end{")
                && let Some(at) = open.iter().rposition(|it| *it == name)
            {
                open.truncate(at);
            }
        }
    }
    open
}

fn line_before(text: &str, offset: usize) -> &str {
    let start = text[..offset].rfind('\n').map_or(0, |it| it + 1);
    &text[start..offset]
}

/// The part of a word before the caret, of letters that `fits`.
fn word(text: &str, offset: usize, fits: impl Fn(char) -> bool) -> Bytes<usize> {
    let letters = text[..offset].chars().rev().take_while(|it| fits(*it));
    offset - letters.map(char::len_utf8).sum::<usize>()..offset
}

fn in_latex(text: &str, offset: usize) -> Option<(Wanted, Bytes<usize>)> {
    use CompletionItemKind as Kind;
    let line = line_before(text, offset);
    let is_comment = line
        .match_indices('%')
        .any(|(at, _)| !line[..at].ends_with('\\'));
    if is_comment {
        return None;
    }
    let name = word(text, offset, char::is_alphabetic);
    if text[..name.start].ends_with('\\') && !text[..name.start].ends_with("\\\\") {
        return Some((Wanted::Words(LATEX, Kind::FUNCTION, "command"), name));
    }
    let open = line.rfind('{').filter(|it| !line[*it..].contains('}'))?;
    let mut before = line[..open].trim_end();
    while before.ends_with(']') {
        before = before[..before.rfind('[')?].trim_end();
    }
    let command = before[before.rfind('\\')? + 1..].trim_end_matches('*');
    let wanted = match command {
        "ref" | "eqref" | "pageref" | "autoref" | "cref" | "Cref" | "nameref" | "vref" => {
            Wanted::Labels
        }
        _ if command.to_lowercase().contains("cite") => Wanted::Sources,
        "begin" => Wanted::Environments { is_end: false },
        "end" => Wanted::Environments { is_end: true },
        "input" | "include" | "subfile" => Wanted::Files(&["tex"], true),
        "includegraphics" => Wanted::Files(&["pdf", "png", "jpg", "jpeg", "eps"], false),
        "addbibresource" => Wanted::Files(&["bib"], false),
        "bibliography" => Wanted::Files(&["bib"], true),
        "usepackage" | "RequirePackage" => Wanted::Words(PACKAGES, Kind::MODULE, "package"),
        "documentclass" => Wanted::Words(CLASSES, Kind::CLASS, "class"),
        _ if command.chars().all(|it| it.is_ascii_alphabetic()) => {
            Wanted::Argument(command.to_string())
        }
        _ => return None,
    };
    let argument = offset - line.len() + open + 1;
    let typed = &text[argument..offset];
    let start = typed.rfind(',').map_or(0, |it| it + 1);
    let space = typed[start..].len() - typed[start..].trim_start().len();
    Some((wanted, argument + start + space..offset))
}

fn in_typst(text: &str, offset: usize) -> Option<(Wanted, Bytes<usize>)> {
    use CompletionItemKind as Kind;
    let line = line_before(text, offset);
    let is_comment = line
        .match_indices("//")
        .any(|(at, _)| !line[..at].ends_with(':'));
    if is_comment {
        return None;
    }
    if line.matches('"').count() % 2 == 1 {
        let open = line.rfind('"')?;
        let before = line[..open].trim_end().trim_end_matches('(');
        let call = &before[word(before, before.len(), char::is_alphabetic)];
        let endings: &[&str] = match call {
            "image" => &["png", "jpg", "jpeg", "gif", "svg", "webp", "pdf"],
            "include" | "import" => &["typ"],
            "bibliography" => &["bib", "yml", "yaml"],
            "csv" => &["csv", "tsv"],
            "json" => &["json"],
            "yaml" => &["yaml", "yml"],
            "toml" => &["toml"],
            "xml" => &["xml"],
            "read" => &["txt", "md", "csv", "typ", "json"],
            _ => return None,
        };
        let range = offset - line.len() + open + 1..offset;
        return Some((Wanted::Files(endings, false), range));
    }
    let name = word(text, offset, |it| {
        it.is_alphanumeric() || "_-:.".contains(it)
    });
    let before = &text[..name.start];
    if let Some(before) = before.strip_suffix('@') {
        // Not in mail addresses.
        let is_word = before.ends_with(char::is_alphanumeric);
        return (!is_word).then_some((Wanted::LabelsAndSources, name));
    }
    if before.ends_with('#') {
        return Some((Wanted::Words(TYPST, Kind::FUNCTION, "Typst"), name));
    }
    let start = text[..offset].rfind("\n\n").map_or(0, |it| it + 2);
    let paragraph = &text[start..offset];
    let dollars = paragraph.matches('$').count() - paragraph.matches("\\$").count();
    if dollars % 2 == 1 && !name.is_empty() {
        return Some((Wanted::Words(TYPST_MATH, Kind::FUNCTION, "formula"), name));
    }
    None
}

fn in_bibtex(text: &str, offset: usize) -> Option<(Wanted, Bytes<usize>)> {
    use CompletionItemKind as Kind;
    let name = word(text, offset, char::is_alphabetic);
    let before = &text[..name.start];
    if before.ends_with('@') {
        return Some((Wanted::Words(ENTRIES, Kind::CLASS, "entry"), name));
    }
    let previous = before.trim_end();
    let is_field = line_before(text, name.start).trim().is_empty() && previous.ends_with(',');
    (is_field && !name.is_empty()).then_some((Wanted::Words(FIELDS, Kind::FIELD, "field"), name))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Project(PathBuf);

    impl Project {
        fn new(name: &str) -> Self {
            let root = std::env::temp_dir().join(format!("ream-{name}-{}", std::process::id()));
            fs::create_dir_all(root.join("parts")).unwrap();
            let write = |name: &str, text: &str| fs::write(root.join(name), text).unwrap();
            write("parts/one.tex", "\\section{A}\\label{sec:one}");
            write("parts/one.typ", "= One <one> and 1 < 2 > 1");
            write(
                "refs.bib",
                "@book{knuth84, title={T}}\n@comment{x}\n@article{ lamport , year=1}",
            );
            write("plot.png", "");
            write("plot.svg", "");
            Self(root)
        }

        /// The labels for a caret at `|`.
        fn ask(&self, language: &'static str, marked: &str) -> Vec<String> {
            let offset = marked.find('|').unwrap();
            let text = marked.replacen('|', "", 1);
            let builtin = Builtin {
                project: Some(self.0.clone()),
                file: self.0.join("main"),
                language,
            };
            let items = builtin.completions(&text, offset).into_iter();
            items.map(|it| it.label).collect()
        }
    }

    impl Drop for Project {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).ok();
        }
    }

    #[test]
    fn completes_latex() {
        let project = Project::new("latex");
        let ask = |text| project.ask("latex", text);
        assert_eq!(ask("\\subsec|")[0], "subsection");
        assert_eq!(ask("\\ref{|}"), ["sec:one"]);
        assert_eq!(ask("\\label{here} \\cref{a, he|"), ["here"]);
        assert_eq!(ask("\\parencite[p. 3]{|}"), ["knuth84", "lamport"]);
        assert_eq!(ask("\\input{|"), ["parts/one"]);
        assert_eq!(ask("\\includegraphics[width=1cm]{pl|}"), ["plot.png"]);
        assert_eq!(ask("\\begin{itemi|}")[0], "itemize");
        assert_eq!(
            ask("\\begin{document}\n\\begin{own}\n\\begin{x}\\end{x}\\end{|")[..2],
            ["own", "document"]
        );
        assert_eq!(ask("\\ream|"), ["ream"]);
        let builtin = Builtin {
            project: None,
            file: "main.tex".into(),
            language: "latex",
        };
        let item = &builtin.completions("\\ream", 5)[0];
        assert!(item.detail.as_ref().unwrap().starts_with("500"));
        for text in ["plain|", "% \\sec|", "a \\\\sec|", "\\textbf{wor|"] {
            assert!(ask(text).is_empty(), "{text}");
        }
    }

    #[test]
    fn completes_for_commands_of_the_document() {
        let project = Project::new("own commands");
        let defined = "\\newcommand{\\secref}[1]{Section~\\ref{sec:#1}}\n";
        let ask = |text: &str| project.ask("latex", &format!("{defined}{text}"));
        // Only those that fit, without what the command adds.
        assert_eq!(ask("\\label{other} \\secref{|}"), ["one"]);
        assert_eq!(ask("\\unknown{|}"), Vec::<String>::new());
    }

    #[test]
    fn names_come_with_places_to_fill_in() {
        let project = Project::new("forms");
        // `‸` shows the places.
        let ask = |language, marked: &str, name: &str| {
            let offset = marked.find('|').unwrap();
            let text = marked.replacen('|', "", 1);
            let builtin = Builtin {
                project: Some(project.0.clone()),
                file: project.0.join("main"),
                language,
            };
            let mut items = builtin.completions(&text, offset).into_iter();
            let item = items.find(|it| it.label == name).unwrap();
            let Some(CompletionTextEdit::Edit(edit)) = &item.text_edit else {
                panic!("no edit");
            };
            let mut new = edit.new_text.clone();
            if let Some(snippet) = Snippet::of(&item) {
                assert_eq!(snippet.text, new);
                let mut places: Vec<_> = snippet.stops.concat();
                places.sort_by_key(|it| it.start);
                for place in places.into_iter().rev() {
                    new.insert(place.start, '‸');
                }
            }
            let [start, end] =
                [edit.range.start, edit.range.end].map(|it| text::from_server(&text, it));
            format!("{}{new}{}", &text[..start], &text[end..])
        };
        for (text, name, after) in [
            ("\\fra|", "frac", "\\frac{‸}{‸}‸"),
            ("\\fra|{a}{b}", "frac", "\\frac{a}{b}"),
            ("\\section|", "section", "\\section{‸}‸"),
            ("\\alph|", "alpha", "\\alpha"),
            (
                "  \\begin{ite|}\nx",
                "itemize",
                "  \\begin{itemize}\n    \\item ‸\n  \\end{itemize}\nx",
            ),
            (
                "\\begin{ite|}\n\\end{itemize}",
                "itemize",
                "\\begin{itemize}\n\\end{itemize}",
            ),
            ("\\ref{|}", "sec:one", "\\ref{sec:one}"),
        ] {
            assert_eq!(ask("latex", text, name), after);
        }
        assert_eq!(ask("typst", "#ima|", "image"), "#image(\"‸\")‸");
        assert_eq!(ask("typst", "$ fra|$", "frac"), "$ frac(‸, ‸)‸$");
        assert_eq!(
            ask("bibtex", "@misc|", "misc"),
            "@misc{‸,\n  author = {‸},\n  title = {‸},\n  year = {‸},\n}‸"
        );
        assert_eq!(
            ask("bibtex", "@misc{a,\n  yea|", "year"),
            "@misc{a,\n  year = {‸},‸"
        );
    }

    #[test]
    fn references_fit_their_place() {
        let project = Project::new("references");
        let write = |language, marked: &str, name: &str, is_source| {
            let offset = marked.find('|').unwrap();
            let mut text = marked.replacen('|', "", 1);
            let builtin = Builtin {
                project: Some(project.0.clone()),
                file: project.0.join("main"),
                language,
            };
            let (range, code) = builtin.reference(&text, offset, name, is_source);
            text.replace_range(range, &code);
            text
        };
        let cite = |text| write("latex", text, "new", true);
        assert_eq!(cite("a |"), "a \\cite{new}");
        assert_eq!(cite("\\citep{a} |"), "\\citep{a} \\citep{new}");
        assert_eq!(cite("\\cite{|}"), "\\cite{new}");
        assert_eq!(cite("\\cite{ne|}"), "\\cite{new}");
        assert_eq!(cite("\\cite{knuth84|}"), "\\cite{knuth84, new}");
        assert_eq!(cite("\\cite{|knuth84}"), "\\cite{new, knuth84}");
        assert_eq!(write("latex", "|", "eq:a", false), "\\eqref{eq:a}");
        assert_eq!(write("latex", "\\ref{|}", "a", false), "\\ref{a}");
        assert_eq!(write("typst", "see |.", "a", false), "see @a.");
        assert_eq!(write("typst", "see @b|", "a", false), "see @a");
        assert_eq!(write("typst", "|word", "a", true), "#cite(<a>)word");
        assert_eq!(write("typst", "|", "a/b", true), "#cite(label(\"a/b\"))");
    }

    #[test]
    fn suggestions_of_servers_get_places() {
        let builtin = Builtin {
            project: None,
            file: "main.tex".into(),
            language: "latex",
        };
        let item = |label: &str| CompletionItem {
            label: label.into(),
            ..CompletionItem::default()
        };
        let mut items = [item("begin"), item("begingroup")];
        builtin.improve(&mut items, "\\beg", 4);
        assert_eq!(Snippet::of(&items[0]).unwrap().text, "begin{}");
        assert_eq!(items[1], item("begingroup"));
    }

    #[test]
    fn completes_typst_and_bibtex() {
        let project = Project::new("typst");
        let ask = |text| project.ask("typst", text);
        assert_eq!(ask("#fig|")[0], "figure");
        assert_eq!(ask("see @|"), ["one", "knuth84", "lamport"]);
        assert_eq!(ask("#image(\"plot.s|\")"), ["plot.svg"]);
        assert_eq!(ask("#include \"|"), ["parts/one.typ"]);
        assert_eq!(ask("$ alp|")[0], "alpha");
        for text in ["plain|", "$x$ alp|", "me@exa|", "// #fig|", "\\$5 alp|"] {
            assert!(ask(text).is_empty(), "{text}");
        }
        let ask = |text| project.ask("bibtex", text);
        assert_eq!(ask("@inpro|")[0], "inproceedings");
        assert_eq!(ask("@book{a,\n  jour|")[0], "journal");
        assert!(ask("@book{a,\n  title = {jour|").is_empty());
    }
}

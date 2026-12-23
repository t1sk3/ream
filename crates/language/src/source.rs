//! A new bibliography entry: a form per kind of source, filled in by hand
//! or from a DOI, an ISBN or an arXiv number, and written as BibTeX or as
//! the YAML that Typst reads (Hayagriva).

use serde_json::Value;

use crate::structure::Source;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Article,
    Book,
    Chapter,
    Conference,
    Thesis,
    Report,
    Online,
    Preprint,
}

impl Kind {
    pub const ALL: [Self; 8] = [
        Self::Article,
        Self::Book,
        Self::Chapter,
        Self::Conference,
        Self::Thesis,
        Self::Report,
        Self::Online,
        Self::Preprint,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Article => tr!("Article"),
            Self::Book => tr!("Book"),
            Self::Chapter => tr!("Chapter"),
            Self::Conference => tr!("Conference paper"),
            Self::Thesis => tr!("Thesis"),
            Self::Report => tr!("Report"),
            Self::Online => tr!("Web page"),
            Self::Preprint => tr!("Preprint"),
        }
    }

    /// The fields its form shows, after authors, title and year.
    pub fn fields(self) -> &'static [Field] {
        use Field::*;
        match self {
            Self::Article => &[Journal, Volume, Issue, Pages, Doi, Url],
            Self::Book => &[Editors, Edition, Publisher, Place, Isbn, Doi, Url],
            Self::Chapter => &[BookTitle, Editors, Pages, Publisher, Place, Isbn, Doi],
            Self::Conference => &[BookTitle, Pages, Publisher, Place, Doi, Url],
            Self::Thesis => &[Degree, Institution, Place, Url],
            Self::Report => &[Institution, Number, Place, Url],
            Self::Online => &[Site, Url, Accessed],
            Self::Preprint => &[Arxiv, Doi, Url],
        }
    }
}

/// A field of a form, after authors, title and year.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Journal,
    BookTitle,
    Site,
    Volume,
    Issue,
    Number,
    Pages,
    Editors,
    Edition,
    Publisher,
    Place,
    Institution,
    Degree,
    Doi,
    Isbn,
    Arxiv,
    Url,
    Accessed,
}

impl Field {
    pub fn name(self) -> &'static str {
        match self {
            Self::Journal => tr!("Journal"),
            Self::BookTitle => tr!("In the book"),
            Self::Site => tr!("Website"),
            Self::Volume => tr!("Volume"),
            Self::Issue => tr!("Issue"),
            Self::Number => tr!("Number"),
            Self::Pages => tr!("Pages"),
            Self::Editors => tr!("Editors"),
            Self::Edition => tr!("Edition"),
            Self::Publisher => tr!("Publisher"),
            Self::Place => tr!("Place"),
            Self::Institution => tr!("Institution"),
            Self::Degree => tr!("Degree"),
            Self::Doi => "DOI",
            Self::Isbn => "ISBN",
            Self::Arxiv => "arXiv",
            Self::Url => tr!("Web address"),
            Self::Accessed => tr!("Seen on"),
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::Journal => tr!("Such as Nature"),
            Self::Pages => "436–444",
            Self::Editors => tr!("Last, First; Last, First"),
            Self::Edition => "2",
            Self::Degree => tr!("PhD or Master"),
            Self::Doi => "10.1038/nature14539",
            Self::Isbn => "978-0-201-03801-0",
            Self::Arxiv => "1706.03762",
            Self::Url => "https://",
            Self::Accessed => "2026-12-23",
            _ => "",
        }
    }
}

/// A source to add, as typed in its form.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NewSource {
    pub kind: Kind,
    pub key: String,
    /// "Last, First", one per person.
    pub authors: Vec<String>,
    pub title: String,
    pub year: String,
    /// The journal, the book, the conference or the website.
    pub container: String,
    pub volume: String,
    pub issue: String,
    pub number: String,
    pub pages: String,
    pub editors: Vec<String>,
    pub edition: String,
    pub publisher: String,
    pub place: String,
    pub institution: String,
    pub degree: String,
    pub doi: String,
    pub isbn: String,
    pub arxiv: String,
    pub url: String,
    pub accessed: String,
}

/// What a source can be looked up by.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Id {
    Doi(String),
    Isbn(String),
    Arxiv(String),
}

impl Id {
    /// Finds a DOI, an ISBN or an arXiv number in what was typed or pasted,
    /// also as a link.
    pub fn find(text: &str) -> Option<Self> {
        let text = text.trim();
        let lower = text.to_ascii_lowercase();
        if let Some(at) = lower.find("10.") {
            let mut doi = text[at..].trim_end_matches(['.', ',', ';']);
            // A bracket around a DOI in a sentence is not part of it.
            while doi.ends_with(')') && doi.matches('(').count() < doi.matches(')').count() {
                doi = doi[..doi.len() - 1].trim_end_matches(['.', ',', ';']);
            }
            if doi.contains('/') && !doi.contains(char::is_whitespace) {
                return Some(Self::Doi(doi.to_owned()));
            }
        }
        let arxiv = lower
            .trim_start_matches("https://")
            .trim_start_matches("http://")
            .trim_start_matches("arxiv.org/abs/")
            .trim_start_matches("arxiv.org/pdf/")
            .trim_start_matches("arxiv:")
            .trim_end_matches(".pdf")
            .trim();
        // Such as 1706.03762 or 1706.03762v5, or hep-th/9901001 before 2007.
        let base = arxiv.split('v').next().unwrap_or(arxiv);
        let is_new = base.split_once('.').is_some_and(|(month, number)| {
            month.len() == 4
                && (4..=5).contains(&number.len())
                && month
                    .chars()
                    .chain(number.chars())
                    .all(|it| it.is_ascii_digit())
        });
        let is_old = arxiv.split_once('/').is_some_and(|(field, number)| {
            field
                .chars()
                .all(|it| it.is_ascii_lowercase() || it == '-' || it == '.')
                && number.len() == 7
                && number.chars().all(|it| it.is_ascii_digit())
        });
        if is_new || is_old {
            return Some(Self::Arxiv(arxiv.to_owned()));
        }
        let digits: String = text
            .chars()
            .filter(|it| it.is_ascii_digit() || *it == 'X' || *it == 'x')
            .collect();
        let only_isbn = text
            .trim_start_matches("ISBN")
            .trim_start_matches("isbn")
            .trim_start_matches(':')
            .chars()
            .all(|it| it.is_ascii_digit() || "-  xX".contains(it));
        if only_isbn && is_isbn(&digits) {
            return Some(Self::Isbn(digits.to_ascii_uppercase()));
        }
        None
    }

    /// The address to ask, and the kind of answer to ask for.
    pub fn request(&self) -> (String, &'static str) {
        match self {
            // doi.org answers for Crossref, DataCite and the others alike.
            Self::Doi(doi) => (
                format!("https://doi.org/{doi}"),
                "application/vnd.citationstyles.csl+json",
            ),
            Self::Isbn(isbn) => (
                format!(
                    "https://openlibrary.org/api/books?bibkeys=ISBN:{isbn}&format=json&jscmd=data"
                ),
                "application/json",
            ),
            Self::Arxiv(id) => (
                format!("https://export.arxiv.org/api/query?id_list={id}"),
                "application/atom+xml",
            ),
        }
    }

    /// The source in the answer to [`Self::request`].
    pub fn read(&self, answer: &str) -> Option<NewSource> {
        let mut source = match self {
            Self::Doi(_) => from_csl(&serde_json::from_str(answer).ok()?),
            Self::Isbn(isbn) => from_open_library(&serde_json::from_str(answer).ok()?, isbn),
            Self::Arxiv(_) => from_arxiv(answer),
        }?;
        source.key = source.suggested_key();
        Some(source)
    }
}

/// Whether the digits of an ISBN add up, for 10 or 13 of them.
fn is_isbn(digits: &str) -> bool {
    let values: Vec<u32> = digits
        .chars()
        .map(|it| it.to_digit(10).unwrap_or(10))
        .collect();
    match values.len() {
        10 => {
            let sum: u32 = values
                .iter()
                .enumerate()
                .map(|(at, it)| (10 - at as u32) * it)
                .sum();
            sum.is_multiple_of(11)
        }
        13 if !digits.contains(['X', 'x']) => {
            let sum: u32 = values
                .iter()
                .enumerate()
                .map(|(at, it)| if at % 2 == 0 { *it } else { 3 * it })
                .sum();
            sum.is_multiple_of(10)
        }
        _ => false,
    }
}

fn text_of(value: &Value) -> String {
    match value {
        Value::String(it) => it.trim().to_owned(),
        Value::Number(it) => it.to_string(),
        Value::Array(it) => it.first().map(text_of).unwrap_or_default(),
        _ => String::new(),
    }
}

/// Tags of HTML and MathML that some publishers put in titles.
fn without_tags(text: &str) -> String {
    let mut plain = String::new();
    let mut inside = false;
    for char in text.chars() {
        match char {
            '<' => inside = true,
            '>' if inside => inside = false,
            _ if !inside => plain.push(char),
            _ => {}
        }
    }
    plain.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn csl_people(value: &Value) -> Vec<String> {
    let Some(people) = value.as_array() else {
        return Vec::new();
    };
    people
        .iter()
        .filter_map(|person| {
            let family = text_of(&person["family"]);
            let given = text_of(&person["given"]);
            match (family.is_empty(), given.is_empty()) {
                (false, false) => Some(format!("{family}, {given}")),
                (false, true) => Some(family),
                // Groups, such as a collaboration, have only a name.
                _ => Some(text_of(&person["literal"])).filter(|it| !it.is_empty()),
            }
        })
        .collect()
}

/// From CSL JSON, which doi.org gives for every DOI.
pub fn from_csl(json: &Value) -> Option<NewSource> {
    let title = without_tags(&text_of(&json["title"]));
    if title.is_empty() {
        return None;
    }
    let kind = match json["type"].as_str().unwrap_or_default() {
        "book" | "monograph" | "edited-book" | "reference-book" => Kind::Book,
        "chapter" | "book-chapter" | "book-section" | "entry" | "entry-encyclopedia" => {
            Kind::Chapter
        }
        "paper-conference" | "proceedings-article" => Kind::Conference,
        "thesis" | "dissertation" => Kind::Thesis,
        "report" => Kind::Report,
        "posted-content" | "article" => Kind::Preprint,
        "webpage" | "post" | "post-weblog" => Kind::Online,
        _ => Kind::Article,
    };
    let year = ["issued", "published-print", "published-online", "created"]
        .iter()
        .find_map(|it| json[*it]["date-parts"][0][0].as_i64())
        .map_or(String::new(), |it| it.to_string());
    let isbn = text_of(&json["ISBN"]);
    Some(NewSource {
        kind,
        key: String::new(),
        authors: csl_people(&json["author"]),
        title,
        year,
        container: without_tags(&text_of(&json["container-title"])),
        volume: text_of(&json["volume"]),
        issue: text_of(&json["issue"]),
        number: text_of(&json["number"]),
        pages: text_of(&json["page"]).replace('-', "–"),
        editors: csl_people(&json["editor"]),
        edition: text_of(&json["edition"]),
        publisher: text_of(&json["publisher"]),
        place: text_of(&json["publisher-place"]),
        institution: if kind == Kind::Thesis || kind == Kind::Report {
            text_of(&json["publisher"])
        } else {
            String::new()
        },
        degree: String::new(),
        doi: text_of(&json["DOI"]),
        isbn,
        arxiv: String::new(),
        // A link to the DOI only repeats it.
        url: Some(text_of(&json["URL"]))
            .filter(|it| !it.contains("doi.org/"))
            .unwrap_or_default(),
        accessed: String::new(),
    })
}

/// From Open Library's answer for one ISBN.
pub fn from_open_library(json: &Value, isbn: &str) -> Option<NewSource> {
    let book = json.as_object()?.values().next()?;
    let title = text_of(&book["title"]);
    if title.is_empty() {
        return None;
    }
    let title = match book["subtitle"].as_str() {
        Some(subtitle) if !subtitle.trim().is_empty() => format!("{title}: {}", subtitle.trim()),
        _ => title,
    };
    let names = |value: &Value| -> Vec<String> {
        value
            .as_array()
            .map(|it| {
                it.iter()
                    .map(|person| last_first(&text_of(&person["name"])))
                    .filter(|it| !it.is_empty())
                    .collect()
            })
            .unwrap_or_default()
    };
    let year = text_of(&book["publish_date"])
        .split(|it: char| !it.is_ascii_digit())
        .find(|it| it.len() == 4)
        .unwrap_or_default()
        .to_owned();
    Some(NewSource {
        kind: Kind::Book,
        authors: names(&book["authors"]),
        title,
        year,
        publisher: text_of(&book["publishers"][0]["name"]),
        place: text_of(&book["publish_places"][0]["name"]),
        isbn: isbn.to_owned(),
        ..NewSource::default()
    })
}

/// "First Last" as "Last, First"; names that already have a comma stay.
fn last_first(name: &str) -> String {
    let name = name.trim();
    if name.contains(',') {
        return name.to_owned();
    }
    match name.rsplit_once(' ') {
        Some((given, family)) => format!("{family}, {given}"),
        None => name.to_owned(),
    }
}

/// The text of the first `<tag>` in `xml`, from `from` on.
fn tag<'a>(xml: &'a str, name: &str) -> Option<&'a str> {
    let open = format!("<{name}");
    let start = xml.find(&open)?;
    let body = start + xml[start..].find('>')? + 1;
    let end = body + xml[body..].find(&format!("</{name}>"))?;
    Some(&xml[body..end])
}

fn unescape_xml(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// From the Atom feed of arXiv's API for one paper.
pub fn from_arxiv(xml: &str) -> Option<NewSource> {
    let entry = tag(xml, "entry")?;
    let title = unescape_xml(tag(entry, "title")?)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    // Without a paper, arXiv answers with an entry titled "Error".
    if title.is_empty() || title == "Error" {
        return None;
    }
    let mut authors = Vec::new();
    let mut rest = entry;
    while let Some(at) = rest.find("<author>") {
        rest = &rest[at + "<author>".len()..];
        if let Some(name) = tag(rest, "name") {
            authors.push(last_first(&unescape_xml(name)));
        }
    }
    let id = tag(entry, "id").unwrap_or_default();
    let id = id
        .rsplit_once("/abs/")
        .map_or(id, |it| it.1)
        .trim()
        .to_owned();
    let year = tag(entry, "published")
        .unwrap_or_default()
        .chars()
        .take(4)
        .collect();
    // A paper that was published since has its DOI here.
    let doi = tag(entry, "arxiv:doi")
        .map(unescape_xml)
        .unwrap_or_default();
    let journal = tag(entry, "arxiv:journal_ref")
        .map(unescape_xml)
        .unwrap_or_default();
    let without_version = id.split('v').next().unwrap_or(&id).to_owned();
    Some(NewSource {
        kind: Kind::Preprint,
        authors,
        title,
        year,
        container: journal,
        doi,
        url: format!("https://arxiv.org/abs/{without_version}"),
        arxiv: without_version,
        ..NewSource::default()
    })
}

/// Text as BibTeX keeps it: braces keep capitals, and signs are escaped.
fn bibtex_text(text: &str) -> String {
    let mut escaped = String::new();
    for char in text.trim().chars() {
        match char {
            '&' | '%' | '$' | '#' | '_' => escaped.extend(['\\', char]),
            '{' | '}' => {}
            '\n' | '\r' => escaped.push(' '),
            _ => escaped.push(char),
        }
    }
    escaped
}

/// A line `name: "value"`, if there is a value.
fn put(lines: &mut Vec<String>, indent: &str, name: &str, value: &str) {
    if !value.trim().is_empty() {
        lines.push(format!("{indent}{name}: {}", yaml_text(value)));
    }
}

fn yaml_text(text: &str) -> String {
    format!(
        "\"{}\"",
        text.trim()
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace(['\n', '\r'], " ")
    )
}

/// The first word of a title that says something.
fn first_word(title: &str) -> String {
    const SMALL: [&str; 12] = [
        "a", "an", "the", "on", "of", "in", "for", "to", "and", "with", "de", "het",
    ];
    title
        .split(|it: char| !it.is_alphanumeric())
        .find(|it| !it.is_empty() && !SMALL.contains(&it.to_lowercase().as_str()))
        .unwrap_or_default()
        .to_lowercase()
}

/// Only letters and digits a key can have everywhere, without accents.
fn key_part(text: &str) -> String {
    text.chars()
        .filter_map(|it| match it {
            'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => Some('a'),
            'é' | 'è' | 'ê' | 'ë' => Some('e'),
            'í' | 'ì' | 'î' | 'ï' => Some('i'),
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ø' => Some('o'),
            'ú' | 'ù' | 'û' | 'ü' => Some('u'),
            'ç' => Some('c'),
            'ñ' => Some('n'),
            'ß' => Some('s'),
            it if it.is_ascii_alphanumeric() => Some(it.to_ascii_lowercase()),
            _ => None,
        })
        .collect()
}

impl NewSource {
    /// Such as `lecun2015deep`: the first author, the year and the first
    /// word of the title that says something.
    pub fn suggested_key(&self) -> String {
        let family = self
            .authors
            .first()
            .or(self.editors.first())
            .map(|it| it.split(',').next().unwrap_or(it))
            .unwrap_or_default();
        let key = format!(
            "{}{}{}",
            key_part(family),
            key_part(&self.year),
            key_part(&first_word(&self.title))
        );
        if key.is_empty() {
            "source".to_owned()
        } else {
            key
        }
    }

    /// The key as typed, without signs a key cannot have, or else the
    /// suggested one.
    pub fn key(&self) -> String {
        let key: String = self
            .key
            .trim()
            .chars()
            .filter(|it| !it.is_whitespace() && !",{}#%\"'()=\\".contains(*it))
            .collect();
        if key.is_empty() {
            self.suggested_key()
        } else {
            key
        }
    }

    /// As the list of sources shows it, to find a duplicate.
    pub fn source(&self) -> Source {
        let authors = self
            .authors
            .iter()
            .map(|it| it.as_str())
            .collect::<Vec<_>>();
        Source {
            key: self.key(),
            kind: self.bibtex_kind().to_owned(),
            title: self.title.trim().to_owned(),
            // As a file shows them, such as "LeCun et al.".
            authors: crate::structure::authors(&authors.join(" and ")),
            people: authors.join(" and "),
            year: self.year.trim().to_owned(),
        }
    }

    fn bibtex_kind(&self) -> &'static str {
        match self.kind {
            Kind::Article => "article",
            Kind::Book => "book",
            Kind::Chapter => "incollection",
            Kind::Conference => "inproceedings",
            Kind::Thesis if self.degree.to_lowercase().starts_with('m') => "mastersthesis",
            Kind::Thesis => "phdthesis",
            Kind::Report => "techreport",
            Kind::Online | Kind::Preprint => "misc",
        }
    }

    pub fn to_bibtex(&self) -> String {
        let mut fields: Vec<(&str, String)> = Vec::new();
        let mut put = |name: &'static str, value: &str| {
            if !value.trim().is_empty() {
                fields.push((name, bibtex_text(value)));
            }
        };
        let people = |it: &[String]| it.join(" and ");
        put("author", &people(&self.authors));
        put("title", &self.title);
        match self.kind {
            Kind::Article => put("journal", &self.container),
            Kind::Chapter | Kind::Conference => put("booktitle", &self.container),
            Kind::Online => put("howpublished", &self.container),
            Kind::Preprint => put("note", &self.container),
            _ => {}
        }
        put("editor", &people(&self.editors));
        put("year", &self.year);
        put("volume", &self.volume);
        put(
            "number",
            if self.issue.is_empty() {
                &self.number
            } else {
                &self.issue
            },
        );
        put("pages", &self.pages.replace('–', "--"));
        put("edition", &self.edition);
        put("publisher", &self.publisher);
        match self.kind {
            Kind::Thesis => put("school", &self.institution),
            Kind::Report => put("institution", &self.institution),
            _ => {}
        }
        put("address", &self.place);
        put("isbn", &self.isbn);
        if !self.arxiv.trim().is_empty() {
            put("eprint", &self.arxiv);
            put("archiveprefix", "arXiv");
        }
        // Signs in addresses must stay as they are.
        if !self.doi.trim().is_empty() {
            fields.push(("doi", self.doi.trim().to_owned()));
        }
        if !self.url.trim().is_empty() {
            fields.push(("url", self.url.trim().to_owned()));
        }
        if !self.accessed.trim().is_empty() {
            fields.push(("urldate", self.accessed.trim().to_owned()));
        }
        let width = fields.iter().map(|it| it.0.len()).max().unwrap_or(0);
        let lines: Vec<_> = fields
            .iter()
            .map(|(name, value)| format!("  {name:width$} = {{{value}}}"))
            .collect();
        format!(
            "@{}{{{},\n{}\n}}",
            self.bibtex_kind(),
            self.key(),
            lines.join(",\n")
        )
    }

    /// As Hayagriva's YAML, which Typst reads.
    pub fn to_yaml(&self) -> String {
        let mut lines = vec![format!("{}:", self.key())];
        let kind = match self.kind {
            Kind::Article | Kind::Conference | Kind::Preprint => "article",
            Kind::Book => "book",
            Kind::Chapter => "chapter",
            Kind::Thesis => "thesis",
            Kind::Report => "report",
            Kind::Online => "web",
        };
        put(&mut lines, "  ", "type", kind);
        put(&mut lines, "  ", "title", &self.title);
        let people = |lines: &mut Vec<String>, name: &str, people: &[String]| {
            if !people.is_empty() {
                let names: Vec<_> = people.iter().map(|it| yaml_text(it)).collect();
                lines.push(format!("  {name}: [{}]", names.join(", ")));
            }
        };
        people(&mut lines, "author", &self.authors);
        if self.kind != Kind::Chapter {
            people(&mut lines, "editor", &self.editors);
        }
        put(&mut lines, "  ", "date", &self.year);
        put(&mut lines, "  ", "edition", &self.edition);
        put(&mut lines, "  ", "page-range", &self.pages);
        let parent = match self.kind {
            Kind::Article | Kind::Preprint => Some("periodical"),
            Kind::Conference => Some("proceedings"),
            Kind::Chapter => Some("book"),
            Kind::Online => Some("web"),
            _ => None,
        };
        let has_parent = parent.is_some() && !self.container.trim().is_empty();
        if let Some(parent) = parent.filter(|_| has_parent) {
            lines.push("  parent:".to_owned());
            put(&mut lines, "    ", "type", parent);
            put(&mut lines, "    ", "title", &self.container);
            put(&mut lines, "    ", "volume", &self.volume);
            put(&mut lines, "    ", "issue", &self.issue);
        } else {
            put(&mut lines, "  ", "volume", &self.volume);
        }
        let publisher_indent = if self.kind == Kind::Chapter && has_parent {
            "    "
        } else {
            "  "
        };
        put(&mut lines, publisher_indent, "publisher", &self.publisher);
        put(&mut lines, publisher_indent, "location", &self.place);
        if self.kind == Kind::Chapter && has_parent && !self.editors.is_empty() {
            let names: Vec<_> = self.editors.iter().map(|it| yaml_text(it)).collect();
            lines.push(format!("    editor: [{}]", names.join(", ")));
        }
        put(&mut lines, "  ", "organization", &self.institution);
        if self.kind == Kind::Thesis {
            put(&mut lines, "  ", "genre", &self.degree);
        }
        let serials: Vec<_> = [
            ("doi", &self.doi),
            ("isbn", &self.isbn),
            ("arxiv", &self.arxiv),
            ("serial", &self.number),
        ]
        .into_iter()
        .filter(|it| !it.1.trim().is_empty())
        .collect();
        if !serials.is_empty() {
            lines.push("  serial-number:".to_owned());
            for (name, value) in serials {
                lines.push(format!("    {name}: {}", yaml_text(value)));
            }
        }
        if !self.url.trim().is_empty() {
            if self.accessed.trim().is_empty() {
                lines.push(format!("  url: {}", yaml_text(&self.url)));
            } else {
                lines.push("  url:".to_owned());
                lines.push(format!("    value: {}", yaml_text(&self.url)));
                lines.push(format!("    date: {}", yaml_text(&self.accessed)));
            }
        }
        lines.join("\n")
    }
}

/// The sources of a Hayagriva YAML file: each entry at the top level with
/// its title, authors and date.
pub fn yaml_sources(text: &str) -> Vec<Source> {
    let mut sources: Vec<Source> = Vec::new();
    let value = |line: &str| -> String {
        let value = line.split_once(':').map_or("", |it| it.1).trim();
        value
            .trim_matches(|it| it == '"' || it == '\'')
            .replace("\\\"", "\"")
    };
    for line in text.lines() {
        if line.trim_start().starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let indent = line.len() - line.trim_start().len();
        let trimmed = line.trim();
        if indent == 0 {
            if let Some(key) = trimmed.strip_suffix(':')
                && !key.contains(char::is_whitespace)
            {
                sources.push(Source {
                    key: key.trim_matches('"').to_owned(),
                    ..Source::default()
                });
            }
            continue;
        }
        // Only the entry's own fields, not those of its parent.
        let Some(source) = sources.last_mut().filter(|_| indent <= 2) else {
            continue;
        };
        let name = trimmed.split(':').next().unwrap_or_default();
        match name {
            "type" => source.kind = value(trimmed).to_lowercase(),
            "title" => source.title = value(trimmed),
            "date" => source.year = value(trimmed).chars().take(4).collect(),
            "author" => {
                let list = value(trimmed);
                let names: Vec<_> = list
                    .trim_matches(['[', ']'])
                    .split("\", \"")
                    .map(|it| it.trim_matches(['"', ' ']).to_owned())
                    .filter(|it| !it.is_empty())
                    .collect();
                source.people = names.join(" and ");
                source.authors = match names.as_slice() {
                    [] => String::new(),
                    [one] => family(one),
                    [one, two] => format!("{} and {}", family(one), family(two)),
                    [one, ..] => format!("{} et al.", family(one)),
                };
            }
            _ => {}
        }
    }
    // Other YAML files, such as settings, have no such entries.
    sources.retain(|it| !it.title.is_empty() || !it.kind.is_empty());
    sources
}

fn family(name: &str) -> String {
    name.split(',').next().unwrap_or(name).trim().to_owned()
}

/// The key of the entry in a bibliography, BibTeX or YAML, that is the
/// same source: with the same DOI, or the same title, year and authors.
pub fn find_same(text: &str, new: &NewSource) -> Option<String> {
    let doi = new.doi.trim().to_lowercase();
    let has_doi = |entry: &str| !doi.is_empty() && dois(entry).contains(&doi);
    let source = new.source();
    let bibtex = crate::structure::read_sources(text);
    if !bibtex.is_empty() {
        return bibtex.into_iter().find_map(|(it, range)| {
            (has_doi(&text[range]) || crate::bibliography::is_same(&it, &source)).then_some(it.key)
        });
    }
    // In YAML, an entry goes from its key to the next one.
    let mut starts: Vec<usize> = text
        .match_indices('\n')
        .map(|it| it.0 + 1)
        .chain([0])
        .filter(|it| text[*it..].starts_with(|it: char| !it.is_whitespace() && it != '#'))
        .collect();
    starts.sort_unstable();
    starts.iter().enumerate().find_map(|(index, start)| {
        let end = starts.get(index + 1).copied().unwrap_or(text.len());
        let entry = &text[*start..end];
        let found = yaml_sources(entry).into_iter().next()?;
        (has_doi(entry) || crate::bibliography::is_same(&found, &source)).then_some(found.key)
    })
}

/// The DOIs in a bibliography, BibTeX or YAML, in lower case.
pub fn dois(text: &str) -> Vec<String> {
    let lower = text.to_lowercase();
    let mut found = Vec::new();
    for (at, _) in lower.match_indices("doi") {
        let rest = &lower[at + 3..];
        let rest = rest.trim_start_matches([' ', '\t', '=', ':', '{', '"']);
        if rest.starts_with("10.") {
            let doi: String = rest
                .chars()
                .take_while(|it| !it.is_whitespace() && !"}\",".contains(*it))
                .collect();
            found.push(doi);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn deep_learning() -> NewSource {
        let json: Value = serde_json::from_str(include_str!("../tests/fixtures/doi.json")).unwrap();
        let mut source = from_csl(&json).unwrap();
        source.key = source.suggested_key();
        source
    }

    #[test]
    fn identifiers_are_found_as_typed_or_pasted() {
        let doi = |it: &str| Some(Id::Doi(it.to_owned()));
        assert_eq!(Id::find("10.1038/nature14539"), doi("10.1038/nature14539"));
        assert_eq!(
            Id::find("https://doi.org/10.1038/nature14539."),
            doi("10.1038/nature14539")
        );
        assert_eq!(Id::find("doi:10.1000/xyz(1)"), doi("10.1000/xyz(1)"));
        let arxiv = |it: &str| Some(Id::Arxiv(it.to_owned()));
        assert_eq!(Id::find("1706.03762"), arxiv("1706.03762"));
        assert_eq!(Id::find("arXiv:1706.03762v5"), arxiv("1706.03762v5"));
        assert_eq!(
            Id::find("https://arxiv.org/abs/hep-th/9901001"),
            arxiv("hep-th/9901001")
        );
        let isbn = |it: &str| Some(Id::Isbn(it.to_owned()));
        assert_eq!(Id::find("978-0-201-03804-0"), isbn("9780201038040"));
        assert_eq!(Id::find("ISBN 0-201-03801-3"), isbn("0201038013"));
        assert_eq!(Id::find("978-0-201-03804-1"), None);
        assert_eq!(Id::find("Deep learning"), None);
    }

    #[test]
    fn a_doi_becomes_an_entry_in_both_formats() {
        let source = deep_learning();
        assert_eq!(source.kind, Kind::Article);
        assert_eq!(source.key, "lecun2015deep");
        assert_eq!(
            source.to_bibtex(),
            "@article{lecun2015deep,\n  author    = {LeCun, Yann and Bengio, Yoshua and Hinton, Geoffrey},\n  title     = {Deep learning},\n  journal   = {Nature},\n  year      = {2015},\n  volume    = {521},\n  number    = {7553},\n  pages     = {436--444},\n  publisher = {Springer Science and Business Media LLC},\n  doi       = {10.1038/nature14539}\n}"
        );
        assert_eq!(
            source.to_yaml(),
            "lecun2015deep:\n  type: \"article\"\n  title: \"Deep learning\"\n  author: [\"LeCun, Yann\", \"Bengio, Yoshua\", \"Hinton, Geoffrey\"]\n  date: \"2015\"\n  page-range: \"436–444\"\n  parent:\n    type: \"periodical\"\n    title: \"Nature\"\n    volume: \"521\"\n    issue: \"7553\"\n  publisher: \"Springer Science and Business Media LLC\"\n  serial-number:\n    doi: \"10.1038/nature14539\""
        );
    }

    #[test]
    fn a_book_comes_from_its_isbn() {
        let json: Value =
            serde_json::from_str(include_str!("../tests/fixtures/isbn.json")).unwrap();
        let source = from_open_library(&json, "9780201038040").unwrap();
        assert_eq!(source.kind, Kind::Book);
        assert_eq!(source.authors, ["Knuth, Donald"]);
        assert_eq!(
            source.title,
            "The Art of Computer Programming: Volume 4A: Combinatorial Algorithms, Part 1"
        );
        assert_eq!(source.year, "2011");
        assert_eq!(source.publisher, "Addison-Wesley");
        assert_eq!(source.place, "Upper Saddle River, NJ");
        assert_eq!(source.suggested_key(), "knuth2011art");
        assert!(source.to_bibtex().contains("isbn      = {9780201038040}"));
    }

    #[test]
    fn a_preprint_comes_from_arxiv() {
        let source = from_arxiv(include_str!("../tests/fixtures/arxiv.xml")).unwrap();
        assert_eq!(source.kind, Kind::Preprint);
        assert_eq!(source.title, "Attention Is All You Need");
        assert_eq!(source.authors[0], "Vaswani, Ashish");
        assert_eq!(source.authors.len(), 8);
        assert_eq!(source.year, "2017");
        assert_eq!(source.arxiv, "1706.03762");
        assert_eq!(source.suggested_key(), "vaswani2017attention");
        let bibtex = source.to_bibtex();
        assert!(bibtex.starts_with("@misc{"), "{bibtex}");
        assert!(bibtex.contains("eprint        = {1706.03762}"), "{bibtex}");
        assert!(source.to_yaml().contains("    arxiv: \"1706.03762\""));
        assert!(from_arxiv("<feed><entry><title>Error</title></entry></feed>").is_none());
    }

    #[test]
    fn yaml_bibliographies_are_read_back() {
        let source = deep_learning();
        let text = format!(
            "{}\n\nother:\n  type: book\n  title: Other\n",
            source.to_yaml()
        );
        let sources = yaml_sources(&text);
        assert_eq!(sources.len(), 2);
        assert_eq!(sources[0].key, "lecun2015deep");
        assert_eq!(sources[0].title, "Deep learning");
        assert_eq!(sources[0].authors, "LeCun et al.");
        assert_eq!(sources[0].year, "2015");
        assert_eq!(sources[1].title, "Other");
        assert_eq!(dois(&text), ["10.1038/nature14539"]);
        assert_eq!(dois(&source.to_bibtex()), ["10.1038/nature14539"]);
    }

    #[test]
    fn a_source_that_is_there_already_is_found() {
        let source = deep_learning();
        let mut other = source.clone();
        other.title = "Something else".into();
        other.key = "other".into();
        other.doi = String::new();
        for text in [
            format!("{}\n\n{}\n", other.to_bibtex(), source.to_bibtex()),
            format!("{}\n\n{}\n", other.to_yaml(), source.to_yaml()),
        ] {
            assert_eq!(find_same(&text, &source).as_deref(), Some("lecun2015deep"));
            // By its DOI, also with another title.
            let mut renamed = source.clone();
            renamed.title = "Deep Learning (review)".into();
            assert_eq!(find_same(&text, &renamed).as_deref(), Some("lecun2015deep"));
            // By its title, year and authors, also without a DOI.
            let mut bare = source.clone();
            bare.doi = String::new();
            assert_eq!(find_same(&text, &bare).as_deref(), Some("lecun2015deep"));
            let mut new = bare.clone();
            new.year = "2016".into();
            assert_eq!(find_same(&text, &new), None);
        }
    }

    #[test]
    fn signs_and_odd_keys_are_kept_safe() {
        let source = NewSource {
            key: "my key, {1}".into(),
            title: "50% of R&D in C#".into(),
            authors: vec!["O\"Brien, Pat".into()],
            ..NewSource::default()
        };
        let bibtex = source.to_bibtex();
        assert!(bibtex.starts_with("@article{mykey1,"), "{bibtex}");
        assert!(bibtex.contains("{50\\% of R\\&D in C\\#}"), "{bibtex}");
        assert!(source.to_yaml().contains("author: [\"O\\\"Brien, Pat\"]"));
    }
}

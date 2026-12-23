//! Typst: a file does not see the imports of the main file, so created
//! files import one shared file, `packages.typ`, and only that names each
//! package and its version. Where the project already imports a package,
//! its version is used.

use crate::Need;

/// The name of the shared file, in the folder of created files.
pub const FILE: &str = "packages.typ";
const PREFIX: &str = "@preview/";

/// The packages that `text` imports from Typst Universe, with their
/// versions, such as `("cetz", "0.4.2")`.
pub fn versions_in(text: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    for (start, _) in text.match_indices(PREFIX) {
        let rest = &text[start + PREFIX.len()..];
        let spec = rest.split(['"', ' ', '\n']).next().unwrap_or("");
        if let Some((name, version)) = spec.split_once(':')
            && is_name(name)
            && !version.is_empty()
            && version.chars().all(|it| it.is_ascii_digit() || it == '.')
            && !found.iter().any(|(it, _): &(String, String)| it == name)
        {
            found.push((name.to_owned(), version.to_owned()));
        }
    }
    found
}

fn is_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|it| it.is_ascii_alphanumeric() || it == '-' || it == '_')
}

/// The shared file with every Typst package in `needs`. What it had stays;
/// a package new to it gets the version that the project already uses,
/// from `in_project`, or else the one that is needed.
pub fn update(existing: Option<&str>, needs: &[Need], in_project: &[(String, String)]) -> String {
    let mut text = existing.map_or_else(
        || {
            format!(
                "// {}\n",
                tr!("The packages of the files that Ream's creators make. Ream keeps this file up to date.")
            )
        },
        str::to_owned,
    );
    let have = versions_in(&text);
    for need in needs {
        let Need::Typst { name, version } = need else {
            continue;
        };
        if have.iter().any(|(it, _)| it == name) || text.contains(&format!("{PREFIX}{name}:")) {
            continue;
        }
        let version = in_project
            .iter()
            .find(|(it, _)| it == name)
            .map_or(version.as_str(), |(_, it)| it.as_str());
        if !text.ends_with('\n') {
            text.push('\n');
        }
        text += &format!("#import \"{PREFIX}{name}:{version}\"\n");
    }
    text
}

/// The shared file without the packages that `needs` no longer has.
pub fn unneeded(existing: &str, needs: &[Need]) -> String {
    let needed = |name: &str| {
        needs
            .iter()
            .any(|it| matches!(it, Need::Typst { name: it, .. } if it == name))
    };
    let lines = existing.split_inclusive('\n').filter(|line| {
        let imports = versions_in(line);
        !line.trim_start().starts_with("#import") || imports.iter().all(|(name, _)| needed(name))
    });
    lines.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn needs(name: &str, version: &str) -> Need {
        Need::Typst {
            name: name.into(),
            version: version.into(),
        }
    }

    #[test]
    fn packages_are_named_once_with_the_projects_version() {
        let project = versions_in("#import \"@preview/cetz:0.3.1\": canvas, draw\n");
        assert_eq!(project, [("cetz".to_owned(), "0.3.1".to_owned())]);

        let text = update(
            None,
            &[needs("cetz", "0.4.2"), needs("fletcher", "0.5.8")],
            &project,
        );
        assert!(
            text.ends_with(
                "#import \"@preview/cetz:0.3.1\"\n#import \"@preview/fletcher:0.5.8\"\n"
            )
        );
        // Nothing twice.
        assert_eq!(update(Some(&text), &[needs("cetz", "0.4.2")], &[]), text);

        let fewer = unneeded(&text, &[needs("fletcher", "0.5.8")]);
        assert!(!fewer.contains("cetz") && fewer.contains("fletcher") && fewer.starts_with("// "));
    }
}

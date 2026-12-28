//! Which files a project has, and their names, as a document that merges.
//! Without a host, everyone has to come to the same names by themselves.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::Result;
use loro::{Container, ExportMode, LoroDoc, LoroMap, LoroValue, ValueOrContainer, VersionVector};

use crate::{FileId, FolderRename, is_safe_path, renames::Renames};

const FILES: &str = "files";
/// Folders that were renamed. Versions before 0.11 do not look at it.
const RENAMES: &str = "renames";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub path: String,
    /// Only for files that are not text.
    pub blob: Option<Blob>,
    pub gone: bool,
    /// Older files keep their name when two want the same one.
    born: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Blob {
    /// Of the content, to compare it with what is on disk.
    pub hash: String,
    /// Where it is kept.
    pub name: String,
}

pub struct Tree {
    doc: LoroDoc,
}

impl Tree {
    pub fn new() -> Self {
        Self {
            doc: LoroDoc::new(),
        }
    }

    pub fn from_snapshot(snapshot: &[u8]) -> Result<Self> {
        let this = Self::new();
        this.doc.import(snapshot)?;
        Ok(this)
    }

    pub fn snapshot(&self) -> Result<Vec<u8>> {
        Ok(self.doc.export(ExportMode::Snapshot)?)
    }

    pub fn version(&self) -> VersionVector {
        self.doc.oplog_vv()
    }

    /// `None` if there is nothing new.
    pub fn news_for(&self, version: &VersionVector) -> Result<Option<Vec<u8>>> {
        if self.version() == *version {
            return Ok(None);
        }
        let mode = ExportMode::updates(version);
        Ok(Some(self.doc.export(mode)?))
    }

    pub fn import(&mut self, update: &[u8]) -> Result<()> {
        self.doc.import(update)?;
        Ok(())
    }

    pub fn entries(&self) -> BTreeMap<FileId, Entry> {
        let LoroValue::Map(files) = self.doc.get_map(FILES).get_deep_value() else {
            return BTreeMap::new();
        };
        let mut entries = BTreeMap::new();
        for (key, value) in files.iter() {
            let (Ok(id), LoroValue::Map(fields)) = (FileId::from_str_radix(key, 16), value) else {
                continue;
            };
            let text = |name: &str| match fields.get(name) {
                Some(LoroValue::String(it)) => it.to_string(),
                _ => String::new(),
            };
            let hash = text("hash");
            let blob = (!hash.is_empty()).then(|| Blob {
                hash,
                name: text("name"),
            });
            let born = match fields.get("born") {
                Some(LoroValue::I64(it)) => *it,
                _ => 0,
            };
            entries.insert(
                id,
                Entry {
                    path: text("path"),
                    blob,
                    gone: matches!(fields.get("gone"), Some(LoroValue::Bool(true))),
                    born,
                },
            );
        }
        entries
    }

    fn fields(&self, id: FileId) -> Result<LoroMap> {
        let files = self.doc.get_map(FILES);
        let key = format!("{id:x}");
        if let Some(ValueOrContainer::Container(Container::Map(map))) = files.get(&key) {
            return Ok(map);
        }
        Ok(files.insert_container(&key, LoroMap::new())?)
    }

    pub fn add(&mut self, id: FileId, path: &str, blob: Option<&Blob>) -> Result<()> {
        let born = self.entries().values().map(|it| it.born).max().unwrap_or(0) + 1;
        let fields = self.fields(id)?;
        fields.insert("path", path)?;
        fields.insert("born", born)?;
        if let Some(blob) = blob {
            fields.insert("hash", blob.hash.as_str())?;
            fields.insert("name", blob.name.as_str())?;
        }
        self.doc.commit();
        Ok(())
    }

    pub fn set_path(&mut self, id: FileId, path: &str) -> Result<()> {
        self.fields(id)?.insert("path", path)?;
        self.doc.commit();
        Ok(())
    }

    pub fn set_blob(&mut self, id: FileId, blob: &Blob) -> Result<()> {
        let fields = self.fields(id)?;
        fields.insert("hash", blob.hash.as_str())?;
        fields.insert("name", blob.name.as_str())?;
        self.doc.commit();
        Ok(())
    }

    pub fn remove(&mut self, id: FileId) -> Result<()> {
        self.fields(id)?.insert("gone", true)?;
        self.doc.commit();
        Ok(())
    }

    pub fn add_rename(&mut self, rename: &FolderRename) -> Result<()> {
        let bytes = postcard::to_stdvec(rename)?;
        self.doc.get_list(RENAMES).push(bytes)?;
        self.doc.commit();
        Ok(())
    }

    /// The last folders that were renamed.
    pub fn renames(&self) -> Renames {
        let LoroValue::List(all) = self.doc.get_list(RENAMES).get_deep_value() else {
            return Renames::default();
        };
        Renames::from_all(all.iter().filter_map(|it| match it {
            LoroValue::Binary(bytes) => postcard::from_bytes(bytes).ok(),
            _ => None,
        }))
    }

    /// Where each file goes. Everyone with the same entries gets the same
    /// answer: when two files want one name, the older keeps it.
    pub fn layout(&self) -> BTreeMap<FileId, String> {
        let entries = self.entries();
        let mut live: Vec<_> = entries
            .into_iter()
            .filter(|(_, it)| !it.gone && is_safe_path(&it.path))
            .collect();
        live.sort_by_key(|(id, it)| (it.born, *id));
        let mut files = BTreeSet::new();
        let mut folders = BTreeSet::new();
        let mut layout = BTreeMap::new();
        for (id, entry) in live {
            let is_free = |path: &str| {
                let lower = path.to_lowercase();
                let mut above = lower.match_indices('/').map(|(at, _)| &lower[..at]);
                !files.contains(&lower)
                    && !folders.contains(&lower)
                    && !above.any(|it| files.contains(it))
            };
            let path = (1..)
                .map(|number| numbered(&entry.path, number))
                .find(|it| is_free(it))
                .expect("some number is free");
            let lower = path.to_lowercase();
            for (at, _) in lower.match_indices('/') {
                folders.insert(lower[..at].to_string());
            }
            files.insert(lower);
            layout.insert(id, path);
        }
        layout
    }
}

/// `a/plot.png` with 2 is `a/plot 2.png`.
fn numbered(path: &str, number: u64) -> String {
    if number == 1 {
        return path.to_string();
    }
    let (folder, name) = match path.rfind('/') {
        Some(at) => path.split_at(at + 1),
        None => ("", path),
    };
    match name.rfind('.').filter(|at| *at > 0) {
        Some(at) => format!("{folder}{} {number}{}", &name[..at], &name[at..]),
        None => format!("{folder}{name} {number}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everyone_agrees_on_names() {
        let mut ours = Tree::new();
        ours.add(1, "main.tex", None).unwrap();
        let mut theirs = Tree::from_snapshot(&ours.snapshot().unwrap()).unwrap();
        let (our_start, their_start) = (ours.version(), theirs.version());
        // Both want the same names, at the same time.
        ours.add(9, "Plot.png", None).unwrap();
        ours.add(8, "a", None).unwrap();
        theirs.add(2, "plot.png", None).unwrap();
        theirs.add(3, "a/b.tex", None).unwrap();
        theirs.set_path(1, "Main.tex").unwrap();
        ours.remove(1).unwrap();
        let ours_news = ours.news_for(&our_start).unwrap().unwrap();
        let theirs_news = theirs.news_for(&their_start).unwrap().unwrap();
        ours.import(&theirs_news).unwrap();
        theirs.import(&ours_news).unwrap();
        assert_eq!(ours.layout(), theirs.layout());
        let layout: Vec<_> = ours.layout().into_values().collect();
        assert_eq!(layout.len(), 4);
        assert!(layout.contains(&"a/b.tex".to_string()) || layout.contains(&"a 2".to_string()));
        assert!(layout.iter().any(|it| it.ends_with(" 2.png")));
        assert_eq!(numbered("a/b.c/d", 3), "a/b.c/d 3");
        assert_eq!(numbered(".x", 2), ".x 2");
    }
}

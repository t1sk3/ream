//! The short codes of the user's own in the settings.

use std::collections::BTreeMap;

use gpui_kit::App;
use ream_language::short_codes::{ShortCode, Where, with_built_in};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use super::Settings;

/// What a short code of the user's own stands for. A text that is empty is not
/// for that language.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OwnCode {
    pub name: String,
    pub place: Where,
    pub typst: String,
    pub latex: String,
}

impl OwnCode {
    pub fn with_code(&self, code: &str) -> ShortCode {
        ShortCode::own(code, &self.name, self.place, &self.typst, &self.latex)
    }
}

/// Without the entries that this Ream does not understand. They stay in the
/// file, as only what was changed is written there.
pub(super) fn readable<'de, D: Deserializer<'de>>(
    from: D,
) -> Result<BTreeMap<String, OwnCode>, D::Error> {
    let Value::Object(entries) = Value::deserialize(from)? else {
        return Ok(BTreeMap::new());
    };
    let codes = entries.into_iter();
    let codes = codes.filter_map(|(code, it)| Some((code, serde_json::from_value(it).ok()?)));
    Ok(codes.collect())
}

impl Settings {
    /// All short codes, in the order in which they count.
    pub fn all_short_codes(cx: &App) -> Vec<ShortCode> {
        let own = cx.try_global::<Self>().map(|it| &it.short_codes);
        let own = own.into_iter().flatten();
        with_built_in(own.map(|(code, it)| it.with_code(code)))
    }
}

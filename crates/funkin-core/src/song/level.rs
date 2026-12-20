//! Story mode levels (`data/levels/<id>.json`), port of `LevelData`.
//! Only the fields needed for progression are typed; visual props are kept raw.

use serde::{Deserialize, Serialize};

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LevelData {
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub title_asset: String,
    #[serde(default)]
    pub songs: Vec<String>,
    #[serde(default = "yes")]
    pub visible: bool,
    #[serde(default)]
    pub background: String,
    /// Visual props (characters on the story menu); interpreted by the frontend.
    #[serde(default)]
    pub props: serde_json::Value,
    /// Psych Engine weeks: no props means no characters (V-Slice keeps the
    /// last level's showing).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub clear_props: bool,
    /// RM Engine: the difficulties the level offers in story mode, in order.
    /// Without it, story mode offers easy, normal and hard as V-Slice does;
    /// with it, any the songs have (an Erect week on "nightmare").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub difficulties: Option<Vec<String>>,
    #[serde(skip)]
    pub id: String,
}

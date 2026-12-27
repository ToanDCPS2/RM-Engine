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
    /// RM Engine: the level that has to be finished before this one opens.
    /// Until then it can't be picked and its songs aren't in freeplay.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unlock_after: Option<String>,
    /// RM Engine: not on the story menu at all until it opens.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden_until_unlocked: bool,
    /// RM Engine: `false` keeps its songs out of freeplay.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub freeplay: bool,
    /// RM Engine: song id → the character whose freeplay icon it shows,
    /// instead of its opponent's.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub icons: std::collections::BTreeMap<String, String>,
    #[serde(skip)]
    pub id: String,
}

fn is_true(b: &bool) -> bool {
    *b
}

impl LevelData {
    /// Still waiting for its `unlock_after` level? `scores` are the saved week
    /// bests, `level:difficulty`.
    pub fn locked(&self, scores: &std::collections::HashMap<String, i64>) -> bool {
        let Some(before) = self.unlock_after.as_deref().filter(|b| !b.is_empty()) else { return false };
        !scores.keys().any(|k| k.rsplit_once(':').is_some_and(|(level, _)| level == before))
    }
}

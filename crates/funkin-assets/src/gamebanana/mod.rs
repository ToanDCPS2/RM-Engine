//! The launcher's mod browser: GameBanana's public `apiv11` JSON API for
//! Friday Night Funkin' (game 8694), and installing a mod from it.
//!
//! - [`list`], [`profile`] and [`file_list`] read the site's public API (no
//!   key, no login, nothing about the player is sent).
//! - [`fetch`] downloads a file (resumable, checked against its MD5).
//! - [`archive`] extracts zip and 7z archives safely: nothing outside the
//!   destination, no links, no executables, size and count limits.
//! - [`classify`] tells a V-Slice mod from a Psych mod from an engine build
//!   or a "download it from Google Drive" note, from a list of paths (the
//!   site's own list before downloading, the real files after).
//! - [`html`] turns a mod's HTML description into plain text.
//!
//! See `docs/gamebanana-browser.md` for the design.

pub mod archive;
pub mod classify;
pub mod fetch;
pub mod html;
pub mod offsite;

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use serde_json::Value;

/// GameBanana's id for Friday Night Funkin'.
pub const GAME_ID: u32 = 8694;
/// "Psych Mod Folders".
pub const PSYCH_CATEGORY: u32 = 28367;
/// "Base Game Mod Folders" (V-Slice only, says the category).
pub const VSLICE_CATEGORY: u32 = 29202;
/// "Codename Mod Folders".
pub const CODENAME_CATEGORY: u32 = 34764;
const API: &str = "https://gamebanana.com/apiv11/";
/// The site's page for a mod.
pub fn mod_page(id: u64) -> String {
    format!("https://gamebanana.com/mods/{id}")
}

/// The mod id in a GameBanana link someone pasted (`gamebanana.com/mods/123`,
/// with or without `https://` and `www.`, a `/mods/download/123` page, or the
/// bare number), or why it isn't one, in words for the player.
pub fn parse_mod_link(text: &str) -> Result<u64, String> {
    let t = text.trim().trim_matches(['<', '>', '"', '\'']);
    if t.is_empty() {
        return Err("Paste a GameBanana mod link first.".into());
    }
    if t.chars().all(|c| c.is_ascii_digit()) {
        return t.parse().ok().filter(|&id| id > 0).ok_or_else(|| "That isn't a mod number.".into());
    }
    let lower = t.to_ascii_lowercase();
    let rest = lower.strip_prefix("https://").or_else(|| lower.strip_prefix("http://")).unwrap_or(&lower);
    let rest = rest.strip_prefix("www.").unwrap_or(rest);
    let Some(path) = rest.strip_prefix("gamebanana.com/").or_else(|| (rest == "gamebanana.com").then_some("")) else {
        return Err("That isn't a GameBanana link (it should start with gamebanana.com/mods/).".into());
    };
    let path = path.split(['?', '#']).next().unwrap_or("");
    let segs: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    let num = |s: &str| s.parse::<u64>().ok().filter(|&id| id > 0);
    match segs.as_slice() {
        ["mods", "download", id, ..] | ["mods", id, ..] => num(id).ok_or_else(|| "That GameBanana link has no mod number in it.".into()),
        ["dl", ..] | ["mmdl", ..] => Err("That's a file's download link. Paste the mod's page link instead (gamebanana.com/mods/…).".into()),
        [] => Err("That's GameBanana's front page. Paste a mod's page link (gamebanana.com/mods/…).".into()),
        [kind, ..] => Err(format!("That link is to a GameBanana {} page, not a mod.", kind.trim_end_matches('s'))),
    }
}

/// The list orders the API accepts: (alias, what the button says).
pub const SORTS: [(&str, &str); 6] = [
    ("Generic_MostLiked", "Most liked"),
    ("Generic_MostDownloaded", "Most downloaded"),
    ("Generic_MostViewed", "Most viewed"),
    ("Generic_Newest", "Newest"),
    ("Generic_LatestUpdated", "Recently updated"),
    ("Generic_Alphabetically", "A-Z"),
];

#[derive(Debug)]
pub enum GbError {
    /// No connection, a timeout, DNS.
    Offline(String),
    /// The site answered with an error or something that isn't JSON (busy,
    /// a challenge page).
    Busy(String),
    Bad(String),
    /// Another file host (MediaFire, Google Drive) said no, in words.
    Host(String),
}

impl std::fmt::Display for GbError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GbError::Host(e) => write!(f, "{e}"),
            GbError::Offline(e) => write!(f, "Can't reach GameBanana ({e})"),
            GbError::Busy(e) => write!(f, "GameBanana is busy, try again in a minute ({e})"),
            GbError::Bad(e) => write!(f, "GameBanana sent something unexpected ({e})"),
        }
    }
}

impl std::error::Error for GbError {}

pub(crate) fn agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    #[allow(deprecated)]
    AGENT.get_or_init(|| {
        let tls = ureq::tls::TlsConfig::builder()
            .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .build();
        ureq::Agent::config_builder()
            .tls_config(tls)
            .user_agent(concat!("RM-Engine/", env!("CARGO_PKG_VERSION")))
            .timeout_connect(Some(Duration::from_secs(10)))
            .timeout_recv_response(Some(Duration::from_secs(60)))
            .timeout_recv_body(Some(Duration::from_secs(60 * 60)))
            // Room for a download's connections to be reused.
            .max_idle_connections_per_host(fetch::CONNECTIONS + 2)
            .build()
            .into()
    })
}

pub(crate) fn net_error(e: ureq::Error) -> GbError {
    match e {
        ureq::Error::StatusCode(c) if c == 429 || c >= 500 => GbError::Busy(format!("HTTP {c}")),
        ureq::Error::StatusCode(c) => GbError::Bad(format!("HTTP {c}")),
        e => GbError::Offline(e.to_string()),
    }
}

/// Percent-encode a query value.
pub fn encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn get_text(url: &str, limit: u64) -> Result<String, GbError> {
    let mut resp = agent().get(url).header("Accept", "application/json, text/plain").call().map_err(net_error)?;
    resp.body_mut().with_config().limit(limit).read_to_string().map_err(|e| GbError::Offline(e.to_string()))
}

fn get_json(path: &str) -> Result<Value, GbError> {
    let text = get_text(&format!("{API}{path}"), 32 << 20)?;
    serde_json::from_str(&text).map_err(|_| {
        if text.trim_start().starts_with('<') {
            GbError::Busy("an HTML page came back".into())
        } else {
            GbError::Bad("not JSON".into())
        }
    })
}

/// Download small binary data (a thumbnail).
pub fn get_bytes(url: &str, limit: u64) -> Result<Vec<u8>, GbError> {
    let mut resp = agent().get(url).call().map_err(net_error)?;
    resp.body_mut().with_config().limit(limit).read_to_vec().map_err(|e| GbError::Offline(e.to_string()))
}

// --- Reading the API's loosely typed JSON. ---

fn s(v: &Value, k: &str) -> String {
    match v.get(k) {
        Some(Value::String(t)) => t.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn n(v: &Value, k: &str) -> u64 {
    match v.get(k) {
        Some(Value::Number(x)) => x.as_u64().or_else(|| x.as_f64().map(|f| f.max(0.0) as u64)).unwrap_or(0),
        Some(Value::String(t)) => t.trim().parse().unwrap_or(0),
        _ => 0,
    }
}

fn b(v: &Value, k: &str) -> bool {
    match v.get(k) {
        Some(Value::Bool(x)) => *x,
        Some(Value::Number(x)) => x.as_i64().unwrap_or(0) != 0,
        Some(Value::String(t)) => t == "1" || t == "true",
        _ => false,
    }
}

fn arr<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v.get(k).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
}

/// One preview image, at the sizes GameBanana made of it.
#[derive(Debug, Clone, Default)]
pub struct Image {
    /// ~100 px wide.
    pub small: Option<String>,
    /// ~220 px wide: list thumbnails.
    pub thumb: Option<String>,
    /// ~530 px wide: the gallery.
    pub large: Option<String>,
    pub full: Option<String>,
    pub caption: String,
}

impl Image {
    fn read(v: &Value) -> Option<Image> {
        if s(v, "_sType") != "screenshot" && !s(v, "_sType").is_empty() {
            return None;
        }
        let base = s(v, "_sBaseUrl");
        if base.is_empty() {
            return None;
        }
        let at = |k: &str| Some(s(v, k)).filter(|f| !f.is_empty()).map(|f| format!("{base}/{f}"));
        Some(Image { small: at("_sFile100"), thumb: at("_sFile220"), large: at("_sFile530"), full: at("_sFile"), caption: s(v, "_sCaption") })
    }

    /// The best URL for something about `width` px wide.
    pub fn url_for(&self, width: f32) -> Option<&str> {
        let order: [&Option<String>; 4] = if width <= 120.0 {
            [&self.small, &self.thumb, &self.large, &self.full]
        } else if width <= 260.0 {
            [&self.thumb, &self.large, &self.small, &self.full]
        } else {
            [&self.large, &self.full, &self.thumb, &self.small]
        };
        order.into_iter().flatten().next().map(String::as_str)
    }
}

fn images(v: &Value) -> Vec<Image> {
    v.get("_aPreviewMedia").map(|m| arr(m, "_aImages").iter().filter_map(Image::read).collect()).unwrap_or_default()
}

/// A mod as a list shows it.
#[derive(Debug, Clone, Default)]
pub struct ModSummary {
    pub id: u64,
    pub name: String,
    pub submitter: String,
    pub category: String,
    pub version: String,
    pub likes: u64,
    pub views: u64,
    pub added: u64,
    pub modified: u64,
    pub image: Option<Image>,
    /// Shown behind a content warning on the site.
    pub hidden: bool,
    pub has_files: bool,
}

impl ModSummary {
    fn read(v: &Value) -> ModSummary {
        ModSummary {
            id: n(v, "_idRow"),
            name: s(v, "_sName"),
            submitter: v.get("_aSubmitter").map(|x| s(x, "_sName")).unwrap_or_default(),
            category: v.get("_aSubCategory").or_else(|| v.get("_aCategory")).map(|x| s(x, "_sName")).unwrap_or_default(),
            version: s(v, "_sVersion"),
            likes: n(v, "_nLikeCount"),
            views: n(v, "_nViewCount"),
            added: n(v, "_tsDateAdded"),
            modified: n(v, "_tsDateModified"),
            image: images(v).into_iter().next(),
            hidden: s(v, "_sInitialVisibility") == "hide",
            has_files: b(v, "_bHasFiles"),
        }
    }
}

/// One page of a category.
#[derive(Debug, Clone, Default)]
pub struct Page {
    pub mods: Vec<ModSummary>,
    pub total: u64,
    /// No pages after this one.
    pub complete: bool,
}

/// A sub-category, for the type filter.
#[derive(Debug, Clone)]
pub struct Category {
    pub id: u32,
    pub name: String,
    pub count: u64,
}

/// Page `page` (from 1) of a category (sub-categories included), sorted by
/// `sort` (a [`SORTS`] alias), with names containing `query` if it isn't empty.
pub fn list(category: u32, sort: &str, query: &str, page: u32, per_page: u32) -> Result<Page, GbError> {
    let mut path = format!("Mod/Index?_nPerpage={}&_nPage={}&_aFilters%5BGeneric_Category%5D={category}&_sSort={}", per_page.clamp(1, 50), page.max(1), encode(sort));
    let q = query.trim();
    if !q.is_empty() {
        path.push_str(&format!("&_aFilters%5BGeneric_Name%5D={}", encode(&format!("contains,{q}"))));
    }
    let v = get_json(&path)?;
    let meta = v.get("_aMetadata").cloned().unwrap_or(Value::Null);
    let mods: Vec<ModSummary> = arr(&v, "_aRecords").iter().map(ModSummary::read).filter(|m| m.id != 0).collect();
    Ok(Page { complete: b(&meta, "_bIsComplete") || mods.is_empty(), total: n(&meta, "_nRecordCount"), mods })
}

/// A category's sub-categories.
pub fn subcategories(category: u32) -> Result<Vec<Category>, GbError> {
    let v = get_json(&format!("Mod/Categories?_idCategoryRow={category}&_sSort=a_to_z&_bShowEmpty=true"))?;
    Ok(v.as_array()
        .map(|a| a.iter().map(|c| Category { id: n(c, "_idRow") as u32, name: s(c, "_sName"), count: n(c, "_nItemCount") }).filter(|c| c.id != 0).collect())
        .unwrap_or_default())
}

/// A downloadable file of a mod.
#[derive(Debug, Clone, Default)]
pub struct GbFile {
    pub id: u64,
    pub name: String,
    pub size: u64,
    pub md5: String,
    pub url: String,
    pub added: u64,
    pub downloads: u64,
    pub description: String,
    pub version: String,
    /// GameBanana's virus scan: `clean`, `unknown`, ...
    pub av: String,
    pub analysis: String,
    pub analysis_text: String,
    /// GameBanana could read the archive (so [`file_list`] works).
    pub has_contents: bool,
    /// An old version.
    pub archived: bool,
    /// It's on MediaFire or Google Drive, not GameBanana (which hasn't
    /// scanned it).
    pub offsite: Option<offsite::Link>,
    /// Why an off-site file can't be downloaded; empty when it can.
    pub problem: String,
    /// A shared folder with a mod in it as loose files: the folder it's
    /// kept in ("" when the mod's own folders are right there).
    pub loose: Option<String>,
}

impl GbFile {
    /// Is it something off GameBanana that can be installed, as far as is known?
    pub fn offsite_installable(&self) -> bool {
        self.problem.is_empty() && self.offsite.as_ref().is_some_and(|l| self.loose.is_some() || (!l.folder && offsite::is_archive(&self.name)))
    }

    fn read(v: &Value) -> GbFile {
        GbFile {
            id: n(v, "_idRow"),
            name: s(v, "_sFile"),
            size: n(v, "_nFilesize"),
            md5: s(v, "_sMd5Checksum").to_ascii_lowercase(),
            url: s(v, "_sDownloadUrl"),
            added: n(v, "_tsDateAdded"),
            downloads: n(v, "_nDownloadCount"),
            description: s(v, "_sDescription"),
            version: s(v, "_sVersion"),
            av: s(v, "_sAvResult"),
            analysis: s(v, "_sAnalysisResult"),
            analysis_text: s(v, "_sAnalysisResultVerbose"),
            has_contents: b(v, "_bHasContents"),
            archived: b(v, "_bIsArchived"),
            offsite: None,
            loose: None,
            problem: String::new(),
        }
    }

    /// GameBanana's scan flagged it (`unknown` only means it couldn't look).
    pub fn flagged(&self) -> bool {
        !self.av.is_empty() && self.av != "clean" && self.av != "unknown"
    }

    /// Meant for phones.
    pub fn mobile(&self) -> bool {
        let t = format!("{} {}", self.name, self.description).to_lowercase();
        ["mobile", "android", ".apk", "apk "].iter().any(|k| t.contains(k))
    }
}

/// Everything a mod's page has that the pop-up shows.
#[derive(Debug, Clone, Default)]
pub struct ModProfile {
    pub id: u64,
    pub name: String,
    /// The one-line summary.
    pub summary: String,
    /// The description, as HTML.
    pub text: String,
    pub version: String,
    pub license: String,
    pub submitter: String,
    pub category: String,
    pub likes: u64,
    pub views: u64,
    pub downloads: u64,
    pub added: u64,
    pub updated: u64,
    pub tags: Vec<(String, String)>,
    pub images: Vec<Image>,
    /// (group, [(name, role)])
    pub credits: Vec<(String, Vec<(String, String)>)>,
    pub files: Vec<GbFile>,
    /// Off-site mirrors: (url, description). The MediaFire and Google Drive
    /// ones are also in `files`, as is any such link in the description.
    pub mirrors: Vec<(String, String)>,
    /// (name, url)
    pub requirements: Vec<(String, String)>,
    /// Videos (YouTube links).
    pub media: Vec<String>,
    pub hidden: bool,
    /// The game it's for (`GAME_ID` for Friday Night Funkin'; 0 = not said).
    pub game_id: u64,
    pub game_name: String,
}

impl ModProfile {
    /// The site's page for it.
    pub fn page(&self) -> String {
        mod_page(self.id)
    }

    /// The file Install picks first: the newest current, non-mobile file (a much
    /// smaller one is a patch or an extra, not the mod).
    pub fn default_file(&self) -> Option<usize> {
        let ok = |f: &GbFile| !f.archived && !f.flagged();
        let newest = |ok: &dyn Fn(&GbFile) -> bool| {
            let biggest = self.files.iter().filter(|f| ok(f)).map(|f| f.size).max()?;
            let mods = self.files.iter().enumerate().filter(|(_, f)| ok(f) && f.size >= biggest / 2);
            // (The first of those as new as each other.)
            mods.max_by_key(|(i, f)| (f.added, std::cmp::Reverse(*i))).map(|(i, _)| i)
        };
        newest(&|f| ok(f) && !f.mobile()).or_else(|| newest(&ok)).or(if self.files.is_empty() { None } else { Some(0) })
    }
}

/// A mod's page.
pub fn profile(id: u64) -> Result<ModProfile, GbError> {
    // (`_csvProperties` can't ask for tags, archived files or visibility.)
    let v = get_json(&format!("Mod/{id}/ProfilePage"))?;
    if v.get("_sErrorCode").is_some() {
        return Err(GbError::Bad(s(&v, "_sErrorMessage")));
    }
    let mut files: Vec<GbFile> = arr(&v, "_aFiles").iter().map(GbFile::read).collect();
    for f in arr(&v, "_aArchivedFiles").iter().map(GbFile::read) {
        if !files.iter().any(|g| g.id == f.id) {
            files.push(GbFile { archived: true, ..f });
        }
    }
    let credits = arr(&v, "_aCredits")
        .iter()
        .map(|g| (s(g, "_sGroupName"), arr(g, "_aAuthors").iter().map(|a| (s(a, "_sName"), s(a, "_sRole"))).filter(|(n, _)| !n.is_empty()).collect()))
        .collect();
    let mirrors: Vec<(String, String)> = arr(&v, "_aAlternateFileSources").iter().map(|m| (s(m, "url"), s(m, "description"))).filter(|(u, _)| !u.is_empty()).collect();
    let in_text = classify::find_links(&s(&v, "_sText").replace("&amp;", "&"));
    files.extend(offsite::rows(mirrors.iter().cloned().chain(in_text.into_iter().map(|u| (u, String::new())))));
    let requirements = arr(&v, "_aRequirements")
        .iter()
        .filter_map(|r| r.as_array().map(|a| (a.first().and_then(Value::as_str).unwrap_or("").to_owned(), a.get(1).and_then(Value::as_str).unwrap_or("").to_owned())))
        .collect();
    Ok(ModProfile {
        id: n(&v, "_idRow").max(id),
        name: s(&v, "_sName"),
        summary: s(&v, "_sDescription"),
        text: s(&v, "_sText"),
        version: s(&v, "_sVersion"),
        license: s(&v, "_sLicense"),
        submitter: v.get("_aSubmitter").map(|x| s(x, "_sName")).unwrap_or_default(),
        category: v.get("_aCategory").map(|x| s(x, "_sName")).unwrap_or_default(),
        likes: n(&v, "_nLikeCount"),
        views: n(&v, "_nViewCount"),
        downloads: n(&v, "_nDownloadCount"),
        added: n(&v, "_tsDateAdded"),
        updated: n(&v, "_tsDateUpdated"),
        tags: arr(&v, "_aTags").iter().map(|t| (s(t, "_sTitle"), s(t, "_sValue"))).collect(),
        game_id: v.get("_aGame").map(|g| n(g, "_idRow")).unwrap_or(0),
        game_name: v.get("_aGame").map(|g| s(g, "_sName")).unwrap_or_default(),
        images: images(&v),
        credits,
        files,
        mirrors,
        requirements,
        media: arr(&v, "_aEmbeddedMedia").iter().filter_map(Value::as_str).map(str::to_owned).collect(),
        hidden: s(&v, "_sInitialVisibility") == "hide",
    })
}

/// The paths inside a file's archive, as GameBanana read them (before
/// downloading). Only for files with `has_contents`.
pub fn file_list(file_id: u64) -> Result<Vec<String>, GbError> {
    let text = get_text(&format!("{API}File/{file_id}/RawFileList"), 16 << 20)?;
    if text.trim_start().starts_with('{') || text.trim_start().starts_with('<') {
        return Err(GbError::Bad("no file list".into()));
    }
    Ok(text.lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_owned).collect())
}

/// A Unix time as `YYYY-MM-DD`.
pub fn date(ts: u64) -> String {
    if ts == 0 {
        return "?".into();
    }
    // Days to civil date (Howard Hinnant's algorithm).
    let z = (ts / 86400) as i64 + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}")
}

/// 1234567 → "1.2M".
pub fn short_count(n: u64) -> String {
    match n {
        0..=999 => n.to_string(),
        1000..=999_999 => format!("{:.1}k", n as f64 / 1e3).replace(".0k", "k"),
        _ => format!("{:.1}M", n as f64 / 1e6).replace(".0M", "M"),
    }
}

/// 274051105 → "261.4 MB".
pub fn size_text(bytes: u64) -> String {
    let b = bytes as f64;
    if b >= 1024.0 * 1024.0 * 1024.0 {
        format!("{:.2} GB", b / (1024.0 * 1024.0 * 1024.0))
    } else if b >= 1024.0 * 1024.0 {
        format!("{:.1} MB", b / (1024.0 * 1024.0))
    } else if b >= 1024.0 {
        format!("{:.0} KB", b / 1024.0)
    } else {
        format!("{bytes} bytes")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates() {
        assert_eq!(date(1738810121), "2025-02-06");
        assert_eq!(date(86400 * 365), "1971-01-01");
    }

    #[test]
    fn counts() {
        assert_eq!(short_count(999), "999");
        assert_eq!(short_count(1110), "1.1k");
        assert_eq!(short_count(1968746), "2M");
        assert_eq!(size_text(274051105), "261.4 MB");
    }

    #[test]
    fn encodes() {
        assert_eq!(encode("contains,hazy river"), "contains%2Chazy%20river");
    }

    #[test]
    fn reads_a_record() {
        let v: Value = serde_json::from_str(
            r#"{"_idRow":566597,"_sName":"QT: Rewired","_nLikeCount":1110,"_sInitialVisibility":"show","_aSubmitter":{"_sName":"FatzFries"},
            "_aSubCategory":{"_sName":"Originals / Full Mods (Base)"},"_aPreviewMedia":{"_aImages":[{"_sType":"screenshot","_sBaseUrl":"https://images.gamebanana.com/img/ss/mods","_sFile":"a.jpg","_sFile220":"220-90_a.jpg"}]}}"#,
        )
        .unwrap();
        let m = ModSummary::read(&v);
        assert_eq!(m.id, 566597);
        assert_eq!(m.likes, 1110);
        assert_eq!(m.submitter, "FatzFries");
        assert_eq!(m.image.unwrap().url_for(200.0), Some("https://images.gamebanana.com/img/ss/mods/220-90_a.jpg"));
    }

    #[test]
    fn mod_links() {
        assert_eq!(parse_mod_link("https://gamebanana.com/mods/123456"), Ok(123456));
        assert_eq!(parse_mod_link("gamebanana.com/mods/42"), Ok(42));
        assert_eq!(parse_mod_link("  http://www.GameBanana.com/mods/7?tab=files#x "), Ok(7));
        assert_eq!(parse_mod_link("https://gamebanana.com/mods/download/99#FileInfo_1"), Ok(99));
        assert_eq!(parse_mod_link("https://gamebanana.com/mods/55/"), Ok(55));
        assert_eq!(parse_mod_link("<https://gamebanana.com/mods/8>"), Ok(8));
        assert_eq!(parse_mod_link("31337"), Ok(31337));
        assert!(parse_mod_link("").is_err());
        assert!(parse_mod_link("0").is_err());
        assert!(parse_mod_link("https://example.com/mods/1").is_err());
        assert!(parse_mod_link("https://gamebanana.com/dl/123").is_err());
        assert!(parse_mod_link("https://gamebanana.com/wips/123").unwrap_err().contains("wip page"));
        assert!(parse_mod_link("https://gamebanana.com/mods/cats").is_err());
        assert!(parse_mod_link("https://gamebanana.com").is_err());
    }

    #[test]
    fn install_picks_the_newest_file() {
        let f = |name: &str, added, size| GbFile { name: name.into(), added, size, ..GbFile::default() };
        let pick = |files: Vec<GbFile>| ModProfile { files, ..ModProfile::default() }.default_file();
        assert_eq!(pick(vec![f("v6.0.rar", 10, 600), f("v6.5.rar", 20, 610)]), Some(1));
        assert_eq!(pick(vec![f("new.zip", 20, 600), f("old.zip", 10, 610)]), Some(0));
        // A small later file is a patch; an old version isn't picked.
        assert_eq!(pick(vec![f("mod.zip", 10, 600), f("patch.zip", 20, 5)]), Some(0));
        assert_eq!(pick(vec![GbFile { archived: true, ..f("mod.zip", 30, 600) }, f("mod2.zip", 20, 600)]), Some(1));
        assert_eq!(pick(vec![f("a.zip", 0, 0), f("b.zip", 0, 0)]), Some(0));
        assert_eq!(pick(vec![]), None);
    }
}

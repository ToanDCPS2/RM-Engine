//! Files a mod keeps on MediaFire or Google Drive instead of GameBanana.
//!
//! Only the two hosts' own public pages are used: MediaFire's file API for
//! names and sizes and its download page for the address, and Drive's
//! download address. Nothing is worked around: a file that needs a sign-in,
//! is over Drive's daily limit, or sits behind MediaFire's "are you human"
//! page is reported as such, for the player to open in a browser.
//!
//! GameBanana doesn't moderate or scan these files.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use serde_json::Value;

use super::fetch::FetchError;
use super::{agent, arr, net_error, s, GbError, GbFile};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Host {
    MediaFire,
    GoogleDrive,
}

impl Host {
    pub fn label(self) -> &'static str {
        match self {
            Host::MediaFire => "MediaFire",
            Host::GoogleDrive => "Google Drive",
        }
    }
}

/// A file or folder on one of the hosts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub host: Host,
    pub key: String,
    /// Drive's extra key for some older links.
    pub resource_key: String,
    pub folder: bool,
}

/// Files listed from one folder at most.
const FOLDER_MAX: usize = 40;

fn key_ok(k: &str) -> bool {
    (5..=128).contains(&k.len()) && k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// The files and folders a link points at (a MediaFire link can name
/// several folders); empty for anything else.
pub fn parse(url: &str) -> Vec<Link> {
    let t = url.trim();
    let Some(rest) = t.strip_prefix("https://").or_else(|| t.strip_prefix("http://")) else { return Vec::new() };
    let rest = rest.split('#').next().unwrap_or("");
    let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
    let mut parts = path.split('/');
    let host = parts.next().unwrap_or("").to_ascii_lowercase();
    let parts: Vec<&str> = parts.filter(|p| !p.is_empty()).collect();
    let param = |k: &str| query.split('&').find_map(|p| p.split_once('=').filter(|(n, _)| *n == k).map(|(_, v)| v.to_owned()));
    let after = |k: &str| parts.iter().position(|p| *p == k).and_then(|i| parts.get(i + 1)).map(|p| (*p).to_owned());
    let resource_key = param("resourcekey").filter(|k| key_ok(k)).unwrap_or_default();
    let link = |host, key: &str, folder| key_ok(key).then(|| Link { host, key: key.to_owned(), resource_key: resource_key.clone(), folder });
    match host.as_str() {
        "mediafire.com" | "www.mediafire.com" | "m.mediafire.com" | "app.mediafire.com" => {
            if let Some(keys) = after("folder") {
                return keys.split(',').filter_map(|k| link(Host::MediaFire, k, true)).collect();
            }
            let key = after("file").or_else(|| after("file_premium")).or_else(|| after("download")).or_else(|| after("view"));
            // The oldest form: mediafire.com/?key
            let key = key.or_else(|| (parts.is_empty() && !query.contains('=')).then(|| query.to_owned()));
            key.and_then(|k| link(Host::MediaFire, &k, false)).into_iter().collect()
        }
        "drive.google.com" | "docs.google.com" | "drive.usercontent.google.com" => {
            if let Some(k) = after("folders") {
                return link(Host::GoogleDrive, &k, true).into_iter().collect();
            }
            // (docs.google.com/document/d/... is a document, not a file.)
            let key = if parts.first() == Some(&"file") { after("d") } else { None };
            let by_id = matches!(parts.last(), Some(&"open" | &"uc" | &"download"));
            key.or_else(|| param("id").filter(|_| by_id)).and_then(|k| link(Host::GoogleDrive, &k, false)).into_iter().collect()
        }
        _ => Vec::new(),
    }
}

impl Link {
    /// The page a person would open.
    pub fn page(&self) -> String {
        let extra = if self.resource_key.is_empty() { String::new() } else { format!("?resourcekey={}", self.resource_key) };
        match (self.host, self.folder) {
            (Host::MediaFire, false) => format!("https://www.mediafire.com/file/{}/file", self.key),
            (Host::MediaFire, true) => format!("https://www.mediafire.com/folder/{}", self.key),
            (Host::GoogleDrive, false) => format!("https://drive.google.com/file/d/{}/view{extra}", self.key),
            (Host::GoogleDrive, true) => format!("https://drive.google.com/drive/folders/{}{extra}", self.key),
        }
    }

    /// A number for it that never meets a GameBanana file's (those are small).
    fn id(&self) -> u64 {
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        for b in self.host.label().bytes().chain(self.key.bytes()) {
            h = (h ^ b as u64).wrapping_mul(0x100_0000_01b3);
        }
        // (Kept under 2^53, so it survives any JSON reader.)
        (h >> 12) | (1 << 51)
    }

    /// Its row in the files list, before anything is known about it.
    pub fn row(&self, description: &str) -> GbFile {
        let what = if self.folder { "folder" } else { "file" };
        GbFile { id: self.id(), name: format!("{} {what}", self.host.label()), description: description.trim().to_owned(), url: self.page(), offsite: Some(self.clone()), ..GbFile::default() }
    }
}

fn drive_url(l: &Link) -> String {
    let extra = if l.resource_key.is_empty() { String::new() } else { format!("&resourcekey={}", l.resource_key) };
    format!("https://drive.usercontent.google.com/download?id={}&export=download&confirm=t{extra}", l.key)
}

fn page_text(url: &str, limit: u64) -> Result<String, GbError> {
    let mut resp = agent().get(url).call().map_err(net_error)?;
    resp.body_mut().with_config().limit(limit).read_to_string().map_err(|e| GbError::Offline(e.to_string()))
}

fn mediafire(path: &str) -> Result<Value, GbError> {
    let text = page_text(&format!("https://www.mediafire.com/api/1.5/{path}&response_format=json"), 8 << 20).map_err(gone)?;
    let v: Value = serde_json::from_str(&text).map_err(|_| GbError::Host("MediaFire didn't answer properly".into()))?;
    Ok(v.get("response").cloned().unwrap_or_default())
}

/// A host's "no such file" in words.
fn gone(e: GbError) -> GbError {
    match e {
        GbError::Bad(m) if ["HTTP 401", "HTTP 403"].contains(&m.as_str()) => GbError::Host("it's private".into()),
        GbError::Bad(m) if ["HTTP 400", "HTTP 404", "HTTP 410"].contains(&m.as_str()) => GbError::Host("the file isn't there any more".into()),
        GbError::Bad(m) => GbError::Host(format!("the site answered with {m}")),
        GbError::Busy(m) => GbError::Host(format!("the site is busy ({m}); try again in a bit")),
        GbError::Offline(m) => GbError::Host(format!("couldn't reach the site ({m})")),
        e => e,
    }
}

fn mediafire_row(info: &Value, row: &GbFile) -> GbFile {
    let link = Link { host: Host::MediaFire, key: s(info, "quickkey"), resource_key: String::new(), folder: false };
    let mut f = GbFile { name: s(info, "filename"), size: super::n(info, "size"), ..link.row(&row.description) };
    if s(info, "password_protected") == "yes" {
        f.problem = "it has a password on MediaFire".into();
    } else if s(info, "privacy") == "private" {
        f.problem = "it's private on MediaFire".into();
    }
    f
}

/// One thing in a shared folder.
#[derive(Debug, Clone)]
struct Entry {
    name: String,
    link: Link,
    row: GbFile,
}

/// Everything directly in a shared folder.
fn list(folder: &Link) -> Result<Vec<Entry>, GbError> {
    let mut out = Vec::new();
    match folder.host {
        Host::GoogleDrive => out = drive_folder(&page_text(&format!("https://drive.google.com/embeddedfolderview?id={}", folder.key), 8 << 20).map_err(gone)?),
        Host::MediaFire => {
            for kind in ["folders", "files"] {
                for chunk in 1..=50 {
                    let v = mediafire(&format!("folder/get_content.php?folder_key={}&content_type={kind}&chunk={chunk}", folder.key))?;
                    let c = &v["folder_content"];
                    out.extend(arr(c, kind).iter().map(|f| {
                        if kind == "files" {
                            let row = mediafire_row(f, &GbFile::default());
                            Entry { name: row.name.clone(), link: row.offsite.clone().expect("a row has its link"), row }
                        } else {
                            let link = Link { host: Host::MediaFire, key: s(f, "folderkey"), resource_key: String::new(), folder: true };
                            Entry { name: s(f, "name"), row: link.row(""), link }
                        }
                    }));
                    if s(c, "more_chunks") != "yes" {
                        break;
                    }
                }
            }
        }
    }
    out.retain(|e| key_ok(&e.link.key) && !e.name.trim().is_empty());
    Ok(out)
}

/// Is a folder with these things in it a mod's (its `songs`, `data`, ...)?
fn looks_like_mod(entries: &[Entry]) -> bool {
    const FOLDERS: &[&str] = &[
        "songs", "data", "characters", "stages", "weeks", "images", "sounds", "music", "scripts", "fonts", "videos", "shaders", "custom_events", "custom_notetypes", "achievements", "_merge", "_append", "shared",
    ];
    let marker = entries.iter().any(|e| !e.link.folder && ["pack.json", "_polymod_meta.json"].contains(&e.name.to_ascii_lowercase().as_str()));
    marker || entries.iter().filter(|e| e.link.folder && FOLDERS.contains(&e.name.to_ascii_lowercase().as_str())).count() >= 2
}

/// Folders of a game build or its source, never a mod's own.
const NOT_MODS: &[&str] = &["assets", "source", "export", "art", "docs", ".git", "manifest", "plugins"];

/// What can be installed from a shared folder: the archives in it (or the
/// folders in it), or a mod kept there as loose files.
fn folder_rows(top: &Link, row: &GbFile) -> Result<Vec<GbFile>, GbError> {
    let mut plain = Vec::new();
    let mut found = Vec::new();
    // (folder, its path) level by level, a few folders deep at most.
    let mut todo = vec![(top.clone(), String::new())];
    let mut asked = 0;
    for _ in 0..4 {
        let mut next = Vec::new();
        for (folder, path) in std::mem::take(&mut todo) {
            if asked == 24 {
                break;
            }
            asked += 1;
            let entries = match list(&folder) {
                Ok(e) => e,
                Err(e) if path.is_empty() => return Err(e),
                Err(_) => continue,
            };
            let desc = |f: GbFile| GbFile { description: row.description.clone(), ..f };
            if looks_like_mod(&entries) {
                let name = path.rsplit('/').next().unwrap_or("").to_owned();
                let shown = if name.is_empty() { format!("{} folder", folder.host.label()) } else { format!("{name} (folder)") };
                found.push(GbFile { name: shown, loose: Some(name), ..folder.row(&row.description) });
                continue;
            }
            let files = entries.iter().filter(|e| !e.link.folder);
            found.extend(files.clone().filter(|e| is_archive(&e.name)).map(|e| desc(e.row.clone())));
            if path.is_empty() {
                plain.extend(files.filter(|e| !is_archive(&e.name)).map(|e| desc(e.row.clone())));
            }
            let into = |e: &&Entry| e.link.folder && !NOT_MODS.contains(&e.name.to_ascii_lowercase().as_str());
            next.extend(entries.iter().filter(into).map(|e| (e.link.clone(), format!("{path}/{}", e.name))));
        }
        // What's nearest the top is what was shared.
        if !found.is_empty() {
            break;
        }
        todo = next;
    }
    found.extend(plain);
    Ok(found)
}

/// Find out what a row from [`Link::row`] is: its name and size, or, for a
/// folder, what can be installed from it. A file that can't be had keeps
/// its row, with the reason in `problem`.
pub fn look_up(row: &GbFile) -> Vec<GbFile> {
    let Some(link) = &row.offsite else { return vec![row.clone()] };
    let found = match (link.host, link.folder) {
        (_, true) => folder_rows(link, row),
        (Host::MediaFire, false) => mediafire(&format!("file/get_info.php?quick_key={}", link.key)).map(|v| vec![mediafire_row(&v["file_info"], row)]),
        (Host::GoogleDrive, false) => drive_head(link).map(|(name, size)| vec![GbFile { name, size, ..row.clone() }]),
    };
    match found {
        Ok(mut files) => {
            files.retain(|f| f.offsite.as_ref().is_some_and(|l| key_ok(&l.key)) && !f.name.is_empty());
            files.truncate(FOLDER_MAX);
            // Drive's folder page doesn't give sizes.
            for f in files.iter_mut().filter(|f| link.folder && f.size == 0 && f.loose.is_none() && is_archive(&f.name)).take(6) {
                match f.offsite.as_ref().map(drive_head) {
                    Some(Ok((_, size))) => f.size = size,
                    Some(Err(e)) => f.problem = e.to_string(),
                    None => {}
                }
            }
            if files.is_empty() {
                return vec![GbFile { problem: if link.folder { "there's no mod in this folder".into() } else { "the file isn't there any more".into() }, ..row.clone() }];
            }
            files
        }
        Err(e) => vec![GbFile { problem: e.to_string(), ..row.clone() }],
    }
}

/// The files and folders in Drive's simple folder page.
fn drive_folder(html: &str) -> Vec<Entry> {
    html.split("class=\"flip-entry\"")
        .skip(1)
        .filter_map(|e| {
            let href = e.split_once("href=\"")?.1.split('"').next()?;
            let link = parse(&super::html::to_text(href)).into_iter().next()?;
            let title = e.split_once("flip-entry-title\">")?.1.split("</div>").next()?;
            let name = super::html::to_text(title).trim().to_owned();
            Some(Entry { row: GbFile { name: name.clone(), ..link.row("") }, name, link })
        })
        .collect()
}

/// Files and folders in one shared folder at most, everything counted.
const WALK_MAX: usize = 20_000;

/// Every file under a shared folder: its path and its row. `found` counts them.
pub fn walk(top: &Link, found: &AtomicU64, abort: &AtomicBool) -> Result<Vec<(String, GbFile)>, FetchError> {
    let mut out: Vec<(String, GbFile)> = Vec::new();
    let mut level = vec![(String::new(), top.clone())];
    let mut folders = 0;
    while !level.is_empty() {
        folders += level.len();
        let lists = super::fetch::spread(&level, abort, |(_, link)| {
            let l = super::fetch::patiently(abort, || list(link))?;
            found.fetch_add(l.iter().filter(|e| !e.link.folder).count() as u64, Ordering::Relaxed);
            Ok(l)
        })?;
        let mut next = Vec::new();
        for ((path, _), entries) in level.iter().zip(lists) {
            for e in entries {
                // (A slash in a name isn't a folder.)
                let at = format!("{path}{}", e.name.replace(['/', '\\'], "_"));
                if e.link.folder {
                    next.push((format!("{at}/"), e.link));
                } else {
                    out.push((at, e.row));
                }
            }
        }
        if out.len() + folders > WALK_MAX || next.iter().any(|(p, _)| p.matches('/').count() > 24) {
            return Err(FetchError::Net(GbError::Host("the folder has too much in it".into())));
        }
        level = next;
    }
    Ok(out)
}

/// Ask Drive for a file's first byte: its name and size.
fn drive_head(link: &Link) -> Result<(String, u64), GbError> {
    let resp = agent().get(drive_url(link)).header("Range", "bytes=0-0").call().map_err(net_error).map_err(gone)?;
    let header = |n: &str| resp.headers().get(n).and_then(|v| v.to_str().ok()).unwrap_or("").to_owned();
    // A page instead of the file: a sign-in, or "too many people have
    // downloaded this file recently".
    if header("content-disposition").is_empty() && header("content-type").starts_with("text/html") {
        return Err(GbError::Host("Google Drive won't give it out: it's private, or over its daily download limit".into()));
    }
    let size = header("content-range").rsplit('/').next().and_then(|t| t.trim().parse().ok()).unwrap_or(0);
    Ok((disposition_name(&header("content-disposition")).unwrap_or_else(|| "Google Drive file".into()), size))
}

/// The file name in a `Content-Disposition` header.
fn disposition_name(v: &str) -> Option<String> {
    if let Some(t) = v.split("filename*=UTF-8''").nth(1) {
        let raw = t.split(';').next().unwrap_or(t).trim();
        let mut out = Vec::new();
        let b = raw.as_bytes();
        let mut i = 0;
        while i < b.len() {
            let hex = (b[i] == b'%').then(|| raw.get(i + 1..i + 3)).flatten().and_then(|h| u8::from_str_radix(h, 16).ok());
            out.push(hex.unwrap_or(b[i]));
            i += if hex.is_some() { 3 } else { 1 };
        }
        return Some(String::from_utf8_lossy(&out).into_owned()).filter(|n| !n.is_empty());
    }
    let t = v.split_once("filename=\"")?.1;
    Some(t.split('"').next()?.to_owned()).filter(|n| !n.is_empty())
}

/// The address to download a file from, asked for just before downloading
/// (MediaFire's last only a while), and its size.
pub fn direct(file: &GbFile) -> Result<(String, u64), GbError> {
    let Some(link) = &file.offsite else { return Ok((file.url.clone(), file.size)) };
    match link.host {
        Host::GoogleDrive => drive_head(link).map(|(_, size)| (drive_url(link), size)),
        Host::MediaFire => {
            let human = || GbError::Host("MediaFire wants to check there's a person here. Open the link in your browser, or try again later".into());
            let html = match page_text(&link.page(), 8 << 20) {
                Ok(t) => t,
                Err(GbError::Bad(m)) if m == "HTTP 403" => return Err(human()),
                Err(e) => return Err(gone(e)),
            };
            if html.contains("<title>Just a moment") {
                return Err(human());
            }
            let url = mediafire_button(&html).ok_or_else(|| GbError::Host("MediaFire's page had no download on it".into()))?;
            Ok((url, file.size))
        }
    }
}

/// [`direct`] without asking Drive about the file first (a folder's files
/// are fetched one after the other, and most are tiny).
pub(super) fn address(file: &GbFile) -> Result<(String, u64), GbError> {
    match &file.offsite {
        Some(l) if l.host == Host::GoogleDrive => Ok((drive_url(l), 0)),
        _ => direct(file),
    }
}

/// The address behind MediaFire's Download button. Only one of MediaFire's
/// own file servers is accepted.
fn mediafire_button(html: &str) -> Option<String> {
    let at = html.find("id=\"downloadButton\"")?;
    let start = html[..at].rfind("<a")?;
    let tag = &html[start..at + html[at..].find('>')?];
    let attr = |k: &str| tag.split_once(&format!("{k}=\"")).and_then(|(_, r)| r.split('"').next()).map(|v| v.replace("&amp;", "&"));
    let ours = |u: &String| {
        let host = u.strip_prefix("https://").and_then(|r| r.split('/').next()).unwrap_or("");
        host.ends_with(".mediafire.com") && !host.contains(['@', ':'])
    };
    attr(" href").filter(ours).or_else(|| attr("data-scrambled-url").and_then(|v| base64(&v)).filter(ours))
}

fn base64(t: &str) -> Option<String> {
    let (mut out, mut acc, mut bits) = (Vec::new(), 0u32, 0);
    for b in t.trim_end_matches('=').bytes() {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        };
        acc = (acc << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    String::from_utf8(out).ok()
}

/// Rows for the MediaFire and Google Drive links among (link, description)
/// pairs, each once.
pub fn rows(links: impl IntoIterator<Item = (String, String)>) -> Vec<GbFile> {
    let mut out: Vec<GbFile> = Vec::new();
    for (url, desc) in links {
        for l in parse(&url) {
            let row = l.row(&desc);
            if !out.iter().any(|f| f.id == row.id) {
                out.push(row);
            }
        }
    }
    out
}

/// Can a file with this name hold a mod? (Drive and MediaFire links are
/// also used for music projects, videos and phone builds.)
pub fn is_archive(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    [".zip", ".rar", ".7z", ".tar", ".gz", ".tgz", ".xz", ".bz2", ".zst", ".cab", ".lzh", ".lha"].iter().any(|e| n.ends_with(e))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(u: &str) -> (Host, String, bool) {
        let l = parse(u);
        assert_eq!(l.len(), 1, "{u}");
        (l[0].host, l[0].key.clone(), l[0].folder)
    }

    #[test]
    fn reads_links() {
        use Host::*;
        assert_eq!(one("https://www.mediafire.com/file/6o56e0hfqch8wry/Hit-Single_Port.zip/file"), (MediaFire, "6o56e0hfqch8wry".into(), false));
        assert_eq!(one("http://www.mediafire.com/?6o56e0hfqch8wry"), (MediaFire, "6o56e0hfqch8wry".into(), false));
        assert_eq!(parse("http://www.mediafire.com/folder/9vorlg6s1nhb2lk,toqz80v0b0n5u0p/shared").len(), 2);
        assert_eq!(one("https://drive.google.com/file/d/1mW9RfTvrwh8gWU2sWqHHW2XLds53hO4k/view?usp=sharing"), (GoogleDrive, "1mW9RfTvrwh8gWU2sWqHHW2XLds53hO4k".into(), false));
        assert_eq!(one("https://drive.google.com/open?id=1mW9RfTvrwh8gWU2s"), (GoogleDrive, "1mW9RfTvrwh8gWU2s".into(), false));
        assert_eq!(one("https://drive.google.com/drive/u/0/folders/1wJ9Dvf8QpYr88HOMI00dDUYwiI_nmdIS"), (GoogleDrive, "1wJ9Dvf8QpYr88HOMI00dDUYwiI_nmdIS".into(), true));
        for no in [
            "https://mega.nz/file/gKJEQQTS#abc",
            "https://docs.google.com/document/d/1mW9RfTvrwh8gWU2sWqHHW2XLds53hO4k/edit",
            "https://mediafire.com.evil.example/file/6o56e0hfqch8wry/a.zip",
            "https://evil.example/?u=https://drive.google.com/file/d/1mW9RfTvrwh8gWU2s",
            "https://drive.google.com/file/d/..%2F..%2Fx/view",
            "ftp://www.mediafire.com/file/6o56e0hfqch8wry",
        ] {
            assert!(parse(no).is_empty(), "{no}");
        }
    }

    #[test]
    fn lists_each_file_once() {
        let r = rows([
            ("https://drive.google.com/file/d/1mW9RfTvrwh8gWU2s/view".to_owned(), "a".to_owned()),
            ("https://drive.google.com/open?id=1mW9RfTvrwh8gWU2s".to_owned(), "b".to_owned()),
        ]);
        assert_eq!(r.len(), 1);
        assert!(r[0].id >= 1 << 51 && r[0].id < 1 << 53);
    }

    #[test]
    fn finds_the_download() {
        let page = |a: &str| format!("<a href=\"https://x.example/\">no</a> <a class=\"input popsok\" {a} id=\"downloadButton\" rel=\"nofollow\">");
        assert_eq!(mediafire_button(&page("href=\"https://download1475.mediafire.com/ab/c/Y.rar\"")).as_deref(), Some("https://download1475.mediafire.com/ab/c/Y.rar"));
        assert_eq!(mediafire_button(&page("href=\"#\" data-scrambled-url=\"aHR0cHM6Ly9kb3dubG9hZDEubWVkaWFmaXJlLmNvbS9h\"")).as_deref(), Some("https://download1.mediafire.com/a"));
        assert_eq!(mediafire_button(&page("href=\"https://download1.mediafire.com.evil.example/a\"")), None);
        assert_eq!(mediafire_button(&page("href=\"https://a@evil.example/.mediafire.com\"")), None);
        assert_eq!(mediafire_button("<title>Just a moment..."), None);
    }

    #[test]
    fn names_and_folders() {
        assert_eq!(disposition_name("attachment; filename=\"Bite.rar\"").as_deref(), Some("Bite.rar"));
        assert_eq!(disposition_name("attachment; filename=\"x\"; filename*=UTF-8''caf%C3%A9.zip").as_deref(), Some("café.zip"));
        let html = "<div class=\"flip-entry\" id=\"entry-1AVVRoMth0\"><a href=\"https://drive.google.com/file/d/1AVVRoMth0/view?usp=drive_web\"><div class=\"flip-entry-title\">Qsych &amp; co.zip</div></a></div>";
        let f = drive_folder(html);
        assert_eq!((f.len(), f[0].name.as_str()), (1, "Qsych & co.zip"));
        assert!(is_archive("A.ZIP") && !is_archive("song.flp"));
    }

    #[test]
    fn knows_a_loose_mod() {
        let html = |names: &[(&str, bool)]| {
            names
                .iter()
                .enumerate()
                .map(|(i, (n, folder))| {
                    let at = if *folder { format!("drive/folders/1AVVRoMth{i}") } else { format!("file/d/1AVVRoMth{i}/view") };
                    format!("<div class=\"flip-entry\"><a href=\"https://drive.google.com/{at}\"><div class=\"flip-entry-title\">{n}</div></a></div>")
                })
                .collect::<String>()
        };
        let mod_ = drive_folder(&html(&[("Songs", true), ("data", true), ("readme.txt", false)]));
        assert_eq!((mod_.len(), mod_[0].link.folder, mod_[2].link.folder), (3, true, false));
        assert!(looks_like_mod(&mod_));
        assert!(looks_like_mod(&drive_folder(&html(&[("pack.json", false), ("songs", true)]))));
        assert!(!looks_like_mod(&drive_folder(&html(&[("vswhitty", true)]))));
        assert!(!looks_like_mod(&drive_folder(&html(&[("songs", true), ("Whitty.zip", false)]))));
        let row = GbFile { loose: Some("vswhitty".into()), name: "vswhitty (folder)".into(), ..mod_[0].link.row("") };
        assert!(row.offsite_installable() && !mod_[0].link.row("").offsite_installable());
    }

    /// What's in the shared folder `$RM_FOLDER` (names only).
    #[test]
    #[ignore = "uses the network"]
    fn live_folder() {
        for f in look_up(&rows([(std::env::var("RM_FOLDER").unwrap(), String::new())])[0]) {
            println!("row: {} loose {:?} problem {:?}", f.name, f.loose, f.problem);
            if f.loose.is_some() {
                let files = walk(f.offsite.as_ref().unwrap(), &AtomicU64::new(0), &AtomicBool::new(false)).unwrap();
                files.iter().for_each(|(p, _)| println!("file: {p}"));
            }
        }
    }

    /// Asks the real sites (names and sizes only): `cargo test offsite -- --ignored`.
    #[test]
    #[ignore = "uses the network"]
    fn live_links() {
        for u in ["https://drive.google.com/file/d/1mW9RfTvrwh8gWU2sWqHHW2XLds53hO4k/view", "https://www.mediafire.com/file/7xwung18nyyf5zu/YOURSELF.rar/file", "https://drive.google.com/drive/folders/1V_HpFmD_LzeT8mUjmZlO6XPgnvKO1eWL", "https://drive.google.com/file/d/19HWf4xYgcj7ey_TK8Q1Xc1yFdCVmEgt0/view"] {
            let row = &rows([(u.to_owned(), String::new())])[0];
            for f in look_up(row) {
                let first = direct(&f).map_err(|e| e.to_string()).and_then(|(u, _)| {
                    let mut r = agent().get(&u).header("Range", "bytes=0-7").call().map_err(|e| e.to_string())?;
                    let b = r.body_mut().with_config().limit(8).read_to_vec().map_err(|e| e.to_string())?;
                    Ok(String::from_utf8_lossy(&b[..2]).into_owned())
                });
                println!("{} | {} | {} | {first:?}", f.name, f.size, f.problem);
            }
        }
    }
}

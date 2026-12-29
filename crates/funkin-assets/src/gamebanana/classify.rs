//! What's in a download: one or more mod folders (V-Slice, Psych or Codename), or
//! something RM Engine can't install (a game build with the mod compiled in,
//! a "download it from Google Drive" note, loose scripts...).
//!
//! It reads only paths, so the same rules run on GameBanana's file list
//! before downloading and on the real files after extracting.

use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Engine {
    VSlice,
    Psych,
    Codename,
}

impl Engine {
    pub fn label(self) -> &'static str {
        match self {
            Engine::VSlice => "V-Slice",
            Engine::Psych => "Psych Engine",
            Engine::Codename => "Codename Engine",
        }
    }
}

/// A mod folder inside the download.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModRoot {
    /// Its path in the download (`/`-separated, no trailing `/`); empty
    /// when the download's top level is the mod.
    pub dir: String,
    pub engine: Engine,
}

impl ModRoot {
    /// Its folder's own name, if it has a meaningful one.
    pub fn name(&self) -> Option<&str> {
        let last = self.dir.rsplit('/').next().filter(|s| !s.is_empty())?;
        (!["mods", "mod", "assets"].contains(&last.to_ascii_lowercase().as_str())).then_some(last)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// Installable mod folders.
    Mods(Vec<ModRoot>),
    /// Only notes, links or pictures: the files are somewhere else.
    Elsewhere,
    /// A game build with the mod compiled into it.
    EngineOnly,
    /// Files meant to replace a game's own `assets/` folder.
    ReplacesAssets,
    /// An Android or iOS build.
    Mobile,
    /// Loose scripts or charts, not a mod folder.
    Scripts,
    /// Just another archive inside: extract that one.
    Nested(String),
    Empty,
    Unknown,
}

impl Verdict {
    pub fn installable(&self) -> bool {
        matches!(self, Verdict::Mods(_) | Verdict::Nested(_) | Verdict::ReplacesAssets)
    }

    /// One line for the pop-up.
    pub fn summary(&self) -> String {
        match self {
            Verdict::Mods(roots) => {
                let kinds: BTreeSet<&str> = roots.iter().map(|r| r.engine.label()).collect();
                let kinds: Vec<&str> = kinds.into_iter().collect();
                let what = if roots.len() == 1 { format!("{} mod", kinds.join(" / ")) } else { format!("{} {} mods", roots.len(), kinds.join(" / ")) };
                let convert = if roots.iter().all(|r| r.engine == Engine::Codename) {
                    ", installed as it is (convert it in the mods menu)"
                } else {
                    ", converted to an RM Engine mod when installed"
                };
                let inside = if roots.iter().any(|r| r.dir.to_ascii_lowercase().split('/').any(|c| c == "mods")) { " (taken out of a game build)" } else { "" };
                format!("{what}{inside}{convert}")
            }
            Verdict::Elsewhere => "This upload doesn't contain the mod: only a note or a link to another site".into(),
            Verdict::EngineOnly => "A whole game build with the mod built into it: there's no mod folder to install".into(),
            Verdict::ReplacesAssets => "An older mod that replaces the game's own files: its characters and songs are added as new ones".into(),
            Verdict::Mobile => "A phone build (Android / iOS): nothing to install on a computer".into(),
            Verdict::Scripts => "Loose scripts or charts, not a mod folder: nothing to install on its own".into(),
            Verdict::Nested(n) => format!("An archive inside an archive ({n}), unpacked when installed"),
            Verdict::Empty => "The download is empty".into(),
            Verdict::Unknown => "RM Engine doesn't recognise what's in this download".into(),
        }
    }
}

const PSYCH_DIRS: &[&str] = &["weeks", "songs", "data", "characters", "stages", "images", "music", "sounds", "custom_events", "custom_notetypes", "scripts", "shaders", "videos", "fonts"];
const PSYCH_CORE: &[&str] = &["weeks", "songs", "data", "characters", "stages"];
const DOCS: &[&str] = &["txt", "md", "url", "html", "htm", "webloc", "rtf", "pdf", "png", "jpg", "jpeg", "gif", "webp", "bmp", "lnk", "desktop", "docx", "doc", "odt"];
const SCRIPTS: &[&str] = &["lua", "hx", "hxc", "hscript", "json", "txt", "md", "tape"];
/// What [`super::archive`] can open (an archive inside the download).
const ARCHIVES: &[&str] = &["zip", "7z", "rar", "tar", "tgz", "tbz2", "txz", "gz", "bz2", "xz", "lz", "zst", "cab", "lzh", "lha"];

fn ext(path: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default()
}

fn parent(path: &str) -> &str {
    path.rsplit_once('/').map(|(d, _)| d).unwrap_or("")
}

fn under(path: &str, dir: &str) -> bool {
    dir.is_empty() || path == dir || path.starts_with(&format!("{dir}/"))
}

fn is_readme(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase();
    name.starts_with("readme") || name == "put-your-files-here.txt" || name.ends_with("-go-here.txt")
}

/// Classify a download from the paths of its files.
pub fn classify<S: AsRef<str>>(paths: &[S]) -> Verdict {
    let files: Vec<String> = paths
        .iter()
        .map(|p| p.as_ref().replace('\\', "/").trim_start_matches('/').to_owned())
        .filter(|p| !p.is_empty() && !p.ends_with('/') && !super::archive::is_junk(p))
        .collect();
    if files.is_empty() {
        return Verdict::Empty;
    }
    let lower: Vec<String> = files.iter().map(|p| p.to_ascii_lowercase()).collect();

    // Marker files.
    let mut roots: Vec<ModRoot> = Vec::new();
    let add = |roots: &mut Vec<ModRoot>, dir: &str, engine: Engine| {
        if roots.iter().any(|r| under(dir, &r.dir) || under(&r.dir, dir)) {
            return;
        }
        roots.push(ModRoot { dir: dir.to_owned(), engine });
    };
    let mut marked: Vec<(usize, String, Engine)> = Vec::new();
    for (i, l) in lower.iter().enumerate() {
        let name = l.rsplit('/').next().unwrap_or(l);
        let engine = match name {
            "_polymod_meta.json" => Engine::VSlice,
            "pack.json" => Engine::Psych,
            _ => continue,
        };
        let dir = parent(&files[i]).to_owned();
        if dir.to_ascii_lowercase().split('/').any(|c| c == "assets") {
            continue;
        }
        marked.push((dir.matches('/').count() + usize::from(!dir.is_empty()), dir, engine));
    }
    // Shallowest first, V-Slice before Psych at the same depth.
    marked.sort_by(|a, b| a.0.cmp(&b.0).then((a.2 == Engine::Psych).cmp(&(b.2 == Engine::Psych))));
    for (_, dir, engine) in &marked {
        add(&mut roots, dir, *engine);
    }

    // Codename mods: a folder with `songs/<song>/charts/`, or XML characters,
    // stages or weeks in `data/` (not a game build's own `assets/`).
    let mut cne: Vec<String> = Vec::new();
    for l in &lower {
        let parts: Vec<&str> = l.split('/').collect();
        let n = parts.len();
        for k in 0..n {
            let song_chart = parts[k] == "songs" && k + 3 < n && parts[k + 2] == "charts";
            let xml_data = parts[k] == "data"
                && ((k + 3 == n && ["characters", "stages"].contains(&parts[k + 1]) && parts[n - 1].ends_with(".xml"))
                    || (k + 4 == n && parts[k + 1] == "weeks" && parts[k + 2] == "weeks" && parts[n - 1].ends_with(".xml")));
            if song_chart || xml_data {
                let dir = parts[..k].join("/");
                if !dir.split('/').any(|c| ["assets", "export", "source", "art"].contains(&c)) && !cne.contains(&dir) {
                    cne.push(dir);
                }
                break;
            }
        }
    }
    cne.sort_by_key(|d| d.matches('/').count() + usize::from(!d.is_empty()));
    for d in cne {
        let dir = files.iter().zip(&lower).find(|(_, l)| under(l, &d)).map(|(f, _)| f[..d.len()].to_owned()).unwrap_or(d);
        add(&mut roots, &dir, Engine::Codename);
    }

    // Psych mods without a pack.json: a folder holding Psych's folders.
    let mut children: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut content: BTreeMap<String, usize> = BTreeMap::new();
    for (i, l) in lower.iter().enumerate() {
        let parts: Vec<&str> = l.split('/').collect();
        for k in 0..parts.len().saturating_sub(1) {
            let dir = parts[..k].join("/");
            children.entry(dir.clone()).or_default().insert(parts[k].to_owned());
            if PSYCH_DIRS.contains(&parts[k]) && !is_readme(&files[i]) {
                *content.entry(dir).or_default() += 1;
            }
        }
    }
    let mut psych_dirs: Vec<&String> = children
        .iter()
        .filter(|(dir, kids)| {
            let any = kids.iter().filter(|k| PSYCH_DIRS.contains(&k.as_str())).count();
            let core = kids.iter().any(|k| PSYCH_CORE.contains(&k.as_str()));
            let excluded = dir.split('/').any(|c| ["assets", "manifest", "export", "source", "art"].contains(&c));
            any >= 2 && core && !excluded && content.get(*dir).copied().unwrap_or(0) > 0
        })
        .map(|(d, _)| d)
        .collect();
    psych_dirs.sort_by_key(|d| d.matches('/').count() + usize::from(!d.is_empty()));
    for d in psych_dirs {
        // Back to the original spelling.
        let dir = files.iter().zip(&lower).find(|(_, l)| under(l, d)).map(|(f, _)| f[..d.len()].to_owned()).unwrap_or_else(|| d.clone());
        add(&mut roots, &dir, Engine::Psych);
    }
    // Psych 0.6's template mod, when the real one is there too.
    if roots.len() > 1 {
        roots.retain(|r| !r.dir.to_ascii_lowercase().ends_with("intromod"));
    }
    if !roots.is_empty() {
        roots.sort_by(|a, b| a.dir.cmp(&b.dir));
        return Verdict::Mods(roots);
    }

    // Nothing installable: say what it is.
    let exts: Vec<String> = files.iter().map(|p| ext(p)).collect();
    let meaningful: Vec<usize> = (0..files.len()).filter(|&i| !is_readme(&files[i]) || exts[i] != "txt").collect();
    if exts.iter().any(|e| e == "exe") || lower.iter().any(|l| l.ends_with("lime.ndll") || l.starts_with("manifest/") || l.contains("/manifest/")) {
        return Verdict::EngineOnly;
    }
    if lower.iter().any(|l| ["shared", "preload", "data", "images", "songs", "music"].iter().any(|d| l.starts_with(&format!("assets/{d}/")) || l.contains(&format!("/assets/{d}/")))) {
        return Verdict::ReplacesAssets;
    }
    if exts.iter().any(|e| e == "apk" || e == "ipa" || e == "obb") {
        return Verdict::Mobile;
    }
    let inner: Vec<usize> = (0..files.len()).filter(|&i| ARCHIVES.contains(&exts[i].as_str())).collect();
    if !inner.is_empty() && meaningful.iter().all(|&i| ARCHIVES.contains(&exts[i].as_str()) || DOCS.contains(&exts[i].as_str())) {
        return Verdict::Nested(files[inner[0]].clone());
    }
    if exts.iter().all(|e| DOCS.contains(&e.as_str())) {
        return Verdict::Elsewhere;
    }
    if exts.iter().all(|e| SCRIPTS.contains(&e.as_str()) || DOCS.contains(&e.as_str())) {
        return Verdict::Scripts;
    }
    Verdict::Unknown
}

/// Sites mods get uploaded to instead.
pub const FILE_HOSTS: &[&str] = &[
    "drive.google.com", "docs.google.com", "mega.nz", "mega.co.nz", "mediafire.com", "dropbox.com", "dropboxusercontent.com", "onedrive.live.com", "1drv.ms",
    "sharepoint.com", "gofile.io", "pixeldrain.com", "catbox.moe", "github.com", "itch.io", "gamejolt.com", "discord.gg", "discord.com", "discordapp.com",
    "workupload.com", "4shared.com", "box.com", "yadi.sk", "disk.yandex", "drive.proton.me", "wetransfer.com", "we.tl", "bit.ly", "tinyurl.com", "cutt.ly",
    "anonfiles", "terabox", "krakenfiles.com", "sendspace.com", "zippyshare.com", "uploadhaven.com", "icedrive.net", "pcloud.com", "filen.io",
];

/// Links in a note (http(s) links, and bare links to known file hosts).
pub fn find_links(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw in text.split(|c: char| c.is_whitespace() || "\"'<>()[]{}|`".contains(c)) {
        let token = raw.trim_matches(|c: char| ",.;:!".contains(c));
        let lower = token.to_ascii_lowercase();
        let link = if let Some(i) = lower.find("http://").or_else(|| lower.find("https://")) {
            token[i..].to_owned()
        } else if FILE_HOSTS.iter().any(|h| lower.contains(h)) && lower.contains('/') {
            format!("https://{}", token.trim_start_matches("www.").trim_start_matches("WWW."))
        } else {
            continue;
        };
        let link = link.trim_end_matches(|c: char| ",.;:!".contains(c)).to_owned();
        if link.len() > 10 && !out.contains(&link) {
            out.push(link);
        }
    }
    out
}

/// Does this link point at a file host?
pub fn is_file_host(url: &str) -> bool {
    let l = url.to_ascii_lowercase();
    FILE_HOSTS.iter().any(|h| l.contains(h))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mods(v: Verdict) -> Vec<(String, Engine)> {
        match v {
            Verdict::Mods(r) => r.into_iter().map(|r| (r.dir, r.engine)).collect(),
            other => panic!("not mods: {other:?}"),
        }
    }

    #[test]
    fn vslice_layouts() {
        assert_eq!(mods(classify(&["_merge/data/players/pico.json", "_polymod_icon.png", "_polymod_meta.json", "data/characters/bf-qt.json"])), vec![("".into(), Engine::VSlice)]);
        assert_eq!(mods(classify(&["Funkin' Turnabout V-Slice/LEEME.txt", "Funkin' Turnabout V-Slice/_polymod_meta.json", "Funkin' Turnabout V-Slice/data/characters/x.json"])), vec![("Funkin' Turnabout V-Slice".into(), Engine::VSlice)]);
        assert_eq!(mods(classify(&["mods/hex/_polymod_icon.png", "mods/hex/_polymod_meta.json", "mods/hex/gameplay/characters/x.json"])), vec![("mods/hex".into(), Engine::VSlice)]);
        // A V-Slice mod inside a game build.
        let v = classify(&["blot/YouNeverBeenFun.exe", "blot/assets/fonts/x.ttf", "blot/mods/looey/_polymod_meta.json", "blot/mods/looey/data/songs/a/a-chart.json"]);
        assert_eq!(mods(v), vec![("blot/mods/looey".into(), Engine::VSlice)]);
    }

    #[test]
    fn psych_layouts() {
        assert_eq!(mods(classify(&["ShuckV2/characters/daddy.json", "ShuckV2/characters/readme.txt", "ShuckV2/pack.json", "ShuckV2/songs/a/Inst.ogg"])), vec![("ShuckV2".into(), Engine::Psych)]);
        // No pack.json.
        assert_eq!(
            mods(classify(&["Aura/characters/chase.json", "Aura/characters/readme.txt", "Aura/custom_events/CamPosV2.lua", "Aura/data/song/song-hard.json", "Aura/songs/song/Inst.ogg"])),
            vec![("Aura".into(), Engine::Psych)]
        );
        // A Psych build with the mod in mods/X.
        let v = classify(&["PsychEngine/PsychEngine.exe", "PsychEngine/assets/shared/characters/bf-car.json", "PsychEngine/assets/shared/data/x/x.json", "PsychEngine/mods/Girls/pack.json", "PsychEngine/mods/Girls/songs/a/Inst.ogg", "PsychEngine/mods/readme.txt"]);
        assert_eq!(mods(v), vec![("PsychEngine/mods/Girls".into(), Engine::Psych)]);
        // A Psych build whose mods/ folder is the mod; the template's readme-only folders don't count.
        let v = classify(&["PsychEngine.exe", "assets/characters/bf-car.json", "assets/shared/data/x.json", "mods/characters/bf-popped.json", "mods/characters/readme.txt", "mods/custom_events/readme.txt", "mods/data/happy/script.lua", "mods/songs/happy/Inst.ogg"]);
        assert_eq!(mods(v), vec![("mods".into(), Engine::Psych)]);
    }

    /// Loose files, with no folder around them: the installer names one after the mod.
    #[test]
    fn loose_files_are_one_mod() {
        let Verdict::Mods(m) = classify(&["characters/whit.json", "data/lo-fight/lo-fight.json", "songs/lo-fight/Inst.ogg", "stages/alley.lua", "weeks/week1.json"]) else { panic!("not a mod") };
        assert_eq!((m.len(), m[0].dir.as_str(), m[0].name()), (1, "", None));
    }

    #[test]
    fn template_alone_is_not_a_mod() {
        let v = classify(&["PsychEngine.exe", "assets/shared/images/x.png", "mods/characters/readme.txt", "mods/data/readme.txt", "mods/images/readme.txt", "mods/readme.txt"]);
        assert_eq!(v, Verdict::EngineOnly);
    }

    #[test]
    fn not_mods() {
        assert_eq!(classify(&["download_from_googledrive.txt"]), Verdict::Elsewhere);
        assert_eq!(classify(&["LINK.url", "cover.png"]), Verdict::Elsewhere);
        assert_eq!(classify(&["bfkebal.lua"]), Verdict::Scripts);
        assert_eq!(classify(&["Boxx hud/scrpits/Box hud old.lua"]), Verdict::Scripts);
        assert_eq!(classify(&["sussus-toogus/events.json", "sussus-toogus/saxo.lua", "sussus-toogus/sussus-toogus-hard.json"]), Verdict::Scripts);
        assert_eq!(classify(&["Mod.exe", "assets/images/x.png", "lime.ndll"]), Verdict::EngineOnly);
        assert_eq!(classify(&["assets/shared/images/characters/bf.png", "assets/shared/images/characters/bf.xml"]), Verdict::ReplacesAssets);
        assert_eq!(classify(&["My Mod.zip", "readme.txt"]), Verdict::Nested("My Mod.zip".into()));
        assert_eq!(classify(&["game.apk"]), Verdict::Mobile);
        assert_eq!(classify(&["songs/tutorial/charts/hard.json", "data/stages/x.xml"]), Verdict::Mods(vec![ModRoot { dir: String::new(), engine: Engine::Codename }]));
        // A Codename build: its own assets/ isn't the mod; mods/<name> is.
        let v = classify(&["CodenameEngine.exe", "assets/songs/bopeebo/charts/hard.json", "assets/data/characters/bf.xml", "mods/Funny Mod/songs/Silly/charts/hard.json", "mods/Funny Mod/data/stages/room.xml", "mods/readme.txt"]);
        assert_eq!(mods(v), vec![("mods/Funny Mod".into(), Engine::Codename)]);
        // XML characters alone are enough.
        assert_eq!(mods(classify(&["Pack/data/characters/guy.xml", "Pack/images/characters/guy.png"])), vec![("Pack".into(), Engine::Codename)]);
        assert_eq!(classify::<&str>(&[]), Verdict::Empty);
        assert_eq!(classify(&["__MACOSX/._x", ".DS_Store"]), Verdict::Empty);
    }

    #[test]
    fn links() {
        let t = "Download here: https://drive.google.com/file/d/abc/view?usp=sharing.\nMirror mega.nz/file/xyz#key and www.mediafire.com/file/q/x.zip/file\n[InternetShortcut]\nURL=https://gamejolt.com/games/x";
        let l = find_links(t);
        assert_eq!(l[0], "https://drive.google.com/file/d/abc/view?usp=sharing");
        assert!(l.contains(&"https://mega.nz/file/xyz#key".to_string()));
        assert!(l.contains(&"https://mediafire.com/file/q/x.zip/file".to_string()));
        assert!(l.contains(&"https://gamejolt.com/games/x".to_string()));
        assert!(is_file_host(&l[0]));
    }
}

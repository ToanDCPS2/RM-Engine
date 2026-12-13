//! The launcher's "Mod browser" tab: GameBanana's Psych Engine and V-Slice
//! mod sections, searchable, with a details pop-up (screenshots, description,
//! credits, files, an "Open on GameBanana" button) and Install, which
//! downloads, converts and installs the mod (see [`crate::install`]).
//!
//! Network work runs on threads; results come back through channels polled
//! in [`Browser::update`]. Nothing the player typed or owns is sent anywhere
//! but the search text to GameBanana.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::Arc;
use std::thread::JoinHandle;

use funkin_assets::gamebanana::{self as gb, classify::Verdict, Category, GbError, ModProfile, ModSummary, Page};
use winit::keyboard::KeyCode;

use super::*;
use crate::install::{self, Install, Installed, Outcome};

/// The two sections: (GameBanana category, tab name).
const SECTIONS: [(u32, &str); 2] = [(gb::PSYCH_CATEGORY, "Psych Engine"), (gb::VSLICE_CATEGORY, "V-Slice")];
const PER_PAGE: u32 = 20;
const PANEL_X: f32 = MODS_X;
const PANEL_W: f32 = VIEW_W - 2.0 * MODS_X;
const GAP: f32 = 12.0;
const CARD_H: f32 = 100.0;
const THUMB_W: f32 = 160.0;
const THUMB_H: f32 = 90.0;
/// The details pop-up.
const POP: [f32; 4] = [70.0, 34.0, 1140.0, 652.0];
const GALLERY: [f32; 4] = [POP[0] + 24.0, POP[1] + 92.0, 530.0, 298.0];
const BODY: [f32; 4] = [POP[0] + 578.0, POP[1] + 92.0, POP[2] - 602.0, 280.0];
/// The files list / install progress area, under the description.
const LOWER_Y: f32 = POP[1] + 382.0;
const FILE_ROW: f32 = 30.0;
const FILE_ROWS: usize = 4;
const WARN: Color = [0.95, 0.66, 0.30, 1.0];
const GOOD: Color = [0.45, 0.85, 0.55, 1.0];
const BAD: Color = [0.95, 0.45, 0.40, 1.0];

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum BHit {
    Section(usize),
    Search,
    Sort,
    Kind,
    Card(usize),
    Retry,
    Close,
    Prev,
    Next,
    Reveal,
    File(usize),
    Install,
    Cancel,
    OpenPage,
    CopyLink(usize),
    Back,
    Inside,
}

/// Thumbnails and screenshots, fetched on threads, uploaded here.
struct Thumbs {
    scope: usize,
    tex: HashMap<String, Option<TexId>>,
    queue: VecDeque<String>,
    pending: HashSet<String>,
    inflight: usize,
    tx: Sender<(String, Option<(u32, u32, Vec<u8>)>)>,
    rx: Receiver<(String, Option<(u32, u32, Vec<u8>)>)>,
}

impl Thumbs {
    fn new(scope: usize) -> Self {
        let (tx, rx) = channel();
        Thumbs { scope, tex: HashMap::new(), queue: VecDeque::new(), pending: HashSet::new(), inflight: 0, tx, rx }
    }

    fn want(&mut self, url: &str) {
        if self.tex.contains_key(url) || self.pending.contains(url) {
            return;
        }
        self.pending.insert(url.to_owned());
        self.queue.push_front(url.to_owned());
        // Scrolled past: forget the oldest requests.
        while self.queue.len() > 48 {
            if let Some(u) = self.queue.pop_back() {
                self.pending.remove(&u);
            }
        }
    }

    fn get(&self, url: &str) -> Option<TexId> {
        self.tex.get(url).copied().flatten()
    }

    fn update(&mut self, gfx: Option<&mut Gfx>) {
        while self.inflight < 4 {
            let Some(url) = self.queue.pop_front() else { break };
            let tx = self.tx.clone();
            self.inflight += 1;
            let spawned = std::thread::Builder::new().name("gb-image".into()).spawn(move || {
                let img = gb::get_bytes(&url, 8 << 20).ok().and_then(|b| image::load_from_memory(&b).ok()).map(|i| {
                    let i = if i.width() > 1100 { i.thumbnail(1100, 1100) } else { i };
                    let rgba = i.to_rgba8();
                    (rgba.width(), rgba.height(), rgba.into_raw())
                });
                let _ = tx.send((url, img));
            });
            if spawned.is_err() {
                self.inflight -= 1;
            }
        }
        let Some(g) = gfx else { return };
        while let Ok((url, img)) = self.rx.try_recv() {
            self.inflight = self.inflight.saturating_sub(1);
            self.pending.remove(&url);
            let scope = self.scope;
            let t = img.map(|(w, h, px)| g.with_scope(scope, |g| g.upload_rgba(w, h, &px)));
            self.tex.insert(url, t);
        }
        if self.tex.len() > 400 {
            g.release_textures(self.scope);
            self.tex.clear();
        }
    }
}

/// One section's list.
struct Section {
    category: u32,
    name: &'static str,
    query: String,
    /// The search the loaded pages are for.
    applied: String,
    typed_at: Option<f32>,
    sort: usize,
    /// 0 = every type, else `kinds[kind - 1]`.
    kind: usize,
    kinds: Vec<Category>,
    kinds_rx: Option<Receiver<Result<Vec<Category>, GbError>>>,
    mods: Vec<ModSummary>,
    next_page: u32,
    complete: bool,
    total: u64,
    loading: Option<Receiver<Result<Page, GbError>>>,
    error: Option<String>,
    scroll: f32,
    started: bool,
}

impl Section {
    fn new(category: u32, name: &'static str) -> Self {
        Section {
            category,
            name,
            query: String::new(),
            applied: String::new(),
            typed_at: None,
            sort: 0,
            kind: 0,
            kinds: Vec::new(),
            kinds_rx: None,
            mods: Vec::new(),
            next_page: 1,
            complete: false,
            total: 0,
            loading: None,
            error: None,
            scroll: 0.0,
            started: false,
        }
    }

    fn filter_category(&self) -> u32 {
        self.kind.checked_sub(1).and_then(|k| self.kinds.get(k)).map_or(self.category, |c| c.id)
    }

    fn reload(&mut self) {
        self.started = true;
        self.mods.clear();
        self.next_page = 1;
        self.complete = false;
        self.total = 0;
        self.error = None;
        self.scroll = 0.0;
        self.applied = self.query.trim().to_owned();
        self.loading = None;
        self.load_more();
        if self.kinds.is_empty() && self.kinds_rx.is_none() {
            let (tx, rx) = channel();
            let cat = self.category;
            let _ = std::thread::Builder::new().name("gb-categories".into()).spawn(move || {
                let _ = tx.send(gb::subcategories(cat));
            });
            self.kinds_rx = Some(rx);
        }
    }

    fn load_more(&mut self) {
        if self.loading.is_some() || self.complete || self.error.is_some() {
            return;
        }
        let (tx, rx) = channel();
        let (cat, sort, query, page) = (self.filter_category(), gb::SORTS[self.sort].0, self.applied.clone(), self.next_page);
        let spawned = std::thread::Builder::new().name("gb-list".into()).spawn(move || {
            let _ = tx.send(gb::list(cat, sort, &query, page, PER_PAGE));
        });
        if spawned.is_ok() {
            self.loading = Some(rx);
        }
    }

    fn poll(&mut self) {
        if let Some(rx) = &self.loading {
            match rx.try_recv() {
                Ok(Ok(page)) => {
                    for m in page.mods {
                        if !self.mods.iter().any(|x| x.id == m.id) {
                            self.mods.push(m);
                        }
                    }
                    self.next_page += 1;
                    self.complete = page.complete;
                    self.total = page.total;
                    self.loading = None;
                }
                Ok(Err(e)) => {
                    log::warn!("mod browser: {e}");
                    self.error = Some(e.to_string());
                    self.loading = None;
                }
                Err(TryRecvError::Disconnected) => {
                    self.error = Some("The request stopped unexpectedly".into());
                    self.loading = None;
                }
                Err(TryRecvError::Empty) => {}
            }
        }
        if let Some(rx) = &self.kinds_rx {
            match rx.try_recv() {
                Ok(r) => {
                    self.kinds = r.unwrap_or_default().into_iter().filter(|c| c.count > 0).collect();
                    self.kinds_rx = None;
                }
                Err(TryRecvError::Disconnected) => self.kinds_rx = None,
                Err(TryRecvError::Empty) => {}
            }
        }
    }

    fn rows(&self) -> usize {
        self.mods.len().div_ceil(2)
    }

    fn content_h(&self) -> f32 {
        self.rows() as f32 * (CARD_H + GAP)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Style {
    Head,
    Text,
    Dim,
}

enum ListState {
    Loading(Receiver<Result<Vec<String>, GbError>>),
    Ready(Verdict),
    Unavailable,
}

struct Run {
    st: Arc<Install>,
    handle: Option<JoinHandle<Result<Outcome, String>>>,
    file: String,
    /// When it started (for "waiting…").
    started: f32,
    /// Recent (time, bytes) readings while bytes are arriving: the speed is
    /// over the last few seconds of them.
    samples: VecDeque<(f32, u64)>,
    /// Bytes have started arriving (seen two readings apart).
    flowing: bool,
    speed: f32,
}

enum Done {
    Installed { folders: Vec<String>, skipped: usize, notes: Vec<String> },
    NotAMod { verdict: Verdict, links: Vec<String> },
    Failed(String),
}

/// The details pop-up.
struct Detail {
    summary: ModSummary,
    profile: Option<ModProfile>,
    rx: Option<Receiver<Result<ModProfile, GbError>>>,
    error: Option<String>,
    body: Vec<(String, Style)>,
    wrapped: RefCell<Option<Vec<(String, Style)>>>,
    body_h: Cell<f32>,
    scroll: f32,
    image: usize,
    reveal: bool,
    file: usize,
    files_scroll: usize,
    lists: HashMap<u64, ListState>,
    run: Option<Run>,
    done: Option<Done>,
}

impl Detail {
    fn open(summary: ModSummary) -> Self {
        let (tx, rx) = channel();
        let id = summary.id;
        let _ = std::thread::Builder::new().name("gb-profile".into()).spawn(move || {
            let _ = tx.send(gb::profile(id));
        });
        Detail {
            reveal: !summary.hidden,
            summary,
            profile: None,
            rx: Some(rx),
            error: None,
            body: Vec::new(),
            wrapped: RefCell::new(None),
            body_h: Cell::new(0.0),
            scroll: 0.0,
            image: 0,
            file: 0,
            files_scroll: 0,
            lists: HashMap::new(),
            run: None,
            done: None,
        }
    }

    fn set_profile(&mut self, p: ModProfile) {
        let mut body = Vec::new();
        if !p.summary.trim().is_empty() {
            body.push((p.summary.trim().to_owned(), Style::Head));
        }
        let text = gb::html::to_text(&p.text);
        if !text.is_empty() {
            body.push((text, Style::Text));
        }
        if !p.credits.is_empty() {
            body.push(("Credits".to_owned(), Style::Head));
            for (group, people) in &p.credits {
                if !group.is_empty() {
                    body.push((group.clone(), Style::Dim));
                }
                for (name, role) in people {
                    body.push((if role.is_empty() { name.clone() } else { format!("{name} — {role}") }, Style::Text));
                }
            }
        }
        if !p.requirements.is_empty() {
            body.push(("Requires".to_owned(), Style::Head));
            for (name, url) in &p.requirements {
                body.push((if url.is_empty() { name.clone() } else { format!("{name} ({url})") }, Style::Text));
            }
        }
        if !p.media.is_empty() {
            body.push(("Videos".to_owned(), Style::Head));
            for m in &p.media {
                body.push((m.clone(), Style::Dim));
            }
        }
        if !p.mirrors.is_empty() {
            body.push(("Other download links (RM Engine doesn't use these)".to_owned(), Style::Head));
            for (url, desc) in &p.mirrors {
                body.push((if desc.is_empty() { url.clone() } else { format!("{desc}: {url}") }, Style::Dim));
            }
        }
        if body.is_empty() {
            body.push(("No description.".to_owned(), Style::Dim));
        }
        self.body = body;
        self.file = p.default_file().unwrap_or(0);
        self.files_scroll = self.file.saturating_sub(FILE_ROWS - 1);
        self.profile = Some(p);
        self.check_file();
    }

    /// Ask GameBanana what's inside the picked file (once per file).
    fn check_file(&mut self) {
        let Some(f) = self.profile.as_ref().and_then(|p| p.files.get(self.file)) else { return };
        if self.lists.contains_key(&f.id) {
            return;
        }
        if !f.has_contents {
            self.lists.insert(f.id, ListState::Unavailable);
            return;
        }
        let (tx, rx) = channel();
        let id = f.id;
        let _ = std::thread::Builder::new().name("gb-files".into()).spawn(move || {
            let _ = tx.send(gb::file_list(id));
        });
        self.lists.insert(f.id, ListState::Loading(rx));
    }

    fn file(&self) -> Option<&gb::GbFile> {
        self.profile.as_ref().and_then(|p| p.files.get(self.file))
    }

    /// Why Install can't be pressed (and the line under the files), or the
    /// verdict when it can.
    fn verdict(&self) -> (String, Color, bool) {
        let Some(p) = &self.profile else { return (String::new(), DIM, false) };
        let Some(f) = self.file() else { return ("This mod has no files to download on GameBanana.".into(), WARN, false) };
        if f.flagged() {
            return (format!("GameBanana's virus scan flagged this file ({}).", f.analysis_text), BAD, false);
        }
        let unscanned = if f.av == "unknown" { " GameBanana couldn't scan it." } else { "" };
        match self.lists.get(&f.id) {
            Some(ListState::Loading(_)) | None => ("Checking what's inside…".into(), DIM, true),
            Some(ListState::Ready(v)) => {
                let mut text = v.summary();
                if !v.installable() && matches!(v, Verdict::Elsewhere) && !p.mirrors.is_empty() {
                    text.push_str(&format!(" ({} other link{} below the description).", p.mirrors.len(), if p.mirrors.len() == 1 { "" } else { "s" }));
                } else {
                    text.push('.');
                }
                text.push_str(unscanned);
                (text, if v.installable() { GOOD } else { WARN }, v.installable())
            }
            Some(ListState::Unavailable) => (format!("GameBanana couldn't list what's inside; it's checked after downloading.{unscanned}"), DIM, true),
        }
    }

    fn poll(&mut self) {
        if let Some(rx) = &self.rx {
            match rx.try_recv() {
                Ok(Ok(p)) => {
                    self.rx = None;
                    self.set_profile(p);
                }
                Ok(Err(e)) => {
                    self.rx = None;
                    self.error = Some(e.to_string());
                }
                Err(TryRecvError::Disconnected) => {
                    self.rx = None;
                    self.error = Some("The request stopped unexpectedly".into());
                }
                Err(TryRecvError::Empty) => {}
            }
        }
        for state in self.lists.values_mut() {
            if let ListState::Loading(rx) = state {
                match rx.try_recv() {
                    Ok(Ok(paths)) => *state = ListState::Ready(gb::classify::classify(&paths)),
                    Ok(Err(_)) | Err(TryRecvError::Disconnected) => *state = ListState::Unavailable,
                    Err(TryRecvError::Empty) => {}
                }
            }
        }
    }
}

pub(super) struct Browser {
    section: usize,
    sections: [Section; 2],
    detail: Option<Detail>,
    thumbs: Thumbs,
    installed: HashMap<u64, Installed>,
    assets_root: PathBuf,
    time: f32,
    /// The mods folder changed: the launcher rescans it.
    pub changed: bool,
    pub notice: Option<String>,
}

fn rect_in(r: [f32; 4], m: (f32, f32)) -> bool {
    inside(r, m)
}

fn clock(secs: f32) -> String {
    let s = secs.max(0.0).round() as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

impl Browser {
    pub fn new(gfx: &mut Gfx, assets_root: PathBuf) -> (Self, usize) {
        let scope = gfx.texture_mark();
        gfx.end_scope();
        // Downloads a crash or a quit left behind.
        let _ = std::fs::remove_dir_all(install::staging_root());
        let b = Browser {
            section: 0,
            sections: [Section::new(SECTIONS[0].0, SECTIONS[0].1), Section::new(SECTIONS[1].0, SECTIONS[1].1)],
            detail: None,
            thumbs: Thumbs::new(scope),
            installed: install::installed(),
            assets_root,
            time: 0.0,
            changed: false,
            notice: None,
        };
        (b, scope)
    }

    /// The pop-up is open (it takes every click).
    pub fn modal(&self) -> bool {
        self.detail.is_some()
    }

    pub fn installing(&self) -> bool {
        self.detail.as_ref().is_some_and(|d| d.run.is_some())
    }

    pub fn cancel(&self) {
        if let Some(r) = self.detail.as_ref().and_then(|d| d.run.as_ref()) {
            r.st.cancel();
        }
    }

    fn cur(&self) -> &Section {
        &self.sections[self.section]
    }

    fn cur_mut(&mut self) -> &mut Section {
        &mut self.sections[self.section]
    }

    // --- Layout. ---

    fn section_rect(i: usize) -> [f32; 4] {
        [PANEL_X + 12.0 + i as f32 * 150.0, TOP + 10.0, 142.0, 32.0]
    }

    fn search_rect() -> [f32; 4] {
        [PANEL_X + 324.0, TOP + 10.0, 360.0, 32.0]
    }

    fn sort_rect() -> [f32; 4] {
        [PANEL_X + 696.0, TOP + 10.0, 200.0, 32.0]
    }

    fn kind_rect() -> [f32; 4] {
        [PANEL_X + 908.0, TOP + 10.0, 296.0, 32.0]
    }

    fn list_rect() -> [f32; 4] {
        [PANEL_X + 8.0, TOP + HEAD, PANEL_W - 16.0, PANEL_H - HEAD - NOTE_H]
    }

    fn card_w() -> f32 {
        (Self::list_rect()[2] - GAP) / 2.0
    }

    fn card_rect(&self, i: usize) -> [f32; 4] {
        let l = Self::list_rect();
        let (col, row) = ((i % 2) as f32, (i / 2) as f32);
        [l[0] + col * (Self::card_w() + GAP), l[1] + 4.0 + row * (CARD_H + GAP) - self.cur().scroll, Self::card_w(), CARD_H]
    }

    fn retry_rect() -> [f32; 4] {
        let l = Self::list_rect();
        [l[0] + l[2] / 2.0 - 70.0, l[1] + 120.0, 140.0, 38.0]
    }

    fn close_rect() -> [f32; 4] {
        [POP[0] + POP[2] - 52.0, POP[1] + 14.0, 38.0, 38.0]
    }

    fn arrow_rects() -> [[f32; 4]; 2] {
        let g = GALLERY;
        [[g[0] + 6.0, g[1] + g[3] / 2.0 - 24.0, 36.0, 48.0], [g[0] + g[2] - 42.0, g[1] + g[3] / 2.0 - 24.0, 36.0, 48.0]]
    }

    fn file_rect(&self, i: usize) -> Option<[f32; 4]> {
        let d = self.detail.as_ref()?;
        let k = i.checked_sub(d.files_scroll)?;
        (k < FILE_ROWS).then(|| [BODY[0], LOWER_Y + 26.0 + k as f32 * FILE_ROW, BODY[2], FILE_ROW - 2.0])
    }

    fn buttons() -> ([f32; 4], [f32; 4], [f32; 4]) {
        let y = POP[1] + POP[3] - 58.0;
        let install = [POP[0] + POP[2] - 24.0 - 220.0, y, 220.0, 42.0];
        let close = [install[0] - 12.0 - 120.0, y, 120.0, 42.0];
        let page = [POP[0] + 24.0, y, 230.0, 42.0];
        (page, close, install)
    }

    fn link_rect(k: usize) -> [f32; 4] {
        [BODY[0] + BODY[2] - 70.0, LOWER_Y + 92.0 + k as f32 * 26.0, 70.0, 24.0]
    }

    // --- Input. ---

    pub fn hit(&self, m: (f32, f32)) -> Option<BHit> {
        if let Some(d) = &self.detail {
            let (page, close, install) = Self::buttons();
            if rect_in(Self::close_rect(), m) && d.run.is_none() {
                return Some(BHit::Close);
            }
            if rect_in(page, m) {
                return Some(BHit::OpenPage);
            }
            if d.run.is_some() {
                return rect_in(install, m).then_some(BHit::Cancel).or(Some(BHit::Inside));
            }
            if rect_in(close, m) {
                return Some(BHit::Close);
            }
            if rect_in(install, m) {
                return Some(if d.done.is_some() { BHit::Back } else { BHit::Install });
            }
            if let Some(Done::NotAMod { links, .. }) = &d.done {
                for k in 0..links.len().min(3) {
                    if rect_in(Self::link_rect(k), m) {
                        return Some(BHit::CopyLink(k));
                    }
                }
            }
            if let Some(p) = &d.profile {
                if p.hidden && !d.reveal && rect_in(GALLERY, m) {
                    return Some(BHit::Reveal);
                }
                if p.images.len() > 1 && d.reveal {
                    let [prev, next] = Self::arrow_rects();
                    if rect_in(prev, m) {
                        return Some(BHit::Prev);
                    }
                    if rect_in(next, m) {
                        return Some(BHit::Next);
                    }
                }
                if d.done.is_none() {
                    for i in 0..p.files.len() {
                        if self.file_rect(i).is_some_and(|r| rect_in(r, m)) {
                            return Some(BHit::File(i));
                        }
                    }
                }
            }
            return Some(BHit::Inside);
        }
        for i in 0..SECTIONS.len() {
            if rect_in(Self::section_rect(i), m) {
                return Some(BHit::Section(i));
            }
        }
        if rect_in(Self::search_rect(), m) {
            return Some(BHit::Search);
        }
        if rect_in(Self::sort_rect(), m) {
            return Some(BHit::Sort);
        }
        if rect_in(Self::kind_rect(), m) {
            return Some(BHit::Kind);
        }
        let s = self.cur();
        if s.error.is_some() && rect_in(Self::retry_rect(), m) {
            return Some(BHit::Retry);
        }
        if rect_in(Self::list_rect(), m) {
            for i in 0..s.mods.len() {
                if rect_in(self.card_rect(i), m) {
                    return Some(BHit::Card(i));
                }
            }
        }
        None
    }

    pub fn click(&mut self, h: BHit) {
        match h {
            BHit::Section(i) => {
                self.section = i;
                if !self.cur().started {
                    self.cur_mut().reload();
                }
            }
            BHit::Search | BHit::Inside => {}
            BHit::Sort => {
                let s = self.cur_mut();
                s.sort = (s.sort + 1) % gb::SORTS.len();
                s.reload();
            }
            BHit::Kind => {
                let s = self.cur_mut();
                s.kind = (s.kind + 1) % (s.kinds.len() + 1);
                s.reload();
            }
            BHit::Retry => {
                let s = self.cur_mut();
                if s.mods.is_empty() {
                    s.reload();
                } else {
                    s.error = None;
                    s.load_more();
                }
            }
            BHit::Card(i) => {
                if let Some(m) = self.cur().mods.get(i).cloned() {
                    self.detail = Some(Detail::open(m));
                }
            }
            BHit::Close => {
                if !self.installing() {
                    self.detail = None;
                }
            }
            BHit::OpenPage => {
                if let Some(d) = &self.detail {
                    crate::menus::main_menu::open_url(&gb::mod_page(d.summary.id));
                }
            }
            BHit::Prev | BHit::Next => {
                if let Some(d) = self.detail.as_mut() {
                    let n = d.profile.as_ref().map_or(0, |p| p.images.len());
                    if n > 0 {
                        d.image = if h == BHit::Next { (d.image + 1) % n } else { (d.image + n - 1) % n };
                    }
                }
            }
            BHit::Reveal => {
                if let Some(d) = self.detail.as_mut() {
                    d.reveal = true;
                }
            }
            BHit::File(i) => {
                if let Some(d) = self.detail.as_mut() {
                    d.file = i;
                    d.check_file();
                }
            }
            BHit::Install => self.start_install(),
            BHit::Cancel => self.cancel(),
            BHit::Back => {
                if let Some(d) = self.detail.as_mut() {
                    d.done = None;
                }
            }
            BHit::CopyLink(k) => {
                let link = match self.detail.as_ref().and_then(|d| d.done.as_ref()) {
                    Some(Done::NotAMod { links, .. }) => links.get(k).cloned(),
                    _ => None,
                };
                if let Some(l) = link {
                    let ok = arboard::Clipboard::new().and_then(|mut c| c.set_text(l)).is_ok();
                    self.notice = Some(if ok { "Link copied".into() } else { "Couldn't copy the link".into() });
                }
            }
        }
    }

    fn start_install(&mut self) {
        let root = self.assets_root.clone();
        let Some(d) = self.detail.as_mut() else { return };
        if d.run.is_some() {
            return;
        }
        let (_, _, ok) = d.verdict();
        let (Some(p), Some(f)) = (d.profile.clone(), d.file().cloned()) else { return };
        if !ok {
            return;
        }
        let st = Arc::new(Install::default());
        let (st2, f2) = (st.clone(), f.clone());
        match std::thread::Builder::new().name("mod-install".into()).spawn(move || install::run(&p, &f2, &root, &st2)) {
            Ok(h) => {
                d.done = None;
                d.run = Some(Run { st, handle: Some(h), file: f.name.clone(), started: self.time, samples: VecDeque::new(), flowing: false, speed: 0.0 });
            }
            Err(e) => d.done = Some(Done::Failed(e.to_string())),
        }
    }

    pub fn wheel(&mut self, m: (f32, f32), notches: f32) {
        if let Some(d) = self.detail.as_mut() {
            if rect_in(BODY, m) {
                let max = (d.body_h.get() - BODY[3]).max(0.0);
                d.scroll = (d.scroll - notches * 48.0).clamp(0.0, max);
            } else if rect_in([BODY[0], LOWER_Y, BODY[2], 26.0 + FILE_ROWS as f32 * FILE_ROW], m) {
                let n = d.profile.as_ref().map_or(0, |p| p.files.len());
                let max = n.saturating_sub(FILE_ROWS);
                d.files_scroll = (d.files_scroll as isize - notches.signum() as isize).clamp(0, max as isize) as usize;
            }
            return;
        }
        let s = self.cur_mut();
        let max = (s.content_h() - Self::list_rect()[3] + 8.0).max(0.0);
        s.scroll = (s.scroll - notches * (CARD_H + GAP) * 0.75).clamp(0.0, max);
    }

    /// A key in this tab; `false` if it isn't for the browser.
    pub fn key(&mut self, code: KeyCode, text: Option<&str>) -> bool {
        let time = self.time;
        if self.detail.is_some() {
            let running = self.installing();
            match code {
                KeyCode::Escape if !running => self.detail = None,
                KeyCode::ArrowLeft => self.click(BHit::Prev),
                KeyCode::ArrowRight => self.click(BHit::Next),
                _ => {}
            }
            return true;
        }
        let s = self.cur_mut();
        match code {
            KeyCode::Escape if !s.query.is_empty() => {
                s.query.clear();
                s.reload();
                return true;
            }
            KeyCode::Escape => return false,
            KeyCode::Enter | KeyCode::NumpadEnter => {
                if s.query.trim() != s.applied {
                    s.reload();
                }
                s.typed_at = None;
                return true;
            }
            KeyCode::Backspace => {
                s.query.pop();
                s.typed_at = Some(time);
                return true;
            }
            KeyCode::PageDown | KeyCode::ArrowDown => {
                self.wheel((PANEL_X + 50.0, TOP + 100.0), if code == KeyCode::PageDown { -4.0 } else { -1.0 });
                return true;
            }
            KeyCode::PageUp | KeyCode::ArrowUp => {
                self.wheel((PANEL_X + 50.0, TOP + 100.0), if code == KeyCode::PageUp { 4.0 } else { 1.0 });
                return true;
            }
            KeyCode::Tab => {
                self.click(BHit::Section((self.section + 1) % SECTIONS.len()));
                return true;
            }
            _ => {}
        }
        let Some(text) = text else { return false };
        let s = self.cur_mut();
        let mut typed = false;
        for c in text.chars() {
            match c {
                // Ctrl+V.
                '\u{16}' => {
                    if let Some(t) = arboard::Clipboard::new().ok().and_then(|mut c| c.get_text().ok()) {
                        s.query.extend(t.chars().filter(|c| !c.is_control()));
                        typed = true;
                    }
                }
                // Ctrl+Backspace: the last word.
                '\u{7f}' => {
                    let t = s.query.trim_end().rfind(' ').map(|i| i + 1).unwrap_or(0);
                    s.query.truncate(t);
                    typed = true;
                }
                c if !c.is_control() => {
                    s.query.push(c);
                    typed = true;
                }
                _ => {}
            }
        }
        if s.query.chars().count() > 60 {
            s.query = s.query.chars().take(60).collect();
        }
        if typed {
            s.typed_at = Some(time);
        }
        typed
    }

    // --- Per frame. ---

    pub fn update(&mut self, time: f32, visible: bool, gfx: Option<&mut Gfx>) {
        self.time = time;
        if visible && !self.cur().started {
            self.cur_mut().reload();
        }
        for s in &mut self.sections {
            s.poll();
            if let Some(t) = s.typed_at {
                let q = s.query.trim().to_owned();
                if time - t > 0.45 {
                    s.typed_at = None;
                    if q != s.applied && (q.chars().count() >= 2 || q.is_empty()) {
                        s.reload();
                    }
                }
            }
        }
        // More as the end of the list comes into view.
        let list_h = Self::list_rect()[3];
        let s = self.cur_mut();
        if s.started && s.scroll + list_h > s.content_h() - 2.0 * (CARD_H + GAP) {
            s.load_more();
        }
        if visible && self.detail.is_none() {
            let l = Self::list_rect();
            let first = ((self.cur().scroll / (CARD_H + GAP)).floor() as usize) * 2;
            let last = (((self.cur().scroll + l[3]) / (CARD_H + GAP)).ceil() as usize + 1) * 2;
            let urls: Vec<String> = self.cur().mods.iter().skip(first).take(last.saturating_sub(first)).filter(|m| !m.hidden).filter_map(|m| m.image.as_ref()?.url_for(THUMB_W).map(str::to_owned)).collect();
            for u in urls.iter().rev() {
                self.thumbs.want(u);
            }
        }
        let mut finished = None;
        if let Some(d) = self.detail.as_mut() {
            d.poll();
            if d.reveal {
                if let Some(u) = d.profile.as_ref().and_then(|p| p.images.get(d.image)).and_then(|i| i.url_for(GALLERY[2]).map(str::to_owned)) {
                    self.thumbs.want(&u);
                }
            }
            if let Some(r) = d.run.as_mut() {
                if r.samples.back().is_none_or(|s| time - s.0 >= 0.25) {
                    let b = r.st.bytes.load(std::sync::atomic::Ordering::Relaxed);
                    // Start counting from the first reading after bytes
                    // begin to arrive: not while connecting, and not what an
                    // earlier try already had (that arrives as one jump).
                    match r.samples.back() {
                        Some(&(_, last)) if b < last => {
                            // A retry took bytes back off: start again.
                            r.samples.clear();
                            r.flowing = false;
                        }
                        Some(&(_, last)) if !r.flowing && b != last => {
                            r.samples.clear();
                            r.flowing = true;
                        }
                        Some(_) if !r.flowing => {
                            r.samples.clear();
                        }
                        _ => {}
                    }
                    r.samples.push_back((time, b));
                    while r.samples.len() > 2 && time - r.samples[1].0 >= 3.0 {
                        r.samples.pop_front();
                    }
                    let (t0, b0) = r.samples[0];
                    if time - t0 >= 1.0 {
                        r.speed = b.saturating_sub(b0) as f32 / (time - t0);
                    }
                }
                if r.handle.as_ref().is_some_and(|h| h.is_finished()) {
                    let h = r.handle.take().unwrap();
                    finished = Some(h.join().unwrap_or_else(|_| Err("the installer crashed".into())));
                }
            }
            if let Some(result) = finished.take() {
                d.run = None;
                d.done = match result {
                    Ok(Outcome::Installed { folders, skipped, notes }) => {
                        self.changed = true;
                        Some(Done::Installed { folders, skipped: skipped.len(), notes })
                    }
                    Ok(Outcome::NotAMod { verdict, links }) => Some(Done::NotAMod { verdict, links }),
                    Ok(Outcome::Cancelled) => {
                        self.notice = Some("Install cancelled".into());
                        None
                    }
                    Err(e) => {
                        log::warn!("install: {e}");
                        Some(Done::Failed(e))
                    }
                };
                if self.changed {
                    self.installed = install::installed();
                }
            }
        }
        self.thumbs.update(gfx);
    }

    // --- Drawing. ---

    pub fn draw(&self, ui: &Launcher, gfx: &mut Gfx, hot: Option<BHit>) {
        let s = self.cur();
        gfx.rect(PANEL_X, TOP, PANEL_W, PANEL_H, PANEL);
        outline(gfx, [PANEL_X, TOP, PANEL_W, PANEL_H], 1.0, [1.0, 1.0, 1.0, 0.08]);
        for (i, (_, name)) in SECTIONS.iter().enumerate() {
            let r = Self::section_rect(i);
            ui.button(gfx, r, name, 16.0, hot == Some(BHit::Section(i)), i == self.section);
        }
        // The search box (always takes what's typed in this tab).
        let r = Self::search_rect();
        gfx.rect(r[0], r[1], r[2], r[3], [0.03, 0.03, 0.03, 1.0]);
        outline(gfx, r, 2.0, if hot == Some(BHit::Search) || !s.query.is_empty() { RUST } else { [0.35, 0.32, 0.30, 1.0] });
        let ty = r[1] + (r[3] - ui.font(false).map_or(17.0, |f| f.line_height(17.0))) / 2.0;
        if s.query.is_empty() {
            ui.text(gfx, false, "Search by name…", r[0] + 20.0, ty, 17.0, FAINT);
        }
        let shown = {
            let w = ui.width(gfx, false, &s.query, 17.0);
            if w > r[2] - 30.0 {
                // Keep the end in view.
                let mut q: String = s.query.clone();
                while !q.is_empty() && ui.width(gfx, false, &q, 17.0) > r[2] - 40.0 {
                    q.remove(0);
                }
                format!("…{q}")
            } else {
                s.query.clone()
            }
        };
        let w = ui.text(gfx, false, &shown, r[0] + 12.0, ty, 17.0, STEEL);
        if (self.time * 2.0) as i64 % 2 == 0 && self.detail.is_none() {
            gfx.rect(r[0] + 13.0 + w, r[1] + 7.0, 2.0, r[3] - 14.0, STEEL);
        }
        let sort = format!("Sort: {}", gb::SORTS[s.sort].1);
        ui.button(gfx, Self::sort_rect(), &sort, 15.0, hot == Some(BHit::Sort), false);
        let kind = match s.kind.checked_sub(1).and_then(|k| s.kinds.get(k)) {
            Some(c) => format!("Type: {}", c.name.replace(" (Psych)", "").replace(" (Base)", "")),
            None => "Type: All".to_owned(),
        };
        let kind = ui.fit(gfx, true, &kind, 15.0, Self::kind_rect()[2] - 16.0);
        ui.button(gfx, Self::kind_rect(), &kind, 15.0, hot == Some(BHit::Kind), false);
        gfx.rect(PANEL_X + 12.0, TOP + HEAD - 2.0, PANEL_W - 24.0, 1.0, [1.0, 1.0, 1.0, 0.1]);

        let l = Self::list_rect();
        if s.mods.is_empty() {
            let msg = if let Some(e) = &s.error {
                e.clone()
            } else if s.loading.is_some() || !s.started {
                format!("Loading {} mods from GameBanana…", s.name)
            } else if s.applied.is_empty() {
                "No mods here.".to_owned()
            } else {
                format!("No {} mods with \"{}\" in their name.", s.name, s.applied)
            };
            let msg = ui.fit(gfx, false, &msg, 18.0, l[2] - 40.0);
            ui.label(gfx, false, &msg, [l[0], l[1] + 50.0, l[2], 40.0], 18.0, if s.error.is_some() { BAD } else { DIM });
            if s.error.is_some() {
                ui.button(gfx, Self::retry_rect(), "Try again", 17.0, hot == Some(BHit::Retry), true);
            }
        }
        Launcher::clip(gfx, l, |gfx| {
            for (i, m) in s.mods.iter().enumerate() {
                let r = self.card_rect(i);
                if r[1] + r[3] < l[1] || r[1] > l[1] + l[3] {
                    continue;
                }
                self.draw_card(ui, gfx, m, r, hot == Some(BHit::Card(i)));
            }
        });
        // The footer line: where it's from, and how many.
        let y = TOP + PANEL_H - NOTE_H + 8.0;
        ui.text(gfx, false, "Mods from GameBanana.com (RM Engine isn't affiliated with it). Click a mod for its details and Install.", PANEL_X + 16.0, y, 14.0, FAINT);
        let status = if let (Some(e), false) = (&s.error, s.mods.is_empty()) {
            ui.fit(gfx, false, e, 14.0, 380.0)
        } else if s.loading.is_some() && !s.mods.is_empty() {
            "Loading more…".to_owned()
        } else if s.started && s.total > 0 {
            format!("{} of {} mods", s.mods.len(), s.total)
        } else {
            String::new()
        };
        let w = ui.width(gfx, false, &status, 14.0);
        ui.text(gfx, false, &status, PANEL_X + PANEL_W - 16.0 - w, y, 14.0, if s.error.is_some() && !s.mods.is_empty() { BAD } else { FAINT });
    }

    /// An image cropped to fill `r` (or a placeholder).
    fn cover(&self, gfx: &mut Gfx, url: Option<&str>, r: [f32; 4], alpha: f32) -> bool {
        let Some(t) = url.and_then(|u| self.thumbs.get(u)) else {
            gfx.rect(r[0], r[1], r[2], r[3], [0.14, 0.12, 0.11, alpha]);
            return false;
        };
        let (tw, th) = gfx.texture_size(t);
        let (want, have) = (r[2] / r[3], tw / th.max(1.0));
        let src = if have > want {
            let w = th * want;
            [(tw - w) / 2.0, 0.0, w, th]
        } else {
            let h = tw / want;
            [0.0, (th - h) / 2.0, tw, h]
        };
        gfx.image(t, src, r[0], r[1], r[2], r[3], [1.0, 1.0, 1.0, alpha]);
        true
    }

    /// An image scaled to fit inside `r`, centred.
    fn contain(&self, gfx: &mut Gfx, url: Option<&str>, r: [f32; 4]) -> bool {
        let Some(t) = url.and_then(|u| self.thumbs.get(u)) else { return false };
        let (tw, th) = gfx.texture_size(t);
        let sc = (r[2] / tw).min(r[3] / th);
        let (w, h) = (tw * sc, th * sc);
        gfx.image(t, [0.0, 0.0, tw, th], r[0] + (r[2] - w) / 2.0, r[1] + (r[3] - h) / 2.0, w, h, [1.0; 4]);
        true
    }

    fn draw_card(&self, ui: &Launcher, gfx: &mut Gfx, m: &ModSummary, r: [f32; 4], hot: bool) {
        gfx.rect(r[0], r[1], r[2], r[3], if hot { [0.16, 0.13, 0.12, 0.95] } else { [0.10, 0.09, 0.09, 0.9] });
        outline(gfx, r, 1.0, if hot { [0.93, 0.5, 0.2, 0.7] } else { [1.0, 1.0, 1.0, 0.07] });
        let t = [r[0] + 5.0, r[1] + 5.0, THUMB_W, THUMB_H];
        if m.hidden {
            gfx.rect(t[0], t[1], t[2], t[3], [0.18, 0.08, 0.07, 1.0]);
            ui.label(gfx, true, "Content warning", t, 14.0, WARN);
        } else if !self.cover(gfx, m.image.as_ref().and_then(|i| i.url_for(THUMB_W)), t, 1.0) {
            ui.label(gfx, false, if m.image.is_some() { "…" } else { "No image" }, t, 14.0, FAINT);
        }
        let tx = t[0] + t[2] + 14.0;
        let installed = self.installed.contains_key(&m.id);
        let room = r[0] + r[2] - tx - if installed { 96.0 } else { 12.0 };
        let title = ui.fit(gfx, true, &m.name, 18.0, room);
        ui.text(gfx, true, &title, tx, r[1] + 8.0, 18.0, STEEL);
        if installed {
            let b = [r[0] + r[2] - 90.0, r[1] + 10.0, 80.0, 22.0];
            gfx.rect(b[0], b[1], b[2], b[3], [0.12, 0.35, 0.18, 1.0]);
            ui.label(gfx, true, "Installed", b, 13.0, [0.85, 1.0, 0.88, 1.0]);
        }
        let by = if m.submitter.is_empty() { m.category.clone() } else { format!("by {}  ·  {}", m.submitter, m.category) };
        let by = ui.fit(gfx, false, &by, 14.0, r[0] + r[2] - tx - 12.0);
        ui.text(gfx, false, &by, tx, r[1] + 36.0, 14.0, DIM);
        let mut stats = vec![format!("{} likes", gb::short_count(m.likes)), format!("{} views", gb::short_count(m.views))];
        stats.push(format!("updated {}", gb::date(m.modified.max(m.added))));
        if !m.version.trim().is_empty() {
            stats.push(format!("v{}", m.version.trim().trim_start_matches(['v', 'V'])));
        }
        let stats = ui.fit(gfx, false, &stats.join("  ·  "), 14.0, r[0] + r[2] - tx - 12.0);
        ui.text(gfx, false, &stats, tx, r[1] + 62.0, 14.0, FAINT);
    }

    pub fn draw_popup(&self, ui: &Launcher, gfx: &mut Gfx, hot: Option<BHit>) {
        let Some(d) = &self.detail else { return };
        gfx.rect(0.0, 0.0, VIEW_W, VIEW_H, [0.0, 0.0, 0.0, 0.65]);
        gfx.rect(POP[0], POP[1], POP[2], POP[3], [0.08, 0.07, 0.07, 1.0]);
        outline(gfx, POP, 2.0, RUST);
        let p = d.profile.as_ref();
        let name = p.map_or(d.summary.name.as_str(), |p| p.name.as_str());
        let name = ui.fit(gfx, true, name, 28.0, POP[2] - 110.0);
        ui.text(gfx, true, &name, POP[0] + 24.0, POP[1] + 16.0, 28.0, STEEL);
        let mut sub = Vec::new();
        let submitter = p.map_or(d.summary.submitter.as_str(), |p| p.submitter.as_str());
        if !submitter.is_empty() {
            sub.push(format!("by {submitter}"));
        }
        let category = p.map_or(d.summary.category.as_str(), |p| p.category.as_str());
        if !category.is_empty() {
            sub.push(category.to_owned());
        }
        if let Some(v) = p.map(|p| p.version.trim()).filter(|v| !v.is_empty()) {
            sub.push(format!("version {}", v.trim_start_matches(['v', 'V'])));
        }
        let sub = ui.fit(gfx, false, &sub.join("  ·  "), 16.0, POP[2] - 110.0);
        ui.text(gfx, false, &sub, POP[0] + 26.0, POP[1] + 56.0, 16.0, DIM);
        if d.run.is_none() {
            ui.button(gfx, Self::close_rect(), "X", 18.0, hot == Some(BHit::Close), false);
        }

        // Gallery.
        let g = GALLERY;
        gfx.rect(g[0], g[1], g[2], g[3], [0.03, 0.03, 0.03, 1.0]);
        match p {
            None => {
                let msg = d.error.clone().unwrap_or_else(|| "Loading…".into());
                let msg = ui.fit(gfx, false, &msg, 16.0, g[2] - 20.0);
                ui.label(gfx, false, &msg, g, 16.0, if d.error.is_some() { BAD } else { DIM });
            }
            Some(p) if p.images.is_empty() => ui.label(gfx, false, "No screenshots", g, 16.0, FAINT),
            Some(p) if !d.reveal => {
                gfx.rect(g[0], g[1], g[2], g[3], [0.16, 0.07, 0.06, 1.0]);
                ui.label(gfx, true, "Content warning", [g[0], g[1] + g[3] / 2.0 - 40.0, g[2], 40.0], 22.0, WARN);
                let c = if hot == Some(BHit::Reveal) { STEEL } else { DIM };
                ui.label(gfx, false, "GameBanana hides these screenshots by default. Click to show them.", [g[0], g[1] + g[3] / 2.0, g[2], 30.0], 15.0, c);
                let _ = p;
            }
            Some(p) => {
                let img = &p.images[d.image.min(p.images.len() - 1)];
                if !self.contain(gfx, img.url_for(g[2]), g) {
                    ui.label(gfx, false, "Loading…", g, 16.0, FAINT);
                }
                if p.images.len() > 1 {
                    let [prev, next] = Self::arrow_rects();
                    ui.button(gfx, prev, "<", 20.0, hot == Some(BHit::Prev), false);
                    ui.button(gfx, next, ">", 20.0, hot == Some(BHit::Next), false);
                    let count = format!("{} / {}", d.image + 1, p.images.len());
                    let w = ui.width(gfx, false, &count, 14.0);
                    gfx.rect(g[0] + g[2] - w - 18.0, g[1] + g[3] - 26.0, w + 12.0, 22.0, [0.0, 0.0, 0.0, 0.6]);
                    ui.text(gfx, false, &count, g[0] + g[2] - w - 12.0, g[1] + g[3] - 25.0, 14.0, STEEL);
                }
            }
        }

        // Facts, under the gallery.
        let mut y = g[1] + g[3] + 14.0;
        let mut line = |ui: &Launcher, gfx: &mut Gfx, s: &str, c: Color| {
            let s = ui.fit(gfx, false, s, 15.0, g[2]);
            ui.text(gfx, false, &s, g[0], y, 15.0, c);
            y += 23.0;
        };
        if let Some(p) = p {
            line(ui, gfx, &format!("{} likes  ·  {} downloads  ·  {} views", gb::short_count(p.likes), gb::short_count(p.downloads), gb::short_count(p.views)), STEEL);
            let updated = if p.updated > 0 { format!("  ·  updated {}", gb::date(p.updated)) } else { String::new() };
            line(ui, gfx, &format!("Added {}{updated}", gb::date(p.added)), DIM);
            if !p.tags.is_empty() {
                let tags: Vec<String> = p.tags.iter().map(|(_, v)| v.clone()).collect();
                line(ui, gfx, &format!("Tags: {}", tags.join(", ")), DIM);
            }
            let license = gb::html::to_text(&p.license);
            if let Some(first) = license.lines().find(|l| !l.trim().is_empty()) {
                line(ui, gfx, &format!("Licence: {first}"), DIM);
            }
            if let Some(i) = self.installed.get(&p.id) {
                line(ui, gfx, &format!("Installed as \"{}\"", i.folder), GOOD);
            }
            if p.hidden {
                line(ui, gfx, "Marked as mature or sensitive on GameBanana.", WARN);
            }
        }

        // Description (scrolls).
        self.draw_body(ui, gfx, d);

        // Files, or the install's progress / result.
        if let Some(r) = &d.run {
            self.draw_progress(ui, gfx, r);
        } else if let Some(done) = &d.done {
            self.draw_done(ui, gfx, done, hot);
        } else if let Some(p) = p {
            self.draw_files(ui, gfx, d, p, hot);
        }

        // Buttons.
        let (page, close, install) = Self::buttons();
        ui.button(gfx, page, "Open on GameBanana", 17.0, hot == Some(BHit::OpenPage), false);
        if d.run.is_some() {
            ui.button(gfx, install, "Cancel", 18.0, hot == Some(BHit::Cancel), false);
            return;
        }
        ui.button(gfx, close, "Close", 17.0, hot == Some(BHit::Close), false);
        if let Some(done) = &d.done {
            let t = if matches!(done, Done::Failed(_)) { "Back" } else { "OK" };
            ui.button(gfx, install, t, 18.0, hot == Some(BHit::Back), true);
            return;
        }
        let (_, _, ok) = d.verdict();
        let label = match (self.installed.get(&d.summary.id), d.file()) {
            (Some(i), Some(f)) if i.file == f.id => "Reinstall",
            (Some(i), Some(f)) if f.added > i.file_added => "Update",
            (Some(_), _) => "Install again",
            _ => "Install",
        };
        if ok && p.is_some() {
            ui.button(gfx, install, label, 20.0, hot == Some(BHit::Install), true);
        } else {
            gfx.rect(install[0], install[1], install[2], install[3], [0.16, 0.14, 0.13, 1.0]);
            ui.label(gfx, true, label, install, 20.0, FAINT);
        }
    }

    fn draw_body(&self, ui: &Launcher, gfx: &mut Gfx, d: &Detail) {
        let b = BODY;
        gfx.rect(b[0] - 8.0, b[1] - 6.0, b[2] + 16.0, b[3] + 12.0, [0.05, 0.05, 0.05, 1.0]);
        if d.body.is_empty() {
            return;
        }
        let size = |s: Style| match s {
            Style::Head => 18.0,
            Style::Text => 16.0,
            Style::Dim => 15.0,
        };
        if d.wrapped.borrow().is_none() {
            let mut out = Vec::new();
            if let Some(f) = ui.font(false) {
                for (text, style) in &d.body {
                    let font = if *style == Style::Head { ui.font(true).unwrap_or(f) } else { f };
                    for l in mods::wrap(gfx, font, text, size(*style), b[2] - 14.0) {
                        out.push((l, *style));
                    }
                }
            }
            let h: f32 = out.iter().enumerate().map(|(i, (_, s))| size(*s) * 1.4 + if *s == Style::Head && i > 0 { 8.0 } else { 0.0 }).sum();
            d.body_h.set(h + 6.0);
            *d.wrapped.borrow_mut() = Some(out);
        }
        let wrapped = d.wrapped.borrow();
        let lines = wrapped.as_ref().unwrap();
        Launcher::clip(gfx, b, |gfx| {
            let mut y = b[1] - d.scroll;
            for (i, (l, s)) in lines.iter().enumerate() {
                if *s == Style::Head && i > 0 {
                    y += 8.0;
                }
                let h = size(*s) * 1.4;
                if y + h >= b[1] && y <= b[1] + b[3] {
                    let c = match s {
                        Style::Head => STEEL,
                        Style::Text => [0.80, 0.78, 0.76, 1.0],
                        Style::Dim => DIM,
                    };
                    ui.text(gfx, *s == Style::Head, l, b[0], y, size(*s), c);
                }
                y += h;
            }
        });
        // Scroll bar.
        let total = d.body_h.get();
        if total > b[3] {
            let bar_h = (b[3] * b[3] / total).max(24.0);
            let t = d.scroll / (total - b[3]);
            gfx.rect(b[0] + b[2] - 4.0, b[1] + t * (b[3] - bar_h), 4.0, bar_h, [1.0, 1.0, 1.0, 0.25]);
        }
    }

    fn draw_files(&self, ui: &Launcher, gfx: &mut Gfx, d: &Detail, p: &ModProfile, hot: Option<BHit>) {
        let x = BODY[0];
        let head = if p.files.len() > FILE_ROWS { format!("Files ({}, scroll for more)", p.files.len()) } else { "Files".to_owned() };
        ui.text(gfx, true, &head, x, LOWER_Y, 17.0, STEEL);
        for (i, f) in p.files.iter().enumerate() {
            let Some(r) = self.file_rect(i) else { continue };
            let picked = i == d.file;
            gfx.rect(r[0], r[1], r[2], r[3], if picked { [0.30, 0.17, 0.09, 1.0] } else if hot == Some(BHit::File(i)) { BUTTON_HOT } else { [0.12, 0.11, 0.10, 1.0] });
            if picked {
                outline(gfx, r, 1.0, RUST);
            }
            let size = gb::size_text(f.size);
            let right = if f.archived { format!("{size}  ·  old version") } else { format!("{size}  ·  {}", gb::date(f.added)) };
            let rw = ui.width(gfx, false, &right, 14.0);
            ui.text(gfx, false, &right, r[0] + r[2] - 8.0 - rw, r[1] + 6.0, 14.0, DIM);
            let label = if f.description.trim().is_empty() { f.name.clone() } else { format!("{}  —  {}", f.name, f.description.trim()) };
            let label = ui.fit(gfx, false, &label, 15.0, r[2] - rw - 24.0);
            ui.text(gfx, false, &label, r[0] + 8.0, r[1] + 5.0, 15.0, if f.flagged() { BAD } else { STEEL });
        }
        let (text, color, _) = d.verdict();
        let y = LOWER_Y + 30.0 + FILE_ROWS.min(p.files.len().max(1)) as f32 * FILE_ROW;
        if let Some(f) = ui.font(false) {
            for (k, l) in mods::wrap(gfx, f, &text, 15.0, BODY[2]).iter().take(3).enumerate() {
                ui.text(gfx, false, l, x, y + k as f32 * 20.0, 15.0, color);
            }
        }
    }

    fn draw_progress(&self, ui: &Launcher, gfx: &mut Gfx, r: &Run) {
        use std::sync::atomic::Ordering;
        let x = BODY[0];
        let title = ui.fit(gfx, true, &format!("Installing {}", r.file), 17.0, BODY[2]);
        ui.text(gfx, true, &title, x, LOWER_Y, 17.0, STEEL);
        let step = r.st.step();
        for (k, name) in install::STEPS.iter().enumerate() {
            let y = LOWER_Y + 28.0 + k as f32 * 22.0;
            let (fill, c) = if k < step {
                (ON, DIM)
            } else if k == step {
                (if (self.time * 3.0) as i64 % 2 == 0 { RUST_HI } else { RUST }, STEEL)
            } else {
                (OFF, FAINT)
            };
            gfx.rect(x + 2.0, y + 5.0, 12.0, 12.0, fill);
            ui.text(gfx, k == step, name, x + 24.0, y, 15.0, c);
        }
        let bar = [x, LOWER_Y + 144.0, BODY[2], 14.0];
        gfx.rect(bar[0], bar[1], bar[2], bar[3], [0.15, 0.13, 0.12, 1.0]);
        gfx.rect(bar[0], bar[1], bar[2] * r.st.fraction(), bar[3], RUST_HI);
        let detail = match step {
            0 => {
                let (b, t) = (r.st.bytes.load(Ordering::Relaxed), r.st.bytes_total.load(Ordering::Relaxed));
                let waited = self.time - r.started;
                if b == 0 && waited >= 1.0 {
                    // GameBanana's file servers sometimes take a while to
                    // answer (a cache still fetching the file, say).
                    format!("Waiting for GameBanana's file server…  {}", clock(waited))
                } else {
                let mut s = format!("{} of {}", gb::size_text(b), gb::size_text(t));
                if r.speed > 1.0 {
                    s.push_str(&format!("  ·  {}/s", gb::size_text(r.speed as u64)));
                    if t > b {
                        s.push_str(&format!("  ·  {} left", clock((t - b) as f32 / r.speed)));
                    }
                }
                s
                }
            }
            1 => {
                let (n, t) = (r.st.entries.load(Ordering::Relaxed), r.st.entries_total.load(Ordering::Relaxed));
                if t > 0 {
                    format!("{n} of {t} files")
                } else {
                    format!("{n} files")
                }
            }
            3 => {
                let l = r.st.convert.label();
                if l.is_empty() {
                    r.st.note()
                } else {
                    format!("{}: {l}", r.st.note())
                }
            }
            2 => "Finding the mod folder and checking for programs…".into(),
            _ => "Moving it into the mods folder and deleting the download…".into(),
        };
        let detail = ui.fit(gfx, false, &detail, 14.0, BODY[2]);
        ui.text(gfx, false, &detail, x, LOWER_Y + 164.0, 14.0, DIM);
    }

    fn draw_done(&self, ui: &Launcher, gfx: &mut Gfx, done: &Done, hot: Option<BHit>) {
        let x = BODY[0];
        let mut y = LOWER_Y;
        let para = |ui: &Launcher, gfx: &mut Gfx, y: &mut f32, s: &str, c: Color, bold: bool, max: usize| {
            if let Some(f) = ui.font(bold) {
                for l in mods::wrap(gfx, f, s, if bold { 18.0 } else { 15.0 }, BODY[2]).iter().take(max) {
                    ui.text(gfx, bold, l, x, *y, if bold { 18.0 } else { 15.0 }, c);
                    *y += if bold { 26.0 } else { 20.0 };
                }
            }
        };
        match done {
            Done::Installed { folders, skipped, notes } => {
                para(ui, gfx, &mut y, "Installed!", GOOD, true, 1);
                let names: Vec<String> = folders.iter().map(|f| format!("\"{f}\"")).collect();
                para(ui, gfx, &mut y, &format!("Added to your mods as {} and switched on. Press PLAY to try it.", names.join(", ")), STEEL, false, 3);
                if *skipped > 0 {
                    para(ui, gfx, &mut y, &format!("{skipped} file{} left out (programs or unsafe names); mods never need them.", if *skipped == 1 { " was" } else { "s were" }), DIM, false, 2);
                }
                for n in notes.iter().take(2) {
                    para(ui, gfx, &mut y, n, DIM, false, 3);
                }
            }
            Done::NotAMod { verdict, links } => {
                para(ui, gfx, &mut y, "Nothing to install", WARN, true, 1);
                para(ui, gfx, &mut y, &format!("{}.", verdict.summary()), STEEL, false, 2);
                y = y.max(LOWER_Y + 70.0);
                if links.is_empty() {
                    para(ui, gfx, &mut y, "RM Engine only installs files hosted on GameBanana. The mod's page may say where to get it.", DIM, false, 2);
                } else {
                    for (k, link) in links.iter().take(3).enumerate() {
                        let r = Self::link_rect(k);
                        let l = ui.fit(gfx, false, link, 14.0, BODY[2] - 84.0);
                        ui.text(gfx, false, &l, x, r[1] + 3.0, 14.0, [0.70, 0.80, 1.0, 1.0]);
                        ui.button(gfx, r, "Copy", 14.0, hot == Some(BHit::CopyLink(k)), false);
                    }
                    y = LOWER_Y + 92.0 + links.len().min(3) as f32 * 26.0 + 4.0;
                    para(ui, gfx, &mut y, "RM Engine only installs files hosted on GameBanana; download these yourself if you trust them.", DIM, false, 2);
                }
            }
            Done::Failed(e) => {
                para(ui, gfx, &mut y, "Install failed", BAD, true, 1);
                para(ui, gfx, &mut y, e, STEEL, false, 5);
                para(ui, gfx, &mut y, "Nothing was added to your mods folder.", DIM, false, 1);
            }
        }
    }
}

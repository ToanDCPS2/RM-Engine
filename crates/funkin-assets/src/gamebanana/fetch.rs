//! Downloading a mod's file: resumable (`Range`), stoppable, and checked
//! against the size and MD5 GameBanana lists for it.
//!
//! GameBanana's file servers cap each connection at about 3 MB/s, so a file
//! of a few MB or more is fetched in chunks over [`CONNECTIONS`] connections
//! at once (measured: 2.9 MB/s on one, 7.7 MB/s on four). Some connections
//! to the same server crawl (0.1 MB/s) while others are fast, so once every
//! chunk is being fetched, an idle connection also takes on one still in
//! progress and whichever finishes first wins. The MD5 is worked out as the
//! chunks arrive, in order, so there's no second pass at the end.

use std::fs;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;

use md5::{Digest, Md5};

use super::{agent, net_error, GbError, GbFile};

/// Downloads bigger than this are refused.
pub const MAX_DOWNLOAD: u64 = 4 << 30;

/// Connections per download. More is faster still, but this is a free host:
/// four gets most of the gain.
pub const CONNECTIONS: usize = 4;

/// Files smaller than this come over one connection.
const PARALLEL_MIN: u64 = 4 << 20;

/// Tries per chunk before the download fails.
const TRIES: usize = 3;

#[derive(Debug)]
pub enum FetchError {
    Net(GbError),
    Io(String),
    /// The size or checksum didn't match (deleted; try again).
    Damaged,
    Cancelled,
    TooBig(u64),
}

impl std::fmt::Display for FetchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FetchError::Net(e) => write!(f, "{e}"),
            FetchError::Io(e) => write!(f, "Couldn't save the download: {e}"),
            FetchError::Damaged => write!(f, "The download arrived damaged (its checksum didn't match)"),
            FetchError::Cancelled => write!(f, "Cancelled"),
            FetchError::TooBig(n) => write!(f, "The file is {}, more than the {} limit", super::size_text(*n), super::size_text(MAX_DOWNLOAD)),
        }
    }
}

fn io_err(p: &Path) -> impl FnOnce(io::Error) -> FetchError + '_ {
    move |e| FetchError::Io(format!("{}: {e}", p.display()))
}

/// The MD5 of a file, as lowercase hex.
pub fn md5_file(path: &Path) -> io::Result<String> {
    let mut f = fs::File::open(path)?;
    let mut h = Md5::new();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex(h))
}

fn hex(h: Md5) -> String {
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn offline(e: impl std::fmt::Display) -> FetchError {
    FetchError::Net(GbError::Offline(e.to_string()))
}

/// Download `file` to `dest`. A `<dest>.part` left by an earlier try is
/// continued. `done` counts the bytes there so far (for a progress bar).
pub fn download(file: &GbFile, dest: &Path, done: &AtomicU64, abort: &AtomicBool) -> Result<(), FetchError> {
    if file.size > MAX_DOWNLOAD {
        return Err(FetchError::TooBig(file.size));
    }
    if let Some(dir) = dest.parent() {
        fs::create_dir_all(dir).map_err(io_err(dir))?;
    }
    let part = dest.with_extension("part");
    let chunks = dest.with_extension("chunks");
    // MediaFire and Google Drive: ask for the file's address first.
    let (url, size) = super::offsite::direct(file).map_err(FetchError::Net)?;
    if size > MAX_DOWNLOAD {
        return Err(FetchError::TooBig(size));
    }
    let digest = fetch(&url, size, &part, &chunks, done, abort, true)?;
    let len = fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
    let ok_size = size == 0 || len == size;
    let ok_sum = file.md5.len() != 32 || digest == file.md5;
    let _ = fs::remove_file(&chunks);
    if !(ok_size && ok_sum) {
        let _ = fs::remove_file(&part);
        return Err(FetchError::Damaged);
    }
    fs::rename(&part, dest).map_err(io_err(dest))
}

/// Files of a shared folder fetched at once.
const FOLDER_CONNECTIONS: usize = 6;

/// Run `f` on every item, a few at a time; the results in order, or the
/// first failure.
pub(super) fn spread<T: Sync, R: Send>(items: &[T], abort: &AtomicBool, f: impl Fn(&T) -> Result<R, FetchError> + Sync) -> Result<Vec<R>, FetchError> {
    let next = AtomicUsize::new(0);
    let failed: Mutex<Option<FetchError>> = Mutex::new(None);
    let out: Vec<Mutex<Option<R>>> = items.iter().map(|_| Mutex::new(None)).collect();
    std::thread::scope(|sc| {
        for _ in 0..FOLDER_CONNECTIONS.min(items.len()) {
            sc.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= items.len() || abort.load(Ordering::Relaxed) || failed.lock().unwrap().is_some() {
                    return;
                }
                match f(&items[i]) {
                    Ok(r) => *out[i].lock().unwrap() = Some(r),
                    Err(e) => {
                        failed.lock().unwrap().get_or_insert(e);
                        return;
                    }
                }
            });
        }
    });
    if abort.load(Ordering::Relaxed) {
        return Err(FetchError::Cancelled);
    }
    if let Some(e) = failed.into_inner().unwrap() {
        return Err(e);
    }
    Ok(out.into_iter().filter_map(|m| m.into_inner().unwrap()).collect())
}

/// Ask again, after a longer and longer wait, when the site is busy or the
/// connection drops.
pub(super) fn patiently<R>(abort: &AtomicBool, mut ask: impl FnMut() -> Result<R, GbError>) -> Result<R, FetchError> {
    let mut wait = 1u64;
    loop {
        match ask() {
            Ok(r) => return Ok(r),
            Err(e) if wait > 8 => return Err(FetchError::Net(e)),
            Err(_) => {}
        }
        for _ in 0..wait * 10 {
            if abort.load(Ordering::Relaxed) {
                return Err(FetchError::Cancelled);
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        wait *= 2;
    }
}

/// Download a shared folder's files into `dir` (numbered; the paths come
/// back beside them). Programs aren't fetched: they're returned as skipped.
/// `count` counts the files done, `done` their bytes.
#[allow(clippy::type_complexity)]
pub fn download_all(files: Vec<(String, GbFile)>, dir: &Path, count: &AtomicU64, done: &AtomicU64, abort: &AtomicBool) -> Result<(Vec<(String, std::path::PathBuf)>, Vec<String>), FetchError> {
    fs::create_dir_all(dir).map_err(io_err(dir))?;
    let (programs, files): (Vec<_>, Vec<_>) = files.into_iter().filter(|(p, _)| !super::archive::is_junk(p)).partition(|(p, _)| super::archive::is_executable_name(p));
    let numbered: Vec<(usize, &(String, GbFile))> = files.iter().enumerate().collect();
    let got = spread(&numbered, abort, |(i, (path, file))| {
        let to = dir.join(i.to_string());
        let mut attempt = || {
            let (url, size) = super::offsite::address(file)?;
            save(&url, size, &to, done, abort)
        };
        patiently(abort, &mut attempt).map_err(|e| match e {
            FetchError::Net(e) => FetchError::Net(GbError::Host(format!("{path}: {e}"))),
            e => e,
        })?;
        if done.load(Ordering::Relaxed) > MAX_DOWNLOAD {
            return Err(FetchError::TooBig(done.load(Ordering::Relaxed)));
        }
        count.fetch_add(1, Ordering::Relaxed);
        Ok((path.clone(), to))
    })?;
    Ok((got, programs.into_iter().map(|(p, _)| format!("{p} (program)")).collect()))
}

/// One small file, over one connection. Its bytes are taken off `done`
/// again if it fails.
fn save(url: &str, size: u64, to: &Path, done: &AtomicU64, abort: &AtomicBool) -> Result<(), GbError> {
    let mut resp = agent().get(url).call().map_err(net_error)?;
    let header = |n: &str| resp.headers().get(n).and_then(|v| v.to_str().ok()).unwrap_or("").to_owned();
    if header("content-disposition").is_empty() && header("content-type").starts_with("text/html") {
        return Err(GbError::Host("the site gave a page instead of the file: it's private, or over its daily download limit".into()));
    }
    let size = if size > 0 { size } else { header("content-length").parse().unwrap_or(0) };
    let mut mine = 0u64;
    let mut copy = || -> Result<(), GbError> {
        let disk = |e: io::Error| GbError::Host(format!("couldn't save it ({e})"));
        let mut f = fs::File::create(to).map_err(disk)?;
        let mut body = resp.body_mut().as_reader();
        let mut buf = vec![0u8; 64 * 1024];
        while !abort.load(Ordering::Relaxed) && done.load(Ordering::Relaxed) <= MAX_DOWNLOAD {
            match body.read(&mut buf) {
                Ok(0) if size > 0 && mine != size => return Err(GbError::Offline("the connection closed early".into())),
                Ok(0) => break,
                Ok(n) => {
                    f.write_all(&buf[..n]).map_err(disk)?;
                    mine += n as u64;
                    done.fetch_add(n as u64, Ordering::Relaxed);
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(GbError::Offline(e.to_string())),
            }
        }
        Ok(())
    };
    let r = copy();
    if r.is_err() {
        done.fetch_sub(mine, Ordering::Relaxed);
    }
    r
}

/// How a file of `total` bytes is cut into chunks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Plan {
    total: u64,
    chunk: u64,
    n: usize,
}

impl Plan {
    fn new(total: u64) -> Plan {
        let chunk = chunk_size(total);
        Plan { total, chunk, n: total.div_ceil(chunk).max(1) as usize }
    }
    fn start(&self, i: usize) -> u64 {
        i as u64 * self.chunk
    }
    fn len(&self, i: usize) -> u64 {
        self.chunk.min(self.total - self.start(i))
    }
}

/// `bytes 100-199/1234` → (100, Some(1234)).
fn content_range(v: &str) -> Option<(u64, Option<u64>)> {
    let (range, total) = v.strip_prefix("bytes ")?.split_once('/')?;
    let start = range.split_once('-')?.0.trim().parse().ok()?;
    Some((start, total.trim().parse().ok()))
}

/// What the download's threads share.
struct Shared<'a> {
    /// The file server's own address (after GameBanana's redirects), so
    /// chunk requests don't go through them again.
    url: String,
    part: &'a Path,
    plan: Plan,
    /// On disk.
    finished: Vec<AtomicBool>,
    /// Someone is fetching it (or it's on disk).
    claimed: Vec<AtomicBool>,
    /// How many connections are fetching it now (two in the end game).
    fetchers: Vec<AtomicUsize>,
    /// The furthest any of them has got into it: progress counts only
    /// bytes past this, so two fetching the same chunk count it once.
    got: Vec<AtomicU64>,
    record: Mutex<fs::File>,
    hasher: Mutex<Hasher>,
    done: &'a AtomicU64,
    abort: &'a AtomicBool,
    failed: AtomicBool,
    error: Mutex<Option<FetchError>>,
}

impl Shared<'_> {
    fn claim(&self, i: usize) -> bool {
        self.claimed[i].compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire).is_ok()
    }

    /// Mark chunk `i` on disk (once, whoever gets there first).
    fn complete(&self, i: usize) -> Result<(), FetchError> {
        if self.finished[i].swap(true, Ordering::AcqRel) {
            return Ok(());
        }
        let _ = writeln!(self.record.lock().unwrap(), "{i}");
        self.hasher.lock().unwrap().advance(&self.finished, self.plan.chunk, self.plan.total).map_err(io_err(self.part))
    }

    fn fail(&self, e: FetchError) {
        if !matches!(e, FetchError::Cancelled) {
            self.error.lock().unwrap().get_or_insert(e);
        }
        self.failed.store(true, Ordering::Relaxed);
    }

    fn stopped(&self) -> bool {
        self.failed.load(Ordering::Relaxed) || self.abort.load(Ordering::Relaxed)
    }

    /// Copy chunk `i` from `reader` (positioned at its start) into the
    /// `.part`. True when this connection got all of it; false when another
    /// finished it first.
    fn copy(&self, reader: &mut dyn Read, f: &mut fs::File, i: usize) -> Result<bool, FetchError> {
        let (at, len) = (self.plan.start(i), self.plan.len(i));
        f.seek(SeekFrom::Start(at)).map_err(io_err(self.part))?;
        let mut buf = vec![0u8; 128 * 1024];
        let mut mine = 0u64;
        while mine < len {
            if self.abort.load(Ordering::Relaxed) {
                return Err(FetchError::Cancelled);
            }
            if self.finished[i].load(Ordering::Acquire) {
                return Ok(false);
            }
            let want = (len - mine).min(buf.len() as u64) as usize;
            let n = match reader.read(&mut buf[..want]) {
                Ok(0) => return Err(offline("the connection closed early")),
                Ok(n) => n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(offline(e)),
            };
            // (Two connections on one chunk write the same bytes.)
            f.write_all(&buf[..n]).map_err(io_err(self.part))?;
            mine += n as u64;
            let before = self.got[i].fetch_max(mine, Ordering::AcqRel);
            if mine > before {
                self.done.fetch_add(mine - before, Ordering::Relaxed);
            }
        }
        Ok(true)
    }

    /// Run `fetch` as one of the connections on chunk `i`; on success, mark
    /// it done. When the last connection on it fails, it's free again.
    fn work(&self, i: usize, fetch: impl FnOnce() -> Result<bool, FetchError>) -> Result<bool, FetchError> {
        self.fetchers[i].fetch_add(1, Ordering::AcqRel);
        let r = fetch();
        let left = self.fetchers[i].fetch_sub(1, Ordering::AcqRel) - 1;
        match r {
            Ok(true) => self.complete(i).map(|()| true),
            Ok(false) => Ok(false),
            Err(e) => {
                if left == 0 && !self.finished[i].load(Ordering::Acquire) {
                    self.claimed[i].store(false, Ordering::Release);
                }
                Err(e)
            }
        }
    }

    /// The first connection: keep reading chunk after chunk from where it
    /// started, until it reaches one someone else has.
    fn front(&self, reader: &mut dyn Read, mut i: usize) -> Result<(), FetchError> {
        let mut f = fs::OpenOptions::new().write(true).open(self.part).map_err(io_err(self.part))?;
        while i < self.plan.n && !self.stopped() && self.claim(i) {
            if !self.work(i, || self.copy(reader, &mut f, i))? {
                // Another connection finished it: this stream is mid-chunk.
                return Ok(());
            }
            i += 1;
        }
        Ok(())
    }

    /// The next chunk for a helper: the last one nobody has; or, in the end
    /// game, the one in progress with the least done that only one
    /// connection is on.
    fn next_job(&self) -> Option<usize> {
        if let Some(i) = (0..self.plan.n).rev().find(|&i| self.claim(i)) {
            return Some(i);
        }
        let i = (0..self.plan.n)
            .filter(|&i| !self.finished[i].load(Ordering::Acquire) && self.fetchers[i].load(Ordering::Acquire) == 1)
            .min_by_key(|&i| self.got[i].load(Ordering::Relaxed))?;
        Some(i)
    }

    /// A helper connection: take a chunk, fetch it, and again, until none
    /// are left.
    fn helper(&self) {
        while !self.stopped() {
            let Some(i) = self.next_job() else { return };
            let mut result = Err(FetchError::Cancelled);
            for _ in 0..TRIES {
                result = self.work(i, || self.fetch_chunk(i));
                if matches!(result, Ok(_) | Err(FetchError::Cancelled) | Err(FetchError::Io(_))) || self.finished[i].load(Ordering::Acquire) {
                    break;
                }
            }
            if let Err(e) = result {
                // Fine if another connection got it after all.
                if self.finished[i].load(Ordering::Acquire) {
                    continue;
                }
                if self.fetchers[i].load(Ordering::Acquire) > 0 && !matches!(e, FetchError::Io(_)) {
                    // Someone else is still on it: leave it to them.
                    return;
                }
                self.fail(e);
                return;
            }
        }
    }

    fn fetch_chunk(&self, i: usize) -> Result<bool, FetchError> {
        let (start, len) = (self.plan.start(i), self.plan.len(i));
        let mut resp = agent().get(&self.url).header("Range", &format!("bytes={start}-{}", start + len - 1)).call().map_err(|e| FetchError::Net(net_error(e)))?;
        let at = resp.headers().get("content-range").and_then(|v| v.to_str().ok()).and_then(content_range).map(|r| r.0);
        if resp.status().as_u16() != 206 || at != Some(start) {
            return Err(FetchError::Net(GbError::Bad(format!("the file server didn't send bytes {start}- (HTTP {})", resp.status().as_u16()))));
        }
        let mut f = fs::OpenOptions::new().write(true).open(self.part).map_err(io_err(self.part))?;
        let mut reader = resp.body_mut().with_config().limit(len + 1).reader();
        self.copy(&mut reader, &mut f, i)
    }
}

/// Fetch the file into `part`, returning its MD5. The first request asks
/// for everything still missing and starts saving at once; if the file is
/// big, helper connections fetch chunks from the end while it streams from
/// the start. `size_hint` is GameBanana's size for the file (0: unknown).
fn fetch(url: &str, size_hint: u64, part: &Path, chunks: &Path, done: &AtomicU64, abort: &AtomicBool, first_try: bool) -> Result<String, FetchError> {
    let mut plan = (size_hint > 0).then(|| Plan::new(size_hint));
    let mut earlier = plan.map(|p| finished_chunks(p.total, p.chunk, p.n, part, chunks)).unwrap_or_default();
    let mut first = earlier.iter().position(|d| !d).unwrap_or(earlier.len());
    if plan.is_some() && first == earlier.len() && fs::metadata(part).is_ok_and(|m| m.len() == size_hint) {
        done.store(size_hint, Ordering::Relaxed);
        return md5_file(part).map_err(io_err(part));
    }
    let start = plan.map_or(0, |p| p.start(first));
    // GameBanana's redirect goes to one of many servers, and now and then
    // one never answers: try again (it'll likely be another).
    let mut tries = 0;
    let mut resp = loop {
        match agent().get(url).header("Range", &format!("bytes={start}-")).call() {
            Ok(r) => break r,
            Err(e) => {
                let e = net_error(e);
                tries += 1;
                if tries >= TRIES || !matches!(e, GbError::Offline(_) | GbError::Busy(_)) || abort.load(Ordering::Relaxed) {
                    return Err(FetchError::Net(e));
                }
                log::warn!("gamebanana: download request failed ({e}); trying again");
            }
        }
    };
    let file_url = {
        use ureq::ResponseExt;
        resp.get_uri().to_string()
    };
    let header = |name: &str| resp.headers().get(name).and_then(|v| v.to_str().ok()).map(str::to_owned);
    if header("content-type").is_some_and(|t| t.starts_with("text/html")) {
        return Err(FetchError::Net(GbError::Bad("a web page came back instead of the file".into())));
    }
    let ranged = resp.status().as_u16() == 206;
    let (from, total) = if ranged {
        header("content-range").as_deref().and_then(content_range).unwrap_or((u64::MAX, None))
    } else {
        (0, header("content-length").and_then(|l| l.parse().ok()))
    };
    let Some(total) = total.or((size_hint > 0).then_some(size_hint)) else {
        return Err(FetchError::Net(GbError::Bad("the file server didn't say how big the file is".into())));
    };
    if total > MAX_DOWNLOAD {
        return Err(FetchError::TooBig(total));
    }
    if size_hint > 0 && total.abs_diff(size_hint) > 16 {
        log::warn!("gamebanana: the file is {total} bytes, the site says {size_hint}");
    }
    if ranged && (from != start || plan.is_some_and(|p| p.total != total)) {
        // The earlier try's record doesn't fit this file: start over.
        drop(resp);
        let _ = fs::remove_file(part);
        let _ = fs::remove_file(chunks);
        if !first_try {
            return Err(FetchError::Net(GbError::Bad("the file server sent the wrong part of the file".into())));
        }
        return fetch(url, total, part, chunks, done, abort, false);
    }
    if !ranged || plan.is_none() {
        // From the top (the server ignores ranges, or the size was unknown).
        plan = Some(Plan::new(total));
        earlier = vec![false; plan.unwrap().n];
        first = 0;
    }
    let plan = plan.unwrap();
    let out = fs::OpenOptions::new().create(true).truncate(false).read(true).write(true).open(part).map_err(io_err(part))?;
    out.set_len(total).map_err(io_err(part))?;
    let mut record = fs::File::create(chunks).map_err(io_err(chunks))?;
    let mut text = format!("{} {}\n", plan.total, plan.chunk);
    for (i, _) in earlier.iter().enumerate().filter(|(_, d)| **d) {
        text.push_str(&format!("{i}\n"));
    }
    record.write_all(text.as_bytes()).map_err(io_err(chunks))?;
    done.store(earlier.iter().enumerate().filter(|(_, d)| **d).map(|(i, _)| plan.len(i)).sum(), Ordering::Relaxed);
    let sh = Shared {
        url: file_url,
        part,
        plan,
        finished: earlier.iter().map(|&d| AtomicBool::new(d)).collect(),
        claimed: earlier.iter().map(|&d| AtomicBool::new(d)).collect(),
        fetchers: earlier.iter().map(|_| AtomicUsize::new(0)).collect(),
        got: earlier.iter().map(|_| AtomicU64::new(0)).collect(),
        record: Mutex::new(record),
        hasher: Mutex::new(Hasher { next: 0, md5: Md5::new(), file: out, buf: vec![0u8; 256 * 1024] }),
        done,
        abort,
        failed: AtomicBool::new(false),
        error: Mutex::new(None),
    };
    sh.hasher.lock().unwrap().advance(&sh.finished, plan.chunk, plan.total).map_err(io_err(part))?;
    let helpers = if ranged && total >= PARALLEL_MIN { (CONNECTIONS - 1).min(plan.n.saturating_sub(first + 1)) } else { 0 };
    std::thread::scope(|s| {
        for _ in 0..helpers {
            s.spawn(|| sh.helper());
        }
        let mut reader = resp.body_mut().with_config().limit(MAX_DOWNLOAD).reader();
        match sh.front(&mut reader, first) {
            Ok(()) => {}
            // With ranges, what it didn't get is fetched again in pieces.
            Err(e) if ranged && !matches!(e, FetchError::Cancelled | FetchError::Io(_)) => log::warn!("gamebanana: download stream broke ({e}); continuing in pieces"),
            Err(e) => sh.fail(e),
        }
        drop(reader);
        if ranged {
            // Anything left (the stream broke, or a helper's chunk failed
            // over to it): this thread helps too.
            sh.helper();
        }
    });
    if abort.load(Ordering::Relaxed) {
        return Err(FetchError::Cancelled);
    }
    if let Some(e) = sh.error.into_inner().unwrap() {
        return Err(e);
    }
    let h = sh.hasher.into_inner().unwrap();
    if h.next != plan.n {
        return Err(FetchError::Damaged);
    }
    Ok(hex(h.md5))
}

/// The chunk size for a file of `total` bytes: about two chunks per
/// connection, so there are few requests (each one waits on the server)
/// but no connection is left with a long tail.
fn chunk_size(total: u64) -> u64 {
    (total / (CONNECTIONS as u64 * 2)).clamp(1 << 20, 64 << 20)
}

/// Which chunks an earlier try finished: from `.chunks` ("total chunk"
/// then one finished index per line), or, from a one-connection try, the
/// whole chunks at the start of the `.part`.
fn finished_chunks(total: u64, chunk: u64, n: usize, part: &Path, chunks: &Path) -> Vec<bool> {
    let mut done = vec![false; n];
    match fs::read_to_string(chunks) {
        Ok(text) => {
            let mut lines = text.lines();
            if lines.next() == Some(format!("{total} {chunk}").as_str()) {
                for i in lines.filter_map(|l| l.trim().parse::<usize>().ok()) {
                    if i < n {
                        done[i] = true;
                    }
                }
            }
        }
        Err(_) => {
            let len = fs::metadata(part).map(|m| m.len()).unwrap_or(0);
            if len <= total {
                for (i, d) in done.iter_mut().enumerate() {
                    *d = (i as u64 + 1) * chunk <= len;
                }
            }
        }
    }
    done
}

/// The MD5 so far: chunks are hashed in order, each as soon as it and all
/// before it are on disk (read back while still in the disk cache).
struct Hasher {
    next: usize,
    md5: Md5,
    file: fs::File,
    buf: Vec<u8>,
}

impl Hasher {
    fn advance(&mut self, finished: &[AtomicBool], chunk: u64, total: u64) -> io::Result<()> {
        while self.next < finished.len() && finished[self.next].load(Ordering::Acquire) {
            let start = self.next as u64 * chunk;
            let mut left = chunk.min(total - start);
            self.file.seek(SeekFrom::Start(start))?;
            while left > 0 {
                let want = left.min(self.buf.len() as u64) as usize;
                self.file.read_exact(&mut self.buf[..want])?;
                self.md5.update(&self.buf[..want]);
                left -= want as u64;
            }
            self.next += 1;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunks() {
        assert_eq!(chunk_size(5 << 20), 1 << 20);
        assert_eq!(chunk_size(160 << 20), 20 << 20);
        assert_eq!(chunk_size(4 << 30), 64 << 20);
        let p = Plan::new((9 << 20) + 5);
        assert_eq!((0..p.n).map(|i| p.len(i)).sum::<u64>(), p.total);
        assert_eq!(p.start(p.n - 1) + p.len(p.n - 1), p.total);
        assert_eq!(content_range("bytes 100-199/1234"), Some((100, Some(1234))));
        assert_eq!(content_range("bytes 0-0/*"), Some((0, None)));
        let dir = std::env::temp_dir().join(format!("rm-gb-chunks-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let (part, rec) = (dir.join("a.part"), dir.join("a.chunks"));
        // A one-connection leftover: whole chunks at the start count.
        fs::write(&part, vec![0u8; 5 << 20]).unwrap();
        assert_eq!(finished_chunks(9 << 20, 2 << 20, 5, &part, &rec), [true, true, false, false, false]);
        // A record wins; a record for another size is ignored.
        fs::write(&rec, format!("{} {}\n4\n1\n", 9 << 20, 2 << 20)).unwrap();
        assert_eq!(finished_chunks(9 << 20, 2 << 20, 5, &part, &rec), [false, true, false, false, true]);
        assert_eq!(finished_chunks(10 << 20, 2 << 20, 5, &part, &rec), [false; 5]);
        let _ = fs::remove_dir_all(&dir);
    }

    /// A real download from GameBanana when `RM_TEST_NET` is set: fresh,
    /// resumed from a one-connection leftover, and resumed from a record
    /// with a gap in the middle.
    #[test]
    fn real_download() {
        if std::env::var("RM_TEST_NET").is_err() {
            return;
        }
        let file = GbFile {
            id: 1247373,
            name: "turnabout_v16_42514.zip".into(),
            size: 8641026,
            md5: "b5e706f947e975cb37984d0e3e09a1db".into(),
            url: "https://gamebanana.com/dl/1247373".into(),
            ..Default::default()
        };
        let dir = std::env::temp_dir().join(format!("rm-gb-dl-{}", std::process::id()));
        let dest = dir.join("t.zip");
        let go = || {
            let done = AtomicU64::new(0);
            let t = std::time::Instant::now();
            download(&file, &dest, &done, &AtomicBool::new(false)).unwrap();
            assert_eq!(done.load(Ordering::Relaxed), file.size);
            assert_eq!(md5_file(&dest).unwrap(), file.md5);
            eprintln!("{:.2} MB/s", file.size as f64 / t.elapsed().as_secs_f64() / 1e6);
        };
        go();
        let bytes = fs::read(&dest).unwrap();
        fs::remove_file(&dest).unwrap();
        fs::write(dest.with_extension("part"), &bytes[..3 << 20]).unwrap();
        go();
        fs::remove_file(&dest).unwrap();
        let plan = Plan::new(file.size);
        let mut part = bytes.clone();
        part[plan.start(2) as usize..plan.start(5) as usize].fill(0);
        fs::write(dest.with_extension("part"), &part).unwrap();
        fs::write(dest.with_extension("chunks"), format!("{} {}\n0\n1\n5\n6\n7\n8\n", plan.total, plan.chunk)).unwrap();
        go();
        let _ = fs::remove_dir_all(&dir);
    }
}

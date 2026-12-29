//! Extracting a downloaded archive, treating everything in it as untrusted:
//!
//! - every path stays inside the destination (no absolute paths, drive
//!   letters, `..`, or names Windows can't hold);
//! - links are skipped, never followed;
//! - executables and native libraries are skipped (by extension and by their
//!   first bytes), so nothing runnable ever lands in the mods folder;
//! - the total size and the number of files are capped, counted on the data
//!   actually written, so a "zip bomb" stops early;
//! - two names that differ only in case keep the first.
//!
//! Everything is read in-process, in pure Rust: zip, 7z, RAR (1.3 to 7),
//! tar, CAB and LHA/LZH archives, and gzip, bzip2, xz, lzip and zstd streams
//! (a `.tar.gz` and the like is a stream around a tar). Multi-part and
//! password-protected archives are refused with a reason.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Zip,
    SevenZ,
    Rar,
    Tar,
    Cab,
    Lha,
    /// A compressed stream: one file, or a tar.
    Stream(Stream),
    /// An archive kind nothing here reads (its name).
    Other(&'static str),
    /// Not an archive (a text file uploaded as is, say).
    Plain,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stream {
    Gzip,
    Bzip2,
    Xz,
    Lzip,
    Zstd,
}

impl Stream {
    /// The extensions a file compressed this way ends in.
    fn extensions(self) -> &'static [&'static str] {
        match self {
            Stream::Gzip => &[".gz", ".gzip"],
            Stream::Bzip2 => &[".bz2", ".bzip2"],
            Stream::Xz => &[".xz"],
            Stream::Lzip => &[".lz"],
            Stream::Zstd => &[".zst", ".zstd"],
        }
    }

    /// A decompressing reader over `r`.
    fn open<'a>(self, r: impl Read + 'a) -> io::Result<Box<dyn Read + 'a>> {
        Ok(match self {
            Stream::Gzip => Box::new(flate2::read::MultiGzDecoder::new(r)),
            Stream::Bzip2 => Box::new(bzip2::read::MultiBzDecoder::new(r)),
            Stream::Xz => Box::new(lzma_rust2::XzReader::new(r, true)),
            Stream::Lzip => Box::new(lzma_rust2::LzipReader::new(r)),
            Stream::Zstd => Box::new(zstd::stream::read::Decoder::new(r)?),
        })
    }
}

/// Does this 512-byte block start a tar archive?
fn is_tar(h: &[u8]) -> bool {
    h.len() >= 512 && &h[257..262] == b"ustar"
}

/// What a file is, from its first bytes.
pub fn sniff(path: &Path) -> io::Result<Format> {
    let mut head = [0u8; 512];
    let mut f = fs::File::open(path)?;
    let mut n = 0;
    while n < head.len() {
        match f.read(&mut head[n..])? {
            0 => break,
            k => n += k,
        }
    }
    Ok(sniff_bytes(&head[..n]))
}

fn sniff_bytes(h: &[u8]) -> Format {
    if h.starts_with(b"PK\x03\x04") || h.starts_with(b"PK\x05\x06") || h.starts_with(b"PK\x07\x08") {
        Format::Zip
    } else if h.starts_with(&[b'7', b'z', 0xBC, 0xAF, 0x27, 0x1C]) {
        Format::SevenZ
    } else if h.starts_with(b"Rar!\x1A\x07") || h.starts_with(b"RE~^") {
        Format::Rar
    } else if h.starts_with(b"MSCF\0\0\0\0") {
        Format::Cab
    } else if h.len() >= 7 && h[2] == b'-' && h[6] == b'-' && matches!(&h[3..5], b"lh" | b"lz" | b"pm") {
        Format::Lha
    } else if h.starts_with(&[0x1F, 0x8B]) {
        Format::Stream(Stream::Gzip)
    } else if h.starts_with(b"BZh") && h.get(3).is_some_and(|c| (b'1'..=b'9').contains(c)) {
        Format::Stream(Stream::Bzip2)
    } else if h.starts_with(&[0xFD, b'7', b'z', b'X', b'Z', 0]) {
        Format::Stream(Stream::Xz)
    } else if h.starts_with(b"LZIP") {
        Format::Stream(Stream::Lzip)
    } else if h.starts_with(&[0x28, 0xB5, 0x2F, 0xFD]) {
        Format::Stream(Stream::Zstd)
    } else if is_tar(h) {
        Format::Tar
    } else if h.len() >= 14 && &h[7..14] == b"**ACE**" {
        Format::Other("ACE")
    } else if h.starts_with(&[0x60, 0xEA]) {
        Format::Other("ARJ")
    } else if h.starts_with(b"ZOO ") {
        Format::Other("ZOO")
    } else {
        Format::Plain
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub max_total: u64,
    pub max_entries: usize,
}

impl Limits {
    /// For an archive of `size` bytes: at most 20× its size (at least
    /// 1 GB), never more than 16 GB; at most 200,000 files.
    pub fn for_archive(size: u64) -> Limits {
        Limits { max_total: size.saturating_mul(20).clamp(1 << 30, 16 << 30), max_entries: 200_000 }
    }
}

#[derive(Debug)]
pub enum ArchiveError {
    /// An archive kind nothing here reads.
    Unsupported(&'static str),
    /// One part of an archive split into several files.
    Parts,
    Encrypted,
    TooBig(u64),
    TooMany(usize),
    Corrupt(String),
    Io(String),
    Cancelled,
}

impl std::fmt::Display for ArchiveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ArchiveError::Unsupported(kind) => write!(f, "This is an {kind} archive, which RM Engine can't open"),
            ArchiveError::Parts => write!(f, "The archive is split into several parts, which RM Engine can't join"),
            ArchiveError::Encrypted => write!(f, "The archive is password-protected"),
            ArchiveError::TooBig(n) => write!(f, "The archive unpacks to more than {} (stopped)", super::size_text(*n)),
            ArchiveError::TooMany(n) => write!(f, "The archive has more than {n} files (stopped)"),
            ArchiveError::Corrupt(e) => write!(f, "The archive is damaged or unreadable ({e})"),
            ArchiveError::Io(e) => write!(f, "Couldn't write the files: {e}"),
            ArchiveError::Cancelled => write!(f, "Cancelled"),
        }
    }
}

/// What came out.
#[derive(Debug, Default, Clone)]
pub struct Extracted {
    /// Every file entry's (cleaned) path and size, skipped ones included:
    /// what [`super::classify`] reads.
    pub entries: Vec<(String, u64)>,
    /// Entries not written, with why.
    pub skipped: Vec<String>,
    /// Bytes written.
    pub written: u64,
}

/// Extensions that are programs or native code.
const EXECUTABLE: &[&str] = &[
    "exe", "dll", "so", "dylib", "ndll", "bat", "cmd", "ps1", "psm1", "sh", "bash", "command", "vbs", "vbe", "js", "jse", "wsf", "wsh", "jar", "msi", "msp",
    "apk", "ipa", "lnk", "scr", "com", "pif", "reg", "cpl", "hta", "app", "desktop", "appimage", "run", "bin", "elf", "out", "sys", "drv", "ocx", "inf",
];

/// Is this name a program, a library or a launcher of one?
pub fn is_executable_name(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase();
    if path.to_ascii_lowercase().split('/').any(|c| c.ends_with(".app")) {
        return true;
    }
    match name.rsplit_once('.') {
        Some((_, ext)) => EXECUTABLE.contains(&ext),
        None => false,
    }
}

/// Do these first bytes start a Windows, Linux or macOS program?
pub fn is_executable_magic(head: &[u8]) -> bool {
    head.starts_with(b"MZ")
        || head.starts_with(b"\x7fELF")
        || head.starts_with(&[0xFE, 0xED, 0xFA, 0xCE])
        || head.starts_with(&[0xFE, 0xED, 0xFA, 0xCF])
        || head.starts_with(&[0xCE, 0xFA, 0xED, 0xFE])
        || head.starts_with(&[0xCF, 0xFA, 0xED, 0xFE])
}

const RESERVED: &[&str] = &["con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8", "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9"];

/// A safe relative path for an archive entry name, `/`-separated, or `None`
/// to skip it.
pub fn clean_path(name: &str) -> Option<String> {
    let name = name.replace('\\', "/");
    let mut parts = Vec::new();
    for c in name.split('/') {
        if c.is_empty() || c == "." {
            continue;
        }
        if c == ".." {
            return None;
        }
        if c.chars().any(|ch| ch.is_control() || "<>:\"|?*".contains(ch)) {
            return None;
        }
        let c = c.trim_end_matches(['.', ' ']);
        if c.is_empty() {
            return None;
        }
        let stem = c.split('.').next().unwrap_or(c).trim_end().to_ascii_lowercase();
        if RESERVED.contains(&stem.as_str()) {
            return None;
        }
        parts.push(c.to_owned());
    }
    if parts.is_empty() || parts.join("/").len() > 1024 {
        return None;
    }
    Some(parts.join("/"))
}

/// Files nobody wants (macOS and Windows litter).
pub fn is_junk(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.starts_with("__macosx/") || lower.contains("/__macosx/") || lower.ends_with(".ds_store") || lower.ends_with("thumbs.db") || lower.ends_with("desktop.ini") || lower.rsplit('/').next().is_some_and(|n| n.starts_with("._"))
}

struct Sink<'a> {
    dest: &'a Path,
    limits: Limits,
    abort: &'a AtomicBool,
    done: &'a AtomicU64,
    seen: HashSet<String>,
    out: Extracted,
    count: usize,
}

impl Sink<'_> {
    /// Check one file entry: where to write it, or `None` if it's skipped
    /// (noted). Creates its folder.
    fn admit(&mut self, raw_name: &str, size: u64) -> Result<Option<(String, PathBuf)>, ArchiveError> {
        if self.abort.load(Ordering::Relaxed) {
            return Err(ArchiveError::Cancelled);
        }
        self.count += 1;
        self.done.store(self.count as u64, Ordering::Relaxed);
        if self.count > self.limits.max_entries {
            return Err(ArchiveError::TooMany(self.limits.max_entries));
        }
        let Some(rel) = clean_path(raw_name) else {
            self.out.skipped.push(format!("{raw_name} (unsafe name)"));
            return Ok(None);
        };
        self.out.entries.push((rel.clone(), size));
        if is_junk(&rel) {
            return Ok(None);
        }
        if is_executable_name(&rel) {
            self.out.skipped.push(format!("{rel} (program)"));
            return Ok(None);
        }
        if !self.seen.insert(rel.to_lowercase()) {
            self.out.skipped.push(format!("{rel} (same name as another file)"));
            return Ok(None);
        }
        let path: PathBuf = rel.split('/').fold(self.dest.to_path_buf(), |p, c| p.join(c));
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|e| ArchiveError::Io(format!("{}: {e}", dir.display())))?;
        }
        Ok(Some((rel, path)))
    }

    /// Write one file entry from `r` (or note why it's skipped). True when
    /// all of it was read and written.
    fn file(&mut self, raw_name: &str, size: u64, r: &mut dyn Read) -> Result<bool, ArchiveError> {
        let Some((rel, path)) = self.admit(raw_name, size)? else {
            return Ok(false);
        };
        // Peek at the start: a program under an innocent name stays out too.
        let mut head = vec![0u8; 64 * 1024];
        let mut filled = 0;
        while filled < head.len() {
            match r.read(&mut head[filled..]) {
                Ok(0) => break,
                Ok(n) => filled += n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(ArchiveError::Corrupt(format!("{rel}: {e}"))),
            }
        }
        if is_program(&rel, &head[..filled]) {
            self.out.skipped.push(format!("{rel} (program)"));
            return Ok(false);
        }
        let mut f = fs::File::create(&path).map_err(|e| ArchiveError::Io(format!("{}: {e}", path.display())))?;
        let add = |n: u64, s: &mut Self| -> Result<(), ArchiveError> {
            s.out.written += n;
            if s.out.written > s.limits.max_total {
                Err(ArchiveError::TooBig(s.limits.max_total))
            } else {
                Ok(())
            }
        };
        f.write_all(&head[..filled]).map_err(|e| ArchiveError::Io(format!("{}: {e}", path.display())))?;
        add(filled as u64, self)?;
        let mut buf = vec![0u8; 128 * 1024];
        loop {
            let n = match r.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(ArchiveError::Corrupt(format!("{rel}: {e}"))),
            };
            f.write_all(&buf[..n]).map_err(|e| ArchiveError::Io(format!("{}: {e}", path.display())))?;
            add(n as u64, self)?;
            if self.abort.load(Ordering::Relaxed) {
                return Err(ArchiveError::Cancelled);
            }
        }
        Ok(true)
    }

    /// Every entry of a tar archive read from `r`.
    fn tar(&mut self, r: impl Read) -> Result<(), ArchiveError> {
        let mut a = tar::Archive::new(r);
        for e in a.entries().map_err(|e| ArchiveError::Corrupt(e.to_string()))? {
            let mut e = e.map_err(|e| ArchiveError::Corrupt(e.to_string()))?;
            let name = String::from_utf8_lossy(&e.path_bytes()).into_owned();
            let kind = e.header().entry_type();
            if kind.is_dir() || kind.is_pax_global_extensions() {
                continue;
            }
            if kind.is_symlink() || kind.is_hard_link() {
                self.out.skipped.push(format!("{name} (link)"));
                continue;
            }
            if !(kind.is_file() || kind.is_contiguous()) {
                self.out.skipped.push(format!("{name} (not a file)"));
                continue;
            }
            let size = e.size();
            self.file(&name, size, &mut e)?;
        }
        Ok(())
    }
}

/// Is this file a program, by its first bytes? (A text file that happens to
/// start with "MZ" is let through.)
fn is_program(rel: &str, head: &[u8]) -> bool {
    is_executable_magic(&head[..head.len().min(8)]) && !rel.to_ascii_lowercase().ends_with(".txt")
}

/// What RAR extraction writers share: they must own it (the decoder takes
/// `'static` writers), and all run on this thread.
struct RarShared {
    written: Cell<u64>,
    max_total: u64,
    over: Cell<bool>,
    skipped: RefCell<Vec<String>>,
    cancel: rars::ReadCancellation,
}

/// A writer for one RAR entry, holding the first bytes back until it knows
/// the file isn't a program.
struct RarFile {
    rel: String,
    path: PathBuf,
    head: Vec<u8>,
    file: Option<io::BufWriter<fs::File>>,
    discard: bool,
    shared: Rc<RarShared>,
}

impl RarFile {
    fn open(&mut self) -> io::Result<()> {
        if is_program(&self.rel, &self.head) {
            self.discard = true;
            self.head = Vec::new();
            self.shared.skipped.borrow_mut().push(format!("{} (program)", self.rel));
            return Ok(());
        }
        let mut f = io::BufWriter::new(fs::File::create(&self.path)?);
        f.write_all(&self.head)?;
        self.head = Vec::new();
        self.file = Some(f);
        Ok(())
    }
}

impl Write for RarFile {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.shared.cancel.is_cancelled() {
            return Err(io::Error::other("cancelled"));
        }
        let total = self.shared.written.get() + buf.len() as u64;
        if total > self.shared.max_total {
            self.shared.over.set(true);
            return Err(io::Error::other("too big"));
        }
        self.shared.written.set(total);
        if self.discard {
            return Ok(buf.len());
        }
        match &mut self.file {
            Some(f) => f.write_all(buf)?,
            None => {
                self.head.extend_from_slice(buf);
                if self.head.len() >= 8 {
                    self.open()?;
                }
            }
        }
        Ok(buf.len())
    }

    /// Called once the entry is complete and its checksum passed.
    fn flush(&mut self) -> io::Result<()> {
        if self.file.is_none() && !self.discard {
            self.open()?;
        }
        match &mut self.file {
            Some(f) => f.flush(),
            None => Ok(()),
        }
    }
}

fn rar_error(e: rars::Error, max_total: u64) -> ArchiveError {
    match e.kind() {
        rars::ErrorKind::PasswordRequired | rars::ErrorKind::BadPassword => ArchiveError::Encrypted,
        rars::ErrorKind::ResourceLimit => ArchiveError::TooBig(max_total),
        rars::ErrorKind::Cancelled => ArchiveError::Cancelled,
        // Without the (unneeded) decryption code, a locked archive reads as
        // "feature disabled: encryption".
        _ if e.to_string().to_lowercase().contains("encrypt") => ArchiveError::Encrypted,
        _ => ArchiveError::Corrupt(e.to_string()),
    }
}

fn extract_rar(path: &Path, sink: &mut Sink) -> Result<(), ArchiveError> {
    let cancel = rars::ReadCancellation::new();
    let mut opts = rars::ArchiveReadOptions::new();
    opts.cancellation = Some(&cancel);
    opts.max_total_output_bytes = Some(sink.limits.max_total);
    let ar = rars::ArchiveReader::read_path_with_options(path, opts).map_err(|e| rar_error(e, sink.limits.max_total))?;
    if ar.has_encrypted_headers() {
        return Err(ArchiveError::Encrypted);
    }
    let mut files = 0;
    for m in ar.members() {
        if m.meta.is_split_before || m.meta.is_split_after {
            return Err(ArchiveError::Parts);
        }
        if m.meta.is_encrypted {
            return Err(ArchiveError::Encrypted);
        }
        files += 1;
    }
    if files > sink.limits.max_entries {
        return Err(ArchiveError::TooMany(sink.limits.max_entries));
    }
    let shared = Rc::new(RarShared { written: Cell::new(0), max_total: sink.limits.max_total, over: Cell::new(false), skipped: RefCell::new(Vec::new()), cancel: cancel.clone() });
    let abort = sink.abort;
    let finished = AtomicBool::new(false);
    let mut failed: Option<ArchiveError> = None;
    let result = std::thread::scope(|s| {
        // The decoder only looks at its own cancel flag: pass Cancel on.
        let watch = cancel.clone();
        let finished = &finished;
        s.spawn(move || {
            while !finished.load(Ordering::Relaxed) {
                if abort.load(Ordering::Relaxed) {
                    watch.cancel();
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        });
        let r = ar.extract_with_control(opts, |m| {
            let meta = &m.meta;
            // In a solid archive every entry is decoded (the next one depends
            // on it); unwanted ones go nowhere.
            let skip = || if m.is_solid() { rars::ExtractionDecision::Extract(Box::new(io::sink())) } else { rars::ExtractionDecision::Skip };
            if meta.is_directory {
                return Ok(skip());
            }
            let name = String::from_utf8_lossy(&meta.name).into_owned();
            let unix_link = meta.host_os == Some(3) && meta.file_attr & 0o170000 == 0o120000;
            if meta.is_redirection || unix_link {
                // (Links carry no data to decode.)
                sink.out.skipped.push(format!("{name} (link)"));
                return Ok(rars::ExtractionDecision::Skip);
            }
            match sink.admit(&name, meta.unpacked_size) {
                Ok(Some((rel, path))) => Ok(rars::ExtractionDecision::Extract(Box::new(RarFile { rel, path, head: Vec::new(), file: None, discard: false, shared: shared.clone() }))),
                Ok(None) => Ok(skip()),
                Err(e) => {
                    failed = Some(e);
                    Ok(rars::ExtractionDecision::Stop)
                }
            }
        });
        finished.store(true, Ordering::Relaxed);
        r
    });
    sink.out.written += shared.written.get();
    sink.out.skipped.append(&mut shared.skipped.borrow_mut());
    if let Some(e) = failed {
        return Err(e);
    }
    if abort.load(Ordering::Relaxed) {
        return Err(ArchiveError::Cancelled);
    }
    if shared.over.get() {
        return Err(ArchiveError::TooBig(sink.limits.max_total));
    }
    result.map_err(|e| rar_error(e, sink.limits.max_total))?;
    Ok(())
}

fn extract_cab(path: &Path, sink: &mut Sink) -> Result<(), ArchiveError> {
    let corrupt = |e: io::Error| ArchiveError::Corrupt(e.to_string());
    let f = fs::File::open(path).map_err(|e| ArchiveError::Io(e.to_string()))?;
    let mut cab = cab::Cabinet::new(io::BufReader::new(f)).map_err(corrupt)?;
    let names: Vec<(String, u64)> = cab.folder_entries().flat_map(|fo| fo.file_entries().map(|fe| (fe.name().to_owned(), fe.uncompressed_size() as u64)).collect::<Vec<_>>()).collect();
    if names.len() > sink.limits.max_entries {
        return Err(ArchiveError::TooMany(sink.limits.max_entries));
    }
    for (name, size) in names {
        let mut r = cab.read_file(&name).map_err(corrupt)?;
        sink.file(&name, size, &mut r)?;
    }
    Ok(())
}

fn extract_lha(path: &Path, sink: &mut Sink) -> Result<(), ArchiveError> {
    let mut lha = delharc::parse_file(path).map_err(|e| ArchiveError::Corrupt(e.to_string()))?;
    loop {
        let h = lha.header();
        let name = h.parse_pathname_to_str();
        let size = h.original_size;
        if h.is_directory() {
        } else if h.msdos_attrs.is_symlink() {
            sink.out.skipped.push(format!("{name} (link)"));
        } else if !lha.is_decoder_supported() {
            sink.out.skipped.push(format!("{name} (unknown compression)"));
        } else if sink.file(&name, size, &mut lha)? {
            lha.crc_check().map_err(|e| ArchiveError::Corrupt(format!("{name}: {e}")))?;
        }
        if !lha.next_file().map_err(|e| ArchiveError::Corrupt(e.to_string()))? {
            break;
        }
    }
    Ok(())
}

/// A compressed stream: a tar inside it, or else one file named like the
/// download without the compression extension.
fn extract_stream(path: &Path, name: &str, kind: Stream, sink: &mut Sink) -> Result<(), ArchiveError> {
    let f = fs::File::open(path).map_err(|e| ArchiveError::Io(e.to_string()))?;
    let mut r = kind.open(io::BufReader::new(f)).map_err(|e| ArchiveError::Corrupt(e.to_string()))?;
    let mut head = vec![0u8; 512];
    let mut n = 0;
    while n < head.len() {
        match r.read(&mut head[n..]) {
            Ok(0) => break,
            Ok(k) => n += k,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(ArchiveError::Corrupt(e.to_string())),
        }
    }
    head.truncate(n);
    let is_tar = is_tar(&head);
    let mut all = io::Cursor::new(head).chain(r);
    if is_tar {
        return sink.tar(all);
    }
    let lower = name.to_ascii_lowercase();
    let inner = if let Some(stem) = lower.strip_suffix(".tgz").or_else(|| lower.strip_suffix(".tbz2")).or_else(|| lower.strip_suffix(".txz")) {
        format!("{}.tar", &name[..stem.len()])
    } else {
        kind.extensions().iter().find_map(|ext| lower.strip_suffix(ext).map(|stem| name[..stem.len()].to_owned())).unwrap_or_else(|| format!("{name}.out"))
    };
    sink.file(&inner, 0, &mut all)?;
    Ok(())
}

/// How many file entries an archive has (for a progress bar), if it can tell.
pub fn count_entries(path: &Path) -> Option<usize> {
    match sniff(path).ok()? {
        Format::Zip => zip::ZipArchive::new(fs::File::open(path).ok()?).ok().map(|z| z.len()),
        Format::SevenZ => sevenz_rust2::ArchiveReader::new(fs::File::open(path).ok()?, sevenz_rust2::Password::empty()).ok().map(|r| r.archive().files.len()),
        Format::Rar => rars::ArchiveReader::read_path(path).ok().map(|a| a.members().filter(|m| !m.meta.is_directory).count()),
        Format::Cab => cab::Cabinet::new(fs::File::open(path).ok()?).ok().map(|c| c.folder_entries().map(|f| f.file_entries().count()).sum()),
        // Tar and LHA can't tell without reading it all.
        Format::Tar | Format::Lha | Format::Stream(_) => None,
        Format::Other(_) | Format::Plain => Some(1),
    }
}

/// Files downloaded one by one, `(path, where it is now)`: put in `dest`
/// under the same rules as an archive's.
pub fn collect(files: &[(String, PathBuf)], dest: &Path, limits: Limits, abort: &AtomicBool, done: &AtomicU64) -> Result<Extracted, ArchiveError> {
    fs::create_dir_all(dest).map_err(|e| ArchiveError::Io(format!("{}: {e}", dest.display())))?;
    let mut sink = Sink { dest, limits, abort, done, seen: HashSet::new(), out: Extracted::default(), count: 0 };
    for (name, at) in files {
        let mut f = fs::File::open(at).map_err(|e| ArchiveError::Io(format!("{name}: {e}")))?;
        let size = f.metadata().map(|m| m.len()).unwrap_or(0);
        sink.file(name, size, &mut f)?;
    }
    Ok(sink.out)
}

/// Extract `archive` into `dest` (created). `name` is the file's own name,
/// used when it isn't an archive at all. `done` counts entries handled.
pub fn extract(archive: &Path, name: &str, dest: &Path, limits: Limits, abort: &AtomicBool, done: &AtomicU64) -> Result<Extracted, ArchiveError> {
    fs::create_dir_all(dest).map_err(|e| ArchiveError::Io(format!("{}: {e}", dest.display())))?;
    let format = sniff(archive).map_err(|e| ArchiveError::Io(e.to_string()))?;
    let mut sink = Sink { dest, limits, abort, done, seen: HashSet::new(), out: Extracted::default(), count: 0 };
    match format {
        Format::Rar => extract_rar(archive, &mut sink)?,
        Format::Cab => extract_cab(archive, &mut sink)?,
        Format::Lha => extract_lha(archive, &mut sink)?,
        Format::Tar => {
            let f = fs::File::open(archive).map_err(|e| ArchiveError::Io(e.to_string()))?;
            sink.tar(io::BufReader::new(f))?;
        }
        Format::Stream(kind) => extract_stream(archive, name, kind, &mut sink)?,
        Format::Other(kind) => return Err(ArchiveError::Unsupported(kind)),
        Format::Plain => {
            let size = fs::metadata(archive).map(|m| m.len()).unwrap_or(0);
            let mut f = fs::File::open(archive).map_err(|e| ArchiveError::Io(e.to_string()))?;
            sink.file(name, size, &mut f)?;
        }
        Format::Zip => {
            let f = fs::File::open(archive).map_err(|e| ArchiveError::Io(e.to_string()))?;
            let mut za = zip::ZipArchive::new(io::BufReader::new(f)).map_err(|e| ArchiveError::Corrupt(e.to_string()))?;
            if za.len() > limits.max_entries {
                return Err(ArchiveError::TooMany(limits.max_entries));
            }
            for i in 0..za.len() {
                let mut e = match za.by_index(i) {
                    Ok(e) => e,
                    Err(zip::result::ZipError::UnsupportedArchive(m)) if m.to_lowercase().contains("password") => return Err(ArchiveError::Encrypted),
                    Err(e) => return Err(ArchiveError::Corrupt(e.to_string())),
                };
                if e.encrypted() {
                    return Err(ArchiveError::Encrypted);
                }
                if e.is_dir() {
                    continue;
                }
                let name = e.name().to_owned();
                let link = e.is_symlink() || e.unix_mode().is_some_and(|m| m & 0o170000 == 0o120000);
                if link {
                    sink.out.skipped.push(format!("{name} (link)"));
                    continue;
                }
                let size = e.size();
                sink.file(&name, size, &mut e)?;
            }
        }
        Format::SevenZ => {
            let f = fs::File::open(archive).map_err(|e| ArchiveError::Io(e.to_string()))?;
            let mut r = sevenz_rust2::ArchiveReader::new(io::BufReader::new(f), sevenz_rust2::Password::empty()).map_err(|e| {
                let t = e.to_string();
                if t.to_lowercase().contains("password") {
                    ArchiveError::Encrypted
                } else {
                    ArchiveError::Corrupt(t)
                }
            })?;
            let files = r.archive().files.len();
            if files > limits.max_entries {
                return Err(ArchiveError::TooMany(limits.max_entries));
            }
            let mut failed: Option<ArchiveError> = None;
            let result = r.for_each_entries(|entry, reader| {
                if entry.is_directory || entry.is_anti_item {
                    return Ok(true);
                }
                let attrs = entry.windows_attributes;
                let unix_link = entry.has_windows_attributes && attrs & 0x8000 != 0 && (attrs >> 16) & 0o170000 == 0o120000;
                let reparse = entry.has_windows_attributes && attrs & 0x400 != 0;
                if unix_link || reparse {
                    sink.out.skipped.push(format!("{} (link)", entry.name));
                    return Ok(true);
                }
                if !entry.has_stream {
                    // An empty file.
                    let mut empty = io::empty();
                    return match sink.file(&entry.name, 0, &mut empty) {
                        Ok(_) => Ok(true),
                        Err(e) => {
                            failed = Some(e);
                            Err(sevenz_rust2::Error::Other("stopped".into()))
                        }
                    };
                }
                match sink.file(&entry.name, entry.size, reader) {
                    Ok(_) => Ok(true),
                    Err(e) => {
                        failed = Some(e);
                        Err(sevenz_rust2::Error::Other("stopped".into()))
                    }
                }
            });
            if let Some(e) = failed {
                return Err(e);
            }
            if let Err(e) = result {
                let t = e.to_string();
                return Err(if t.to_lowercase().contains("password") { ArchiveError::Encrypted } else { ArchiveError::Corrupt(t) });
            }
        }
    }
    Ok(sink.out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_paths() {
        assert_eq!(clean_path("a/b.json").as_deref(), Some("a/b.json"));
        assert_eq!(clean_path("/abs/x.png").as_deref(), Some("abs/x.png"));
        assert_eq!(clean_path("a\\b\\c.txt").as_deref(), Some("a/b/c.txt"));
        assert_eq!(clean_path("./a/./b"), Some("a/b".into()));
        assert_eq!(clean_path("../evil.txt"), None);
        assert_eq!(clean_path("a/../../evil.txt"), None);
        assert_eq!(clean_path("C:/Windows/x.dll"), None);
        assert_eq!(clean_path("a/CON.txt"), None);
        assert_eq!(clean_path("a/nul"), None);
        assert_eq!(clean_path("a/b?.png"), None);
        assert_eq!(clean_path("folder. /x.png").as_deref(), Some("folder/x.png"));
        assert_eq!(clean_path(""), None);
    }

    #[test]
    fn spots_programs() {
        assert!(is_executable_name("PsychEngine/PsychEngine.exe"));
        assert!(is_executable_name("lime.ndll"));
        assert!(is_executable_name("Game.app/Contents/Info.plist"));
        assert!(!is_executable_name("data/songs/x/x-chart.json"));
        assert!(!is_executable_name("scripts/thing.hxc"));
        assert!(is_executable_magic(b"MZ\x90\x00"));
        assert!(is_executable_magic(b"\x7fELF"));
        assert!(!is_executable_magic(b"\x89PNG"));
    }

    fn zip_with(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut w = zip::ZipWriter::new(io::Cursor::new(Vec::new()));
        for (name, data) in files {
            w.start_file(*name, zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated)).unwrap();
            w.write_all(data).unwrap();
        }
        w.finish().unwrap().into_inner()
    }

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rm-gb-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn extracts_safely() {
        let dir = temp("zip");
        let zip = dir.join("a.zip");
        fs::write(
            &zip,
            zip_with(&[
                ("Mod/pack.json", b"{}"),
                ("../escape.txt", b"no"),
                ("Mod/game.exe", b"MZ.."),
                ("Mod/sneaky.png", b"MZ\x90\x00 not a png"),
                ("Mod/readme.TXT", b"hi"),
                ("Mod/README.txt", b"dupe"),
                ("__MACOSX/Mod/._pack.json", b"x"),
            ]),
        )
        .unwrap();
        let out = dir.join("out");
        let ex = extract(&zip, "a.zip", &out, Limits::for_archive(1000), &AtomicBool::new(false), &AtomicU64::new(0)).unwrap();
        assert!(out.join("Mod/pack.json").is_file());
        assert!(!dir.join("escape.txt").exists());
        assert!(!out.join("Mod/game.exe").exists());
        assert!(!out.join("Mod/sneaky.png").exists());
        assert!(out.join("Mod/readme.TXT").is_file());
        assert_eq!(fs::read(out.join("Mod/readme.TXT")).unwrap(), b"hi");
        assert!(!out.join("__MACOSX").exists());
        assert!(ex.skipped.iter().any(|s| s.contains("game.exe")));
        assert!(ex.entries.iter().any(|(p, _)| p == "Mod/game.exe"), "skipped programs still count for classifying");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn stops_bombs() {
        let dir = temp("bomb");
        let zip = dir.join("b.zip");
        let big = vec![0u8; 3 << 20];
        fs::write(&zip, zip_with(&[("big.bin.json", &big)])).unwrap();
        let limits = Limits { max_total: 1 << 20, max_entries: 10 };
        let r = extract(&zip, "b.zip", &dir.join("out"), limits, &AtomicBool::new(false), &AtomicU64::new(0));
        assert!(matches!(r, Err(ArchiveError::TooBig(_))));
        let many: Vec<(String, Vec<u8>)> = (0..20).map(|i| (format!("f{i}.txt"), vec![b'a'])).collect();
        let refs: Vec<(&str, &[u8])> = many.iter().map(|(n, d)| (n.as_str(), d.as_slice())).collect();
        fs::write(&zip, zip_with(&refs)).unwrap();
        let r = extract(&zip, "b.zip", &dir.join("out2"), limits, &AtomicBool::new(false), &AtomicU64::new(0));
        assert!(matches!(r, Err(ArchiveError::TooMany(_))));
        let _ = fs::remove_dir_all(&dir);
    }

    fn run(path: &Path, name: &str, out: &Path) -> Result<Extracted, ArchiveError> {
        extract(path, name, out, Limits::for_archive(fs::metadata(path).unwrap().len()), &AtomicBool::new(false), &AtomicU64::new(0))
    }

    #[test]
    fn plain_files_and_odd_formats() {
        let dir = temp("plain");
        let txt = dir.join("dl.bin");
        fs::write(&txt, b"get it at https://drive.google.com/file/d/x").unwrap();
        let ex = run(&txt, "download_here.txt", &dir.join("out")).unwrap();
        assert_eq!(ex.entries[0].0, "download_here.txt");
        let arj = dir.join("x.arj");
        fs::write(&arj, b"\x60\xEA rest of an arj").unwrap();
        assert!(matches!(run(&arj, "x.arj", &dir.join("out2")), Err(ArchiveError::Unsupported("ARJ"))));
        let _ = fs::remove_dir_all(&dir);
    }

    /// RAR 5 and RAR 4 (the two GameBanana sees), compressed and solid.
    #[test]
    fn rar_archives() {
        let dir = temp("rar");
        for (i, version) in [rars::ArchiveVersion::Rar50, rars::ArchiveVersion::Rar29].into_iter().enumerate() {
            let mut b = rars::Builder::new(version).solid(true);
            let chart = br#"{"song": "test", "notes": [1, 2, 3, 4, 5, 6, 7, 8]}"#.repeat(200);
            b.add_bytes(b"My Mod/data/song.json".to_vec(), chart.clone(), None, Some(0o644)).unwrap();
            b.add_bytes(b"My Mod/images/icon.png".to_vec(), b"\x89PNG fake".to_vec(), None, Some(0o644)).unwrap();
            b.add_bytes(b"My Mod/run.exe".to_vec(), b"MZ\x90\0program".to_vec(), None, Some(0o755)).unwrap();
            b.add_bytes(b"My Mod/sneaky.ogg".to_vec(), b"MZ\x90\0\0\0\0\0program".to_vec(), None, Some(0o644)).unwrap();
            b.add_bytes(b"My Mod/tiny.txt".to_vec(), b"hi".to_vec(), None, Some(0o644)).unwrap();
            if version == rars::ArchiveVersion::Rar50 {
                b.add_unix_symlink(b"My Mod/escape".to_vec(), b"../../../etc/passwd".to_vec(), false, None, None).unwrap();
            }
            let rar = dir.join(format!("m{i}.rar"));
            fs::write(&rar, b.to_bytes().unwrap()).unwrap();
            assert_eq!(sniff(&rar).unwrap(), Format::Rar);
            let out = dir.join(format!("out{i}"));
            let ex = run(&rar, "m.rar", &out).unwrap();
            assert_eq!(fs::read(out.join("My Mod/data/song.json")).unwrap(), chart, "{version:?}");
            assert_eq!(fs::read(out.join("My Mod/tiny.txt")).unwrap(), b"hi");
            assert!(out.join("My Mod/images/icon.png").exists());
            assert!(!out.join("My Mod/run.exe").exists());
            assert!(!out.join("My Mod/sneaky.ogg").exists(), "{:?}", ex.skipped);
            assert!(!out.join("My Mod/escape").exists());
            assert!(ex.skipped.iter().any(|s| s.contains("sneaky.ogg")));
            assert_eq!(count_entries(&rar).unwrap(), ex.entries.len() + usize::from(version == rars::ArchiveVersion::Rar50));
        }
        // Password-protected.
        let mut b = rars::Builder::new(rars::ArchiveVersion::Rar50).password(Some(b"secret".to_vec()));
        b.add_bytes(b"a.json".to_vec(), b"{}".to_vec(), None, None).unwrap();
        let rar = dir.join("locked.rar");
        fs::write(&rar, b.to_bytes().unwrap()).unwrap();
        assert!(matches!(run(&rar, "locked.rar", &dir.join("locked")), Err(ArchiveError::Encrypted)));
        let mut b = rars::Builder::new(rars::ArchiveVersion::Rar50).password(Some(b"secret".to_vec())).header_encryption(true);
        b.add_bytes(b"a.json".to_vec(), b"{}".to_vec(), None, None).unwrap();
        let rar = dir.join("locked2.rar");
        fs::write(&rar, b.to_bytes().unwrap()).unwrap();
        let r = run(&rar, "locked2.rar", &dir.join("locked2"));
        assert!(matches!(r, Err(ArchiveError::Encrypted)), "{r:?}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rar_bomb_stops() {
        let dir = temp("rarbomb");
        let mut b = rars::Builder::new(rars::ArchiveVersion::Rar50);
        b.add_bytes(b"big.dat".to_vec(), vec![0u8; 8 << 20], None, None).unwrap();
        let rar = dir.join("bomb.rar");
        fs::write(&rar, b.to_bytes().unwrap()).unwrap();
        let limits = Limits { max_total: 1 << 20, max_entries: 10 };
        let r = extract(&rar, "bomb.rar", &dir.join("out"), limits, &AtomicBool::new(false), &AtomicU64::new(0));
        assert!(matches!(r, Err(ArchiveError::TooBig(_))), "{r:?}");
        let _ = fs::remove_dir_all(&dir);
    }

    /// The two real RAR mods from GameBanana, if they're around
    /// (`RM_TEST_RARS` = a folder of .rar files).
    #[test]
    fn real_rars() {
        let Ok(folder) = std::env::var("RM_TEST_RARS") else { return };
        for e in fs::read_dir(&folder).unwrap().flatten() {
            let p = e.path();
            if p.extension().is_some_and(|x| x == "rar") {
                let out = temp(&format!("real-{}", p.file_stem().unwrap().to_string_lossy()));
                let ex = run(&p, "x.rar", &out).unwrap();
                eprintln!("{}: {} entries, {} written, skipped {:?}", p.display(), ex.entries.len(), ex.written, ex.skipped);
                let roots = super::super::classify::classify(&ex.entries.iter().map(|e| e.0.clone()).collect::<Vec<_>>());
                eprintln!("  -> {roots:?}");
                let _ = fs::remove_dir_all(&out);
            }
        }
    }

    #[test]
    fn tar_and_streams() {
        let dir = temp("tar");
        let mut tb = tar::Builder::new(Vec::new());
        for (name, data) in [("mod/data/a.json", &b"{}"[..]), ("mod/bin/tool.exe", b"MZ..")] {
            let mut h = tar::Header::new_gnu();
            h.set_size(data.len() as u64);
            h.set_mode(0o644);
            h.set_cksum();
            tb.append_data(&mut h, name, data).unwrap();
        }
        let mut h = tar::Header::new_gnu();
        h.set_entry_type(tar::EntryType::Symlink);
        h.set_size(0);
        tb.append_link(&mut h, "mod/link", "/etc/passwd").unwrap();
        let tar_bytes = tb.into_inner().unwrap();
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        gz.write_all(&tar_bytes).unwrap();
        let tgz = dir.join("m.tgz");
        fs::write(&tgz, gz.finish().unwrap()).unwrap();
        let ex = run(&tgz, "m.tgz", &dir.join("o1")).unwrap();
        assert_eq!(fs::read(dir.join("o1/mod/data/a.json")).unwrap(), b"{}");
        assert!(!dir.join("o1/mod/bin/tool.exe").exists());
        assert!(!dir.join("o1/mod/link").exists());
        assert!(ex.skipped.iter().any(|s| s.contains("link")));
        // A bare tar.
        let tarp = dir.join("m.tar");
        fs::write(&tarp, &tar_bytes).unwrap();
        assert_eq!(sniff(&tarp).unwrap(), Format::Tar);
        run(&tarp, "m.tar", &dir.join("o2")).unwrap();
        assert!(dir.join("o2/mod/data/a.json").exists());
        // One bzip2'd file keeps its name.
        let mut bz = bzip2::write::BzEncoder::new(Vec::new(), bzip2::Compression::default());
        bz.write_all(b"see https://mega.nz/file/x").unwrap();
        let bzp = dir.join("dl");
        fs::write(&bzp, bz.finish().unwrap()).unwrap();
        let ex = run(&bzp, "Read Me.txt.bz2", &dir.join("o3")).unwrap();
        assert_eq!(ex.entries[0].0, "Read Me.txt");
        assert_eq!(fs::read(dir.join("o3/Read Me.txt")).unwrap(), b"see https://mega.nz/file/x");
        // Zstd.
        let zst = dir.join("z");
        fs::write(&zst, zstd::encode_all(&tar_bytes[..], 3).unwrap()).unwrap();
        run(&zst, "m.tar.zst", &dir.join("o4")).unwrap();
        assert!(dir.join("o4/mod/data/a.json").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn cab_archives() {
        let dir = temp("cab");
        let mut cb = cab::CabinetBuilder::new();
        {
            let folder = cb.add_folder(cab::CompressionType::MsZip);
            folder.add_file("mod\\data\\a.json");
            folder.add_file("mod\\setup.exe");
        }
        let mut w = cb.build(io::Cursor::new(Vec::new())).unwrap();
        let mut bodies = [&b"{\"a\": 1}"[..], b"MZ"].into_iter();
        while let Some(mut f) = w.next_file().unwrap() {
            f.write_all(bodies.next().unwrap()).unwrap();
        }
        let cabp = dir.join("m.cab");
        fs::write(&cabp, w.finish().unwrap().into_inner()).unwrap();
        assert_eq!(count_entries(&cabp), Some(2));
        run(&cabp, "m.cab", &dir.join("o")).unwrap();
        assert_eq!(fs::read(dir.join("o/mod/data/a.json")).unwrap(), b"{\"a\": 1}");
        assert!(!dir.join("o/mod/setup.exe").exists());
        let _ = fs::remove_dir_all(&dir);
    }
}

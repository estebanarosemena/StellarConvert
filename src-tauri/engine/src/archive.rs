//! Archives: one archive re-packed into another kind (ZIP, 7z, TAR, TAR.GZ), and any files and folders packed into
//! one. Entries go through one at a time, read from the source and written to the result as a stream, so a big
//! archive is never held in memory; folders and modification times are kept.
//!
//! An entry whose name would land outside the folder it is extracted to (an absolute path, or `..`) is never copied:
//! the result is meant to be safe to open anywhere ("zip slip").

use crate::catalog;
use crate::{util, Ctx, Outcome, Request, Result};
use std::cell::Cell;
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Progress is reported at most every this many bytes.
const REPORT_EVERY: u64 = 1 << 20;

/// What an entry is, as every archive kind can say it.
#[derive(Debug, Clone)]
struct Meta {
    /// relative, '/' between parts, no trailing slash
    name: String,
    dir: bool,
    size: u64,
    /// seconds since 1970 (UTC)
    mtime: Option<i64>,
    /// Unix permissions, when the source has them
    mode: Option<u32>,
}

pub fn convert(req: &Request, to: &str, ctx: &mut Ctx) -> Result<Outcome> {
    let input = &req.inputs[0];
    let from = catalog::format_of(input).map(|f| f.id).ok_or("unsupported")?;
    let total = fs::metadata(input).map_err(|e| util::err("read", e))?.len().max(1);
    let level = level(req);
    let mut skipped_unsafe = 0usize;
    let mut skipped_links = 0usize;
    let bytes = util::write_with(&req.output, |f| {
        let mut sink = Writer::new(to, f, level)?;
        // bytes of the source read so far: progress is how far through the source file we are
        let read = Rc::new(Cell::new(0u64));
        let file = File::open(input).map_err(|e| util::err("read", e))?;
        let src = Counting { inner: BufReader::with_capacity(1 << 16, file), read: read.clone() };
        let mut visit = |m: Option<Meta>, data: &mut dyn Read| -> Result<()> {
            ctx.check()?;
            let Some(m) = m else {
                skipped_unsafe += 1;
                return Ok(());
            };
            let last = read.get();
            let mut data = Tracked { inner: data, ctx: &mut *ctx, done: Done::Source(&read), total, last };
            sink.add(&m, &mut data)?;
            ctx.report(read.get() as f32 / total as f32 * 0.99);
            Ok(())
        };
        match from {
            "zip" => read_zip(src, &mut visit, &mut skipped_links)?,
            "7z" => read_7z(src, &mut visit)?,
            "tar" => read_tar(src, &mut visit, &mut skipped_links)?,
            "tgz" => read_tar(flate2::read::MultiGzDecoder::new(src), &mut visit, &mut skipped_links)?,
            _ => return Err("unsupported".into()),
        }
        ctx.check()?;
        sink.finish()
    })
    .map_err(|e| if ctx.cancelled() { "cancelled".into() } else { e })?;
    let mut notes = Vec::new();
    if skipped_unsafe > 0 {
        notes.push(format!("{skipped_unsafe} entries with unsafe paths were skipped"));
    }
    if skipped_links > 0 {
        notes.push(format!("{skipped_links} links were not copied"));
    }
    Ok(Outcome { output: req.output.clone(), bytes, note: (!notes.is_empty()).then(|| notes.join("; ")) })
}

pub fn pack(req: &Request, to: &str, ctx: &mut Ctx) -> Result<Outcome> {
    let level = level(req);
    // everything to pack, found before anything is written (so the result's own temporary file is never in it)
    let mut items = Vec::new();
    let mut unreadable = 0usize;
    let mut tops = HashSet::new();
    for input in &req.inputs {
        let md = fs::metadata(input).map_err(|e| util::err("read", e))?;
        let name = input.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "file".into());
        let top = unique(&name, &mut tops);
        if md.is_dir() {
            let mut ancestors = vec![fs::canonicalize(input).map_err(|e| util::err("read", e))?];
            items.push(Item { path: input.clone(), meta: meta_of(&top, &md) });
            walk(input, &top, &mut ancestors, &mut items, &mut unreadable)?;
        } else {
            items.push(Item { path: input.clone(), meta: meta_of(&top, &md) });
        }
        ctx.check()?;
    }
    // packing the folder the result goes into: the result (and its temporary file) is not packed into itself
    let out_dir = req.output.parent().and_then(|p| fs::canonicalize(if p.as_os_str().is_empty() { Path::new(".") } else { p }).ok());
    let own = [util::temp_for(&req.output), req.output.clone()].map(|p| p.file_name().map(|n| n.to_os_string()));
    items.retain(|i| {
        let named = own.contains(&i.path.file_name().map(|n| n.to_os_string()));
        !(named && i.path.parent().and_then(|p| fs::canonicalize(p).ok()) == out_dir)
    });
    let total = items.iter().map(|i| i.meta.size).sum::<u64>().max(1);

    let bytes = util::write_with(&req.output, |f| {
        let mut sink = Writer::new(to, f, level)?;
        let mut done = 0u64;
        for item in &items {
            ctx.check()?;
            if item.meta.dir {
                sink.add(&item.meta, &mut io::empty())?;
                continue;
            }
            let file = match File::open(&item.path) {
                Ok(f) => f,
                Err(_) => {
                    unreadable += 1;
                    continue;
                }
            };
            let mut data = Tracked { inner: &mut BufReader::new(file), ctx: &mut *ctx, done: Done::Packed(done), total, last: done };
            sink.add(&item.meta, &mut data)?;
            done += item.meta.size;
            ctx.report(done as f32 / total as f32 * 0.99);
        }
        ctx.check()?;
        sink.finish()
    })
    .map_err(|e| if ctx.cancelled() { "cancelled".into() } else { e })?;
    let note = (unreadable > 0).then(|| format!("{unreadable} items could not be read and were skipped"));
    Ok(Outcome { output: req.output.clone(), bytes, note })
}

fn level(req: &Request) -> u32 {
    req.opts.level.unwrap_or(6).min(9)
}

struct Item {
    path: PathBuf,
    meta: Meta,
}

fn meta_of(name: &str, md: &fs::Metadata) -> Meta {
    let mtime = md.modified().ok().and_then(unix_time);
    #[cfg(unix)]
    let mode = {
        use std::os::unix::fs::PermissionsExt;
        Some(md.permissions().mode() & 0o7777)
    };
    #[cfg(not(unix))]
    let mode = None;
    Meta { name: name.to_string(), dir: md.is_dir(), size: if md.is_dir() { 0 } else { md.len() }, mtime, mode }
}

fn unix_time(t: SystemTime) -> Option<i64> {
    match t.duration_since(UNIX_EPOCH) {
        Ok(d) => i64::try_from(d.as_secs()).ok(),
        Err(e) => i64::try_from(e.duration().as_secs()).ok().map(|s| -s),
    }
}

/// A folder's contents, sorted by name, depth first. Links are followed, except one that leads back into a folder
/// it is already inside (that would never end); what can't be read is counted and left out.
fn walk(dir: &Path, prefix: &str, ancestors: &mut Vec<PathBuf>, items: &mut Vec<Item>, unreadable: &mut usize) -> Result<()> {
    let mut entries: Vec<_> = match fs::read_dir(dir) {
        Ok(rd) => rd.filter_map(|e| e.ok()).collect(),
        Err(_) => {
            *unreadable += 1;
            return Ok(());
        }
    };
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let path = e.path();
        let name = format!("{prefix}/{}", e.file_name().to_string_lossy());
        // metadata follows links: a broken link can't be read
        let Ok(md) = fs::metadata(&path) else {
            *unreadable += 1;
            continue;
        };
        if md.is_dir() {
            let Ok(real) = fs::canonicalize(&path) else {
                *unreadable += 1;
                continue;
            };
            if ancestors.contains(&real) {
                continue;
            }
            items.push(Item { path: path.clone(), meta: meta_of(&name, &md) });
            ancestors.push(real);
            walk(&path, &name, ancestors, items, unreadable)?;
            ancestors.pop();
        } else if md.is_file() {
            items.push(Item { path, meta: meta_of(&name, &md) });
        }
        // sockets, pipes and devices have no content to pack
    }
    Ok(())
}

/// The name, or "name (2).ext", "name (3).ext"... when it is already taken.
fn unique(name: &str, taken: &mut HashSet<String>) -> String {
    if taken.insert(name.to_string()) {
        return name.to_string();
    }
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    };
    for n in 2.. {
        let candidate = format!("{stem} ({n}){ext}");
        if taken.insert(candidate.clone()) {
            return candidate;
        }
    }
    unreachable!("some number is free")
}

/// An entry's name made safe: relative, '/' between parts; None when it is absolute or climbs out with `..`.
fn safe_name(raw: &str, backslash_too: bool) -> Option<String> {
    let raw = if backslash_too { raw.replace('\\', "/") } else { raw.to_string() };
    // "C:" at the start is a Windows absolute path, whatever the system reading it
    if raw.starts_with('/') || raw.as_bytes().get(1) == Some(&b':') {
        return None;
    }
    let mut parts = Vec::new();
    for c in Path::new(&raw).components() {
        match c {
            Component::Normal(p) => parts.push(p.to_string_lossy().into_owned()),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    if parts.is_empty() || parts.iter().any(|p| p.contains('\0')) {
        return None;
    }
    Some(parts.join("/"))
}

// ---- reading -------------------------------------------------------------------------------------------------------

type Visit<'a> = dyn FnMut(Option<Meta>, &mut dyn Read) -> Result<()> + 'a;

fn read_zip<R: Read + Seek>(src: R, visit: &mut Visit, links: &mut usize) -> Result<()> {
    let mut zip = zip::ZipArchive::new(src).map_err(|e| util::err("bad_input", e))?;
    for i in 0..zip.len() {
        let mut entry = match zip.by_index(i) {
            Ok(e) => e,
            Err(zip::result::ZipError::UnsupportedArchive(m)) if m.contains("assword") => {
                return Err("bad_input: the archive is protected by a password".into())
            }
            Err(e) => return Err(util::err("bad_input", e)),
        };
        if entry.is_symlink() {
            *links += 1;
            continue;
        }
        let raw = entry.name().map_err(|e| util::err("bad_input", e))?.into_owned();
        let Some(name) = safe_name(&raw, true) else {
            visit(None, &mut io::empty())?;
            continue;
        };
        // the exact time from the "extended timestamp" field when there is one, else the DOS time (no time zone,
        // read as UTC)
        let ext = entry.extra_data_fields().find_map(|f| match f {
            zip::ExtraField::ExtendedTimestamp(t) => t.mod_time().map(i64::from),
            _ => None,
        });
        let mtime = ext.or_else(|| entry.last_modified().and_then(dos_to_unix));
        let m = Meta { name, dir: entry.is_dir(), size: if entry.is_dir() { 0 } else { entry.size() }, mtime, mode: entry.unix_mode().map(|m| m & 0o7777) };
        visit(Some(m), &mut entry)?;
    }
    Ok(())
}

fn read_7z<R: Read + Seek>(src: R, visit: &mut Visit) -> Result<()> {
    let mut ar = sevenz_rust2::ArchiveReader::new(src, sevenz_rust2::Password::empty()).map_err(sevenz_err)?;
    // decoding only needs one thread here: the conversion pool already keeps the cores busy
    ar.set_thread_count(1);
    let mut failure: Option<String> = None;
    let res = ar.for_each_entries(|entry, data| {
        if entry.is_anti_item() {
            return Ok(true);
        }
        let m = safe_name(entry.name(), true).map(|name| Meta {
            name,
            dir: entry.is_directory(),
            size: if entry.is_directory() { 0 } else { entry.size() },
            mtime: entry.has_last_modified_date.then(|| nt_to_unix(entry.last_modified_date())),
            // 7-Zip keeps Unix permissions in the attributes' high half, flagged by 0x8000
            mode: (entry.has_windows_attributes && entry.windows_attributes() & 0x8000 != 0).then(|| (entry.windows_attributes() >> 16) & 0o7777),
        });
        match visit(m, data) {
            Ok(()) => Ok(true),
            Err(e) => {
                failure = Some(e);
                Err(sevenz_rust2::Error::from(io::Error::other("stopped")))
            }
        }
    });
    if let Some(e) = failure {
        return Err(e);
    }
    res.map_err(sevenz_err)
}

fn sevenz_err(e: sevenz_rust2::Error) -> String {
    let s = e.to_string();
    if s.to_ascii_lowercase().contains("password") {
        "bad_input: the archive is protected by a password".into()
    } else {
        util::err("bad_input", s)
    }
}

fn read_tar<R: Read>(src: R, visit: &mut Visit, links: &mut usize) -> Result<()> {
    let mut ar = tar::Archive::new(src);
    for entry in ar.entries().map_err(|e| util::err("bad_input", e))? {
        let mut entry = entry.map_err(|e| util::err("bad_input", e))?;
        let kind = entry.header().entry_type();
        let dir = kind.is_dir();
        if kind.is_symlink() || kind.is_hard_link() {
            *links += 1;
            continue;
        }
        // devices, pipes and the like have no content; extension headers are read by the tar crate itself
        if !dir && !kind.is_file() && kind != tar::EntryType::Continuous && kind != tar::EntryType::GNUSparse {
            continue;
        }
        let path = entry.path().map_err(|e| util::err("bad_input", e))?;
        let Some(name) = safe_name(&path.to_string_lossy(), false) else {
            visit(None, &mut io::empty())?;
            continue;
        };
        let h = entry.header();
        let m = Meta {
            name,
            dir,
            size: if dir { 0 } else { entry.size() },
            mtime: h.mtime().ok().and_then(|t| i64::try_from(t).ok()),
            mode: h.mode().ok().map(|m| m & 0o7777),
        };
        visit(Some(m), &mut entry)?;
    }
    Ok(())
}

// ---- writing -------------------------------------------------------------------------------------------------------

type Out<'f> = BufWriter<&'f mut File>;

/// The archive being written, whatever its kind.
enum Sink<'f> {
    Zip(Box<zip::ZipWriter<Out<'f>>>, u32),
    SevenZ(Box<sevenz_rust2::ArchiveWriter<Out<'f>>>),
    Tar(tar::Builder<Out<'f>>),
    Tgz(Box<tar::Builder<flate2::write::GzEncoder<Out<'f>>>>),
}

/// The archive being written, with the names already in it: an archive with the same name twice confuses every
/// extractor (and ZIP refuses it).
struct Writer<'f> {
    sink: Sink<'f>,
    names: HashSet<String>,
}

impl<'f> Writer<'f> {
    fn new(to: &str, f: &'f mut File, level: u32) -> Result<Self> {
        let out = BufWriter::with_capacity(1 << 16, f);
        let sink = match to {
            "zip" => Sink::Zip(Box::new(zip::ZipWriter::new(out)), level),
            "7z" => {
                let mut w = sevenz_rust2::ArchiveWriter::new(out).map_err(|e| util::err("write", e))?;
                let method = if level == 0 {
                    sevenz_rust2::EncoderConfiguration::new(sevenz_rust2::EncoderMethod::COPY)
                } else {
                    sevenz_rust2::EncoderConfiguration::new(sevenz_rust2::EncoderMethod::LZMA2)
                        .with_options(sevenz_rust2::encoder_options::EncoderOptions::Lzma2(sevenz_rust2::encoder_options::Lzma2Options::from_level(level)))
                };
                w.set_content_methods(vec![method]);
                Sink::SevenZ(Box::new(w))
            }
            "tar" => Sink::Tar(tar::Builder::new(out)),
            "tgz" => Sink::Tgz(Box::new(tar::Builder::new(flate2::write::GzEncoder::new(out, flate2::Compression::new(level))))),
            _ => return Err("unsupported".into()),
        };
        Ok(Writer { sink, names: HashSet::new() })
    }

    /// Adds one entry; `data` gives exactly `m.size` bytes for a file.
    fn add(&mut self, m: &Meta, data: &mut dyn Read) -> Result<()> {
        let name = unique_path(&m.name, m.dir, &mut self.names);
        let mut exact = Exact { inner: data, left: m.size };
        let res: io::Result<()> = match &mut self.sink {
            Sink::Zip(z, level) => zip_add(z, *level, m, &name, &mut exact),
            Sink::SevenZ(w) => {
                let mut e = if m.dir { sevenz_rust2::ArchiveEntry::new_directory(&name) } else { sevenz_rust2::ArchiveEntry::new_file(&name) };
                if let Some(t) = m.mtime.and_then(system_time).and_then(|t| sevenz_rust2::NtTime::try_from(t).ok()) {
                    e.last_modified_date = t;
                    e.has_last_modified_date = true;
                }
                // as 7-Zip writes it on Unix: DOS directory/archive bit, and the permissions in the high half
                e.has_windows_attributes = true;
                e.windows_attributes = if m.dir { 0x10 } else { 0x20 };
                if let Some(mode) = m.mode {
                    let kind = if m.dir { 0o040000 } else { 0o100000 };
                    e.windows_attributes |= 0x8000 | ((kind | mode) << 16);
                }
                // an empty file is stored without a stream, as 7-Zip does
                let r = if m.dir || m.size == 0 { None } else { Some(&mut exact) };
                w.push_archive_entry(e, r).map(|_| ()).map_err(io::Error::other)
            }
            Sink::Tar(b) => tar_add(b, m, &name, &mut exact),
            Sink::Tgz(b) => tar_add(b, m, &name, &mut exact),
        };
        res.map_err(io_err)?;
        if exact.left > 0 {
            return Err(util::err("read", format!("{} changed while it was being packed", m.name)));
        }
        Ok(())
    }

    fn finish(self) -> Result<()> {
        let mut out = match self.sink {
            Sink::Zip(z, _) => z.finish().map_err(|e| util::err("write", e))?,
            Sink::SevenZ(w) => w.finish().map_err(|e| util::err("write", e))?,
            Sink::Tar(b) => b.into_inner().map_err(|e| util::err("write", e))?,
            Sink::Tgz(b) => b.into_inner().and_then(|gz| gz.finish()).map_err(|e| util::err("write", e))?,
        };
        out.flush().map_err(|e| util::err("write", e))
    }
}

/// A path unique among those written, the last part numbered when taken ("a/b (2).txt").
fn unique_path(name: &str, dir: bool, taken: &mut HashSet<String>) -> String {
    // a folder and a file are different entries even with the same name ("a/" and "a")
    let key = |n: &str| if dir { format!("{n}/") } else { n.to_string() };
    if taken.insert(key(name)) {
        return name.to_string();
    }
    let (parent, last) = match name.rfind('/') {
        Some(i) => (&name[..=i], &name[i + 1..]),
        None => ("", name),
    };
    let (stem, ext) = match last.rfind('.') {
        Some(i) if i > 0 && !dir => (&last[..i], &last[i..]),
        _ => (last, ""),
    };
    for n in 2.. {
        let candidate = format!("{parent}{stem} ({n}){ext}");
        if taken.insert(key(&candidate)) {
            return candidate;
        }
    }
    unreachable!("some number is free")
}

fn zip_add<W: Write + Seek>(z: &mut zip::ZipWriter<W>, level: u32, m: &Meta, name: &str, data: &mut dyn Read) -> io::Result<()> {
    use zip::write::{FullFileOptions, SimpleFileOptions};
    let method = if level == 0 { zip::CompressionMethod::Stored } else { zip::CompressionMethod::Deflated };
    let mut o: FullFileOptions = SimpleFileOptions::default()
        .compression_method(method)
        .compression_level((level > 0).then_some(level as i64))
        // ZIP64 only when needed: a little more room than the size, for data that doesn't compress
        .large_file(m.size >= 0xF000_0000)
        .into_full_options();
    if let Some(t) = m.mtime {
        o = o.last_modified_time(unix_to_dos(t));
        if let Ok(t) = u32::try_from(t) {
            o = o.with_extended_timestamp(Some(t), None, None).map_err(io::Error::other)?;
        }
    }
    if let Some(mode) = m.mode {
        o = o.unix_permissions(mode);
    }
    if m.dir {
        z.add_directory(name, o).map_err(io::Error::other)
    } else {
        z.start_file(name, o).map_err(io::Error::other)?;
        io::copy(data, z).map(|_| ())
    }
}

fn tar_add<W: Write>(b: &mut tar::Builder<W>, m: &Meta, name: &str, data: &mut dyn Read) -> io::Result<()> {
    let mut h = tar::Header::new_gnu();
    h.set_mtime(m.mtime.and_then(|t| u64::try_from(t).ok()).unwrap_or(0));
    if m.dir {
        h.set_entry_type(tar::EntryType::Directory);
        h.set_mode(m.mode.unwrap_or(0o755));
        h.set_size(0);
        b.append_data(&mut h, format!("{name}/"), io::empty())
    } else {
        h.set_entry_type(tar::EntryType::Regular);
        h.set_mode(m.mode.unwrap_or(0o644));
        h.set_size(m.size);
        b.append_data(&mut h, name, data)
    }
}

// ---- readers that count, stop, and keep sizes honest ----------------------------------------------------------------

/// Counts the bytes read from the source file (for progress).
struct Counting<R> {
    inner: R,
    read: Rc<Cell<u64>>,
}

impl<R: Read> Read for Counting<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.read.set(self.read.get() + n as u64);
        Ok(n)
    }
}

impl<R: Seek> Seek for Counting<R> {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        self.inner.seek(pos)
    }
}

/// Where progress comes from: how far through the source file (converting), or the bytes packed so far (packing).
enum Done<'d> {
    Source(&'d Cell<u64>),
    Packed(u64),
}

/// An entry's data on its way to the result: stops with an error the moment the person cancels, and reports
/// progress every megabyte.
struct Tracked<'a, 'c, 'd> {
    inner: &'a mut dyn Read,
    ctx: &'a mut Ctx<'c>,
    done: Done<'d>,
    total: u64,
    last: u64,
}

impl Read for Tracked<'_, '_, '_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.ctx.cancelled() {
            return Err(io::Error::other("cancelled"));
        }
        let n = self.inner.read(buf)?;
        let now = match &mut self.done {
            Done::Source(read) => read.get(),
            Done::Packed(p) => {
                *p += n as u64;
                *p
            }
        };
        if now >= self.last + REPORT_EVERY {
            self.last = now;
            self.ctx.report(now as f32 / self.total as f32 * 0.99);
        }
        Ok(n)
    }
}

/// Gives at most `left` bytes; what is still missing at the end means the source was shorter than it said.
struct Exact<'a> {
    inner: &'a mut dyn Read,
    left: u64,
}

impl Read for Exact<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.left == 0 {
            return Ok(0);
        }
        let max = buf.len().min(usize::try_from(self.left).unwrap_or(usize::MAX));
        let n = self.inner.read(&mut buf[..max])?;
        if n == 0 {
            // a tar entry must be exactly as long as its header says: stop here rather than write a broken archive
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "the data ended early"));
        }
        self.left -= n as u64;
        Ok(n)
    }
}

fn io_err(e: io::Error) -> String {
    if e.kind() == io::ErrorKind::UnexpectedEof {
        util::err("bad_input", e)
    } else {
        util::err("write", e)
    }
}

// ---- times -----------------------------------------------------------------------------------------------------------

/// 7z times count 100 ns steps since 1601.
fn nt_to_unix(t: sevenz_rust2::NtTime) -> i64 {
    (u64::from(t) / 10_000_000) as i64 - 11_644_473_600
}

fn system_time(t: i64) -> Option<SystemTime> {
    if t >= 0 {
        UNIX_EPOCH.checked_add(Duration::from_secs(t as u64))
    } else {
        UNIX_EPOCH.checked_sub(Duration::from_secs(t.unsigned_abs()))
    }
}

/// Days since 1970-01-01 to (year, month, day), and back (Howard Hinnant's civil calendar algorithms).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// A ZIP's DOS time (stored without a time zone; written here in UTC). Outside 1980..=2107 it is clamped.
fn unix_to_dos(t: i64) -> zip::DateTime {
    let (y, mo, d) = civil_from_days(t.div_euclid(86_400));
    let s = t.rem_euclid(86_400);
    let (h, mi, sec) = ((s / 3600) as u8, ((s % 3600) / 60) as u8, (s % 60) as u8);
    if y < 1980 {
        return zip::DateTime::default();
    }
    if y > 2107 {
        return zip::DateTime::from_date_and_time(2107, 12, 31, 23, 59, 58).unwrap_or_default();
    }
    zip::DateTime::from_date_and_time(y as u16, mo as u8, d as u8, h, mi, sec).unwrap_or_default()
}

fn dos_to_unix(t: zip::DateTime) -> Option<i64> {
    if !t.is_valid() {
        return None;
    }
    let days = days_from_civil(t.year() as i64, t.month() as u32, t.day() as u32);
    Some(days * 86_400 + t.hour() as i64 * 3600 + t.minute() as i64 * 60 + t.second() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Options;
    use std::sync::atomic::AtomicBool;

    fn run(req: &Request) -> Result<Outcome> {
        let cancel = AtomicBool::new(false);
        let mut progress = |_p: f32| {};
        let mut ctx = Ctx { progress: &mut progress, cancel: &cancel, ffmpeg: None };
        crate::convert(req, &mut ctx)
    }

    fn req(inputs: Vec<PathBuf>, output: PathBuf, to: &str) -> Request {
        Request { inputs, output, to: to.into(), opts: Options::default() }
    }

    const T: i64 = 1_700_000_000; // 2023-11-14 22:13:20 UTC

    /// A zip with a folder, two files, an empty one and (optionally) an entry trying to climb out.
    fn make_zip(path: &Path, evil: bool) {
        let f = File::create(path).unwrap();
        let mut z = zip::ZipWriter::new(f);
        let o = zip::write::SimpleFileOptions::default().last_modified_time(unix_to_dos(T));
        z.add_directory("docs/", o).unwrap();
        z.start_file("docs/readme.txt", o).unwrap();
        z.write_all(b"hello archive").unwrap();
        z.start_file("big.bin", o).unwrap();
        let big: Vec<u8> = (0..300_000u32).map(|i| (i * 7 % 251) as u8).collect();
        z.write_all(&big).unwrap();
        z.start_file("empty.txt", o).unwrap();
        if evil {
            z.start_file("../evil.txt", o).unwrap();
            z.write_all(b"gotcha").unwrap();
            z.start_file("/abs.txt", o).unwrap();
            z.write_all(b"gotcha").unwrap();
        }
        z.finish().unwrap();
    }

    /// (name, contents, mtime) of every file, sorted; folders as (name/, empty).
    fn list(path: &Path) -> Vec<(String, Vec<u8>, Option<i64>)> {
        let from = catalog::format_of(path).unwrap().id;
        let mut out = Vec::new();
        let mut visit = |m: Option<Meta>, data: &mut dyn Read| -> Result<()> {
            let m = m.expect("safe names only");
            let mut v = Vec::new();
            data.read_to_end(&mut v).unwrap();
            out.push((if m.dir { format!("{}/", m.name) } else { m.name }, v, m.mtime));
            Ok(())
        };
        let src = BufReader::new(File::open(path).unwrap());
        let mut links = 0;
        match from {
            "zip" => read_zip(src, &mut visit, &mut links).unwrap(),
            "7z" => read_7z(src, &mut visit).unwrap(),
            "tar" => read_tar(src, &mut visit, &mut links).unwrap(),
            "tgz" => read_tar(flate2::read::GzDecoder::new(src), &mut visit, &mut links).unwrap(),
            _ => unreachable!(),
        }
        out.sort();
        out
    }

    #[test]
    fn round_trip_keeps_contents_and_times() {
        let d = tempfile::tempdir().unwrap();
        let zip = d.path().join("src.zip");
        make_zip(&zip, false);
        let first = list(&zip);
        assert_eq!(first.len(), 4);
        let mut prev = zip;
        for (name, to) in [("a.7z", "7z"), ("b.tar", "tar"), ("c.tar.gz", "tgz"), ("d.zip", "zip")] {
            let out = d.path().join(name);
            let o = run(&req(vec![prev.clone()], out.clone(), to)).unwrap_or_else(|e| panic!("{to}: {e}"));
            assert!(o.note.is_none(), "{to}: {:?}", o.note);
            assert_eq!(o.bytes, fs::metadata(&out).unwrap().len());
            let now = list(&out);
            let names: Vec<_> = now.iter().map(|e| e.0.clone()).collect();
            assert_eq!(names, vec!["big.bin", "docs/", "docs/readme.txt", "empty.txt"], "{to}");
            for (a, b) in first.iter().zip(&now) {
                assert_eq!(a.1, b.1, "{to}: {} contents", a.0);
                if !a.0.ends_with('/') {
                    assert_eq!(b.2, Some(T), "{to}: {} time", a.0);
                }
            }
            prev = out;
        }
    }

    #[test]
    fn unsafe_entries_are_skipped() {
        let d = tempfile::tempdir().unwrap();
        let zip = d.path().join("evil.zip");
        make_zip(&zip, true);
        let out = d.path().join("clean.tar");
        let o = run(&req(vec![zip], out.clone(), "tar")).unwrap();
        assert_eq!(o.note.as_deref(), Some("2 entries with unsafe paths were skipped"));
        let names: Vec<_> = list(&out).into_iter().map(|e| e.0).collect();
        assert!(!names.iter().any(|n| n.contains("evil") || n.contains("abs")), "{names:?}");
        assert_eq!(names.len(), 4);
        assert_eq!(safe_name("a/./b\\c", true).as_deref(), Some("a/b/c"));
        assert_eq!(safe_name("C:\\x", true), None);
        assert_eq!(safe_name("a/../../b", false), None);
    }

    #[test]
    fn pack_folder_and_files() {
        let d = tempfile::tempdir().unwrap();
        let photos = d.path().join("Photos");
        fs::create_dir_all(photos.join("2024/empty")).unwrap();
        fs::write(photos.join("2024/a.jpg"), b"jpeg bytes").unwrap();
        fs::write(photos.join("cover.png"), b"png bytes").unwrap();
        let other = d.path().join("other");
        fs::create_dir(&other).unwrap();
        fs::write(other.join("cover.png"), b"second").unwrap();
        fs::write(d.path().join("notes.txt"), b"notes").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&photos, photos.join("2024/loop")).unwrap();
        for to in ["zip", "7z", "tar", "tgz"] {
            let out = d.path().join(format!("pack.{}", catalog::out_ext(to)));
            let inputs = vec![photos.clone(), d.path().join("notes.txt"), other.join("cover.png")];
            let o = run(&Request { inputs, output: out.clone(), to: to.into(), opts: Options { level: Some(9), ..Default::default() } })
                .unwrap_or_else(|e| panic!("{to}: {e}"));
            assert!(o.note.is_none(), "{to}: {:?}", o.note);
            let entries = list(&out);
            let names: Vec<_> = entries.iter().map(|e| e.0.as_str()).collect();
            assert_eq!(
                names,
                vec![
                    "Photos/",
                    "Photos/2024/",
                    "Photos/2024/a.jpg",
                    "Photos/2024/empty/",
                    "Photos/cover.png",
                    "cover.png",
                    "notes.txt"
                ],
                "{to}"
            );
            assert_eq!(entries[2].1, b"jpeg bytes");
            assert_eq!(entries[5].1, b"second");
        }
    }

    #[test]
    fn pack_same_names() {
        let d = tempfile::tempdir().unwrap();
        for sub in ["x", "y"] {
            fs::create_dir(d.path().join(sub)).unwrap();
            fs::write(d.path().join(sub).join("a.txt"), sub).unwrap();
        }
        let out = d.path().join("same.zip");
        let inputs = vec![d.path().join("x/a.txt"), d.path().join("y/a.txt")];
        run(&req(inputs, out.clone(), "zip")).unwrap();
        let entries = list(&out);
        assert_eq!(entries.iter().map(|e| e.0.as_str()).collect::<Vec<_>>(), vec!["a (2).txt", "a.txt"]);
        assert_eq!(entries[0].1, b"y");
    }

    #[test]
    fn exists_and_cancelled() {
        let d = tempfile::tempdir().unwrap();
        let zip = d.path().join("src.zip");
        make_zip(&zip, false);
        let out = d.path().join("taken.7z");
        fs::write(&out, b"mine").unwrap();
        assert_eq!(run(&req(vec![zip.clone()], out.clone(), "7z")).unwrap_err(), "exists");
        assert_eq!(fs::read(&out).unwrap(), b"mine");

        for to in ["7z", "tgz"] {
            let out = d.path().join(format!("never.{}", catalog::out_ext(to)));
            let cancel = AtomicBool::new(true);
            let mut progress = |_p: f32| {};
            let mut ctx = Ctx { progress: &mut progress, cancel: &cancel, ffmpeg: None };
            assert_eq!(crate::convert(&req(vec![zip.clone()], out.clone(), to), &mut ctx).unwrap_err(), "cancelled");
            assert!(!out.exists() && !util::temp_for(&out).exists());
            // packing too
            let mut ctx = Ctx { progress: &mut progress, cancel: &cancel, ffmpeg: None };
            assert_eq!(crate::convert(&req(vec![zip.clone(), zip.clone()], out.clone(), to), &mut ctx).unwrap_err(), "cancelled");
            assert!(!out.exists() && !util::temp_for(&out).exists());
        }
    }

    #[test]
    fn not_an_archive() {
        let d = tempfile::tempdir().unwrap();
        let fake = d.path().join("fake.zip");
        fs::write(&fake, b"this is not a zip").unwrap();
        let out = d.path().join("x.tar");
        let e = run(&req(vec![fake], out.clone(), "tar")).unwrap_err();
        assert!(e.starts_with("bad_input"), "{e}");
        assert!(!out.exists() && !util::temp_for(&out).exists());
    }

    #[test]
    fn dates() {
        for t in [0i64, 315_532_800, T, 951_782_400, 4_102_444_800] {
            let (y, m, dd) = civil_from_days(t.div_euclid(86_400));
            assert_eq!(days_from_civil(y, m, dd), t.div_euclid(86_400));
        }
        assert_eq!(dos_to_unix(unix_to_dos(T)), Some(T));
        assert_eq!(dos_to_unix(unix_to_dos(0)), Some(315_532_800)); // before 1980: 1980-01-01
    }
}

// StellarConvert · the app. The interface (../src) is plain HTML/CSS/JS drawn by the system's webview; what touches
// the disk is here: the files the person adds (dropped, picked, or sent with right click > Convert with StellarConvert),
// the conversions (jobs.rs runs the engine, engine/, on a pool of threads), FFmpeg (ffmpeg.rs), iPhone photos
// (photo.rs), the sounds (sound.rs) and the app's own updates (update.rs).
//
// What may be read and written: only files the person added are read, and results are only written as NEW files,
// beside the file they come from or in a folder the person chose. Nothing that exists is ever replaced.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ffmpeg;
mod jobs;
mod photo;
mod sound;
mod update;

use serde::Serialize;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, State};

/// The most files one drop or one folder adds (a whole disk dropped by mistake stops here).
const MAX_ADD: usize = 5000;

/// Files waiting to be added to the list: the ones StellarConvert was started with, and the ones another start sent
/// (Explorer starts it once per file when several are converted from the right-click menu). The interface takes them.
#[derive(Default)]
pub struct Pending(Mutex<Vec<String>>);

/// What the person gave StellarConvert: files it may read, folders it may write new files into.
#[derive(Default)]
pub struct Allowed {
    files: Mutex<HashSet<String>>,
    folders: Mutex<Vec<String>>,
}

/// One spelling per path (Windows paths are compared without case and with backslashes).
pub fn key(p: &str) -> String {
    let s = p.trim_end_matches(['\\', '/']).to_string();
    if cfg!(windows) { s.replace('/', "\\").to_lowercase() } else { s }
}

/// A path with a `..` in it: under a folder by its spelling, it could lead out of it. On Windows a part made only of
/// dots and spaces counts too (Windows drops trailing dots and spaces, so `.. ` can mean `..`).
fn climbs(p: &str) -> bool {
    p.split(['\\', '/']).any(|part| if cfg!(windows) { !part.is_empty() && part.trim_end_matches(['.', ' ']).is_empty() } else { part == ".." })
}

impl Allowed {
    pub fn allow_file(&self, p: &str) {
        if let Ok(mut f) = self.files.lock() {
            f.insert(key(p));
        }
    }
    pub fn allow_folder(&self, p: &str) {
        if let Ok(mut f) = self.folders.lock() {
            let k = key(p);
            if !f.contains(&k) {
                f.push(k);
            }
        }
    }
    pub fn may_read(&self, p: &str) -> bool {
        self.files.lock().map(|f| f.contains(&key(p))).unwrap_or(false)
    }
    /// New files may be made in the folder of a file that was added, or in (or under) a folder the person chose.
    pub fn may_write_in(&self, dir: &str) -> bool {
        let k = key(dir);
        if climbs(&k) {
            return false;
        }
        let sep = if cfg!(windows) { "\\" } else { "/" };
        if self.folders.lock().map(|d| d.iter().any(|f| k == *f || k.starts_with(&format!("{f}{sep}")))).unwrap_or(false) {
            return true;
        }
        self.files.lock().map(|f| f.iter().any(|file| Path::new(file).parent().map(|p| key(&p.to_string_lossy()) == k).unwrap_or(false))).unwrap_or(false)
    }
}

pub fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn millis(md: &fs::Metadata) -> u64 {
    md.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// A file in the list.
#[derive(Serialize)]
struct Item {
    path: String,
    name: String,
    /// the folder it is in
    dir: String,
    size: u64,
    modified: u64,
    /// its format id (catalog.rs), or none when StellarConvert doesn't convert it
    format: Option<&'static str>,
    /// it came from inside a folder that was added: the folder's name, to group them
    from: Option<String>,
}

/// Hidden things are not added from a folder: dot files; on Windows the hidden or system attribute.
fn hidden(name: &str, _md: &fs::Metadata) -> bool {
    if name.starts_with('.') {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if _md.file_attributes() & (0x2 | 0x4) != 0 {
            return true;
        }
    }
    false
}

fn item(p: &Path, md: &fs::Metadata, from: Option<String>) -> Item {
    Item {
        path: p.to_string_lossy().into_owned(),
        name: p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        dir: p.parent().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default(),
        size: md.len(),
        modified: millis(md),
        format: engine::catalog::format_of(p).map(|f| f.id),
        from,
    }
}

/// The files at these paths, ready for the list: a folder adds the files inside it (and inside its folders), the
/// ones StellarConvert can convert. Every file listed may then be read and converted beside itself.
#[tauri::command(async)]
fn add_paths(paths: Vec<String>, allowed: State<'_, Allowed>) -> Vec<Item> {
    let mut out = Vec::new();
    for p in paths {
        if out.len() >= MAX_ADD {
            break;
        }
        let path = PathBuf::from(&p);
        let Ok(md) = fs::metadata(&path) else { continue };
        if md.is_file() {
            allowed.allow_file(&p);
            out.push(item(&path, &md, None));
        } else if md.is_dir() {
            let from = path.file_name().map(|n| n.to_string_lossy().into_owned());
            let mut stack = vec![path.clone()];
            let mut seen = 0usize;
            while let Some(dir) = stack.pop() {
                let Ok(rd) = fs::read_dir(&dir) else { continue };
                let mut entries: Vec<_> = rd.flatten().collect();
                entries.sort_by_key(|e| e.file_name());
                for e in entries {
                    seen += 1;
                    if out.len() >= MAX_ADD || seen > 200_000 {
                        break;
                    }
                    let name = e.file_name().to_string_lossy().into_owned();
                    let Ok(md) = e.metadata() else { continue };
                    if hidden(&name, &md) || md.file_type().is_symlink() {
                        continue;
                    }
                    if md.is_dir() {
                        stack.push(e.path());
                    } else if engine::catalog::format_of(&e.path()).is_some() {
                        let ep = e.path();
                        allowed.allow_file(&ep.to_string_lossy());
                        out.push(item(&ep, &md, from.clone()));
                    }
                }
            }
        }
    }
    out
}

/// The formats StellarConvert knows (engine/src/catalog.rs).
#[tauri::command]
fn formats() -> &'static [engine::catalog::Format] {
    engine::catalog::FORMATS
}

/// The files StellarConvert was started with, or that another start sent since the last time this was asked.
#[tauri::command]
fn take_pending(pending: State<'_, Pending>) -> Vec<String> {
    pending.0.lock().map(|mut v| std::mem::take(&mut *v)).unwrap_or_default()
}

/// The folder dialog, in the app: new files may then be written in the folder the person chooses.
#[tauri::command(async)]
fn pick_folder(app: AppHandle, window: tauri::Window, title: Option<String>, allowed: State<'_, Allowed>) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    #[allow(unused_mut)]
    let mut d = app.dialog().file().set_title(title.unwrap_or_default());
    #[cfg(any(windows, target_os = "macos"))]
    {
        d = d.set_parent(&window);
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    let _ = &window;
    let Some(chosen) = d.blocking_pick_folder().and_then(|f| f.into_path().ok()) else {
        return Ok(None);
    };
    let chosen = chosen.to_string_lossy().into_owned();
    allowed.allow_folder(&chosen);
    Ok(Some(chosen))
}

/// A file the person added, read whole (a PDF whose pages the interface draws with pdf.js).
#[tauri::command(async)]
fn read_bytes(path: String, allowed: State<'_, Allowed>) -> Result<tauri::ipc::Response, String> {
    if !allowed.may_read(&path) {
        return Err("not_allowed".into());
    }
    Ok(tauri::ipc::Response::new(engine::util::read(Path::new(&path))?))
}

/// "%C3%A1" back to "á": a path sent with bytes travels in a header, which only carries ASCII.
fn pct_decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            out.push(u8::from_str_radix(std::str::from_utf8(b.get(i + 1..i + 3)?).ok()?, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// A result the interface made itself (a PDF's pages drawn by pdf.js), sent as the request's body: written as a new
/// file, in a folder where results may go, under a name nothing has (a number is added: "name (2).png"). Its folder is
/// made when it is a new one inside such a folder ("Report (pages)"). Answers the path it was written to.
#[tauri::command]
async fn write_result(request: tauri::ipc::Request<'_>, allowed: State<'_, Allowed>, made: State<'_, jobs::Made>) -> Result<String, String> {
    let raw = request.headers().get("x-path").and_then(|v| v.to_str().ok()).ok_or("bad_path")?;
    let path = PathBuf::from(pct_decode(raw).ok_or("bad_path")?);
    if !path.is_absolute() {
        return Err("bad_path".into());
    }
    let dir = path.parent().ok_or("bad_path")?.to_path_buf();
    // the folder itself, or the one it is made in, must be a place results may go
    let ok = allowed.may_write_in(&dir.to_string_lossy()) || dir.parent().map(|p| allowed.may_write_in(&p.to_string_lossy())).unwrap_or(false);
    if !ok {
        return Err("not_allowed".into());
    }
    let tauri::ipc::InvokeBody::Raw(data) = request.body() else {
        return Err("bad_body".into());
    };
    let data = data.clone();
    let out = tauri::async_runtime::spawn_blocking(move || -> Result<PathBuf, String> {
        fs::create_dir_all(&dir).map_err(err)?;
        let target = jobs::free_name(&path);
        engine::util::write_bytes(&target, &data)?;
        Ok(target)
    })
    .await
    .map_err(err)??;
    let s = out.to_string_lossy().into_owned();
    made.add(&s);
    Ok(s)
}

/// Shows the file in the system's file manager.
#[tauri::command(async)]
fn reveal(path: String) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("explorer").raw_arg(format!("/select,\"{}\"", path.replace('"', ""))).spawn().map_err(err)?;
    }
    #[cfg(target_os = "macos")]
    reap(std::process::Command::new("open").args(["-R", &path]).spawn().map_err(err)?);
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        // the folder the file is in, and only a folder that is there (xdg-open opens whatever it is given)
        let p = Path::new(&path);
        let dir = if p.is_dir() { Some(p) } else { p.parent() };
        let dir = dir.filter(|d| d.is_absolute() && d.is_dir()).ok_or_else(|| "bad_path".to_string())?;
        reap(std::process::Command::new("xdg-open").arg(dir).spawn().map_err(err)?);
    }
    Ok(())
}

/// Opens a result StellarConvert made with the app the system uses for it. Only results: a page can't make it run
/// anything else.
#[tauri::command(async)]
fn open_result(app: AppHandle, path: String, made: State<'_, jobs::Made>) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    if !made.has(&path) {
        return Err("not_allowed".into());
    }
    app.opener().open_path(path, None::<&str>).map_err(err)
}

/// Waits for a helper program on a thread of its own, so it doesn't stay behind as a zombie process until StellarConvert
/// closes.
#[cfg(unix)]
fn reap(mut child: std::process::Child) {
    std::thread::spawn(move || {
        let _ = child.wait();
    });
}

/// A small picture of a file in the list (a picture, an iPhone photo on Windows): a JPEG at most `size` pixels on its
/// longer side. Empty when there is nothing to show (not a picture, or it can't be decoded).
#[tauri::command(async)]
fn thumb(path: String, size: Option<u32>, allowed: State<'_, Allowed>) -> Result<tauri::ipc::Response, String> {
    thumb_bytes(&path, size, &allowed).map(tauri::ipc::Response::new)
}

fn thumb_bytes(path: &str, size: Option<u32>, allowed: &Allowed) -> Result<Vec<u8>, String> {
    if !allowed.may_read(path) {
        return Err("not_allowed".into());
    }
    let size = size.unwrap_or(96).clamp(16, 512);
    let p = Path::new(path);
    let Some(f) = engine::catalog::format_of(p) else { return Ok(Vec::new()) };
    if f.kind != engine::catalog::Kind::Image || f.id == "svg" {
        return Ok(Vec::new());
    }
    let md = fs::metadata(p).map_err(err)?;
    if md.len() > 200 * 1024 * 1024 {
        return Ok(Vec::new());
    }
    let img = if f.system {
        match photo::decode_path(p) {
            Ok(jpeg) => image::load_from_memory_with_format(&jpeg, image::ImageFormat::Jpeg).ok(),
            Err(_) => None,
        }
    } else {
        image::ImageReader::open(p).ok().and_then(|r| r.with_guessed_format().ok()).and_then(|r| r.decode().ok())
    };
    let Some(img) = img else { return Ok(Vec::new()) };
    let small = img.thumbnail(size, size).to_rgb8();
    let mut buf = std::io::Cursor::new(Vec::new());
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, 80).encode_image(&small).map_err(err)?;
    Ok(buf.into_inner())
}

/// Another start while StellarConvert runs (right click > Convert with StellarConvert on more files): its files join
/// the list of the running one, which comes forward.
fn second_start(app: &AppHandle, argv: Vec<String>, cwd: String) {
    let files: Vec<String> = argv
        .into_iter()
        .skip(1)
        .filter(|a| !a.starts_with('-'))
        .map(|f| {
            let p = PathBuf::from(&f);
            if p.is_relative() && !cwd.is_empty() { PathBuf::from(&cwd).join(p).to_string_lossy().into_owned() } else { f }
        })
        .collect();
    if !files.is_empty() {
        if let Ok(mut v) = app.state::<Pending>().0.lock() {
            v.extend(files);
        }
        let _ = app.emit("pending", ());
    }
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

/// The window shows itself once its page has painted (no white flash); if the page never says so, it shows anyway.
fn show_later(w: tauri::WebviewWindow) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(4));
        let _ = w.show();
    });
}

fn main() {
    // the updater (update.rs): a copy of this program in the update folder that runs the new installer; no window
    #[cfg(windows)]
    {
        let args: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
        if args.first().map(String::as_str) == Some("--sc-update") {
            std::process::exit(update::run_helper(&args[1..]));
        }
    }
    let files: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned())
        .filter(|a| !a.starts_with('-'))
        .map(|f| {
            let p = PathBuf::from(&f);
            if p.is_relative() { std::env::current_dir().map(|d| d.join(&p).to_string_lossy().into_owned()).unwrap_or(f) } else { f }
        })
        .collect();
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, argv, cwd| second_start(app, argv, cwd)))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(Pending(Mutex::new(files)))
        .manage(Allowed::default())
        .manage(jobs::Made::default())
        .manage(jobs::Queue::default())
        .manage(ffmpeg::Ffmpeg::default())
        .manage(sound::Sounds::start())
        .manage(update::Updater::default())
        .invoke_handler(tauri::generate_handler![
            add_paths,
            formats,
            take_pending,
            pick_folder,
            read_bytes,
            write_result,
            reveal,
            open_result,
            thumb,
            jobs::convert_start,
            jobs::convert_cancel,
            jobs::convert_workers,
            jobs::media_info,
            ffmpeg::ffmpeg_status,
            ffmpeg::ffmpeg_download,
            ffmpeg::ffmpeg_cancel,
            ffmpeg::ffmpeg_choose,
            ffmpeg::ffmpeg_remove,
            sound::play_sound,
            sound::preload_sounds,
            update::update_check,
            update::update_download,
            update::update_state,
            update::update_cancel,
            update::update_staged,
            update::update_install,
            update::update_after
        ])
        .setup(|app| {
            update::cleanup(app.handle().clone());
            ffmpeg::init(app.handle());
            jobs::cleanup_temp();
            if let Some(w) = app.get_webview_window("main") {
                show_later(w);
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("StellarConvert could not start")
        // the last window closed: work still running stops (nothing half written stays), and the closing sound
        // (sound.rs) finishes before the process ends
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                app.state::<jobs::Queue>().cancel_all();
                app.state::<sound::Sounds>().wait_quiet(Duration::from_millis(1500));
            }
        });
}

//! FFmpeg, which converts sound and video. It is not shipped inside StellarConvert (it would make the app ten times
//! bigger for people who only convert pictures and tables): it is looked for, in this order,
//!   1. the one the person chose (Settings > Conversion > FFmpeg > Choose), remembered in ffmpeg.json;
//!   2. the one StellarConvert downloaded (Windows: the app's data folder, `ffmpeg\ffmpeg.exe`);
//!   3. an ffmpeg beside the program (the portable copy, with ffmpeg.exe next to it);
//!   4. the system's: PATH, and on macOS Homebrew's and MacPorts' folders (an app opened from the Finder gets no
//!      PATH from the shell).
//!
//! On Windows, when none is there, the person can download it from the app: the latest stable build of BtbN's
//! FFmpeg-Builds on GitHub (the same builds many open-source apps use), checked against the SHA-256 that release
//! publishes, and only ffmpeg.exe is kept. On macOS and Linux the system's package manager is the right way
//! (`brew install ffmpeg`, `sudo apt install ffmpeg`...): the app says so.

use serde::{Deserialize, Serialize};
#[cfg(windows)]
use sha2::{Digest, Sha256};
use std::fs;
#[cfg(windows)]
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
#[cfg(windows)]
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

const EXE: &str = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };
/// the builds' releases, asked once per download
#[cfg(windows)]
const BUILDS_API: &str = "https://api.github.com/repos/BtbN/FFmpeg-Builds/releases/latest";
#[cfg(windows)]
const BUILDS_PREFIX: &str = "https://github.com/BtbN/FFmpeg-Builds/releases/download/";
#[cfg(windows)]
const HOSTS: [&str; 3] = ["github.com", "objects.githubusercontent.com", "release-assets.githubusercontent.com"];
#[cfg(windows)]
const MAX_ZIP: u64 = 600 * 1024 * 1024;

#[derive(Clone, Serialize, Default)]
pub struct Status {
    /// the ffmpeg in use, if any
    pub path: Option<String>,
    /// "chosen", "downloaded", "beside", "system"
    pub source: Option<String>,
    /// its first line ("ffmpeg version 7.1 ...")
    pub version: Option<String>,
    /// StellarConvert can download it here (Windows)
    pub can_download: bool,
    /// a download running: "find", "download", "check", "unpack"
    pub busy: Option<String>,
    pub done: u64,
    pub total: u64,
    /// the last download's error, if it failed
    pub error: Option<String>,
}

#[derive(Default)]
pub struct Ffmpeg {
    st: Mutex<Status>,
    cancel: AtomicBool,
}

#[derive(Serialize, Deserialize, Default)]
struct Config {
    chosen: Option<String>,
}

fn data_dir(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_local_data_dir().ok()
}
fn config_path(app: &AppHandle) -> Option<PathBuf> {
    data_dir(app).map(|d| d.join("ffmpeg.json"))
}
fn downloaded_path(app: &AppHandle) -> Option<PathBuf> {
    data_dir(app).map(|d| d.join("ffmpeg").join(EXE))
}
fn read_config(app: &AppHandle) -> Config {
    config_path(app).and_then(|p| fs::read(p).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}
fn write_config(app: &AppHandle, c: &Config) {
    if let Some(p) = config_path(app) {
        if let Some(d) = p.parent() {
            let _ = fs::create_dir_all(d);
        }
        let _ = fs::write(p, serde_json::to_vec_pretty(c).unwrap_or_default());
    }
}

/// A command with no console window on Windows.
pub fn command(exe: &Path) -> std::process::Command {
    #[allow(unused_mut)]
    let mut c = std::process::Command::new(exe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    c
}

/// The first line `ffmpeg -version` prints, when this is an FFmpeg that runs.
fn version_of(exe: &Path) -> Option<String> {
    if !exe.is_file() {
        return None;
    }
    let out = command(exe).arg("-version").stdin(std::process::Stdio::null()).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let first = text.lines().next()?.trim().to_string();
    if out.status.success() && first.to_ascii_lowercase().starts_with("ffmpeg version") {
        Some(first.chars().take(160).collect())
    } else {
        None
    }
}

fn on_path() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).map(|d| d.join(EXE)).collect()).unwrap_or_default();
    if cfg!(target_os = "macos") {
        for d in ["/opt/homebrew/bin", "/usr/local/bin", "/opt/local/bin"] {
            v.push(Path::new(d).join(EXE));
        }
    } else if cfg!(unix) {
        for d in ["/usr/bin", "/usr/local/bin", "/snap/bin"] {
            v.push(Path::new(d).join(EXE));
        }
    }
    v
}

/// Looks for FFmpeg again (the order at the top of this file) and remembers what it found.
fn locate(app: &AppHandle) -> Status {
    let mut candidates: Vec<(PathBuf, &str)> = Vec::new();
    if let Some(c) = read_config(app).chosen {
        candidates.push((PathBuf::from(c), "chosen"));
    }
    if let Some(p) = downloaded_path(app) {
        candidates.push((p, "downloaded"));
    }
    if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) {
        candidates.push((dir.join(EXE), "beside"));
    }
    for p in on_path() {
        candidates.push((p, "system"));
    }
    let mut st = Status { can_download: cfg!(windows), ..Default::default() };
    for (p, source) in candidates {
        if let Some(v) = version_of(&p) {
            st.path = Some(p.to_string_lossy().into_owned());
            st.source = Some(source.into());
            st.version = Some(v);
            break;
        }
    }
    st
}

/// Called once at start, on a thread: the first conversion doesn't wait for the search.
pub fn init(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let found = locate(&app);
        let f = app.state::<Ffmpeg>();
        if let Ok(mut st) = f.st.lock() {
            if st.busy.is_none() {
                *st = found;
            }
        }
        let _ = app.emit("ffmpeg", f.snapshot());
    });
}

impl Ffmpeg {
    pub fn snapshot(&self) -> Status {
        self.st.lock().map(|s| s.clone()).unwrap_or_default()
    }
    /// The FFmpeg conversions use, if there is one.
    pub fn path(&self) -> Option<PathBuf> {
        self.st.lock().ok().and_then(|s| s.path.clone()).map(PathBuf::from)
    }
    fn set(&self, app: &AppHandle, f: impl FnOnce(&mut Status)) {
        if let Ok(mut st) = self.st.lock() {
            f(&mut st);
        }
        let _ = app.emit("ffmpeg", self.snapshot());
    }
}

/// What FFmpeg StellarConvert uses (and a fresh search when `refresh`).
#[tauri::command(async)]
pub fn ffmpeg_status(app: AppHandle, ff: State<'_, Ffmpeg>, refresh: Option<bool>) -> Status {
    if refresh.unwrap_or(false) && ff.snapshot().busy.is_none() {
        let found = locate(&app);
        ff.set(&app, |st| *st = found);
    }
    ff.snapshot()
}

/// The person points at an ffmpeg program themselves.
#[tauri::command(async)]
pub fn ffmpeg_choose(app: AppHandle, window: tauri::Window, ff: State<'_, Ffmpeg>, title: Option<String>) -> Result<Status, String> {
    use tauri_plugin_dialog::DialogExt;
    #[allow(unused_mut)]
    let mut d = app.dialog().file().set_title(title.unwrap_or_default());
    if cfg!(windows) {
        d = d.add_filter("FFmpeg", &["exe"]);
    }
    #[cfg(any(windows, target_os = "macos"))]
    {
        d = d.set_parent(&window);
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    let _ = &window;
    let Some(p) = d.blocking_pick_file().and_then(|f| f.into_path().ok()) else {
        return Ok(ff.snapshot());
    };
    if version_of(&p).is_none() {
        return Err("not_ffmpeg".into());
    }
    write_config(&app, &Config { chosen: Some(p.to_string_lossy().into_owned()) });
    let found = locate(&app);
    ff.set(&app, |st| *st = found);
    Ok(ff.snapshot())
}

/// Forgets the chosen one and deletes the downloaded one; then looks again (the system's may remain).
#[tauri::command(async)]
pub fn ffmpeg_remove(app: AppHandle, ff: State<'_, Ffmpeg>) -> Status {
    write_config(&app, &Config::default());
    if let Some(p) = downloaded_path(&app) {
        if let Some(dir) = p.parent() {
            let _ = fs::remove_dir_all(dir);
        }
    }
    let found = locate(&app);
    ff.set(&app, |st| *st = found);
    ff.snapshot()
}

#[tauri::command]
pub fn ffmpeg_cancel(ff: State<'_, Ffmpeg>) {
    ff.cancel.store(true, Ordering::Relaxed);
}

/// Downloads FFmpeg (Windows). Progress comes as "ffmpeg" events; the answer is the new status.
#[tauri::command(async)]
pub fn ffmpeg_download(app: AppHandle, ff: State<'_, Ffmpeg>) -> Result<Status, String> {
    if ff.snapshot().busy.is_some() {
        return Err("busy".into());
    }
    ff.cancel.store(false, Ordering::Relaxed);
    ff.set(&app, |st| {
        st.busy = Some("find".into());
        st.done = 0;
        st.total = 0;
        st.error = None;
    });
    let res = download(&app, &ff);
    let found = locate(&app);
    ff.set(&app, |st| {
        *st = found;
        st.error = res.as_ref().err().cloned();
    });
    res.map(|_| ff.snapshot())
}

#[cfg(not(windows))]
fn download(_: &AppHandle, _: &Ffmpeg) -> Result<(), String> {
    Err("use_system".into())
}

#[cfg(windows)]
fn agent(read_secs: u64) -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(read_secs))
        .https_only(true)
        .redirects(0)
        .user_agent(&format!("StellarConvert/{}", env!("CARGO_PKG_VERSION")))
        .build()
}

#[cfg(windows)]
fn allowed(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else { return false };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("").to_ascii_lowercase();
    HOSTS.contains(&host.as_str())
}

/// A file of the builds' releases, following GitHub's redirects by hand (only its own hosts).
#[cfg(windows)]
fn open(url: &str) -> Result<ureq::Response, String> {
    if !url.starts_with(BUILDS_PREFIX) {
        return Err("blocked".into());
    }
    let agent = agent(60);
    let mut url = url.to_string();
    for _ in 0..6 {
        if !allowed(&url) {
            return Err("blocked".into());
        }
        let resp = agent.get(&url).call().map_err(|e| format!("web: {e}"))?;
        let status = resp.status();
        if (300..400).contains(&status) {
            url = resp.header("location").ok_or("web: bad redirect")?.to_string();
            continue;
        }
        if status != 200 {
            return Err(format!("web: HTTP {status}"));
        }
        return Ok(resp);
    }
    Err("web: too many redirects".into())
}

#[cfg(windows)]
#[derive(Deserialize)]
struct Release {
    assets: Vec<Asset>,
}
#[cfg(windows)]
#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

/// The newest stable build for this PC: "ffmpeg-n7.1-latest-win64-gpl-7.1.zip" (the highest version), or the
/// master build when the release has no stable one.
#[cfg(windows)]
fn pick(assets: &[Asset]) -> Option<&Asset> {
    let arch = if cfg!(target_arch = "aarch64") { "winarm64" } else { "win64" };
    let suffix = format!("-latest-{arch}-gpl-");
    let ver = |n: &str| -> Option<Vec<u32>> {
        let rest = n.strip_prefix("ffmpeg-n")?;
        let (v, tail) = rest.split_once(&suffix)?;
        if !tail.ends_with(".zip") || tail.contains("shared") {
            return None;
        }
        v.split('.').map(|x| x.parse().ok()).collect()
    };
    assets
        .iter()
        .filter_map(|a| ver(&a.name).map(|v| (v, a)))
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, a)| a)
        .or_else(|| assets.iter().find(|a| a.name == format!("ffmpeg-master-latest-{arch}-gpl.zip")))
}

#[cfg(windows)]
fn download(app: &AppHandle, ff: &Ffmpeg) -> Result<(), String> {
    let cancelled = || ff.cancel.load(Ordering::Relaxed);
    let resp = agent(15)
        .get(BUILDS_API)
        .set("Accept", "application/vnd.github+json")
        .set("X-GitHub-Api-Version", "2022-11-28")
        .call()
        .map_err(|e| format!("web: {e}"))?;
    let mut buf = Vec::new();
    resp.into_reader().take(4 * 1024 * 1024).read_to_end(&mut buf).map_err(|e| format!("web: {e}"))?;
    let rel: Release = serde_json::from_slice(&buf).map_err(|e| format!("web: {e}"))?;
    let asset = pick(&rel.assets).ok_or("web: no build for this PC")?;
    let sums = rel.assets.iter().find(|a| a.name == "checksums.sha256").ok_or("web: no checksums")?;
    let mut text = String::new();
    open(&sums.browser_download_url)?.into_reader().take(256 * 1024).read_to_string(&mut text).map_err(|e| format!("web: {e}"))?;
    let want = text
        .lines()
        .find_map(|l| {
            let mut it = l.split_whitespace();
            let (h, n) = (it.next()?, it.next()?);
            (n.trim_start_matches('*') == asset.name).then(|| h.to_ascii_lowercase())
        })
        .ok_or("web: no checksum for the build")?;
    if asset.size > MAX_ZIP {
        return Err("too_big".into());
    }

    let root = data_dir(app).ok_or("write: no data folder")?;
    let dir = root.join("ffmpeg");
    let part = root.join("ffmpeg-download.part");
    fs::create_dir_all(&root).map_err(|e| format!("write: {e}"))?;
    let total = asset.size;
    ff.set(app, |st| {
        st.busy = Some("download".into());
        st.total = total;
    });
    let result = (|| -> Result<(), String> {
        let mut r = open(&asset.browser_download_url)?.into_reader().take(MAX_ZIP + 1);
        let mut f = fs::File::create(&part).map_err(|e| format!("write: {e}"))?;
        let mut hasher = Sha256::new();
        let mut chunk = vec![0u8; 256 * 1024];
        let (mut done, mut last) = (0u64, 0u64);
        loop {
            if cancelled() {
                return Err("cancelled".into());
            }
            let n = r.read(&mut chunk).map_err(|e| format!("web: {e}"))?;
            if n == 0 {
                break;
            }
            hasher.update(&chunk[..n]);
            f.write_all(&chunk[..n]).map_err(|e| format!("write: {e}"))?;
            done += n as u64;
            if done - last > 1024 * 1024 {
                last = done;
                ff.set(app, |st| st.done = done);
            }
        }
        f.flush().map_err(|e| format!("write: {e}"))?;
        drop(f);
        ff.set(app, |st| st.busy = Some("check".into()));
        let got: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if got != want {
            return Err("web: the download is damaged (its checksum doesn't match)".into());
        }
        ff.set(app, |st| st.busy = Some("unpack".into()));
        let zf = fs::File::open(&part).map_err(|e| format!("read: {e}"))?;
        let mut zip = zip::ZipArchive::new(zf).map_err(|e| format!("read: {e}"))?;
        let idx = (0..zip.len())
            .find(|&i| zip.by_index(i).ok().and_then(|e| e.name().ok().map(|n| n.replace('\\', "/").ends_with("/bin/ffmpeg.exe"))).unwrap_or(false))
            .ok_or("read: no ffmpeg.exe in the download")?;
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).map_err(|e| format!("write: {e}"))?;
        let tmp = dir.join("ffmpeg.exe.part");
        {
            let mut entry = zip.by_index(idx).map_err(|e| format!("read: {e}"))?;
            let mut out = fs::File::create(&tmp).map_err(|e| format!("write: {e}"))?;
            std::io::copy(&mut entry, &mut out).map_err(|e| format!("write: {e}"))?;
        }
        fs::rename(&tmp, dir.join(EXE)).map_err(|e| format!("write: {e}"))?;
        // its license, beside it (FFmpeg's GPL build)
        if let Some(i) = (0..zip.len()).find(|&i| zip.by_index(i).ok().and_then(|e| e.name().ok().map(|n| n.ends_with("/LICENSE.txt"))).unwrap_or(false)) {
            if let Ok(mut e) = zip.by_index(i) {
                if let Ok(mut out) = fs::File::create(dir.join("LICENSE.txt")) {
                    let _ = std::io::copy(&mut e, &mut out);
                }
            }
        }
        Ok(())
    })();
    let _ = fs::remove_file(&part);
    if result.is_err() && !dir.join(EXE).is_file() {
        let _ = fs::remove_dir_all(&dir);
    }
    result
}

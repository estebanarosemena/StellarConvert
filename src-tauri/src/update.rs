//! StellarConvert's own updates, from the releases of its GitHub repository: StellarHub's updater
//! (stellarhub/engine/selfupdate.py) for this app. The interface (src/js/update.js) decides when; this does the work.
//!
//! How an update runs:
//!   1. `update_check` asks GitHub for the latest release (api.github.com, 15 s at most, offline or rate-limited: it
//!      says so and nothing else) and tells the interface what is new and whether this copy can install it.
//!   2. `update_download` downloads the release's installer (StellarConvert_<v>_x64-setup.exe) into the user's temporary
//!      folder (%TEMP%\StellarConvert-update), only from this repository's release files on github.com and the hosts
//!      GitHub sends its downloads to, over HTTPS, and checks it: its SHA-256 against the published .sha256 and its
//!      Ed25519 signature (below). It ends "ready" (the user asked: it installs now) or "staged" (a background
//!      download: it installs the next time StellarConvert opens).
//!   3. `update_install` checks it once more, leaves a note for after the update, starts the updater and closes the
//!      app. The updater is a copy of this program in that temporary folder (`--sc-update`), so no file of the install
//!      folder is in use: it waits for the app to be gone, checks the installer a last time while holding it open so
//!      nobody can change it, runs it silently (/SILENT: its small progress window, no questions; the folder, the
//!      shortcuts and the kinds of files chosen before are kept, as the installer does without /OPTIONS and /FILES),
//!      waits for it, and opens StellarConvert again, updated (or as it was if the installer did not finish). The app
//!      then says it was updated (`update_after`).
//!   An install for all users (Program Files) runs the installer with /ALLUSERS, and Windows asks for permission.
//!
//! Signed releases (StellarHub's scheme). A SHA-256 published next to the file proves nothing against a stolen GitHub
//! account (the thief uploads both), so what is trusted is an Ed25519 signature: each installer has a detached
//! <file>.sig (64 bytes) that signs a small text, the manifest:
//!     StellarConvert release / file: <name> / version: <X> / sha256: <hex of the file>
//! so a signature is tied to that file name, that version and those exact bytes (an old signed file can't be passed
//! off as a newer version). The maintainer signs each release on their PC with tools/release-sign.mjs (the release
//! workflow would too, only if given a STELLARCONVERT_RELEASE_KEY secret); TRUSTED_KEYS holds the public keys this app
//! accepts. A release without a valid
//! signature is never installed: the app only offers its page.
//!
//! The portable program and Linux are not replaced by the app: they are told about the new version and offered its
//! download page (StellarHub replaces its portable copy in place; StellarConvert's portable is a single .exe the user may
//! keep anywhere, under any name).

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager, State};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const API: &str = "https://api.github.com/repos/estebanarosemena/StellarConvert/releases/latest";
const RELEASES: &str = "https://github.com/estebanarosemena/StellarConvert/releases";
/// every file of a release starts here (this repository's releases on github.com)
const DOWNLOAD_PREFIX: &str = "https://github.com/estebanarosemena/StellarConvert/releases/download/";
/// where a release file may be fetched from: github.com, which redirects to GitHub's file hosts
const HOSTS: [&str; 3] = ["github.com", "objects.githubusercontent.com", "release-assets.githubusercontent.com"];
/// Public keys (hex, 32 bytes) whose signature makes a release acceptable. The owner's key comes from
/// `node tools/release-sign.mjs keygen`. To rotate: add the new key HERE, release it signed with the old one, and only
/// later drop the old key. Empty: no release is installed automatically (each is offered as its page).
pub const TRUSTED_KEYS: &[&str] = &[
    /* the maintainer's release key (2026-11-29), the same one that signs StellarVisor's releases, kept on the maintainer's PC like
       StellarHub's, never in CI. A signature names the product ("StellarConvert release"), so one made for StellarVisor
       never passes here */
    "ebf1e9ace32966758399b92b1d8ff0d338b103aed4926c80d076ce55741d21de",
];
/// the installer's AppId (packaging/StellarConvert.iss): its uninstall entry says where it installed StellarConvert
#[cfg(windows)]
const APP_ID: &str = "{604BF64D-8B08-4046-9AC4-1075225244CF}_is1";
const MAX_SETUP: u64 = 300 * 1024 * 1024;
const HELPER: &str = "StellarConvert-updater.exe";

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn cut(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}
fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

// ---------------------------------------------------------------- versions
/// "v1.16.0" -> [1, 16, 0, 0]; up to four numbers, anything after them (a "-beta") is ignored
pub fn parse_version(v: &str) -> Option<[u32; 4]> {
    let s = v.trim().trim_start_matches(['v', 'V']);
    let mut out = [0u32; 4];
    let mut n = 0;
    for part in s.split('.') {
        let digits: String = part.chars().take_while(|c| c.is_ascii_digit()).collect();
        if digits.is_empty() || n == 4 {
            break;
        }
        out[n] = digits.parse().ok()?;
        n += 1;
        if digits.len() != part.len() {
            break;
        }
    }
    if n == 0 { None } else { Some(out) }
}

/// true if version a is newer than version b
pub fn newer(a: &str, b: &str) -> bool {
    matches!((parse_version(a), parse_version(b)), (Some(x), Some(y)) if x > y)
}

fn setup_name(ver: &str) -> String {
    format!("StellarConvert_{ver}_x64-setup.exe")
}

// ---------------------------------------------------------------- signatures
/// the exact text that is signed for a release file: it binds the file name, the version and the content
pub fn manifest(name: &str, ver: &str, sha256_hex: &str) -> String {
    format!("StellarConvert release\nfile: {name}\nversion: {ver}\nsha256: {}\n", sha256_hex.to_ascii_lowercase())
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    if s.len() % 2 != 0 {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect()
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// true if sig (64 raw bytes) is a valid signature of this file's manifest by one of the keys
pub fn signature_ok(name: &str, ver: &str, sha256_hex: &str, sig: &[u8], keys: &[&str]) -> bool {
    let Ok(sig) = ed25519_compact::Signature::from_slice(sig) else { return false };
    let msg = manifest(name, ver, sha256_hex);
    keys.iter().any(|k| {
        unhex(k)
            .and_then(|b| ed25519_compact::PublicKey::from_slice(&b).ok())
            .map(|pk| pk.verify(msg.as_bytes(), &sig).is_ok())
            .unwrap_or(false)
    })
}

fn sha256_reader(mut r: impl Read) -> std::io::Result<String> {
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        match r.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => h.update(&buf[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
    Ok(hex(&h.finalize()))
}

// ---------------------------------------------------------------- what kind of copy this is
/* Portable and Machine are only told apart on Windows */
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// a development build: updated from the source code
    Source,
    /// Linux (.deb, AppImage): the system's packages or a new download
    Linux,
    /// the portable program: a single .exe anywhere
    Portable,
    /// installed for this user (%LOCALAPPDATA%\Programs): the installer needs no administrator rights
    User,
    /// installed for all users (Program Files): Windows asks for permission
    Machine,
}

impl Kind {
    fn mode(self) -> &'static str {
        match self {
            Kind::Source => "source",
            Kind::Linux => "linux",
            Kind::Portable => "portable",
            Kind::User => "direct",
            Kind::Machine => "uac",
        }
    }
    fn installs(self) -> bool {
        matches!(self, Kind::User | Kind::Machine)
    }
}

#[cfg(windows)]
fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf))
}

#[cfg(windows)]
fn norm(p: &Path) -> String {
    p.to_string_lossy().trim_end_matches(['\\', '/']).replace('/', "\\").to_lowercase()
}

/// the InstallLocation of the installer's uninstall entry, in HKLM (all users) or HKCU (this user)
#[cfg(windows)]
fn install_location(machine: bool) -> Option<String> {
    #[link(name = "advapi32")]
    extern "system" {
        fn RegGetValueW(key: isize, sub: *const u16, value: *const u16, flags: u32, ty: *mut u32, data: *mut core::ffi::c_void, len: *mut u32) -> i32;
    }
    const HKEY_CURRENT_USER: isize = 0x8000_0001u32 as i32 as isize;
    const HKEY_LOCAL_MACHINE: isize = 0x8000_0002u32 as i32 as isize;
    const RRF_RT_REG_SZ: u32 = 0x2;
    let w = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let sub = w(&format!("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\{APP_ID}"));
    let val = w("InstallLocation");
    let mut buf = vec![0u16; 1024];
    let mut len = (buf.len() * 2) as u32;
    let key = if machine { HKEY_LOCAL_MACHINE } else { HKEY_CURRENT_USER };
    let rc = unsafe { RegGetValueW(key, sub.as_ptr(), val.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut len) };
    if rc != 0 {
        return None;
    }
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..n]))
}

#[cfg(windows)]
fn kind() -> Kind {
    if cfg!(debug_assertions) {
        return Kind::Source;
    }
    let Some(dir) = exe_dir() else { return Kind::Portable };
    let here = norm(&dir);
    for machine in [true, false] {
        if let Some(loc) = install_location(machine) {
            if norm(Path::new(&loc)) == here {
                return if machine { Kind::Machine } else { Kind::User };
            }
        }
    }
    // no entry that names this folder: installed if the installer's uninstaller is next to it (UninstallFilesDir)
    if dir.join("uninstall").join("unins000.exe").is_file() {
        let pf = ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"]
            .iter()
            .filter_map(|k| std::env::var_os(k))
            .any(|p| here.starts_with(&format!("{}\\", norm(Path::new(&p)))));
        return if pf { Kind::Machine } else { Kind::User };
    }
    Kind::Portable
}

#[cfg(not(windows))]
fn kind() -> Kind {
    if cfg!(debug_assertions) { Kind::Source } else { Kind::Linux }
}

// ---------------------------------------------------------------- GitHub
#[derive(Deserialize)]
struct Release {
    tag_name: Option<String>,
    draft: Option<bool>,
    prerelease: Option<bool>,
    body: Option<String>,
    html_url: Option<String>,
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

/// the API: 15 s at most; GitHub's own redirects are followed, never to plain http
fn api_agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(15))
        .https_only(true)
        .redirects(3)
        .user_agent(&format!("StellarConvert-Updater/{VERSION}"))
        .build()
}

/// release files: each redirect is followed by hand (open), so only the allowed hosts are ever contacted
fn file_agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(30))
        .https_only(true)
        .redirects(0)
        .user_agent(&format!("StellarConvert-Updater/{VERSION}"))
        .build()
}

fn latest() -> Result<Release, String> {
    let resp = api_agent()
        .get(API)
        .set("Accept", "application/vnd.github+json")
        .set("X-GitHub-Api-Version", "2022-11-28")
        .call()
        .map_err(err)?;
    let mut buf = Vec::new();
    resp.into_reader().take(2 * 1024 * 1024).read_to_end(&mut buf).map_err(err)?;
    serde_json::from_slice(&buf).map_err(err)
}

/// https://<one of HOSTS>/..., nothing else (no other host, no port, no user name)
fn allowed(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else { return false };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("").to_ascii_lowercase();
    HOSTS.contains(&host.as_str())
}

/// a release file: the first address must be this repository's, every redirect an allowed host over HTTPS
fn open(url: &str) -> Result<ureq::Response, String> {
    if !url.starts_with(DOWNLOAD_PREFIX) {
        return Err("blocked".into());
    }
    let agent = file_agent();
    let mut url = url.to_string();
    for _ in 0..6 {
        if !allowed(&url) {
            return Err("blocked".into());
        }
        let resp = agent.get(&url).call().map_err(err)?;
        let status = resp.status();
        if (300..400).contains(&status) {
            url = resp.header("location").ok_or("bad_redirect")?.to_string();
            continue;
        }
        if status != 200 {
            return Err(format!("HTTP {status}"));
        }
        return Ok(resp);
    }
    Err("too_many_redirects".into())
}

fn get_small(url: &str, limit: u64) -> Result<Vec<u8>, String> {
    let mut buf = Vec::new();
    open(url)?.into_reader().take(limit).read_to_end(&mut buf).map_err(err)?;
    Ok(buf)
}

struct Info {
    #[cfg_attr(not(windows), allow(dead_code))]
    ver: String,
    name: String,
    url: String,
    size: u64,
    sig_url: String,
    sha_url: String,
}

/// the installer of a release for its own version, with its .sig and .sha256 (when they are there)
fn pick(rel: &Release, ver: &str) -> Option<Info> {
    let name = setup_name(ver);
    let find = |n: &str| rel.assets.iter().find(|a| a.name == n && a.browser_download_url.starts_with(DOWNLOAD_PREFIX));
    let setup = find(name.as_str())?;
    let url_of = |n: String| find(n.as_str()).map(|a| a.browser_download_url.clone()).unwrap_or_default();
    Some(Info {
        ver: ver.to_string(),
        url: setup.browser_download_url.clone(),
        size: setup.size,
        sig_url: url_of(format!("{name}.sig")),
        sha_url: url_of(format!("{name}.sha256")),
        name,
    })
}

#[derive(Serialize, Default)]
pub struct Check {
    ok: bool,
    current: String,
    /// how this copy updates: direct, uac, or page (only the release's page: see why)
    mode: String,
    newer: bool,
    latest: String,
    notes: String,
    url: String,
    date: String,
    size: u64,
    /// this kind of copy: source, linux, portable, direct (installed for this user) or uac (for all users)
    copy: String,
    /// why it is only the page: source, linux, portable, unsigned or noasset
    why: String,
    error: String,
}

fn check() -> Check {
    let k = kind();
    let mut out = Check { current: VERSION.into(), mode: k.mode().into(), copy: k.mode().into(), ..Default::default() };
    let rel = match latest() {
        Ok(r) => r,
        Err(e) => {
            out.error = cut(&e, 200);  // offline, GitHub down or rate-limited: say so, nothing else
            return out;
        }
    };
    out.ok = true;
    let ver = rel.tag_name.as_deref().unwrap_or("").trim().trim_start_matches(['v', 'V']).to_string();
    if rel.draft.unwrap_or(false) || rel.prerelease.unwrap_or(false) || !newer(&ver, VERSION) {
        return out;
    }
    out.newer = true;
    out.notes = cut(rel.body.as_deref().unwrap_or(""), 20000);
    out.url = rel.html_url.clone().filter(|u| u.starts_with(RELEASES)).unwrap_or_else(|| RELEASES.into());
    out.date = rel.published_at.clone().unwrap_or_default();
    let page = |out: &mut Check, why: &str| {
        out.mode = "page".into();
        out.why = why.into();
    };
    if !k.installs() {
        page(&mut out, k.mode());
    } else {
        match pick(&rel, &ver) {
            None => page(&mut out, "noasset"),
            Some(i) => {
                out.size = i.size;
                // a release whose file is not signed by a trusted key: only its page, never an install
                if i.sig_url.is_empty() || TRUSTED_KEYS.is_empty() {
                    page(&mut out, "unsigned");
                }
            }
        }
    }
    out.latest = ver;
    out
}

#[tauri::command]
pub async fn update_check() -> Result<Check, String> {
    tauri::async_runtime::spawn_blocking(check).await.map_err(err)
}

// ---------------------------------------------------------------- the download
#[derive(Serialize, Clone, Default)]
pub struct Status {
    /// "", checking, download, verify, staged, ready, uptodate, cancelled or failed
    st: String,
    ver: String,
    got: u64,
    total: u64,
    /// failed: mode, noasset, hash, signature, windows_open or error
    why: String,
    error: String,
    ts: f64,
}

#[derive(Default)]
pub struct Updater {
    st: Mutex<Status>,
    cancel: AtomicBool,
    busy: AtomicBool,
    /// the user asked to install while a background download was running: it ends "ready", not "staged"
    now: AtomicBool,
}

impl Updater {
    fn set(&self, st: &str, ver: &str, f: impl FnOnce(&mut Status)) {
        if let Ok(mut s) = self.st.lock() {
            *s = Status { st: st.into(), ver: ver.into(), ts: now(), ..Default::default() };
            f(&mut s);
        }
    }
}

/// %TEMP%\StellarConvert-update: the installer, its signature, the note of what is staged and the updater
fn update_dir() -> PathBuf {
    std::env::temp_dir().join("StellarConvert-update")
}

#[derive(Serialize, Deserialize)]
struct Staged {
    ver: String,
    name: String,
    sha256: String,
}

fn read_staged() -> Option<Staged> {
    let s: Staged = serde_json::from_slice(&fs::read(update_dir().join("staged.json")).ok()?).ok()?;
    // only ever this folder's own file, named as the release names it
    (s.name == setup_name(&s.ver) && s.sha256.len() == 64).then_some(s)
}

/// a downloaded installer that is still good: newer than this copy, the same bytes, signed by a trusted key
fn verified(s: &Staged) -> bool {
    let dir = update_dir();
    let Ok(sig) = fs::read(dir.join(format!("{}.sig", s.name))) else { return false };
    let Ok(f) = fs::File::open(dir.join(&s.name)) else { return false };
    newer(&s.ver, VERSION)
        && sha256_reader(f).map(|h| h == s.sha256).unwrap_or(false)
        && signature_ok(&s.name, &s.ver, &s.sha256, &sig, TRUSTED_KEYS)
}

enum Fail {
    Why(&'static str),
    Error(String),
}
impl From<String> for Fail {
    fn from(e: String) -> Self {
        Fail::Error(e)
    }
}
impl From<std::io::Error> for Fail {
    fn from(e: std::io::Error) -> Self {
        Fail::Error(e.to_string())
    }
}

fn rm(p: &Path) {
    let _ = fs::remove_file(p);
}

fn download(up: &Updater, stage: bool) -> Result<(), Fail> {
    up.set("checking", "", |_| {});
    let k = kind();
    if !k.installs() || (stage && k != Kind::User) {
        return Err(Fail::Why("mode"));  // a background download only where installing needs no Windows prompt
    }
    let rel = latest()?;
    let ver = rel.tag_name.as_deref().unwrap_or("").trim().trim_start_matches(['v', 'V']).to_string();
    if rel.draft.unwrap_or(false) || rel.prerelease.unwrap_or(false) || !newer(&ver, VERSION) {
        up.set("uptodate", VERSION, |_| {});
        return Ok(());
    }
    let info = pick(&rel, &ver).ok_or(Fail::Why("noasset"))?;
    if info.sig_url.is_empty() || TRUSTED_KEYS.is_empty() {
        return Err(Fail::Why("signature"));
    }
    let dir = update_dir();
    fs::create_dir_all(&dir)?;
    // what an earlier update left behind (not this version's files, if already downloaded)
    if let Ok(rd) = fs::read_dir(&dir) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if n != info.name && n != format!("{}.sig", info.name) && n != HELPER && n != "staged.json" {
                rm(&e.path());
            }
        }
    }
    rm(&dir.join("staged.json"));
    let sig = get_small(&info.sig_url, 4096)?;
    if sig.len() != 64 {
        return Err(Fail::Why("signature"));
    }
    // the published fingerprint, for people; when it is there, the download must match it too
    let published = if info.sha_url.is_empty() {
        None
    } else {
        let text = String::from_utf8_lossy(&get_small(&info.sha_url, 4096)?).into_owned();
        Some(text.split_whitespace().next().unwrap_or("").to_ascii_lowercase())
    };
    let exe = dir.join(&info.name);
    // a file from an earlier download is checked again (it may have been changed meanwhile)
    let have = fs::File::open(&exe).ok().and_then(|f| sha256_reader(f).ok()).filter(|h| signature_ok(&info.name, &ver, h, &sig, TRUSTED_KEYS));
    let digest = match have {
        Some(h) => h,
        None => {
            rm(&exe);
            let part = dir.join(format!("{}.part", info.name));
            up.set("download", &ver, |s| s.total = info.size);
            let resp = open(&info.url)?;
            let total = resp.header("content-length").and_then(|v| v.parse::<u64>().ok()).unwrap_or(info.size);
            if total > MAX_SETUP {
                return Err(Fail::Error("download too large".into()));
            }
            let mut reader = resp.into_reader();
            let mut f = fs::File::create(&part)?;
            let mut h = Sha256::new();
            let (mut got, mut buf, mut last) = (0u64, vec![0u8; 256 * 1024], Instant::now());
            loop {
                let n = match reader.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => n,
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(e) => {
                        drop(f);
                        rm(&part);
                        return Err(e.into());
                    }
                };
                got += n as u64;
                if got > MAX_SETUP {
                    drop(f);
                    rm(&part);
                    return Err(Fail::Error("download too large".into()));
                }
                f.write_all(&buf[..n])?;
                h.update(&buf[..n]);
                if last.elapsed() > Duration::from_millis(250) {
                    last = Instant::now();
                    if up.cancel.load(Ordering::Relaxed) {
                        drop(f);
                        rm(&part);
                        up.set("cancelled", &ver, |_| {});
                        return Ok(());
                    }
                    up.set("download", &ver, |s| { s.got = got; s.total = total; });
                }
            }
            f.sync_all()?;
            drop(f);
            up.set("verify", &ver, |_| {});
            let digest = hex(&h.finalize());
            if published.as_deref().is_some_and(|p| p != digest) {
                rm(&part);
                return Err(Fail::Why("hash"));
            }
            if !signature_ok(&info.name, &ver, &digest, &sig, TRUSTED_KEYS) {
                rm(&part);
                return Err(Fail::Why("signature"));
            }
            fs::rename(&part, &exe)?;
            digest
        }
    };
    if published.as_deref().is_some_and(|p| p != digest) {
        rm(&exe);
        return Err(Fail::Why("hash"));
    }
    fs::write(dir.join(format!("{}.sig", info.name)), &sig)?;
    let staged = Staged { ver: ver.clone(), name: info.name.clone(), sha256: digest };
    fs::write(dir.join("staged.json"), serde_json::to_vec(&staged).map_err(err)?)?;
    if up.cancel.load(Ordering::Relaxed) {
        up.set("cancelled", &ver, |_| {});  // Cancel pressed while the file was checked: never "ready"
        return Ok(());
    }
    let ready = !stage || up.now.load(Ordering::Relaxed);
    up.set(if ready { "ready" } else { "staged" }, &ver, |_| {});
    Ok(())
}

/// Starts the download in the background (stage: a background download, installed at the next start). If one is
/// already running, asking without stage makes it end "ready". The interface follows it with update_state.
#[tauri::command(async)]
pub fn update_download(app: AppHandle, up: State<'_, Updater>, stage: bool) -> Result<Status, String> {
    if !stage {
        up.now.store(true, Ordering::Relaxed);
    }
    if up.busy.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire).is_err() {
        return Ok(up.st.lock().map(|s| s.clone()).unwrap_or_default());
    }
    up.cancel.store(false, Ordering::Relaxed);
    if stage {
        up.now.store(false, Ordering::Relaxed);
    }
    up.set("checking", "", |_| {});
    let at = up.st.lock().map(|s| s.clone()).unwrap_or_default();
    std::thread::spawn(move || {
        let up = app.state::<Updater>();
        if let Err(f) = download(&up, stage) {
            let (why, e) = match f {
                Fail::Why(w) => (w.to_string(), String::new()),
                Fail::Error(e) => ("error".to_string(), cut(&e, 200)),
            };
            up.set("failed", "", |s| { s.why = why; s.error = e; });
        }
        up.now.store(false, Ordering::Relaxed);
        up.busy.store(false, Ordering::Release);
    });
    Ok(at)
}

#[tauri::command]
pub fn update_state(up: State<'_, Updater>) -> Status {
    up.st.lock().map(|s| s.clone()).unwrap_or_default()
}

#[tauri::command]
pub fn update_cancel(up: State<'_, Updater>) {
    up.cancel.store(true, Ordering::Relaxed);
}

/// the version downloaded in the background and waiting for this start, or None
#[tauri::command(async)]
pub fn update_staged() -> Option<String> {
    if kind() != Kind::User {
        return None;
    }
    read_staged().filter(verified).map(|s| s.ver)
}

// ---------------------------------------------------------------- installing
#[derive(Serialize, Deserialize)]
pub struct Note {
    from: String,
    to: String,
    route: String,
    at: f64,
    #[serde(default)]
    ok: bool,
    #[serde(default)]
    now: String,
}

fn note_path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_data_dir().map_err(err)?.join("update-pending.json"))
}

/// An install is on its way: StellarConvert is about to close.
static INSTALLING: AtomicBool = AtomicBool::new(false);

/// Installs the downloaded update: checks it again, leaves the note for after the update, starts the updater (a copy
/// of this program in the update folder) and closes StellarConvert; the updater runs the installer and opens it again.
/// Once only: a second request meanwhile (a double click, the start's staged install and a click) would start a second
/// updater, and two installers would run at the same time.
#[tauri::command(async)]
pub fn update_install(app: AppHandle, route: Option<String>) -> Result<(), String> {
    if INSTALLING.swap(true, Ordering::AcqRel) {
        return Ok(());
    }
    let r = install(app, route);
    if r.is_err() {
        INSTALLING.store(false, Ordering::Release);
    }
    r
}

fn install(app: AppHandle, route: Option<String>) -> Result<(), String> {
    let k = kind();
    if !k.installs() {
        return Err("mode".into());
    }
    // every window closes: a document open in another window could have changes
    if app.webview_windows().len() > 1 {
        return Err("windows_open".into());
    }
    let s = read_staged().ok_or("signature")?;
    if !verified(&s) {
        let dir = update_dir();
        rm(&dir.join(&s.name));
        rm(&dir.join("staged.json"));
        return Err("signature".into());
    }
    let note = Note { from: VERSION.into(), to: cut(&s.ver, 20), route: cut(route.as_deref().unwrap_or(""), 40), at: now(), ok: false, now: String::new() };
    let np = note_path(&app)?;
    if let Some(d) = np.parent() {
        let _ = fs::create_dir_all(d);
    }
    fs::write(&np, serde_json::to_vec(&note).map_err(err)?).map_err(err)?;
    let started = start_helper(&s, k);
    if let Err(e) = started {
        rm(&np);
        return Err(e);
    }
    // the app closes (the closing sound still plays: RunEvent::Exit waits for it); the updater waits for it
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(500));
        app.exit(0);
    });
    Ok(())
}

#[cfg(windows)]
fn start_helper(s: &Staged, k: Kind) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const DETACHED: u32 = 0x0000_0008 | 0x0000_0200; // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP
    const BREAKAWAY: u32 = 0x0100_0000; // CREATE_BREAKAWAY_FROM_JOB
    let me = std::env::current_exe().map_err(err)?;
    let dir = update_dir();
    let mut helper = dir.join(HELPER);
    if fs::copy(&me, &helper).is_err() {
        // an earlier updater is still closing: a name of its own
        helper = dir.join(format!("StellarConvert-updater-{}.exe", std::process::id()));
        fs::copy(&me, &helper).map_err(err)?;
    }
    let scope = if k == Kind::Machine { "machine" } else { "user" };
    let args = [OsArg::from("--sc-update"), dir.join(&s.name).into_os_string(), s.ver.clone().into(), scope.into(), me.into_os_string(), std::process::id().to_string().into()];
    let run = |flags: u32| std::process::Command::new(&helper).args(&args).current_dir(&dir).creation_flags(flags).spawn();
    run(DETACHED | BREAKAWAY).or_else(|_| run(DETACHED)).map(|_| ()).map_err(err)
}

#[cfg(windows)]
type OsArg = std::ffi::OsString;

#[cfg(not(windows))]
fn start_helper(_: &Staged, _: Kind) -> Result<(), String> {
    Err("mode".into())
}

/// On the first start after an update: {from, to, ok, now, route} once, or None.
#[tauri::command(async)]
pub fn update_after(app: AppHandle) -> Option<Note> {
    let p = note_path(&app).ok()?;
    let bytes = fs::read(&p).ok()?;
    rm(&p);
    let mut n: Note = serde_json::from_slice(&bytes).ok()?;
    if now() - n.at > 3.0 * 86400.0 {
        return None;
    }
    n.ok = parse_version(&n.to).is_some() && parse_version(&n.to) == parse_version(VERSION);
    n.now = VERSION.into();
    Some(n)
}

/// At start: what a finished update left (the installer, its signature, the updater) goes; a staged one stays.
/// Windows only: elsewhere nothing is ever downloaded, and the temporary folder (/tmp) is shared by every user of the
/// computer, so its StellarConvert-update may be someone else's.
pub fn cleanup(app: AppHandle) {
    if !cfg!(windows) {
        return;
    }
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(8));  // the updater that opened this copy is still closing
        if app.state::<Updater>().busy.load(Ordering::Acquire) {
            return;  // a download has started meanwhile: its files stay
        }
        let dir = update_dir();
        let keep = read_staged().filter(|s| newer(&s.ver, VERSION));
        let Ok(rd) = fs::read_dir(&dir) else { return };
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            let kept = keep.as_ref().is_some_and(|s| n == s.name || n == format!("{}.sig", s.name) || n == "staged.json");
            if !kept {
                rm(&e.path());
            }
        }
    });
}

// ---------------------------------------------------------------- the updater (stellarconvert.exe --sc-update ...)
/// `--sc-update <setup> <version> <user|machine> <app exe> <app pid>`, run by the copy in the update folder: waits for
/// the app to close, checks the installer while holding it open (nobody can change or replace it until it has run),
/// runs it silently, waits for it and opens StellarConvert again. Exit code 0 when the installer ran.
#[cfg(windows)]
pub fn run_helper(args: &[String]) -> i32 {
    use std::os::windows::fs::OpenOptionsExt;
    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut core::ffi::c_void;
        fn WaitForSingleObject(h: *mut core::ffi::c_void, ms: u32) -> u32;
        fn CloseHandle(h: *mut core::ffi::c_void) -> i32;
    }
    const SYNCHRONIZE: u32 = 0x0010_0000;
    const FILE_SHARE_READ: u32 = 0x1;
    let [setup, ver, scope, app_exe, pid] = args else { return 2 };
    let reopen = || {
        let _ = std::process::Command::new(app_exe).current_dir(Path::new(app_exe).parent().unwrap_or(Path::new("."))).spawn();
    };
    // the app closes right after starting this (at most a minute is waited)
    if let Ok(pid) = pid.parse::<u32>() {
        unsafe {
            let h = OpenProcess(SYNCHRONIZE, 0, pid);
            if !h.is_null() {
                WaitForSingleObject(h, 60_000);
                CloseHandle(h);
            }
        }
    }
    let dir = update_dir();
    let setup = PathBuf::from(setup);
    let name = setup_name(ver);
    // only ever this folder's own installer for that version, newer than this copy
    if setup.parent().map(norm) != Some(norm(&dir)) || setup.file_name().map(|n| n.to_string_lossy().into_owned()) != Some(name.clone()) || !newer(ver, VERSION) {
        reopen();
        return 3;
    }
    let Ok(sig) = fs::read(dir.join(format!("{name}.sig"))) else { reopen(); return 4 };
    // held open with read sharing only, from this check until the installer has finished
    let Ok(mut held) = fs::OpenOptions::new().read(true).share_mode(FILE_SHARE_READ).open(&setup) else { reopen(); return 4 };
    let ok = sha256_reader(&mut held).map(|h| signature_ok(&name, ver, &h, &sig, TRUSTED_KEYS)).unwrap_or(false);
    if !ok {
        drop(held);
        rm(&setup);
        reopen();
        return 4;
    }
    let install_dir = Path::new(app_exe).parent().map(Path::to_path_buf).unwrap_or_default();
    let code = std::process::Command::new(&setup)
        .args(["/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/NOCANCEL", if scope == "machine" { "/ALLUSERS" } else { "/CURRENTUSER" }])
        .arg(format!("/DIR={}", install_dir.display()))
        .arg(format!("/LOG={}", dir.join("setup.log").display()))
        .current_dir(&dir)
        .status()
        .ok()
        .and_then(|s| s.code());
    drop(held);
    rm(&setup);
    rm(&dir.join(format!("{name}.sig")));
    rm(&dir.join("staged.json"));
    // the updated StellarConvert (or the one that was there, if the installer did not finish) opens again
    reopen();
    if code == Some(0) { 0 } else { 5 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert_eq!(parse_version("v1.16.0"), Some([1, 16, 0, 0]));
        assert_eq!(parse_version("2.0"), Some([2, 0, 0, 0]));
        assert_eq!(parse_version("1.2.3-beta"), Some([1, 2, 3, 0]));
        assert_eq!(parse_version("x"), None);
        assert!(newer("1.16.1", "1.16.0") && newer("2.0.0", "1.99.9") && !newer("1.16.0", "1.16.0") && !newer("bad", "1.0.0"));
    }

    #[test]
    fn hosts() {
        assert!(allowed("https://github.com/estebanarosemena/StellarConvert/releases/download/v1/x"));
        assert!(allowed("https://objects.githubusercontent.com/x"));
        assert!(!allowed("http://github.com/x"));
        assert!(!allowed("https://github.com.evil.example/x"));
        assert!(!allowed("https://github.com:444/x"));
        assert!(!allowed("https://user@github.com/x"));
    }

    #[test]
    fn manifest_text() {
        assert_eq!(manifest("StellarConvert_1.17.0_x64-setup.exe", "1.17.0", "AB"), "StellarConvert release\nfile: StellarConvert_1.17.0_x64-setup.exe\nversion: 1.17.0\nsha256: ab\n");
        assert!(!signature_ok("a", "1", "00", &[0u8; 64], &["00".repeat(32).as_str()]));
    }
}

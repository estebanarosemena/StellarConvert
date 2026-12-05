//! The conversions: a queue the interface fills (`convert_start`) and a few threads that take jobs from it and run the
//! engine. Each job tells the interface how it goes with "job" events: queued, running (with its progress), done (with
//! the file it made), error (with the engine's code) or cancelled.
//!
//! - How many run at once is the person's choice (Settings > Conversion), by default half the processor's cores, 2 to
//!   4. Sound and video run one at a time whatever that is: FFmpeg already uses every core.
//! - The result's name: the input's name with the new extension, beside it or in the folder chosen; when that name is
//!   taken, a number is added ("photo (2).png"). Nothing that exists is replaced (the engine checks it again as it
//!   publishes, so a file that appears meanwhile is kept and the job takes the next number).
//! - iPhone photos are decoded by the system first (photo.rs) into a temporary JPEG, which the engine converts.

use crate::{ffmpeg, Allowed};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};

/// The results StellarConvert made (the last few thousand, remembered in results.json for the History page): only
/// these can be opened from the interface.
#[derive(Default)]
pub struct Made {
    set: Mutex<HashSet<String>>,
    order: Mutex<VecDeque<String>>,
    store: Mutex<Option<PathBuf>>,
}

const MADE_KEPT: usize = 5000;

impl Made {
    pub fn add(&self, p: &str) {
        let k = crate::key(p);
        let new = self.set.lock().map(|mut m| m.insert(k.clone())).unwrap_or(false);
        if !new {
            return;
        }
        if let Ok(mut o) = self.order.lock() {
            o.push_back(k);
            while o.len() > MADE_KEPT {
                if let Some(old) = o.pop_front() {
                    if let Ok(mut m) = self.set.lock() {
                        m.remove(&old);
                    }
                }
            }
        }
        self.save();
    }
    pub fn has(&self, p: &str) -> bool {
        self.set.lock().map(|m| m.contains(&crate::key(p))).unwrap_or(false)
    }
    pub fn load(&self, file: PathBuf) {
        if let Ok(b) = std::fs::read(&file) {
            if let Ok(list) = serde_json::from_slice::<Vec<String>>(&b) {
                if let (Ok(mut m), Ok(mut o)) = (self.set.lock(), self.order.lock()) {
                    for k in list.into_iter().rev().take(MADE_KEPT).rev() {
                        if m.insert(k.clone()) {
                            o.push_back(k);
                        }
                    }
                }
            }
        }
        if let Ok(mut s) = self.store.lock() {
            *s = Some(file);
        }
    }
    fn save(&self) {
        let Some(file) = self.store.lock().ok().and_then(|s| s.clone()) else { return };
        let list: Vec<String> = self.order.lock().map(|o| o.iter().cloned().collect()).unwrap_or_default();
        if let Some(d) = file.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let tmp = file.with_extension("json.part");
        if std::fs::write(&tmp, serde_json::to_vec(&list).unwrap_or_default()).is_ok() {
            let _ = std::fs::rename(&tmp, &file);
        }
    }
}

/// One job as the interface sends it.
#[derive(Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Spec {
    /// the interface's id for it (its events carry it)
    pub id: String,
    pub inputs: Vec<String>,
    /// the target format's id
    pub to: String,
    #[serde(default)]
    pub opts: engine::Options,
    /// where the result goes; beside the (first) input when none
    pub out_dir: Option<String>,
    /// the result's name without its extension; the input's own name when none
    pub name: Option<String>,
}

#[derive(Serialize, Clone, Default)]
pub struct Event {
    pub id: String,
    /// "queued", "running", "done", "error", "cancelled"
    pub state: &'static str,
    pub progress: f32,
    pub output: Option<String>,
    pub bytes: Option<u64>,
    pub note: Option<String>,
    pub error: Option<String>,
    /// seconds it took (done)
    pub secs: Option<f64>,
}

struct Job {
    spec: Spec,
    cancel: Arc<AtomicBool>,
    media: bool,
}

pub struct Queue {
    waiting: Mutex<VecDeque<Job>>,
    /// the cancel flag of every job not finished yet
    flags: Mutex<HashMap<String, Arc<AtomicBool>>>,
    workers: AtomicUsize,
    max: AtomicUsize,
    media_busy: AtomicBool,
}

impl Default for Queue {
    fn default() -> Self {
        let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
        Queue {
            waiting: Mutex::new(VecDeque::new()),
            flags: Mutex::new(HashMap::new()),
            workers: AtomicUsize::new(0),
            max: AtomicUsize::new((cores / 2).clamp(2, 4)),
            media_busy: AtomicBool::new(false),
        }
    }
}

impl Queue {
    pub fn cancel_all(&self) {
        if let Ok(mut w) = self.waiting.lock() {
            w.clear();
        }
        if let Ok(f) = self.flags.lock() {
            for c in f.values() {
                c.store(true, Ordering::Relaxed);
            }
        }
    }
    /// The next job a worker may take: the first one waiting, except sound and video while another one runs.
    fn take(&self) -> Option<Job> {
        let mut w = self.waiting.lock().ok()?;
        let media_busy = self.media_busy.load(Ordering::Acquire);
        let i = w.iter().position(|j| !j.media || !media_busy)?;
        let job = w.remove(i)?;
        if job.media {
            self.media_busy.store(true, Ordering::Release);
        }
        Some(job)
    }
}

/// "name.ext" when nothing has that name in its folder, otherwise "name (2).ext", "name (3).ext"...
pub fn free_name(want: &Path) -> PathBuf {
    if !want.exists() && !engine::util::temp_for(want).exists() {
        return want.to_path_buf();
    }
    let dir = want.parent().unwrap_or(Path::new("."));
    let name = want.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    // "backup.tar.gz": the number goes before ".tar.gz"
    let (stem, ext) = match name.to_ascii_lowercase().strip_suffix(".tar.gz") {
        Some(_) => (name[..name.len() - 7].to_string(), ".tar.gz".to_string()),
        None => match name.rsplit_once('.') {
            Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")),
            _ => (name.clone(), String::new()),
        },
    };
    for n in 2..100_000 {
        let p = dir.join(format!("{stem} ({n}){ext}"));
        if !p.exists() && !engine::util::temp_for(&p).exists() {
            return p;
        }
    }
    dir.join(format!("{stem} ({}){ext}", std::process::id()))
}

/// A name a file may have on every system: no folder separators or characters Windows refuses, not empty, not too
/// long.
fn clean_name(s: &str) -> String {
    let mut out: String = s
        .chars()
        .map(|c| if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control() { '_' } else { c })
        .collect();
    out = out.trim().trim_end_matches(['.', ' ']).to_string();
    let mut cut = String::new();
    for c in out.chars() {
        if cut.len() + c.len_utf8() > 180 {
            break;
        }
        cut.push(c);
    }
    if cut.is_empty() || cut.chars().all(|c| c == '.') {
        "converted".into()
    } else {
        cut
    }
}

fn stem_of(p: &Path) -> String {
    let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    if name.to_ascii_lowercase().ends_with(".tar.gz") {
        return name[..name.len() - 7].to_string();
    }
    p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or(name)
}

/// Where the system keeps StellarConvert's temporary files (decoded iPhone photos).
fn temp_dir() -> PathBuf {
    std::env::temp_dir().join("StellarConvert")
}

/// Temporary files a closed or crashed StellarConvert left behind.
pub fn cleanup_temp() {
    std::thread::spawn(|| {
        let _ = std::fs::remove_dir_all(temp_dir());
    });
}

/// Puts these jobs in the queue (each one answered at once with a "queued" event) and starts the workers.
#[tauri::command]
pub fn convert_start(app: AppHandle, jobs: Vec<Spec>, queue: State<'_, Queue>, allowed: State<'_, Allowed>) -> Result<(), String> {
    let mut accepted = Vec::new();
    for spec in jobs {
        // only files the person added are read
        if spec.inputs.is_empty() || spec.inputs.iter().any(|i| !allowed.may_read(i)) {
            emit(&app, Event { id: spec.id, state: "error", error: Some("not_allowed".into()), ..Default::default() });
            continue;
        }
        let first = Path::new(&spec.inputs[0]);
        let pack = engine::catalog::is_pack_target(&spec.to);
        let media = !pack && engine::catalog::format_of(first).map(|f| f.ffmpeg).unwrap_or(false);
        let cancel = Arc::new(AtomicBool::new(false));
        if let Ok(mut f) = queue.flags.lock() {
            f.insert(spec.id.clone(), cancel.clone());
        }
        emit(&app, Event { id: spec.id.clone(), state: "queued", ..Default::default() });
        accepted.push(Job { spec, cancel, media });
    }
    if let Ok(mut w) = queue.waiting.lock() {
        w.extend(accepted);
    }
    spawn_workers(&app);
    Ok(())
}

/// Stops these jobs: a waiting one leaves the queue, a running one stops at its next check and leaves nothing behind.
#[tauri::command]
pub fn convert_cancel(app: AppHandle, ids: Vec<String>, queue: State<'_, Queue>) {
    let ids: HashSet<String> = ids.into_iter().collect();
    let mut removed = Vec::new();
    if let Ok(mut w) = queue.waiting.lock() {
        w.retain(|j| {
            if ids.contains(&j.spec.id) {
                removed.push(j.spec.id.clone());
                false
            } else {
                true
            }
        });
    }
    if let Ok(mut f) = queue.flags.lock() {
        for id in &ids {
            if let Some(c) = f.get(id) {
                c.store(true, Ordering::Relaxed);
            }
        }
        for id in &removed {
            f.remove(id);
        }
    }
    for id in removed {
        emit(&app, Event { id, state: "cancelled", ..Default::default() });
    }
}

/// How many conversions run at once (1..=16); answers the number in use. None only asks.
#[tauri::command]
pub fn convert_workers(app: AppHandle, n: Option<usize>, queue: State<'_, Queue>) -> usize {
    if let Some(n) = n {
        queue.max.store(n.clamp(1, 16), Ordering::Relaxed);
        spawn_workers(&app);
    }
    queue.max.load(Ordering::Relaxed)
}

fn emit(app: &AppHandle, e: Event) {
    let _ = app.emit("job", e);
}

fn spawn_workers(app: &AppHandle) {
    let queue = app.state::<Queue>();
    // as many new workers as jobs waiting, up to the limit (a worker that finds nothing to take leaves at once)
    let waiting = queue.waiting.lock().map(|w| w.len()).unwrap_or(0);
    for _ in 0..waiting {
        let running = queue.workers.load(Ordering::Acquire);
        if running >= queue.max.load(Ordering::Relaxed) {
            break;
        }
        if queue.workers.compare_exchange(running, running + 1, Ordering::AcqRel, Ordering::Acquire).is_err() {
            continue;
        }
        let app = app.clone();
        if std::thread::Builder::new().name("convert".into()).spawn(move || worker(app)).is_err() {
            queue.workers.fetch_sub(1, Ordering::AcqRel);
            break;
        }
    }
}

fn worker(app: AppHandle) {
    let queue = app.state::<Queue>();
    loop {
        let Some(job) = queue.take() else { break };
        let media = job.media;
        run(&app, job);
        if media {
            queue.media_busy.store(false, Ordering::Release);
        }
    }
    queue.workers.fetch_sub(1, Ordering::AcqRel);
    // a job may have come (or a media job may have become free) while this one was leaving
    let waiting = queue.waiting.lock().map(|w| !w.is_empty()).unwrap_or(false);
    if waiting {
        spawn_workers(&app);
    }
}

fn run(app: &AppHandle, job: Job) {
    let Job { spec, cancel, .. } = job;
    let id = spec.id.clone();
    let started = Instant::now();
    let result = if cancel.load(Ordering::Relaxed) { Err("cancelled".to_string()) } else { convert(app, &spec, &cancel) };
    if let Ok(mut f) = app.state::<Queue>().flags.lock() {
        f.remove(&id);
    }
    match result {
        Ok(o) => {
            let out = o.output.to_string_lossy().into_owned();
            app.state::<Made>().add(&out);
            emit(
                app,
                Event { id, state: "done", progress: 1.0, output: Some(out), bytes: Some(o.bytes), note: o.note, secs: Some(started.elapsed().as_secs_f64()), ..Default::default() },
            );
        }
        Err(e) if e == "cancelled" => emit(app, Event { id, state: "cancelled", ..Default::default() }),
        Err(e) => emit(app, Event { id, state: "error", error: Some(e), ..Default::default() }),
    }
}

fn convert(app: &AppHandle, spec: &Spec, cancel: &AtomicBool) -> Result<engine::Outcome, String> {
    let allowed = app.state::<Allowed>();
    let first = PathBuf::from(&spec.inputs[0]);
    let dir = match &spec.out_dir {
        Some(d) if !d.is_empty() => PathBuf::from(d),
        _ => first.parent().map(Path::to_path_buf).ok_or("bad_input: no folder")?,
    };
    if !allowed.may_write_in(&dir.to_string_lossy()) {
        return Err("not_allowed".into());
    }
    if !dir.is_dir() {
        return Err("no_folder".into());
    }
    let to = spec.to.to_ascii_lowercase();
    let base = clean_name(spec.name.as_deref().unwrap_or(&stem_of(&first)));
    let ext = engine::catalog::out_ext(&to);

    // iPhone photos: the system decodes them first
    let mut inputs: Vec<PathBuf> = spec.inputs.iter().map(PathBuf::from).collect();
    let mut temps = Vec::new();
    let pack = engine::catalog::is_pack_target(&to);
    if !pack {
        for (i, p) in inputs.iter_mut().enumerate() {
            if engine::catalog::format_of(p).map(|f| f.system).unwrap_or(false) {
                if cancel.load(Ordering::Relaxed) {
                    return Err("cancelled".into());
                }
                let jpeg = crate::photo::decode_path(p)?;
                let t = temp_dir();
                std::fs::create_dir_all(&t).map_err(|e| format!("write: {e}"))?;
                let tp = t.join(format!("{}-{i}-{}.jpg", std::process::id(), spec.id.chars().filter(|c| c.is_ascii_alphanumeric()).take(40).collect::<String>()));
                std::fs::write(&tp, jpeg).map_err(|e| format!("write: {e}"))?;
                *p = tp.clone();
                temps.push(tp);
            }
        }
    }

    let ff = app.state::<ffmpeg::Ffmpeg>().path();
    let id = spec.id.clone();
    let mut last = (Instant::now(), -1.0f32);
    let mut progress = |p: f32| {
        // at most ~12 events a second, and only when it moved
        if (p - last.1).abs() >= 0.005 && last.0.elapsed() >= Duration::from_millis(80) || p >= 1.0 {
            last = (Instant::now(), p);
            let _ = app.emit("job", Event { id: id.clone(), state: "running", progress: p, ..Default::default() });
        }
    };
    let mut result = Err("exists".to_string());
    // a name taken meanwhile (another job, another program): the next free one, a few times
    for _ in 0..4 {
        let output = free_name(&dir.join(format!("{base}.{ext}")));
        let req = engine::Request { inputs: inputs.clone(), output, to: to.clone(), opts: spec.opts.clone() };
        let mut ctx = engine::Ctx { progress: &mut progress, cancel, ffmpeg: ff.clone() };
        result = engine::convert(&req, &mut ctx);
        if result.as_ref().err().map(|e| e != "exists").unwrap_or(true) {
            break;
        }
    }
    for t in temps {
        let _ = std::fs::remove_file(t);
    }
    result
}

/// What FFmpeg says about a sound or a video: its length in seconds, and whether it has a picture and sound.
#[derive(Serialize, Default)]
pub struct MediaInfo {
    duration: Option<f64>,
    video: bool,
    audio: bool,
    width: Option<u32>,
    height: Option<u32>,
}

#[tauri::command(async)]
pub fn media_info(path: String, allowed: State<'_, Allowed>, ff: State<'_, ffmpeg::Ffmpeg>) -> Result<MediaInfo, String> {
    if !allowed.may_read(&path) {
        return Err("not_allowed".into());
    }
    let exe = ff.path().ok_or("no_ffmpeg")?;
    let out = ffmpeg::command(&exe)
        .args(["-hide_banner", "-nostdin", "-i"])
        .arg(&path)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| format!("ffmpeg: {e}"))?;
    Ok(parse_info(&String::from_utf8_lossy(&out.stderr)))
}

fn parse_info(text: &str) -> MediaInfo {
    let mut info = MediaInfo::default();
    for line in text.lines() {
        let l = line.trim();
        if let Some(rest) = l.strip_prefix("Duration: ") {
            let t = rest.split(',').next().unwrap_or("");
            let parts: Vec<f64> = t.split(':').filter_map(|x| x.trim().parse().ok()).collect();
            if parts.len() == 3 {
                info.duration = Some(parts[0] * 3600.0 + parts[1] * 60.0 + parts[2]);
            }
        } else if l.starts_with("Stream #") {
            if l.contains(": Video: ") && !l.contains("(attached pic)") {
                if !info.video {
                    // "..., 1920x1080 [SAR ...", the first WxH made of digits
                    for tok in l.split([',', ' ']) {
                        if let Some((w, h)) = tok.split_once('x') {
                            if let (Ok(w), Ok(h)) = (w.parse::<u32>(), h.parse::<u32>()) {
                                if w > 0 && h > 0 {
                                    info.width = Some(w);
                                    info.height = Some(h);
                                    break;
                                }
                            }
                        }
                    }
                }
                info.video = true;
            } else if l.contains(": Audio: ") {
                info.audio = true;
            }
        }
    }
    info
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        let d = tempfile::tempdir().unwrap();
        let a = d.path().join("photo.png");
        assert_eq!(free_name(&a), a);
        std::fs::write(&a, b"x").unwrap();
        assert_eq!(free_name(&a), d.path().join("photo (2).png"));
        let t = d.path().join("backup.tar.gz");
        std::fs::write(&t, b"x").unwrap();
        assert_eq!(free_name(&t), d.path().join("backup (2).tar.gz"));
        assert_eq!(clean_name("a/b:c?"), "a_b_c_");
        assert_eq!(clean_name(" .. "), "converted");
        assert_eq!(stem_of(Path::new("/x/backup.tar.gz")), "backup");
    }

    #[test]
    fn info() {
        let t = "Input #0, mov,mp4\n  Duration: 00:01:02.50, start: 0.000000, bitrate: 1000 kb/s\n  Stream #0:0[0x1](und): Video: h264 (High), yuv420p(progressive), 1920x1080 [SAR 1:1 DAR 16:9], 25 fps\n  Stream #0:1[0x2](und): Audio: aac (LC), 48000 Hz, stereo\n";
        let i = parse_info(t);
        assert_eq!(i.duration, Some(62.5));
        assert!(i.video && i.audio);
        assert_eq!((i.width, i.height), (Some(1920), Some(1080)));
    }
}

//! The interface's sounds, played by StellarConvert itself (not by the webview), so Windows' volume mixer lists them
//! under StellarConvert instead of "Microsoft Edge WebView2".
//!
//! One thread owns the audio output (rodio's stream is not Send) and plays what the commands send it. Each sound is an
//! .ogg among the interface's own files (src/sounds, embedded in the program): decoded once, then played from memory,
//! as many at a time as the interface asks for (they are mixed). No output device: the commands say so and the
//! interface plays the sounds itself, as before.

use rodio::buffer::SamplesBuffer;
use rodio::{Decoder, OutputStream, Source};
use std::collections::HashMap;
use std::io::Cursor;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, State};

struct Clip {
    channels: u16,
    rate: u32,
    samples: Arc<Vec<f32>>,
}

enum Msg {
    Play(Arc<Clip>, f32, f32),
}

pub struct Sounds {
    tx: Mutex<Option<Sender<Msg>>>,
    clips: Mutex<HashMap<String, Arc<Clip>>>,
    /// when the last sound asked for ends: the app waits for it before the process exits (the closing sound)
    busy: Mutex<Instant>,
    /// the audio device's answer, read by the first sound (the window is not held up waiting for the device)
    ready: Mutex<Option<Receiver<bool>>>,
}

impl Sounds {
    /// starts the audio thread; without an output device the sender stays empty
    pub fn start() -> Self {
        let (tx, rx) = channel::<Msg>();
        let (ok_tx, ok_rx) = channel::<bool>();
        std::thread::spawn(move || {
            let (_stream, handle) = match OutputStream::try_default() {
                Ok(s) => {
                    let _ = ok_tx.send(true);
                    s
                }
                Err(_) => {
                    let _ = ok_tx.send(false);
                    return;
                }
            };
            for msg in rx {
                match msg {
                    Msg::Play(clip, gain, delay) => {
                        let src = SamplesBuffer::new(clip.channels, clip.rate, clip.samples.as_ref().clone())
                            .amplify(gain.clamp(0.0, 2.0))
                            .delay(Duration::from_secs_f32(delay.clamp(0.0, 1.0)));
                        let _ = handle.play_raw(src);
                    }
                }
            }
        });
        Sounds { tx: Mutex::new(Some(tx)), clips: Mutex::new(HashMap::new()), busy: Mutex::new(Instant::now()), ready: Mutex::new(Some(ok_rx)) }
    }

    /// the audio thread's sender, once the device answered (the first call waits for it, up to 3 s, off the main thread);
    /// None without an output device
    fn output(&self) -> Result<Option<Sender<Msg>>, String> {
        if let Some(rx) = self.ready.lock().map_err(|_| "busy")?.take() {
            if !rx.recv_timeout(Duration::from_secs(3)).unwrap_or(false) {
                *self.tx.lock().map_err(|_| "busy")? = None;
            }
        }
        Ok(self.tx.lock().map_err(|_| "busy")?.clone())
    }

    /// at exit: waits (up to `cap`) for what is playing to end, so the closing sound is heard whole after the window is gone
    pub fn wait_quiet(&self, cap: Duration) {
        let until = self.busy.lock().map(|b| *b).unwrap_or_else(|_| Instant::now());
        let now = Instant::now();
        if until > now { std::thread::sleep((until - now).min(cap) + Duration::from_millis(40)); }
    }

    fn clip(&self, app: &AppHandle, name: &str) -> Result<Arc<Clip>, String> {
        if let Some(c) = self.clips.lock().map_err(|_| "busy")?.get(name) {
            return Ok(c.clone());
        }
        let asset = app
            .asset_resolver()
            .get(format!("sounds/{name}.ogg"))
            .ok_or_else(|| format!("no sound {name}"))?;
        let dec = Decoder::new(Cursor::new(asset.bytes)).map_err(|e| e.to_string())?;
        let (channels, rate) = (dec.channels(), dec.sample_rate());
        let samples: Vec<f32> = dec.convert_samples::<f32>().collect();
        let clip = Arc::new(Clip { channels, rate, samples: Arc::new(samples) });
        self.clips.lock().map_err(|_| "busy")?.insert(name.to_string(), clip.clone());
        Ok(clip)
    }
}

/// a sound's name is its file's name in src/sounds: letters, digits and _ only
fn valid(name: &str) -> bool {
    !name.is_empty() && name.len() <= 64 && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// plays a sound at a gain (the interface's volume curve already applied), after a delay in seconds
/// (async: the first time a sound is decoded it does not hold up the window)
#[tauri::command]
pub async fn play_sound(app: AppHandle, sounds: State<'_, Sounds>, name: String, gain: f32, delay: f32) -> Result<(), String> {
    if !valid(&name) {
        return Err("bad_name".into());
    }
    let tx = sounds.output()?.ok_or("no_output")?;
    /* busy at once, before the decoding: an exit that comes meanwhile still waits for this sound */
    let soon = Instant::now() + Duration::from_millis(400);
    if let Ok(mut b) = sounds.busy.lock() { if soon > *b { *b = soon; } }
    let clip = sounds.clip(&app, &name)?;
    let secs = clip.samples.len() as f32 / (clip.channels.max(1) as f32 * clip.rate.max(1) as f32) + delay.clamp(0.0, 1.0);
    let end = Instant::now() + Duration::from_secs_f32(secs.clamp(0.0, 10.0));
    if let Ok(mut b) = sounds.busy.lock() { if end > *b { *b = end; } }
    tx.send(Msg::Play(clip, gain, delay)).map_err(|_| "no_output".to_string())
}

/// decodes the sounds the interface will need first, so the first click is not late
#[tauri::command]
pub async fn preload_sounds(app: AppHandle, sounds: State<'_, Sounds>, names: Vec<String>) -> Result<bool, String> {
    if sounds.output()?.is_none() {
        return Ok(false);
    }
    for n in names.iter().filter(|n| valid(n)).take(64) {
        let _ = sounds.clip(&app, n);
    }
    Ok(true)
}

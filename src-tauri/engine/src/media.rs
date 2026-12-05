//! Sound and video, through FFmpeg (a separate program: the app finds it or downloads it, and its path comes in
//! `Ctx::ffmpeg`). `args` builds the command line (a pure function, so it is tested without FFmpeg); `convert` runs it,
//! turns its `-progress` lines into the progress bar, stops it when the person cancels, and publishes the result.
//! `probe` reads what a file holds (length, picture, sound) from what FFmpeg says about it.

use crate::{util, Ctx, Options, Outcome, Request, Result};
use serde::Serialize;
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

/// The formats that are sound only; the rest of the targets are video (and GIF).
const AUDIO: &[&str] = &["mp3", "m4a", "wav", "flac", "ogg", "opus", "aiff"];

/// What a sound or video file holds.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaInfo {
    /// seconds, when FFmpeg knows it
    pub duration: Option<f64>,
    pub has_video: bool,
    pub has_audio: bool,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
}

/// FFmpeg without a console window popping up on Windows.
fn command(ffmpeg: &Path) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(ffmpeg);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// The first line of `ffmpeg -version` ("ffmpeg version 6.1.1 ..."), or None when it doesn't run.
pub fn version(ffmpeg: &Path) -> Option<String> {
    let out = command(ffmpeg).arg("-version").stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8_lossy(&out.stdout).lines().next().map(|l| l.trim().to_string()).filter(|l| !l.is_empty())
}

/// What a file holds, from `ffmpeg -i input` (which ends with an error, "At least one output file must be
/// specified": that's expected, the description of the input comes before it).
pub fn probe(ffmpeg: &Path, input: &Path) -> Result<MediaInfo> {
    let out = command(ffmpeg)
        .args(["-hide_banner", "-nostdin", "-i"])
        .arg(input)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| util::err("ffmpeg", e))?;
    let text = String::from_utf8_lossy(&out.stderr);
    let info = parse_probe(&text);
    if !info.has_audio && !info.has_video {
        let why = last_meaningful(text.lines()).unwrap_or_else(|| "no sound or picture found".into());
        return Err(format!("bad_input: {why}"));
    }
    Ok(info)
}

/// Reads FFmpeg's description of its input: "Duration: 00:01:02.50, ..." and "Stream #0:0...: Video: h264 ..., 1920x1080
/// ..." / "Audio: aac ...". A cover picture in a sound file ("(attached pic)") is not video.
pub fn parse_probe(text: &str) -> MediaInfo {
    let mut info = MediaInfo::default();
    for line in text.lines() {
        let l = line.trim();
        if info.duration.is_none() {
            if let Some(d) = l.strip_prefix("Duration:") {
                info.duration = d.split(',').next().and_then(|t| parse_clock(t.trim())).filter(|d| *d > 0.0);
            }
        }
        if !l.starts_with("Stream #") {
            continue;
        }
        if let Some(rest) = after(l, ": Video: ") {
            if l.contains("(attached pic)") || info.has_video {
                continue;
            }
            info.has_video = true;
            info.video_codec = rest.split([' ', ',']).next().map(str::to_string);
            // the size is the first "123x456" between commas, after the codec (not the "0x31637661" of the tag)
            for part in rest.split(',') {
                let Some(token) = part.split_whitespace().next() else { continue };
                if let Some((w, h)) = token.split_once('x') {
                    if w.starts_with('0') {
                        continue;
                    }
                    if let (Ok(w), Ok(h)) = (w.parse::<u32>(), h.parse::<u32>()) {
                        if w > 0 && h > 0 {
                            info.width = Some(w);
                            info.height = Some(h);
                            break;
                        }
                    }
                }
            }
        } else if let Some(rest) = after(l, ": Audio: ") {
            if !info.has_audio {
                info.has_audio = true;
                info.audio_codec = rest.split([' ', ',']).next().map(str::to_string);
            }
        }
    }
    info
}

fn after<'a>(s: &'a str, pat: &str) -> Option<&'a str> {
    s.find(pat).map(|i| &s[i + pat.len()..])
}

/// "01:02:03.45" in seconds.
fn parse_clock(s: &str) -> Option<f64> {
    let mut secs = 0.0;
    let parts: Vec<&str> = s.split(':').collect();
    if parts.len() != 3 {
        return None;
    }
    for p in parts {
        secs = secs * 60.0 + p.trim().parse::<f64>().ok()?;
    }
    Some(secs)
}

/// The bit rate (kbit/s) for a lossy sound format: the person's choice, or a step from the quality slider, or the
/// format's usual default.
fn audio_kbps(opts: &Options, steps: [u32; 4], default: u32) -> u32 {
    if let Some(b) = opts.audio_bitrate.filter(|b| (8..=1024).contains(b)) {
        return b;
    }
    match opts.quality {
        Some(q) if q <= 40 => steps[0],
        Some(q) if q <= 70 => steps[1],
        Some(q) if q <= 90 => steps[2],
        Some(_) => steps[3],
        None => default,
    }
}

/// 0 small, 1 balanced (the default), 2 quality.
fn preset(opts: &Options) -> usize {
    match opts.preset.as_deref() {
        Some("small") => 0,
        Some("quality") => 2,
        _ => 1,
    }
}

/// The scale filter that fits the picture in max_width × max_height without ever making it larger, keeping its
/// proportions. `even`: both sides even (H.264 and VP9 in 4:2:0 need it).
fn scale_filter(opts: &Options, even: bool, default_width: Option<u32>) -> Option<String> {
    let w = opts.max_width.filter(|w| *w > 0).or(default_width);
    let h = opts.max_height.filter(|h| *h > 0);
    let keep = if even { "-2" } else { "-1" };
    let flags = ":flags=lanczos";
    match (w, h) {
        (Some(w), Some(h)) => Some(format!(
            "scale='min(iw,{w})':'min(ih,{h})':force_original_aspect_ratio=decrease{}{flags}",
            if even { ":force_divisible_by=2" } else { "" }
        )),
        (Some(w), None) => Some(format!("scale='min(iw,{w})':{keep}{flags}")),
        (None, Some(h)) => Some(format!("scale={keep}:'min(ih,{h})'{flags}")),
        (None, None) if even => Some("scale='trunc(iw/2)*2':'trunc(ih/2)*2'".into()),
        (None, None) => None,
    }
}

/// FFmpeg's arguments to turn `input` into `output` in the format `to`. The output is the temporary file (its name
/// doesn't end in the format's extension, so the container is always named with -f). `has_video`: the input has a
/// picture (a sound target then drops it).
pub fn args(input: &Path, output: &Path, to: &str, opts: &Options, has_video: bool) -> Vec<String> {
    let mut a: Vec<String> = ["-hide_banner", "-nostdin", "-y", "-progress", "pipe:1", "-nostats"].map(String::from).to_vec();
    let start = opts.start.filter(|s| s.is_finite() && *s > 0.0);
    let end = opts.end.filter(|e| e.is_finite() && *e > start.unwrap_or(0.0));
    // seeking on the input is fast, and exact when transcoding; the length then counts from the new start
    if let Some(s) = start {
        a.extend(["-ss".into(), secs(s)]);
    }
    a.push("-i".into());
    a.push(input.to_string_lossy().into_owned());
    if let Some(e) = end {
        a.extend(["-t".into(), secs(e - start.unwrap_or(0.0))]);
    }
    let push = |a: &mut Vec<String>, items: &[&str]| a.extend(items.iter().map(|s| s.to_string()));
    let mute = opts.mute == Some(true);
    let p = preset(opts);

    if AUDIO.contains(&to) {
        push(&mut a, &["-map", "0:a:0"]);
        if has_video {
            a.push("-vn".into());
        }
        push(&mut a, &["-sn", "-dn"]);
        match to {
            "mp3" => {
                let k = audio_kbps(opts, [128, 192, 256, 320], 192);
                push(&mut a, &["-c:a", "libmp3lame", "-b:a", &format!("{k}k"), "-id3v2_version", "3", "-f", "mp3"]);
            }
            "m4a" => {
                let k = audio_kbps(opts, [128, 192, 256, 320], 192);
                push(&mut a, &["-c:a", "aac", "-b:a", &format!("{k}k"), "-movflags", "+faststart", "-f", "ipod"]);
            }
            "wav" => push(&mut a, &["-c:a", "pcm_s16le", "-f", "wav"]),
            "flac" => push(&mut a, &["-c:a", "flac", "-f", "flac"]),
            "ogg" => {
                push(&mut a, &["-c:a", "libvorbis"]);
                if let Some(b) = opts.audio_bitrate.filter(|b| (8..=1024).contains(b)) {
                    push(&mut a, &["-b:a", &format!("{b}k")]);
                } else {
                    // Vorbis's own quality scale, 0..10
                    let q = opts.quality.map(|q| (q.min(100) as u32 / 10).max(1)).unwrap_or(5);
                    push(&mut a, &["-q:a", &q.to_string()]);
                }
                push(&mut a, &["-f", "ogg"]);
            }
            "opus" => {
                let k = audio_kbps(opts, [96, 128, 160, 192], 128);
                push(&mut a, &["-af", OPUS_LAYOUTS, "-c:a", "libopus", "-b:a", &format!("{k}k"), "-f", "opus"]);
            }
            _ => push(&mut a, &["-c:a", "pcm_s16be", "-f", "aiff"]),
        }
        a.push(output.to_string_lossy().into_owned());
        return a;
    }

    if to == "gif" {
        // one pass that makes a palette from the whole clip and then uses it: far better colours than GIF's default
        let fps = opts.fps.filter(|f| (1..=60).contains(f)).unwrap_or(12);
        let scale = scale_filter(opts, false, Some(480)).unwrap_or_default();
        let graph = format!("[0:v:0]fps={fps},{scale},split[a][b];[a]palettegen=stats_mode=diff[p];[b][p]paletteuse=dither=bayer:bayer_scale=5:diff_mode=rectangle");
        push(&mut a, &["-filter_complex", &graph, "-an", "-sn", "-dn", "-loop", "0", "-f", "gif"]);
        a.push(output.to_string_lossy().into_owned());
        return a;
    }

    // video
    push(&mut a, &["-map", "0:v:0"]);
    if !mute {
        push(&mut a, &["-map", "0:a:0?"]);
    }
    let mut filters = Vec::new();
    if let Some(f) = opts.fps.filter(|f| (1..=240).contains(f)) {
        filters.push(format!("fps={f}"));
    }
    if let Some(s) = scale_filter(opts, to != "avi", None) {
        filters.push(s);
    }
    if !filters.is_empty() {
        push(&mut a, &["-vf", &filters.join(",")]);
    }
    let x264 = |a: &mut Vec<String>| {
        let crf = ["28", "23", "19"][p];
        a.extend(["-c:v", "libx264", "-crf", crf, "-preset", "medium", "-pix_fmt", "yuv420p"].map(String::from));
    };
    match to {
        "webm" => {
            let crf = ["33", "31", "28"][p];
            push(&mut a, &["-c:v", "libvpx-vp9", "-crf", crf, "-b:v", "0", "-row-mt", "1", "-pix_fmt", "yuv420p"]);
            if !mute {
                push(&mut a, &["-af", OPUS_LAYOUTS, "-c:a", "libopus", "-b:a", "128k"]);
            }
        }
        "avi" => {
            let q = ["5", "4", "3"][p];
            push(&mut a, &["-c:v", "mpeg4", "-q:v", q, "-tag:v", "XVID"]);
            if !mute {
                push(&mut a, &["-c:a", "libmp3lame", "-b:a", "192k"]);
            }
        }
        _ => {
            x264(&mut a);
            if !mute {
                push(&mut a, &["-c:a", "aac", "-b:a", "160k"]);
            }
            if to == "mp4" || to == "mov" {
                push(&mut a, &["-movflags", "+faststart"]);
            }
        }
    }
    if mute {
        a.push("-an".into());
    }
    push(&mut a, &["-sn", "-dn", "-f", muxer(to)]);
    a.push(output.to_string_lossy().into_owned());
    a
}

/// Opus takes mono, stereo and the usual surround layouts only; "5.1(side)" and friends are remapped to the nearest.
const OPUS_LAYOUTS: &str = "aformat=channel_layouts=7.1|5.1|stereo|mono";

fn muxer(to: &str) -> &'static str {
    match to {
        "mp4" => "mp4",
        "webm" => "webm",
        "mkv" => "matroska",
        "mov" => "mov",
        "avi" => "avi",
        _ => "mp4",
    }
}

fn secs(s: f64) -> String {
    let t = format!("{s:.3}");
    t.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// The last line of FFmpeg's messages that says something ("Conversion failed!" doesn't), without the "[mp4 @
/// 0x55d...]" in front.
fn last_meaningful<'a>(lines: impl DoubleEndedIterator<Item = &'a str>) -> Option<String> {
    for l in lines.rev() {
        let l = l.trim();
        if l.is_empty() || l == "Conversion failed!" || l.starts_with("At least one output file") || l.starts_with("Exiting") {
            continue;
        }
        let l = match (l.starts_with('['), l.find("] ")) {
            (true, Some(i)) if l[..i].contains(" @ ") => &l[i + 2..],
            _ => l,
        };
        return Some(l.to_string());
    }
    None
}

pub fn convert(req: &Request, to: &str, ctx: &mut Ctx) -> Result<Outcome> {
    let ffmpeg = ctx.ffmpeg.clone().filter(|p| p.exists() || p.components().count() == 1).ok_or("no_ffmpeg")?;
    let input = &req.inputs[0];
    if !input.is_file() {
        return Err("read: not a file".into());
    }
    let info = probe(&ffmpeg, input)?;
    let is_audio = AUDIO.contains(&to);
    if is_audio && !info.has_audio {
        return Err("bad_input: there is no sound in this file".into());
    }
    if !is_audio && !info.has_video {
        return Err("bad_input: there is no picture in this file".into());
    }
    ctx.check()?;
    let opts = &req.opts;
    // the length the output will have: what progress counts against
    let start = opts.start.filter(|s| s.is_finite() && *s > 0.0).unwrap_or(0.0);
    let total = match (opts.end.filter(|e| e.is_finite() && *e > start), info.duration) {
        (Some(e), Some(d)) => e.min(d) - start,
        (Some(e), None) => e - start,
        (None, Some(d)) => d - start,
        (None, None) => 0.0,
    };
    let tmp = util::temp_for(&req.output);
    let _ = std::fs::remove_file(&tmp);
    let argv = args(input, &tmp, to, opts, info.has_video);
    let result = run(&ffmpeg, &argv, total, ctx);
    if let Err(e) = result {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    if std::fs::metadata(&tmp).map(|m| m.len()).unwrap_or(0) == 0 {
        let _ = std::fs::remove_file(&tmp);
        return Err("ffmpeg: the result is empty".into());
    }
    let bytes = util::publish(&tmp, &req.output)?;
    Ok(Outcome { output: req.output.clone(), bytes, note: None })
}

/// Runs FFmpeg with `argv`, reporting progress against `total` seconds (0: unknown, then read from its "Duration:"
/// line), and killing it when the person cancels.
fn run(ffmpeg: &Path, argv: &[String], total: f64, ctx: &mut Ctx) -> Result<()> {
    let mut child = command(ffmpeg)
        .args(argv)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| util::err("ffmpeg", e))?;
    let (tx, rx) = mpsc::channel::<Msg>();
    // -progress writes key=value lines on stdout: out_time_us is how far it got
    let stdout = child.stdout.take();
    let tx_out = tx.clone();
    let out_thread = std::thread::spawn(move || {
        let Some(out) = stdout else { return };
        for line in BufReader::new(out).lines() {
            let Ok(line) = line else { break };
            let Some((k, v)) = line.split_once('=') else { continue };
            let us = match k {
                "out_time_us" | "out_time_ms" => v.trim().parse::<i64>().ok(),
                _ => None,
            };
            if let Some(us) = us.filter(|u| *u >= 0) {
                let _ = tx_out.send(Msg::Time(us as f64 / 1e6));
            }
        }
    });
    // stderr: the last lines are the error message, and "Duration:" is the length when it wasn't known before
    let stderr = child.stderr.take();
    let err_thread = std::thread::spawn(move || {
        let mut last: VecDeque<String> = VecDeque::new();
        let Some(err) = stderr else { return last };
        let mut reader = BufReader::new(err);
        let mut buf = Vec::new();
        loop {
            buf.clear();
            match reader.by_ref().take(64 * 1024).read_until(b'\n', &mut buf) {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
            let line = String::from_utf8_lossy(&buf).trim_end().to_string();
            if let Some(d) = line.trim().strip_prefix("Duration:") {
                if let Some(d) = d.split(',').next().and_then(|t| parse_clock(t.trim())) {
                    let _ = tx.send(Msg::Duration(d));
                }
            }
            last.push_back(line);
            if last.len() > 40 {
                last.pop_front();
            }
        }
        last
    });

    let mut total = total;
    let mut cancelled = false;
    let status = loop {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(Msg::Time(t)) if total > 0.0 => ctx.report((t / total).min(0.99) as f32),
            Ok(Msg::Duration(d)) if total <= 0.0 => total = d,
            // both readers are done: FFmpeg is about to end
            Err(mpsc::RecvTimeoutError::Disconnected) => std::thread::sleep(Duration::from_millis(20)),
            _ => {}
        }
        if ctx.cancelled() {
            let _ = child.kill();
            let _ = child.wait();
            cancelled = true;
            break None;
        }
        match child.try_wait() {
            Ok(Some(st)) => break Some(st),
            Ok(None) => {}
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(util::err("ffmpeg", e));
            }
        }
    };
    let _ = out_thread.join();
    let lines = err_thread.join().unwrap_or_default();
    // the progress lines that came in last
    for m in rx.try_iter() {
        if let Msg::Time(t) = m {
            if total > 0.0 {
                ctx.report((t / total).min(0.99) as f32);
            }
        }
    }
    if cancelled {
        return Err("cancelled".into());
    }
    match status {
        Some(st) if st.success() => Ok(()),
        _ => {
            let why = last_meaningful(lines.iter().map(String::as_str)).unwrap_or_else(|| "it stopped without saying why".into());
            Err(format!("ffmpeg: {why}"))
        }
    }
}

enum Msg {
    Time(f64),
    Duration(f64),
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::AtomicBool;

    fn line(v: &[String]) -> String {
        v.join(" ")
    }

    const HEAD: &str = "-hide_banner -nostdin -y -progress pipe:1 -nostats";

    #[test]
    fn audio_args() {
        let (i, o) = (Path::new("in.mp4"), Path::new(".out.mp3.part"));
        let d = Options::default();
        assert_eq!(
            line(&args(i, o, "mp3", &d, true)),
            format!("{HEAD} -i in.mp4 -map 0:a:0 -vn -sn -dn -c:a libmp3lame -b:a 192k -id3v2_version 3 -f mp3 .out.mp3.part")
        );
        let q = Options { quality: Some(100), start: Some(1.5), end: Some(4.0), ..Default::default() };
        assert_eq!(
            line(&args(Path::new("a.wav"), o, "mp3", &q, false)),
            format!("{HEAD} -ss 1.5 -i a.wav -t 2.5 -map 0:a:0 -sn -dn -c:a libmp3lame -b:a 320k -id3v2_version 3 -f mp3 .out.mp3.part")
        );
        let b = Options { audio_bitrate: Some(96), ..Default::default() };
        assert!(line(&args(i, o, "m4a", &b, false)).ends_with("-c:a aac -b:a 96k -movflags +faststart -f ipod .out.mp3.part"));
        assert!(line(&args(i, o, "wav", &d, false)).ends_with("-c:a pcm_s16le -f wav .out.mp3.part"));
        assert!(line(&args(i, o, "flac", &d, false)).ends_with("-c:a flac -f flac .out.mp3.part"));
        assert!(line(&args(i, o, "ogg", &d, false)).ends_with("-c:a libvorbis -q:a 5 -f ogg .out.mp3.part"));
        assert!(line(&args(i, o, "opus", &d, false)).ends_with("-af aformat=channel_layouts=7.1|5.1|stereo|mono -c:a libopus -b:a 128k -f opus .out.mp3.part"));
        assert!(line(&args(i, o, "aiff", &d, false)).ends_with("-c:a pcm_s16be -f aiff .out.mp3.part"));
        // only an end: the length from the beginning
        let e = Options { end: Some(10.0), ..Default::default() };
        assert!(line(&args(i, o, "wav", &e, false)).contains("-i in.mp4 -t 10 -map"));
    }

    #[test]
    fn video_args() {
        let (i, o) = (Path::new("in.mov"), Path::new("tmp"));
        let d = Options::default();
        assert_eq!(
            line(&args(i, o, "mp4", &d, true)),
            format!("{HEAD} -i in.mov -map 0:v:0 -map 0:a:0? -vf scale='trunc(iw/2)*2':'trunc(ih/2)*2' -c:v libx264 -crf 23 -preset medium -pix_fmt yuv420p -c:a aac -b:a 160k -movflags +faststart -sn -dn -f mp4 tmp")
        );
        let small = Options { preset: Some("small".into()), max_height: Some(720), mute: Some(true), fps: Some(30), ..Default::default() };
        assert_eq!(
            line(&args(i, o, "mkv", &small, true)),
            format!("{HEAD} -i in.mov -map 0:v:0 -vf fps=30,scale=-2:'min(ih,720)':flags=lanczos -c:v libx264 -crf 28 -preset medium -pix_fmt yuv420p -an -sn -dn -f matroska tmp")
        );
        let q = Options { preset: Some("quality".into()), max_width: Some(1280), max_height: Some(720), ..Default::default() };
        assert_eq!(
            line(&args(i, o, "webm", &q, true)),
            format!("{HEAD} -i in.mov -map 0:v:0 -map 0:a:0? -vf scale='min(iw,1280)':'min(ih,720)':force_original_aspect_ratio=decrease:force_divisible_by=2:flags=lanczos -c:v libvpx-vp9 -crf 28 -b:v 0 -row-mt 1 -pix_fmt yuv420p -af aformat=channel_layouts=7.1|5.1|stereo|mono -c:a libopus -b:a 128k -sn -dn -f webm tmp")
        );
        assert!(line(&args(i, o, "avi", &d, true)).ends_with("-map 0:v:0 -map 0:a:0? -c:v mpeg4 -q:v 4 -tag:v XVID -c:a libmp3lame -b:a 192k -sn -dn -f avi tmp"));
        assert!(line(&args(i, o, "mov", &d, true)).ends_with("-c:a aac -b:a 160k -movflags +faststart -sn -dn -f mov tmp"));
        assert_eq!(
            line(&args(i, o, "gif", &Options { fps: Some(10), start: Some(2.0), end: Some(5.0), ..Default::default() }, true)),
            format!("{HEAD} -ss 2 -i in.mov -t 3 -filter_complex [0:v:0]fps=10,scale='min(iw,480)':-1:flags=lanczos,split[a][b];[a]palettegen=stats_mode=diff[p];[b][p]paletteuse=dither=bayer:bayer_scale=5:diff_mode=rectangle -an -sn -dn -loop 0 -f gif tmp")
        );
    }

    #[test]
    fn reads_ffmpeg_description() {
        let text = "Input #0, mov,mp4,m4a,3gp,3g2,mj2, from 'x.mp4':\n  Metadata:\n    major_brand     : isom\n  Duration: 00:01:02.50, start: 0.000000, bitrate: 1205 kb/s\n  Stream #0:0[0x1](und): Video: h264 (High) (avc1 / 0x31637661), yuv420p(progressive), 1920x1080 [SAR 1:1 DAR 16:9], 1000 kb/s, 25 fps, 25 tbr, 12800 tbn (default)\n  Stream #0:1[0x2](und): Audio: aac (LC) (mp4a / 0x6134706D), 48000 Hz, stereo, fltp, 192 kb/s (default)\nAt least one output file must be specified\n";
        let info = parse_probe(text);
        assert_eq!(
            info,
            MediaInfo {
                duration: Some(62.5),
                has_video: true,
                has_audio: true,
                width: Some(1920),
                height: Some(1080),
                video_codec: Some("h264".into()),
                audio_codec: Some("aac".into())
            }
        );
        let mp3 = "  Duration: 00:03:00.00, start: 0.025057, bitrate: 320 kb/s\n  Stream #0:0: Audio: mp3, 44100 Hz, stereo, fltp, 320 kb/s\n  Stream #0:1: Video: mjpeg (Baseline), yuvj420p(pc, bt470bg/unknown/unknown), 500x500 [SAR 1:1 DAR 1:1], 90k tbr, 90k tbn (attached pic)\n";
        let info = parse_probe(mp3);
        assert!(info.has_audio && !info.has_video && info.width.is_none());
        assert_eq!(last_meaningful(["[mp4 @ 0x5591] Could not find tag for codec", "Conversion failed!", ""].into_iter()).unwrap(), "Could not find tag for codec");
    }

    #[test]
    fn needs_ffmpeg() {
        let cancel = AtomicBool::new(false);
        let mut prog = |_p: f32| {};
        let mut ctx = Ctx { progress: &mut prog, cancel: &cancel, ffmpeg: None };
        let req = Request { inputs: vec!["a.mp3".into()], output: "b.wav".into(), to: "wav".into(), opts: Options::default() };
        assert_eq!(convert(&req, "wav", &mut ctx).unwrap_err(), "no_ffmpeg");
    }

    // ---- with FFmpeg itself (skipped when it isn't installed)

    fn find_ffmpeg() -> Option<PathBuf> {
        let p = std::env::var_os("FFMPEG").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("ffmpeg"));
        version(&p).map(|_| p)
    }

    fn has_encoder(ffmpeg: &Path, name: &str) -> bool {
        command(ffmpeg)
            .args(["-hide_banner", "-encoders"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).lines().any(|l| l.split_whitespace().nth(1) == Some(name)))
            .unwrap_or(false)
    }

    fn generate(ffmpeg: &Path, source: &str, out: &Path) {
        let st = command(ffmpeg)
            .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-y", "-f", "lavfi", "-i", source])
            .args(if source.starts_with("testsrc") {
                vec!["-f", "lavfi", "-i", "sine=frequency=440:duration=1", "-c:v", "mpeg4", "-c:a", "aac", "-shortest"]
            } else {
                vec![]
            })
            .arg(out)
            .stdin(Stdio::null())
            .status()
            .unwrap();
        assert!(st.success(), "making {out:?}");
    }

    fn convert_with(ffmpeg: &Path, input: &Path, to: &str, opts: Options) -> (Result<Outcome>, f32) {
        let out = input.with_file_name(format!("out-{}.{to}", input.extension().unwrap().to_string_lossy()));
        let req = Request { inputs: vec![input.to_path_buf()], output: out, to: to.into(), opts };
        let cancel = AtomicBool::new(false);
        let mut best = 0.0f32;
        let mut prog = |p: f32| best = best.max(p);
        let mut ctx = Ctx { progress: &mut prog, cancel: &cancel, ffmpeg: Some(ffmpeg.to_path_buf()) };
        let r = convert(&req, to, &mut ctx);
        drop(ctx);
        (r, best)
    }

    #[test]
    fn with_ffmpeg() {
        let Some(ff) = find_ffmpeg() else {
            eprintln!("FFmpeg not found: skipped");
            return;
        };
        assert!(version(&ff).unwrap().starts_with("ffmpeg version"));
        let d = tempfile::tempdir().unwrap();
        let wav = d.path().join("tone.wav");
        generate(&ff, "sine=frequency=440:duration=1", &wav);
        let clip = d.path().join("clip.mkv");
        generate(&ff, "testsrc=size=160x120:rate=10:duration=1", &clip);

        let info = probe(&ff, &clip).unwrap();
        assert!(info.has_video && info.has_audio);
        assert_eq!((info.width, info.height), (Some(160), Some(120)));
        assert!((info.duration.unwrap() - 1.0).abs() < 0.2, "{info:?}");
        let info = probe(&ff, &wav).unwrap();
        assert!(info.has_audio && !info.has_video);

        let mut jobs: Vec<(&Path, &str)> =
            vec![(wav.as_path(), "wav"), (wav.as_path(), "flac"), (clip.as_path(), "mp3"), (clip.as_path(), "mp4"), (clip.as_path(), "gif")];
        for (enc, job) in [("libmp3lame", (&wav, "mp3")), ("libopus", (&wav, "opus")), ("libvpx-vp9", (&clip, "webm")), ("aac", (&wav, "m4a"))] {
            if has_encoder(&ff, enc) {
                jobs.push((job.0.as_path(), job.1));
            } else {
                eprintln!("{enc} missing: {} skipped", job.1);
            }
        }
        for (input, to) in jobs {
            let (r, best) = convert_with(&ff, input, to, Options::default());
            let o = r.unwrap_or_else(|e| panic!("{to}: {e}"));
            assert!(o.bytes > 0 && o.output.exists(), "{to}");
            assert!(!util::temp_for(&o.output).exists());
            assert!(best >= 0.8, "{to}: progress reached {best}");
            if to != "gif" && !AUDIO.contains(&to) {
                let i = probe(&ff, &o.output).unwrap();
                assert!(i.has_video && i.has_audio, "{to}: {i:?}");
            }
        }
        // a part of it, smaller and without sound
        let opts = Options { start: Some(0.2), end: Some(0.7), max_width: Some(80), mute: Some(true), ..Default::default() };
        let (r, _) = convert_with(&ff, &clip, "mov", opts);
        let i = probe(&ff, &r.unwrap().output).unwrap();
        assert!(i.has_video && !i.has_audio);
        assert_eq!((i.width, i.height), (Some(80), Some(60)));
        assert!(i.duration.unwrap() < 0.8);

        // sound only: no picture to make a video from
        let (r, _) = convert_with(&ff, &wav, "mp4", Options::default());
        assert!(r.unwrap_err().starts_with("bad_input"));
        // not media at all
        let junk = d.path().join("junk.mp3");
        std::fs::write(&junk, b"this is not sound").unwrap();
        let (r, _) = convert_with(&ff, &junk, "wav", Options::default());
        assert!(r.unwrap_err().starts_with("bad_input"));
    }

    #[test]
    fn cancelling_stops_ffmpeg() {
        let Some(ff) = find_ffmpeg() else { return };
        let d = tempfile::tempdir().unwrap();
        let wav = d.path().join("long.wav");
        generate(&ff, "sine=frequency=440:duration=600", &wav);
        let out = d.path().join("long.flac");
        let req = Request { inputs: vec![wav], output: out.clone(), to: "flac".into(), opts: Options::default() };
        let cancel = AtomicBool::new(false);
        let flag = &cancel;
        let mut prog = |p: f32| {
            if p > 0.0 {
                flag.store(true, std::sync::atomic::Ordering::Relaxed);
            }
        };
        let mut ctx = Ctx { progress: &mut prog, cancel: &cancel, ffmpeg: Some(ff) };
        let r = convert(&req, "flac", &mut ctx);
        // a fast machine may finish before the first progress line: that's fine too
        if let Err(e) = r {
            assert_eq!(e, "cancelled");
            assert!(!out.exists() && !util::temp_for(&out).exists());
        }
    }
}

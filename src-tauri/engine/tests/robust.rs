//! Every format, to every target it offers, fed what people really drop by mistake: an empty file, noise, and noise
//! behind the right magic bytes (a renamed or cut download). The engine may refuse each one, but it never panics,
//! never hangs, and never leaves a file behind (not even its temporary one).

use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use engine;

/// A few kilobytes that look like nothing (a fixed seed, so a failure can be repeated)
fn noise(len: usize, mut seed: u64) -> Vec<u8> {
    (0..len)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 24) as u8
        })
        .collect()
}

/// The first bytes a file of this format starts with, where it has them
fn magic(id: &str) -> &'static [u8] {
    match id {
        "png" => b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR",
        "jpg" => b"\xff\xd8\xff\xe0\0\x10JFIF\0",
        "gif" => b"GIF89a",
        "webp" => b"RIFF\0\0\0\0WEBPVP8 ",
        "bmp" => b"BM",
        "tiff" => b"II*\0",
        "ico" => b"\0\0\x01\0\x01\0",
        "qoi" => b"qoif",
        "pnm" => b"P6\n4 4\n255\n",
        "hdr" => b"#?RADIANCE\n",
        "svg" => b"<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"",
        "pdf" => b"%PDF-1.7\n",
        "zip" | "docx" | "xlsx" | "ods" => b"PK\x03\x04",
        "7z" => b"7z\xbc\xaf\x27\x1c",
        "tgz" => b"\x1f\x8b\x08",
        "wav" => b"RIFF\0\0\0\0WAVEfmt ",
        "mp3" => b"ID3\x04\0",
        "flac" => b"fLaC",
        "ogg" | "opus" | "ogv" => b"OggS",
        "mp4" | "m4a" | "mov" | "3gp" => b"\0\0\0\x18ftypisom",
        "mkv" | "webm" | "mka" => b"\x1a\x45\xdf\xa3",
        "json" | "jsonl" => b"{\"a\": [1, 2, {\"b\": ",
        "xml" => b"<?xml version=\"1.0\"?><rows><row a=\"",
        "html" => b"<!doctype html><html><body><table><tr><td>",
        "yaml" => b"a:\n  - b: [",
        "toml" => b"[a]\nb = \"",
        "csv" => b"a,b,\"c\n1,",
        "srt" => b"1\n00:00:01,000 --> 00:00:0",
        "vtt" => b"WEBVTT\n\n00:01.000 --> ",
        "ass" => b"[Script Info]\n[Events]\nFormat: Layer, Start\nDialogue: 0,",
        _ => b"",
    }
}

#[test]
fn bad_files_are_refused_cleanly() {
    let ffmpeg = which_ffmpeg();
    let mut tried = 0;
    let mut slow = Vec::new();
    let mut times: Vec<(String, Duration)> = Vec::new();
    for f in engine::catalog::FORMATS {
        if f.system {
            continue; // decoded by Windows or macOS before the engine sees it
        }
        let ext = f.ext[0];
        let mut kinds: Vec<(&str, Vec<u8>)> = vec![("empty", Vec::new()), ("noise", noise(4096, 0x9e37_79b9_7f4a_7c15))];
        let m = magic(f.id);
        if !m.is_empty() {
            let mut v = m.to_vec();
            v.extend(noise(2048, 0x2545_f491_4f6c_dd1d));
            kinds.push(("cut", v));
        }
        let mut targets: Vec<&str> = f.to.to_vec();
        targets.push("zip"); // packing takes any file as it is
        for (what, bytes) in &kinds {
            for to in &targets {
                if f.ffmpeg && ffmpeg.is_none() && !engine::catalog::is_pack_target(to) {
                    continue;
                }
                let dir = tempfile::tempdir().unwrap();
                let input = dir.path().join(format!("in.{ext}"));
                std::fs::write(&input, bytes).unwrap();
                let output = dir.path().join(format!("out.{}", engine::catalog::out_ext(to)));
                let req = engine::Request { inputs: vec![input.clone()], output: output.clone(), to: to.to_string(), opts: Default::default() };
                let cancel = AtomicBool::new(false);
                let mut progress = |_: f32| {};
                let started = Instant::now();
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let mut ctx = engine::Ctx { progress: &mut progress, cancel: &cancel, ffmpeg: ffmpeg.clone() };
                    engine::convert(&req, &mut ctx)
                }));
                let took = started.elapsed();
                tried += 1;
                let case = format!("{} ({what}) -> {to}", f.id);
                let result = result.unwrap_or_else(|_| panic!("{case}: panicked"));
                times.push((case.clone(), took));
                // a cut GIF can say it is 40000 × 30000: it is then drawn as far as it goes (about a second, optimized)
                if took > Duration::from_secs(if cfg!(debug_assertions) { 20 } else { 5 }) {
                    slow.push(format!("{case}: {took:?}"));
                }
                let left = leftovers(dir.path(), &input, &output);
                match result {
                    Ok(o) => {
                        // some of these are fine (noise is valid text, an empty CSV is an empty table): what it made is whole
                        assert!(o.output.exists() && o.bytes == std::fs::metadata(&o.output).unwrap().len(), "{case}: says it made {:?}", o.output);
                        assert!(left.iter().all(|p| p == &o.output), "{case}: also left {left:?}");
                    }
                    Err(e) => {
                        assert!(!e.is_empty() && !e.contains("panicked"), "{case}: error {e:?}");
                        assert!(left.is_empty(), "{case}: refused ({e}) but left {left:?}");
                    }
                }
            }
        }
    }
    times.sort_by(|a, b| b.1.cmp(&a.1));
    eprintln!("{tried} cases; slowest: {:?}", &times[..times.len().min(3)]);
    assert!(slow.is_empty(), "too slow for a bad file:\n{}", slow.join("\n"));
    assert!(tried > 500, "only {tried} cases ran");
}

/// Everything in the folder but the input itself
fn leftovers(dir: &Path, input: &Path, _output: &Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    for e in walk(dir) {
        if e != input {
            out.push(e);
        }
    }
    out
}

fn walk(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut v = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                v.push(p.clone());
                v.extend(walk(&p));
            } else {
                v.push(p);
            }
        }
    }
    v
}

fn which_ffmpeg() -> Option<std::path::PathBuf> {
    std::env::var_os("PATH").and_then(|paths| std::env::split_paths(&paths).map(|d| d.join("ffmpeg")).find(|p| p.is_file()))
}

//! StellarConvert's conversion engine. One call converts one file (or several into one, for a PDF or an archive) into
//! another format, in pure Rust, except sound and video, which go through FFmpeg (media.rs builds its arguments and
//! reads its progress). The app (../src/main.rs) runs the calls on a pool of threads and reports their progress.
//!
//! Rules every converter keeps:
//! - The input is never changed, and nothing that is already on the disk is ever replaced: the result is written to a
//!   temporary file beside the output, flushed, then renamed to the output, which must not exist yet (`exists`).
//!   A crash or a full disk never leaves half a file under the output's name.
//! - Progress goes from 0.0 to 1.0 through the callback, and the cancel flag is checked often; a cancelled job leaves
//!   nothing behind (`cancelled`).
//! - Errors are short codes the interface translates (`unsupported`, `cancelled`, `exists`, `too_big`, `no_ffmpeg`),
//!   or `code: detail` for the ones that carry a reason (`read: ...`, `write: ...`, `bad_input: ...`).

pub mod archive;
pub mod catalog;
pub mod data;
pub mod doc;
pub mod image_conv;
pub mod media;
pub mod pdf;
pub mod subs;
pub mod util;

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

/// What the person chose for a conversion. Every field is optional: a converter uses what applies to it and a
/// sensible default for the rest.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Options {
    /// 1..=100: lossy images (JPEG, WebP), and the quality step of sound and video (media.rs maps it)
    pub quality: Option<u8>,
    /// the picture fits in this box (keeping its proportions; never made larger)
    pub max_width: Option<u32>,
    pub max_height: Option<u32>,
    /// a picture scaled by this factor (0.05..=4.0), before max_width / max_height
    pub scale: Option<f32>,
    /// turned clockwise: 0, 90, 180 or 270 (after the camera's own orientation, which is always applied)
    pub rotate: Option<u16>,
    /// the colour transparent pixels get in a format without transparency (JPEG, BMP...), "#RRGGBB"; white by default
    pub background: Option<String>,
    /// the sizes inside an .ico (16, 24, 32, 48, 64, 128, 256); 16, 32, 48 and 256 by default
    pub ico_sizes: Option<Vec<u32>>,
    /// a text output's encoding: "utf-8" (default), "utf-8-bom", "utf-16le", "utf-16be", "windows-1252", "iso-8859-1"...
    pub encoding: Option<String>,
    /// a text output's line ends: "lf" (default) or "crlf"
    pub line_ends: Option<String>,
    /// a table's separator when the input is CSV-like and it can't be guessed, or for the output: ',' ';' '\t' '|'
    pub delimiter: Option<String>,
    /// which sheet of a workbook (its name); the first one by default
    pub sheet: Option<String>,
    /// JSON, XML: indented (default) or on one line
    pub pretty: Option<bool>,
    /// sound: the bit rate in kbit/s for lossy formats (MP3, AAC, Opus, Vorbis); from quality when not given
    pub audio_bitrate: Option<u32>,
    /// video: "small", "balanced" (default) or "quality"
    pub preset: Option<String>,
    /// video and GIF: frames per second (GIF 12 by default; video keeps its own)
    pub fps: Option<u32>,
    /// sound and video: drop the sound (video) or keep only it; "mute" removes the sound from a video
    pub mute: Option<bool>,
    /// sound and video: start and end of the part kept, in seconds
    pub start: Option<f64>,
    pub end: Option<f64>,
    /// archives: the compression level 0..=9 (6 by default)
    pub level: Option<u32>,
    /// PDF from pictures: "a4", "letter" or "fit" (each page the size of its picture, the default)
    pub page: Option<String>,
    /// subtitles: every cue shifted by this many seconds (negative: earlier)
    pub shift: Option<f64>,
}

/// One conversion: `inputs` (usually one file; several for "into one PDF" or "into one archive") become `output`, in
/// the format `to` (a format id from catalog.rs, the output's usual extension: "png", "mp3", "xlsx"...).
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Request {
    pub inputs: Vec<PathBuf>,
    pub output: PathBuf,
    pub to: String,
    #[serde(default)]
    pub opts: Options,
}

/// What a finished conversion made.
#[derive(Debug, Clone, Serialize)]
pub struct Outcome {
    pub output: PathBuf,
    pub bytes: u64,
    /// something the person should know ("3 sheets: only the first one was converted"), in English (translated by the
    /// interface when it knows the sentence)
    pub note: Option<String>,
}

pub type Result<T> = std::result::Result<T, String>;

/// The progress callback (0.0..=1.0) and the cancel flag every converter gets.
pub struct Ctx<'a> {
    pub progress: &'a mut dyn FnMut(f32),
    pub cancel: &'a AtomicBool,
    /// FFmpeg (media.rs), when the app found or downloaded it
    pub ffmpeg: Option<PathBuf>,
}

impl Ctx<'_> {
    pub fn cancelled(&self) -> bool {
        self.cancel.load(std::sync::atomic::Ordering::Relaxed)
    }
    /// Err("cancelled") when the person stopped it: `ctx.check()?` between steps.
    pub fn check(&self) -> Result<()> {
        if self.cancelled() {
            Err("cancelled".into())
        } else {
            Ok(())
        }
    }
    pub fn report(&mut self, p: f32) {
        (self.progress)(p.clamp(0.0, 1.0));
    }
}

/// Converts, choosing the converter by the input's kind and the target. The output's folder must exist.
pub fn convert(req: &Request, ctx: &mut Ctx) -> Result<Outcome> {
    if req.inputs.is_empty() {
        return Err("bad_input: no file".into());
    }
    if req.output.exists() {
        return Err("exists".into());
    }
    let to = req.to.to_ascii_lowercase();
    ctx.report(0.0);
    // any files, of any kind, packed into one archive
    if catalog::is_pack_target(&to) && (req.inputs.len() > 1 || catalog::format_of(&req.inputs[0]).map(|f| f.kind) != Some(catalog::Kind::Archive)) {
        return finish(archive::pack(req, &to, ctx), req, ctx);
    }
    let from = catalog::format_of(&req.inputs[0]).ok_or("unsupported")?;
    if !catalog::can_convert(from.id, &to) {
        return Err("unsupported".into());
    }
    let out = match from.kind {
        catalog::Kind::Image if to == "pdf" => pdf::from_images(req, ctx),
        catalog::Kind::Image => image_conv::convert(req, &to, ctx),
        catalog::Kind::Pdf => pdf::convert(req, &to, ctx),
        catalog::Kind::Audio | catalog::Kind::Video => media::convert(req, &to, ctx),
        catalog::Kind::Document => doc::convert(req, &to, ctx),
        catalog::Kind::Data => data::convert(req, &to, ctx),
        catalog::Kind::Archive => archive::convert(req, &to, ctx),
        catalog::Kind::Subtitles => subs::convert(req, &to, ctx),
    };
    finish(out, req, ctx)
}

fn finish(out: Result<Outcome>, req: &Request, ctx: &mut Ctx) -> Result<Outcome> {
    match out {
        Ok(o) => {
            ctx.report(1.0);
            Ok(o)
        }
        Err(e) => {
            util::forget_temp(&req.output);
            Err(e)
        }
    }
}

//! Every format StellarConvert knows: what it reads and what each one can become. This table is the one source of
//! truth: the interface gets it from the app (`formats` in main.rs), and its copy for the browser preview,
//! src/js/catalog.js, is written from it by `cargo test` (the test at the end fails while the copy is out of date and
//! writes the new one, so a second run passes).

use serde::Serialize;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Image,
    Pdf,
    Audio,
    Video,
    Document,
    Data,
    Archive,
    Subtitles,
}

#[derive(Debug, Clone, Serialize)]
pub struct Format {
    /// the format's id: its usual extension, lower case
    pub id: &'static str,
    /// its name as people know it (not translated: product and format names stay as they are)
    pub name: &'static str,
    pub kind: Kind,
    /// every extension it is read from (the id first)
    pub ext: &'static [&'static str],
    /// what it can be converted into (format ids)
    pub to: &'static [&'static str],
    /// needs FFmpeg (sound and video)
    pub ffmpeg: bool,
    /// read by the interface rather than the engine (PDF pages are drawn by pdf.js in the webview)
    pub web: bool,
    /// decoded by the system's own codec first (iPhone photos: Windows' WIC, macOS' sips), then converted as a JPEG
    pub system: bool,
}

const IMG_OUT: &[&str] = &["png", "jpg", "webp", "gif", "bmp", "ico", "tiff", "tga", "qoi", "pdf"];
const AUDIO_OUT: &[&str] = &["mp3", "m4a", "wav", "flac", "ogg", "opus", "aiff"];
const VIDEO_OUT: &[&str] = &["mp4", "webm", "mkv", "mov", "avi", "gif", "mp3", "m4a", "wav", "flac", "ogg", "opus"];
const DOC_OUT: &[&str] = &["md", "html", "txt", "docx"];
const DATA_OUT: &[&str] = &["csv", "tsv", "json", "jsonl", "yaml", "toml", "xml", "xlsx"];
const ARC_OUT: &[&str] = &["zip", "7z", "tar", "tgz"];
const SUB_OUT: &[&str] = &["srt", "vtt", "ass", "lrc", "sbv", "txt"];

macro_rules! f {
    ($id:expr, $name:expr, $kind:ident, [$($e:expr),*], $to:expr) => {
        Format { id: $id, name: $name, kind: Kind::$kind, ext: &[$($e),*], to: $to, ffmpeg: false, web: false, system: false }
    };
    ($id:expr, $name:expr, $kind:ident, [$($e:expr),*], $to:expr, ffmpeg) => {
        Format { id: $id, name: $name, kind: Kind::$kind, ext: &[$($e),*], to: $to, ffmpeg: true, web: false, system: false }
    };
    ($id:expr, $name:expr, $kind:ident, [$($e:expr),*], $to:expr, web) => {
        Format { id: $id, name: $name, kind: Kind::$kind, ext: &[$($e),*], to: $to, ffmpeg: false, web: true, system: false }
    };
    ($id:expr, $name:expr, $kind:ident, [$($e:expr),*], $to:expr, system) => {
        Format { id: $id, name: $name, kind: Kind::$kind, ext: &[$($e),*], to: $to, ffmpeg: false, web: false, system: true }
    };
}

pub static FORMATS: &[Format] = &[
    // pictures
    f!("png", "PNG", Image, ["png", "apng"], IMG_OUT),
    f!("jpg", "JPEG", Image, ["jpg", "jpeg", "jpe", "jfif"], IMG_OUT),
    f!("webp", "WebP", Image, ["webp"], IMG_OUT),
    f!("gif", "GIF", Image, ["gif"], IMG_OUT),
    f!("bmp", "BMP", Image, ["bmp", "dib"], IMG_OUT),
    f!("ico", "ICO", Image, ["ico"], IMG_OUT),
    f!("tiff", "TIFF", Image, ["tiff", "tif"], IMG_OUT),
    f!("tga", "TGA", Image, ["tga"], IMG_OUT),
    f!("qoi", "QOI", Image, ["qoi"], IMG_OUT),
    f!("pnm", "Netpbm", Image, ["pnm", "ppm", "pgm", "pbm", "pam"], IMG_OUT),
    f!("hdr", "Radiance HDR", Image, ["hdr"], IMG_OUT),
    f!("heic", "HEIC (iPhone)", Image, ["heic", "heif", "hif"], IMG_OUT, system),
    f!("svg", "SVG", Image, ["svg"], &["png", "jpg", "webp", "ico", "bmp", "tiff", "pdf"]),
    // PDF: its pages as pictures or its text (drawn by pdf.js in the interface); several PDFs merged into one
    f!("pdf", "PDF", Pdf, ["pdf"], &["png", "jpg", "webp", "txt", "pdf"], web),
    // sound
    f!("mp3", "MP3", Audio, ["mp3"], AUDIO_OUT, ffmpeg),
    f!("wav", "WAV", Audio, ["wav", "wave"], AUDIO_OUT, ffmpeg),
    f!("flac", "FLAC", Audio, ["flac"], AUDIO_OUT, ffmpeg),
    f!("m4a", "AAC (M4A)", Audio, ["m4a", "aac", "m4b"], AUDIO_OUT, ffmpeg),
    f!("ogg", "Ogg Vorbis", Audio, ["ogg", "oga"], AUDIO_OUT, ffmpeg),
    f!("opus", "Opus", Audio, ["opus"], AUDIO_OUT, ffmpeg),
    f!("aiff", "AIFF", Audio, ["aiff", "aif", "aifc"], AUDIO_OUT, ffmpeg),
    f!("wma", "WMA", Audio, ["wma"], AUDIO_OUT, ffmpeg),
    f!("amr", "AMR", Audio, ["amr"], AUDIO_OUT, ffmpeg),
    f!("ac3", "AC-3", Audio, ["ac3", "eac3"], AUDIO_OUT, ffmpeg),
    f!("mka", "Matroska audio", Audio, ["mka"], AUDIO_OUT, ffmpeg),
    // video
    f!("mp4", "MP4", Video, ["mp4", "m4v"], VIDEO_OUT, ffmpeg),
    f!("mov", "QuickTime", Video, ["mov", "qt"], VIDEO_OUT, ffmpeg),
    f!("mkv", "Matroska", Video, ["mkv"], VIDEO_OUT, ffmpeg),
    f!("webm", "WebM", Video, ["webm"], VIDEO_OUT, ffmpeg),
    f!("avi", "AVI", Video, ["avi"], VIDEO_OUT, ffmpeg),
    f!("wmv", "WMV", Video, ["wmv", "asf"], VIDEO_OUT, ffmpeg),
    f!("flv", "Flash video", Video, ["flv"], VIDEO_OUT, ffmpeg),
    f!("3gp", "3GP", Video, ["3gp", "3g2"], VIDEO_OUT, ffmpeg),
    f!("mpg", "MPEG", Video, ["mpg", "mpeg", "m2v", "vob"], VIDEO_OUT, ffmpeg),
    f!("ts", "MPEG-TS", Video, ["ts", "mts", "m2ts"], VIDEO_OUT, ffmpeg),
    f!("ogv", "Ogg video", Video, ["ogv"], VIDEO_OUT, ffmpeg),
    // documents
    f!("md", "Markdown", Document, ["md", "markdown", "mdown", "mkd"], DOC_OUT),
    f!("html", "HTML", Document, ["html", "htm", "xhtml"], DOC_OUT),
    f!("txt", "Text", Document, ["txt", "text"], DOC_OUT),
    f!("docx", "Word", Document, ["docx"], DOC_OUT),
    // data
    f!("csv", "CSV", Data, ["csv"], DATA_OUT),
    f!("tsv", "TSV", Data, ["tsv", "tab"], DATA_OUT),
    f!("json", "JSON", Data, ["json"], DATA_OUT),
    f!("jsonl", "JSON Lines", Data, ["jsonl", "ndjson"], DATA_OUT),
    f!("yaml", "YAML", Data, ["yaml", "yml"], DATA_OUT),
    f!("toml", "TOML", Data, ["toml"], DATA_OUT),
    f!("xml", "XML", Data, ["xml"], DATA_OUT),
    f!("xlsx", "Excel", Data, ["xlsx", "xlsm", "xlsb", "xls"], DATA_OUT),
    f!("ods", "OpenDocument spreadsheet", Data, ["ods"], DATA_OUT),
    // archives
    f!("zip", "ZIP", Archive, ["zip"], ARC_OUT),
    f!("7z", "7-Zip", Archive, ["7z"], ARC_OUT),
    f!("tar", "TAR", Archive, ["tar"], ARC_OUT),
    f!("tgz", "TAR.GZ", Archive, ["tgz", "tar.gz"], ARC_OUT),
    // subtitles
    f!("srt", "SubRip", Subtitles, ["srt"], SUB_OUT),
    f!("vtt", "WebVTT", Subtitles, ["vtt"], SUB_OUT),
    f!("ass", "Advanced SubStation", Subtitles, ["ass", "ssa"], SUB_OUT),
    f!("lrc", "LRC lyrics", Subtitles, ["lrc"], SUB_OUT),
    f!("sbv", "YouTube SBV", Subtitles, ["sbv"], SUB_OUT),
];

/// The format of a file by its name ("x.tar.gz" is TAR.GZ, not a gzip of something).
pub fn format_of(p: &Path) -> Option<&'static Format> {
    let name = p.file_name()?.to_string_lossy().to_ascii_lowercase();
    if name.ends_with(".tar.gz") {
        return by_id("tgz");
    }
    let ext = name.rsplit_once('.')?.1;
    FORMATS.iter().find(|f| f.ext.contains(&ext))
}

pub fn by_id(id: &str) -> Option<&'static Format> {
    FORMATS.iter().find(|f| f.id == id)
}

pub fn can_convert(from: &str, to: &str) -> bool {
    by_id(from).map(|f| f.to.contains(&to)).unwrap_or(false)
}

/// Archives any file can be packed into.
pub fn is_pack_target(to: &str) -> bool {
    ARC_OUT.contains(&to)
}

/// The extension a format's output gets.
pub fn out_ext(to: &str) -> &str {
    match to {
        "tgz" => "tar.gz",
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_target_is_a_known_format_or_a_plain_output() {
        // a target must be something the catalog names, so the interface can show it
        let extra = ["txt", "aiff", "gif"];
        for f in FORMATS {
            assert_eq!(f.ext[0], if f.id == "tgz" { "tgz" } else { f.id }, "{}: the id is its first extension", f.id);
            for t in f.to {
                assert!(by_id(t).is_some() || extra.contains(t), "{} -> {t}: unknown target", f.id);
            }
        }
    }

    #[test]
    fn names() {
        assert_eq!(format_of(Path::new("a/b/Photo.JPEG")).unwrap().id, "jpg");
        assert_eq!(format_of(Path::new("backup.tar.gz")).unwrap().id, "tgz");
        assert!(format_of(Path::new("noext")).is_none());
        assert!(can_convert("png", "webp"));
        assert!(!can_convert("png", "mp3"));
    }

    /// The interface's copy of this table (src/js/catalog.js), for the browser preview and the formats page.
    #[test]
    fn catalog_js_is_current() {
        let json = serde_json::to_string(FORMATS).unwrap();
        let js = format!(
            "/* StellarConvert · every format it knows. Written by `cargo test` in src-tauri/engine from catalog.rs: do not edit by hand. */\n'use strict';\nwindow.R = window.R || {{}};\nR.CATALOG = {json};\n"
        );
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/js/catalog.js");
        let now = std::fs::read_to_string(&path).unwrap_or_default();
        if now != js {
            std::fs::write(&path, &js).unwrap();
            panic!("src/js/catalog.js was out of date: it has been written again, run the tests once more");
        }
    }
}

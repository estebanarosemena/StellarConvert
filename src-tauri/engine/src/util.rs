//! What every converter shares: reading a file (with a size limit), text in any common encoding, and writing the
//! result safely (a temporary file beside the output, flushed, then moved to the output's name only if nothing is
//! there).

use crate::{Options, Result};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// The biggest file read whole into memory (pictures, documents, tables). Sound and video are never read here.
pub const MAX_READ: u64 = 1024 * 1024 * 1024;

pub fn err(code: &str, e: impl std::fmt::Display) -> String {
    format!("{code}: {e}")
}

/// A file's bytes, at most `MAX_READ`.
pub fn read(path: &Path) -> Result<Vec<u8>> {
    let md = fs::metadata(path).map_err(|e| err("read", e))?;
    if !md.is_file() {
        return Err("read: not a file".into());
    }
    if md.len() > MAX_READ {
        return Err("too_big".into());
    }
    let mut v = Vec::with_capacity(md.len() as usize);
    fs::File::open(path).and_then(|f| f.take(MAX_READ + 1).read_to_end(&mut v)).map_err(|e| err("read", e))?;
    if v.len() as u64 > MAX_READ {
        return Err("too_big".into());
    }
    Ok(v)
}

/// Text from bytes: UTF-8 (with or without its BOM), UTF-16 with a BOM, and otherwise Windows-1252 (what old Windows
/// programs wrote), so an accented CSV from Excel reads right.
pub fn decode_text(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(rest).into_owned();
    }
    if bytes.starts_with(&[0xFF, 0xFE]) {
        return encoding_rs::UTF_16LE.decode_without_bom_handling(&bytes[2..]).0.into_owned();
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        return encoding_rs::UTF_16BE.decode_without_bom_handling(&bytes[2..]).0.into_owned();
    }
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => encoding_rs::WINDOWS_1252.decode_without_bom_handling(bytes).0.into_owned(),
    }
}

pub fn read_text(path: &Path) -> Result<String> {
    Ok(decode_text(&read(path)?))
}

/// Text as bytes in the encoding and with the line ends the person chose (UTF-8 and \n by default).
pub fn encode_text(s: &str, opts: &Options) -> Vec<u8> {
    let s = s.replace("\r\n", "\n");
    let s = if opts.line_ends.as_deref() == Some("crlf") { s.replace('\n', "\r\n") } else { s };
    match opts.encoding.as_deref().unwrap_or("utf-8").to_ascii_lowercase().as_str() {
        "utf-8-bom" | "utf8-bom" => {
            let mut v = vec![0xEF, 0xBB, 0xBF];
            v.extend_from_slice(s.as_bytes());
            v
        }
        "utf-16le" | "utf-16" => {
            let mut v = vec![0xFF, 0xFE];
            for u in s.encode_utf16() {
                v.extend_from_slice(&u.to_le_bytes());
            }
            v
        }
        "utf-16be" => {
            let mut v = vec![0xFE, 0xFF];
            for u in s.encode_utf16() {
                v.extend_from_slice(&u.to_be_bytes());
            }
            v
        }
        "utf-8" | "utf8" | "" => s.into_bytes(),
        other => match encoding_rs::Encoding::for_label(other.as_bytes()) {
            Some(enc) => enc.encode(&s).0.into_owned(),
            None => s.into_bytes(),
        },
    }
}

/// The temporary file a result is written to before it takes the output's name: beside it, hidden by its dot. Only
/// the start of the name goes in it (a folder entry holds 255 characters).
pub fn temp_for(output: &Path) -> PathBuf {
    let dir = output.parent().unwrap_or(Path::new("."));
    let name = output.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut stem = String::new();
    for c in name.chars() {
        if stem.len() + c.len_utf8() > 96 {
            break;
        }
        stem.push(c);
    }
    dir.join(format!(".{stem}.stellarconvert-part"))
}

/// A leftover temporary file of a conversion that failed or was cancelled goes away.
pub fn forget_temp(output: &Path) {
    let _ = fs::remove_file(temp_for(output));
}

/// The finished temporary file takes the output's name, only if nothing has that name (a file that appeared there
/// meanwhile is never replaced). Its size is returned.
pub fn publish(tmp: &Path, output: &Path) -> Result<u64> {
    if output.exists() {
        let _ = fs::remove_file(tmp);
        return Err("exists".into());
    }
    // a hard link fails if the name is taken (no race); file systems without links (FAT, some network drives) rename
    match fs::hard_link(tmp, output) {
        Ok(()) => {
            let _ = fs::remove_file(tmp);
        }
        Err(_) => {
            if output.exists() {
                let _ = fs::remove_file(tmp);
                return Err("exists".into());
            }
            fs::rename(tmp, output).map_err(|e| {
                let _ = fs::remove_file(tmp);
                err("write", e)
            })?;
        }
    }
    Ok(fs::metadata(output).map(|m| m.len()).unwrap_or(0))
}

/// Writes the result through `f`, which gets the temporary file; then publishes it.
pub fn write_with(output: &Path, f: impl FnOnce(&mut fs::File) -> Result<()>) -> Result<u64> {
    let tmp = temp_for(output);
    let run = || -> Result<()> {
        let mut file = fs::File::create(&tmp).map_err(|e| err("write", e))?;
        f(&mut file)?;
        file.flush().map_err(|e| err("write", e))?;
        file.sync_all().map_err(|e| err("write", e))?;
        Ok(())
    };
    if let Err(e) = run() {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    publish(&tmp, output)
}

/// Writes these bytes as the result.
pub fn write_bytes(output: &Path, bytes: &[u8]) -> Result<u64> {
    write_with(output, |f| f.write_all(bytes).map_err(|e| err("write", e)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_replaces() {
        let d = tempfile::tempdir().unwrap();
        let out = d.path().join("a.txt");
        assert_eq!(write_bytes(&out, b"one").unwrap(), 3);
        assert_eq!(write_bytes(&out, b"two").unwrap_err(), "exists");
        assert_eq!(fs::read(&out).unwrap(), b"one");
        assert!(!temp_for(&out).exists());
    }

    #[test]
    fn encodings() {
        assert_eq!(decode_text(&[0xEF, 0xBB, 0xBF, b'h', b'i']), "hi");
        assert_eq!(decode_text(&[0x63, 0x61, 0x66, 0xE9]), "café");
        let o = Options { encoding: Some("windows-1252".into()), line_ends: Some("crlf".into()), ..Default::default() };
        assert_eq!(encode_text("café\nx", &o), vec![0x63, 0x61, 0x66, 0xE9, b'\r', b'\n', b'x']);
        let o = Options { encoding: Some("utf-16le".into()), ..Default::default() };
        assert_eq!(encode_text("a", &o), vec![0xFF, 0xFE, b'a', 0]);
    }
}

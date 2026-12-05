//! Subtitles: SubRip (.srt), WebVTT (.vtt), Advanced SubStation (.ass, .ssa), LRC lyrics (.lrc) and YouTube's SBV,
//! read into one list of cues (a start, an end and some text) and written in any of them, or as plain text.
//!
//! The text of a cue keeps only what every format can show: lines, and italic, bold and underline as <i>, <b>, <u>
//! (SubRip and WebVTT write them like that; ASS gets its {\i1} tags back; LRC, SBV and plain text lose them). Colours,
//! positions and karaoke timing are left out: they don't survive the trip between formats anyway.

use crate::{catalog, util, Ctx, Outcome, Request, Result};

/// One subtitle: shown from `start` to `end` (milliseconds).
#[derive(Debug, Clone, PartialEq)]
pub struct Cue {
    pub start: i64,
    pub end: i64,
    /// lines separated by '\n', with <i> <b> <u> as the only markup
    pub text: String,
}

pub fn convert(req: &Request, to: &str, ctx: &mut Ctx) -> Result<Outcome> {
    let input = &req.inputs[0];
    let from = catalog::format_of(input).map(|f| f.id).unwrap_or("srt");
    let text = util::read_text(input)?;
    ctx.report(0.2);
    ctx.check()?;
    let mut cues = parse(&text, from);
    if cues.is_empty() {
        return Err("bad_input: no subtitles were found in this file".into());
    }
    let mut note = None;
    if let Some(s) = req.opts.shift.filter(|s| s.is_finite() && *s != 0.0) {
        let gone = shift(&mut cues, s);
        if gone == 1 {
            note = Some("1 subtitle ended before the start and was left out".to_string());
        } else if gone > 1 {
            note = Some(format!("{gone} subtitles ended before the start and were left out"));
        }
        if cues.is_empty() {
            return Err("bad_input: every subtitle would end before the start".into());
        }
    }
    ctx.report(0.6);
    ctx.check()?;
    let out = match to {
        "srt" => write_srt(&cues),
        "vtt" => write_vtt(&cues),
        "ass" | "ssa" => write_ass(&cues),
        "lrc" => write_lrc(&cues),
        "sbv" => write_sbv(&cues),
        "txt" => write_txt(&cues),
        _ => return Err("unsupported".into()),
    };
    let bytes = util::write_bytes(&req.output, &util::encode_text(&out, &req.opts))?;
    Ok(Outcome { output: req.output.clone(), bytes, note })
}

/// Every cue moved by `seconds` (negative: earlier). A time that would fall before zero becomes zero; a cue that would
/// end at or before zero goes away. Returns how many went away.
pub fn shift(cues: &mut Vec<Cue>, seconds: f64) -> usize {
    let by = (seconds * 1000.0).round() as i64;
    let before = cues.len();
    for c in cues.iter_mut() {
        c.start = (c.start.saturating_add(by)).max(0);
        c.end = (c.end.saturating_add(by)).max(0);
    }
    cues.retain(|c| c.end > 0);
    before - cues.len()
}

// ---------------------------------------------------------------------------------------------------------------
// reading

/// The cues of a subtitle file, sorted by their start. `from` is the format the file's name says; what is inside
/// wins when it is clearly another format (a .srt that is really WebVTT, or an ASS script saved as .txt).
pub fn parse(text: &str, from: &str) -> Vec<Cue> {
    let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n").replace('\r', "\n");
    let head = text.trim_start();
    let kind = if head.starts_with("WEBVTT") {
        "vtt"
    } else if head.starts_with("[Script Info]") || text.contains("\n[Events]") || head.starts_with("[Events]") {
        "ass"
    } else {
        from
    };
    let mut cues = match kind {
        "vtt" => parse_blocks(&text, srt_timing, true),
        "ass" | "ssa" => parse_ass(&text),
        "lrc" => parse_lrc(&text),
        "sbv" => parse_blocks(&text, sbv_timing, false),
        _ => parse_blocks(&text, srt_timing, false),
    };
    cues.retain(|c| !c.text.trim().is_empty() && c.end >= c.start);
    // a stable sort: cues that start together keep their order (ASS files are not always in time order)
    cues.sort_by_key(|c| c.start);
    cues
}

/// A time as people write it in subtitles: "01:02:03,456", "1:02:03.45", "02:03.456", "02:03". Fractions of any
/// length are read as fractions of a second. None when it isn't one.
pub fn parse_time(s: &str) -> Option<i64> {
    let s = s.trim();
    let (whole, frac) = match s.rfind(['.', ',']) {
        Some(i) => (&s[..i], &s[i + 1..]),
        None => (s, ""),
    };
    if !frac.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let parts: Vec<&str> = whole.split(':').collect();
    if parts.len() < 2 || parts.len() > 3 {
        return None;
    }
    let mut secs: i64 = 0;
    for p in &parts {
        if p.is_empty() || p.len() > 6 || !p.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        secs = secs * 60 + p.parse::<i64>().ok()?;
    }
    let mut ms = 0;
    for (i, d) in frac.chars().take(3).enumerate() {
        ms += (d as i64 - '0' as i64) * [100, 10, 1][i];
    }
    Some(secs * 1000 + ms)
}

/// "00:00:01,000 --> 00:00:02,000" (SubRip), "00:01.000 --> 00:02.000 align:start" (WebVTT, settings ignored).
fn srt_timing(line: &str) -> Option<(i64, i64)> {
    let (a, b) = line.split_once("-->")?;
    let b = b.split_whitespace().next()?;
    Some((parse_time(a)?, parse_time(b)?))
}

/// "0:00:01.000,0:00:02.000" (SBV).
fn sbv_timing(line: &str) -> Option<(i64, i64)> {
    let (a, b) = line.trim().split_once(',')?;
    Some((parse_time(a)?, parse_time(b)?))
}

/// SubRip, WebVTT and SBV: a timing line, then text lines until a blank line. Read line by line rather than block by
/// block, so a file with a missing blank line, or with a blank line inside a cue, still reads: a cue's text runs to
/// the next timing line, and the number (or WebVTT identifier) just before that timing line isn't text.
fn parse_blocks(text: &str, timing: fn(&str) -> Option<(i64, i64)>, vtt: bool) -> Vec<Cue> {
    let lines: Vec<&str> = text.lines().collect();
    let mut cues = Vec::new();
    let mut cur: Option<(i64, i64, Vec<&str>)> = None;
    let mut i = 0;
    // WebVTT: the header runs to the first blank line
    if vtt && lines.first().is_some_and(|l| l.trim_start().starts_with("WEBVTT")) {
        while i < lines.len() && !lines[i].trim().is_empty() {
            i += 1;
        }
    }
    let mut prev_blank = true;
    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();
        // WebVTT comments, styles and regions are blocks of their own, after a blank line
        if vtt && prev_blank {
            let word = trimmed.split_whitespace().next().unwrap_or("");
            if matches!(word, "NOTE" | "STYLE" | "REGION") && timing(trimmed).is_none() {
                while i < lines.len() && !lines[i].trim().is_empty() {
                    i += 1;
                }
                continue;
            }
        }
        if let Some((s, e)) = timing(trimmed) {
            if let Some((ps, pe, mut body)) = cur.take() {
                // the line just before a timing line is the next cue's number or identifier, not text
                if let Some(last) = body.iter().rposition(|l| !l.trim().is_empty()) {
                    let l = body[last].trim();
                    let before_blank = last == 0 || body[last - 1].trim().is_empty();
                    if l.chars().all(|c| c.is_ascii_digit()) || (vtt && before_blank && last + 1 == body.len()) {
                        body.truncate(last);
                    }
                }
                cues.push(make_cue(ps, pe, &body, vtt));
            }
            cur = Some((s, e, Vec::new()));
        } else if let Some(c) = cur.as_mut() {
            c.2.push(line);
        }
        prev_blank = trimmed.is_empty();
        i += 1;
    }
    if let Some((s, e, body)) = cur {
        cues.push(make_cue(s, e, &body, vtt));
    }
    cues
}

fn make_cue(start: i64, end: i64, body: &[&str], vtt: bool) -> Cue {
    let raw = body.iter().map(|l| l.trim()).collect::<Vec<_>>().join("\n");
    // SubRip files sometimes carry ASS tags ({\i1}); WebVTT escapes < and & as entities
    let mut text = keep_basic_tags(&ass_overrides(&raw, false).unwrap_or_default());
    if vtt {
        text = decode_entities(&text);
    }
    Cue { start, end, text: tidy(&text) }
}

/// Advanced SubStation: the [Events] section's "Format:" line says where the start, end and text are in each
/// "Dialogue:" line (the text is last and may hold commas).
fn parse_ass(text: &str) -> Vec<Cue> {
    let mut in_events = false;
    let mut fields: Vec<String> = ["layer", "start", "end", "style", "name", "marginl", "marginr", "marginv", "effect", "text"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let mut cues = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') && line.ends_with(']') {
            in_events = line.eq_ignore_ascii_case("[events]");
            continue;
        }
        if !in_events {
            continue;
        }
        let Some((key, rest)) = line.split_once(':') else { continue };
        match key.trim().to_ascii_lowercase().as_str() {
            "format" => fields = rest.split(',').map(|f| f.trim().to_ascii_lowercase()).collect(),
            "dialogue" => {
                let parts: Vec<&str> = rest.splitn(fields.len().max(1), ',').collect();
                let get = |name: &str| fields.iter().position(|f| f == name).and_then(|i| parts.get(i)).map(|s| s.trim());
                let (Some(s), Some(e)) = (get("start").and_then(parse_time), get("end").and_then(parse_time)) else {
                    continue;
                };
                // the text is the last field, whatever its place in the Format line says
                let raw = if fields.last().map(String::as_str) == Some("text") {
                    parts.get(fields.len() - 1).copied().unwrap_or("")
                } else {
                    get("text").unwrap_or("")
                };
                // a drawing (\p1) is shapes, not words
                let Some(t) = ass_overrides(raw, true) else { continue };
                cues.push(Cue { start: s, end: e, text: tidy(&keep_basic_tags(&t)) });
            }
            _ => {}
        }
    }
    cues
}

/// ASS override blocks ({\i1\b1...}) become <i> <b> <u>, everything else in them goes; \N and \n are new lines, \h a
/// space. None when the line is a drawing. Outside ASS (`ass` false), braces that don't start with a backslash are
/// words ("{laughs}"); in ASS they are comments.
fn ass_overrides(s: &str, ass: bool) -> Option<String> {
    let mut out = String::with_capacity(s.len());
    let mut open: Vec<char> = Vec::new();
    let mut rest = s;
    while let Some(i) = rest.find(['{', '\\']) {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        if rest.starts_with('{') {
            let Some(close) = rest.find('}') else {
                out.push_str(rest);
                rest = "";
                break;
            };
            let block = &rest[1..close];
            if !block.starts_with('\\') {
                if ass {
                    // a comment in braces
                    rest = &rest[close + 1..];
                } else {
                    out.push('{');
                    rest = &rest[1..];
                }
                continue;
            }
            rest = &rest[close + 1..];
            for tag in block.split('\\').skip(1) {
                let tag = tag.trim();
                let (name, val) = tag.split_at(tag.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(tag.len()));
                match name {
                    "i" | "b" | "u" => {
                        let c = name.chars().next().unwrap_or('i');
                        let on = matches!(val, "1") || (name == "b" && val.parse::<u32>().is_ok_and(|w| w >= 600));
                        let off = val == "0" || val.is_empty() || (name == "b" && val.parse::<u32>().is_ok_and(|w| w > 1 && w < 600));
                        if on && !open.contains(&c) {
                            open.push(c);
                            out.push_str(&format!("<{c}>"));
                        } else if off && open.contains(&c) {
                            close_tag(&mut out, &mut open, c);
                        }
                    }
                    "r" => {
                        while let Some(c) = open.pop() {
                            out.push_str(&format!("</{c}>"));
                        }
                    }
                    "p" if val.parse::<u32>().is_ok_and(|n| n > 0) => return None,
                    _ => {}
                }
            }
        } else {
            // a backslash escape: \N, \n, \h
            match rest.as_bytes().get(1) {
                Some(b'N') | Some(b'n') => {
                    out.push('\n');
                    rest = &rest[2..];
                }
                Some(b'h') => {
                    out.push(' ');
                    rest = &rest[2..];
                }
                _ => {
                    out.push('\\');
                    rest = &rest[1..];
                }
            }
        }
    }
    out.push_str(rest);
    while let Some(c) = open.pop() {
        out.push_str(&format!("</{c}>"));
    }
    Some(out)
}

/// Closes `c` and whatever opened after it, then opens those again (tags in subtitles must nest).
fn close_tag(out: &mut String, open: &mut Vec<char>, c: char) {
    let Some(pos) = open.iter().rposition(|&o| o == c) else { return };
    let after: Vec<char> = open.drain(pos..).collect();
    for o in after.iter().rev() {
        out.push_str(&format!("</{o}>"));
    }
    for o in after.iter().skip(1) {
        out.push_str(&format!("<{o}>"));
        open.push(*o);
    }
}

/// LRC lyrics: one or more [mm:ss.xx] tags before each line (the line is sung at each of those times), metadata tags
/// like [ar:...], and [offset:+/-ms] (positive: the lyrics come sooner). A line lasts until the next one; an empty
/// timed line ends the one before it.
fn parse_lrc(text: &str) -> Vec<Cue> {
    let mut offset: i64 = 0;
    let mut timed: Vec<(i64, String)> = Vec::new();
    for line in text.lines() {
        let mut rest = line.trim();
        let mut times = Vec::new();
        while rest.starts_with('[') {
            let Some(close) = rest.find(']') else { break };
            let tag = &rest[1..close];
            if let Some(t) = parse_time(tag) {
                times.push(t);
            } else if let Some((k, v)) = tag.split_once(':') {
                if k.trim().eq_ignore_ascii_case("offset") {
                    offset = v.trim().trim_start_matches('+').parse().unwrap_or(0);
                }
                break;
            } else {
                break;
            }
            rest = rest[close + 1..].trim_start();
        }
        if times.is_empty() {
            continue;
        }
        let words = strip_word_times(rest);
        for t in times {
            timed.push((t, words.clone()));
        }
    }
    for (t, _) in timed.iter_mut() {
        *t = (*t - offset).max(0);
    }
    timed.sort_by_key(|(t, _)| *t);
    let mut cues = Vec::new();
    for (i, (t, words)) in timed.iter().enumerate() {
        if words.is_empty() {
            continue;
        }
        let end = timed[i + 1..].iter().map(|(n, _)| *n).find(|n| n > t).unwrap_or(t + 4000);
        cues.push(Cue { start: *t, end, text: words.clone() });
    }
    cues
}

/// Enhanced LRC times each word (<00:12.34>); those go.
fn strip_word_times(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..i]);
        match rest[i..].find('>') {
            Some(j) if parse_time(&rest[i + 1..i + j]).is_some() => rest = &rest[i + j + 1..],
            _ => {
                out.push('<');
                rest = &rest[i + 1..];
            }
        }
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Only <i> <b> <u> (and their ends) stay; other tags (<font>, WebVTT's <c.yellow>, <v Joe>, <00:01.000>) go.
fn keep_basic_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest.find('>');
        let tag = end.map(|e| &rest[1..e]);
        match tag {
            // something that looks like a tag: a name (or a WebVTT time), no space before it, not too long
            Some(t) if looks_like_tag(t) => {
                let name = t.trim_start_matches('/').split(|c: char| !c.is_ascii_alphanumeric()).next().unwrap_or("");
                let name = name.to_ascii_lowercase();
                if matches!(name.as_str(), "i" | "b" | "u") {
                    out.push_str(&format!("<{}{name}>", if t.starts_with('/') { "/" } else { "" }));
                }
                rest = &rest[end.unwrap_or(0) + 1..];
            }
            _ => {
                out.push('<');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// A tag is a name right after the "<" (then a space, a class or the end), or a WebVTT time: "I <3 you > them" isn't.
fn looks_like_tag(t: &str) -> bool {
    if parse_time(t).is_some() {
        return true;
    }
    let t = t.strip_prefix('/').unwrap_or(t);
    let name_end = t.find(|c: char| !c.is_ascii_alphanumeric()).unwrap_or(t.len());
    t.len() < 200
        && !t.contains('<')
        && t.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        && t[name_end..].chars().next().is_none_or(|c| c == ' ' || c == '.' || c == '=')
}

fn decode_entities(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", "\u{a0}")
        .replace("&lrm;", "\u{200e}")
        .replace("&rlm;", "\u{200f}")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

/// Lines trimmed, empty lines at the ends gone, tags that open and close around nothing gone.
fn tidy(s: &str) -> String {
    let mut t = s.to_string();
    for tag in ["i", "b", "u"] {
        t = t.replace(&format!("<{tag}></{tag}>"), "");
    }
    let lines: Vec<&str> = t.lines().map(str::trim).collect();
    let first = lines.iter().position(|l| !l.is_empty()).unwrap_or(lines.len());
    let last = lines.iter().rposition(|l| !l.is_empty()).map(|i| i + 1).unwrap_or(first);
    lines[first..last.max(first)].join("\n")
}

/// The words only, without tags.
fn plain(s: &str) -> String {
    let mut out = s.to_string();
    for tag in ["<i>", "</i>", "<b>", "</b>", "<u>", "</u>"] {
        out = out.replace(tag, "");
    }
    out
}

// ---------------------------------------------------------------------------------------------------------------
// writing

fn hmsm(ms: i64) -> (i64, i64, i64, i64) {
    let ms = ms.max(0);
    (ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60, ms % 1000)
}

pub fn write_srt(cues: &[Cue]) -> String {
    let mut out = String::new();
    for (n, c) in cues.iter().enumerate() {
        let (h1, m1, s1, f1) = hmsm(c.start);
        let (h2, m2, s2, f2) = hmsm(c.end);
        out.push_str(&format!(
            "{}\n{h1:02}:{m1:02}:{s1:02},{f1:03} --> {h2:02}:{m2:02}:{s2:02},{f2:03}\n{}\n\n",
            n + 1,
            no_blank_lines(&c.text)
        ));
    }
    out
}

pub fn write_vtt(cues: &[Cue]) -> String {
    let mut out = String::from("WEBVTT\n\n");
    for c in cues {
        let (h1, m1, s1, f1) = hmsm(c.start);
        let (h2, m2, s2, f2) = hmsm(c.end);
        // & and < are entities in WebVTT, except in our own tags
        let mut text = c.text.replace('&', "&amp;").replace('<', "&lt;");
        for tag in ["i", "b", "u"] {
            text = text.replace(&format!("&lt;{tag}>"), &format!("<{tag}>")).replace(&format!("&lt;/{tag}>"), &format!("</{tag}>"));
        }
        // "-->" can't appear in a cue's text
        let text = no_blank_lines(&text).replace("-->", "->");
        out.push_str(&format!("{h1:02}:{m1:02}:{s1:02}.{f1:03} --> {h2:02}:{m2:02}:{s2:02}.{f2:03}\n{text}\n\n"));
    }
    out
}

fn ass_time(ms: i64) -> String {
    let cs = (ms.max(0) + 5) / 10;
    format!("{}:{:02}:{:02}.{:02}", cs / 360_000, cs / 6000 % 60, cs / 100 % 60, cs % 100)
}

pub fn write_ass(cues: &[Cue]) -> String {
    let mut out = String::from(
        "[Script Info]\n\
         ; Written by StellarConvert\n\
         ScriptType: v4.00+\n\
         WrapStyle: 0\n\
         ScaledBorderAndShadow: yes\n\
         PlayResX: 1920\n\
         PlayResY: 1080\n\
         \n\
         [V4+ Styles]\n\
         Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n\
         Style: Default,Arial,64,&H00FFFFFF,&H000000FF,&H00000000,&H80000000,0,0,0,0,100,100,0,0,1,3,1,2,60,60,50,1\n\
         \n\
         [Events]\n\
         Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n",
    );
    for c in cues {
        let mut text = c.text.clone();
        for (tag, on, off) in [("i", "{\\i1}", "{\\i0}"), ("b", "{\\b1}", "{\\b0}"), ("u", "{\\u1}", "{\\u0}")] {
            text = text.replace(&format!("<{tag}>"), on).replace(&format!("</{tag}>"), off);
        }
        let text = text.lines().map(str::trim).collect::<Vec<_>>().join("\\N");
        out.push_str(&format!("Dialogue: 0,{},{},Default,,0,0,0,,{text}\n", ass_time(c.start), ass_time(c.end)));
    }
    out
}

fn lrc_time(ms: i64) -> String {
    let cs = (ms.max(0) + 5) / 10;
    format!("[{:02}:{:02}.{:02}]", cs / 6000, cs / 100 % 60, cs % 100)
}

/// LRC has start times only: each line is shown until the next. When a cue ends well before the next one starts (or
/// is the last), an empty timed line clears it.
pub fn write_lrc(cues: &[Cue]) -> String {
    let mut out = String::new();
    for (i, c) in cues.iter().enumerate() {
        let words = plain(&c.text).lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" ");
        out.push_str(&format!("{}{words}\n", lrc_time(c.start)));
        let next = cues.get(i + 1).map(|n| n.start);
        if next.is_none_or(|n| n > c.end + 500) {
            out.push_str(&format!("{}\n", lrc_time(c.end)));
        }
    }
    out
}

pub fn write_sbv(cues: &[Cue]) -> String {
    let mut out = String::new();
    for c in cues {
        let (h1, m1, s1, f1) = hmsm(c.start);
        let (h2, m2, s2, f2) = hmsm(c.end);
        out.push_str(&format!("{h1}:{m1:02}:{s1:02}.{f1:03},{h2}:{m2:02}:{s2:02}.{f2:03}\n{}\n\n", no_blank_lines(&plain(&c.text))));
    }
    out
}

/// The words, one cue per line (a cue's lines joined by a space); a cue that repeats the one before is written once.
pub fn write_txt(cues: &[Cue]) -> String {
    let mut out = String::new();
    let mut last = String::new();
    for c in cues {
        let line = plain(&c.text).split_whitespace().collect::<Vec<_>>().join(" ");
        if line.is_empty() || line == last {
            continue;
        }
        out.push_str(&line);
        out.push('\n');
        last = line;
    }
    out
}

/// A blank line ends a cue in SubRip, WebVTT and SBV, so none may be inside one.
fn no_blank_lines(s: &str) -> String {
    s.lines().filter(|l| !l.trim().is_empty()).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Options;
    use std::path::Path;
    use std::sync::atomic::AtomicBool;

    fn run(input: &Path, to: &str, opts: Options) -> Result<(Outcome, String)> {
        let out = input.with_extension(format!("out.{to}"));
        let req = Request { inputs: vec![input.to_path_buf()], output: out.clone(), to: to.into(), opts };
        let cancel = AtomicBool::new(false);
        let mut prog = |_p: f32| {};
        let mut ctx = Ctx { progress: &mut prog, cancel: &cancel, ffmpeg: None };
        let o = crate::convert(&req, &mut ctx)?;
        let text = util::read_text(&out).unwrap();
        Ok((o, text))
    }

    const SRT: &str = "\u{feff}1\r\n00:00:01,000 --> 00:00:02,500\r\nHello <i>there</i>\r\nsecond line\r\n\r\n2\r\n00:00:03,000 --> 00:00:04,000\r\n<font color=\"red\">Red</font> & done\r\n3\r\n00:01:05,250 --> 00:01:06,000\r\nNo blank line before me\r\n";

    #[test]
    fn reads_messy_srt() {
        let cues = parse(SRT, "srt");
        assert_eq!(cues.len(), 3);
        assert_eq!(cues[0], Cue { start: 1000, end: 2500, text: "Hello <i>there</i>\nsecond line".into() });
        assert_eq!(cues[1].text, "Red & done");
        assert_eq!(cues[2].start, 65_250);
    }

    #[test]
    fn reads_vtt() {
        let vtt = "WEBVTT - a title\nKind: captions\n\nSTYLE\n::cue { color: yellow }\n\nNOTE this is\na comment\n\nintro\n00:01.000 --> 00:02.000 align:start position:10%\n<v Joe>Hi &amp; <c.loud>bye</c> &lt;3</v>\n\n00:00:03.000 --> 00:00:04.000\n<b>Bold</b>\n";
        let cues = parse(vtt, "vtt");
        assert_eq!(cues.len(), 2);
        assert_eq!(cues[0], Cue { start: 1000, end: 2000, text: "Hi & bye <3".into() });
        assert_eq!(cues[1].text, "<b>Bold</b>");
    }

    #[test]
    fn reads_ass_in_any_field_order() {
        let ass = "[Script Info]\nTitle: x\n\n[Events]\nFormat: Start, End, Layer, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nComment: 0:00:00.00,0:00:01.00,0,Default,,0,0,0,,hidden\nDialogue: 0:00:02.50,0:00:04.00,0,Default,,0,0,0,,{\\an8}{\\i1}Hello{\\i0}, world\\NNext line\nDialogue: 0:00:01.00,0:00:02.00,0,Default,,0,0,0,,{\\p1}m 0 0 l 100 0 100 100\nDialogue: 0:00:00.10,0:00:01.00,0,Default,,0,0,0,,{\\b1}First\n";
        let cues = parse(ass, "ass");
        assert_eq!(cues.len(), 2);
        assert_eq!(cues[0], Cue { start: 100, end: 1000, text: "<b>First</b>".into() });
        assert_eq!(cues[1], Cue { start: 2500, end: 4000, text: "<i>Hello</i>, world\nNext line".into() });
    }

    #[test]
    fn reads_lrc() {
        let lrc = "[ar:Someone]\n[ti:Song]\n[offset:+500]\n[00:10.00][00:30.00]Chorus <00:10.50>words\n[00:12.00]Verse\n[00:14.00]\n";
        let cues = parse(lrc, "lrc");
        assert_eq!(cues.len(), 3);
        assert_eq!(cues[0], Cue { start: 9500, end: 11_500, text: "Chorus words".into() });
        assert_eq!(cues[1], Cue { start: 11_500, end: 13_500, text: "Verse".into() });
        assert_eq!(cues[2].start, 29_500);
        assert_eq!(cues[2].end, 33_500);
    }

    #[test]
    fn reads_sbv() {
        let sbv = "0:00:01.000,0:00:02.000\nOne\n\n0:00:03.500,0:00:04.000\nTwo\nlines\n";
        let cues = parse(sbv, "sbv");
        assert_eq!(cues.len(), 2);
        assert_eq!(cues[1], Cue { start: 3500, end: 4000, text: "Two\nlines".into() });
    }

    #[test]
    fn times() {
        assert_eq!(parse_time("01:02:03,456"), Some(3_723_456));
        assert_eq!(parse_time("1:02:03.45"), Some(3_723_450));
        assert_eq!(parse_time("02:03"), Some(123_000));
        assert_eq!(parse_time("ab:cd"), None);
        assert_eq!(parse_time("12"), None);
        assert_eq!(ass_time(3_723_456), "1:02:03.46");
        assert_eq!(lrc_time(123_456), "[02:03.46]");
    }

    #[test]
    fn round_trips_keep_times_and_text() {
        let cues = parse(SRT, "srt");
        let via_vtt = parse(&write_vtt(&cues), "vtt");
        assert_eq!(via_vtt, cues);
        let via_srt = parse(&write_srt(&via_vtt), "srt");
        assert_eq!(via_srt, cues);
        // ASS keeps centiseconds
        let via_ass = parse(&write_ass(&cues), "ass");
        assert_eq!(via_ass.len(), 3);
        assert_eq!(via_ass[0].text, cues[0].text);
        for (a, b) in via_ass.iter().zip(&cues) {
            assert!((a.start - b.start).abs() < 10 && (a.end - b.end).abs() < 10);
        }
        // LRC keeps the starts and the words
        let via_lrc = parse(&write_lrc(&cues), "lrc");
        assert_eq!(via_lrc.len(), 3);
        assert_eq!(via_lrc[0].start, 1000);
        assert_eq!(via_lrc[0].text, "Hello there second line");
        assert_eq!(via_lrc[2].end, 66_000);
        let via_sbv = parse(&write_sbv(&cues), "sbv");
        assert_eq!(via_sbv[1].text, "Red & done");
        assert_eq!(via_sbv[2].start, 65_250);
    }

    #[test]
    fn shifting() {
        let mut cues = parse(SRT, "srt");
        assert_eq!(shift(&mut cues, -2.0), 0);
        assert_eq!((cues[0].start, cues[0].end), (0, 500));
        let mut cues = parse(SRT, "srt");
        assert_eq!(shift(&mut cues, -2.6), 1);
        assert_eq!((cues[0].start, cues[0].end), (400, 1400));
        assert_eq!(cues[1].start, 62_650);
        let mut cues = parse(SRT, "srt");
        assert_eq!(shift(&mut cues, 1.5), 0);
        assert_eq!(cues[0].start, 2500);
    }

    #[test]
    fn converts_files() {
        let d = tempfile::tempdir().unwrap();
        let input = d.path().join("movie.srt");
        std::fs::write(&input, SRT).unwrap();
        let (o, vtt) = run(&input, "vtt", Options { shift: Some(-1.5), ..Default::default() }).unwrap();
        assert!(vtt.starts_with("WEBVTT\n\n00:00:00.000 --> 00:00:01.000\nHello <i>there</i>"), "{vtt}");
        assert!(vtt.contains("Red &amp; done"));
        assert!(o.note.is_none());
        let (_, ass) = run(&input, "ass", Options::default()).unwrap();
        assert!(ass.contains("Dialogue: 0,0:00:01.00,0:00:02.50,Default,,0,0,0,,Hello {\\i1}there{\\i0}\\Nsecond line"), "{ass}");
        let (_, txt) = run(&input, "txt", Options { line_ends: Some("crlf".into()), ..Default::default() }).unwrap();
        assert_eq!(txt, "Hello there second line\r\nRed & done\r\nNo blank line before me\r\n");
        let (_, lrc) = run(&input, "lrc", Options::default()).unwrap();
        assert!(lrc.starts_with("[00:01.00]Hello there second line\n[00:03.00]Red & done\n[00:04.00]\n[01:05.25]"), "{lrc}");
        // the same format again, shifted
        let (o, srt) = run(&input, "srt", Options { shift: Some(-3.5), ..Default::default() }).unwrap();
        assert!(srt.starts_with("1\n00:00:00,000 --> 00:00:00,500\nRed & done\n\n2\n00:01:01,750"), "{srt}");
        assert_eq!(o.note.as_deref(), Some("1 subtitle ended before the start and was left out"));
        // nothing in it
        let empty = d.path().join("empty.srt");
        std::fs::write(&empty, "just some words\n").unwrap();
        assert!(run(&empty, "vtt", Options::default()).unwrap_err().starts_with("bad_input"));
    }
}

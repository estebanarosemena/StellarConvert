//! Documents: Markdown, HTML, plain text and Word (.docx). Every reader makes the same simple model (headings,
//! paragraphs of styled text, lists, tables, code, quotes, rules) and every writer writes from it, so any document
//! becomes any other with the same structure.
//!
//! Markdown is read through pulldown-cmark's HTML (tables, footnotes, strikethrough, task lists), so Markdown and HTML
//! share one reader: a small tolerant tokenizer of our own (real pages are rarely valid XML). Markdown → HTML is the
//! exception: pulldown-cmark's own HTML is kept whole, in a page with a readable style. A file converted into its own
//! format (text → text, HTML → HTML, Markdown → Markdown) only changes its encoding and line ends; a .docx into .docx
//! is rewritten with simple formatting.

use crate::{catalog, util, Ctx, Options, Outcome, Request, Result};
use std::collections::HashMap;
use std::io::{Cursor, Read, Write};

// ---------------------------------------------------------------------------------------------------------------
// the model

#[derive(Debug, Clone, PartialEq)]
pub enum Inline {
    Text(String),
    Bold(Vec<Inline>),
    Italic(Vec<Inline>),
    Strike(Vec<Inline>),
    Code(String),
    Link(String, Vec<Inline>),
    Image { alt: String, src: String },
    Break,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    Heading(u8, Vec<Inline>),
    Para(Vec<Inline>),
    /// each item is blocks of its own (a paragraph, then maybe a nested list)
    List { ordered: bool, start: u64, items: Vec<Vec<Block>> },
    /// rows of cells; the first row is the header
    Table(Vec<Vec<Vec<Inline>>>),
    /// the language (from ```rust or class="language-rust"), and the text
    Code(Option<String>, String),
    Quote(Vec<Block>),
    Rule,
}

pub fn convert(req: &Request, to: &str, ctx: &mut Ctx) -> Result<Outcome> {
    let input = &req.inputs[0];
    let from = catalog::format_of(input).map(|f| f.id).ok_or("unsupported")?;
    let stem = input.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let opts = &req.opts;
    let bytes = util::read(input)?;
    ctx.report(0.2);
    ctx.check()?;
    let mut notes: Vec<String> = Vec::new();

    let text_out = |text: &str, notes: Vec<String>| -> Result<Outcome> {
        let bytes = util::write_bytes(&req.output, &util::encode_text(text, opts))?;
        let note = if notes.is_empty() { None } else { Some(notes.join("\n")) };
        Ok(Outcome { output: req.output.clone(), bytes, note })
    };

    // the same text format: only the encoding and the line ends change (an HTML page's charset says the new one)
    if from == to && from != "docx" {
        let text = if from == "html" { set_charset(&html_text(&bytes), charset_label(opts)) } else { util::decode_text(&bytes) };
        return text_out(text.trim_start_matches('\u{feff}'), notes);
    }
    // plain text is already Markdown (nothing in it is escaped: what looks like Markdown is meant as Markdown)
    if from == "txt" && to == "md" {
        return text_out(util::decode_text(&bytes).trim_start_matches('\u{feff}'), notes);
    }
    if from == "md" && to == "html" {
        let body = md_to_html(util::decode_text(&bytes).trim_start_matches('\u{feff}'));
        let (blocks, _) = html_to_blocks(&body);
        let title = first_heading(&blocks).unwrap_or(stem);
        ctx.check()?;
        return text_out(&page(&title, &body, charset_label(opts)), notes);
    }

    let (blocks, title) = match from {
        "md" => (html_to_blocks(&md_to_html(util::decode_text(&bytes).trim_start_matches('\u{feff}'))).0, None),
        "html" => html_to_blocks(&html_text(&bytes)),
        "txt" => (txt_to_blocks(&util::decode_text(&bytes)), None),
        "docx" => {
            let (blocks, pictures) = read_docx(&bytes, ctx)?;
            if pictures {
                notes.push(PICTURES_LEFT_OUT.into());
            }
            if to == "docx" {
                notes.push("The document was rewritten with simple formatting".into());
            }
            (blocks, None)
        }
        _ => return Err("unsupported".into()),
    };
    drop(bytes);
    ctx.report(0.6);
    ctx.check()?;
    let title = title.filter(|t| !t.trim().is_empty()).or_else(|| first_heading(&blocks)).unwrap_or(stem);
    match to {
        "md" => text_out(&to_markdown(&blocks), notes),
        "html" => text_out(&page(&title, &to_html(&blocks), charset_label(opts)), notes),
        "txt" => text_out(&to_text(&blocks), notes),
        "docx" => {
            if from != "docx" && has_images(&blocks) {
                notes.push(PICTURES_LEFT_OUT.into());
            }
            let data = to_docx(&blocks, &title)?;
            ctx.check()?;
            let bytes = util::write_bytes(&req.output, &data)?;
            let note = if notes.is_empty() { None } else { Some(notes.join("\n")) };
            Ok(Outcome { output: req.output.clone(), bytes, note })
        }
        _ => Err("unsupported".into()),
    }
}

const PICTURES_LEFT_OUT: &str = "Pictures in the document were left out";

fn first_heading(blocks: &[Block]) -> Option<String> {
    blocks.iter().find_map(|b| match b {
        Block::Heading(_, inl) => Some(plain(inl, false)).filter(|t| !t.trim().is_empty()),
        _ => None,
    })
}

fn has_images(blocks: &[Block]) -> bool {
    fn inl(v: &[Inline]) -> bool {
        v.iter().any(|i| match i {
            Inline::Image { .. } => true,
            Inline::Bold(c) | Inline::Italic(c) | Inline::Strike(c) | Inline::Link(_, c) => inl(c),
            _ => false,
        })
    }
    blocks.iter().any(|b| match b {
        Block::Heading(_, v) | Block::Para(v) => inl(v),
        Block::List { items, .. } => items.iter().any(|i| has_images(i)),
        Block::Table(rows) => rows.iter().flatten().any(|c| inl(c)),
        Block::Quote(b) => has_images(b),
        _ => false,
    })
}

// ---------------------------------------------------------------------------------------------------------------
// HTML: a tolerant tokenizer, a small tree, and the tree as blocks

#[derive(Debug)]
enum Node {
    Elem(Elem),
    Text(String),
}

#[derive(Debug, Default)]
struct Elem {
    name: String,
    attrs: Vec<(String, String)>,
    children: Vec<Node>,
}

impl Elem {
    fn attr(&self, k: &str) -> Option<&str> {
        self.attrs.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str())
    }
}

const VOID: &[&str] = &["area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source", "track", "wbr"];
/// elements whose content is not markup
const RAW_TEXT: &[&str] = &["script", "style", "textarea", "title", "xmp", "noscript", "template"];
/// never shown: left out with all they hold
const HIDDEN: &[&str] = &["head", "script", "style", "template", "noscript", "svg", "math", "iframe", "object", "canvas", "select", "textarea", "button", "title", "meta", "link"];
const BLOCK: &[&str] = &[
    "address", "article", "aside", "blockquote", "body", "caption", "center", "dd", "details", "dialog", "div", "dl", "dt", "fieldset",
    "figcaption", "figure", "footer", "form", "h1", "h2", "h3", "h4", "h5", "h6", "header", "hgroup", "hr", "html", "legend", "li",
    "main", "nav", "ol", "p", "pre", "section", "summary", "table", "tbody", "td", "tfoot", "th", "thead", "tr", "ul",
];
/// starting one of these ends an open paragraph
const CLOSES_P: &[&str] = &[
    "address", "article", "aside", "blockquote", "center", "details", "dialog", "div", "dl", "fieldset", "figcaption", "figure", "footer",
    "form", "h1", "h2", "h3", "h4", "h5", "h6", "header", "hgroup", "hr", "main", "nav", "ol", "p", "pre", "section", "table", "ul",
];
const MAX_DEPTH: usize = 256;

/// An HTML page as a tree, and its <title>. Never fails: anything that isn't a tag is text, unclosed elements close
/// at the end, stray end tags are ignored, and paragraphs, list items and table cells close themselves as browsers do.
fn parse_html(src: &str) -> (Elem, Option<String>) {
    let mut stack: Vec<Elem> = vec![Elem { name: "#root".into(), ..Default::default() }];
    let mut title = None;
    let b = src.as_bytes();
    let mut i = 0;
    let mut text_start = 0;
    fn flush_text(stack: &mut [Elem], src: &str, from: usize, to: usize) {
        if to > from {
            if let Some(top) = stack.last_mut() {
                top.children.push(Node::Text(decode_entities(&src[from..to])));
            }
        }
    }
    fn pop(stack: &mut Vec<Elem>) {
        if stack.len() > 1 {
            if let Some(e) = stack.pop() {
                if let Some(parent) = stack.last_mut() {
                    parent.children.push(Node::Elem(e));
                }
            }
        }
    }
    /// Closes the nearest open `names` unless one of `stop` is open nearer.
    fn close_nearest(stack: &mut Vec<Elem>, names: &[&str], stop: &[&str]) {
        for j in (1..stack.len()).rev() {
            let n = stack[j].name.as_str();
            if names.contains(&n) {
                while stack.len() > j {
                    pop(stack);
                }
                return;
            }
            if stop.contains(&n) {
                return;
            }
        }
    }
    while i < b.len() {
        if b[i] != b'<' {
            i += 1;
            continue;
        }
        let rest = &src[i..];
        if rest.starts_with("<!--") {
            flush_text(&mut stack, src, text_start, i);
            i = rest.find("-->").map(|e| i + e + 3).unwrap_or(b.len());
            text_start = i;
        } else if rest.starts_with("<!") || rest.starts_with("<?") {
            flush_text(&mut stack, src, text_start, i);
            i = rest.find('>').map(|e| i + e + 1).unwrap_or(b.len());
            text_start = i;
        } else if rest.starts_with("</") && b.get(i + 2).is_some_and(u8::is_ascii_alphabetic) {
            flush_text(&mut stack, src, text_start, i);
            let end = rest.find('>').map(|e| i + e + 1).unwrap_or(b.len());
            let name = tag_name(&src[i + 2..end]);
            let stop: &[&str] = match name.as_str() {
                "td" | "th" | "tr" | "tbody" | "thead" | "tfoot" => &["table"],
                "li" => &["ul", "ol"],
                _ => &[],
            };
            close_nearest(&mut stack, &[name.as_str()], stop);
            i = end;
            text_start = i;
        } else if b.get(i + 1).is_some_and(u8::is_ascii_alphabetic) {
            let Some((name, attrs, self_closing, end)) = start_tag(src, i) else {
                i += 1;
                continue;
            };
            flush_text(&mut stack, src, text_start, i);
            i = end;
            text_start = i;
            // what opening this element closes
            match name.as_str() {
                "li" => close_nearest(&mut stack, &["li"], &["ul", "ol"]),
                "dt" | "dd" => close_nearest(&mut stack, &["dt", "dd"], &["dl"]),
                "tr" => close_nearest(&mut stack, &["tr", "td", "th"], &["table"]),
                "td" | "th" => close_nearest(&mut stack, &["td", "th"], &["tr", "table"]),
                "thead" | "tbody" | "tfoot" => close_nearest(&mut stack, &["thead", "tbody", "tfoot"], &["table"]),
                "option" => close_nearest(&mut stack, &["option"], &["select"]),
                _ => {}
            }
            if CLOSES_P.contains(&name.as_str()) {
                close_nearest(&mut stack, &["p"], &["table", "td", "th", "caption", "button", "li", "blockquote", "div"]);
            }
            if RAW_TEXT.contains(&name.as_str()) && !self_closing {
                // everything up to its end tag is text
                let close = format!("</{name}");
                let (content_end, after) = match find_ascii_ci(&src[i..], &close) {
                    Some(e) => (i + e, src[i + e..].find('>').map(|g| i + e + g + 1).unwrap_or(b.len())),
                    None => (b.len(), b.len()),
                };
                let content = decode_entities(&src[i..content_end]);
                if name == "title" && title.is_none() {
                    title = Some(content.split_whitespace().collect::<Vec<_>>().join(" "));
                }
                if let Some(top) = stack.last_mut() {
                    top.children.push(Node::Elem(Elem { name, attrs, children: vec![Node::Text(content)] }));
                }
                i = after;
                text_start = i;
                continue;
            }
            let elem = Elem { name, attrs, children: Vec::new() };
            if self_closing || VOID.contains(&elem.name.as_str()) || stack.len() > MAX_DEPTH {
                if let Some(top) = stack.last_mut() {
                    top.children.push(Node::Elem(elem));
                }
            } else {
                stack.push(elem);
            }
        } else {
            i += 1;
        }
    }
    flush_text(&mut stack, src, text_start, b.len());
    while stack.len() > 1 {
        pop(&mut stack);
    }
    (stack.pop().unwrap_or_default(), title)
}

/// Where `needle` (ASCII) first is in `hay`, in any letter case.
fn find_ascii_ci(hay: &str, needle: &str) -> Option<usize> {
    let (h, n) = (hay.as_bytes(), needle.as_bytes());
    if n.is_empty() || h.len() < n.len() {
        return None;
    }
    (0..=h.len() - n.len()).find(|&k| h[k..k + n.len()].eq_ignore_ascii_case(n))
}

fn tag_name(s: &str) -> String {
    s.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == ':').collect::<String>().to_ascii_lowercase()
}

/// A start tag: its name, attributes, whether it closes itself, and where it ends.
type StartTag = (String, Vec<(String, String)>, bool, usize);

/// The start tag at `i` ("<name attr=value ...>"), or None when it never ends.
fn start_tag(src: &str, i: usize) -> Option<StartTag> {
    let b = src.as_bytes();
    let name = tag_name(&src[i + 1..]);
    let mut j = i + 1 + name.len();
    let mut attrs = Vec::new();
    loop {
        while j < b.len() && b[j].is_ascii_whitespace() {
            j += 1;
        }
        match b.get(j) {
            None => return None,
            Some(b'>') => return Some((name, attrs, false, j + 1)),
            Some(b'/') if b.get(j + 1) == Some(&b'>') => return Some((name, attrs, true, j + 2)),
            Some(b'/') => {
                j += 1;
                continue;
            }
            _ => {}
        }
        let k = j;
        while j < b.len() && !b[j].is_ascii_whitespace() && !matches!(b[j], b'=' | b'>' | b'/') {
            j += 1;
        }
        let key = src[k..j].to_ascii_lowercase();
        while j < b.len() && b[j].is_ascii_whitespace() {
            j += 1;
        }
        let mut value = String::new();
        if b.get(j) == Some(&b'=') {
            j += 1;
            while j < b.len() && b[j].is_ascii_whitespace() {
                j += 1;
            }
            match b.get(j) {
                Some(&q @ (b'"' | b'\'')) => {
                    let end = src[j + 1..].find(q as char).map(|e| j + 1 + e)?;
                    value = decode_entities(&src[j + 1..end]);
                    j = end + 1;
                }
                _ => {
                    let v = j;
                    while j < b.len() && !b[j].is_ascii_whitespace() && b[j] != b'>' {
                        j += 1;
                    }
                    value = decode_entities(&src[v..j]);
                }
            }
        }
        if !key.is_empty() {
            attrs.push((key, value));
        } else if j == k {
            j += 1;
        }
    }
}

/// &amp; &lt; &#233; &#xE9; and the named entities people actually use. Unknown ones stay as written.
pub fn decode_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let semi = rest[1..].char_indices().take(32).find(|(_, c)| *c == ';').map(|(k, _)| k + 1);
        let decoded = semi.and_then(|e| {
            let name = &rest[1..e];
            if let Some(num) = name.strip_prefix('#') {
                let n = match num.strip_prefix(['x', 'X']) {
                    Some(h) => u32::from_str_radix(h, 16).ok(),
                    None => num.parse::<u32>().ok(),
                }?;
                Some((char::from_u32(n).filter(|c| *c != '\0').unwrap_or('\u{fffd}').to_string(), e))
            } else {
                named_entity(name).map(|c| (c.to_string(), e))
            }
        });
        match decoded {
            Some((t, e)) => {
                out.push_str(&t);
                rest = &rest[e + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn named_entity(name: &str) -> Option<&'static str> {
    Some(match name {
        "amp" => "&",
        "lt" => "<",
        "gt" => ">",
        "quot" => "\"",
        "apos" => "'",
        "nbsp" => "\u{a0}",
        "copy" => "©",
        "reg" => "®",
        "trade" => "™",
        "hellip" => "…",
        "mdash" => "—",
        "ndash" => "–",
        "lsquo" => "‘",
        "rsquo" => "’",
        "ldquo" => "“",
        "rdquo" => "”",
        "sbquo" => "‚",
        "bdquo" => "„",
        "laquo" => "«",
        "raquo" => "»",
        "bull" => "•",
        "middot" => "·",
        "euro" => "€",
        "pound" => "£",
        "yen" => "¥",
        "cent" => "¢",
        "deg" => "°",
        "times" => "×",
        "divide" => "÷",
        "plusmn" => "±",
        "para" => "¶",
        "sect" => "§",
        "shy" => "\u{ad}",
        "iexcl" => "¡",
        "iquest" => "¿",
        "ordf" => "ª",
        "ordm" => "º",
        "frac12" => "½",
        "frac14" => "¼",
        "frac34" => "¾",
        "sup2" => "²",
        "sup3" => "³",
        "micro" => "µ",
        "larr" => "←",
        "rarr" => "→",
        "uarr" => "↑",
        "darr" => "↓",
        "check" => "✓",
        "zwj" => "\u{200d}",
        "zwnj" => "\u{200c}",
        "ensp" => "\u{2002}",
        "emsp" => "\u{2003}",
        "thinsp" => "\u{2009}",
        "aacute" => "á",
        "eacute" => "é",
        "iacute" => "í",
        "oacute" => "ó",
        "uacute" => "ú",
        "Aacute" => "Á",
        "Eacute" => "É",
        "Iacute" => "Í",
        "Oacute" => "Ó",
        "Uacute" => "Ú",
        "agrave" => "à",
        "egrave" => "è",
        "igrave" => "ì",
        "ograve" => "ò",
        "ugrave" => "ù",
        "Agrave" => "À",
        "Egrave" => "È",
        "acirc" => "â",
        "ecirc" => "ê",
        "icirc" => "î",
        "ocirc" => "ô",
        "ucirc" => "û",
        "auml" => "ä",
        "euml" => "ë",
        "iuml" => "ï",
        "ouml" => "ö",
        "uuml" => "ü",
        "yuml" => "ÿ",
        "Auml" => "Ä",
        "Ouml" => "Ö",
        "Uuml" => "Ü",
        "ntilde" => "ñ",
        "Ntilde" => "Ñ",
        "ccedil" => "ç",
        "Ccedil" => "Ç",
        "atilde" => "ã",
        "otilde" => "õ",
        "aring" => "å",
        "Aring" => "Å",
        "aelig" => "æ",
        "oslash" => "ø",
        "szlig" => "ß",
        _ => return None,
    })
}

/// An HTML file's text: UTF-8 when it is, otherwise the charset its <meta> names, otherwise Windows-1252.
fn html_text(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) || bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]) || std::str::from_utf8(bytes).is_ok() {
        return util::decode_text(bytes);
    }
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(4096)]).to_ascii_lowercase();
    if let Some(i) = head.find("charset=") {
        let label: String = head[i + 8..]
            .trim_start_matches(['"', '\''])
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_' || *c == ':')
            .collect();
        if let Some(enc) = encoding_rs::Encoding::for_label(label.as_bytes()) {
            return enc.decode_without_bom_handling(bytes).0.into_owned();
        }
    }
    util::decode_text(bytes)
}

/// The charset an HTML page says it is in, for the encoding the person chose.
fn charset_label(opts: &Options) -> &str {
    match opts.encoding.as_deref().map(str::trim) {
        None | Some("") => "utf-8",
        Some(e) => match e.to_ascii_lowercase().as_str() {
            "utf-8" | "utf8" | "utf-8-bom" | "utf8-bom" => "utf-8",
            "utf-16" | "utf-16le" | "utf-16be" => "utf-16",
            _ => e,
        },
    }
}

/// The page's <meta charset> (or http-equiv content="...; charset=") made to say `label`.
fn set_charset(html: &str, label: &str) -> String {
    // the first 4 KB, cut where a character ends (a page is any text)
    let mut n = html.len().min(4096);
    while !html.is_char_boundary(n) {
        n -= 1;
    }
    let lower = html[..n].to_ascii_lowercase();
    let Some(i) = lower.find("charset=") else { return html.to_string() };
    let mut start = i + 8;
    let bytes = html.as_bytes();
    while start < bytes.len() && matches!(bytes[start], b'"' | b'\'') {
        start += 1;
    }
    let mut end = start;
    while end < bytes.len() && (bytes[end].is_ascii_alphanumeric() || matches!(bytes[end], b'-' | b'_' | b':')) {
        end += 1;
    }
    format!("{}{label}{}", &html[..start], &html[end..])
}

/// The page as blocks, and its title.
fn html_to_blocks(html: &str) -> (Vec<Block>, Option<String>) {
    let (root, title) = parse_html(html);
    let mut out = Vec::new();
    blocks_of(&root.children, &mut out);
    (out, title)
}

fn is_block(name: &str) -> bool {
    BLOCK.contains(&name)
}

/// Block content: block elements become blocks, and the inline content between them becomes paragraphs.
fn blocks_of(nodes: &[Node], out: &mut Vec<Block>) {
    let mut pending: Vec<Inline> = Vec::new();
    for n in nodes {
        match n {
            Node::Text(t) => pending.push(Inline::Text(collapse(t))),
            Node::Elem(e) if HIDDEN.contains(&e.name.as_str()) => {}
            Node::Elem(e) if is_block(&e.name) => {
                flush_para(&mut pending, out);
                block_elem(e, out);
            }
            Node::Elem(e) => inline_elem(e, &mut pending),
        }
    }
    flush_para(&mut pending, out);
}

fn flush_para(pending: &mut Vec<Inline>, out: &mut Vec<Block>) {
    let mut v = std::mem::take(pending);
    tidy(&mut v);
    if !v.is_empty() {
        out.push(Block::Para(v));
    }
}

fn block_elem(e: &Elem, out: &mut Vec<Block>) {
    let name = e.name.as_str();
    match name {
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
            let level = name.as_bytes()[1] - b'0';
            let v = inlines_of(&e.children);
            if !v.is_empty() {
                out.push(Block::Heading(level, v));
            }
        }
        "p" | "dd" | "summary" | "legend" => {
            let v = inlines_of(&e.children);
            if !v.is_empty() {
                out.push(Block::Para(v));
            }
        }
        "dt" => {
            let v = inlines_of(&e.children);
            if !v.is_empty() {
                out.push(Block::Para(vec![Inline::Bold(v)]));
            }
        }
        "figcaption" | "caption" => {
            let v = inlines_of(&e.children);
            if !v.is_empty() {
                out.push(Block::Para(vec![Inline::Italic(v)]));
            }
        }
        "ul" | "ol" => {
            let start = e.attr("start").and_then(|s| s.trim().parse::<u64>().ok()).unwrap_or(1);
            let mut items: Vec<Vec<Block>> = Vec::new();
            let mut loose: Vec<Inline> = Vec::new();
            for c in &e.children {
                match c {
                    Node::Elem(li) if li.name == "li" => {
                        let mut b = Vec::new();
                        blocks_of(&li.children, &mut b);
                        items.push(b);
                    }
                    // a list right inside a list (invalid, common): it belongs to the item before
                    Node::Elem(sub) if sub.name == "ul" || sub.name == "ol" => {
                        let mut b = Vec::new();
                        block_elem(sub, &mut b);
                        match items.last_mut() {
                            Some(last) => last.extend(b),
                            None => items.push(b),
                        }
                    }
                    Node::Elem(x) if HIDDEN.contains(&x.name.as_str()) => {}
                    Node::Elem(x) => inline_elem(x, &mut loose),
                    Node::Text(t) => loose.push(Inline::Text(collapse(t))),
                }
            }
            tidy(&mut loose);
            if !loose.is_empty() {
                items.push(vec![Block::Para(loose)]);
            }
            if !items.is_empty() {
                out.push(Block::List { ordered: name == "ol", start, items });
            }
        }
        "li" => {
            let mut b = Vec::new();
            blocks_of(&e.children, &mut b);
            out.push(Block::List { ordered: false, start: 1, items: vec![b] });
        }
        "pre" => {
            let lang = e.children.iter().find_map(|c| match c {
                Node::Elem(code) if code.name == "code" => code
                    .attr("class")
                    .and_then(|cl| cl.split_whitespace().find_map(|w| w.strip_prefix("language-").or_else(|| w.strip_prefix("lang-"))))
                    .map(str::to_string),
                _ => None,
            });
            let mut text = String::new();
            text_content(&e.children, &mut text);
            let text = text.strip_prefix('\n').unwrap_or(&text).trim_end_matches(['\n', ' ']).to_string();
            out.push(Block::Code(lang, text));
        }
        "blockquote" => {
            let mut b = Vec::new();
            blocks_of(&e.children, &mut b);
            if !b.is_empty() {
                out.push(Block::Quote(b));
            }
        }
        "hr" => out.push(Block::Rule),
        "table" => {
            let mut rows = Vec::new();
            let mut caption = None;
            table_rows(e, &mut rows, &mut caption);
            if let Some(c) = caption {
                out.push(Block::Para(vec![Inline::Italic(c)]));
            }
            if !rows.is_empty() {
                out.push(Block::Table(rows));
            }
        }
        // stray table parts: their text
        "tr" | "td" | "th" | "tbody" | "thead" | "tfoot" => {
            let mut b = Vec::new();
            blocks_of(&e.children, &mut b);
            out.extend(b);
        }
        // containers (div, section, body...)
        _ => blocks_of(&e.children, out),
    }
}

/// The rows of a table (the header's first), each cell's content as one line of inlines.
fn table_rows(e: &Elem, rows: &mut Vec<Vec<Vec<Inline>>>, caption: &mut Option<Vec<Inline>>) {
    let mut head = Vec::new();
    let mut body = Vec::new();
    fn row_cells(tr: &Elem) -> Vec<Vec<Inline>> {
        tr.children
            .iter()
            .filter_map(|c| match c {
                Node::Elem(td) if td.name == "td" || td.name == "th" => Some(inlines_of(&td.children)),
                _ => None,
            })
            .collect()
    }
    for c in &e.children {
        let Node::Elem(x) = c else { continue };
        match x.name.as_str() {
            "tr" => body.push(row_cells(x)),
            "thead" | "tbody" | "tfoot" => {
                for r in &x.children {
                    if let Node::Elem(tr) = r {
                        if tr.name == "tr" {
                            if x.name == "thead" {
                                head.push(row_cells(tr))
                            } else {
                                body.push(row_cells(tr))
                            }
                        }
                    }
                }
            }
            "caption" => *caption = Some(inlines_of(&x.children)).filter(|v| !v.is_empty()),
            _ => {}
        }
    }
    rows.extend(head);
    rows.extend(body.into_iter().filter(|r| !r.is_empty()));
}

/// Inline content of these nodes; block elements inside (a <p> in a table cell) become line breaks.
fn inlines_of(nodes: &[Node]) -> Vec<Inline> {
    let mut v = Vec::new();
    for n in nodes {
        match n {
            Node::Text(t) => v.push(Inline::Text(collapse(t))),
            Node::Elem(e) => inline_elem(e, &mut v),
        }
    }
    tidy(&mut v);
    v
}

fn inline_elem(e: &Elem, v: &mut Vec<Inline>) {
    let name = e.name.as_str();
    if HIDDEN.contains(&name) {
        return;
    }
    let kids = || {
        let mut k = Vec::new();
        for n in &e.children {
            match n {
                Node::Text(t) => k.push(Inline::Text(collapse(t))),
                Node::Elem(c) => inline_elem(c, &mut k),
            }
        }
        k
    };
    match name {
        "strong" | "b" => v.push(Inline::Bold(kids())),
        "em" | "i" | "cite" | "var" | "dfn" => v.push(Inline::Italic(kids())),
        "s" | "del" | "strike" => v.push(Inline::Strike(kids())),
        "code" | "kbd" | "samp" | "tt" => {
            let mut t = String::new();
            text_content(&e.children, &mut t);
            v.push(Inline::Code(t.replace(['\n', '\r'], " ")));
        }
        "a" => match e.attr("href").map(str::trim).filter(|h| !h.is_empty()) {
            Some(href) => v.push(Inline::Link(href.to_string(), kids())),
            None => v.extend(kids()),
        },
        "img" => v.push(Inline::Image { alt: e.attr("alt").unwrap_or("").trim().to_string(), src: e.attr("src").unwrap_or("").trim().to_string() }),
        "br" => v.push(Inline::Break),
        "input" if e.attr("type").is_some_and(|t| t.eq_ignore_ascii_case("checkbox")) => {
            v.push(Inline::Text(if e.attr("checked").is_some() { "[x] " } else { "[ ] " }.into()))
        }
        "q" => {
            v.push(Inline::Text("“".into()));
            v.extend(kids());
            v.push(Inline::Text("”".into()));
        }
        "wbr" | "input" => {}
        _ if is_block(name) => {
            if !v.is_empty() && !matches!(v.last(), Some(Inline::Break)) {
                v.push(Inline::Break);
            }
            let mut k = kids();
            tidy(&mut k);
            v.extend(k);
        }
        _ => v.extend(kids()),
    }
}

fn text_content(nodes: &[Node], out: &mut String) {
    for n in nodes {
        match n {
            Node::Text(t) => out.push_str(t),
            Node::Elem(e) if e.name == "br" => out.push('\n'),
            Node::Elem(e) if HIDDEN.contains(&e.name.as_str()) => {}
            Node::Elem(e) => text_content(&e.children, out),
        }
    }
}

/// Runs of spaces, tabs and new lines are one space in HTML (a no-break space is kept).
fn collapse(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut space = false;
    for c in s.chars() {
        if matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0c') {
            if !space {
                out.push(' ');
            }
            space = true;
        } else {
            out.push(c);
            space = false;
        }
    }
    out
}

/// Inline content made neat: no space at the start or end, none doubled across styles, none around a line break, no
/// empty styles, neighbouring texts joined.
fn tidy(v: &mut Vec<Inline>) {
    fn squeeze(v: &mut [Inline], space: &mut bool) {
        for item in v.iter_mut() {
            match item {
                Inline::Text(s) => {
                    let mut out = String::with_capacity(s.len());
                    for c in s.chars() {
                        if c == ' ' {
                            if !*space {
                                out.push(' ');
                            }
                            *space = true;
                        } else {
                            out.push(c);
                            *space = false;
                        }
                    }
                    *s = out;
                }
                Inline::Bold(c) | Inline::Italic(c) | Inline::Strike(c) | Inline::Link(_, c) => squeeze(c, space),
                Inline::Break => *space = true,
                _ => *space = false,
            }
        }
    }
    /// Removes spaces (and breaks) at the end; true when something that isn't space is left.
    fn trim_end(v: &mut Vec<Inline>) -> bool {
        while let Some(last) = v.last_mut() {
            match last {
                Inline::Text(s) => {
                    let t = s.trim_end_matches(' ').len();
                    s.truncate(t);
                    if s.is_empty() {
                        v.pop();
                    } else {
                        return true;
                    }
                }
                Inline::Break => {
                    v.pop();
                }
                Inline::Bold(c) | Inline::Italic(c) | Inline::Strike(c) => {
                    if trim_end(c) {
                        return true;
                    }
                    v.pop();
                }
                Inline::Link(_, c) => {
                    trim_end(c);
                    return true;
                }
                _ => return true,
            }
        }
        false
    }
    fn clean(v: &mut Vec<Inline>) {
        let old = std::mem::take(v);
        for mut item in old {
            match &mut item {
                Inline::Bold(c) | Inline::Italic(c) | Inline::Strike(c) => {
                    clean(c);
                    if c.is_empty() {
                        continue;
                    }
                }
                Inline::Link(_, c) => clean(c),
                Inline::Text(s) if s.is_empty() => continue,
                _ => {}
            }
            // spaces before a line break go
            if matches!(item, Inline::Break) {
                if let Some(Inline::Text(prev)) = v.last_mut() {
                    let t = prev.trim_end_matches(' ').len();
                    prev.truncate(t);
                    if prev.is_empty() {
                        v.pop();
                    }
                }
            }
            match (v.last_mut(), item) {
                (Some(Inline::Text(a)), Inline::Text(b)) => a.push_str(&b),
                (Some(Inline::Bold(a)), Inline::Bold(b)) => a.extend(b),
                (Some(Inline::Italic(a)), Inline::Italic(b)) => a.extend(b),
                (Some(Inline::Strike(a)), Inline::Strike(b)) => a.extend(b),
                (_, item) => v.push(item),
            }
        }
    }
    let mut space = true;
    squeeze(v, &mut space);
    trim_end(v);
    clean(v);
    // a break at the very start says nothing
    while matches!(v.first(), Some(Inline::Break)) {
        v.remove(0);
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Markdown and plain text in

fn md_to_html(md: &str) -> String {
    use pulldown_cmark::{html, Options as O, Parser};
    let opts = O::ENABLE_TABLES | O::ENABLE_FOOTNOTES | O::ENABLE_STRIKETHROUGH | O::ENABLE_TASKLISTS;
    let mut out = String::with_capacity(md.len() * 3 / 2);
    html::push_html(&mut out, Parser::new_ext(md, opts));
    out
}

/// Plain text: paragraphs are separated by blank lines; the lines of a paragraph stay lines.
fn txt_to_blocks(text: &str) -> Vec<Block> {
    let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n").replace('\r', "\n");
    let mut out = Vec::new();
    for para in text.split("\n\n") {
        let lines: Vec<&str> = para.lines().map(|l| l.trim_end()).filter(|l| !l.trim().is_empty()).collect();
        if lines.is_empty() {
            continue;
        }
        let mut v = Vec::new();
        for (i, l) in lines.iter().enumerate() {
            if i > 0 {
                v.push(Inline::Break);
            }
            v.push(Inline::Text(l.to_string()));
        }
        out.push(Block::Para(v));
    }
    out
}

// ---------------------------------------------------------------------------------------------------------------
// Markdown out

pub fn to_markdown(blocks: &[Block]) -> String {
    let mut s = md_blocks(blocks);
    s.push('\n');
    s
}

fn md_blocks(blocks: &[Block]) -> String {
    let mut parts: Vec<String> = Vec::new();
    for (i, b) in blocks.iter().enumerate() {
        // two lists of the same kind in a row would read as one: something must come between
        if let (Block::List { ordered, .. }, Some(Block::List { ordered: before, .. })) = (b, i.checked_sub(1).map(|j| &blocks[j])) {
            if ordered == before {
                parts.push("<!-- -->".into());
            }
        }
        parts.push(md_block(b));
    }
    parts.retain(|p| !p.is_empty());
    parts.join("\n\n")
}

fn md_block(b: &Block) -> String {
    match b {
        Block::Heading(l, v) => format!("{} {}", "#".repeat((*l).clamp(1, 6) as usize), md_inlines(v, Md::Heading)),
        Block::Para(v) => md_inlines(v, Md::Para).lines().map(line_start).collect::<Vec<_>>().join("\n"),
        Block::List { ordered, start, items } => {
            // tight (one line per item) unless an item holds more than a paragraph and lists
            let tight = items.iter().all(|it| it.iter().filter(|b| !matches!(b, Block::List { .. })).count() <= 1);
            let mut out = Vec::new();
            for (n, item) in items.iter().enumerate() {
                let marker = if *ordered { format!("{}.", start + n as u64) } else { "-".into() };
                let pad = " ".repeat(marker.len() + 1);
                let body = if tight {
                    item.iter().map(md_block).filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n")
                } else {
                    md_blocks(item)
                };
                let mut lines = body.lines();
                let first = lines.next().unwrap_or("");
                let mut s = if first.is_empty() { marker.clone() } else { format!("{marker} {first}") };
                for l in lines {
                    s.push('\n');
                    if !l.is_empty() {
                        s.push_str(&pad);
                        s.push_str(l);
                    }
                }
                out.push(s);
            }
            out.join(if tight { "\n" } else { "\n\n" })
        }
        Block::Table(rows) if rows.is_empty() => String::new(),
        Block::Table(rows) => {
            let width = rows.iter().map(Vec::len).max().unwrap_or(0).max(1);
            let row = |r: &Vec<Vec<Inline>>| {
                let mut cells: Vec<String> = r.iter().map(|c| md_inlines(c, Md::Cell)).collect();
                cells.resize(width, String::new());
                format!("| {} |", cells.join(" | "))
            };
            let mut out = vec![row(&rows[0]), format!("|{}", " --- |".repeat(width))];
            out.extend(rows[1..].iter().map(row));
            out.join("\n")
        }
        Block::Code(lang, text) => {
            let fence = "`".repeat(longest_run(text, '`').max(2) + 1);
            format!("{fence}{}\n{text}\n{fence}", lang.as_deref().unwrap_or(""))
        }
        Block::Quote(b) => md_blocks(b).lines().map(|l| if l.is_empty() { ">".to_string() } else { format!("> {l}") }).collect::<Vec<_>>().join("\n"),
        Block::Rule => "---".into(),
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Md {
    Para,
    Heading,
    Cell,
}

fn md_inlines(v: &[Inline], ctx: Md) -> String {
    let mut out = String::new();
    for (i, item) in v.iter().enumerate() {
        match item {
            Inline::Text(s) => out.push_str(&md_escape(s, ctx)),
            Inline::Bold(c) => out.push_str(&wrap("**", &md_inlines(c, ctx))),
            Inline::Italic(c) => out.push_str(&wrap("*", &md_inlines(c, ctx))),
            Inline::Strike(c) => out.push_str(&wrap("~~", &md_inlines(c, ctx))),
            Inline::Code(s) => {
                let s = if ctx == Md::Cell { s.replace('|', "\\|") } else { s.clone() };
                let ticks = "`".repeat(longest_run(&s, '`') + 1);
                let pad = if s.starts_with('`') || s.ends_with('`') || (s.starts_with(' ') && s.ends_with(' ') && !s.trim().is_empty()) { " " } else { "" };
                out.push_str(&format!("{ticks}{pad}{s}{pad}{ticks}"));
            }
            Inline::Link(url, c) => {
                let text = md_inlines(c, ctx);
                if text.is_empty() || (plain(c, false) == *url && url.contains("://") && !url.contains(['<', '>', ' '])) {
                    out.push_str(&format!("<{url}>"));
                } else {
                    out.push_str(&format!("[{text}]({})", md_url(url)));
                }
            }
            Inline::Image { alt, src } => out.push_str(&format!("![{}]({})", md_escape(alt, ctx), md_url(src))),
            Inline::Break => match ctx {
                Md::Para if i + 1 < v.len() => out.push_str("\\\n"),
                Md::Cell => out.push_str("<br>"),
                _ => out.push(' '),
            },
        }
    }
    out
}

/// "**" around the text, with its spaces outside (Markdown doesn't take "** bold **").
fn wrap(d: &str, inner: &str) -> String {
    let core = inner.trim_matches(' ');
    if core.is_empty() {
        return inner.to_string();
    }
    let lead = &inner[..inner.len() - inner.trim_start_matches(' ').len()];
    let trail = &inner[inner.trim_end_matches(' ').len()..];
    format!("{lead}{d}{core}{d}{trail}")
}

fn md_url(url: &str) -> String {
    if url.contains([' ', '(', ')', '<', '>']) {
        format!("<{}>", url.replace('<', "%3C").replace('>', "%3E"))
    } else {
        url.to_string()
    }
}

fn longest_run(s: &str, c: char) -> usize {
    let (mut best, mut cur) = (0, 0);
    for ch in s.chars() {
        if ch == c {
            cur += 1;
            best = best.max(cur);
        } else {
            cur = 0;
        }
    }
    best
}

/// Text whose characters Markdown would take as formatting, escaped.
fn md_escape(s: &str, ctx: Md) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    for (i, &c) in chars.iter().enumerate() {
        let prev = if i > 0 { chars[i - 1] } else { ' ' };
        let next = chars.get(i + 1).copied().unwrap_or(' ');
        let escape = match c {
            '\\' | '*' | '`' | '[' | ']' => true,
            '_' => !(prev.is_alphanumeric() && next.is_alphanumeric()),
            '<' => next.is_ascii_alphabetic() || next == '/' || next == '!' || next == '?',
            '~' => next == '~' || prev == '~',
            '|' => ctx == Md::Cell,
            '&' => {
                // only where it would read as an entity
                let rest: String = chars[i + 1..].iter().take(10).collect();
                rest.find(';').is_some_and(|e| e > 0 && rest[..e].chars().all(|c| c.is_ascii_alphanumeric() || c == '#'))
            }
            _ => false,
        };
        if escape {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// A paragraph's line that would start a heading, a quote, a list or a rule, escaped.
fn line_start(l: &str) -> String {
    let t = l.trim_start();
    if t.starts_with('#') || t.starts_with('>') || t.starts_with("+ ") || t.starts_with("- ") || t == "-" || t == "+" {
        return format!("\\{t}");
    }
    if !t.is_empty() && t.chars().all(|c| c == '-' || c == '=' || c == ' ') {
        return format!("\\{t}");
    }
    let digits = t.chars().take_while(char::is_ascii_digit).count();
    if digits > 0 && digits < 10 {
        let after = &t[digits..];
        if (after.starts_with(". ") || after.starts_with(") ")) || after == "." || after == ")" {
            return format!("{}\\{}", &t[..digits], after);
        }
    }
    t.to_string()
}

// ---------------------------------------------------------------------------------------------------------------
// HTML out

fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c => out.push(c),
        }
    }
    out
}

pub fn to_html(blocks: &[Block]) -> String {
    let mut out = String::new();
    for b in blocks {
        html_block(b, &mut out);
    }
    out
}

fn html_block(b: &Block, out: &mut String) {
    match b {
        Block::Heading(l, v) => {
            let l = (*l).clamp(1, 6);
            out.push_str(&format!("<h{l}>{}</h{l}>\n", html_inlines(v)));
        }
        Block::Para(v) => out.push_str(&format!("<p>{}</p>\n", html_inlines(v))),
        Block::List { ordered, start, items } => {
            match (ordered, start) {
                (true, 1) => out.push_str("<ol>\n"),
                (true, s) => out.push_str(&format!("<ol start=\"{s}\">\n")),
                _ => out.push_str("<ul>\n"),
            }
            for item in items {
                out.push_str("<li>");
                // an item that is one paragraph (and maybe a list) is written without its <p>
                let simple = item.iter().filter(|b| !matches!(b, Block::List { .. })).count() <= 1;
                for b in item {
                    match b {
                        Block::Para(v) if simple => out.push_str(&html_inlines(v)),
                        other => {
                            out.push('\n');
                            html_block(other, out);
                        }
                    }
                }
                out.push_str("</li>\n");
            }
            out.push_str(if *ordered { "</ol>\n" } else { "</ul>\n" });
        }
        Block::Table(rows) if rows.is_empty() => {}
        Block::Table(rows) => {
            let width = rows.iter().map(Vec::len).max().unwrap_or(0);
            out.push_str("<table>\n");
            for (r, row) in rows.iter().enumerate() {
                let tag = if r == 0 { "th" } else { "td" };
                if r == 0 {
                    out.push_str("<thead>\n");
                } else if r == 1 {
                    out.push_str("<tbody>\n");
                }
                out.push_str("<tr>");
                for c in 0..width {
                    out.push_str(&format!("<{tag}>{}</{tag}>", row.get(c).map(|v| html_inlines(v)).unwrap_or_default()));
                }
                out.push_str("</tr>\n");
                if r == 0 {
                    out.push_str("</thead>\n");
                }
            }
            if rows.len() > 1 {
                out.push_str("</tbody>\n");
            }
            out.push_str("</table>\n");
        }
        Block::Code(lang, text) => {
            let class = lang.as_deref().map(|l| format!(" class=\"language-{}\"", esc(l))).unwrap_or_default();
            out.push_str(&format!("<pre><code{class}>{}\n</code></pre>\n", esc(text)));
        }
        Block::Quote(b) => {
            out.push_str("<blockquote>\n");
            for x in b {
                html_block(x, out);
            }
            out.push_str("</blockquote>\n");
        }
        Block::Rule => out.push_str("<hr>\n"),
    }
}

fn html_inlines(v: &[Inline]) -> String {
    let mut out = String::new();
    for i in v {
        match i {
            Inline::Text(s) => out.push_str(&esc(s)),
            Inline::Bold(c) => out.push_str(&format!("<strong>{}</strong>", html_inlines(c))),
            Inline::Italic(c) => out.push_str(&format!("<em>{}</em>", html_inlines(c))),
            Inline::Strike(c) => out.push_str(&format!("<del>{}</del>", html_inlines(c))),
            Inline::Code(s) => out.push_str(&format!("<code>{}</code>", esc(s))),
            Inline::Link(url, c) => out.push_str(&format!("<a href=\"{}\">{}</a>", esc(url), html_inlines(c))),
            Inline::Image { alt, src } => out.push_str(&format!("<img src=\"{}\" alt=\"{}\">", esc(src), esc(alt))),
            Inline::Break => out.push_str("<br>\n"),
        }
    }
    out
}

const CSS: &str = r#":root { color-scheme: light dark; }
body { margin: 0; color: #1f2328; background: #fff; font: 17px/1.65 system-ui, -apple-system, "Segoe UI", Roboto, "Helvetica Neue", Arial, sans-serif; -webkit-text-size-adjust: 100%; }
main { max-width: 760px; margin: 0 auto; padding: 48px 24px 96px; overflow-wrap: break-word; }
h1, h2, h3, h4, h5, h6 { line-height: 1.25; margin: 1.6em 0 .6em; font-weight: 650; }
h1 { font-size: 2em; margin-top: 0; }
h2 { font-size: 1.5em; padding-bottom: .25em; border-bottom: 1px solid #d8dee4; }
h3 { font-size: 1.25em; }
p, ul, ol, table, pre, blockquote { margin: 0 0 1em; }
li + li { margin-top: .25em; }
a { color: #0969da; text-underline-offset: 2px; }
img { max-width: 100%; height: auto; }
code, pre { font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, "Liberation Mono", monospace; font-size: .88em; }
code { background: #eff1f3; padding: .15em .35em; border-radius: 5px; }
pre { background: #f6f8fa; padding: 14px 16px; border-radius: 8px; overflow: auto; line-height: 1.45; }
pre code { background: none; padding: 0; font-size: 1em; }
blockquote { padding: 0 1em; color: #59636e; border-left: 4px solid #d1d9e0; }
table { border-collapse: collapse; display: block; max-width: 100%; overflow-x: auto; }
th, td { border: 1px solid #d1d9e0; padding: 6px 13px; text-align: left; vertical-align: top; }
th { background: #f6f8fa; font-weight: 600; }
hr { border: 0; border-top: 1px solid #d1d9e0; margin: 2em 0; }
@media (prefers-color-scheme: dark) {
  body { color: #e6edf3; background: #0d1117; }
  a { color: #4493f8; }
  code { background: #262c36; }
  pre, th { background: #161b22; }
  h2, th, td, hr, blockquote { border-color: #3d444d; }
  blockquote { color: #9198a1; }
}
@media print { main { max-width: none; padding: 0; } }"#;

/// A standalone page around this body.
fn page(title: &str, body: &str, charset: &str) -> String {
    format!(
        "<!DOCTYPE html>\n<html>\n<head>\n<meta charset=\"{}\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<meta name=\"generator\" content=\"StellarConvert\">\n<title>{}</title>\n<style>\n{CSS}\n</style>\n</head>\n<body>\n<main>\n{}</main>\n</body>\n</html>\n",
        esc(charset),
        esc(title.trim()),
        body
    )
}

// ---------------------------------------------------------------------------------------------------------------
// plain text out

/// The words, without markup; links keep their address in brackets when it says something the words don't.
fn plain(v: &[Inline], links: bool) -> String {
    let mut out = String::new();
    for i in v {
        match i {
            Inline::Text(s) => out.push_str(&s.replace('\u{a0}', " ")),
            Inline::Bold(c) | Inline::Italic(c) | Inline::Strike(c) => out.push_str(&plain(c, links)),
            Inline::Code(s) => out.push_str(s),
            Inline::Link(url, c) => {
                let t = plain(c, links);
                out.push_str(&t);
                let bare = url.strip_prefix("mailto:").unwrap_or(url);
                if links && !url.starts_with('#') && t.trim() != bare && !url.is_empty() {
                    out.push_str(&format!(" ({url})"));
                }
            }
            Inline::Image { alt, .. } if !alt.is_empty() => out.push_str(&format!("[{alt}]")),
            Inline::Image { .. } => {}
            Inline::Break => out.push('\n'),
        }
    }
    out
}

pub fn to_text(blocks: &[Block]) -> String {
    let mut s = txt_blocks(blocks);
    s.push('\n');
    s
}

fn txt_blocks(blocks: &[Block]) -> String {
    blocks.iter().map(txt_block).filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n\n")
}

fn txt_block(b: &Block) -> String {
    match b {
        Block::Heading(l, v) => {
            let t = plain(v, false).replace('\n', " ");
            match l {
                1 => format!("{t}\n{}", "=".repeat(t.chars().count())),
                2 => format!("{t}\n{}", "-".repeat(t.chars().count())),
                _ => t,
            }
        }
        Block::Para(v) => plain(v, true),
        Block::List { ordered, start, items } => {
            let tight = items.iter().all(|it| it.iter().filter(|b| !matches!(b, Block::List { .. })).count() <= 1);
            let mut out = Vec::new();
            for (n, item) in items.iter().enumerate() {
                let marker = if *ordered { format!("{}.", start + n as u64) } else { "•".into() };
                let pad = " ".repeat(marker.chars().count() + 1);
                let body = if tight { item.iter().map(txt_block).collect::<Vec<_>>().join("\n") } else { txt_blocks(item) };
                let mut lines = body.lines();
                let mut s = format!("{marker} {}", lines.next().unwrap_or(""));
                for l in lines {
                    s.push('\n');
                    if !l.is_empty() {
                        s.push_str(&pad);
                        s.push_str(l);
                    }
                }
                out.push(s);
            }
            out.join(if tight { "\n" } else { "\n\n" })
        }
        Block::Table(rows) if rows.is_empty() => String::new(),
        Block::Table(rows) => {
            let cells: Vec<Vec<String>> = rows.iter().map(|r| r.iter().map(|c| plain(c, false).replace('\n', " ")).collect()).collect();
            let width = cells.iter().map(Vec::len).max().unwrap_or(0);
            let mut w = vec![0usize; width];
            for r in &cells {
                for (i, c) in r.iter().enumerate() {
                    w[i] = w[i].max(c.chars().count());
                }
            }
            let line = |r: &Vec<String>| {
                let mut s = String::new();
                for (i, cw) in w.iter().enumerate() {
                    let c = r.get(i).map(String::as_str).unwrap_or("");
                    s.push_str(c);
                    if i + 1 < width {
                        s.push_str(&" ".repeat(cw - c.chars().count() + 2));
                    }
                }
                s.trim_end().to_string()
            };
            let mut out = vec![line(&cells[0])];
            out.push(w.iter().map(|n| "-".repeat(*n)).collect::<Vec<_>>().join("  "));
            out.extend(cells[1..].iter().map(line));
            out.join("\n")
        }
        Block::Code(_, text) => text.lines().map(|l| if l.is_empty() { String::new() } else { format!("    {l}") }).collect::<Vec<_>>().join("\n"),
        Block::Quote(b) => txt_blocks(b).lines().map(|l| format!("> {l}").trim_end().to_string()).collect::<Vec<_>>().join("\n"),
        Block::Rule => "* * *".into(),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Word out: the smallest .docx Word, LibreOffice and Pages open happily

fn xml_esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' | '\n' | '\r' => out.push(c),
            c if (c as u32) < 0x20 || c == '\u{fffe}' || c == '\u{ffff}' => {}
            c => out.push(c),
        }
    }
    out
}

#[derive(Clone, Copy, Default, PartialEq)]
struct RunStyle {
    bold: bool,
    italic: bool,
    strike: bool,
    code: bool,
    link: bool,
}

struct DocxWriter {
    body: String,
    /// hyperlink targets, numbered after the two fixed relationships (styles, numbering)
    links: Vec<String>,
    /// numbered lists: each gets its own numbering (so it starts at its own number), at the level it is in
    ordered: Vec<(u32, u64)>,
}

const BULLETS_NUM: u32 = 1;

impl DocxWriter {
    fn blocks(&mut self, blocks: &[Block], quote: bool) {
        for b in blocks {
            self.block(b, quote);
        }
    }

    fn block(&mut self, b: &Block, quote: bool) {
        match b {
            Block::Heading(l, v) => {
                let style = format!("Heading{}", (*l).clamp(1, 6));
                self.para(Some(&style), "", v);
            }
            Block::Para(v) => self.para(if quote { Some("Quote") } else { None }, "", v),
            Block::List { .. } => self.list(b, 0, quote),
            Block::Table(rows) if rows.is_empty() => {}
            Block::Table(rows) => self.table(rows),
            Block::Code(_, text) => {
                let mut runs = String::new();
                for (i, line) in text.split('\n').enumerate() {
                    if i > 0 {
                        runs.push_str("<w:r><w:br/></w:r>");
                    }
                    if !line.is_empty() {
                        runs.push_str(&self.run(line, RunStyle::default()));
                    }
                }
                self.body.push_str(&format!("<w:p><w:pPr><w:pStyle w:val=\"SourceCode\"/></w:pPr>{runs}</w:p>"));
            }
            Block::Quote(b) => self.blocks(b, true),
            Block::Rule => self.body.push_str(
                "<w:p><w:pPr><w:pBdr><w:bottom w:val=\"single\" w:sz=\"6\" w:space=\"1\" w:color=\"A0A0A0\"/></w:pBdr></w:pPr></w:p>",
            ),
        }
    }

    fn list(&mut self, b: &Block, level: u32, quote: bool) {
        let Block::List { ordered, start, items } = b else { return };
        let level = level.min(8);
        let num = if *ordered {
            self.ordered.push((level, *start));
            BULLETS_NUM + self.ordered.len() as u32
        } else {
            BULLETS_NUM
        };
        let numpr = format!("<w:numPr><w:ilvl w:val=\"{level}\"/><w:numId w:val=\"{num}\"/></w:numPr>");
        let indent = format!("<w:ind w:left=\"{}\"/>", 720 * (level + 1));
        for item in items {
            let mut first = true;
            for blk in item {
                match blk {
                    Block::Para(v) if first => self.para(Some("ListParagraph"), &numpr, v),
                    Block::Para(v) => self.para(Some("ListParagraph"), &indent, v),
                    Block::List { .. } => {
                        if first {
                            self.para(Some("ListParagraph"), &numpr, &[]);
                        }
                        self.list(blk, level + 1, quote);
                    }
                    other => {
                        if first {
                            self.para(Some("ListParagraph"), &numpr, &[]);
                        }
                        self.block(other, quote);
                    }
                }
                first = false;
            }
            if item.is_empty() {
                self.para(Some("ListParagraph"), &numpr, &[]);
            }
        }
    }

    fn table(&mut self, rows: &[Vec<Vec<Inline>>]) {
        let width = rows.iter().map(Vec::len).max().unwrap_or(0).max(1);
        // the page's text width (8.5" less two 1" margins, in twentieths of a point) shared by the columns
        let col = 9360 / width;
        let mut t = String::from("<w:tbl><w:tblPr><w:tblStyle w:val=\"TableGrid\"/><w:tblW w:w=\"5000\" w:type=\"pct\"/><w:tblLook w:val=\"04A0\" w:firstRow=\"1\" w:lastRow=\"0\" w:firstColumn=\"0\" w:lastColumn=\"0\" w:noHBand=\"0\" w:noVBand=\"1\"/></w:tblPr><w:tblGrid>");
        for _ in 0..width {
            t.push_str(&format!("<w:gridCol w:w=\"{col}\"/>"));
        }
        t.push_str("</w:tblGrid>");
        self.body.push_str(&t);
        for (r, row) in rows.iter().enumerate() {
            self.body.push_str(if r == 0 { "<w:tr><w:trPr><w:tblHeader/></w:trPr>" } else { "<w:tr>" });
            for c in 0..width {
                self.body.push_str(&format!("<w:tc><w:tcPr><w:tcW w:w=\"{col}\" w:type=\"dxa\"/></w:tcPr>"));
                let cell = row.get(c).map(Vec::as_slice).unwrap_or(&[]);
                self.para(Some("TableText"), "", cell);
                self.body.push_str("</w:tc>");
            }
            self.body.push_str("</w:tr>");
        }
        self.body.push_str("</w:tbl>");
        // two tables in a row would merge into one: a paragraph keeps them apart
        self.body.push_str("<w:p/>");
    }

    fn para(&mut self, style: Option<&str>, ppr: &str, v: &[Inline]) {
        let style = style.map(|s| format!("<w:pStyle w:val=\"{s}\"/>")).unwrap_or_default();
        let props = if style.is_empty() && ppr.is_empty() { String::new() } else { format!("<w:pPr>{style}{ppr}</w:pPr>") };
        let mut runs = String::new();
        self.inlines(v, RunStyle::default(), &mut runs);
        self.body.push_str(&format!("<w:p>{props}{runs}</w:p>"));
    }

    fn inlines(&mut self, v: &[Inline], st: RunStyle, out: &mut String) {
        for i in v {
            match i {
                Inline::Text(s) => out.push_str(&self.run(s, st)),
                Inline::Bold(c) => self.inlines(c, RunStyle { bold: true, ..st }, out),
                Inline::Italic(c) => self.inlines(c, RunStyle { italic: true, ..st }, out),
                Inline::Strike(c) => self.inlines(c, RunStyle { strike: true, ..st }, out),
                Inline::Code(s) => out.push_str(&self.run(s, RunStyle { code: true, ..st })),
                Inline::Link(url, c) if !st.link && !url.starts_with('#') && !url.is_empty() => {
                    self.links.push(url.clone());
                    let id = format!("rId{}", self.links.len() + 2);
                    out.push_str(&format!("<w:hyperlink r:id=\"{id}\" w:history=\"1\">"));
                    self.inlines(c, RunStyle { link: true, ..st }, out);
                    out.push_str("</w:hyperlink>");
                }
                Inline::Link(_, c) => self.inlines(c, st, out),
                Inline::Image { alt, .. } if !alt.is_empty() => out.push_str(&self.run(&format!("[{alt}]"), RunStyle { italic: true, ..st })),
                Inline::Image { .. } => {}
                Inline::Break => out.push_str("<w:r><w:br/></w:r>"),
            }
        }
    }

    fn run(&self, text: &str, st: RunStyle) -> String {
        let mut props = String::new();
        if st.link {
            props.push_str("<w:rStyle w:val=\"Hyperlink\"/>");
        } else if st.code {
            props.push_str("<w:rStyle w:val=\"VerbatimChar\"/>");
        }
        if st.bold {
            props.push_str("<w:b/>");
        }
        if st.italic {
            props.push_str("<w:i/>");
        }
        if st.strike {
            props.push_str("<w:strike/>");
        }
        if st.code && st.link {
            props.push_str("<w:rFonts w:ascii=\"Consolas\" w:hAnsi=\"Consolas\" w:cs=\"Consolas\"/>");
        }
        let rpr = if props.is_empty() { String::new() } else { format!("<w:rPr>{props}</w:rPr>") };
        let mut out = format!("<w:r>{rpr}");
        for (i, part) in text.split('\t').enumerate() {
            if i > 0 {
                out.push_str("<w:tab/>");
            }
            if !part.is_empty() {
                out.push_str(&format!("<w:t xml:space=\"preserve\">{}</w:t>", xml_esc(&part.replace('\n', " "))));
            }
        }
        out.push_str("</w:r>");
        out
    }
}

const W_NS: &str = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"";

pub fn to_docx(blocks: &[Block], title: &str) -> Result<Vec<u8>> {
    let mut w = DocxWriter { body: String::new(), links: Vec::new(), ordered: Vec::new() };
    w.blocks(blocks, false);
    let document = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:document {W_NS}><w:body>{}<w:sectPr><w:pgSz w:w=\"12240\" w:h=\"15840\"/><w:pgMar w:top=\"1440\" w:right=\"1440\" w:bottom=\"1440\" w:left=\"1440\" w:header=\"720\" w:footer=\"720\" w:gutter=\"0\"/></w:sectPr></w:body></w:document>",
        w.body
    );
    let mut rels = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/><Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering\" Target=\"numbering.xml\"/>");
    for (i, url) in w.links.iter().enumerate() {
        rels.push_str(&format!(
            "<Relationship Id=\"rId{}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink\" Target=\"{}\" TargetMode=\"External\"/>",
            i + 3,
            xml_esc(url)
        ));
    }
    rels.push_str("</Relationships>");
    let core = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><dc:title>{}</dc:title><dc:creator>StellarConvert</dc:creator></cp:coreProperties>",
        xml_esc(title.trim())
    );
    let files: [(&str, String); 7] = [
        ("[Content_Types].xml", CONTENT_TYPES.to_string()),
        ("_rels/.rels", ROOT_RELS.to_string()),
        ("docProps/core.xml", core),
        ("word/document.xml", document),
        ("word/_rels/document.xml.rels", rels),
        ("word/styles.xml", STYLES.to_string()),
        ("word/numbering.xml", numbering(&w.ordered)),
    ];
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (name, content) in files {
        zip.start_file(name, o).map_err(|e| util::err("write", e))?;
        zip.write_all(content.as_bytes()).map_err(|e| util::err("write", e))?;
    }
    Ok(zip.finish().map_err(|e| util::err("write", e))?.into_inner())
}

const CONTENT_TYPES: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/><Override PartName=\"/word/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml\"/><Override PartName=\"/word/numbering.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml\"/><Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/></Types>";

const ROOT_RELS: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/><Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/></Relationships>";

const STYLES: &str = concat!(
    "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n",
    "<w:styles xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">",
    "<w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii=\"Calibri\" w:hAnsi=\"Calibri\" w:eastAsia=\"Calibri\" w:cs=\"Calibri\"/><w:sz w:val=\"22\"/><w:szCs w:val=\"22\"/><w:lang w:val=\"en-US\"/></w:rPr></w:rPrDefault>",
    "<w:pPrDefault><w:pPr><w:spacing w:after=\"160\" w:line=\"276\" w:lineRule=\"auto\"/></w:pPr></w:pPrDefault></w:docDefaults>",
    "<w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/><w:qFormat/></w:style>",
    "<w:style w:type=\"paragraph\" w:styleId=\"Title\"><w:name w:val=\"Title\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:qFormat/><w:pPr><w:spacing w:after=\"240\"/><w:outlineLvl w:val=\"0\"/></w:pPr><w:rPr><w:sz w:val=\"52\"/><w:szCs w:val=\"52\"/></w:rPr></w:style>",
    "<w:style w:type=\"paragraph\" w:styleId=\"Heading1\"><w:name w:val=\"heading 1\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before=\"360\" w:after=\"120\"/><w:outlineLvl w:val=\"0\"/></w:pPr><w:rPr><w:b/><w:sz w:val=\"36\"/><w:szCs w:val=\"36\"/></w:rPr></w:style>",
    "<w:style w:type=\"paragraph\" w:styleId=\"Heading2\"><w:name w:val=\"heading 2\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before=\"280\" w:after=\"100\"/><w:outlineLvl w:val=\"1\"/></w:pPr><w:rPr><w:b/><w:sz w:val=\"30\"/><w:szCs w:val=\"30\"/></w:rPr></w:style>",
    "<w:style w:type=\"paragraph\" w:styleId=\"Heading3\"><w:name w:val=\"heading 3\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before=\"240\" w:after=\"80\"/><w:outlineLvl w:val=\"2\"/></w:pPr><w:rPr><w:b/><w:sz w:val=\"26\"/><w:szCs w:val=\"26\"/></w:rPr></w:style>",
    "<w:style w:type=\"paragraph\" w:styleId=\"Heading4\"><w:name w:val=\"heading 4\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before=\"200\" w:after=\"60\"/><w:outlineLvl w:val=\"3\"/></w:pPr><w:rPr><w:b/><w:i/><w:sz w:val=\"24\"/><w:szCs w:val=\"24\"/></w:rPr></w:style>",
    "<w:style w:type=\"paragraph\" w:styleId=\"Heading5\"><w:name w:val=\"heading 5\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before=\"200\" w:after=\"60\"/><w:outlineLvl w:val=\"4\"/></w:pPr><w:rPr><w:b/><w:sz w:val=\"22\"/><w:szCs w:val=\"22\"/></w:rPr></w:style>",
    "<w:style w:type=\"paragraph\" w:styleId=\"Heading6\"><w:name w:val=\"heading 6\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before=\"200\" w:after=\"60\"/><w:outlineLvl w:val=\"5\"/></w:pPr><w:rPr><w:i/><w:sz w:val=\"22\"/><w:szCs w:val=\"22\"/></w:rPr></w:style>",
    "<w:style w:type=\"paragraph\" w:styleId=\"ListParagraph\"><w:name w:val=\"List Paragraph\"/><w:basedOn w:val=\"Normal\"/><w:qFormat/><w:pPr><w:spacing w:after=\"60\"/><w:ind w:left=\"720\"/><w:contextualSpacing/></w:pPr></w:style>",
    "<w:style w:type=\"paragraph\" w:styleId=\"Quote\"><w:name w:val=\"Quote\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:qFormat/><w:pPr><w:pBdr><w:left w:val=\"single\" w:sz=\"18\" w:space=\"8\" w:color=\"C8C8C8\"/></w:pBdr><w:ind w:left=\"432\"/></w:pPr><w:rPr><w:i/><w:color w:val=\"595959\"/></w:rPr></w:style>",
    "<w:style w:type=\"paragraph\" w:customStyle=\"1\" w:styleId=\"SourceCode\"><w:name w:val=\"Source Code\"/><w:basedOn w:val=\"Normal\"/><w:qFormat/><w:pPr><w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"F3F4F6\"/><w:spacing w:after=\"160\" w:line=\"240\" w:lineRule=\"auto\"/></w:pPr><w:rPr><w:rFonts w:ascii=\"Consolas\" w:hAnsi=\"Consolas\" w:cs=\"Consolas\"/><w:sz w:val=\"20\"/><w:szCs w:val=\"20\"/></w:rPr></w:style>",
    "<w:style w:type=\"paragraph\" w:customStyle=\"1\" w:styleId=\"TableText\"><w:name w:val=\"Table Text\"/><w:basedOn w:val=\"Normal\"/><w:pPr><w:spacing w:after=\"0\"/></w:pPr></w:style>",
    "<w:style w:type=\"character\" w:default=\"1\" w:styleId=\"DefaultParagraphFont\"><w:name w:val=\"Default Paragraph Font\"/><w:uiPriority w:val=\"1\"/><w:semiHidden/></w:style>",
    "<w:style w:type=\"character\" w:styleId=\"Hyperlink\"><w:name w:val=\"Hyperlink\"/><w:basedOn w:val=\"DefaultParagraphFont\"/><w:rPr><w:color w:val=\"0563C1\"/><w:u w:val=\"single\"/></w:rPr></w:style>",
    "<w:style w:type=\"character\" w:customStyle=\"1\" w:styleId=\"VerbatimChar\"><w:name w:val=\"Verbatim Char\"/><w:basedOn w:val=\"DefaultParagraphFont\"/><w:rPr><w:rFonts w:ascii=\"Consolas\" w:hAnsi=\"Consolas\" w:cs=\"Consolas\"/><w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"F3F4F6\"/></w:rPr></w:style>",
    "<w:style w:type=\"table\" w:default=\"1\" w:styleId=\"TableNormal\"><w:name w:val=\"Normal Table\"/><w:uiPriority w:val=\"99\"/><w:semiHidden/><w:tblPr><w:tblInd w:w=\"0\" w:type=\"dxa\"/><w:tblCellMar><w:top w:w=\"0\" w:type=\"dxa\"/><w:left w:w=\"108\" w:type=\"dxa\"/><w:bottom w:w=\"0\" w:type=\"dxa\"/><w:right w:w=\"108\" w:type=\"dxa\"/></w:tblCellMar></w:tblPr></w:style>",
    "<w:style w:type=\"table\" w:styleId=\"TableGrid\"><w:name w:val=\"Table Grid\"/><w:basedOn w:val=\"TableNormal\"/><w:tblPr><w:tblBorders><w:top w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"BFBFBF\"/><w:left w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"BFBFBF\"/><w:bottom w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"BFBFBF\"/><w:right w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"BFBFBF\"/><w:insideH w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"BFBFBF\"/><w:insideV w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"BFBFBF\"/></w:tblBorders><w:tblCellMar><w:top w:w=\"40\" w:type=\"dxa\"/><w:left w:w=\"108\" w:type=\"dxa\"/><w:bottom w:w=\"40\" w:type=\"dxa\"/><w:right w:w=\"108\" w:type=\"dxa\"/></w:tblCellMar></w:tblPr>",
    // the header row in bold on a light grey, by the style (so the text itself stays plain)
    "<w:tblStylePr w:type=\"firstRow\"><w:rPr><w:b/><w:bCs/></w:rPr><w:tcPr><w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"F2F2F2\"/></w:tcPr></w:tblStylePr></w:style>",
    "</w:styles>"
);

/// Bullets (one numbering shared by every bulleted list) and one numbering per numbered list, starting at its number.
fn numbering(ordered: &[(u32, u64)]) -> String {
    let mut s = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:numbering xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">");
    let lvl = |l: u32, fmt: &str, text: &str, font: bool| {
        let ind = 720 * (l + 1);
        let rpr = if font { "<w:rPr><w:rFonts w:ascii=\"Calibri\" w:hAnsi=\"Calibri\"/></w:rPr>" } else { "" };
        format!("<w:lvl w:ilvl=\"{l}\"><w:start w:val=\"1\"/><w:numFmt w:val=\"{fmt}\"/><w:lvlText w:val=\"{text}\"/><w:lvlJc w:val=\"left\"/><w:pPr><w:ind w:left=\"{ind}\" w:hanging=\"360\"/></w:pPr>{rpr}</w:lvl>")
    };
    s.push_str("<w:abstractNum w:abstractNumId=\"0\"><w:multiLevelType w:val=\"hybridMultilevel\"/>");
    for l in 0..9 {
        s.push_str(&lvl(l, "bullet", ["•", "◦", "▪"][l as usize % 3], true));
    }
    s.push_str("</w:abstractNum><w:abstractNum w:abstractNumId=\"1\"><w:multiLevelType w:val=\"hybridMultilevel\"/>");
    for l in 0..9 {
        let fmt = ["decimal", "lowerLetter", "lowerRoman"][l as usize % 3];
        s.push_str(&lvl(l, fmt, &format!("%{}.", l + 1), false));
    }
    s.push_str("</w:abstractNum>");
    s.push_str(&format!("<w:num w:numId=\"{BULLETS_NUM}\"><w:abstractNumId w:val=\"0\"/></w:num>"));
    for (i, (level, start)) in ordered.iter().enumerate() {
        s.push_str(&format!(
            "<w:num w:numId=\"{}\"><w:abstractNumId w:val=\"1\"/><w:lvlOverride w:ilvl=\"{level}\"><w:startOverride w:val=\"{start}\"/></w:lvlOverride></w:num>",
            BULLETS_NUM + 1 + i as u32
        ));
    }
    s.push_str("</w:numbering>");
    s
}

// ---------------------------------------------------------------------------------------------------------------
// Word in

/// The biggest part of a .docx read (a document.xml this large is a zip bomb, not a document).
const MAX_PART: u64 = 512 * 1024 * 1024;

fn zip_text(zip: &mut zip::ZipArchive<Cursor<&[u8]>>, name: &str) -> Option<String> {
    let f = zip.by_name(name).ok()?;
    let mut s = String::new();
    f.take(MAX_PART).read_to_string(&mut s).ok()?;
    Some(s)
}

/// Attribute `name` (its local part: "w:val" and "val" alike) of an element.
fn attr_of(e: &quick_xml::events::BytesStart, name: &str) -> Option<String> {
    e.attributes().flatten().find_map(|a| {
        let k: &str = a.key.as_ref();
        let local = k.rsplit(':').next().unwrap_or(k);
        (k == name || local == name).then(|| a.normalized_value(quick_xml::XmlVersion::Implicit1_0).map(|c| c.into_owned()).unwrap_or_default())
    })
}

/// "w:b" is on unless its w:val says off.
fn toggle(e: &quick_xml::events::BytesStart) -> bool {
    !matches!(attr_of(e, "val").as_deref(), Some("0" | "false" | "off" | "none"))
}

#[derive(Default, Clone)]
struct StyleInfo {
    heading: Option<u8>,
    code: bool,
    quote: bool,
    num: Option<(String, u32)>,
    based_on: Option<String>,
}

/// Paragraph styles: which are headings, code, quotes, or carry a list numbering. By name ("heading 1" is the same in
/// every language's Word, whatever the id), or by their outline level.
fn read_styles(xml: &str) -> HashMap<String, StyleInfo> {
    use quick_xml::events::Event;
    let mut map = HashMap::new();
    let mut reader = quick_xml::Reader::from_str(xml);
    let mut cur: Option<(String, StyleInfo, Option<u8>)> = None;
    let mut num_id: Option<String> = None;
    let mut ilvl = 0;
    loop {
        let ev = match reader.read_event() {
            Ok(Event::Eof) | Err(_) => break,
            Ok(e) => e,
        };
        match ev {
            Event::Start(e) | Event::Empty(e) => {
                let name: &str = e.name().0;
                match name {
                    "w:style" => {
                        let para = attr_of(&e, "type").is_none_or(|t| t == "paragraph");
                        cur = if para { attr_of(&e, "styleId").map(|id| (id, StyleInfo::default(), None)) } else { None };
                        num_id = None;
                        ilvl = 0;
                    }
                    "w:name" => {
                        if let Some((_, info, _)) = cur.as_mut() {
                            let n = attr_of(&e, "val").unwrap_or_default().to_ascii_lowercase();
                            if let Some(d) = n.strip_prefix("heading ").and_then(|d| d.trim().parse::<u8>().ok()) {
                                info.heading = Some(d.clamp(1, 6));
                            } else if n == "title" {
                                info.heading = Some(1);
                            }
                            info.code = n.contains("code") || n.contains("preformatted") || n.contains("source");
                            info.quote = n == "quote" || n == "intense quote" || n == "block text";
                        }
                    }
                    "w:basedOn" => {
                        if let Some((_, info, _)) = cur.as_mut() {
                            info.based_on = attr_of(&e, "val");
                        }
                    }
                    "w:outlineLvl" => {
                        if let Some((_, _, lvl)) = cur.as_mut() {
                            *lvl = attr_of(&e, "val").and_then(|v| v.parse::<u8>().ok()).filter(|v| *v < 9).map(|v| (v + 1).min(6));
                        }
                    }
                    "w:numId" => num_id = attr_of(&e, "val"),
                    "w:ilvl" => ilvl = attr_of(&e, "val").and_then(|v| v.parse().ok()).unwrap_or(0),
                    _ => {}
                }
            }
            Event::End(e) if e.name().0 == "w:style" => {
                if let Some((id, mut info, lvl)) = cur.take() {
                    if info.heading.is_none() {
                        info.heading = lvl;
                    }
                    if let Some(n) = num_id.take().filter(|n| n != "0") {
                        info.num = Some((n, ilvl));
                    }
                    map.insert(id, info);
                }
            }
            _ => {}
        }
    }
    // what a style is based on, it is too (unless it says otherwise)
    let ids: Vec<String> = map.keys().cloned().collect();
    for id in ids {
        let mut info = map[&id].clone();
        let mut parent = info.based_on.clone();
        for _ in 0..8 {
            let Some(p) = parent.and_then(|p| map.get(&p)) else { break };
            info.heading = info.heading.or(p.heading);
            info.code |= p.code;
            info.quote |= p.quote;
            info.num = info.num.or_else(|| p.num.clone());
            parent = p.based_on.clone();
        }
        map.insert(id, info);
    }
    map
}

/// A list numbering (numId): the list definition it uses (abstractNumId: paragraphs with numberings of the same
/// definition are one list, unless a numbering restarts it), and for each level whether it counts (1. 2. 3.) or is a
/// bullet, and the number it starts at.
#[derive(Default)]
struct Numbering {
    list: String,
    levels: HashMap<u32, (bool, u64)>,
    restarts: Vec<u32>,
}

fn read_numbering(xml: &str) -> HashMap<String, Numbering> {
    use quick_xml::events::Event;
    let mut abstracts: HashMap<String, HashMap<u32, (bool, u64)>> = HashMap::new();
    // numId → its abstract numbering, and the levels whose start it overrides
    let mut nums: HashMap<String, (String, HashMap<u32, u64>)> = HashMap::new();
    let mut reader = quick_xml::Reader::from_str(xml);
    let mut cur_abs: Option<String> = None;
    let mut cur_num: Option<String> = None;
    let mut cur_lvl: u32 = 0;
    loop {
        let ev = match reader.read_event() {
            Ok(Event::Eof) | Err(_) => break,
            Ok(e) => e,
        };
        if let Event::Start(e) | Event::Empty(e) = ev {
            let name: &str = e.name().0;
            let num_val = || attr_of(&e, "val").and_then(|v| v.parse::<u64>().ok());
            match name {
                "w:abstractNum" => {
                    cur_abs = attr_of(&e, "abstractNumId");
                    cur_num = None;
                }
                "w:lvl" | "w:lvlOverride" => cur_lvl = attr_of(&e, "ilvl").and_then(|v| v.parse().ok()).unwrap_or(0),
                "w:start" => {
                    if let (Some(a), Some(v)) = (&cur_abs, num_val()) {
                        abstracts.entry(a.clone()).or_default().entry(cur_lvl).or_insert((false, 1)).1 = v;
                    }
                }
                "w:numFmt" => {
                    if let Some(a) = &cur_abs {
                        let fmt = attr_of(&e, "val").unwrap_or_default();
                        abstracts.entry(a.clone()).or_default().entry(cur_lvl).or_insert((false, 1)).0 = fmt != "bullet" && fmt != "none";
                    }
                }
                "w:num" => {
                    cur_abs = None;
                    cur_num = attr_of(&e, "numId");
                    if let Some(n) = &cur_num {
                        nums.insert(n.clone(), Default::default());
                    }
                }
                "w:abstractNumId" => {
                    if let (Some(n), Some(a)) = (cur_num.as_ref().and_then(|n| nums.get_mut(n)), attr_of(&e, "val")) {
                        n.0 = a;
                    }
                }
                "w:startOverride" => {
                    if let (Some(n), Some(v)) = (cur_num.as_ref().and_then(|n| nums.get_mut(n)), num_val()) {
                        n.1.insert(cur_lvl, v);
                    }
                }
                _ => {}
            }
        }
    }
    nums.into_iter()
        .filter_map(|(n, (a, overrides))| {
            let mut levels = abstracts.get(&a)?.clone();
            let restarts = overrides.keys().copied().collect();
            for (l, start) in overrides {
                levels.entry(l).or_insert((true, 1)).1 = start;
            }
            Some((n, Numbering { list: a, levels, restarts }))
        })
        .collect()
}

/// Paragraphs read from the document, before list items are put together into lists.
enum Raw {
    Block(Block),
    /// `list`: which list it belongs to; `num` and `restart`: its numbering, and whether that numbering starts the
    /// list again at this level
    Item { level: u32, ordered: bool, start: u64, list: String, num: String, restart: bool, inl: Vec<Inline> },
    CodeLine(String),
    QuotePara(Vec<Inline>),
}

/// A piece of a paragraph: text with its style (and link).
struct Piece {
    st: RunStyle,
    link: Option<String>,
    what: PieceKind,
}

enum PieceKind {
    Text(String),
    Break,
}

#[derive(Default)]
struct Para {
    style: Option<String>,
    num: Option<(String, u32)>,
    border: bool,
    pieces: Vec<Piece>,
}

/// A .docx as blocks; and whether it held pictures (they are left out).
fn read_docx(bytes: &[u8], ctx: &mut Ctx) -> Result<(Vec<Block>, bool)> {
    use quick_xml::events::Event;
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| "bad_input: this isn't a Word document (.docx)".to_string())?;
    // the main part is where the package's relationships say (word/document.xml nearly always)
    let main = zip_text(&mut zip, "_rels/.rels")
        .and_then(|r| {
            let mut reader = quick_xml::Reader::from_str(&r);
            loop {
                match reader.read_event() {
                    Ok(Event::Start(e) | Event::Empty(e)) => {
                        if attr_of(&e, "Type").is_some_and(|t| t.ends_with("/officeDocument")) {
                            return attr_of(&e, "Target").map(|t| t.trim_start_matches('/').to_string());
                        }
                    }
                    Ok(Event::Eof) | Err(_) => return None,
                    _ => {}
                }
            }
        })
        .unwrap_or_else(|| "word/document.xml".into());
    let xml = zip_text(&mut zip, &main).ok_or("bad_input: this isn't a Word document (.docx)")?;
    let (dir, file) = main.rsplit_once('/').unwrap_or(("", main.as_str()));
    let rels_path = if dir.is_empty() { format!("_rels/{file}.rels") } else { format!("{dir}/_rels/{file}.rels") };
    let mut rels: HashMap<String, String> = HashMap::new();
    if let Some(r) = zip_text(&mut zip, &rels_path) {
        let mut reader = quick_xml::Reader::from_str(&r);
        loop {
            match reader.read_event() {
                Ok(Event::Start(e) | Event::Empty(e)) => {
                    if let (Some(id), Some(t)) = (attr_of(&e, "Id"), attr_of(&e, "Target")) {
                        rels.insert(id, t);
                    }
                }
                Ok(Event::Eof) | Err(_) => break,
                _ => {}
            }
        }
    }
    let part = |name: &str| if dir.is_empty() { name.to_string() } else { format!("{dir}/{name}") };
    let styles = zip_text(&mut zip, &part("styles.xml")).map(|s| read_styles(&s)).unwrap_or_default();
    let numbering = zip_text(&mut zip, &part("numbering.xml")).map(|s| read_numbering(&s)).unwrap_or_default();
    ctx.check()?;

    let mut reader = quick_xml::Reader::from_str(&xml);
    let mut raw: Vec<Raw> = Vec::new();
    let mut paras: Vec<Para> = Vec::new();
    let mut st = RunStyle::default();
    let mut links: Vec<Option<String>> = Vec::new();
    // complex fields (HYPERLINK "url"): their instruction, and whether they opened a link
    let mut fields: Vec<(String, bool)> = Vec::new();
    let mut in_ppr = false;
    let mut in_rpr = false;
    let mut in_t = false;
    let mut in_instr = false;
    let mut skip = 0usize;
    let mut pictures = false;
    // tables: rows of cells; a cell is its paragraphs' content
    let mut tables: Vec<Vec<Vec<Vec<Inline>>>> = Vec::new();
    let mut count = 0usize;
    let total = xml.len().max(1) as f32;

    let current_link = |links: &[Option<String>], fields: &[(String, bool)]| -> Option<String> {
        let from_field = fields.iter().rev().find(|(_, open)| *open).and_then(|(instr, _)| hyperlink_target(instr));
        links.iter().rev().flatten().next().cloned().or(from_field)
    };

    loop {
        let ev = reader.read_event().map_err(|e| format!("bad_input: {e}"))?;
        count += 1;
        if count % 8192 == 0 {
            ctx.check()?;
            ctx.report(0.2 + 0.4 * reader.buffer_position() as f32 / total);
        }
        let (start, empty) = match &ev {
            Event::Start(_) => (true, false),
            Event::Empty(_) => (true, true),
            _ => (false, false),
        };
        if skip > 0 {
            match &ev {
                Event::Start(_) => skip += 1,
                Event::End(_) => skip -= 1,
                Event::Eof => break,
                _ => {}
            }
            continue;
        }
        match ev {
            Event::Start(ref e) | Event::Empty(ref e) if start => {
                let name: &str = e.name().0;
                match name {
                    // what replaces newer content for old readers, deleted text moved elsewhere: read once only
                    // and the properties a tracked change replaced
                    "mc:Fallback" | "w:moveFrom" | "w:del" | "w:pPrChange" | "w:rPrChange" | "w:numberingChange" | "w:tblPrChange"
                    | "w:trPrChange" | "w:tcPrChange" | "w:sectPrChange"
                        if !empty =>
                    {
                        skip = 1
                    }
                    "w:p" if !empty => paras.push(Para::default()),
                    "w:p" => {}
                    "w:pPr" if !empty => in_ppr = true,
                    "w:rPr" if !empty => in_rpr = true,
                    "w:pStyle" if in_ppr && !in_rpr => {
                        if let Some(p) = paras.last_mut() {
                            p.style = attr_of(e, "val");
                        }
                    }
                    "w:numId" if in_ppr => {
                        if let Some(p) = paras.last_mut() {
                            let lvl = p.num.as_ref().map(|n| n.1).unwrap_or(0);
                            p.num = attr_of(e, "val").map(|n| (n, lvl));
                        }
                    }
                    "w:ilvl" if in_ppr => {
                        if let Some(p) = paras.last_mut() {
                            let lvl = attr_of(e, "val").and_then(|v| v.parse().ok()).unwrap_or(0);
                            match p.num.as_mut() {
                                Some(n) => n.1 = lvl,
                                None => p.num = Some((String::new(), lvl)),
                            }
                        }
                    }
                    "w:bottom" if in_ppr => {
                        if let Some(p) = paras.last_mut() {
                            p.border = attr_of(e, "val").is_some_and(|v| v != "none" && v != "nil");
                        }
                    }
                    "w:r" if !empty => st = RunStyle::default(),
                    "w:b" if in_rpr && !in_ppr => st.bold = toggle(e),
                    "w:i" if in_rpr && !in_ppr => st.italic = toggle(e),
                    "w:strike" | "w:dstrike" if in_rpr && !in_ppr => st.strike = toggle(e),
                    "w:rStyle" if in_rpr && !in_ppr => match attr_of(e, "val").as_deref() {
                        Some("Strong") => st.bold = true,
                        Some("Emphasis") => st.italic = true,
                        Some(s) if s.contains("Code") || s.contains("Verbatim") || s.contains("HTMLCode") => st.code = true,
                        _ => {}
                    },
                    "w:rFonts" if in_rpr && !in_ppr => {
                        let f = attr_of(e, "ascii").unwrap_or_default().to_ascii_lowercase();
                        if ["consolas", "courier", "mono", "menlo", "monaco", "lucida console"].iter().any(|m| f.contains(m)) {
                            st.code = true;
                        }
                    }
                    "w:t" if !empty => in_t = true,
                    "w:instrText" if !empty => in_instr = true,
                    "w:tab" if !in_ppr => push_piece(&mut paras, st, current_link(&links, &fields), PieceKind::Text("\t".into())),
                    "w:br" | "w:cr" if !in_ppr => {
                        if !matches!(attr_of(e, "type").as_deref(), Some("page" | "column")) {
                            push_piece(&mut paras, st, current_link(&links, &fields), PieceKind::Break);
                        }
                    }
                    "w:noBreakHyphen" => push_piece(&mut paras, st, current_link(&links, &fields), PieceKind::Text("-".into())),
                    "w:hyperlink" if !empty => {
                        let url = attr_of(e, "id").and_then(|id| rels.get(&id).cloned()).or_else(|| attr_of(e, "anchor").map(|a| format!("#{a}")));
                        links.push(url);
                    }
                    "w:fldChar" => match attr_of(e, "fldCharType").as_deref() {
                        Some("begin") => fields.push((String::new(), false)),
                        Some("separate") => {
                            if let Some(f) = fields.last_mut() {
                                f.1 = true;
                            }
                        }
                        Some("end") => {
                            fields.pop();
                        }
                        _ => {}
                    },
                    "pic:pic" | "v:imagedata" => pictures = true,
                    "w:tbl" if !empty => tables.push(Vec::new()),
                    "w:tr" if !empty => {
                        if let Some(t) = tables.last_mut() {
                            t.push(Vec::new());
                        }
                    }
                    "w:tc" if !empty => {
                        if let Some(row) = tables.last_mut().and_then(|t| t.last_mut()) {
                            row.push(Vec::new());
                        }
                    }
                    _ => {}
                }
            }
            Event::Text(t) => {
                if in_t {
                    push_piece(&mut paras, st, current_link(&links, &fields), PieceKind::Text(t.xml10_content().into_owned()));
                } else if in_instr {
                    if let Some(f) = fields.last_mut() {
                        f.0.push_str(&t.xml10_content());
                    }
                }
            }
            Event::GeneralRef(r) if in_t || in_instr => {
                let s = match r.resolve_char_ref() {
                    Ok(Some(c)) => c.to_string(),
                    _ => quick_xml::escape::resolve_predefined_entity(&r).unwrap_or("").to_string(),
                };
                if in_t {
                    push_piece(&mut paras, st, current_link(&links, &fields), PieceKind::Text(s));
                } else if let Some(f) = fields.last_mut() {
                    f.0.push_str(&s);
                }
            }
            Event::End(e) => {
                let name: &str = e.name().0;
                match name {
                    "w:t" => in_t = false,
                    "w:instrText" => in_instr = false,
                    "w:pPr" => in_ppr = false,
                    "w:rPr" => in_rpr = false,
                    "w:hyperlink" => {
                        links.pop();
                    }
                    "w:p" => {
                        if let Some(p) = paras.pop() {
                            let in_cell = tables.last().and_then(|t| t.last()).is_some_and(|r| !r.is_empty());
                            finish_para(p, &styles, &numbering, in_cell, &mut tables, &mut raw);
                        }
                    }
                    "w:tbl" => {
                        if let Some(t) = tables.pop() {
                            let rows: Vec<Vec<Vec<Inline>>> = t.into_iter().filter(|r| !r.is_empty()).collect();
                            match tables.last_mut().and_then(|outer| outer.last_mut()).and_then(|r| r.last_mut()) {
                                // a table inside a table cell: its text, row by row
                                Some(cell) => {
                                    for row in rows {
                                        if !cell.is_empty() {
                                            cell.push(Inline::Break);
                                        }
                                        let mut first = true;
                                        for c in row {
                                            if !first {
                                                cell.push(Inline::Text(" | ".into()));
                                            }
                                            cell.extend(c);
                                            first = false;
                                        }
                                    }
                                }
                                None if !rows.is_empty() => raw.push(Raw::Block(Block::Table(rows))),
                                None => {}
                            }
                        }
                    }
                    _ => {}
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok((fold(raw), pictures))
}

/// The address of a complex field `HYPERLINK "https://..." \o "tip"`.
fn hyperlink_target(instr: &str) -> Option<String> {
    let t = instr.trim();
    let rest = t.strip_prefix("HYPERLINK")?.trim_start();
    if let Some(q) = rest.strip_prefix('"') {
        q.split('"').next().map(str::to_string)
    } else {
        rest.split_whitespace().next().filter(|w| !w.starts_with('\\')).map(str::to_string)
    }
}

fn push_piece(paras: &mut [Para], st: RunStyle, link: Option<String>, what: PieceKind) {
    if let Some(p) = paras.last_mut() {
        p.pieces.push(Piece { st, link, what });
    }
}

/// A paragraph's pieces as styled inlines: each piece wrapped in its styles, then neighbours with the same style joined.
fn styled(pieces: Vec<Piece>) -> Vec<Inline> {
    let mut v: Vec<Inline> = Vec::new();
    for p in pieces {
        let mut i = match p.what {
            PieceKind::Text(s) if p.st.code => Inline::Code(s),
            PieceKind::Text(s) => Inline::Text(s),
            PieceKind::Break => Inline::Break,
        };
        if !matches!(i, Inline::Break) {
            if p.st.strike {
                i = Inline::Strike(vec![i]);
            }
            if p.st.italic {
                i = Inline::Italic(vec![i]);
            }
            if p.st.bold {
                i = Inline::Bold(vec![i]);
            }
        }
        if let Some(url) = p.link {
            i = Inline::Link(url, vec![i]);
        }
        v.push(i);
    }
    merge(v)
}

fn merge(v: Vec<Inline>) -> Vec<Inline> {
    let mut out: Vec<Inline> = Vec::new();
    for item in v {
        match (out.last_mut(), item) {
            (Some(Inline::Text(a)), Inline::Text(b)) => a.push_str(&b),
            (Some(Inline::Code(a)), Inline::Code(b)) => a.push_str(&b),
            (Some(Inline::Bold(a)), Inline::Bold(b)) => a.extend(b),
            (Some(Inline::Italic(a)), Inline::Italic(b)) => a.extend(b),
            (Some(Inline::Strike(a)), Inline::Strike(b)) => a.extend(b),
            (Some(Inline::Link(u, a)), Inline::Link(w, b)) if *u == w => a.extend(b),
            (_, item) => out.push(item),
        }
    }
    out.into_iter()
        .map(|i| match i {
            Inline::Bold(c) => Inline::Bold(merge(c)),
            Inline::Italic(c) => Inline::Italic(merge(c)),
            Inline::Strike(c) => Inline::Strike(merge(c)),
            Inline::Link(u, c) => Inline::Link(u, merge(c)),
            other => other,
        })
        .collect()
}

/// Spaces at the ends of a paragraph go (Word keeps spaces inside it as typed).
fn trim_ends(v: &mut Vec<Inline>) {
    fn edge(v: &mut Vec<Inline>, front: bool) {
        loop {
            let Some(item) = (if front { v.first_mut() } else { v.last_mut() }) else { return };
            let gone = match item {
                Inline::Text(s) => {
                    *s = if front { s.trim_start().to_string() } else { s.trim_end().to_string() };
                    s.is_empty()
                }
                Inline::Break => true,
                Inline::Bold(c) | Inline::Italic(c) | Inline::Strike(c) => {
                    edge(c, front);
                    c.is_empty()
                }
                _ => return,
            };
            if !gone {
                return;
            }
            if front {
                v.remove(0);
            } else {
                v.pop();
            }
        }
    }
    edge(v, true);
    edge(v, false);
}

fn finish_para(
    p: Para,
    styles: &HashMap<String, StyleInfo>,
    numbering: &HashMap<String, Numbering>,
    in_cell: bool,
    tables: &mut [Vec<Vec<Vec<Inline>>>],
    raw: &mut Vec<Raw>,
) {
    let info = p.style.as_ref().and_then(|s| styles.get(s)).cloned().unwrap_or_else(|| {
        // documents without styles.xml still name their headings "Heading1"
        let s = p.style.as_deref().unwrap_or("");
        let mut i = StyleInfo::default();
        if let Some(d) = s.strip_prefix("Heading").and_then(|d| d.parse::<u8>().ok()) {
            i.heading = Some(d.clamp(1, 6));
        } else if s == "Title" {
            i.heading = Some(1);
        }
        i.code = s == "Code" || s == "SourceCode";
        i.quote = s == "Quote";
        i
    });
    if info.code && !in_cell {
        let text: String = p
            .pieces
            .iter()
            .map(|x| match &x.what {
                PieceKind::Text(s) => s.as_str(),
                PieceKind::Break => "\n",
            })
            .collect();
        raw.push(Raw::CodeLine(text));
        return;
    }
    let mut inl = styled(p.pieces);
    trim_ends(&mut inl);
    if in_cell {
        if let Some(cell) = tables.last_mut().and_then(|t| t.last_mut()).and_then(|r| r.last_mut()) {
            if !inl.is_empty() {
                if !cell.is_empty() {
                    cell.push(Inline::Break);
                }
                cell.extend(inl);
            }
        }
        return;
    }
    if let Some(level) = info.heading {
        if !inl.is_empty() {
            raw.push(Raw::Block(Block::Heading(level, inl)));
        }
        return;
    }
    // the paragraph's own numbering, or its style's; numId 0 means "not a list"
    let num = match (p.num, info.num) {
        (Some((id, lvl)), style) if id.is_empty() => style.map(|(sid, _)| (sid, lvl)),
        (Some(n), _) => Some(n),
        (None, style) => style,
    };
    if let Some((id, level)) = num.filter(|(id, _)| id != "0" && !id.is_empty()) {
        let n = numbering.get(&id);
        let (ordered, start) = n.and_then(|n| n.levels.get(&level)).copied().unwrap_or((false, 1));
        let list = n.map(|n| n.list.clone()).unwrap_or_else(|| id.clone());
        let restart = n.is_some_and(|n| n.restarts.contains(&level));
        raw.push(Raw::Item { level: level.min(8), ordered, start, list, num: id, restart, inl });
        return;
    }
    if inl.is_empty() {
        if p.border {
            raw.push(Raw::Block(Block::Rule));
        }
        return;
    }
    if info.quote {
        raw.push(Raw::QuotePara(inl));
    } else {
        raw.push(Raw::Block(Block::Para(inl)));
    }
}

/// List items into (nested) lists; code lines into code blocks; quoted paragraphs into quotes.
fn fold(raw: Vec<Raw>) -> Vec<Block> {
    struct Open {
        level: u32,
        ordered: bool,
        start: u64,
        list: String,
        num: String,
        items: Vec<Vec<Block>>,
    }
    fn close_one(lists: &mut Vec<Open>, out: &mut Vec<Block>) {
        let Some(l) = lists.pop() else { return };
        let b = Block::List { ordered: l.ordered, start: if l.ordered { l.start } else { 1 }, items: l.items };
        match lists.last_mut() {
            Some(parent) => match parent.items.last_mut() {
                Some(item) => item.push(b),
                None => parent.items.push(vec![b]),
            },
            None => out.push(b),
        }
    }
    let mut out = Vec::new();
    let mut lists: Vec<Open> = Vec::new();
    for r in raw {
        match r {
            Raw::Item { level, ordered, start, list, num, restart, inl } => {
                while lists.last().is_some_and(|l| l.level > level) {
                    close_one(&mut lists, &mut out);
                }
                // another kind of list, another list, or the same one numbered again from its start
                if lists.last().is_some_and(|l| l.level == level && (l.ordered != ordered || l.list != list || (restart && l.num != num))) {
                    close_one(&mut lists, &mut out);
                }
                if lists.last().is_none_or(|l| l.level < level) {
                    lists.push(Open { level, ordered, start, list, num: num.clone(), items: Vec::new() });
                }
                if let Some(l) = lists.last_mut() {
                    l.num = num;
                }
                if let Some(l) = lists.last_mut() {
                    l.items.push(if inl.is_empty() { Vec::new() } else { vec![Block::Para(inl)] });
                }
            }
            other => {
                while !lists.is_empty() {
                    close_one(&mut lists, &mut out);
                }
                match other {
                    Raw::CodeLine(line) => match out.last_mut() {
                        Some(Block::Code(_, text)) => {
                            text.push('\n');
                            text.push_str(&line);
                        }
                        _ => out.push(Block::Code(None, line)),
                    },
                    Raw::QuotePara(inl) => match out.last_mut() {
                        Some(Block::Quote(b)) => b.push(Block::Para(inl)),
                        _ => out.push(Block::Quote(vec![Block::Para(inl)])),
                    },
                    Raw::Block(b) => out.push(b),
                    Raw::Item { .. } => {}
                }
            }
        }
    }
    while !lists.is_empty() {
        close_one(&mut lists, &mut out);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use std::sync::atomic::AtomicBool;

    fn run(input: &Path, to: &str, opts: Options) -> Result<(Outcome, Vec<u8>)> {
        let out = input.with_file_name(format!(
            "{}-from-{}.{to}",
            input.file_stem().unwrap().to_string_lossy(),
            input.extension().unwrap().to_string_lossy()
        ));
        let req = Request { inputs: vec![input.to_path_buf()], output: out.clone(), to: to.into(), opts };
        let cancel = AtomicBool::new(false);
        let mut prog = |_p: f32| {};
        let mut ctx = Ctx { progress: &mut prog, cancel: &cancel, ffmpeg: None };
        let o = crate::convert(&req, &mut ctx)?;
        Ok((o, std::fs::read(&out).unwrap()))
    }

    fn text(b: &[u8]) -> String {
        util::decode_text(b)
    }

    fn t(s: &str) -> Inline {
        Inline::Text(s.into())
    }

    const MD: &str = "# Shopping *list*\n\nSome **bold** and _italic_ text with a [link](https://example.com/a?b=1) and `code`.\nA second line.\n\n- Apples\n- Pears\n  1. Green\n  2. Red\n- ~~Plums~~\n\n3. three\n4. four\n\n| Item | Price |\n| --- | --- |\n| Tea | 1.50 |\n| Cake | 2 |\n\n> Quoted *words*\n\n```rust\nfn main() {}\n```\n\n---\n\nThe end.\n";

    fn md_blocks_of(md: &str) -> Vec<Block> {
        html_to_blocks(&md_to_html(md)).0
    }

    #[test]
    fn markdown_model() {
        let b = md_blocks_of(MD);
        assert_eq!(b[0], Block::Heading(1, vec![t("Shopping "), Inline::Italic(vec![t("list")])]));
        assert_eq!(
            b[1],
            Block::Para(vec![
                t("Some "),
                Inline::Bold(vec![t("bold")]),
                t(" and "),
                Inline::Italic(vec![t("italic")]),
                t(" text with a "),
                Inline::Link("https://example.com/a?b=1".into(), vec![t("link")]),
                t(" and "),
                Inline::Code("code".into()),
                t(". A second line."),
            ])
        );
        let Block::List { ordered: false, items, .. } = &b[2] else { panic!("{:?}", b[2]) };
        assert_eq!(items.len(), 3);
        assert_eq!(items[1][0], Block::Para(vec![t("Pears")]));
        assert!(matches!(&items[1][1], Block::List { ordered: true, items, .. } if items.len() == 2));
        assert_eq!(b[3], Block::List { ordered: true, start: 3, items: vec![vec![Block::Para(vec![t("three")])], vec![Block::Para(vec![t("four")])]] });
        let Block::Table(rows) = &b[4] else { panic!() };
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[1], vec![vec![t("Tea")], vec![t("1.50")]]);
        assert_eq!(b[5], Block::Quote(vec![Block::Para(vec![t("Quoted "), Inline::Italic(vec![t("words")])])]));
        assert_eq!(b[6], Block::Code(Some("rust".into()), "fn main() {}".into()));
        assert_eq!(b[7], Block::Rule);
        assert_eq!(b[8], Block::Para(vec![t("The end.")]));
    }

    #[test]
    fn markdown_round_trip() {
        let b = md_blocks_of(MD);
        let md = to_markdown(&b);
        assert_eq!(md_blocks_of(&md), b, "{md}");
        assert!(md.contains("| Tea | 1.50 |"));
        assert!(md.contains("- Pears\n  1. Green\n  2. Red\n"));
        assert!(md.contains("3. three\n4. four"));
    }

    #[test]
    fn escapes_what_would_be_markdown() {
        let b = vec![Block::Para(vec![t("1. not a list * star _x_ snake_case a<b <tag> # hash")]), Block::Para(vec![t("# not a heading")])];
        let md = to_markdown(&b);
        assert_eq!(md, "1\\. not a list \\* star \\_x\\_ snake_case a\\<b \\<tag> # hash\n\n\\# not a heading\n");
        assert_eq!(md_blocks_of(&md), b);
    }

    #[test]
    fn html_to_markdown() {
        let html = r#"<!DOCTYPE html><html><head><title>My  Page</title><style>p{color:red}</style><script>var x = "<p>no</p>";</script></head>
<body><nav><a href="/">Home</a></nav>
<h2 id="x">Intro &amp; more</h2>
<p>Hello&nbsp;<b>world</b>, <i>this</i> is<br>a line &lt;tag&gt; &#233;&#x41;.
<p>Unclosed paragraph with <img src="cat.png" alt="A cat"> and <a href="https://e.x/y z">spaced link</a>
<ul><li>One<li>Two<ul><li>Nested</ul></li><li><p>Three</p></ul>
<ol start="5"><li>Five</ol>
<table><thead><tr><th>A<th>B</thead><tbody><tr><td>1<td>x|y</tr></tbody></table>
<blockquote><p>Said</p></blockquote>
<pre><code class="language-js">let a = 1;
  if (a &lt; 2) {}
</code></pre>
<hr><div>Div <span>text</span></div><!-- a comment -->
</body></html>"#;
        let (blocks, title) = html_to_blocks(html);
        assert_eq!(title.as_deref(), Some("My Page"));
        let md = to_markdown(&blocks);
        assert_eq!(
            md,
            "[Home](/)\n\n## Intro & more\n\nHello\u{a0}**world**, *this* is\\\na line \\<tag> éA.\n\nUnclosed paragraph with ![A cat](cat.png) and [spaced link](<https://e.x/y z>)\n\n- One\n- Two\n  - Nested\n- Three\n\n5. Five\n\n| A | B |\n| --- | --- |\n| 1 | x\\|y |\n\n> Said\n\n```js\nlet a = 1;\n  if (a < 2) {}\n```\n\n---\n\nDiv text\n"
        );
        // and to plain text
        let txt = to_text(&blocks);
        assert!(txt.contains("Intro & more\n------------\n"));
        assert!(txt.contains("Hello world, this is\na line <tag> éA."));
        assert!(txt.contains("[A cat] and spaced link (https://e.x/y z)"));
        assert!(txt.contains("• One\n• Two\n  • Nested\n• Three"));
        assert!(txt.contains("A  B\n-  ---\n1  x|y"));
        assert!(txt.contains("    let a = 1;\n      if (a < 2) {}"));
    }

    #[test]
    fn markdown_to_docx_and_back() {
        let d = tempfile::tempdir().unwrap();
        let md = d.path().join("notes.md");
        std::fs::write(&md, format!("{MD}\n![logo](logo.png)\n")).unwrap();
        let (o, docx) = run(&md, "docx", Options::default()).unwrap();
        assert_eq!(o.note.as_deref(), Some(PICTURES_LEFT_OUT));
        assert!(docx.starts_with(b"PK"));
        // every part is well-formed XML
        let mut zip = zip::ZipArchive::new(Cursor::new(docx.as_slice())).unwrap();
        for i in 0..zip.len() {
            let mut f = zip.by_index(i).unwrap();
            let mut s = String::new();
            f.read_to_string(&mut s).unwrap();
            let mut r = quick_xml::Reader::from_str(&s);
            loop {
                match r.read_event() {
                    Ok(quick_xml::events::Event::Eof) => break,
                    Ok(_) => {}
                    Err(e) => panic!("{:?}: {e}", f.name()),
                }
            }
        }
        // and reads back with the same structure
        let (o2, back) = run(&o.output, "md", Options::default()).unwrap();
        assert!(o2.note.is_none());
        let back = text(&back);
        let mut want = md_blocks_of(MD);
        // Word has no languages on code
        if let Block::Code(lang, _) = &mut want[6] {
            *lang = None;
        }
        want.push(Block::Para(vec![Inline::Italic(vec![t("[logo]")])]));
        assert_eq!(md_blocks_of(&back), want, "{back}");
    }

    #[test]
    fn docx_details() {
        // hyperlinks, a heading by style name in another language, a numbered list by numbering format, a field link,
        // a table with a nested table, a picture, a page break, tabs, and a text box read once
        let doc = r#"<?xml version="1.0" encoding="UTF-8"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"><w:body>
<w:p><w:pPr><w:pStyle w:val="Ttulo1"/></w:pPr><w:r><w:t>Título</w:t></w:r></w:p>
<w:p><w:r><w:rPr><w:b/></w:rPr><w:t xml:space="preserve">Bold </w:t></w:r><w:r><w:rPr><w:b w:val="0"/><w:i/></w:rPr><w:t>it</w:t></w:r><w:r><w:tab/><w:t>tab</w:t><w:br w:type="page"/></w:r><w:hyperlink r:id="rId9"><w:r><w:t>site</w:t></w:r></w:hyperlink></w:p>
<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="7"/></w:numPr></w:pPr><w:r><w:t>first</w:t></w:r></w:p>
<w:p><w:pPr><w:numPr><w:ilvl w:val="1"/><w:numId w:val="7"/></w:numPr></w:pPr><w:r><w:t>sub</w:t></w:r></w:p>
<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="7"/></w:numPr></w:pPr><w:r><w:t>second</w:t></w:r></w:p>
<w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> HYPERLINK "https://field.example/" </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>field link</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r><w:r><w:drawing><pic:pic xmlns:pic="x"/></w:drawing></w:r></w:p>
<w:p><w:r><mc:AlternateContent><mc:Choice Requires="wps"><w:drawing><w:txbxContent><w:p><w:r><w:t>boxed</w:t></w:r></w:p></w:txbxContent></w:drawing></mc:Choice><mc:Fallback><w:pict><w:txbxContent><w:p><w:r><w:t>boxed</w:t></w:r></w:p></w:txbxContent></w:pict></mc:Fallback></mc:AlternateContent></w:r></w:p>
<w:tbl><w:tr><w:tc><w:p><w:r><w:t>H1</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>H2</w:t></w:r></w:p></w:tc></w:tr>
<w:tr><w:tc><w:p><w:r><w:t>a</w:t></w:r></w:p><w:p><w:r><w:t>b</w:t></w:r></w:p></w:tc><w:tc><w:tbl><w:tr><w:tc><w:p><w:r><w:t>in</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>ner</w:t></w:r></w:p></w:tc></w:tr></w:tbl><w:p/></w:tc></w:tr></w:tbl>
<w:p><w:r><w:t>A &amp; B</w:t></w:r><w:del><w:r><w:delText>gone</w:delText></w:r></w:del></w:p>
</w:body></w:document>"#;
        let styles = r#"<w:styles xmlns:w="w"><w:style w:type="paragraph" w:styleId="Ttulo1"><w:name w:val="heading 1"/></w:style></w:styles>"#;
        let numbering = r#"<w:numbering xmlns:w="w"><w:abstractNum w:abstractNumId="3"><w:lvl w:ilvl="0"><w:numFmt w:val="decimal"/></w:lvl><w:lvl w:ilvl="1"><w:numFmt w:val="bullet"/></w:lvl></w:abstractNum><w:num w:numId="7"><w:abstractNumId w:val="3"/></w:num></w:numbering>"#;
        let rels = r#"<Relationships xmlns="x"><Relationship Id="rId9" Type="hyperlink" Target="https://site.example/" TargetMode="External"/></Relationships>"#;
        let bytes = docx_of(&[("word/document.xml", doc), ("word/styles.xml", styles), ("word/numbering.xml", numbering), ("word/_rels/document.xml.rels", rels)]);
        let cancel = AtomicBool::new(false);
        let mut prog = |_p: f32| {};
        let mut ctx = Ctx { progress: &mut prog, cancel: &cancel, ffmpeg: None };
        let (blocks, pictures) = read_docx(&bytes, &mut ctx).unwrap();
        assert!(pictures);
        assert_eq!(blocks[0], Block::Heading(1, vec![t("Título")]));
        assert_eq!(
            blocks[1],
            Block::Para(vec![
                Inline::Bold(vec![t("Bold ")]),
                Inline::Italic(vec![t("it")]),
                t("\ttab"),
                Inline::Link("https://site.example/".into(), vec![t("site")])
            ])
        );
        assert_eq!(
            blocks[2],
            Block::List {
                ordered: true,
                start: 1,
                items: vec![
                    vec![Block::Para(vec![t("first")]), Block::List { ordered: false, start: 1, items: vec![vec![Block::Para(vec![t("sub")])]] }],
                    vec![Block::Para(vec![t("second")])]
                ]
            }
        );
        assert_eq!(blocks[3], Block::Para(vec![Inline::Link("https://field.example/".into(), vec![t("field link")])]));
        assert_eq!(blocks[4], Block::Para(vec![t("boxed")]));
        assert_eq!(
            blocks[5],
            Block::Table(vec![vec![vec![t("H1")], vec![t("H2")]], vec![vec![t("a"), Inline::Break, t("b")], vec![t("in"), t(" | "), t("ner")]]])
        );
        assert_eq!(blocks[6], Block::Para(vec![t("A & B")]));
        assert_eq!(blocks.len(), 7);
        assert!(read_docx(b"not a zip", &mut ctx).unwrap_err().starts_with("bad_input"));
    }

    fn docx_of(parts: &[(&str, &str)]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (n, c) in parts {
            zip.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(c.as_bytes()).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    #[test]
    fn word_lists_by_definition() {
        // LibreOffice starts a list with a numbering of its own (restarting the definition) and goes on with the shared
        // one: that is one list; a restart later is a new one
        let item = |text: &str, num: u32| format!("<w:p><w:pPr><w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"{num}\"/></w:numPr></w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>");
        let doc = format!("<w:document xmlns:w=\"w\"><w:body>{}{}{}{}</w:body></w:document>", item("a", 5), item("b", 2), item("c", 6), item("d", 2));
        let numbering = r#"<w:numbering xmlns:w="w"><w:abstractNum w:abstractNumId="2"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/></w:lvl></w:abstractNum><w:num w:numId="2"><w:abstractNumId w:val="2"/></w:num><w:num w:numId="5"><w:abstractNumId w:val="2"/><w:lvlOverride w:ilvl="0"><w:startOverride w:val="1"/></w:lvlOverride></w:num><w:num w:numId="6"><w:abstractNumId w:val="2"/><w:lvlOverride w:ilvl="0"><w:startOverride w:val="4"/></w:lvlOverride></w:num></w:numbering>"#;
        let bytes = docx_of(&[("word/document.xml", &doc), ("word/numbering.xml", numbering)]);
        let cancel = AtomicBool::new(false);
        let mut prog = |_p: f32| {};
        let mut ctx = Ctx { progress: &mut prog, cancel: &cancel, ffmpeg: None };
        let (blocks, _) = read_docx(&bytes, &mut ctx).unwrap();
        let p = |s: &str| vec![Block::Para(vec![t(s)])];
        assert_eq!(
            blocks,
            vec![Block::List { ordered: true, start: 1, items: vec![p("a"), p("b")] }, Block::List { ordered: true, start: 4, items: vec![p("c"), p("d")] }]
        );
        assert_eq!(to_markdown(&blocks), "1. a\n2. b\n\n<!-- -->\n\n4. c\n5. d\n");
    }

    #[test]
    fn markdown_to_html_page() {
        let d = tempfile::tempdir().unwrap();
        let md = d.path().join("readme.md");
        std::fs::write(&md, "Intro\n\n## Café & tea\n\n- [x] done\n- [ ] todo\n\nNote[^1].\n\n[^1]: A footnote.\n").unwrap();
        let (_, html) = run(&md, "html", Options { encoding: Some("windows-1252".into()), ..Default::default() }).unwrap();
        // in Windows-1252, and saying so
        assert!(std::str::from_utf8(&html).is_err());
        let page = text(&html);
        assert!(page.starts_with("<!DOCTYPE html>\n<html>\n<head>\n<meta charset=\"windows-1252\">"));
        assert!(page.contains("<title>Café &amp; tea</title>"));
        assert!(page.contains("max-width: 760px"));
        assert!(page.contains("<input disabled=\"\" type=\"checkbox\" checked=\"\"/>"));
        assert!(page.contains("footnote"));
        // HTML → HTML changes the encoding (and the page says it)
        let (_, again) = run(&d.path().join("readme-from-md.html"), "html", Options::default()).unwrap();
        let again = String::from_utf8(again).unwrap();
        assert!(again.contains("<meta charset=\"utf-8\">") && again.contains("Café"));
        // and HTML → Markdown keeps the task list
        let (_, back) = run(&d.path().join("readme-from-md.html"), "md", Options::default()).unwrap();
        let back = text(&back);
        assert!(back.contains("## Café & tea\n\n- \\[x\\] done\n- \\[ \\] todo"), "{back}");
    }

    #[test]
    fn text_documents() {
        let d = tempfile::tempdir().unwrap();
        let txt = d.path().join("letter.txt");
        std::fs::write(&txt, b"Dear Ana,\r\nhello <you> & *all*.\r\n\r\n\r\nBye\r\n").unwrap();
        let (_, html) = run(&txt, "html", Options::default()).unwrap();
        let html = text(&html);
        assert!(html.contains("<title>letter</title>"));
        assert!(html.contains("<p>Dear Ana,<br>\nhello &lt;you&gt; &amp; *all*.</p>\n<p>Bye</p>"));
        let (_, md) = run(&txt, "md", Options::default()).unwrap();
        assert_eq!(text(&md), "Dear Ana,\nhello <you> & *all*.\n\n\nBye\n");
        // the same format: re-encoded only
        let (_, again) = run(&txt, "txt", Options { encoding: Some("utf-16le".into()), line_ends: Some("crlf".into()), ..Default::default() }).unwrap();
        assert!(again.starts_with(&[0xFF, 0xFE, b'D', 0]));
        assert_eq!(text(&again), "Dear Ana,\r\nhello <you> & *all*.\r\n\r\n\r\nBye\r\n");
        let (o, docx) = run(&txt, "docx", Options::default()).unwrap();
        assert!(o.note.is_none() && docx.starts_with(b"PK"));
        let (o, back) = run(&o.output, "txt", Options::default()).unwrap();
        assert!(o.note.is_none());
        assert_eq!(text(&back), "Dear Ana,\nhello <you> & *all*.\n\nBye\n");
        // docx → docx is a rewrite
        let (o, _) = run(&d.path().join("letter-from-txt.docx"), "docx", Options::default()).unwrap();
        assert_eq!(o.note.as_deref(), Some("The document was rewritten with simple formatting"));
    }

    #[test]
    fn tolerant_html() {
        // broken markup never fails
        for junk in ["<", "<<p>>", "</div></div>", "<a href='x>text", "<p><b><i>deep", "&#99999999; &bogus; & &amp", "<table><td>cell", "<!-- open"] {
            let (b, _) = html_to_blocks(junk);
            let _ = to_markdown(&b);
            let _ = to_docx(&b, "x").unwrap();
        }
        let empty = vec![Block::Table(vec![]), Block::List { ordered: false, start: 1, items: vec![vec![]] }, Block::Quote(vec![]), Block::Para(vec![])];
        let _ = (to_markdown(&empty), to_text(&empty), to_html(&empty), to_docx(&empty, "").unwrap());
        let (b, _) = html_to_blocks("<SCRIPT>document.write('<p>x</p>')</Script ><p>shown</p>");
        assert_eq!(b, vec![Block::Para(vec![t("shown")])]);
        let deep = "<div>".repeat(5000) + "deep" + &"</div>".repeat(5000);
        let (b, _) = html_to_blocks(&deep);
        assert_eq!(to_text(&b), "deep\n");
        assert_eq!(decode_entities("&#99999999; &bogus; & &amp; &#x263a;"), "\u{fffd} &bogus; & & ☺");
    }
}

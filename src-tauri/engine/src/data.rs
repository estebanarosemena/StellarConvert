//! Tables and structured data. Everything read becomes one of two things:
//! - a TABLE (a header and rows of cells): CSV, TSV and spreadsheets (Excel, OpenDocument);
//! - a TREE (a JSON value): JSON, JSON Lines, YAML, TOML and XML.
//!
//! and every output is written from one of them, turning one into the other when needed:
//! - table → tree: a list of objects keyed by the header. Cells read from text (CSV, TSV) get a type only when it is
//!   certain: "42" and "-3.5" become numbers only when writing the number back gives the very same text ("007",
//!   "1.50", "1e3" and "+1" stay text), and only up to 15 digits (more can't be kept exactly by Excel or JavaScript);
//!   "true"/"false" (any of true, TRUE, True) become booleans; an empty cell becomes null. Spreadsheet cells keep the
//!   type the spreadsheet gave them.
//! - tree → table: a list of objects (or an object holding one such list, or a single object: one row). Nested
//!   objects become columns with dotted names ("address.city"), lists inside a record become their JSON text, and the
//!   columns are every key met, in the order first met.

use crate::{catalog, util, Ctx, Options, Outcome, Request, Result};
use serde_json::{Map, Number, Value};
use std::io::Cursor;
use std::path::Path;

/// One cell of a table.
#[derive(Debug, Clone, PartialEq)]
pub enum Cell {
    Empty,
    Text(String),
    Int(i64),
    Float(f64),
    Bool(bool),
    /// an ISO 8601 date, time, or both ("2024-03-01", "13:45:00", "2024-03-01T13:45:00")
    Date(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Table {
    pub header: Vec<String>,
    pub rows: Vec<Vec<Cell>>,
    /// the cells are text as written in the file (CSV, TSV, XML), so their types are guessed (see `infer`)
    pub raw: bool,
}

enum Data {
    Table(Table),
    Tree(Value),
}

pub fn convert(req: &Request, to: &str, ctx: &mut Ctx) -> Result<Outcome> {
    let input = &req.inputs[0];
    let from = catalog::format_of(input).map(|f| f.id).ok_or("unsupported")?;
    let ext = input.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    let mut notes: Vec<String> = Vec::new();
    let bytes = util::read(input)?;
    ctx.check()?;
    let data = match from {
        "csv" | "tsv" => {
            let text = util::decode_text(&bytes);
            drop(bytes);
            let forced = if from == "tsv" { Some(b'\t') } else { None };
            let fallback = if matches!(to, "csv" | "tsv") { None } else { delimiter(&req.opts) };
            Data::Table(read_csv(&text, forced, fallback, ctx)?)
        }
        "xlsx" | "ods" => Data::Table(read_sheet(bytes, &ext, &req.opts, ctx, &mut notes)?),
        _ => {
            let text = util::decode_text(&bytes);
            drop(bytes);
            Data::Tree(match from {
                "json" => serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| format!("bad_input: {e}"))?,
                "jsonl" => read_jsonl(&text, ctx)?,
                "yaml" => read_yaml(&text, &mut notes)?,
                "toml" => read_toml(&text)?,
                "xml" => read_xml(&text)?,
                _ => return Err("unsupported".into()),
            })
        }
    };
    ctx.report(0.5);
    ctx.check()?;
    let raw_tree = from == "xml";
    let text_opts = Options { encoding: None, ..req.opts.clone() };
    let out: Vec<u8> = match to {
        "csv" | "tsv" => {
            let t = into_table(data, raw_tree, &mut notes)?;
            let d = if to == "tsv" { b'\t' } else { delimiter(&req.opts).unwrap_or(b',') };
            write_csv(&t, d, to == "csv", &req.opts)?
        }
        "xlsx" => {
            let t = into_table(data, raw_tree, &mut notes)?;
            let name = input.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            write_xlsx(&t, &sheet_name(&name), ctx, &mut notes)?
        }
        "json" | "jsonl" | "yaml" | "toml" | "xml" => {
            let v = into_tree(data);
            ctx.check()?;
            let pretty = req.opts.pretty != Some(false);
            let text = match to {
                "json" => {
                    let s = if pretty { serde_json::to_string_pretty(&v) } else { serde_json::to_string(&v) };
                    s.map_err(|e| util::err("write", e))? + "\n"
                }
                "jsonl" => write_jsonl(&v)?,
                "yaml" => serde_yaml::to_string(&v).map_err(|e| util::err("write", e))?,
                "toml" => write_toml(&v, &mut notes)?,
                _ => write_xml(&v, pretty),
            };
            // these formats are UTF-8 by definition: only the line ends are the person's choice
            util::encode_text(&text, &text_opts)
        }
        _ => return Err("unsupported".into()),
    };
    ctx.report(0.9);
    ctx.check()?;
    let bytes = util::write_bytes(&req.output, &out)?;
    let note = if notes.is_empty() { None } else { Some(notes.join("\n")) };
    Ok(Outcome { output: req.output.clone(), bytes, note })
}

/// The separator the person chose: ",", ";", "|", a tab ("\t", "tab"), or any single ASCII character.
fn delimiter(opts: &Options) -> Option<u8> {
    let d = opts.delimiter.as_deref()?;
    match d {
        "\t" | "\\t" | "tab" | "TAB" => Some(b'\t'),
        _ if d.len() == 1 && d.is_ascii() && d != "\"" && d != "\n" && d != "\r" => Some(d.as_bytes()[0]),
        _ => None,
    }
}

// ---------------------------------------------------------------------------------------------------------------
// tables: CSV, TSV, spreadsheets

/// The separator of a CSV file, guessed from its first lines: the one among , ; tab | that splits them into the same
/// number (at least two) of columns most consistently, and into the most columns when several do.
pub fn sniff(text: &str) -> Option<u8> {
    let mut end = text.len().min(64 * 1024);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let mut sample = &text[..end];
    if end < text.len() {
        if let Some(nl) = sample.rfind('\n') {
            sample = &sample[..nl];
        }
    }
    let mut best: Option<(f64, usize, u8)> = None;
    for d in *b",;\t|" {
        let mut rdr = csv::ReaderBuilder::new().delimiter(d).has_headers(false).flexible(true).from_reader(sample.as_bytes());
        let counts: Vec<usize> = rdr.records().take(30).filter_map(|r| r.ok()).map(|r| r.len()).collect();
        let Some(&first) = counts.first() else { continue };
        if first < 2 {
            continue;
        }
        let same = counts.iter().filter(|&&c| c == first).count() as f64 / counts.len() as f64;
        if best.is_none_or(|(s, n, _)| same > s + 1e-9 || ((same - s).abs() < 1e-9 && first > n)) {
            best = Some((same, first, d));
        }
    }
    best.map(|b| b.2)
}

/// A CSV or TSV file as a table: the first row is the header. `forced`: the separator to use (TSV); `fallback`: the
/// one to use when guessing finds none.
fn read_csv(text: &str, forced: Option<u8>, fallback: Option<u8>, ctx: &mut Ctx) -> Result<Table> {
    let mut text = text.trim_start_matches('\u{feff}');
    // Excel's own hint on the first line: "sep=;"
    let mut hinted = None;
    if let Some(first) = text.lines().next() {
        let f = first.trim_end_matches('\r');
        if f.len() == 5 && f.to_ascii_lowercase().starts_with("sep=") {
            hinted = Some(f.as_bytes()[4]);
            text = text[first.len()..].trim_start_matches(['\r', '\n']);
        }
    }
    let d = forced.or(hinted).or_else(|| sniff(text)).or(fallback).unwrap_or(b',');
    let mut rdr = csv::ReaderBuilder::new().delimiter(d).has_headers(false).flexible(true).from_reader(text.as_bytes());
    let total = text.len().max(1) as f32;
    let mut header: Vec<String> = Vec::new();
    let mut rows: Vec<Vec<Cell>> = Vec::new();
    let mut record = csv::StringRecord::new();
    let mut n = 0usize;
    loop {
        match rdr.read_record(&mut record) {
            Ok(true) => {}
            Ok(false) => break,
            Err(e) => return Err(format!("bad_input: {e}")),
        }
        if n == 0 {
            header = record.iter().map(str::to_string).collect();
        } else {
            rows.push(record.iter().map(|s| if s.is_empty() { Cell::Empty } else { Cell::Text(s.to_string()) }).collect());
        }
        n += 1;
        if n % 4096 == 0 {
            ctx.check()?;
            ctx.report(0.45 * record.position().map(|p| p.byte() as f32).unwrap_or(0.0) / total);
        }
    }
    if n == 0 {
        return Err("bad_input: the file is empty".into());
    }
    let mut t = Table { header, rows, raw: true };
    square(&mut t);
    Ok(t)
}

/// Every row as long as the header: short rows get empty cells, and a row longer than the header adds columns.
fn square(t: &mut Table) {
    let width = t.rows.iter().map(Vec::len).max().unwrap_or(0).max(t.header.len());
    while t.header.len() < width {
        t.header.push(String::new());
    }
    for (i, h) in t.header.iter_mut().enumerate() {
        if h.trim().is_empty() {
            *h = format!("column {}", i + 1);
        }
    }
    for r in &mut t.rows {
        r.resize(width, Cell::Empty);
    }
    // empty rows at the end (a spreadsheet's formatted but empty cells)
    while t.rows.last().is_some_and(|r| r.iter().all(|c| *c == Cell::Empty)) {
        t.rows.pop();
    }
}

/// A workbook's sheet (the one in Options.sheet, or the first) as a table: its first row is the header.
fn read_sheet(bytes: Vec<u8>, ext: &str, opts: &Options, ctx: &mut Ctx, notes: &mut Vec<String>) -> Result<Table> {
    use calamine::{open_workbook_from_rs, Reader, Sheets};
    // the kind from the bytes, not the name (an old .xls saved as .xlsx is common): Excel 97-2003 files are OLE
    // containers; the rest are ZIPs, an OpenDocument one starting with its "mimetype" entry
    let ole = bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]);
    let ods = ext == "ods" || bytes.get(..100).is_some_and(|b| b.windows(11).any(|w| w == b"opendocumen"));
    let cur = Cursor::new(bytes);
    let opened: std::result::Result<Sheets<Cursor<Vec<u8>>>, String> = if ole {
        open_workbook_from_rs(cur).map(Sheets::Xls).map_err(|e| e.to_string())
    } else if ods {
        open_workbook_from_rs(cur).map(Sheets::Ods).map_err(|e| e.to_string())
    } else if ext == "xlsb" {
        open_workbook_from_rs(cur).map(Sheets::Xlsb).map_err(|e| e.to_string())
    } else {
        open_workbook_from_rs(cur).map(Sheets::Xlsx).map_err(|e| e.to_string())
    };
    let mut wb = opened.map_err(|e| format!("bad_input: {e}"))?;
    let names = wb.sheet_names();
    let name = match opts.sheet.as_deref().filter(|s| !s.is_empty()) {
        Some(want) => names
            .iter()
            .find(|n| *n == want)
            .or_else(|| names.iter().find(|n| n.eq_ignore_ascii_case(want)))
            .cloned()
            .ok_or_else(|| format!("bad_input: there's no sheet named “{want}”"))?,
        None => names.first().cloned().ok_or("bad_input: this workbook has no sheets")?,
    };
    if names.len() > 1 {
        notes.push(format!("{} sheets: only “{name}” was converted", names.len()));
    }
    ctx.check()?;
    let range = wb.worksheet_range(&name).map_err(|e| format!("bad_input: {e}"))?;
    ctx.report(0.25);
    let height = range.height().max(1) as f32;
    let mut header = Vec::new();
    let mut rows = Vec::new();
    for (i, row) in range.rows().enumerate() {
        if i == 0 {
            header = row.iter().map(|c| cell_text(&from_calamine(c))).collect();
        } else {
            rows.push(row.iter().map(from_calamine).collect());
        }
        if i % 4096 == 4095 {
            ctx.check()?;
            ctx.report(0.25 + 0.2 * i as f32 / height);
        }
    }
    if header.is_empty() {
        return Err(format!("bad_input: the sheet “{name}” is empty"));
    }
    let mut t = Table { header, rows, raw: false };
    square(&mut t);
    Ok(t)
}

fn from_calamine(d: &calamine::Data) -> Cell {
    use calamine::Data as D;
    match d {
        D::Empty => Cell::Empty,
        D::Int(i) => Cell::Int(*i),
        D::Float(f) => number_cell(*f),
        D::String(s) if s.is_empty() => Cell::Empty,
        D::String(s) => Cell::Text(s.clone()),
        D::Bool(b) => Cell::Bool(*b),
        D::DateTime(dt) if dt.is_duration() => {
            let secs = (dt.as_f64() * 86_400.0).round() as i64;
            let sign = if secs < 0 { "-" } else { "" };
            let s = secs.abs();
            Cell::Text(format!("{sign}{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60))
        }
        D::DateTime(dt) => {
            let (y, mo, da, h, mi, s, _ms) = dt.to_ymd_hms_milli();
            let v = dt.as_f64();
            Cell::Date(if (0.0..1.0).contains(&v) {
                format!("{h:02}:{mi:02}:{s:02}")
            } else if h == 0 && mi == 0 && s == 0 {
                format!("{y:04}-{mo:02}-{da:02}")
            } else {
                format!("{y:04}-{mo:02}-{da:02}T{h:02}:{mi:02}:{s:02}")
            })
        }
        D::DateTimeIso(s) => Cell::Date(s.clone()),
        D::DurationIso(s) => Cell::Text(s.clone()),
        D::Error(e) => Cell::Text(e.to_string()),
    }
}

/// A float that is a whole number (as spreadsheets store every number) is an integer.
fn number_cell(f: f64) -> Cell {
    if f.is_finite() && f.fract() == 0.0 && f.abs() < 1e15 {
        Cell::Int(f as i64)
    } else {
        Cell::Float(f)
    }
}

fn fmt_float(f: f64) -> String {
    if f.is_finite() && f.fract() == 0.0 && f.abs() < 1e15 {
        format!("{}", f as i64)
    } else {
        format!("{f}")
    }
}

/// The type of a cell read from text, only when it is certain (see the top of this file).
pub fn infer(s: &str) -> Cell {
    match s {
        "" => return Cell::Empty,
        "true" | "TRUE" | "True" => return Cell::Bool(true),
        "false" | "FALSE" | "False" => return Cell::Bool(false),
        _ => {}
    }
    let digits = s.bytes().filter(u8::is_ascii_digit).count();
    let first = s.as_bytes()[0];
    if digits > 0 && digits <= 15 && (first.is_ascii_digit() || first == b'-') {
        if let Ok(i) = s.parse::<i64>() {
            if i.to_string() == s {
                return Cell::Int(i);
            }
        } else if let Ok(f) = s.parse::<f64>() {
            if f.is_finite() && s.contains('.') && fmt_float(f) == s {
                return Cell::Float(f);
            }
        }
    }
    if is_iso_datetime(s) {
        return Cell::Date(s.to_string());
    }
    Cell::Text(s.to_string())
}

/// "2024-03-01", "2024-03-01T13:45", "2024-03-01 13:45:30" (what a spreadsheet can take as a date).
fn is_iso_datetime(s: &str) -> bool {
    let b = s.as_bytes();
    let digits = |r: std::ops::Range<usize>| r.clone().all(|i| b.get(i).is_some_and(u8::is_ascii_digit));
    let date = b.len() >= 10 && digits(0..4) && b[4] == b'-' && digits(5..7) && b[7] == b'-' && digits(8..10);
    if !date {
        return false;
    }
    let (mo, d) = ((b[5] - b'0') * 10 + b[6] - b'0', (b[8] - b'0') * 10 + b[9] - b'0');
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) {
        return false;
    }
    match b.len() {
        10 => true,
        16 | 19 => {
            (b[10] == b'T' || b[10] == b' ')
                && digits(11..13)
                && b[13] == b':'
                && digits(14..16)
                && (b.len() == 16 || (b[16] == b':' && digits(17..19)))
        }
        _ => false,
    }
}

/// A cell as CSV text.
fn cell_text(c: &Cell) -> String {
    match c {
        Cell::Empty => String::new(),
        Cell::Text(s) | Cell::Date(s) => s.clone(),
        Cell::Int(i) => i.to_string(),
        Cell::Float(f) => fmt_float(*f),
        Cell::Bool(b) => b.to_string(),
    }
}

/// A cell with its type: guessed for text read from a file, as it is otherwise.
fn typed(c: &Cell, raw: bool) -> Cell {
    match c {
        Cell::Text(s) if raw => infer(s),
        other => other.clone(),
    }
}

fn write_csv(t: &Table, d: u8, bom: bool, opts: &Options) -> Result<Vec<u8>> {
    let mut w = csv::WriterBuilder::new().delimiter(d).terminator(csv::Terminator::Any(b'\n')).from_writer(Vec::new());
    w.write_record(&t.header).map_err(|e| util::err("write", e))?;
    for row in &t.rows {
        w.write_record(row.iter().map(cell_text)).map_err(|e| util::err("write", e))?;
    }
    let bytes = w.into_inner().map_err(|e| util::err("write", e.error()))?;
    let text = String::from_utf8_lossy(&bytes);
    let mut o = opts.clone();
    // a BOM is how Excel knows a CSV is UTF-8 (without it, accents come out wrong)
    if bom && o.encoding.as_deref().is_none_or(|e| e.is_empty()) {
        o.encoding = Some("utf-8-bom".into());
    }
    Ok(util::encode_text(&text, &o))
}

/// A sheet name Excel accepts: at most 31 characters, none of []:*?/\ , not empty.
fn sheet_name(stem: &str) -> String {
    let s: String = stem.chars().filter(|c| !"[]:*?/\\".contains(*c)).take(31).collect();
    let s = s.trim().trim_matches('\'').to_string();
    if s.is_empty() || s.eq_ignore_ascii_case("history") {
        "Sheet1".into()
    } else {
        s
    }
}

const XLSX_MAX_ROWS: usize = 1_048_576;
const XLSX_MAX_COLS: usize = 16_384;
const XLSX_MAX_TEXT: usize = 32_767;

/// The table as an Excel workbook: the header in bold and frozen at the top, numbers as numbers, dates as dates, and
/// columns as wide as their content (up to a point).
fn write_xlsx(t: &Table, name: &str, ctx: &mut Ctx, notes: &mut Vec<String>) -> Result<Vec<u8>> {
    use rust_xlsxwriter::{ExcelDateTime, Format, Workbook};
    if t.rows.len() + 1 > XLSX_MAX_ROWS {
        return Err(format!("bad_input: Excel holds at most {XLSX_MAX_ROWS} rows, and this table has {}", t.rows.len() + 1));
    }
    if t.header.len() > XLSX_MAX_COLS {
        return Err(format!("bad_input: Excel holds at most {XLSX_MAX_COLS} columns, and this table has {}", t.header.len()));
    }
    let werr = |e: rust_xlsxwriter::XlsxError| util::err("write", e);
    let mut wb = Workbook::new();
    let ws = wb.add_worksheet();
    let _ = ws.set_name(name);
    let bold = Format::new().set_bold();
    let date_f = Format::new().set_num_format("yyyy-mm-dd");
    let datetime_f = Format::new().set_num_format("yyyy-mm-dd hh:mm:ss");
    let time_f = Format::new().set_num_format("hh:mm:ss");
    let mut widths: Vec<usize> = t.header.iter().map(|h| h.chars().count()).collect();
    let mut cut = 0usize;
    for (c, h) in t.header.iter().enumerate() {
        ws.write_string_with_format(0, c as u16, clip(h, &mut cut), &bold).map_err(werr)?;
    }
    let total = t.rows.len().max(1) as f32;
    for (r, row) in t.rows.iter().enumerate() {
        let xr = (r + 1) as u32;
        for (c, cell) in row.iter().enumerate() {
            let xc = c as u16;
            let shown = match typed(cell, t.raw) {
                Cell::Empty => continue,
                Cell::Int(i) if (i as f64).abs() < 1e15 => {
                    ws.write_number(xr, xc, i as f64).map_err(werr)?;
                    i.to_string().len()
                }
                Cell::Float(f) if f.is_finite() => {
                    ws.write_number(xr, xc, f).map_err(werr)?;
                    fmt_float(f).len().min(12)
                }
                Cell::Bool(b) => {
                    ws.write_boolean(xr, xc, b).map_err(werr)?;
                    5
                }
                Cell::Date(s) => match ExcelDateTime::parse_from_str(&s) {
                    Ok(dt) => {
                        let has_date = s.contains('-');
                        let has_time = s.contains(':');
                        let (f, w) = match (has_date, has_time) {
                            (true, true) => (&datetime_f, 19),
                            (true, false) => (&date_f, 10),
                            _ => (&time_f, 8),
                        };
                        ws.write_datetime_with_format(xr, xc, &dt, f).map_err(werr)?;
                        w
                    }
                    Err(_) => {
                        ws.write_string(xr, xc, clip(&s, &mut cut)).map_err(werr)?;
                        s.chars().count()
                    }
                },
                other => {
                    let s = cell_text(&other);
                    ws.write_string(xr, xc, clip(&s, &mut cut)).map_err(werr)?;
                    s.lines().map(|l| l.chars().count()).max().unwrap_or(0)
                }
            };
            if let Some(w) = widths.get_mut(c) {
                *w = (*w).max(shown);
            }
        }
        if r % 4096 == 4095 {
            ctx.check()?;
            ctx.report(0.5 + 0.35 * r as f32 / total);
        }
    }
    for (c, w) in widths.iter().enumerate() {
        ws.set_column_width(c as u16, ((*w).max(6) + 2).min(60) as f64).map_err(werr)?;
    }
    ws.set_freeze_panes(1, 0).map_err(werr)?;
    if cut > 0 {
        notes.push(format!("{cut} cells held more than {XLSX_MAX_TEXT} characters, Excel's limit: they were cut"));
    }
    ctx.check()?;
    wb.save_to_buffer().map_err(werr)
}

/// Text cut to what an Excel cell holds.
fn clip<'a>(s: &'a str, cut: &mut usize) -> &'a str {
    if s.len() <= XLSX_MAX_TEXT {
        return s;
    }
    match s.char_indices().nth(XLSX_MAX_TEXT) {
        Some((i, _)) => {
            *cut += 1;
            &s[..i]
        }
        None => s,
    }
}

// ---------------------------------------------------------------------------------------------------------------
// table ↔ tree

fn into_tree(d: Data) -> Value {
    match d {
        Data::Tree(v) => v,
        Data::Table(t) => table_to_tree(&t),
    }
}

fn into_table(d: Data, raw_tree: bool, notes: &mut Vec<String>) -> Result<Table> {
    match d {
        Data::Table(t) => Ok(t),
        Data::Tree(v) => tree_to_table(v, raw_tree, notes),
    }
}

/// A list of objects keyed by the header (names made unique: a second "name" column becomes "name (2)").
pub fn table_to_tree(t: &Table) -> Value {
    let keys = unique(&t.header);
    Value::Array(
        t.rows
            .iter()
            .map(|row| {
                let mut m = Map::new();
                for (k, c) in keys.iter().zip(row) {
                    m.insert(k.clone(), cell_json(&typed(c, t.raw)));
                }
                Value::Object(m)
            })
            .collect(),
    )
}

fn unique(names: &[String]) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    names
        .iter()
        .map(|n| {
            let mut k = n.clone();
            let mut i = 2;
            while !seen.insert(k.clone()) {
                k = format!("{n} ({i})");
                i += 1;
            }
            k
        })
        .collect()
}

fn cell_json(c: &Cell) -> Value {
    match c {
        Cell::Empty => Value::Null,
        Cell::Text(s) | Cell::Date(s) => Value::String(s.clone()),
        Cell::Int(i) => Value::Number((*i).into()),
        Cell::Float(f) => Number::from_f64(*f).map(Value::Number).unwrap_or(Value::Null),
        Cell::Bool(b) => Value::Bool(*b),
    }
}

/// The records in a tree: the tree itself when it is a list; the one list of objects an object holds (looking through
/// objects that wrap it, like XML's root, a few levels deep); or a single object as one record.
fn find_records(v: Value, notes: &mut Vec<String>) -> Result<Vec<Value>> {
    fn is_records(v: &Value) -> bool {
        matches!(v, Value::Array(a) if a.iter().any(Value::is_object))
    }
    fn path_to_list(m: &Map<String, Value>, depth: usize) -> Option<Vec<String>> {
        let lists: Vec<&String> = m.iter().filter(|(_, v)| is_records(v)).map(|(k, _)| k).collect();
        if lists.len() == 1 {
            return Some(vec![lists[0].clone()]);
        }
        if lists.is_empty() && depth < 4 {
            // one object inside (and nothing else but attributes): look in it
            let objs: Vec<(&String, &Value)> = m.iter().filter(|(k, _)| !k.starts_with('@')).collect();
            if let [(k, Value::Object(inner))] = objs.as_slice() {
                let mut p = path_to_list(inner, depth + 1)?;
                p.insert(0, (*k).clone());
                return Some(p);
            }
        }
        None
    }
    match v {
        Value::Array(a) => Ok(a),
        Value::Object(m) => match path_to_list(&m, 0) {
            Some(path) => {
                let mut cur = Value::Object(m);
                let mut others = 0;
                for k in &path {
                    let Value::Object(mut o) = cur else { unreachable!("the path goes through objects") };
                    others += o.keys().filter(|x| *x != k).count();
                    cur = o.remove(k).unwrap_or(Value::Null);
                }
                if others > 0 {
                    notes.push(format!("Only the list “{}” was converted", path.join(".")));
                }
                match cur {
                    Value::Array(a) => Ok(a),
                    other => Ok(vec![other]),
                }
            }
            None => Ok(vec![Value::Object(m)]),
        },
        _ => Err("bad_input: this data isn't a list of records, so it can't become a table".into()),
    }
}

/// A tree as a table (see the top of this file). `raw`: its values are text to type (XML).
pub fn tree_to_table(v: Value, raw: bool, notes: &mut Vec<String>) -> Result<Table> {
    let records = find_records(v, notes)?;
    if records.is_empty() {
        return Err("bad_input: there are no records in this data".into());
    }
    // a grid (a list of lists): the first row is the header when it is all text
    if records.iter().all(Value::is_array) {
        let mut rows: Vec<Vec<Cell>> = records
            .iter()
            .map(|r| r.as_array().map(|a| a.iter().map(scalar_cell).collect()).unwrap_or_default())
            .collect();
        let header = if rows[0].iter().all(|c| matches!(c, Cell::Text(_))) {
            rows.remove(0).iter().map(cell_text).collect()
        } else {
            Vec::new()
        };
        let mut t = Table { header, rows, raw };
        square(&mut t);
        return Ok(t);
    }
    let mut header: Vec<String> = Vec::new();
    let mut index: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut rows = Vec::with_capacity(records.len());
    for rec in &records {
        let mut flat = Vec::new();
        match rec {
            Value::Object(m) => flatten("", m, &mut flat),
            other => flat.push(("value".to_string(), scalar_cell(other))),
        }
        let mut row = vec![Cell::Empty; header.len()];
        for (k, c) in flat {
            let i = *index.entry(k.clone()).or_insert_with(|| {
                header.push(k);
                header.len() - 1
            });
            if row.len() <= i {
                row.resize(i + 1, Cell::Empty);
            }
            row[i] = c;
        }
        rows.push(row);
    }
    let mut t = Table { header, rows, raw };
    square(&mut t);
    Ok(t)
}

fn flatten(prefix: &str, m: &Map<String, Value>, out: &mut Vec<(String, Cell)>) {
    for (k, v) in m {
        let key = if prefix.is_empty() { k.clone() } else { format!("{prefix}.{k}") };
        match v {
            Value::Object(inner) if !inner.is_empty() => flatten(&key, inner, out),
            other => out.push((key, scalar_cell(other))),
        }
    }
}

fn scalar_cell(v: &Value) -> Cell {
    match v {
        Value::Null => Cell::Empty,
        Value::Bool(b) => Cell::Bool(*b),
        Value::Number(n) => match n.as_i64() {
            Some(i) => Cell::Int(i),
            None => Cell::Float(n.as_f64().unwrap_or(f64::NAN)),
        },
        Value::String(s) if s.is_empty() => Cell::Empty,
        Value::String(s) => Cell::Text(s.clone()),
        Value::Object(m) if m.is_empty() => Cell::Empty,
        other => Cell::Text(other.to_string()),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// trees: JSON Lines, YAML, TOML, XML

/// JSON Lines: one value per line (blank lines skipped), read as a list.
fn read_jsonl(text: &str, ctx: &mut Ctx) -> Result<Value> {
    let mut items = Vec::new();
    for (n, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        items.push(serde_json::from_str(line).map_err(|e| format!("bad_input: line {}: {e}", n + 1))?);
        if n % 4096 == 4095 {
            ctx.check()?;
        }
    }
    Ok(Value::Array(items))
}

fn write_jsonl(v: &Value) -> Result<String> {
    let mut out = String::new();
    let items: Vec<&Value> = match v {
        Value::Array(a) => a.iter().collect(),
        other => vec![other],
    };
    for it in items {
        out.push_str(&serde_json::to_string(it).map_err(|e| util::err("write", e))?);
        out.push('\n');
    }
    Ok(out)
}

/// YAML, every document of it (several become a list). Keys that aren't text (numbers, booleans) become text, as
/// JSON needs; merge keys (<<) are applied.
fn read_yaml(text: &str, notes: &mut Vec<String>) -> Result<Value> {
    use serde::Deserialize;
    let mut docs = Vec::new();
    for doc in serde_yaml::Deserializer::from_str(text.trim_start_matches('\u{feff}')) {
        let mut y = serde_yaml::Value::deserialize(doc).map_err(|e| format!("bad_input: {e}"))?;
        let _ = y.apply_merge();
        docs.push(yaml_json(y));
    }
    match docs.len() {
        0 => Err("bad_input: the file is empty".into()),
        1 => Ok(docs.pop().unwrap_or(Value::Null)),
        n => {
            notes.push(format!("{n} YAML documents became one list"));
            Ok(Value::Array(docs))
        }
    }
}

fn yaml_json(y: serde_yaml::Value) -> Value {
    use serde_yaml::Value as Y;
    match y {
        Y::Null => Value::Null,
        Y::Bool(b) => Value::Bool(b),
        Y::Number(n) => {
            if let Some(i) = n.as_i64() {
                Value::Number(i.into())
            } else if let Some(u) = n.as_u64() {
                Value::Number(u.into())
            } else {
                let f = n.as_f64().unwrap_or(f64::NAN);
                Number::from_f64(f).map(Value::Number).unwrap_or_else(|| Value::String(n.to_string()))
            }
        }
        Y::String(s) => Value::String(s),
        Y::Sequence(s) => Value::Array(s.into_iter().map(yaml_json).collect()),
        Y::Mapping(m) => {
            let mut out = Map::new();
            for (k, v) in m {
                let key = match yaml_json(k) {
                    Value::String(s) => s,
                    Value::Null => "null".into(),
                    other => other.to_string(),
                };
                out.insert(key, yaml_json(v));
            }
            Value::Object(out)
        }
        Y::Tagged(t) => yaml_json(t.value),
    }
}

/// TOML: dates and times become ISO text.
fn read_toml(text: &str) -> Result<Value> {
    let t: toml::Table = toml::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| format!("bad_input: {}", e.message()))?;
    Ok(toml_json(toml::Value::Table(t)))
}

fn toml_json(v: toml::Value) -> Value {
    use toml::Value as T;
    match v {
        T::String(s) => Value::String(s),
        T::Integer(i) => Value::Number(i.into()),
        T::Float(f) => Number::from_f64(f).map(Value::Number).unwrap_or_else(|| Value::String(f.to_string())),
        T::Boolean(b) => Value::Bool(b),
        T::Datetime(d) => Value::String(d.to_string()),
        T::Array(a) => Value::Array(a.into_iter().map(toml_json).collect()),
        T::Table(t) => Value::Object(t.into_iter().map(|(k, v)| (k, toml_json(v))).collect()),
    }
}

/// TOML needs a table at the top (a list goes under "items"), and has no null (those keys are left out).
fn write_toml(v: &Value, notes: &mut Vec<String>) -> Result<String> {
    let mut dropped = 0usize;
    let root = match v {
        Value::Object(_) => v.clone(),
        other => {
            notes.push("TOML needs a table at the top: the data was put under “items”".into());
            let mut m = Map::new();
            m.insert("items".into(), other.clone());
            Value::Object(m)
        }
    };
    let Some(toml::Value::Table(t)) = json_toml(&root, &mut dropped) else {
        return Err("write: TOML".into());
    };
    if dropped > 0 {
        notes.push(format!("{dropped} empty values (null) were left out: TOML can't hold them"));
    }
    toml::to_string_pretty(&t).map_err(|e| util::err("write", e))
}

fn json_toml(v: &Value, dropped: &mut usize) -> Option<toml::Value> {
    use toml::Value as T;
    Some(match v {
        Value::Null => {
            *dropped += 1;
            return None;
        }
        Value::Bool(b) => T::Boolean(*b),
        Value::Number(n) => match n.as_i64() {
            Some(i) => T::Integer(i),
            None => T::Float(n.as_f64().unwrap_or(0.0)),
        },
        Value::String(s) => T::String(s.clone()),
        Value::Array(a) => T::Array(a.iter().filter_map(|x| json_toml(x, dropped)).collect()),
        Value::Object(m) => {
            let mut t = toml::Table::new();
            for (k, x) in m {
                if let Some(tv) = json_toml(x, dropped) {
                    t.insert(k.clone(), tv);
                }
            }
            T::Table(t)
        }
    })
}

/// XML as a tree, the usual way: an element is an object of its children (a child met again makes a list), its
/// attributes are "@name" keys, and its text is "#text" when it also has children or attributes (just the text
/// otherwise; an empty element is null). The result is { root name: root }. Values stay text.
pub fn read_xml(text: &str) -> Result<Value> {
    use quick_xml::events::Event;
    use quick_xml::XmlVersion;
    struct Frame {
        name: String,
        map: Map<String, Value>,
        text: String,
    }
    fn open(e: &quick_xml::events::BytesStart) -> Frame {
        let mut map = Map::new();
        for a in e.attributes().flatten() {
            let v = a.normalized_value(XmlVersion::Implicit1_0).map(|c| c.into_owned()).unwrap_or_default();
            map.insert(format!("@{}", a.key.as_ref() as &str), Value::String(v));
        }
        Frame { name: (e.name().as_ref() as &str).to_string(), map, text: String::new() }
    }
    fn close(f: Frame) -> (String, Value) {
        let text = f.text.trim();
        let mut map = f.map;
        let v = if map.is_empty() {
            if text.is_empty() {
                Value::Null
            } else {
                Value::String(text.to_string())
            }
        } else {
            if !text.is_empty() {
                map.insert("#text".into(), Value::String(text.to_string()));
            }
            Value::Object(map)
        };
        (f.name, v)
    }
    fn add(map: &mut Map<String, Value>, k: String, v: Value) {
        match map.get_mut(&k) {
            Some(Value::Array(a)) => a.push(v),
            Some(old) => {
                let first = old.take();
                *old = Value::Array(vec![first, v]);
            }
            None => {
                map.insert(k, v);
            }
        }
    }
    let mut reader = quick_xml::Reader::from_str(text.trim_start_matches('\u{feff}'));
    let mut stack: Vec<Frame> = Vec::new();
    let mut root: Option<(String, Value)> = None;
    let bad = |e: &dyn std::fmt::Display, pos: u64| format!("bad_input: {e} (at character {pos})");
    loop {
        let ev = reader.read_event().map_err(|e| bad(&e, reader.error_position()))?;
        let done = match ev {
            Event::Start(e) => {
                stack.push(open(&e));
                None
            }
            Event::Empty(e) => Some(close(open(&e))),
            Event::End(_) => stack.pop().map(close),
            Event::Text(t) => {
                if let Some(f) = stack.last_mut() {
                    f.text.push_str(&t.xml10_content());
                }
                None
            }
            Event::CData(t) => {
                if let Some(f) = stack.last_mut() {
                    f.text.push_str(&t.xml10_content());
                }
                None
            }
            Event::GeneralRef(r) => {
                if let Some(f) = stack.last_mut() {
                    match r.resolve_char_ref() {
                        Ok(Some(c)) => f.text.push(c),
                        _ => match quick_xml::escape::resolve_predefined_entity(&r) {
                            Some(s) => f.text.push_str(s),
                            None => {
                                f.text.push('&');
                                f.text.push_str(&r);
                                f.text.push(';');
                            }
                        },
                    }
                }
                None
            }
            Event::Eof => break,
            _ => None,
        };
        if let Some((k, v)) = done {
            match stack.last_mut() {
                Some(parent) => add(&mut parent.map, k, v),
                None if root.is_none() => root = Some((k, v)),
                None => return Err("bad_input: the XML has more than one root element".into()),
            }
        }
    }
    if !stack.is_empty() {
        return Err("bad_input: the XML ends before all its elements are closed".into());
    }
    let (k, v) = root.ok_or("bad_input: there is no XML element in this file")?;
    let mut m = Map::new();
    m.insert(k, v);
    Ok(Value::Object(m))
}

/// A tree as XML: an object with one key holding an object is the root element itself (what reading XML gives back),
/// anything else goes inside <root>. Lists repeat the element of their key (<item> when they have none), "@name" keys
/// are attributes, "#text" the element's text.
pub fn write_xml(v: &Value, pretty: bool) -> String {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    match v {
        Value::Object(m) if m.len() == 1 && m.iter().all(|(k, x)| !k.starts_with(['@', '#']) && !x.is_array()) => {
            for (k, x) in m {
                xml_elem(&mut out, k, x, 0, pretty);
            }
        }
        other => xml_elem(&mut out, "root", other, 0, pretty),
    }
    if !pretty {
        out.push('\n');
    }
    out
}

fn xml_elem(out: &mut String, name: &str, v: &Value, depth: usize, pretty: bool) {
    let name = xml_name(name);
    let pad = if pretty { "  ".repeat(depth) } else { String::new() };
    let nl = if pretty { "\n" } else { "" };
    out.push_str(&pad);
    out.push('<');
    out.push_str(&name);
    match v {
        Value::Null => out.push_str(&format!("/>{nl}")),
        Value::Array(items) => {
            if items.is_empty() {
                out.push_str(&format!("/>{nl}"));
                return;
            }
            out.push_str(&format!(">{nl}"));
            for it in items {
                xml_elem(out, "item", it, depth + 1, pretty);
            }
            out.push_str(&format!("{pad}</{name}>{nl}"));
        }
        Value::Object(m) => {
            let mut text = None;
            let mut children = Vec::new();
            for (k, x) in m {
                if let Some(attr) = k.strip_prefix('@').filter(|a| !a.is_empty() && !x.is_array() && !x.is_object()) {
                    out.push_str(&format!(" {}=\"{}\"", xml_name(attr), xml_escape(&scalar_text(x), true)));
                } else if k == "#text" && !x.is_array() && !x.is_object() {
                    text = Some(scalar_text(x));
                } else {
                    children.push((k, x));
                }
            }
            if children.is_empty() {
                match text {
                    Some(t) => out.push_str(&format!(">{}</{name}>{nl}", xml_escape(&t, false))),
                    None => out.push_str(&format!("/>{nl}")),
                }
                return;
            }
            out.push_str(&format!(">{nl}"));
            if let Some(t) = text {
                let inner = if pretty { "  ".repeat(depth + 1) } else { String::new() };
                out.push_str(&format!("{inner}{}{nl}", xml_escape(&t, false)));
            }
            for (k, x) in children {
                match x {
                    // a list under a key: the key's element, repeated
                    Value::Array(items) => {
                        for it in items {
                            xml_elem(out, k, it, depth + 1, pretty);
                        }
                    }
                    other => xml_elem(out, k, other, depth + 1, pretty),
                }
            }
            out.push_str(&format!("{pad}</{name}>{nl}"));
        }
        scalar => out.push_str(&format!(">{}</{name}>{nl}", xml_escape(&scalar_text(scalar), false))),
    }
}

fn scalar_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// A key as an element name: letters, digits, _ - . and : are kept, anything else becomes _, and a name that can't
/// start as it does (a digit, a hyphen) gets a _ in front.
fn xml_name(k: &str) -> String {
    let mut s: String = k.chars().map(|c| if c.is_alphanumeric() || "_-.:".contains(c) { c } else { '_' }).collect();
    if !s.chars().next().is_some_and(|c| c.is_alphabetic() || c == '_') {
        s.insert(0, '_');
    }
    s
}

/// Text in XML: & < > (and " in attributes) as entities; characters XML 1.0 can't hold at all are left out.
fn xml_escape(s: &str, attr: bool) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if attr => out.push_str("&quot;"),
            '\n' if attr => out.push_str("&#10;"),
            '\t' | '\n' | '\r' => out.push(c),
            c if (c as u32) < 0x20 || c == '\u{fffe}' || c == '\u{ffff}' => {}
            c => out.push(c),
        }
    }
    out
}

/// Reads any data file this module knows as a table (used by tests, and handy for a preview).
pub fn read_table(path: &Path, ctx: &mut Ctx) -> Result<Table> {
    let req = Request { inputs: vec![path.to_path_buf()], output: path.to_path_buf(), to: "csv".into(), opts: Options::default() };
    let from = catalog::format_of(path).map(|f| f.id).ok_or("unsupported")?;
    let mut notes = Vec::new();
    let bytes = util::read(path)?;
    match from {
        "csv" | "tsv" => read_csv(&util::decode_text(&bytes), if from == "tsv" { Some(b'\t') } else { None }, None, ctx),
        "xlsx" | "ods" => {
            let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
            read_sheet(bytes, &ext, &req.opts, ctx, &mut notes)
        }
        _ => Err("unsupported".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::atomic::AtomicBool;

    fn run(input: &Path, to: &str, opts: Options) -> Result<Outcome> {
        let out = input.with_file_name(format!(
            "{}-from-{}.{to}",
            input.file_stem().unwrap().to_string_lossy(),
            input.extension().unwrap().to_string_lossy()
        ));
        let req = Request { inputs: vec![input.to_path_buf()], output: out, to: to.into(), opts };
        let cancel = AtomicBool::new(false);
        let mut prog = |_p: f32| {};
        let mut ctx = Ctx { progress: &mut prog, cancel: &cancel, ffmpeg: None };
        crate::convert(&req, &mut ctx)
    }

    fn with_ctx<T>(f: impl FnOnce(&mut Ctx) -> T) -> T {
        let cancel = AtomicBool::new(false);
        let mut prog = |_p: f32| {};
        let mut ctx = Ctx { progress: &mut prog, cancel: &cancel, ffmpeg: None };
        f(&mut ctx)
    }

    fn read_json(p: &Path) -> Value {
        serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
    }

    #[test]
    fn guesses_types_only_when_sure() {
        assert_eq!(infer("42"), Cell::Int(42));
        assert_eq!(infer("-3.5"), Cell::Float(-3.5));
        assert_eq!(infer("007"), Cell::Text("007".into()));
        assert_eq!(infer("1.50"), Cell::Text("1.50".into()));
        assert_eq!(infer("1e3"), Cell::Text("1e3".into()));
        assert_eq!(infer("+1"), Cell::Text("+1".into()));
        assert_eq!(infer("1234567890123456"), Cell::Text("1234567890123456".into()));
        assert_eq!(infer("TRUE"), Cell::Bool(true));
        assert_eq!(infer(""), Cell::Empty);
        assert_eq!(infer("2024-02-29"), Cell::Date("2024-02-29".into()));
        assert_eq!(infer("2024-13-01"), Cell::Text("2024-13-01".into()));
        assert_eq!(infer("NaN"), Cell::Text("NaN".into()));
        assert_eq!(infer("inf"), Cell::Text("inf".into()));
    }

    #[test]
    fn sniffs_separators() {
        assert_eq!(sniff("a,b,c\n1,2,3\n"), Some(b','));
        assert_eq!(sniff("name;price\nTea;1,50\nCake;2,75\n"), Some(b';'));
        assert_eq!(sniff("a\tb\n1\t2\n"), Some(b'\t'));
        assert_eq!(sniff("a|b|c\n1|2|3\n"), Some(b'|'));
        assert_eq!(sniff("name,notes\nBob,\"likes; tea\"\n"), Some(b','));
        assert_eq!(sniff("just one column\nhere\n"), None);
    }

    #[test]
    fn csv_in_windows_1252_to_xlsx_and_back() {
        let d = tempfile::tempdir().unwrap();
        let csv = d.path().join("prices.csv");
        // "Café;Precio;Código\n..." in Windows-1252, as an old Excel writes it
        let text = "Producto;Precio;Código;Fecha;Activo\nCafé;3.5;007;2024-03-01;TRUE\nTé verde;12;0042;2024-12-31;false\nPiña;;x;;\n";
        let bytes: Vec<u8> = encoding_rs::WINDOWS_1252.encode(text).0.into_owned();
        assert!(std::str::from_utf8(&bytes).is_err());
        std::fs::write(&csv, &bytes).unwrap();
        let o = run(&csv, "xlsx", Options::default()).unwrap();
        assert!(o.bytes > 0);

        // what Excel will see
        use calamine::{open_workbook, Reader, Xlsx};
        let mut wb: Xlsx<_> = open_workbook(&o.output).unwrap();
        assert_eq!(wb.sheet_names(), vec!["prices".to_string()]);
        let r = wb.worksheet_range("prices").unwrap();
        assert_eq!(r.get_value((0, 0)), Some(&calamine::Data::String("Producto".into())));
        assert_eq!(r.get_value((1, 0)), Some(&calamine::Data::String("Café".into())));
        assert_eq!(r.get_value((1, 1)), Some(&calamine::Data::Float(3.5)));
        assert_eq!(r.get_value((2, 1)), Some(&calamine::Data::Float(12.0)));
        assert_eq!(r.get_value((1, 2)), Some(&calamine::Data::String("007".into())));
        assert!(matches!(r.get_value((1, 3)), Some(calamine::Data::DateTime(_))));
        assert_eq!(r.get_value((1, 4)), Some(&calamine::Data::Bool(true)));

        // and back to CSV: UTF-8 with a BOM, ; as asked, the same values
        let back = run(&o.output, "csv", Options { delimiter: Some(";".into()), ..Default::default() }).unwrap();
        let raw = std::fs::read(&back.output).unwrap();
        assert!(raw.starts_with(&[0xEF, 0xBB, 0xBF]));
        assert_eq!(
            util::decode_text(&raw),
            "Producto;Precio;Código;Fecha;Activo\nCafé;3.5;007;2024-03-01;true\nTé verde;12;0042;2024-12-31;false\nPiña;;x;;\n"
        );
        // in Windows-1252 with Windows line ends, when asked
        let o = Options { encoding: Some("windows-1252".into()), line_ends: Some("crlf".into()), ..Default::default() };
        let w = run(&back.output, "tsv", o).unwrap();
        let raw = std::fs::read(&w.output).unwrap();
        assert_eq!(&raw[..9], b"Producto\t");
        assert!(raw.windows(6).any(|x| x == b"Caf\xe9\t3"));
        assert!(raw.windows(2).any(|x| x == b"\r\n"));
    }

    #[test]
    fn csv_to_json_types_cells() {
        let d = tempfile::tempdir().unwrap();
        let csv = d.path().join("people.csv");
        std::fs::write(&csv, "name,age,zip,member,name\nAna,42,007,true,x\n\"Bo, Jr.\",,1.50,FALSE\n").unwrap();
        let o = run(&csv, "json", Options::default()).unwrap();
        assert_eq!(
            read_json(&o.output),
            json!([
                {"name": "Ana", "age": 42, "zip": "007", "member": true, "name (2)": "x"},
                {"name": "Bo, Jr.", "age": null, "zip": "1.50", "member": false, "name (2)": null}
            ])
        );
        std::fs::remove_file(&o.output).unwrap();
        let o = run(&csv, "json", Options { pretty: Some(false), ..Default::default() }).unwrap();
        assert_eq!(std::fs::read_to_string(&o.output).unwrap().lines().count(), 1);
    }

    #[test]
    fn nested_json_flattens_to_csv() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("users.json");
        let v = json!({"count": 2, "users": [
            {"id": 1, "name": "Ann", "address": {"city": "Panamá", "geo": {"lat": 8.9}}, "tags": ["a", "b"]},
            {"id": 2, "name": "Ben", "email": "ben@example.com", "address": {"city": "Colón"}, "score": 9.5, "ok": null}
        ]});
        std::fs::write(&p, v.to_string()).unwrap();
        let o = run(&p, "csv", Options::default()).unwrap();
        assert_eq!(o.note.as_deref(), Some("Only the list “users” was converted"));
        let text = util::read_text(&o.output).unwrap();
        assert_eq!(
            text,
            "id,name,address.city,address.geo.lat,tags,email,score,ok\n1,Ann,Panamá,8.9,\"[\"\"a\"\",\"\"b\"\"]\",,,\n2,Ben,Colón,,,ben@example.com,9.5,\n"
        );
        // a single object is one row
        let one = d.path().join("one.json");
        std::fs::write(&one, r#"{"a": 1, "b": {"c": "x"}}"#).unwrap();
        assert_eq!(util::read_text(&run(&one, "csv", Options::default()).unwrap().output).unwrap(), "a,b.c\n1,x\n");
        // a plain value isn't a table
        let num = d.path().join("num.json");
        std::fs::write(&num, "42").unwrap();
        assert!(run(&num, "csv", Options::default()).unwrap_err().starts_with("bad_input: this data isn't a list"));
        // JSON Lines too
        let jl = d.path().join("log.jsonl");
        std::fs::write(&jl, "{\"t\":1,\"m\":\"hi\"}\n\n{\"t\":2,\"m\":\"yo\",\"x\":{\"y\":true}}\n").unwrap();
        assert_eq!(util::read_text(&run(&jl, "tsv", Options::default()).unwrap().output).unwrap(), "t\tm\tx.y\n1\thi\t\n2\tyo\ttrue\n");
    }

    #[test]
    fn yaml_toml_json_round_trip() {
        let d = tempfile::tempdir().unwrap();
        let y = d.path().join("config.yaml");
        std::fs::write(
            &y,
            "title: Demo\nversion: 3\nratio: 0.5\nenabled: true\nnothing: ~\n1: numeric key\nserver:\n  host: localhost\n  ports: [80, 443]\nusers:\n  - name: ana\n    admin: true\n  - name: bo\n",
        )
        .unwrap();
        let t = run(&y, "toml", Options::default()).unwrap();
        assert_eq!(t.note.as_deref(), Some("1 empty values (null) were left out: TOML can't hold them"));
        let toml_text = std::fs::read_to_string(&t.output).unwrap();
        assert!(toml_text.contains("title = \"Demo\""));
        assert!(toml_text.contains("[server]"));
        assert!(toml_text.contains("[[users]]"));
        let j = run(&t.output, "json", Options::default()).unwrap();
        assert_eq!(
            read_json(&j.output),
            json!({"title": "Demo", "version": 3, "ratio": 0.5, "enabled": true, "1": "numeric key",
                   "server": {"host": "localhost", "ports": [80, 443]},
                   "users": [{"name": "ana", "admin": true}, {"name": "bo"}]})
        );
        let back = run(&j.output, "yaml", Options::default()).unwrap();
        let again: serde_yaml::Value = serde_yaml::from_str(&std::fs::read_to_string(&back.output).unwrap()).unwrap();
        assert_eq!(again["server"]["ports"][1], serde_yaml::Value::from(443));
        assert_eq!(again["users"][0]["name"], serde_yaml::Value::from("ana"));

        // TOML dates are text elsewhere; a list at the top goes under "items"
        let tm = d.path().join("when.toml");
        std::fs::write(&tm, "day = 1979-05-27\nat = 1979-05-27T07:32:00Z\n").unwrap();
        assert_eq!(read_json(&run(&tm, "json", Options::default()).unwrap().output), json!({"day": "1979-05-27", "at": "1979-05-27T07:32:00Z"}));
        let list = d.path().join("list.json");
        std::fs::write(&list, r#"[{"a": 1}, {"a": 2}]"#).unwrap();
        let o = run(&list, "toml", Options::default()).unwrap();
        assert_eq!(o.note.as_deref(), Some("TOML needs a table at the top: the data was put under “items”"));
        assert_eq!(std::fs::read_to_string(&o.output).unwrap(), "[[items]]\na = 1\n\n[[items]]\na = 2\n");

        // several YAML documents
        let multi = d.path().join("multi.yml");
        std::fs::write(&multi, "a: 1\n---\na: 2\n").unwrap();
        let o = run(&multi, "json", Options::default()).unwrap();
        assert_eq!(read_json(&o.output), json!([{"a": 1}, {"a": 2}]));
        assert!(run(&d.path().join("missing.yaml"), "json", Options::default()).unwrap_err().starts_with("read"));
        let broken = d.path().join("broken.json");
        std::fs::write(&broken, "{\"a\": ").unwrap();
        assert!(run(&broken, "yaml", Options::default()).unwrap_err().starts_with("bad_input"));
    }

    #[test]
    fn xml_and_json() {
        let d = tempfile::tempdir().unwrap();
        let x = d.path().join("library.xml");
        std::fs::write(
            &x,
            "\u{feff}<?xml version=\"1.0\"?>\n<!-- books -->\n<library name=\"City &amp; Co\">\n  <book id=\"1\"><title>Dune</title><year>1965</year></book>\n  <book id=\"2\"><title>Emma &#233;</title><note>a <b>bold</b> move</note><empty/><![CDATA[<raw>]]></book>\n</library>\n",
        )
        .unwrap();
        let j = run(&x, "json", Options::default()).unwrap();
        let v = read_json(&j.output);
        assert_eq!(
            v,
            json!({"library": {"@name": "City & Co", "book": [
                {"@id": "1", "title": "Dune", "year": "1965"},
                {"@id": "2", "title": "Emma é", "note": {"b": "bold", "#text": "a  move"}, "empty": null, "#text": "<raw>"}
            ]}})
        );
        // and back: the same root, attributes, repeated elements
        let back = run(&j.output, "xml", Options::default()).unwrap();
        let text = std::fs::read_to_string(&back.output).unwrap();
        assert!(text.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<library name=\"City &amp; Co\">\n  <book id=\"1\">\n    <title>Dune</title>"), "{text}");
        assert!(text.contains("<empty/>"));
        assert!(text.contains("&lt;raw&gt;"));
        assert_eq!(read_xml(&text).unwrap(), v);
        // XML to a table: the repeated element is the list of records, its text typed
        let c = run(&x, "csv", Options::default()).unwrap();
        assert_eq!(c.note.as_deref(), Some("Only the list “library.book” was converted"));
        let csv_text = util::read_text(&c.output).unwrap();
        assert!(csv_text.starts_with("@id,title,year,note.b,note.#text,empty,#text\n1,Dune,1965,"), "{csv_text}");
        // a list becomes <root><item>
        let list = d.path().join("nums.json");
        std::fs::write(&list, r#"[1, {"a b": "x<y", "1st": true}]"#).unwrap();
        let o = run(&list, "xml", Options { pretty: Some(false), ..Default::default() }).unwrap();
        assert_eq!(
            std::fs::read_to_string(&o.output).unwrap(),
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<root><item>1</item><item><a_b>x&lt;y</a_b><_1st>true</_1st></item></root>\n"
        );
        let bad = d.path().join("bad.xml");
        std::fs::write(&bad, "<a><b></a>").unwrap();
        assert!(run(&bad, "json", Options::default()).unwrap_err().starts_with("bad_input"));
    }

    #[test]
    fn json_to_xlsx_and_multi_sheet_note() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("data.json");
        std::fs::write(&p, r#"[{"n": 1, "s": "007", "f": 2.25, "b": false, "long": "x"}, {"n": 2}]"#).unwrap();
        let o = run(&p, "xlsx", Options::default()).unwrap();
        // two sheets: build a workbook with rust_xlsxwriter and read the second
        let back = with_ctx(|ctx| read_table(&o.output, ctx)).unwrap();
        assert_eq!(back.header, vec!["n", "s", "f", "b", "long"]);
        assert_eq!(back.rows[0], vec![Cell::Int(1), Cell::Text("007".into()), Cell::Float(2.25), Cell::Bool(false), Cell::Text("x".into())]);
        assert_eq!(back.rows[1][0], Cell::Int(2));
        assert_eq!(back.rows[1][1], Cell::Empty);

        let mut wb = rust_xlsxwriter::Workbook::new();
        wb.add_worksheet().set_name("First").unwrap().write_string(0, 0, "a").unwrap();
        let s2 = wb.add_worksheet().set_name("Second").unwrap();
        s2.write_string(0, 0, "when").unwrap();
        s2.write_string(0, 1, "amount").unwrap();
        let dt = rust_xlsxwriter::ExcelDateTime::parse_from_str("2025-07-04").unwrap();
        let f = rust_xlsxwriter::Format::new().set_num_format("yyyy-mm-dd");
        s2.write_datetime_with_format(1, 0, &dt, &f).unwrap();
        s2.write_number(1, 1, 10.0).unwrap();
        let book = d.path().join("book.xlsx");
        wb.save(&book).unwrap();
        let o = run(&book, "json", Options { sheet: Some("second".into()), ..Default::default() }).unwrap();
        assert_eq!(o.note.as_deref(), Some("2 sheets: only “Second” was converted"));
        assert_eq!(read_json(&o.output), json!([{"when": "2025-07-04", "amount": 10}]));
        let err = run(&book, "csv", Options { sheet: Some("Nope".into()), ..Default::default() }).unwrap_err();
        assert!(err.starts_with("bad_input: there's no sheet"));
        let o = run(&book, "csv", Options::default()).unwrap();
        assert_eq!(o.note.as_deref(), Some("2 sheets: only “First” was converted"));
    }

    #[test]
    fn excel_hint_and_ragged_rows() {
        with_ctx(|ctx| {
            let t = read_csv("sep=|\na|b\n1|2|3\n4\n", None, None, ctx).unwrap();
            assert_eq!(t.header, vec!["a", "b", "column 3"]);
            assert_eq!(t.rows[1], vec![Cell::Text("4".into()), Cell::Empty, Cell::Empty]);
            assert!(read_csv("", None, None, ctx).unwrap_err().starts_with("bad_input"));
        });
    }

    #[test]
    fn cancelled_stops() {
        let d = tempfile::tempdir().unwrap();
        let csv = d.path().join("big.csv");
        let mut s = String::from("a,b\n");
        for i in 0..10_000 {
            s.push_str(&format!("{i},x\n"));
        }
        std::fs::write(&csv, s).unwrap();
        let out = d.path().join("big.json");
        let req = Request { inputs: vec![csv], output: out.clone(), to: "json".into(), opts: Options::default() };
        let cancel = AtomicBool::new(true);
        let mut prog = |_p: f32| {};
        let mut ctx = Ctx { progress: &mut prog, cancel: &cancel, ffmpeg: None };
        assert_eq!(crate::convert(&req, &mut ctx).unwrap_err(), "cancelled");
        assert!(!out.exists());
    }
}

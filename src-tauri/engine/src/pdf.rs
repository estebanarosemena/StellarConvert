//! PDF: pictures into one PDF (one page each, in order), and several PDFs merged into one. Drawing a PDF's pages as
//! pictures, or taking its text, is done by the interface with pdf.js (`web`).
//!
//! The PDF of pictures is written by hand, object after object straight to the file, so a hundred photos never sit
//! in memory together: a page's objects are written as soon as its picture is ready, and the page tree, catalog and
//! cross-reference table come last. JPEG photos that need no change go in as they are (a PDF reader can draw a JPEG
//! itself), everything else as Flate-compressed pixels with a separate soft mask for transparency.

use crate::image_conv;
use crate::{util, Ctx, Options, Outcome, Request, Result};
use flate2::write::ZlibEncoder;
use flate2::Compression;
use image::DynamicImage;
use lopdf::{Dictionary, Document, Object, ObjectId};
use std::io::{BufWriter, Write};
use std::path::Path;

/// Points per pixel: a picture is laid out at 96 pixels per inch, the size a screen shows it at.
const PT_PER_PX: f64 = 0.75;
/// The largest page most readers accept (200 inches).
const MAX_PAGE_PT: f64 = 14400.0;
/// The white border around a picture on an A4 or Letter page.
const MARGIN_PT: f64 = 36.0;

pub fn convert(req: &Request, to: &str, ctx: &mut Ctx) -> Result<Outcome> {
    match to {
        "pdf" => merge(req, ctx),
        // pages as pictures and the text are drawn by pdf.js in the interface
        _ => Err("web".into()),
    }
}

pub fn from_images(req: &Request, ctx: &mut Ctx) -> Result<Outcome> {
    let opts = &req.opts;
    let n = req.inputs.len();
    let page_kind = opts.page.as_deref().unwrap_or("fit").to_ascii_lowercase();
    let mut notes = Vec::new();
    let bytes = util::write_with(&req.output, |f| {
        let mut pdf = PdfWriter::new(BufWriter::new(f))?;
        // ids 1 and 2 are kept for the catalog and the page tree, written last
        let catalog = pdf.reserve();
        let pages = pdf.reserve();
        let mut kids = Vec::with_capacity(n);
        for (i, path) in req.inputs.iter().enumerate() {
            ctx.check()?;
            let picture = picture(path, opts)?;
            if let Some(note) = picture.note.clone() {
                if !notes.contains(&note) {
                    notes.push(note);
                }
            }
            ctx.check()?;
            kids.push(pdf.page(&picture, &page_kind, pages)?);
            ctx.report((i + 1) as f32 / n as f32 * 0.98);
        }
        let kids_list: Vec<String> = kids.iter().map(|k| format!("{k} 0 R")).collect();
        pdf.object_at(pages, &format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids_list.join(" "), kids.len()))?;
        pdf.object_at(catalog, &format!("<< /Type /Catalog /Pages {pages} 0 R >>"))?;
        let info = pdf.object(&format!("<< /Producer ({}) >>", "StellarConvert"))?;
        pdf.finish(catalog, info)
    })?;
    let note = (!notes.is_empty()).then(|| notes.join(". "));
    Ok(Outcome { output: req.output.clone(), bytes, note })
}

/// A picture ready for a page.
struct Picture {
    /// pixel size, as laid out
    width: u32,
    height: u32,
    pixels: Pixels,
    note: Option<String>,
}

enum Pixels {
    /// the JPEG file itself, with its number of colour components (1 gray, 3 RGB)
    Jpeg(Vec<u8>, u8),
    Decoded(DynamicImage),
}

/// Loads one picture: an untouched JPEG as it is, anything else decoded and changed as the options say.
fn picture(path: &Path, opts: &Options) -> Result<Picture> {
    let data = util::read(path)?;
    if let Some((w, h, components)) = jpeg_as_is(&data, opts) {
        return Ok(Picture { width: w, height: h, pixels: Pixels::Jpeg(data, components), note: None });
    }
    let loaded = image_conv::load(path, &data, opts, "pdf")?;
    drop(data);
    let img = image_conv::transform(loaded.img, opts, loaded.sized)?;
    Ok(Picture { width: img.width(), height: img.height(), pixels: Pixels::Decoded(img), note: loaded.note })
}

/// A JPEG that can go into the PDF unchanged: baseline or progressive, 8 bits, gray or RGB (CMYK JPEGs are stored
/// inverted by some programs, so they are decoded instead), upright, and with no turn or resize asked for.
fn jpeg_as_is(data: &[u8], opts: &Options) -> Option<(u32, u32, u8)> {
    let (w, h, components) = jpeg_frame(data)?;
    if opts.rotate.map(|r| r % 360).is_some_and(|r| r != 0) {
        return None;
    }
    if image_conv::target_size(w, h, opts) != (w, h) {
        return None;
    }
    use image::ImageDecoder;
    let mut dec = image::codecs::jpeg::JpegDecoder::new(std::io::Cursor::new(data)).ok()?;
    if dec.orientation().ok()? != image::metadata::Orientation::NoTransforms {
        return None;
    }
    Some((w, h, components))
}

/// Width, height and component count from a JPEG's frame header (SOF0, SOF1 or SOF2, 8-bit samples).
fn jpeg_frame(data: &[u8]) -> Option<(u32, u32, u8)> {
    if !data.starts_with(&[0xFF, 0xD8]) {
        return None;
    }
    let mut i = 2;
    while i + 4 <= data.len() {
        if data[i] != 0xFF {
            return None;
        }
        let marker = data[i + 1];
        // fill bytes and markers without a length
        if marker == 0xFF {
            i += 1;
            continue;
        }
        if marker == 0x01 || (0xD0..=0xD7).contains(&marker) {
            i += 2;
            continue;
        }
        let len = u16::from_be_bytes([data[i + 2], data[i + 3]]) as usize;
        if len < 2 {
            return None;
        }
        match marker {
            0xC0..=0xC2 => {
                let seg = data.get(i + 4..i + 2 + len)?;
                if seg.len() < 6 || seg[0] != 8 {
                    return None;
                }
                let h = u16::from_be_bytes([seg[1], seg[2]]) as u32;
                let w = u16::from_be_bytes([seg[3], seg[4]]) as u32;
                let n = seg[5];
                return (w > 0 && h > 0 && (n == 1 || n == 3)).then_some((w, h, n));
            }
            // other frame kinds (lossless, arithmetic coding, hierarchical) and the start of the data
            0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF | 0xDA => return None,
            _ => i += 2 + len,
        }
    }
    None
}

/// The page's size and where the picture goes on it, in points: (page w, page h, picture x, y, w, h).
fn layout(px_w: u32, px_h: u32, page: &str) -> (f64, f64, f64, f64, f64, f64) {
    let (w, h) = (px_w as f64 * PT_PER_PX, px_h as f64 * PT_PER_PX);
    let paper = match page {
        "a4" => Some((595.0, 842.0)),
        "letter" => Some((612.0, 792.0)),
        _ => None,
    };
    match paper {
        Some((pw, ph)) => {
            // a landscape picture gets a landscape page
            let (pw, ph) = if w > h { (ph, pw) } else { (pw, ph) };
            // fitted inside the margins, never enlarged beyond its own size
            let r = ((pw - 2.0 * MARGIN_PT) / w).min((ph - 2.0 * MARGIN_PT) / h).min(1.0);
            let (iw, ih) = (w * r, h * r);
            (pw, ph, (pw - iw) / 2.0, (ph - ih) / 2.0, iw, ih)
        }
        None => {
            let r = (MAX_PAGE_PT / w).min(MAX_PAGE_PT / h).min(1.0);
            let (iw, ih) = (w * r, h * r);
            (iw, ih, 0.0, 0.0, iw, ih)
        }
    }
}

/// A number as PDF writes it: no exponent, at most 3 decimals.
fn num(v: f64) -> String {
    let s = format!("{:.3}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" {
        "0".into()
    } else {
        s.to_string()
    }
}

/// Writes PDF objects one after the other, remembering where each starts for the cross-reference table.
struct PdfWriter<W: Write> {
    out: W,
    pos: u64,
    /// the byte offset of each object (index = id - 1); 0 while reserved and not yet written
    offsets: Vec<u64>,
}

impl<W: Write> PdfWriter<W> {
    fn new(out: W) -> Result<Self> {
        let mut w = PdfWriter { out, pos: 0, offsets: Vec::new() };
        // the second line's high bytes tell transfer programs the file is binary
        w.raw(b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n")?;
        Ok(w)
    }

    fn raw(&mut self, b: &[u8]) -> Result<()> {
        self.out.write_all(b).map_err(|e| util::err("write", e))?;
        self.pos += b.len() as u64;
        Ok(())
    }

    fn reserve(&mut self) -> u32 {
        self.offsets.push(0);
        self.offsets.len() as u32
    }

    fn object_at(&mut self, id: u32, body: &str) -> Result<()> {
        self.offsets[id as usize - 1] = self.pos;
        self.raw(format!("{id} 0 obj\n{body}\nendobj\n").as_bytes())
    }

    fn object(&mut self, body: &str) -> Result<u32> {
        let id = self.reserve();
        self.object_at(id, body)?;
        Ok(id)
    }

    fn stream(&mut self, dict: &str, data: &[u8]) -> Result<u32> {
        let id = self.reserve();
        self.offsets[id as usize - 1] = self.pos;
        self.raw(format!("{id} 0 obj\n<< {dict} /Length {} >>\nstream\n", data.len()).as_bytes())?;
        self.raw(data)?;
        self.raw(b"\nendstream\nendobj\n")?;
        Ok(id)
    }

    /// One page with its picture; returns the page's id.
    fn page(&mut self, p: &Picture, page_kind: &str, parent: u32) -> Result<u32> {
        let image = match &p.pixels {
            Pixels::Jpeg(data, components) => {
                let cs = if *components == 1 { "/DeviceGray" } else { "/DeviceRGB" };
                let dict = format!(
                    "/Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace {cs} /BitsPerComponent 8 /Filter /DCTDecode",
                    p.width, p.height
                );
                self.stream(&dict, data)?
            }
            Pixels::Decoded(img) => self.pixels(img)?,
        };
        let (pw, ph, x, y, iw, ih) = layout(p.width, p.height, page_kind);
        let content = format!("q {} 0 0 {} {} {} cm /Im0 Do Q", num(iw), num(ih), num(x), num(y));
        let contents = self.stream("", content.as_bytes())?;
        self.object(&format!(
            "<< /Type /Page /Parent {parent} 0 R /MediaBox [0 0 {} {}] /Resources << /XObject << /Im0 {image} 0 R >> >> /Contents {contents} 0 R >>",
            num(pw),
            num(ph)
        ))
    }

    /// Decoded pixels: gray or RGB, Flate-compressed, with the transparency as a soft mask when there is any.
    fn pixels(&mut self, img: &DynamicImage) -> Result<u32> {
        let (w, h) = (img.width(), img.height());
        let gray = matches!(img, DynamicImage::ImageLuma8(_) | DynamicImage::ImageLumaA8(_));
        let mut smask = None;
        if img.has_alpha() {
            let rgba = img.to_rgba8();
            // a picture whose every pixel is opaque needs no mask
            if rgba.pixels().any(|p| p[3] != 255) {
                let alpha: Vec<u8> = rgba.pixels().map(|p| p[3]).collect();
                let data = deflate(&alpha)?;
                let dict = format!(
                    "/Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /FlateDecode"
                );
                smask = Some(self.stream(&dict, &data)?);
            }
        }
        let (cs, data) = if gray {
            ("/DeviceGray", deflate(img.to_luma8().as_raw())?)
        } else {
            ("/DeviceRGB", deflate(img.to_rgb8().as_raw())?)
        };
        let mut dict = format!(
            "/Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace {cs} /BitsPerComponent 8 /Filter /FlateDecode"
        );
        if let Some(m) = smask {
            dict.push_str(&format!(" /SMask {m} 0 R"));
        }
        self.stream(&dict, &data)
    }

    /// The cross-reference table and trailer.
    fn finish(mut self, root: u32, info: u32) -> Result<()> {
        let xref = self.pos;
        let mut table = format!("xref\n0 {}\n0000000000 65535 f \n", self.offsets.len() + 1);
        for off in &self.offsets {
            // every entry is exactly 20 bytes
            table.push_str(&format!("{off:010} 00000 n \n"));
        }
        table.push_str(&format!(
            "trailer\n<< /Size {} /Root {root} 0 R /Info {info} 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            self.offsets.len() + 1
        ));
        self.raw(table.as_bytes())?;
        self.out.flush().map_err(|e| util::err("write", e))
    }
}

fn deflate(data: &[u8]) -> Result<Vec<u8>> {
    let mut z = ZlibEncoder::new(Vec::with_capacity(data.len() / 2), Compression::default());
    z.write_all(data).map_err(|e| util::err("write", e))?;
    z.finish().map_err(|e| util::err("write", e))
}

/// The classic merge: every document's objects renumbered past the previous ones, their pages gathered under one new
/// page tree and catalog. Bookmarks, forms and the like hang off the old catalogs and are dropped with them.
fn merge(req: &Request, ctx: &mut Ctx) -> Result<Outcome> {
    let n = req.inputs.len();
    let mut merged = Document::with_version("1.7");
    let mut next_id = 1u32;
    let mut kids: Vec<ObjectId> = Vec::new();
    for (i, path) in req.inputs.iter().enumerate() {
        ctx.check()?;
        let data = util::read(path)?;
        let mut doc = Document::load_mem(&data).map_err(|e| util::err("bad_input", e))?;
        drop(data);
        if doc.trailer.get(b"Encrypt").is_ok() && !doc.was_encrypted() {
            return Err("bad_input: a PDF is protected by a password".into());
        }
        ctx.check()?;
        let pages: Vec<ObjectId> = doc.get_pages().into_values().collect();
        if pages.is_empty() {
            return Err(format!("bad_input: {} has no page", path.file_name().unwrap_or_default().to_string_lossy()));
        }
        // a page may take its size, resources and turn from the page tree above it, which is about to go
        for &id in &pages {
            let page = inherited(&doc, id);
            doc.objects.insert(id, Object::Dictionary(page));
        }
        doc.renumber_objects_with(next_id);
        next_id = doc.max_id + 1;
        let pages: Vec<ObjectId> = doc.get_pages().into_values().collect();
        for (id, obj) in std::mem::take(&mut doc.objects) {
            let kind = obj.type_name().unwrap_or(b"").to_vec();
            match kind.as_slice() {
                b"Catalog" | b"Pages" | b"Outlines" | b"Outline" => {}
                _ => {
                    merged.objects.insert(id, obj);
                }
            }
        }
        kids.extend(pages);
        ctx.report((i + 1) as f32 / n as f32 * 0.8);
    }
    merged.max_id = next_id - 1;
    let pages_id = merged.new_object_id();
    for &id in &kids {
        if let Ok(Object::Dictionary(d)) = merged.get_object_mut(id) {
            d.set("Parent", pages_id);
        }
    }
    let mut pages = Dictionary::new();
    pages.set("Type", "Pages");
    pages.set("Count", kids.len() as i64);
    pages.set("Kids", kids.iter().map(|&k| Object::Reference(k)).collect::<Vec<_>>());
    merged.objects.insert(pages_id, Object::Dictionary(pages));
    let mut catalog = Dictionary::new();
    catalog.set("Type", "Catalog");
    catalog.set("Pages", pages_id);
    let catalog_id = merged.add_object(catalog);
    merged.trailer.set("Root", catalog_id);
    // what only the old catalogs pointed at (outlines, forms, structure trees, object streams) goes
    merged.prune_objects();
    merged.renumber_objects();
    ctx.check()?;
    ctx.report(0.85);
    let bytes = util::write_with(&req.output, |f| {
        let mut w = BufWriter::new(f);
        merged.save_to(&mut w).map_err(|e| util::err("write", e))?;
        w.flush().map_err(|e| util::err("write", e))
    })?;
    Ok(Outcome { output: req.output.clone(), bytes, note: None })
}

/// A page's dictionary with what it inherits from the page tree written into it.
fn inherited(doc: &Document, page: ObjectId) -> Dictionary {
    let mut dict = doc.get_dictionary(page).cloned().unwrap_or_default();
    for key in [&b"MediaBox"[..], b"CropBox", b"Resources", b"Rotate"] {
        if dict.get(key).is_ok_and(|v| !matches!(v, Object::Null)) {
            continue;
        }
        let mut node = dict.get(b"Parent").and_then(Object::as_reference).ok();
        // a page tree is shallow; the bound stops a loop in a broken file
        for _ in 0..64 {
            let Some(id) = node else { break };
            let Ok(parent) = doc.get_dictionary(id) else { break };
            if let Ok(v) = parent.get(key) {
                if !matches!(v, Object::Null) {
                    dict.set(key.to_vec(), v.clone());
                    break;
                }
            }
            node = parent.get(b"Parent").and_then(Object::as_reference).ok();
        }
    }
    // a page with no size at all gets A4, as readers assume
    if dict.get(b"MediaBox").is_err() {
        dict.set("MediaBox", vec![0.into(), 0.into(), 595.into(), 842.into()]);
    }
    dict
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};
    use std::sync::atomic::AtomicBool;

    fn run(req: &Request) -> Result<Outcome> {
        let cancel = AtomicBool::new(false);
        let mut progress = |_p: f32| {};
        let mut ctx = Ctx { progress: &mut progress, cancel: &cancel, ffmpeg: None };
        crate::convert(req, &mut ctx)
    }

    fn write_png(path: &Path, w: u32, h: u32, alpha: u8) {
        RgbaImage::from_pixel(w, h, Rgba([10, 200, 30, alpha])).save(path).unwrap();
    }

    fn write_jpg(path: &Path, w: u32, h: u32) {
        image::RgbImage::from_pixel(w, h, image::Rgb([200, 30, 30])).save(path).unwrap();
    }

    fn media_box(doc: &Document, page: ObjectId) -> Vec<f64> {
        let d = doc.get_dictionary(page).unwrap();
        d.get(b"MediaBox").unwrap().as_array().unwrap().iter().map(|o| o.as_float().unwrap() as f64).collect()
    }

    #[test]
    fn pictures_into_one_pdf() {
        let d = tempfile::tempdir().unwrap();
        let a = d.path().join("a.png");
        let b = d.path().join("b.jpg");
        let c = d.path().join("c.svg");
        write_png(&a, 400, 200, 128);
        write_jpg(&b, 100, 300);
        std::fs::write(&c, r#"<svg xmlns="http://www.w3.org/2000/svg" width="80" height="40"><circle cx="20" cy="20" r="15"/></svg>"#)
            .unwrap();
        let out = d.path().join("all.pdf");
        let req = Request { inputs: vec![a.clone(), b.clone(), c.clone()], output: out.clone(), to: "pdf".into(), opts: Options::default() };
        run(&req).unwrap();
        let doc = Document::load(&out).unwrap();
        let pages = doc.get_pages();
        assert_eq!(pages.len(), 3);
        // "fit": each page is its picture at 96 dpi
        assert_eq!(media_box(&doc, pages[&1]), vec![0.0, 0.0, 300.0, 150.0]);
        assert_eq!(media_box(&doc, pages[&2]), vec![0.0, 0.0, 75.0, 225.0]);
        assert_eq!(media_box(&doc, pages[&3]), vec![0.0, 0.0, 60.0, 30.0]);
        // the JPEG went in as it is
        let jpeg = std::fs::read(&b).unwrap();
        let raw = std::fs::read(&out).unwrap();
        assert!(raw.windows(jpeg.len()).any(|w| w == jpeg.as_slice()));
        assert!(raw.windows(6).any(|w| w == b"/SMask"));

        // A4: portrait for the tall picture, landscape for the wide one
        let out = d.path().join("a4.pdf");
        let opts = Options { page: Some("a4".into()), ..Default::default() };
        run(&Request { inputs: vec![a, b], output: out.clone(), to: "pdf".into(), opts }).unwrap();
        let doc = Document::load(&out).unwrap();
        let pages = doc.get_pages();
        assert_eq!(pages.len(), 2);
        assert_eq!(media_box(&doc, pages[&1]), vec![0.0, 0.0, 842.0, 595.0]);
        assert_eq!(media_box(&doc, pages[&2]), vec![0.0, 0.0, 595.0, 842.0]);
    }

    #[test]
    fn layout_fits_inside_margins() {
        let (pw, ph, x, y, iw, ih) = layout(4000, 3000, "letter");
        assert_eq!((pw, ph), (792.0, 612.0));
        assert!((iw - (792.0 - 72.0)).abs() < 1e-6 && ih <= 612.0 - 72.0 + 1e-6);
        assert!((x - (pw - iw) / 2.0).abs() < 1e-9 && (y - (ph - ih) / 2.0).abs() < 1e-9);
        // a small picture keeps its size, centred
        let (_, _, _, _, iw, ih) = layout(100, 100, "a4");
        assert_eq!((iw, ih), (75.0, 75.0));
        assert_eq!(num(841.99999), "842");
        assert_eq!(num(0.5), "0.5");
    }

    #[test]
    fn rotated_jpeg_is_reencoded() {
        let d = tempfile::tempdir().unwrap();
        let b = d.path().join("b.jpg");
        write_jpg(&b, 100, 300);
        let out = d.path().join("r.pdf");
        let opts = Options { rotate: Some(90), ..Default::default() };
        run(&Request { inputs: vec![b], output: out.clone(), to: "pdf".into(), opts }).unwrap();
        let doc = Document::load(&out).unwrap();
        assert_eq!(media_box(&doc, doc.get_pages()[&1]), vec![0.0, 0.0, 225.0, 75.0]);
    }

    #[test]
    fn merge_two_pdfs() {
        let d = tempfile::tempdir().unwrap();
        let mut pdfs = Vec::new();
        for (name, count) in [("one", 2), ("two", 3)] {
            let mut inputs = Vec::new();
            for i in 0..count {
                let p = d.path().join(format!("{name}{i}.png"));
                write_png(&p, 50 + i * 10, 40, 255);
                inputs.push(p);
            }
            let out = d.path().join(format!("{name}.pdf"));
            run(&Request { inputs, output: out.clone(), to: "pdf".into(), opts: Options::default() }).unwrap();
            pdfs.push(out);
        }
        let out = d.path().join("merged.pdf");
        run(&Request { inputs: pdfs, output: out.clone(), to: "pdf".into(), opts: Options::default() }).unwrap();
        let doc = Document::load(&out).unwrap();
        let pages = doc.get_pages();
        assert_eq!(pages.len(), 5);
        // in order: the first file's pages, then the second's
        let widths: Vec<f64> = (1..=5).map(|i| media_box(&doc, pages[&i])[2]).collect();
        assert_eq!(widths, vec![37.5, 45.0, 37.5, 45.0, 52.5]);
    }

    #[test]
    fn pdf_pages_as_pictures_are_for_the_interface() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("x.pdf");
        std::fs::write(&p, b"%PDF-1.4").unwrap();
        let req = Request { inputs: vec![p], output: d.path().join("x.png"), to: "png".into(), opts: Options::default() };
        assert_eq!(run(&req).unwrap_err(), "web");
    }

    #[test]
    fn broken_pdf_and_cancel() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("bad.pdf");
        std::fs::write(&p, b"%PDF-1.4 garbage").unwrap();
        let out = d.path().join("m.pdf");
        let e = run(&Request { inputs: vec![p.clone(), p], output: out.clone(), to: "pdf".into(), opts: Options::default() }).unwrap_err();
        assert!(e.starts_with("bad_input"), "{e}");
        assert!(!out.exists() && !util::temp_for(&out).exists());

        let a = d.path().join("a.png");
        write_png(&a, 10, 10, 255);
        let cancel = AtomicBool::new(true);
        let mut progress = |_p: f32| {};
        let mut ctx = Ctx { progress: &mut progress, cancel: &cancel, ffmpeg: None };
        let req = Request { inputs: vec![a], output: out.clone(), to: "pdf".into(), opts: Options::default() };
        assert_eq!(crate::convert(&req, &mut ctx).unwrap_err(), "cancelled");
        assert!(!out.exists() && !util::temp_for(&out).exists());
    }
}

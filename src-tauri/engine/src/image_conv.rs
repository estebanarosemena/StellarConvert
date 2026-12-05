//! One picture into another format: PNG, JPEG, WebP, GIF, BMP, ICO, TIFF, TGA, QOI. Everything the image crate reads
//! (and SVG, drawn with resvg) comes in; the camera's own orientation is always applied, then the person's turn, scale
//! and size limit, in that order, with a single resampling. pdf.rs uses the same loading for its pages.

use crate::{util, Ctx, Options, Outcome, Request, Result};
use image::codecs::gif::{GifDecoder, GifEncoder, Repeat};
use image::codecs::ico::{IcoEncoder, IcoFrame};
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngDecoder;
use image::codecs::webp::WebPDecoder;
use image::imageops::FilterType;
use image::{
    AnimationDecoder, DynamicImage, ExtendedColorType, Frame, Frames, ImageDecoder, ImageError, ImageFormat,
    ImageReader, Limits, Rgba, RgbaImage,
};
use std::io::{BufWriter, Cursor, Seek, Write};
use std::path::Path;
use std::sync::{Arc, OnceLock};

/// The most memory one decoded picture may take. Beyond this a picture is refused (`too_big`) rather than risk
/// running the computer out of memory.
const MAX_ALLOC: u64 = 2 * 1024 * 1024 * 1024;
/// The most pixels a result may have (a 4x enlargement of a big photo would otherwise need gigabytes).
const MAX_PIXELS: u64 = 256 * 1024 * 1024;
/// The longest side an SVG is drawn at when it asks for more (some say width="100000").
const SVG_MAX_SIDE: f32 = 16384.0;
/// WebP's own limit, on each side.
const WEBP_MAX_SIDE: u32 = 16383;
const ICO_DEFAULT_SIZES: [u32; 4] = [16, 32, 48, 256];

pub fn convert(req: &Request, to: &str, ctx: &mut Ctx) -> Result<Outcome> {
    let input = &req.inputs[0];
    let opts = &req.opts;
    let data = util::read(input)?;
    ctx.check()?;

    // An animation into a GIF keeps every frame, each turned and resized like a still picture would be.
    if to == "gif" && !is_svg(input, &data) {
        let format = guess_format(input, &data)?;
        if let Some(frames) = animation(&data, format)? {
            return write_animation(req, frames, ctx);
        }
    }

    let loaded = load(input, &data, opts, to)?;
    drop(data);
    ctx.report(0.3);
    ctx.check()?;
    let img = transform(loaded.img, opts, loaded.sized)?;
    ctx.report(0.7);
    ctx.check()?;
    let bytes = util::write_with(&req.output, |f| {
        let mut w = BufWriter::new(f);
        encode(img, to, opts, &mut w)?;
        w.flush().map_err(|e| util::err("write", e))
    })?;
    Ok(Outcome { output: req.output.clone(), bytes, note: loaded.note })
}

/// A picture as it was read, before the person's own changes.
pub(crate) struct Loaded {
    pub img: DynamicImage,
    /// already drawn at its final size (an SVG): only the turn is left to apply
    pub sized: bool,
    /// "Only the first frame was kept" and the like
    pub note: Option<String>,
}

/// Reads a picture of any kind StellarConvert knows, upright (EXIF orientation applied) and in 8 bits per channel.
/// An animation gives its first frame. `to` lets an SVG be drawn at the size the target needs (an icon wants 256).
pub(crate) fn load(path: &Path, data: &[u8], opts: &Options, to: &str) -> Result<Loaded> {
    if is_svg(path, data) {
        let img = render_svg(path, data, opts, to)?;
        return Ok(Loaded { img: DynamicImage::ImageRgba8(img), sized: true, note: None });
    }
    let format = guess_format(path, data)?;
    if let Some(mut frames) = animation(data, format)? {
        let first = frames.next().ok_or("bad_input: the animation has no frame")?.map_err(read_err)?;
        let more = frames.next().is_some();
        let img = DynamicImage::ImageRgba8(first.into_buffer());
        let note = more.then(|| "Only the first frame was kept".to_string());
        return Ok(Loaded { img, sized: false, note });
    }
    let mut reader = ImageReader::with_format(Cursor::new(data), format);
    reader.limits(limits());
    let mut decoder = reader.into_decoder().map_err(read_err)?;
    // a broken EXIF block is no reason to refuse the picture: it is then shown as stored
    let orientation = decoder.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = DynamicImage::from_decoder(decoder).map_err(read_err)?;
    img.apply_orientation(orientation);
    Ok(Loaded { img: to_8bit(img), sized: false, note: None })
}

/// The person's turn, then scale and size limit (one resampling for both).
pub(crate) fn transform(img: DynamicImage, opts: &Options, sized: bool) -> Result<DynamicImage> {
    let img = match opts.rotate.map(|r| r % 360) {
        Some(90) => img.rotate90(),
        Some(180) => img.rotate180(),
        Some(270) => img.rotate270(),
        _ => img,
    };
    if sized {
        return Ok(img);
    }
    let (w, h) = target_size(img.width(), img.height(), opts);
    if (w as u64) * (h as u64) > MAX_PIXELS {
        return Err("too_big".into());
    }
    Ok(resize(img, w, h))
}

/// The size a picture gets: scaled by `scale`, then made to fit inside max_width x max_height (never enlarged by
/// the fit, only by an explicit scale).
pub(crate) fn target_size(w: u32, h: u32, opts: &Options) -> (u32, u32) {
    let s = opts.scale.filter(|s| s.is_finite()).map(|s| s.clamp(0.05, 4.0)).unwrap_or(1.0) as f64;
    let (mut fw, mut fh) = (w as f64 * s, h as f64 * s);
    let mut fit = 1.0f64;
    if let Some(mw) = opts.max_width.filter(|m| *m > 0) {
        fit = fit.min(mw as f64 / fw);
    }
    if let Some(mh) = opts.max_height.filter(|m| *m > 0) {
        fit = fit.min(mh as f64 / fh);
    }
    fw *= fit;
    fh *= fit;
    let clamp = |v: f64| v.round().clamp(1.0, u32::MAX as f64) as u32;
    if s == 1.0 && fit >= 1.0 {
        return (w, h);
    }
    (clamp(fw), clamp(fh))
}

/// Resizes with Lanczos3. Pictures with transparency are resized with their colours premultiplied by alpha, so the
/// invisible colour of transparent pixels doesn't bleed a dark fringe into the edges.
pub(crate) fn resize(img: DynamicImage, w: u32, h: u32) -> DynamicImage {
    if (img.width(), img.height()) == (w, h) {
        return img;
    }
    if !img.has_alpha() {
        return img.resize_exact(w, h, FilterType::Lanczos3);
    }
    let src = img.into_rgba8();
    // c * a fits in 16 bits (255 * 255), alpha is stretched to the full 16-bit range
    let mut pre: image::ImageBuffer<Rgba<u16>, Vec<u16>> = image::ImageBuffer::new(src.width(), src.height());
    for (p, q) in src.pixels().zip(pre.pixels_mut()) {
        let a = p[3] as u16;
        *q = Rgba([p[0] as u16 * a, p[1] as u16 * a, p[2] as u16 * a, a * 257]);
    }
    drop(src);
    let small = image::imageops::resize(&pre, w, h, FilterType::Lanczos3);
    drop(pre);
    let mut out = RgbaImage::new(w, h);
    for (q, p) in small.pixels().zip(out.pixels_mut()) {
        let a = q[3] as f32 / 257.0;
        if a < 0.5 {
            *p = Rgba([0, 0, 0, 0]);
            continue;
        }
        let c = |v: u16| (v as f32 / a).round().clamp(0.0, 255.0) as u8;
        *p = Rgba([c(q[0]), c(q[1]), c(q[2]), a.round().clamp(0.0, 255.0) as u8]);
    }
    DynamicImage::ImageRgba8(out)
}

/// 8 bits per channel: 16-bit pictures are scaled down, floating-point ones (HDR, which hold linear light) are
/// clipped to the visible range and given the sRGB curve, as a viewer shows them.
pub(crate) fn to_8bit(img: DynamicImage) -> DynamicImage {
    use DynamicImage::*;
    match img {
        ImageLuma8(_) | ImageLumaA8(_) | ImageRgb8(_) | ImageRgba8(_) => img,
        ImageLuma16(_) => ImageLuma8(img.to_luma8()),
        ImageLumaA16(_) => ImageLumaA8(img.to_luma_alpha8()),
        ImageRgb16(_) => ImageRgb8(img.to_rgb8()),
        ImageRgba16(_) => ImageRgba8(img.to_rgba8()),
        ImageRgb32F(f) => {
            let (w, h) = f.dimensions();
            let v = f.into_raw().into_iter().map(linear_to_srgb).collect();
            ImageRgb8(image::RgbImage::from_raw(w, h, v).expect("same size"))
        }
        ImageRgba32F(f) => {
            let (w, h) = f.dimensions();
            let raw = f.into_raw();
            let mut v = Vec::with_capacity(raw.len());
            for px in raw.chunks_exact(4) {
                v.extend([linear_to_srgb(px[0]), linear_to_srgb(px[1]), linear_to_srgb(px[2])]);
                v.push((px[3].clamp(0.0, 1.0) * 255.0).round() as u8);
            }
            ImageRgba8(RgbaImage::from_raw(w, h, v).expect("same size"))
        }
        other => ImageRgba8(other.to_rgba8()),
    }
}

fn linear_to_srgb(v: f32) -> u8 {
    let v = if v.is_nan() { 0.0 } else { v.clamp(0.0, 1.0) };
    let s = if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
    (s * 255.0).round().clamp(0.0, 255.0) as u8
}

/// Transparent pixels laid on the background colour, for formats without transparency.
pub(crate) fn flatten(img: DynamicImage, background: [u8; 3]) -> DynamicImage {
    if !img.has_alpha() {
        return img;
    }
    let gray = matches!(img, DynamicImage::ImageLumaA8(_)) && background[0] == background[1] && background[1] == background[2];
    let rgba = img.into_rgba8();
    let (w, h) = rgba.dimensions();
    let blend = |c: u8, bg: u8, a: u8| ((c as u32 * a as u32 + bg as u32 * (255 - a as u32) + 127) / 255) as u8;
    if gray {
        let v = rgba.pixels().map(|p| blend(p[0], background[0], p[3])).collect();
        return DynamicImage::ImageLuma8(image::GrayImage::from_raw(w, h, v).expect("same size"));
    }
    let mut v = Vec::with_capacity(w as usize * h as usize * 3);
    for p in rgba.pixels() {
        v.extend([blend(p[0], background[0], p[3]), blend(p[1], background[1], p[3]), blend(p[2], background[2], p[3])]);
    }
    DynamicImage::ImageRgb8(image::RgbImage::from_raw(w, h, v).expect("same size"))
}

/// "#RRGGBB", "RRGGBB" or "#RGB"; white when missing or unreadable.
pub(crate) fn background(opts: &Options) -> [u8; 3] {
    let Some(s) = opts.background.as_deref() else { return [255; 3] };
    let s = s.trim().trim_start_matches('#');
    let hex = |t: &str| u8::from_str_radix(t, 16).ok();
    match s.len() {
        6 if s.is_ascii() => match (hex(&s[0..2]), hex(&s[2..4]), hex(&s[4..6])) {
            (Some(r), Some(g), Some(b)) => [r, g, b],
            _ => [255; 3],
        },
        3 if s.is_ascii() => match (hex(&s[0..1]), hex(&s[1..2]), hex(&s[2..3])) {
            (Some(r), Some(g), Some(b)) => [r * 17, g * 17, b * 17],
            _ => [255; 3],
        },
        _ => [255; 3],
    }
}

/// Writes the finished picture in the target format.
fn encode<W: Write + Seek>(img: DynamicImage, to: &str, opts: &Options, w: &mut W) -> Result<()> {
    match to {
        "png" => {
            let enc = image::codecs::png::PngEncoder::new(w);
            img.write_with_encoder(enc).map_err(write_err)
        }
        "jpg" => {
            let img = flatten(img, background(opts));
            let q = opts.quality.unwrap_or(85).clamp(1, 100);
            img.write_with_encoder(JpegEncoder::new_with_quality(w, q)).map_err(write_err)
        }
        "bmp" => {
            let img = flatten(img, background(opts));
            img.write_with_encoder(image::codecs::bmp::BmpEncoder::new(w)).map_err(write_err)
        }
        "tiff" => {
            let img = if matches!(img, DynamicImage::ImageLumaA8(_)) { DynamicImage::ImageRgba8(img.into_rgba8()) } else { img };
            img.write_with_encoder(image::codecs::tiff::TiffEncoder::new(w)).map_err(write_err)
        }
        "tga" => img.write_with_encoder(image::codecs::tga::TgaEncoder::new(w)).map_err(write_err),
        "qoi" => {
            let img = if img.has_alpha() { DynamicImage::ImageRgba8(img.into_rgba8()) } else { DynamicImage::ImageRgb8(img.into_rgb8()) };
            img.write_with_encoder(image::codecs::qoi::QoiEncoder::new(w)).map_err(write_err)
        }
        "webp" => {
            let bytes = encode_webp(img, opts)?;
            w.write_all(&bytes).map_err(|e| util::err("write", e))
        }
        "gif" => {
            let rgba = img.into_rgba8();
            let mut enc = GifEncoder::new_with_speed(w, 3);
            enc.encode_frame(Frame::new(rgba)).map_err(write_err)
        }
        "ico" => encode_ico(&img.into_rgba8(), opts, w),
        _ => Err("unsupported".into()),
    }
}

/// Lossy WebP with libwebp at the chosen quality (82 by default); quality 100 means lossless.
fn encode_webp(img: DynamicImage, opts: &Options) -> Result<Vec<u8>> {
    if img.width() > WEBP_MAX_SIDE || img.height() > WEBP_MAX_SIDE {
        return Err(format!("bad_input: a WebP picture is at most {WEBP_MAX_SIDE} pixels on each side"));
    }
    let q = opts.quality.unwrap_or(82).clamp(1, 100);
    let lossless = q == 100;
    let img = if img.has_alpha() { DynamicImage::ImageRgba8(img.into_rgba8()) } else { DynamicImage::ImageRgb8(img.into_rgb8()) };
    let (w, h) = (img.width(), img.height());
    let enc = match &img {
        DynamicImage::ImageRgba8(b) => webp::Encoder::from_rgba(b.as_raw(), w, h),
        DynamicImage::ImageRgb8(b) => webp::Encoder::from_rgb(b.as_raw(), w, h),
        _ => unreachable!("converted just above"),
    };
    let mem = enc.encode_simple(lossless, q as f32).map_err(|e| util::err("write", format!("WebP: {e:?}")))?;
    Ok(mem.to_vec())
}

/// An icon: the picture in each requested square size, proportions kept and the rest transparent, each stored as a
/// PNG inside the .ico (what Windows has read since Vista, and the only way to store 256).
fn encode_ico<W: Write>(img: &RgbaImage, opts: &Options, w: &mut W) -> Result<()> {
    let sizes = ico_sizes(opts);
    let mut frames = Vec::with_capacity(sizes.len());
    for s in sizes {
        let (iw, ih) = (img.width() as f64, img.height() as f64);
        let r = s as f64 / iw.max(ih);
        let (fw, fh) = (((iw * r).round() as u32).clamp(1, s), ((ih * r).round() as u32).clamp(1, s));
        let small = resize(DynamicImage::ImageRgba8(img.clone()), fw, fh).into_rgba8();
        let mut canvas = RgbaImage::new(s, s);
        image::imageops::overlay(&mut canvas, &small, ((s - fw) / 2) as i64, ((s - fh) / 2) as i64);
        frames.push(IcoFrame::as_png(canvas.as_raw(), s, s, ExtendedColorType::Rgba8).map_err(write_err)?);
    }
    IcoEncoder::new(w).encode_images(&frames).map_err(write_err)
}

/// The icon sizes asked for (1..=256, each once, smallest first); 16, 32, 48 and 256 by default.
pub(crate) fn ico_sizes(opts: &Options) -> Vec<u32> {
    let mut v: Vec<u32> = opts.ico_sizes.clone().unwrap_or_default().into_iter().filter(|s| (1..=256).contains(s)).collect();
    v.sort_unstable();
    v.dedup();
    if v.is_empty() {
        ICO_DEFAULT_SIZES.to_vec()
    } else {
        v
    }
}

/// Every frame of an animation into a GIF, one at a time (a long animation is never held whole in memory).
fn write_animation(req: &Request, frames: Frames<'_>, ctx: &mut Ctx) -> Result<Outcome> {
    let opts = &req.opts;
    let mut count = 0u32;
    let bytes = util::write_with(&req.output, |f| {
        let mut w = BufWriter::new(f);
        {
            // speed 10: a little less careful colour choice per frame, many times faster on long animations
            let mut enc = GifEncoder::new_with_speed(&mut w, 10);
            enc.set_repeat(Repeat::Infinite).map_err(write_err)?;
            for frame in frames {
                ctx.check()?;
                let frame = frame.map_err(read_err)?;
                let delay = frame.delay();
                let img = transform(DynamicImage::ImageRgba8(frame.into_buffer()), opts, false)?;
                enc.encode_frame(Frame::from_parts(img.into_rgba8(), 0, 0, delay)).map_err(write_err)?;
                count += 1;
                // the number of frames isn't known in advance: progress slows down as it nears the end
                ctx.report(0.05 + 0.9 * (1.0 - 0.97f32.powi(count as i32)));
            }
            if count == 0 {
                return Err("bad_input: the animation has no frame".into());
            }
        }
        w.flush().map_err(|e| util::err("write", e))
    })?;
    Ok(Outcome { output: req.output.clone(), bytes, note: None })
}

/// The frames of an animated GIF, APNG or WebP; None for a still picture (a plain PNG or WebP).
fn animation(data: &[u8], format: ImageFormat) -> Result<Option<Frames<'_>>> {
    match format {
        ImageFormat::Gif => {
            let mut d = GifDecoder::new(Cursor::new(data)).map_err(read_err)?;
            d.set_limits(limits()).map_err(read_err)?;
            Ok(Some(d.into_frames()))
        }
        ImageFormat::Png => {
            let mut d = PngDecoder::new(Cursor::new(data)).map_err(read_err)?;
            if !d.is_apng().map_err(read_err)? {
                return Ok(None);
            }
            d.set_limits(limits()).map_err(read_err)?;
            Ok(Some(d.apng().map_err(read_err)?.into_frames()))
        }
        ImageFormat::WebP => {
            let mut d = WebPDecoder::new(Cursor::new(data)).map_err(read_err)?;
            if !d.has_animation() {
                return Ok(None);
            }
            d.set_limits(limits()).map_err(read_err)?;
            Ok(Some(d.into_frames()))
        }
        _ => Ok(None),
    }
}

/// The format by the file's first bytes, or by its extension for those without a signature (TGA).
fn guess_format(path: &Path, data: &[u8]) -> Result<ImageFormat> {
    if let Ok(f) = image::guess_format(data) {
        return Ok(f);
    }
    path.extension()
        .and_then(ImageFormat::from_extension)
        .ok_or_else(|| "bad_input: not a picture StellarConvert can read".to_string())
}

fn is_svg(path: &Path, data: &[u8]) -> bool {
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg")) {
        return true;
    }
    // an SVG saved under another name: "<svg" near the start of a text file
    let head = &data[..data.len().min(1024)];
    let head = String::from_utf8_lossy(head);
    let t = head.trim_start_matches('\u{feff}').trim_start();
    t.starts_with('<') && head.contains("<svg")
}

/// The system's fonts, loaded once (it takes a moment) for SVG text.
fn fonts() -> Arc<resvg::usvg::fontdb::Database> {
    static FONTS: OnceLock<Arc<resvg::usvg::fontdb::Database>> = OnceLock::new();
    FONTS
        .get_or_init(|| {
            let mut db = resvg::usvg::fontdb::Database::new();
            db.load_system_fonts();
            Arc::new(db)
        })
        .clone()
}

/// Draws an SVG at its own size, scaled and fitted like any picture but drawn directly at the final size (a drawing
/// is sharp at any size); an icon is drawn at the largest icon size.
fn render_svg(path: &Path, data: &[u8], opts: &Options, to: &str) -> Result<RgbaImage> {
    use resvg::{tiny_skia, usvg};
    let uopts = usvg::Options {
        // pictures the SVG links to are looked up beside it
        resources_dir: path.parent().map(Path::to_path_buf),
        fontdb: fonts(),
        ..usvg::Options::default()
    };
    let tree = usvg::Tree::from_data(data, &uopts).map_err(|e| util::err("bad_input", e))?;
    let size = tree.size();
    let (bw, bh) = (size.width() as f64, size.height() as f64);
    let s = opts.scale.filter(|s| s.is_finite()).map(|s| s.clamp(0.05, 4.0)).unwrap_or(1.0) as f64;
    // the size limit applies to the turned picture
    let quarter = matches!(opts.rotate.map(|r| r % 360), Some(90) | Some(270));
    let (mut w, mut h) = (bw * s, bh * s);
    let (rw, rh) = if quarter { (h, w) } else { (w, h) };
    let mut fit = 1.0f64;
    if let Some(m) = opts.max_width.filter(|m| *m > 0) {
        fit = fit.min(m as f64 / rw);
    }
    if let Some(m) = opts.max_height.filter(|m| *m > 0) {
        fit = fit.min(m as f64 / rh);
    }
    w *= fit;
    h *= fit;
    if to == "ico" {
        let largest = *ico_sizes(opts).last().unwrap_or(&256) as f64;
        let r = largest / w.max(h);
        if r > 1.0 {
            w *= r;
            h *= r;
        }
    }
    let cap = (SVG_MAX_SIDE as f64 / w.max(h)).min(((MAX_PIXELS / 4) as f64 / (w * h)).sqrt());
    if cap < 1.0 {
        w *= cap;
        h *= cap;
    }
    let (pw, ph) = ((w.round() as u32).max(1), (h.round() as u32).max(1));
    let mut pixmap = tiny_skia::Pixmap::new(pw, ph).ok_or("too_big")?;
    let transform = tiny_skia::Transform::from_scale((pw as f64 / bw) as f32, (ph as f64 / bh) as f32);
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    RgbaImage::from_raw(pw, ph, pixmap.take_demultiplied()).ok_or_else(|| "bad_input: the SVG could not be drawn".into())
}

fn limits() -> Limits {
    let mut l = Limits::default();
    l.max_alloc = Some(MAX_ALLOC);
    l
}

pub(crate) fn read_err(e: ImageError) -> String {
    match e {
        ImageError::Limits(_) => "too_big".into(),
        ImageError::IoError(e) => util::err("read", e),
        e => util::err("bad_input", e),
    }
}

fn write_err(e: ImageError) -> String {
    match e {
        ImageError::Limits(_) => "too_big".into(),
        ImageError::IoError(e) => util::err("write", e),
        e => util::err("bad_input", e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    pub(crate) fn run(req: &Request) -> Result<Outcome> {
        let cancel = AtomicBool::new(false);
        let mut progress = |_p: f32| {};
        let mut ctx = Ctx { progress: &mut progress, cancel: &cancel, ffmpeg: None };
        crate::convert(req, &mut ctx)
    }

    fn req(input: &Path, output: &Path, to: &str, opts: Options) -> Request {
        Request { inputs: vec![input.to_path_buf()], output: output.to_path_buf(), to: to.into(), opts }
    }

    /// 40x20: left half opaque red, right half transparent.
    fn sample() -> RgbaImage {
        RgbaImage::from_fn(40, 20, |x, _| if x < 20 { Rgba([255, 0, 0, 255]) } else { Rgba([0, 0, 0, 0]) })
    }

    fn png_bytes(img: &RgbaImage) -> Vec<u8> {
        let mut v = Vec::new();
        DynamicImage::ImageRgba8(img.clone()).write_to(&mut Cursor::new(&mut v), ImageFormat::Png).unwrap();
        v
    }

    #[test]
    fn every_target_from_png_with_alpha() {
        let d = tempfile::tempdir().unwrap();
        let input = d.path().join("in.png");
        std::fs::write(&input, png_bytes(&sample())).unwrap();
        for to in ["png", "jpg", "webp", "gif", "bmp", "ico", "tiff", "tga", "qoi"] {
            let out = d.path().join(format!("out.{to}"));
            let o = run(&req(&input, &out, to, Options::default())).unwrap_or_else(|e| panic!("{to}: {e}"));
            assert_eq!(o.bytes, std::fs::metadata(&out).unwrap().len());
            assert!(!util::temp_for(&out).exists());
            let back = image::ImageReader::open(&out).unwrap().with_guessed_format().unwrap().decode().unwrap();
            if to == "ico" {
                // the largest entry is read: 256 square, the picture centred with transparent bands
                assert_eq!((back.width(), back.height()), (256, 256), "{to}");
                let px = back.to_rgba8();
                assert_eq!(px.get_pixel(128, 10)[3], 0, "above the picture");
                assert_eq!(px.get_pixel(20, 128).0, [255, 0, 0, 255]);
                continue;
            }
            assert_eq!((back.width(), back.height()), (40, 20), "{to}");
            let px = back.to_rgba8();
            let left = px.get_pixel(5, 10);
            assert!(left[0] > 200 && left[1] < 60 && left[2] < 60, "{to}: {left:?}");
            let right = px.get_pixel(35, 10);
            match to {
                // no transparency: white background
                "jpg" | "bmp" => assert!(right[0] > 240 && right[1] > 240 && right[2] > 240, "{to}: {right:?}"),
                _ => assert_eq!(right[3], 0, "{to}: transparency kept"),
            }
        }
    }

    #[test]
    fn background_and_quality() {
        let d = tempfile::tempdir().unwrap();
        let input = d.path().join("in.png");
        std::fs::write(&input, png_bytes(&sample())).unwrap();
        let out = d.path().join("out.jpg");
        let opts = Options { background: Some("#0000FF".into()), quality: Some(95), ..Default::default() };
        run(&req(&input, &out, "jpg", opts)).unwrap();
        let px = image::open(&out).unwrap().to_rgb8();
        let p = px.get_pixel(35, 10);
        assert!(p[2] > 200 && p[0] < 50, "{p:?}");
        assert_eq!(background(&Options { background: Some("nonsense".into()), ..Default::default() }), [255; 3]);
        assert_eq!(background(&Options { background: Some("#f80".into()), ..Default::default() }), [255, 136, 0]);
    }

    #[test]
    fn rotate_scale_and_fit() {
        let d = tempfile::tempdir().unwrap();
        let input = d.path().join("in.png");
        std::fs::write(&input, png_bytes(&sample())).unwrap();
        // turned: 20x40; scaled x2: 40x80; fitted in 1000x40: 20x40
        let out = d.path().join("a.png");
        let opts = Options { rotate: Some(90), scale: Some(2.0), max_height: Some(40), max_width: Some(1000), ..Default::default() };
        run(&req(&input, &out, "png", opts)).unwrap();
        let img = image::open(&out).unwrap().to_rgba8();
        assert_eq!(img.dimensions(), (20, 40));
        // turned clockwise: the red left half is now on top
        assert_eq!(img.get_pixel(10, 5).0, [255, 0, 0, 255]);
        assert_eq!(img.get_pixel(10, 35)[3], 0);
        // the limit never enlarges
        let out = d.path().join("b.png");
        run(&req(&input, &out, "png", Options { max_width: Some(4000), ..Default::default() })).unwrap();
        assert_eq!(image::open(&out).unwrap().width(), 40);
    }

    /// A JPEG with an EXIF block saying "turn 90° clockwise to view" (orientation 6), made by hand.
    fn jpeg_with_orientation_6(img: &image::RgbImage) -> Vec<u8> {
        let mut jpg = Vec::new();
        JpegEncoder::new_with_quality(&mut jpg, 95).encode_image(img).unwrap();
        let mut tiff = b"MM\0\x2A\0\0\0\x08".to_vec();
        tiff.extend([0, 1]); // one entry
        tiff.extend([0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, 6, 0, 0]); // Orientation, SHORT, 1, value 6
        tiff.extend([0, 0, 0, 0]); // no next IFD
        let mut app1 = b"Exif\0\0".to_vec();
        app1.extend(tiff);
        let len = (app1.len() + 2) as u16;
        let mut out = vec![0xFF, 0xD8, 0xFF, 0xE1];
        out.extend(len.to_be_bytes());
        out.extend(app1);
        out.extend(&jpg[2..]);
        out
    }

    #[test]
    fn jpeg_orientation_is_applied() {
        let d = tempfile::tempdir().unwrap();
        // 64x32, left half red, right half blue
        let img = image::RgbImage::from_fn(64, 32, |x, _| if x < 32 { image::Rgb([255, 0, 0]) } else { image::Rgb([0, 0, 255]) });
        let input = d.path().join("photo.jpg");
        std::fs::write(&input, jpeg_with_orientation_6(&img)).unwrap();
        let out = d.path().join("upright.png");
        run(&req(&input, &out, "png", Options::default())).unwrap();
        let back = image::open(&out).unwrap().to_rgb8();
        assert_eq!(back.dimensions(), (32, 64));
        // turned clockwise: the left (red) half ends on top
        let top = back.get_pixel(16, 8);
        let bottom = back.get_pixel(16, 56);
        assert!(top[0] > 200 && top[2] < 60, "{top:?}");
        assert!(bottom[2] > 200 && bottom[0] < 60, "{bottom:?}");
    }

    #[test]
    fn svg_to_png() {
        let d = tempfile::tempdir().unwrap();
        let input = d.path().join("drawing.svg");
        std::fs::write(
            &input,
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="50"><rect x="0" y="0" width="50" height="50" fill="#00ff00"/><text x="60" y="30" font-size="12">Hi</text></svg>"##,
        )
        .unwrap();
        let out = d.path().join("drawing.png");
        run(&req(&input, &out, "png", Options::default())).unwrap();
        let img = image::open(&out).unwrap().to_rgba8();
        assert_eq!(img.dimensions(), (100, 50));
        assert_eq!(img.get_pixel(25, 25).0, [0, 255, 0, 255]);
        assert_eq!(img.get_pixel(90, 5)[3], 0);
        // drawn directly at the limit's size
        let out = d.path().join("small.png");
        run(&req(&input, &out, "png", Options { max_width: Some(40), ..Default::default() })).unwrap();
        assert_eq!(image::open(&out).unwrap().to_rgba8().dimensions(), (40, 20));
    }

    #[test]
    fn ico_sizes_are_honoured() {
        let d = tempfile::tempdir().unwrap();
        let input = d.path().join("in.png");
        std::fs::write(&input, png_bytes(&sample())).unwrap();
        let out = d.path().join("app.ico");
        let opts = Options { ico_sizes: Some(vec![48, 16, 300, 32, 16]), ..Default::default() };
        run(&req(&input, &out, "ico", opts)).unwrap();
        let bytes = std::fs::read(&out).unwrap();
        // ICONDIR: reserved, type 1, count; then 16-byte entries whose first byte is the width
        assert_eq!(u16::from_le_bytes([bytes[4], bytes[5]]), 3);
        let widths: Vec<u8> = (0..3).map(|i| bytes[6 + 16 * i]).collect();
        assert_eq!(widths, vec![16, 32, 48]);
        assert_eq!(ico_sizes(&Options::default()), vec![16, 32, 48, 256]);
    }

    #[test]
    fn animated_gif() {
        let d = tempfile::tempdir().unwrap();
        let input = d.path().join("anim.gif");
        {
            let f = std::fs::File::create(&input).unwrap();
            let mut enc = GifEncoder::new(f);
            enc.set_repeat(Repeat::Infinite).unwrap();
            for c in [[255, 0, 0, 255], [0, 0, 255, 255], [0, 255, 0, 255]] {
                enc.encode_frame(Frame::new(RgbaImage::from_pixel(16, 16, Rgba(c)))).unwrap();
            }
        }
        // into a GIF, smaller: every frame kept
        let out = d.path().join("small.gif");
        let o = run(&req(&input, &out, "gif", Options { max_width: Some(8), ..Default::default() })).unwrap();
        assert!(o.note.is_none());
        let frames = GifDecoder::new(std::io::BufReader::new(std::fs::File::open(&out).unwrap()))
            .unwrap()
            .into_frames()
            .collect_frames()
            .unwrap();
        assert_eq!(frames.len(), 3);
        assert_eq!(frames[0].buffer().dimensions(), (8, 8));
        // into a PNG: the first frame, and a note
        let out = d.path().join("first.png");
        let o = run(&req(&input, &out, "png", Options::default())).unwrap();
        assert_eq!(o.note.as_deref(), Some("Only the first frame was kept"));
        let p = image::open(&out).unwrap().to_rgba8();
        assert!(p.get_pixel(3, 3)[0] > 200);
    }

    #[test]
    fn sixteen_bit_and_hdr() {
        let img16 = DynamicImage::ImageRgb16(image::ImageBuffer::from_pixel(2, 2, image::Rgb([65535u16, 0, 32768])));
        let p = to_8bit(img16).to_rgb8();
        assert_eq!(p.get_pixel(0, 0).0, [255, 0, 128]);
        let hdr = DynamicImage::ImageRgb32F(image::ImageBuffer::from_pixel(1, 1, image::Rgb([4.0f32, 0.0, 0.214])));
        let p = to_8bit(hdr);
        assert!(matches!(p, DynamicImage::ImageRgb8(_)));
        let px = p.to_rgb8().get_pixel(0, 0).0;
        assert_eq!(px[0], 255);
        assert_eq!(px[1], 0);
        assert!((125..=130).contains(&px[2]), "linear 0.214 is about sRGB 128: {px:?}");
    }

    #[test]
    fn exists_and_cancelled() {
        let d = tempfile::tempdir().unwrap();
        let input = d.path().join("in.png");
        std::fs::write(&input, png_bytes(&sample())).unwrap();
        let out = d.path().join("taken.jpg");
        std::fs::write(&out, b"mine").unwrap();
        assert_eq!(run(&req(&input, &out, "jpg", Options::default())).unwrap_err(), "exists");
        assert_eq!(std::fs::read(&out).unwrap(), b"mine");

        let out = d.path().join("never.jpg");
        let cancel = AtomicBool::new(true);
        let mut progress = |_p: f32| {};
        let mut ctx = Ctx { progress: &mut progress, cancel: &cancel, ffmpeg: None };
        assert_eq!(crate::convert(&req(&input, &out, "jpg", Options::default()), &mut ctx).unwrap_err(), "cancelled");
        assert!(!out.exists());
        assert!(!util::temp_for(&out).exists());
    }

    #[test]
    fn garbage_is_refused_without_panic() {
        let d = tempfile::tempdir().unwrap();
        let input = d.path().join("bad.png");
        std::fs::write(&input, b"\x89PNG\r\n\x1a\nnot really").unwrap();
        let e = run(&req(&input, &d.path().join("x.jpg"), "jpg", Options::default())).unwrap_err();
        assert!(e.starts_with("bad_input") || e.starts_with("read"), "{e}");
        let input = d.path().join("bad.svg");
        std::fs::write(&input, b"<svg nope").unwrap();
        let e = run(&req(&input, &d.path().join("y.png"), "png", Options::default())).unwrap_err();
        assert!(e.starts_with("bad_input"), "{e}");
    }
}

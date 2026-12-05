// StellarConvert · iPhone photos (HEIC/HEIF), decoded by the system itself. No HEIF or HEVC decoder is shipped with
// the app. On Windows the Windows Imaging Component (WIC) uses Microsoft's own codecs, "HEIF Image Extensions" (free,
// in the Microsoft Store and already on most Windows 11 PCs) and, for the HEVC pictures most phones take, "HEVC Video
// Extensions". On macOS `sips`, which comes with the system, decodes them. On Linux there is no codec StellarConvert
// can count on: "unsupported".
//
// `decode_path` gives a JPEG of the picture at high quality; jobs.rs writes it to a temporary file and the engine
// converts that like any JPEG. Errors: "no_heif" (Windows has no HEIF decoder), "no_codec:<hresult>" (the container
// was read but its picture could not be decoded: usually HEVC Video Extensions are missing, or the file is damaged),
// "too_big", "bad_image", "unsupported", "wic:<hresult>", "sips: ...".

use std::path::Path;

/// The biggest picture decoded (pixels): 300 megapixels, far over any phone's, and about 900 MB while it is converted.
#[cfg(windows)]
const MAX_PIXELS: u64 = 300_000_000;

/// The picture in this HEIC file, as a JPEG.
pub fn decode_path(path: &Path) -> Result<Vec<u8>, String> {
    let md = std::fs::metadata(path).map_err(|e| format!("read: {e}"))?;
    if md.len() > 512 * 1024 * 1024 {
        return Err("too_big".into());
    }
    decode(path)
}

#[cfg(target_os = "macos")]
fn decode(path: &Path) -> Result<Vec<u8>, String> {
    let dir = std::env::temp_dir().join(format!("stellarconvert-heic-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0)));
    std::fs::create_dir_all(&dir).map_err(|e| format!("sips: {e}"))?;
    let out = dir.join("photo.jpg");
    let res = std::process::Command::new("/usr/bin/sips")
        .args(["-s", "format", "jpeg", "-s", "formatOptions", "best"])
        .arg(path)
        .arg("--out")
        .arg(&out)
        .output();
    let bytes = match res {
        Ok(o) if o.status.success() => std::fs::read(&out).map_err(|e| format!("sips: {e}")),
        Ok(o) => Err(format!("sips: {}", String::from_utf8_lossy(&o.stderr).trim())),
        Err(e) => Err(format!("sips: {e}")),
    };
    let _ = std::fs::remove_dir_all(&dir);
    bytes
}

#[cfg(not(any(windows, target_os = "macos")))]
fn decode(_: &Path) -> Result<Vec<u8>, String> {
    Err("unsupported".into())
}

#[cfg(windows)]
fn decode(path: &Path) -> Result<Vec<u8>, String> {
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
    /* COM for this thread (a worker of the conversion pool); undone only if this call did it */
    struct Com(bool);
    impl Drop for Com {
        fn drop(&mut self) {
            if self.0 {
                unsafe { CoUninitialize() }
            }
        }
    }
    let bytes = std::fs::read(path).map_err(|e| format!("read: {e}"))?;
    let _com = Com(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok());
    unsafe { wic(&bytes) }
}

#[cfg(windows)]
unsafe fn wic(bytes: &[u8]) -> Result<Vec<u8>, String> {
    use windows::core::HRESULT;
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::Graphics::Imaging::*;
    use windows::Win32::System::Com::StructuredStorage::{CreateStreamOnHGlobal, IPropertyBag2};
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER, STREAM_SEEK_END, STREAM_SEEK_SET};

    /* WINCODEC_ERR_COMPONENTNOTFOUND: no decoder for this container on this PC */
    const NOT_FOUND: HRESULT = HRESULT(0x88982F50u32 as i32);
    let fail = |e: windows::core::Error| format!("wic:{:08x}", e.code().0 as u32);
    let codec = |e: windows::core::Error| format!("no_codec:{:08x}", e.code().0 as u32);

    let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).map_err(fail)?;
    /* the bytes as a stream in memory (also a photo inside an archive or an e-mail, which has no path) */
    let input = CreateStreamOnHGlobal(HGLOBAL::default(), true).map_err(fail)?;
    let mut written = 0u32;
    input.Write(bytes.as_ptr() as *const _, bytes.len() as u32, Some(&mut written as *mut u32)).ok().map_err(fail)?;
    input.Seek(0, STREAM_SEEK_SET, None).map_err(fail)?;
    let decoder = factory
        .CreateDecoderFromStream(&input, std::ptr::null(), WICDecodeMetadataCacheOnDemand)
        .map_err(|e| if e.code() == NOT_FOUND { "no_heif".to_string() } else { codec(e) })?;
    let frame = decoder.GetFrame(0).map_err(codec)?;
    let (mut w, mut h) = (0u32, 0u32);
    frame.GetSize(&mut w, &mut h).map_err(codec)?;
    if w == 0 || h == 0 {
        return Err("bad_image".into());
    }
    if (w as u64) * (h as u64) > MAX_PIXELS {
        return Err("too_big".into());
    }
    /* 8-bit BGR, what the JPEG encoder takes (a 10-bit HDR photo is brought down to it by WIC) */
    let conv = factory.CreateFormatConverter().map_err(fail)?;
    conv.Initialize(&frame, &GUID_WICPixelFormat24bppBGR, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom).map_err(codec)?;

    let out = CreateStreamOnHGlobal(HGLOBAL::default(), true).map_err(fail)?;
    let encoder = factory.CreateEncoder(&GUID_ContainerFormatJpeg, std::ptr::null()).map_err(fail)?;
    encoder.Initialize(&out, WICBitmapEncoderNoCache).map_err(fail)?;
    let mut fe: Option<IWICBitmapFrameEncode> = None;
    let mut bag: Option<IPropertyBag2> = None;
    encoder.CreateNewFrame(&mut fe, &mut bag).map_err(fail)?;
    let fe = fe.ok_or_else(|| "wic:frame".to_string())?;
    /* (the encoder's own quality, 0.9: the engine converts from this copy) */
    fe.Initialize(bag.as_ref()).map_err(fail)?;
    fe.SetSize(w, h).map_err(fail)?;
    let mut fmt = GUID_WICPixelFormat24bppBGR;
    fe.SetPixelFormat(&mut fmt).map_err(fail)?;
    /* the picture is decoded here: a missing HEVC decoder fails now */
    fe.WriteSource(&conv, std::ptr::null()).map_err(codec)?;
    fe.Commit().map_err(codec)?;
    encoder.Commit().map_err(fail)?;

    let mut end = 0u64;
    out.Seek(0, STREAM_SEEK_END, Some(&mut end as *mut u64)).map_err(fail)?;
    out.Seek(0, STREAM_SEEK_SET, None).map_err(fail)?;
    if end == 0 || end > u32::MAX as u64 {
        return Err("bad_image".into());
    }
    let mut buf = vec![0u8; end as usize];
    let mut read = 0u32;
    out.Read(buf.as_mut_ptr() as *mut _, end as u32, Some(&mut read as *mut u32)).ok().map_err(fail)?;
    buf.truncate(read as usize);
    Ok(buf)
}

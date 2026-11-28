//! Icons as straight (not premultiplied) BGRA pixels: window icons, shell item icons (apps, files), and PNG out
//! through WIC for probes.
use crate::util::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Interface, PCWSTR};

#[derive(Clone, Debug)]
pub struct Image {
    pub w: u32,
    pub h: u32,
    /// BGRA, top row first, straight alpha
    pub px: Vec<u8>,
}

impl Image {
    pub fn opaque_pixels(&self) -> usize {
        self.px.chunks_exact(4).filter(|p| p[3] > 0).count()
    }
}

/// The icon a window shows: WM_GETICON (answered within 100 ms or skipped), then the class icon, then the exe's.
pub fn window_icon(h: HWND) -> Option<HICON> {
    unsafe {
        for kind in [ICON_BIG, ICON_SMALL2, ICON_SMALL] {
            let mut r = 0usize;
            if SendMessageTimeoutW(h, WM_GETICON, WPARAM(kind as usize), LPARAM(0), SMTO_ABORTIFHUNG | SMTO_BLOCK, 100, Some(&mut r)).0 != 0 && r != 0 {
                return Some(HICON(r as *mut _));
            }
        }
        for idx in [GCLP_HICON, GCLP_HICONSM] {
            let r = GetClassLongPtrW(h, idx);
            if r != 0 {
                return Some(HICON(r as *mut _));
            }
        }
    }
    None
}

fn dib(dc: HDC, w: i32, h: i32) -> Option<(HBITMAP, *mut u8)> {
    let bi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() },
        ..Default::default()
    };
    let mut bits = std::ptr::null_mut();
    let bmp = unsafe { CreateDIBSection(Some(dc), &bi, DIB_RGB_COLORS, &mut bits, None, 0) }.ok()?;
    Some((bmp, bits as *mut u8))
}

/// Draw an icon at `size` on black and on white; the difference gives exact alpha for every kind of icon
/// (32-bit with alpha, or old ones with a mask).
pub fn hicon_to_image(icon: HICON, size: u32) -> Option<Image> {
    let s = size as i32;
    let n = (size * size * 4) as usize;
    unsafe {
        let dc = CreateCompatibleDC(None);
        let mut out = vec![];
        for bg in [0u8, 255u8] {
            let (bmp, bits) = dib(dc, s, s)?;
            let old = SelectObject(dc, bmp.into());
            std::ptr::write_bytes(bits, bg, n);
            let _ = DrawIconEx(dc, 0, 0, icon, s, s, 0, None, DI_NORMAL);
            out.push(std::slice::from_raw_parts(bits, n).to_vec());
            SelectObject(dc, old);
            let _ = DeleteObject(bmp.into());
        }
        let _ = DeleteDC(dc);
        let (b, w) = (&out[0], &out[1]);
        let mut px = vec![0u8; n];
        for i in (0..n).step_by(4) {
            // alpha = 255 - (white - black); colour = black / alpha
            let a = 255 - (w[i + 1] as i32 - b[i + 1] as i32).clamp(0, 255);
            px[i + 3] = a as u8;
            if a > 0 {
                for c in 0..3 {
                    px[i + c] = ((b[i + c] as i32 * 255 + a / 2) / a).min(255) as u8;
                }
            }
        }
        Some(Image { w: size, h: size, px })
    }
}

/// Icon of a shell item (a file path, or "shell:AppsFolder\<id>" for an app) at `size`.
pub fn shell_icon(parsing_name: &str, size: u32) -> Option<Image> {
    unsafe {
        let wn = wide(parsing_name);
        let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(wn.as_ptr()), None).ok()?;
        let f: IShellItemImageFactory = item.cast().ok()?;
        let bmp = f.GetImage(SIZE { cx: size as i32, cy: size as i32 }, SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK).ok()?;
        let img = hbitmap_to_image(bmp);
        let _ = DeleteObject(bmp.into());
        img
    }
}

/// Icon of an exe or any file by path, through the shell.
pub fn file_icon(path: &str, size: u32) -> Option<Image> {
    shell_icon(path, size)
}

/// A picture file scaled to cover `w` x `h` (cropped to the middle), as straight BGRA: wallpaper thumbnails.
/// Decoding a 4K picture takes ~50 ms: call it on a worker, with COM initialised.
pub fn picture_thumb(path: &str, w: u32, h: u32) -> Option<Image> {
    use windows::Win32::Graphics::Imaging::*;
    use windows::Win32::System::Com::*;
    unsafe {
        let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let wp = wide(path);
        let dec = f.CreateDecoderFromFilename(PCWSTR(wp.as_ptr()), None, windows::Win32::Foundation::GENERIC_READ, WICDecodeMetadataCacheOnDemand).ok()?;
        let frame = dec.GetFrame(0).ok()?;
        let (mut sw, mut sh) = (0u32, 0u32);
        frame.GetSize(&mut sw, &mut sh).ok()?;
        if sw == 0 || sh == 0 {
            return None;
        }
        // cover: scale so both sides reach the box, then crop the middle
        let k = (w as f64 / sw as f64).max(h as f64 / sh as f64);
        let (tw, th) = (((sw as f64 * k).round() as u32).max(w), ((sh as f64 * k).round() as u32).max(h));
        let sc = f.CreateBitmapScaler().ok()?;
        sc.Initialize(&frame, tw, th, WICBitmapInterpolationModeFant).ok()?;
        let clip = f.CreateBitmapClipper().ok()?;
        let rect = WICRect { X: ((tw - w) / 2) as i32, Y: ((th - h) / 2) as i32, Width: w as i32, Height: h as i32 };
        clip.Initialize(&sc, &rect).ok()?;
        let conv = f.CreateFormatConverter().ok()?;
        conv.Initialize(&clip, &GUID_WICPixelFormat32bppBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeMedianCut).ok()?;
        let mut px = vec![0u8; (w * h * 4) as usize];
        conv.CopyPixels(std::ptr::null(), w * 4, &mut px).ok()?;
        Some(Image { w, h, px })
    }
}

/// A 32-bit HBITMAP from the shell (premultiplied alpha) to straight BGRA.
pub fn hbitmap_to_image(bmp: HBITMAP) -> Option<Image> {
    unsafe {
        let mut bm = BITMAP::default();
        if GetObjectW(bmp.into(), size_of::<BITMAP>() as i32, Some(&mut bm as *mut _ as *mut _)) == 0 {
            return None;
        }
        let (w, h) = (bm.bmWidth, bm.bmHeight.abs());
        let mut bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() },
            ..Default::default()
        };
        let mut px = vec![0u8; (w * h * 4) as usize];
        let dc = GetDC(None);
        let got = GetDIBits(dc, bmp, 0, h as u32, Some(px.as_mut_ptr() as *mut _), &mut bi, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        if got == 0 {
            return None;
        }
        let has_alpha = px.chunks_exact(4).any(|p| p[3] != 0);
        for p in px.chunks_exact_mut(4) {
            if !has_alpha {
                p[3] = 255;
            } else if p[3] > 0 && p[3] < 255 {
                let a = p[3] as u32;
                for c in 0..3 {
                    p[c] = ((p[c] as u32 * 255 + a / 2) / a).min(255) as u8;
                }
            }
        }
        Some(Image { w: w as u32, h: h as u32, px })
    }
}

/// Save as PNG with WIC (for probes and screenshots).
pub fn save_png(img: &Image, path: &str) -> Res<()> {
    use windows::Win32::Graphics::Imaging::*;
    use windows::Win32::System::Com::*;
    let _com = Com::init();
    unsafe {
        let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).map_err(|e| e.message())?;
        let stream = f.CreateStream().map_err(|e| e.message())?;
        let wp = wide(path);
        stream.InitializeFromFilename(PCWSTR(wp.as_ptr()), GENERIC_WRITE.0).map_err(|e| e.message())?;
        let enc = f.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null()).map_err(|e| e.message())?;
        enc.Initialize(&stream, WICBitmapEncoderNoCache).map_err(|e| e.message())?;
        let mut frame = None;
        enc.CreateNewFrame(&mut frame, std::ptr::null_mut()).map_err(|e| e.message())?;
        let frame = frame.ok_or("no frame")?;
        frame.Initialize(None).map_err(|e| e.message())?;
        frame.SetSize(img.w, img.h).map_err(|e| e.message())?;
        let mut fmt = GUID_WICPixelFormat32bppBGRA;
        frame.SetPixelFormat(&mut fmt).map_err(|e| e.message())?;
        frame.WritePixels(img.h, img.w * 4, &img.px).map_err(|e| e.message())?;
        frame.Commit().map_err(|e| e.message())?;
        enc.Commit().map_err(|e| e.message())?;
    }
    Ok(())
}

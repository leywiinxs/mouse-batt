//! Generador nativo en memoria (GDI32 + User32) de iconos para la bandeja del sistema:
//! - Modo por defecto (`IconMode::Battery`): batería horizontal estilo Windows 11 alineada a píxeles
//!   con soporte DPI (`GetSystemMetricsForDpi`), terminal a la derecha y barra proporcional 0-100%.
//! - Modo alternativo (`IconMode::Numeric`): porcentaje numérico nítido con Segoe UI Bold.
//! - Libera todos los objetos GDI tras crear el `HICON` (0 fugas de handles, 0 MB VRAM).

use std::ffi::c_void;
use std::mem;

type Bool = i32;
type Dword = u32;
type Uint = u32;
type Handle = *mut c_void;
type Hdc = *mut c_void;
type Hbitmap = *mut c_void;
type Hfont = *mut c_void;
type Hgdiobj = *mut c_void;
pub type Hicon = *mut c_void;

const SM_CXSMICON: i32 = 49;
const BI_RGB: Dword = 0;
const DIB_RGB_COLORS: u32 = 0;
const TRANSPARENT: i32 = 1;
const FW_BOLD: i32 = 700;
const FW_EXTRABOLD: i32 = 800;
const DEFAULT_CHARSET: Dword = 1;
const OUT_TT_PRECIS: Dword = 4;
const CLIP_DEFAULT_PRECIS: Dword = 0;
const ANTIALIASED_QUALITY: Dword = 4;
const DEFAULT_PITCH: Dword = 0;
const DT_CENTER: u32 = 0x0000_0001;
const DT_VCENTER: u32 = 0x0000_0004;
const DT_SINGLELINE: u32 = 0x0000_0020;
const DT_NOPREFIX: u32 = 0x0000_0800;

#[repr(C)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
struct BitmapInfoHeader {
    bi_size: Dword,
    bi_width: i32,
    bi_height: i32,
    bi_planes: u16,
    bi_bit_count: u16,
    bi_compression: Dword,
    bi_size_image: Dword,
    bi_x_pels_per_meter: i32,
    bi_y_pels_per_meter: i32,
    bi_clr_used: Dword,
    bi_clr_important: Dword,
}

#[repr(C)]
struct BitmapInfo {
    bmi_header: BitmapInfoHeader,
    bmi_colors: [u32; 1],
}

#[repr(C)]
struct IconInfo {
    f_icon: Bool,
    x_hotspot: Dword,
    y_hotspot: Dword,
    hbm_mask: Hbitmap,
    hbm_color: Hbitmap,
}

#[link(name = "user32")]
unsafe extern "system" {
    fn GetDpiForSystem() -> Uint;
    fn GetSystemMetrics(n_index: i32) -> i32;
    fn GetSystemMetricsForDpi(n_index: i32, dpi: Uint) -> i32;
    fn DrawTextW(
        hdc: Hdc,
        lpch_text: *const u16,
        cch_text: i32,
        lprc: *mut Rect,
        format: u32,
    ) -> i32;
    fn CreateIconIndirect(piconinfo: *const IconInfo) -> Hicon;
    pub fn DestroyIcon(h_icon: Hicon) -> Bool;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateCompatibleDC(hdc: Hdc) -> Hdc;
    fn DeleteDC(hdc: Hdc) -> Bool;
    fn SelectObject(hdc: Hdc, h: Hgdiobj) -> Hgdiobj;
    fn DeleteObject(ho: Hgdiobj) -> Bool;
    fn CreateDIBSection(
        hdc: Hdc,
        lpbmi: *const BitmapInfo,
        usage: u32,
        ppv_bits: *mut *mut c_void,
        h_section: Handle,
        offset: Dword,
    ) -> Hbitmap;
    fn CreateBitmap(
        n_width: i32,
        n_height: i32,
        n_planes: u32,
        n_bit_count: u32,
        lp_bits: *const c_void,
    ) -> Hbitmap;
    fn CreateFontW(
        c_height: i32,
        c_width: i32,
        c_escapement: i32,
        c_orientation: i32,
        c_weight: i32,
        b_italic: Dword,
        b_underline: Dword,
        b_strike_out: Dword,
        i_char_set: Dword,
        i_out_precision: Dword,
        i_clip_precision: Dword,
        i_quality: Dword,
        i_pitch_and_family: Dword,
        psz_face_name: *const u16,
    ) -> Hfont;
    fn SetBkMode(hdc: Hdc, mode: i32) -> i32;
    fn SetTextColor(hdc: Hdc, color: Dword) -> Dword;
    fn GdiFlush() -> Bool;
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum IconMode {
    Battery,
    Numeric,
}

#[derive(Clone, Copy)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

const COLOR_WHITE: Rgb = Rgb {
    r: 245,
    g: 245,
    b: 250,
};
const COLOR_AMBER: Rgb = Rgb {
    r: 250,
    g: 204,
    b: 21,
};
const COLOR_RED: Rgb = Rgb {
    r: 244,
    g: 63,
    b: 94,
};
const COLOR_DIM_OUTLINE: Rgb = Rgb {
    r: 132,
    g: 136,
    b: 148,
};
const COLOR_DIM_FILL: Rgb = Rgb {
    r: 108,
    g: 112,
    b: 124,
};

fn tray_icon_size() -> i32 {
    let dpi = unsafe { GetDpiForSystem() };
    let sm = if dpi > 0 {
        unsafe { GetSystemMetricsForDpi(SM_CXSMICON, dpi) }
    } else {
        unsafe { GetSystemMetrics(SM_CXSMICON) }
    };
    if sm >= 16 { sm.min(64) } else { 16 }
}

fn fill_color_for(pct: Option<u8>, dimmed: bool) -> Rgb {
    if dimmed {
        return COLOR_DIM_FILL;
    }
    match pct {
        Some(p) if p <= 15 => COLOR_RED,
        Some(p) if p <= 25 => COLOR_AMBER,
        Some(_) => COLOR_WHITE,
        None => COLOR_DIM_FILL,
    }
}

fn outline_color_for(pct: Option<u8>, dimmed: bool) -> Rgb {
    if dimmed {
        return COLOR_DIM_OUTLINE;
    }
    match pct {
        Some(p) if p <= 15 => COLOR_RED,
        Some(_) => COLOR_WHITE,
        None => COLOR_DIM_OUTLINE,
    }
}

/// Crea el `HICON` correspondiente al modo seleccionado (`Battery` por defecto o `Numeric`).
pub fn create_tray_icon(mode: IconMode, pct: Option<u8>, dimmed: bool) -> Option<Hicon> {
    match mode {
        IconMode::Battery => create_battery_icon(pct, dimmed),
        IconMode::Numeric => {
            let text = match pct {
                Some(p) => p.to_string(),
                None => "--".to_string(),
            };
            let col = if dimmed {
                COLOR_DIM_OUTLINE
            } else {
                fill_color_for(pct, false)
            };
            create_numeric_icon(&text, col)
        }
    }
}

fn create_dib_32(hdc: Hdc, size: i32) -> Option<(Hbitmap, *mut u8)> {
    let bmi = BitmapInfo {
        bmi_header: BitmapInfoHeader {
            bi_size: mem::size_of::<BitmapInfoHeader>() as Dword,
            bi_width: size,
            bi_height: -size, // top-down
            bi_planes: 1,
            bi_bit_count: 32,
            bi_compression: BI_RGB,
            bi_size_image: 0,
            bi_x_pels_per_meter: 0,
            bi_y_pels_per_meter: 0,
            bi_clr_used: 0,
            bi_clr_important: 0,
        },
        bmi_colors: [0],
    };

    let mut bits_ptr: *mut c_void = std::ptr::null_mut();
    let hbm = unsafe {
        CreateDIBSection(
            hdc,
            &bmi,
            DIB_RGB_COLORS,
            &mut bits_ptr,
            std::ptr::null_mut(),
            0,
        )
    };
    if hbm.is_null() || bits_ptr.is_null() {
        None
    } else {
        Some((hbm, bits_ptr as *mut u8))
    }
}

fn finalize_hicon_from_dib(hbm_color: Hbitmap, size: i32) -> Option<Hicon> {
    // Máscara AND a 0 para que Windows utilice el canal alfa de 32 bits del hbmColor.
    let mask_row_bytes = (((size as usize) + 15) / 16) * 2;
    let mask_buf = vec![0u8; mask_row_bytes * (size as usize)];
    let hbm_mask = unsafe { CreateBitmap(size, size, 1, 1, mask_buf.as_ptr() as *const c_void) };
    if hbm_mask.is_null() {
        unsafe {
            DeleteObject(hbm_color);
        }
        return None;
    }

    let info = IconInfo {
        f_icon: 1,
        x_hotspot: 0,
        y_hotspot: 0,
        hbm_mask,
        hbm_color,
    };
    let hicon = unsafe { CreateIconIndirect(&info) };

    unsafe {
        DeleteObject(hbm_color);
        DeleteObject(hbm_mask);
    }

    if hicon.is_null() { None } else { Some(hicon) }
}

#[inline]
fn set_px(pixels: &mut [u8], size: i32, x: i32, y: i32, r: u8, g: u8, b: u8, a: u8) {
    if x < 0 || y < 0 || x >= size || y >= size {
        return;
    }
    let idx = ((y * size + x) * 4) as usize;
    // BGRA premultiplicado para iconos de 32 bits en Windows
    let af = a as f32 / 255.0;
    pixels[idx] = (b as f32 * af).round() as u8;
    pixels[idx + 1] = (g as f32 * af).round() as u8;
    pixels[idx + 2] = (r as f32 * af).round() as u8;
    pixels[idx + 3] = a;
}

/// Dibuja una batería horizontal nítida estilo Windows 11 alineada al tamaño exacto de píxeles DPI:
/// - Contorno limpio con esquinas suavizadas (1px en <=20px, 2px en >=24px)
/// - Terminal/polo derecho centrado verticalmente
/// - Barra interior proporcional al porcentaje real (0..100%)
fn create_battery_icon(pct: Option<u8>, dimmed: bool) -> Option<Hicon> {
    let size = tray_icon_size();
    let hdc = unsafe { CreateCompatibleDC(std::ptr::null_mut()) };
    if hdc.is_null() {
        return None;
    }

    let Some((hbm_color, bits_ptr)) = create_dib_32(hdc, size) else {
        unsafe {
            DeleteDC(hdc);
        }
        return None;
    };

    let pixel_count = (size * size) as usize;
    let pixels = unsafe { std::slice::from_raw_parts_mut(bits_ptr, pixel_count * 4) };
    pixels.fill(0);

    let outline = outline_color_for(pct, dimmed);
    let fill = fill_color_for(pct, dimmed);

    // Métricas exactas alineadas a píxeles según DPI (16px=100%, 20px=125%, 24px=150%, 32px=200%)
    let stroke: i32 = if size >= 24 { 2 } else { 1 };
    let pad_x: i32 = if size >= 24 { 1 } else { 0 };
    let cap_w: i32 = if size >= 24 { 2 } else { 1 };
    let cap_gap: i32 = if size >= 24 { 1 } else { 1 };

    let body_left = pad_x;
    let body_right = size - pad_x - cap_w - cap_gap; // exclusivo
    let body_h = ((size as f32 * 0.62).round() as i32).max(8);
    // Asegurar paridad con `size` para centrado vertical exacto sin medio píxel
    let body_h = if (size - body_h) % 2 != 0 {
        body_h + 1
    } else {
        body_h
    };
    let body_top = (size - body_h) / 2;
    let body_bottom = body_top + body_h; // exclusivo

    // 1. Fondo sutil oscuro semitransparente dentro de la silueta para legibilidad en barras claras/oscuras
    for y in (body_top + stroke)..(body_bottom - stroke) {
        for x in (body_left + stroke)..(body_right - stroke) {
            set_px(pixels, size, x, y, 16, 16, 20, 95);
        }
    }

    // 2. Contorno rectangular con esquinas recortadas 1px estilo Windows 11 Fluent
    let is_outer_corner = |x: i32, y: i32| -> bool {
        (x == body_left || x == body_right - 1) && (y == body_top || y == body_bottom - 1)
    };

    for y in body_top..body_bottom {
        for x in body_left..body_right {
            let on_border = x < body_left + stroke
                || x >= body_right - stroke
                || y < body_top + stroke
                || y >= body_bottom - stroke;
            if on_border {
                if is_outer_corner(x, y) {
                    // Suavizado sutil en las 4 esquinas exteriores
                    set_px(pixels, size, x, y, outline.r, outline.g, outline.b, 70);
                } else {
                    set_px(pixels, size, x, y, outline.r, outline.g, outline.b, 255);
                }
            }
        }
    }

    // 3. Terminal / polo derecho de la batería centrado verticalmente
    let cap_h = ((body_h as f32 * 0.42).round() as i32).max(4);
    let cap_h = if (body_h - cap_h) % 2 != 0 {
        cap_h + 1
    } else {
        cap_h
    };
    let cap_top = body_top + (body_h - cap_h) / 2;
    let cap_bottom = cap_top + cap_h;
    let cap_left = body_right + cap_gap;
    let cap_right = (cap_left + cap_w).min(size);

    for y in cap_top..cap_bottom {
        for x in cap_left..cap_right {
            set_px(pixels, size, x, y, outline.r, outline.g, outline.b, 255);
        }
    }

    // 4. Barra de relleno interior proporcional al porcentaje real (0..=100%)
    let inner_pad = 1;
    let fill_left = body_left + stroke + inner_pad;
    let fill_right_max = body_right - stroke - inner_pad;
    let fill_top = body_top + stroke + inner_pad;
    let fill_bottom = body_bottom - stroke - inner_pad;
    let max_fill_w = (fill_right_max - fill_left).max(0);

    if let Some(p) = pct {
        let clamped = p.min(100);
        if clamped > 0 && max_fill_w > 0 {
            let fill_w = ((clamped as f32 / 100.0) * max_fill_w as f32)
                .round()
                .clamp(1.0, max_fill_w as f32) as i32;
            let fill_right = fill_left + fill_w;
            for y in fill_top..fill_bottom {
                for x in fill_left..fill_right {
                    set_px(pixels, size, x, y, fill.r, fill.g, fill.b, 255);
                }
            }
        }
    }

    unsafe {
        DeleteDC(hdc);
    }

    finalize_hicon_from_dib(hbm_color, size)
}

/// Modo alternativo: porcentaje numérico nítido en memoria con Segoe UI Bold + halo oscuro de 1px.
fn create_numeric_icon(text: &str, color: Rgb) -> Option<Hicon> {
    let size = tray_icon_size().max(24);

    let hdc = unsafe { CreateCompatibleDC(std::ptr::null_mut()) };
    if hdc.is_null() {
        return None;
    }

    let Some((hbm_color, bits_ptr)) = create_dib_32(hdc, size) else {
        unsafe {
            DeleteDC(hdc);
        }
        return None;
    };

    let pixel_count = (size * size) as usize;
    let pixels = unsafe { std::slice::from_raw_parts_mut(bits_ptr, pixel_count * 4) };
    pixels.fill(0);

    let old_bmp = unsafe { SelectObject(hdc, hbm_color) };

    let (font_h, weight) = match text.len() {
        3 => (-(size as f32 * 0.62).round() as i32, FW_BOLD),
        2 => (-(size as f32 * 0.84).round() as i32, FW_EXTRABOLD),
        _ => (-(size as f32 * 0.88).round() as i32, FW_EXTRABOLD),
    };

    let face: Vec<u16> = "Segoe UI\0".encode_utf16().collect();
    let hfont = unsafe {
        CreateFontW(
            font_h,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_TT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            ANTIALIASED_QUALITY,
            DEFAULT_PITCH,
            face.as_ptr(),
        )
    };
    let old_font = if !hfont.is_null() {
        unsafe { SelectObject(hdc, hfont) }
    } else {
        std::ptr::null_mut()
    };

    unsafe {
        SetBkMode(hdc, TRANSPARENT);
        SetTextColor(hdc, 0x00FF_FFFF);
    }

    let wide_text: Vec<u16> = text.encode_utf16().collect();
    let mut rc = Rect {
        left: 0,
        top: 0,
        right: size,
        bottom: size,
    };
    unsafe {
        DrawTextW(
            hdc,
            wide_text.as_ptr(),
            wide_text.len() as i32,
            &mut rc,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        GdiFlush();
    }

    let mut cov = vec![0u8; pixel_count];
    for i in 0..pixel_count {
        let raw = pixels[i * 4 + 2] as f32 / 255.0;
        let boosted = raw.powf(0.82);
        cov[i] = (boosted * 255.0).round().clamp(0.0, 255.0) as u8;
    }

    let w = size as usize;
    let h = size as usize;
    for y in 0..h {
        for x in 0..w {
            let idx = y * w + x;
            let fg_a = cov[idx] as f32 / 255.0;

            let mut neighbor_max = 0u8;
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let nx = x as i32 + dx;
                    let ny = y as i32 + dy;
                    if nx >= 0 && ny >= 0 && (nx as usize) < w && (ny as usize) < h {
                        neighbor_max = neighbor_max.max(cov[ny as usize * w + nx as usize]);
                    }
                }
            }
            let shadow_a = (neighbor_max as f32 / 255.0) * 0.65;
            let out_a = fg_a + shadow_a * (1.0 - fg_a);
            if out_a <= 0.004 {
                pixels[idx * 4] = 0;
                pixels[idx * 4 + 1] = 0;
                pixels[idx * 4 + 2] = 0;
                pixels[idx * 4 + 3] = 0;
            } else {
                let r = (color.r as f32 * fg_a + 14.0 * shadow_a * (1.0 - fg_a)).clamp(0.0, 255.0);
                let g = (color.g as f32 * fg_a + 14.0 * shadow_a * (1.0 - fg_a)).clamp(0.0, 255.0);
                let b = (color.b as f32 * fg_a + 18.0 * shadow_a * (1.0 - fg_a)).clamp(0.0, 255.0);
                pixels[idx * 4] = b.round() as u8;
                pixels[idx * 4 + 1] = g.round() as u8;
                pixels[idx * 4 + 2] = r.round() as u8;
                pixels[idx * 4 + 3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }

    unsafe {
        if !old_font.is_null() {
            SelectObject(hdc, old_font);
        }
        if !hfont.is_null() {
            DeleteObject(hfont);
        }
        SelectObject(hdc, old_bmp);
        DeleteDC(hdc);
    }

    finalize_hicon_from_dib(hbm_color, size)
}

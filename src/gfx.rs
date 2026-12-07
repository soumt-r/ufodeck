//! Drawing shared by the VR deck and the settings window: ReUI dark tokens,
//! fonts, and the deck itself (so the settings preview is the real thing).

use std::collections::HashMap;

use windows::core::{w, Interface, BOOL, HSTRING, PCWSTR};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows_numerics::Matrix3x2;

use crate::config::{Button, Config, Kind, Style};

// ---- ReUI tokens (dark)
pub const BG: u32 = 0x0b0b0c;
pub const SURFACE_1: u32 = 0x18181a;
pub const SURFACE_2: u32 = 0x1f1f22;
pub const SURFACE_3: u32 = 0x27272b;
pub const TEXT: u32 = 0xf5f5f7;
pub const TEXT_2: u32 = 0x9a9aa0;
pub const TEXT_3: u32 = 0x5c5c62;
pub const ACCENT: u32 = 0xf5f5f7;
pub const ON_ACCENT: u32 = 0x0b0b0c;
pub const ON_ACCENT_2: u32 = 0x55555a;
pub const HAIRLINE_A: f32 = 0x0f as f32 / 255.0;
pub const SPACE_3: f32 = 12.0;
pub const SPACE_4: f32 = 16.0;
pub const RADIUS: f32 = 14.0;
pub const TILE_W: f32 = 235.0;
pub const TILE_H: f32 = 112.0;
pub const GAP: f32 = 12.0;
pub const HEAD_H: f32 = 44.0;

pub fn rgb(c: u32) -> D2D1_COLOR_F {
    rgba(c, 1.0)
}

pub fn rgba(c: u32, a: f32) -> D2D1_COLOR_F {
    let f = |s: u32| ((c >> s) & 0xff) as f32 / 255.0;
    D2D1_COLOR_F { r: f(16), g: f(8), b: f(0), a }
}

pub fn rect(l: f32, t: f32, w: f32, h: f32) -> D2D_RECT_F {
    D2D_RECT_F { left: l, top: t, right: l + w, bottom: t + h }
}

pub fn inside(r: &D2D_RECT_F, x: f32, y: f32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

pub fn inset(r: D2D_RECT_F, d: f32) -> D2D_RECT_F {
    D2D_RECT_F { left: r.left + d, top: r.top + d, right: r.right - d, bottom: r.bottom - d }
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

pub fn scale_matrix(s: f32, dx: f32, dy: f32) -> Matrix3x2 {
    Matrix3x2 { M11: s, M12: 0.0, M21: 0.0, M22: s, M31: dx, M32: dy }
}

/// First installed family of `names` (Pretendard, ReUI's face, else Segoe UI).
unsafe fn pick_family(dw: &IDWriteFactory, names: &[PCWSTR]) -> PCWSTR {
    let mut coll = None;
    if unsafe { dw.GetSystemFontCollection(&mut coll, false) }.is_ok() {
        if let Some(coll) = coll {
            for &n in names {
                let (mut idx, mut found) = (0u32, BOOL(0));
                if unsafe { coll.FindFamilyName(n, &mut idx, &mut found) }.is_ok() && found.as_bool() {
                    return n;
                }
            }
        }
    }
    *names.last().unwrap()
}

pub struct Fonts {
    pub dw: IDWriteFactory,
    pub icons: PCWSTR,
    pub headline: IDWriteTextFormat,
    pub callout: IDWriteTextFormat,
    pub title: IDWriteTextFormat,
    pub icon: IDWriteTextFormat,
    pub icon_sm: IDWriteTextFormat,
}

pub fn format(dw: &IDWriteFactory, family: PCWSTR, weight: i32, size: f32) -> IDWriteTextFormat {
    // The UI language's locale picks the right fallback fonts (kana, hangul).
    let locale = windows::core::HSTRING::from(crate::i18n::locale());
    unsafe {
        let f = dw
            .CreateTextFormat(family, None, DWRITE_FONT_WEIGHT(weight), DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, &locale)
            .expect("CreateTextFormat");
        let _ = f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
        let _ = f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
        // Long labels end in "…" instead of running out of the tile.
        let trim = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 };
        if let Ok(sign) = dw.CreateEllipsisTrimmingSign(&f) {
            let _ = f.SetTrimming(&trim, &sign);
        }
        f
    }
}

impl Fonts {
    pub fn new() -> Fonts {
        unsafe {
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).expect("DWriteCreateFactory");
            let sans = pick_family(&dw, &[w!("Pretendard JP"), w!("Pretendard"), w!("Segoe UI")]);
            let icons = pick_family(&dw, &[w!("Segoe Fluent Icons"), w!("Segoe MDL2 Assets")]);
            Fonts {
                headline: format(&dw, sans, 600, 15.0),
                callout: format(&dw, sans, 400, 13.0),
                title: format(&dw, sans, 600, 17.0),
                icon: format(&dw, icons, 400, 24.0),
                icon_sm: format(&dw, icons, 400, 16.0),
                icons,
                dw,
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// A render target (swap-chain device context or HWND target) + brush + fonts.
pub struct Painter {
    pub rt: ID2D1RenderTarget,
    pub brush: ID2D1SolidColorBrush,
    pub f: Fonts,
    pub dash: Option<ID2D1StrokeStyle>,
    images: HashMap<String, Option<ID2D1Bitmap>>,
}

impl Painter {
    pub fn new(rt: ID2D1RenderTarget) -> Painter {
        unsafe {
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let brush = rt.CreateSolidColorBrush(&rgb(TEXT), None).expect("brush");
            let dash = rt.GetFactory().ok().and_then(|f| {
                let p = D2D1_STROKE_STYLE_PROPERTIES {
                    startCap: D2D1_CAP_STYLE_ROUND,
                    endCap: D2D1_CAP_STYLE_ROUND,
                    dashCap: D2D1_CAP_STYLE_ROUND,
                    lineJoin: D2D1_LINE_JOIN_ROUND,
                    miterLimit: 1.0,
                    dashStyle: D2D1_DASH_STYLE_CUSTOM,
                    dashOffset: 0.0,
                };
                f.CreateStrokeStyle(&p, Some(&[3.0, 3.0])).ok()
            });
            Painter { rt, brush, f: Fonts::new(), dash, images: HashMap::new() }
        }
    }

    pub fn color(&self, c: D2D1_COLOR_F) {
        unsafe { self.brush.SetColor(&c) };
    }

    pub fn fill(&self, r: D2D_RECT_F, radius: f32, c: D2D1_COLOR_F) {
        self.color(c);
        unsafe {
            if radius > 0.0 {
                self.rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r, radiusX: radius, radiusY: radius }, &self.brush);
            } else {
                self.rt.FillRectangle(&r, &self.brush);
            }
        }
    }

    pub fn stroke(&self, r: D2D_RECT_F, radius: f32, c: D2D1_COLOR_F, width: f32) {
        self.color(c);
        unsafe { self.rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r, radiusX: radius, radiusY: radius }, &self.brush, width, None) };
    }

    pub fn dashed(&self, r: D2D_RECT_F, radius: f32, c: D2D1_COLOR_F) {
        self.color(c);
        unsafe {
            self.rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r, radiusX: radius, radiusY: radius }, &self.brush, 1.0, self.dash.as_ref())
        };
    }

    /// The 1px inner hairline every ReUI surface has.
    pub fn hairline(&self, r: D2D_RECT_F, radius: f32) {
        self.stroke(inset(r, 0.5), radius - 0.5, rgba(0xffffff, HAIRLINE_A), 1.0);
    }

    /// ReUI focus ring: 2px, 2px away from the shape.
    pub fn ring(&self, r: D2D_RECT_F, radius: f32, c: u32) {
        self.stroke(inset(r, -3.0), radius + 3.0, rgb(c), 2.0);
    }

    pub fn text(&self, s: &str, fmt: &IDWriteTextFormat, r: D2D_RECT_F, c: D2D1_COLOR_F, align: Align) {
        if s.is_empty() {
            return;
        }
        unsafe {
            let _ = fmt.SetTextAlignment(match align {
                Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            });
            self.color(c);
            self.rt.DrawText(&wide(s), fmt, &r, &self.brush, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
        }
    }

    pub fn glyph(&self, g: char, fmt: &IDWriteTextFormat, r: D2D_RECT_F, c: D2D1_COLOR_F, align: Align) {
        self.text(&g.to_string(), fmt, r, c, align);
    }

    /// Width of `s` in `fmt`, for laying out inline controls.
    pub fn measure(&self, s: &str, fmt: &IDWriteTextFormat) -> f32 {
        unsafe {
            let w = wide(s);
            match self.f.dw.CreateTextLayout(&w, fmt, 4000.0, 100.0) {
                Ok(l) => {
                    let mut m = DWRITE_TEXT_METRICS::default();
                    let _ = l.GetMetrics(&mut m);
                    m.widthIncludingTrailingWhitespace
                }
                Err(_) => 0.0,
            }
        }
    }

    pub fn forget_images(&mut self) {
        self.images.clear();
    }

    /// An image file as a bitmap, cached. Relative paths are next to the exe.
    pub fn image(&mut self, path: &str) -> Option<ID2D1Bitmap> {
        if let Some(b) = self.images.get(path) {
            return b.clone();
        }
        let b = self.load(path);
        self.images.insert(path.to_string(), b.clone());
        b
    }

    fn load(&self, path: &str) -> Option<ID2D1Bitmap> {
        let mut p = std::path::PathBuf::from(path);
        if p.is_relative() {
            p = std::env::current_exe().ok()?.parent()?.join(p);
        }
        unsafe {
            let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
            let dec = wic
                .CreateDecoderFromFilename(&HSTRING::from(p.as_os_str()), None, windows::Win32::Foundation::GENERIC_READ, WICDecodeMetadataCacheOnDemand)
                .ok()?;
            let frame = dec.GetFrame(0).ok()?;
            // Icons are drawn at most ~64 px: scale big pictures down once here.
            let (mut w, mut h) = (0u32, 0u32);
            frame.GetSize(&mut w, &mut h).ok()?;
            let src: IWICBitmapSource = if w.max(h) > 128 {
                let k = 128.0 / w.max(h) as f32;
                let sc = wic.CreateBitmapScaler().ok()?;
                sc.Initialize(&frame, ((w as f32 * k) as u32).max(1), ((h as f32 * k) as u32).max(1), WICBitmapInterpolationModeFant).ok()?;
                sc.cast().ok()?
            } else {
                frame.cast().ok()?
            };
            let conv = wic.CreateFormatConverter().ok()?;
            conv.Initialize(&src, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeMedianCut).ok()?;
            self.rt.CreateBitmapFromWicBitmap(&conv, None).ok()
        }
    }

    pub fn bitmap(&self, b: &ID2D1Bitmap, r: D2D_RECT_F, opacity: f32) {
        unsafe {
            let s = b.GetSize();
            // Fit inside r, keep aspect.
            let k = ((r.right - r.left) / s.width).min((r.bottom - r.top) / s.height);
            let (w, h) = (s.width * k, s.height * k);
            let d = rect(r.left, r.top + ((r.bottom - r.top) - h) / 2.0, w, h);
            self.rt.DrawBitmap(b, Some(&d), opacity, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
        }
    }
}

// ---------------------------------------------------------------- deck layout

/// Something on the deck the pointer can be over.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hit {
    Tile(usize),
    Back,
    Prev,
    Next,
    Gear,
}

/// Deck size in base units (multiply by `cfg.scale` for pixels).
pub fn deck_size(c: &Config) -> (f32, f32) {
    let w = SPACE_4 * 2.0 + c.cols as f32 * TILE_W + (c.cols as f32 - 1.0) * GAP;
    let h = SPACE_4 * 2.0 + grid_top(c) - SPACE_4 + c.rows as f32 * TILE_H + (c.rows as f32 - 1.0) * GAP;
    (w, h)
}

fn grid_top(c: &Config) -> f32 {
    if c.header {
        SPACE_4 + HEAD_H + GAP
    } else {
        SPACE_4
    }
}

pub fn tile_rect(c: &Config, slot: usize) -> D2D_RECT_F {
    let (col, row) = ((slot % c.cols) as f32, (slot / c.cols) as f32);
    rect(SPACE_4 + col * (TILE_W + GAP), grid_top(c) + row * (TILE_H + GAP), TILE_W, TILE_H)
}

/// Header buttons (44 x 44, VR-sized) and where they are.
pub fn header_hits(c: &Config, can_back: bool) -> Vec<(Hit, D2D_RECT_F)> {
    let mut v = Vec::new();
    if !c.header {
        return v;
    }
    let (w, _) = deck_size(c);
    let y = SPACE_4;
    if can_back {
        v.push((Hit::Back, rect(SPACE_4, y, HEAD_H, HEAD_H)));
    }
    let mut x = w - SPACE_4 - HEAD_H;
    v.push((Hit::Gear, rect(x, y, HEAD_H, HEAD_H)));
    if c.pages.len() > 1 {
        x -= HEAD_H + SPACE_3 + 56.0 + HEAD_H;
        v.push((Hit::Prev, rect(x, y, HEAD_H, HEAD_H)));
        v.push((Hit::Next, rect(x + HEAD_H + 56.0, y, HEAD_H, HEAD_H)));
    }
    v
}

pub fn hit_test(c: &Config, can_back: bool, x: f32, y: f32) -> Option<Hit> {
    for (h, r) in header_hits(c, can_back) {
        if inside(&r, x, y) {
            return Some(h);
        }
    }
    (0..c.slots()).find(|&s| inside(&tile_rect(c, s), x, y)).map(Hit::Tile)
}

/// What the deck needs to know to draw a page.
pub struct View<'a> {
    pub cfg: &'a Config,
    pub page: usize,
    pub can_back: bool,
    pub hover: &'a [Option<Hit>],
    pub pressed: &'a [Option<Hit>],
    /// Toggle lit / button flashing, per slot.
    pub lit: &'a dyn Fn(&Button) -> bool,
    /// Knob: (level 0..1, value text, muted).
    pub knob: &'a dyn Fn(&Button) -> Option<(f32, String, bool)>,
    /// Settings preview: the selected slot, and empty slots drawn as "+".
    pub selected: Option<usize>,
    pub edit: bool,
    pub status: &'a str,
}

pub fn draw_deck(p: &mut Painter, v: &View) {
    let c = v.cfg;
    let (w, _) = deck_size(c);
    let page = &c.pages[v.page.min(c.pages.len() - 1)];

    if c.header {
        let hits = header_hits(c, v.can_back);
        let title_l = if v.can_back { SPACE_4 + HEAD_H + SPACE_3 } else { SPACE_4 + 4.0 };
        let title_r = hits.iter().filter(|h| h.0 != Hit::Back).map(|h| h.1.left).fold(w, f32::min) - SPACE_3;
        p.text(&page.name, &p.f.title, rect(title_l, SPACE_4, title_r - title_l, HEAD_H), rgb(TEXT), Align::Left);
        if !v.status.is_empty() {
            let tw = p.measure(&page.name, &p.f.title);
            let sl = title_l + tw + SPACE_3;
            p.text(v.status, &p.f.callout, rect(sl, SPACE_4, (title_r - sl).max(0.0), HEAD_H), rgb(TEXT_2), Align::Left);
        }
        for (h, r) in &hits {
            let hover = v.hover.contains(&Some(*h));
            let down = v.pressed.contains(&Some(*h));
            p.fill(*r, 12.0, rgb(if down { SURFACE_3 } else if hover { SURFACE_2 } else { SURFACE_1 }));
            p.hairline(*r, 12.0);
            let g = match h {
                Hit::Back => '\u{E72B}',
                Hit::Prev => '\u{E76B}',
                Hit::Next => '\u{E76C}',
                _ => '\u{E713}',
            };
            p.glyph(g, &p.f.icon_sm, *r, rgb(if hover { TEXT } else { TEXT_2 }), Align::Center);
            if hover && !v.edit {
                p.ring(*r, 12.0, TEXT);
            }
        }
        if c.pages.len() > 1 {
            if let Some((_, pr)) = hits.iter().find(|h| h.0 == Hit::Prev) {
                let r = rect(pr.right, SPACE_4, 56.0, HEAD_H);
                let s = format!("{} / {}", v.page + 1, c.pages.len());
                p.text(&s, &p.f.callout, r, rgb(TEXT_2), Align::Center);
            }
        }
    }

    for slot in 0..c.slots() {
        let r = tile_rect(c, slot);
        let hover = v.hover.contains(&Some(Hit::Tile(slot)));
        let Some(b) = page.at(slot) else {
            if v.edit {
                p.dashed(inset(r, 0.5), RADIUS - 0.5, rgba(0xffffff, if hover { 0.35 } else { 0.14 }));
                if hover || v.selected == Some(slot) {
                    p.glyph('\u{E710}', &p.f.icon_sm, r, rgb(TEXT_2), Align::Center);
                }
                if v.selected == Some(slot) {
                    p.ring(r, RADIUS, TEXT);
                }
            }
            continue;
        };
        draw_tile(p, v, b, r, hover);
        if v.selected == Some(slot) {
            p.ring(r, RADIUS, TEXT);
        } else if hover {
            p.ring(r, RADIUS, if v.edit { TEXT_3 } else { TEXT });
        }
    }
}

fn draw_tile(p: &mut Painter, v: &View, b: &Button, r: D2D_RECT_F, hover: bool) {
    let pressed = v.pressed.contains(&Some(Hit::Tile(b.slot)));
    let on = (v.lit)(b);
    let lit = on || (b.style == Style::Accent && b.kind != Kind::Toggle);
    let surface = if lit {
        Some(ACCENT)
    } else if pressed {
        Some(SURFACE_3)
    } else if hover {
        Some(SURFACE_2)
    } else if b.style == Style::Quiet {
        None
    } else {
        Some(SURFACE_1)
    };
    if let Some(s) = surface {
        p.fill(r, RADIUS, rgb(s));
    }
    if !lit {
        p.hairline(r, RADIUS);
    }
    // Accent buttons dim a touch while held so the press still shows.
    if lit && pressed && !on {
        p.fill(r, RADIUS, rgba(0x000000, 0.12));
    }
    let (c_main, c_meta, c_icon) = if lit {
        (rgb(ON_ACCENT), rgb(ON_ACCENT_2), rgb(ON_ACCENT))
    } else {
        (rgb(TEXT), rgb(TEXT_2), rgb(if hover { TEXT } else { TEXT_2 }))
    };
    let (l, rr) = (r.left + SPACE_4, r.right - SPACE_4);
    let icon_r = D2D_RECT_F { left: l, top: r.top + SPACE_4, right: rr, bottom: r.top + SPACE_4 + 28.0 };
    let mut drew = false;
    if !b.image.is_empty() {
        if let Some(bm) = p.image(&b.image) {
            p.bitmap(&bm, D2D_RECT_F { right: l + 28.0, ..icon_r }, 1.0);
            drew = true;
        }
    }
    if !drew {
        if let Some(g) = b.glyph(on) {
            p.glyph(g, &p.f.icon, icon_r, c_icon, Align::Left);
        }
    }
    if b.is_folder() {
        p.glyph('\u{E76C}', &p.f.icon_sm, icon_r, c_meta, Align::Right);
    }
    let meta_r = D2D_RECT_F { left: l, top: r.bottom - SPACE_4 - 18.0, right: rr, bottom: r.bottom - SPACE_4 };
    let title_r = D2D_RECT_F { left: l, top: meta_r.top - 22.0, right: rr, bottom: meta_r.top - 2.0 };
    p.text(&b.label, &p.f.headline, title_r, c_main, Align::Left);
    let note = if on && !b.note_on.is_empty() { &b.note_on } else { &b.note };

    if b.kind == Kind::Knob {
        p.text(note, &p.f.callout, meta_r, c_meta, Align::Left);
        let Some((level, val, muted)) = (v.knob)(b) else { return };
        p.text(&val, &p.f.headline, icon_r, c_main, Align::Right);
        // A thin level bar along the bottom edge.
        let track = D2D_RECT_F { left: l, top: r.bottom - 9.0, right: rr, bottom: r.bottom - 6.0 };
        p.fill(track, 1.5, rgb(if lit { 0xc8c8cc } else { SURFACE_3 }));
        let fillw = (track.right - track.left) * level.clamp(0.0, 1.0);
        if fillw > 0.5 {
            let c = if muted { c_meta } else { c_main };
            p.fill(D2D_RECT_F { right: track.left + fillw, ..track }, 1.5, c);
        }
    } else {
        p.text(note, &p.f.callout, meta_r, c_meta, Align::Left);
    }
}

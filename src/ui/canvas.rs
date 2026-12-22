//! A bitmap in memory with the few shapes the window is made of. Text is drawn by Windows, so it looks like text
//! everywhere else. All sizes are in 96-dpi pixels and get scaled to the screen here.

use crate::win::wide;
use std::collections::HashMap;
use windows_sys::Win32::Foundation::{RECT, SIZE};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{DrawIconEx, DI_NORMAL, HICON};

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { x, y, w, h }
}

impl Rect {
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn inset(&self, dx: f32, dy: f32) -> Rect {
        rect(self.x + dx, self.y + dy, (self.w - 2.0 * dx).max(0.0), (self.h - 2.0 * dy).max(0.0))
    }
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && y >= self.y && x < self.right() && y < self.bottom()
    }
    pub fn overlap(&self, o: &Rect) -> Rect {
        let (x, y) = (self.x.max(o.x), self.y.max(o.y));
        rect(x, y, (self.right().min(o.right()) - x).max(0.0), (self.bottom().min(o.bottom()) - y).max(0.0))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Font {
    Body,
    Strong,
    Small,
    /// Page titles and the headline.
    Title,
    /// Numbers that are meant to be read from across the desk.
    Number,
    /// The four big readings on Home.
    Huge,
    Icon,
    SmallIcon,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

pub struct Canvas {
    dc: HDC,
    bitmap: HBITMAP,
    before: HGDIOBJ,
    bits: *mut u32,
    w: i32,
    h: i32,
    pub scale: f32,
    fonts: HashMap<Font, HFONT>,
    clip: Vec<Rect>,
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.before);
            DeleteDC(self.dc);
            DeleteObject(self.bitmap);
            for f in self.fonts.values() {
                DeleteObject(*f);
            }
        }
    }
}

impl Canvas {
    pub fn new(w: i32, h: i32, scale: f32) -> Option<Canvas> {
        unsafe {
            let dc = CreateCompatibleDC(std::ptr::null_mut());
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h, // top row first
                biPlanes: 1,
                biBitCount: 32,
                ..std::mem::zeroed()
            };
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
            if bitmap.is_null() || bits.is_null() {
                DeleteDC(dc);
                return None;
            }
            let before = SelectObject(dc, bitmap);
            SetBkMode(dc, TRANSPARENT as i32);
            let all = rect(0.0, 0.0, w as f32 / scale, h as f32 / scale);
            Some(Canvas { dc, bitmap, before, bits: bits.cast(), w, h, scale, fonts: HashMap::new(), clip: vec![all] })
        }
    }

    pub fn fits(&self, w: i32, h: i32, scale: f32) -> bool {
        (self.w, self.h, self.scale) == (w, h, scale)
    }
    /// Size in 96-dpi pixels.
    pub fn size(&self) -> Rect {
        self.clip[0]
    }
    pub fn copy_to(&self, target: HDC) {
        unsafe { BitBlt(target, 0, 0, self.w, self.h, self.dc, 0, 0, SRCCOPY) };
    }

    // -------------------------------------------------------------- shapes

    /// Everything until [`Canvas::unclip`] stays inside this area.
    pub fn clip(&mut self, r: Rect) {
        let c = self.clip.last().unwrap().overlap(&r);
        self.clip.push(c);
        self.clip_text(c);
    }
    pub fn unclip(&mut self) {
        self.clip.pop();
        self.clip_text(*self.clip.last().unwrap());
    }
    pub fn clipped(&self, r: &Rect) -> Rect {
        self.clip.last().unwrap().overlap(r)
    }
    fn clip_text(&self, c: Rect) {
        let p = self.pixels(&c);
        unsafe {
            SelectClipRgn(self.dc, std::ptr::null_mut());
            IntersectClipRect(self.dc, p.left, p.top, p.right, p.bottom);
        }
    }

    fn pixels(&self, r: &Rect) -> RECT {
        let s = |v: f32| (v * self.scale).round() as i32;
        RECT { left: s(r.x), top: s(r.y), right: s(r.right()), bottom: s(r.bottom()) }
    }

    /// Runs over the pixels of `r` (plus a margin) that are inside the clip area. `ink` gets a pixel's position from the
    /// shape's top left and returns a color and how much of the pixel it covers.
    fn paint(&mut self, p: RECT, margin: i32, ink: impl Fn(f32, f32) -> (u32, f32)) {
        let c = self.pixels(self.clip.last().unwrap());
        let (x0, x1) = ((p.left - margin).max(c.left).max(0), (p.right + margin).min(c.right).min(self.w));
        let (y0, y1) = ((p.top - margin).max(c.top).max(0), (p.bottom + margin).min(c.bottom).min(self.h));
        unsafe { GdiFlush() };
        for y in y0..y1 {
            for x in x0..x1 {
                let (color, cover) = ink((x - p.left) as f32 + 0.5, (y - p.top) as f32 + 0.5);
                if cover > 0.003 {
                    // Safety: x and y are inside the bitmap.
                    let d = unsafe { &mut *self.bits.add((y * self.w + x) as usize) };
                    *d = mix(*d, color, cover.min(1.0));
                }
            }
        }
    }

    pub fn fill(&mut self, r: Rect, color: u32) {
        let p = self.pixels(&r);
        self.paint(p, 0, |_, _| (color, 1.0));
    }

    pub fn round(&mut self, r: Rect, radius: f32, color: u32) {
        self.gradient(r, radius, color, color, 1.0);
    }

    /// A rounded box that goes from one color to another, left to right.
    pub fn gradient(&mut self, r: Rect, radius: f32, from: u32, to: u32, opacity: f32) {
        let p = self.pixels(&r);
        let (w, h) = ((p.right - p.left) as f32, (p.bottom - p.top) as f32);
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let rad = (radius * self.scale).min(w / 2.0).min(h / 2.0);
        self.paint(p, 0, |x, y| {
            let c = if from == to { from } else { mix(from, to, x / w) };
            (c, (0.5 - edge(x, y, w, h, rad)).clamp(0.0, 1.0) * opacity)
        });
    }

    pub fn outline(&mut self, r: Rect, radius: f32, width: f32, color: u32) {
        let p = self.pixels(&r);
        let (w, h) = ((p.right - p.left) as f32, (p.bottom - p.top) as f32);
        let (rad, half) = ((radius * self.scale).min(w / 2.0).min(h / 2.0), (width * self.scale).max(1.0) / 2.0);
        self.paint(p, 0, |x, y| (color, (0.5 + half - (edge(x, y, w, h, rad) + half).abs()).clamp(0.0, 1.0)));
    }

    /// The four corners of the logo's viewfinder.
    pub fn corners(&mut self, r: Rect, radius: f32, length: f32, width: f32, from: u32, to: u32) {
        let p = self.pixels(&r);
        let (w, h) = ((p.right - p.left) as f32, (p.bottom - p.top) as f32);
        let s = self.scale;
        let (rad, half, len) = (radius * s, width * s / 2.0, length * s);
        self.paint(p, 0, |x, y| {
            let (from_side, from_top) = (x.min(w - x), y.min(h - y));
            if from_side > len || from_top > len {
                return (0, 0.0);
            }
            let line = (0.5 + half - (edge(x, y, w, h, rad) + half).abs()).clamp(0.0, 1.0);
            let end = (0.5 + len - from_side.max(from_top)).clamp(0.0, 1.0);
            (mix(from, to, (x / w + y / h) / 2.0), line * end)
        });
    }

    /// A line through values from 0 to 1, oldest first, with a soft area under it.
    pub fn spark(&mut self, r: Rect, values: &[f32], color: u32) {
        let p = self.pixels(&r);
        let (w, h) = ((p.right - p.left) as f32, (p.bottom - p.top) as f32);
        if values.len() < 2 || w < 2.0 {
            return;
        }
        let step = w / (values.len() - 1) as f32;
        let (pad, half) = (self.scale, 0.75 * self.scale);
        let at = |x: f32| {
            let i = ((x / step) as usize).min(values.len() - 2);
            let f = (x / step - i as f32).clamp(0.0, 1.0);
            let (a, b) = (values[i], values[i + 1]);
            let y = |v: f32| pad + (1.0 - v.clamp(0.0, 1.0)) * (h - 2.0 * pad);
            (y(a) + (y(b) - y(a)) * f, (y(b) - y(a)) / step)
        };
        self.paint(p, 0, |x, y| {
            let (line, slope) = at(x);
            let away = (y - line).abs() / (1.0 + slope * slope).sqrt();
            let stroke = (0.5 + half - away).clamp(0.0, 1.0);
            let area = if y > line { 0.16 * (1.0 - (y - line) / h) } else { 0.0 };
            (color, stroke.max(area))
        });
    }

    pub fn icon(&mut self, icon: HICON, x: f32, y: f32, size: f32) {
        let p = self.pixels(&rect(x, y, size, size));
        unsafe { DrawIconEx(self.dc, p.left, p.top, icon, p.right - p.left, p.bottom - p.top, 0, std::ptr::null_mut(), DI_NORMAL) };
    }

    // -------------------------------------------------------------- text

    pub fn font(&mut self, f: Font) -> HFONT {
        let scale = self.scale;
        *self.fonts.entry(f).or_insert_with(|| {
            let (face, size, weight) = match f {
                Font::Body => ("Segoe UI", 13.5, 400),
                Font::Strong => ("Segoe UI Semibold", 13.5, 600),
                Font::Small => ("Segoe UI", 12.0, 400),
                Font::Title => ("Segoe UI Semibold", 22.0, 600),
                Font::Number => ("Bahnschrift", 19.0, 400),
                Font::Huge => ("Bahnschrift", 44.0, 400),
                Font::Icon => ("Segoe MDL2 Assets", 15.0, 400),
                Font::SmallIcon => ("Segoe MDL2 Assets", 9.0, 400),
            };
            unsafe {
                let height = -(size * scale).round() as i32;
                let (set, quality) = (DEFAULT_CHARSET as u32, CLEARTYPE_QUALITY as u32);
                CreateFontW(height, 0, 0, 0, weight, 0, 0, 0, set, 0, 0, quality, 0, wide(face).as_ptr())
            }
        })
    }

    /// One line, centered top to bottom, cut off with "..." when it doesn't fit.
    pub fn text(&mut self, r: Rect, s: &str, f: Font, color: u32, align: Align) {
        let a = match align {
            Align::Left => DT_LEFT,
            Align::Center => DT_CENTER,
            Align::Right => DT_RIGHT,
        };
        self.draw(r, s, f, color, a | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
    }

    /// Several lines, from the top.
    pub fn paragraph(&mut self, r: Rect, s: &str, f: Font, color: u32) {
        self.draw(r, s, f, color, DT_WORDBREAK);
    }

    fn draw(&mut self, r: Rect, s: &str, f: Font, color: u32, flags: DRAW_TEXT_FORMAT) {
        let mut p = self.pixels(&r);
        if self.clipped(&r).h <= 0.0 || p.right <= p.left || s.is_empty() {
            return;
        }
        let w: Vec<u16> = s.encode_utf16().collect();
        let font = self.font(f);
        unsafe {
            SelectObject(self.dc, font);
            SetTextColor(self.dc, (color & 0xFF) << 16 | color & 0xFF00 | color >> 16);
            DrawTextW(self.dc, w.as_ptr(), w.len() as i32, &mut p, flags | DT_NOPREFIX);
        }
    }

    pub fn width(&mut self, s: &str, f: Font) -> f32 {
        let w: Vec<u16> = s.encode_utf16().collect();
        let font = self.font(f);
        let mut size = SIZE { cx: 0, cy: 0 };
        unsafe {
            SelectObject(self.dc, font);
            GetTextExtentPoint32W(self.dc, w.as_ptr(), w.len() as i32, &mut size);
        }
        size.cx as f32 / self.scale + 1.0
    }
}

/// How far outside (or inside, below zero) a rounded box a point is, in pixels.
fn edge(x: f32, y: f32, w: f32, h: f32, r: f32) -> f32 {
    let qx = (x - w / 2.0).abs() - w / 2.0 + r;
    let qy = (y - h / 2.0).abs() - h / 2.0 + r;
    if qx <= 0.0 || qy <= 0.0 {
        return qx.max(qy) - r;
    }
    (qx * qx + qy * qy).sqrt() - r
}

/// Part of the way from one color to another.
pub fn mix(a: u32, b: u32, t: f32) -> u32 {
    let t = (t.clamp(0.0, 1.0) * 256.0) as u32;
    let two = |mask: u32| ((a & mask) * (256 - t) + (b & mask) * t) >> 8 & mask;
    two(0xFF00FF) | two(0x00FF00)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_mix() {
        assert_eq!(mix(0x000000, 0xFFFFFF, 0.0), 0);
        assert_eq!(mix(0x000000, 0xFFFFFF, 1.0), 0xFFFFFF);
        assert_eq!(mix(0x102030, 0x102030, 0.4), 0x102030);
    }

    #[test]
    fn rounded_corners_are_outside_the_box() {
        assert!(edge(0.5, 0.5, 100.0, 50.0, 10.0) > 0.0);
        assert!(edge(50.0, 0.5, 100.0, 50.0, 10.0) < 0.0);
        assert!(edge(0.5, 0.5, 100.0, 50.0, 0.0) < 0.0);
    }
}

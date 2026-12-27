//! Small GDI drawing helpers. All public coordinates are in 96-DPI units.
use super::*;

// Match the three bars in the header without shipping a separate icon file.
pub(super) fn app_icon() -> HICON {
    let mut pixels = [0xff101317_u32; 32 * 32];
    for i in 0..3 {
        for y in 6..16 + i * 5 {
            let start = (31 - y) * 32 + 5 + i * 8;
            pixels[start..start + 5].fill(0xff61e3c2);
        }
    }
    unsafe {
        CreateIcon(
            null_mut(),
            32,
            32,
            1,
            32,
            [0u8; 128].as_ptr(),
            pixels.as_ptr().cast(),
        )
    }
}

pub(super) fn bgr(rgb: u32) -> u32 {
    rgb.swap_bytes() >> 8
}
pub(super) fn px(n: i32, dpi: i32) -> i32 {
    (n * dpi + 48) / 96
}

pub(super) struct Font(pub HFONT);
impl Font {
    pub fn new(size: i32, bold: bool, dpi: i32) -> Self {
        Self(unsafe {
            CreateFontW(
                -px(size, dpi),
                0,
                0,
                0,
                if bold { 600 } else { 400 },
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                0,
                0,
                CLEARTYPE_QUALITY as u32,
                0,
                w!("Segoe UI"),
            )
        })
    }
}
impl Drop for Font {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.0);
        }
    }
}

pub(super) struct Canvas {
    pub dc: HDC,
    pub dpi: i32,
}
impl Canvas {
    fn scale(&self, v: i32) -> i32 {
        px(v, self.dpi)
    }

    pub fn rect(&self, [x, y, w, h]: [i32; 4]) -> RECT {
        RECT {
            left: self.scale(x),
            top: self.scale(y),
            right: self.scale(x + w),
            bottom: self.scale(y + h),
        }
    }

    pub fn fill(&self, bounds: [i32; 4], color: u32) {
        unsafe {
            SetDCBrushColor(self.dc, bgr(color));
            FillRect(self.dc, &self.rect(bounds), GetStockObject(DC_BRUSH));
        }
    }

    pub fn round(&self, bounds: [i32; 4], radius: i32, color: u32) {
        let r = self.rect(bounds);
        let d = self.scale(radius * 2);
        unsafe {
            let old_pen = SelectObject(self.dc, GetStockObject(NULL_PEN));
            let old_brush = SelectObject(self.dc, GetStockObject(DC_BRUSH));
            SetDCBrushColor(self.dc, bgr(color));
            RoundRect(self.dc, r.left, r.top, r.right + 1, r.bottom + 1, d, d);
            SelectObject(self.dc, old_brush);
            SelectObject(self.dc, old_pen);
        }
    }

    pub fn frame(&self, [x, y, w, h]: [i32; 4], radius: i32, stroke: u32, fill: u32) {
        self.round([x, y, w, h], radius, stroke);
        self.round([x + 1, y + 1, w - 2, h - 2], radius - 1, fill);
    }

    pub fn dot(&self, x: i32, y: i32, r: i32, color: u32) {
        self.round([x - r, y - r, 2 * r, 2 * r], r, color);
    }

    pub fn label(&self, bounds: [i32; 4], label: &str, size: i32, color: u32, style: u32) {
        let font = Font::new(size, style & BOLD != 0, self.dpi);
        let value = wide(label);
        unsafe {
            let old = SelectObject(self.dc, font.0);
            SetBkMode(self.dc, TRANSPARENT as i32);
            SetTextColor(self.dc, bgr(color));
            DrawTextW(
                self.dc,
                value.as_ptr(),
                -1,
                &mut self.rect(bounds),
                DT_NOPREFIX | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | (style & !BOLD),
            );
            SelectObject(self.dc, old);
        }
    }

    // Render offscreen, optionally supersampling the device illustration.
    pub fn layer(&self, bounds: [i32; 4], scale: i32, paint: impl FnOnce(&Self)) {
        let r = self.rect(bounds);
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        unsafe {
            let dc = CreateCompatibleDC(self.dc);
            if dc.is_null() {
                return;
            }
            let bitmap = CreateCompatibleBitmap(self.dc, w * scale, h * scale);
            if !bitmap.is_null() {
                let old = SelectObject(dc, bitmap);
                paint(&Self {
                    dc,
                    dpi: self.dpi * scale,
                });
                if scale == 1 {
                    BitBlt(self.dc, r.left, r.top, w, h, dc, 0, 0, SRCCOPY);
                } else {
                    let old_mode = SetStretchBltMode(self.dc, HALFTONE);
                    SetBrushOrgEx(self.dc, 0, 0, null_mut());
                    StretchBlt(
                        self.dc,
                        r.left,
                        r.top,
                        w,
                        h,
                        dc,
                        0,
                        0,
                        w * scale,
                        h * scale,
                        SRCCOPY,
                    );
                    SetStretchBltMode(self.dc, old_mode);
                }
                SelectObject(dc, old);
                DeleteObject(bitmap);
            }
            DeleteDC(dc);
        }
    }

    fn shell(&self, points: &[(i32, i32)], color: u32) {
        let points: Vec<_> = points
            .iter()
            .map(|&(x, y)| POINT {
                x: self.scale(x),
                y: self.scale(y),
            })
            .collect();
        unsafe {
            let old = SelectObject(self.dc, GetStockObject(DC_BRUSH));
            SetDCBrushColor(self.dc, bgr(color));
            BeginPath(self.dc);
            PolyBezier(self.dc, points.as_ptr(), points.len() as u32);
            CloseFigure(self.dc);
            EndPath(self.dc);
            FillPath(self.dc);
            SelectObject(self.dc, old);
        }
    }

    pub fn mouse(&self, p: Palette, side: Option<Side>, indicator: u32) {
        self.layer([32, 100, 224, 238], 3, |c| {
            c.fill([0, 0, 224, 238], p.panel);
            for r in [106, 83] {
                c.dot(112, 122, r, p.ring);
                c.dot(112, 122, r - 1, p.panel);
            }
            c.round([109, 0, 6, 40], 3, 0x444b54);
            c.round([106, 17, 12, 22], 5, 0x11151a);
            c.shell(
                &[
                    (112, 26),
                    (65, 26),
                    (53, 44),
                    (57, 86),
                    (61, 132),
                    (46, 148),
                    (58, 187),
                    (72, 234),
                    (152, 234),
                    (166, 187),
                    (178, 148),
                    (163, 132),
                    (167, 86),
                    (171, 44),
                    (159, 26),
                    (112, 26),
                ],
                0x090c10,
            );
            for (right, which) in [(false, Side::Left), (true, Side::Right)] {
                let x = |v| if right { 224 - v } else { v };
                let active = side == Some(which);
                c.shell(
                    &[
                        (x(110), 29),
                        (x(64), 28),
                        (x(57), 49),
                        (x(61), 94),
                        (x(76), 91),
                        (x(91), 82),
                        (x(100), 76),
                        (x(101), 57),
                        (x(99), 38),
                        (x(110), 29),
                    ],
                    if active { 0x444e59 } else { 0x353c46 },
                );
                c.shell(
                    &[
                        (x(64), 78),
                        (x(60), 38),
                        (x(82), 32),
                        (x(105), 32),
                        (x(78), 37),
                        (x(64), 42),
                        (x(64), 78),
                    ],
                    0x67717d,
                );
                let key = if active { 0x54dabb } else { 0x656f7a };
                for y in [100, 123] {
                    c.round([x(60) - 2, y, 4, 19], 2, key);
                }
                for row in 0..6 {
                    for col in 0..3 {
                        c.dot(x(61 + col * 4 + row % 2), 149 + row * 5, 1, 0x464e56);
                    }
                }
            }
            c.shell(
                &[
                    (101, 80),
                    (97, 88),
                    (72, 96),
                    (65, 99),
                    (79, 135),
                    (57, 170),
                    (70, 195),
                    (91, 226),
                    (133, 226),
                    (154, 195),
                    (167, 170),
                    (145, 135),
                    (159, 99),
                    (152, 96),
                    (127, 88),
                    (123, 80),
                    (120, 97),
                    (104, 97),
                    (101, 80),
                ],
                0x2a3039,
            );
            c.round([103, 32, 18, 42], 8, 0x080a0e);
            c.round([106, 35, 12, 34], 5, 0x4c5560);
            for y in (38..68).step_by(4) {
                c.fill([107, y, 10, 2], 0x222831);
            }
            c.round([109, 76, 6, 10], 3, indicator);
            c.frame([102, 92, 20, 22], 5, 0x111419, 0x4a515c);
            c.round([105, 95, 14, 16], 3, 0x353c45);
            for i in 0..3 {
                c.round([101 + i * 9, 169 - i * 4, 5, 12 + i * 4], 2, 0xaab8c7);
            }
        });
    }
}
pub(super) const BOLD: u32 = 1 << 31;

//! Paint the two pages and owner-drawn native buttons.
use super::*;
use draw::{BOLD, Canvas, bgr};
use windows_sys::Win32::UI::Controls::{
    DRAWITEMSTRUCT, ODS_DISABLED, ODS_FOCUS, ODS_NOFOCUSRECT, ODS_SELECTED,
};

pub(super) fn edit_colors(dc: HDC, v: &View) -> LRESULT {
    let p = v.theme.palette();
    unsafe {
        SetTextColor(dc, bgr(p.text));
        SetBkColor(dc, bgr(p.field));
        SetDCBrushColor(dc, bgr(p.field));
        GetStockObject(DC_BRUSH) as LRESULT
    }
}

pub(super) fn button(item: &DRAWITEMSTRUCT, v: &View) {
    let id = item.CtlID as usize;
    let c = Canvas {
        dc: item.hDC,
        dpi: v.dpi,
    };
    let (w, h) = (
        (item.rcItem.right * 96 + v.dpi / 2) / v.dpi,
        (item.rcItem.bottom * 96 + v.dpi / 2) / v.dpi,
    );
    let p = v.theme.palette();
    let bounds = [0, 0, w, h];
    let tab = matches!(id, DEVICE | SOFTWARE);
    let theme = matches!(id, DARK | LIGHT);
    let chosen = match id {
        DEVICE => !v.software,
        SOFTWARE => v.software,
        DARK => v.theme == Theme::Dark,
        LIGHT => v.theme == Theme::Light,
        LOW => v.live == Some([800; 2]),
        HIGH => v.live == Some([3000; 2]),
        LEFT => v.side == Some(Side::Left),
        RIGHT => v.side == Some(Side::Right),
        _ => false,
    };
    let pressed = item.itemState & ODS_SELECTED != 0;
    let disabled = item.itemState & ODS_DISABLED != 0;
    let focus = item.itemState & (ODS_FOCUS | ODS_NOFOCUSRECT) == ODS_FOCUS;
    let mut fg = p.text;
    c.fill(bounds, p.bg);
    if tab {
        c.fill([0, h - 1, w, 1], p.border);
        fg = if chosen || pressed { p.text } else { p.dim };
        if chosen {
            c.round([12, h - 3, w - 24, 3], 1, p.accent);
        }
    } else if theme {
        c.fill(bounds, p.panel);
        if chosen || pressed {
            c.frame([1, 1, w - 2, h - 2], 7, p.border, p.field);
        } else {
            fg = p.dim;
        }
    } else if matches!(id, SET | APPLY) && !disabled {
        c.round(bounds, 8, if pressed { p.text } else { p.accent });
        fg = if pressed { p.bg } else { p.on_accent };
    } else if id == LOCK {
        fg = if pressed { p.text } else { p.accent };
    } else if chosen || pressed {
        c.frame(bounds, 8, p.accent, p.tint);
        fg = p.accent;
    } else {
        c.frame(
            bounds,
            8,
            p.border,
            if disabled { p.panel } else { p.field },
        );
        if disabled {
            fg = p.dim;
        }
    }
    let label = text(item.hwndItem);
    c.label(
        bounds,
        &label,
        if theme || id == LOCK { 13 } else { 14 },
        fg,
        DT_CENTER | BOLD,
    );
    if focus && v.keyboard {
        unsafe {
            DrawFocusRect(c.dc, &c.rect([4, 4, w - 8, h - 8]));
        }
    }
}

pub(super) fn window(window: HWND, v: &View) {
    let mut ps = PAINTSTRUCT::default();
    let dc = unsafe { BeginPaint(window, &mut ps) };
    let p = v.theme.palette();
    let canvas = Canvas { dc, dpi: v.dpi };
    // Dragging the brightness knob shouldn't redraw the device illustration.
    if !v.software
        && ps.rcPaint.left >= draw::px(290, v.dpi)
        && ps.rcPaint.top >= draw::px(390, v.dpi)
        && ps.rcPaint.bottom <= draw::px(440, v.dpi)
    {
        canvas.layer([290, 390, 328, 50], 1, |c| {
            c.fill([0, 0, 328, 50], p.bg);
            unsafe {
                SetViewportOrgEx(
                    c.dc,
                    -draw::px(290, v.dpi),
                    -draw::px(390, v.dpi),
                    null_mut(),
                );
            }
            slider(c, v, p);
            unsafe {
                SetViewportOrgEx(c.dc, 0, 0, null_mut());
            }
        });
        unsafe {
            EndPaint(window, &ps);
        }
        return;
    }
    canvas.layer([0, 0, W, H], 1, |c| {
        c.fill([0, 0, W, H], p.bg);
        for i in 0..3 {
            c.round([27 + i * 8, 33 - i * 5, 5, 11 + i * 5], 2, p.accent);
        }
        c.label([60, 0, 180, 70], "M55 Control", 21, p.text, BOLD);
        c.fill([0, 70, W, 1], p.border);
        c.round([573, 17, 141, 37], 10, p.panel);
        if v.software {
            software(c, v, p);
        } else {
            device(c, v, p);
        }
        c.fill([26, 449, 688, 1], p.border);
        let fg = if v.error { p.error } else { p.dim };
        c.dot(32, 480, 4, if v.error { p.error } else { p.accent });
        c.label(
            [45, 462, if v.software { 668 } else { 552 }, 36],
            &v.message,
            13,
            fg,
            0,
        );
    });
    unsafe {
        EndPaint(window, &ps);
    }
}

fn device(c: &Canvas, v: &View, p: Palette) {
    c.round([26, 96, 236, 330], 16, p.panel);
    c.mouse(p, v.side, v.indicator);
    c.label(
        [29, 349, 230, 29],
        "M55 RGB PRO",
        20,
        p.text,
        DT_CENTER | BOLD,
    );
    let connected = v.side.is_some();
    let state = if connected {
        "Connected"
    } else {
        "Unavailable"
    };
    c.dot(103, 395, 4, if connected { p.accent } else { p.dim });
    c.label([114, 383, 120, 23], state, 13, p.dim, 0);
    c.label([294, 94, 175, 25], "Sensitivity", 17, p.text, BOLD);
    if let (Some(stage), Some([x, y])) = (v.stage, v.live) {
        let value = if x == y {
            x.to_string()
        } else {
            format!("{x} × {y}")
        };
        c.label(
            [460, 94, 235, 25],
            &format!("Stage {stage}   /   {value} DPI"),
            13,
            p.dim,
            DT_RIGHT,
        );
        c.dot(708, 107, 5, v.indicator);
    }
    let hint = match v.stage {
        None => "Connect the mouse and refresh to read the active stage.",
        Some(_) if v.stored => "Saves DPI and indicator color to the active stage.",
        _ => "Temporary DPI only. The indicator stays unchanged.",
    };
    c.label([294, 177, 422, 24], hint, 13, p.dim, 0);
    c.fill([294, 213, 420, 1], p.border);
    c.label(
        [294, 229, 290, 25],
        "Primary & side buttons",
        17,
        p.text,
        BOLD,
    );
    c.label(
        [294, 312, 420, 24],
        if v.unlocked {
            "The primary click and side buttons switch together."
        } else {
            "Unlock to change the primary click and side buttons."
        },
        13,
        p.dim,
        0,
    );
    c.fill([294, 348, 420, 1], p.border);
    c.label([294, 361, 240, 26], "Brightness", 17, p.text, BOLD);
    c.label(
        [485, 361, 229, 26],
        "Logo and DPI indicator",
        13,
        p.dim,
        DT_RIGHT,
    );
    slider(c, v, p);
}

fn slider(c: &Canvas, v: &View, p: Palette) {
    let value = v.level.min(100) as i32;
    let x = SLIDER_X + (SLIDER_W * value + 50) / 100;
    c.round([SLIDER_X, 410, SLIDER_W, 5], 2, p.border);
    if x > SLIDER_X {
        c.round([SLIDER_X, 410, x - SLIDER_X, 5], 2, p.accent);
    }
    c.dot(x, 412, 8, p.accent);
    c.frame(
        [539, 395, 74, 35],
        7,
        if v.focus == LEVEL { p.accent } else { p.border },
        p.field,
    );
    c.label([588, 396, 21, 32], "%", 13, p.dim, 0);
}

fn software(c: &Canvas, v: &View, p: Palette) {
    c.label([26, 93, 260, 26], "Software profile", 18, p.text, BOLD);
    c.label([26, 124, 80, 21], "Stage", 13, p.dim, 0);
    c.label([100, 124, 100, 21], "DPI", 13, p.dim, 0);
    c.label([210, 124, 140, 21], "Indicator", 13, p.dim, 0);
    for i in 0..6 {
        let y = 151 + 39 * i as i32;
        let active = v.monitor == Some(i);
        if i < 5 {
            c.label(
                [28, y, 56, 31],
                &format!("{:02}", i + 1),
                14,
                if active { p.accent } else { p.dim },
                BOLD,
            );
            if active {
                c.dot(60, y + 16, 3, p.accent);
            }
            c.frame(
                [96, y, 97, 32],
                7,
                if v.focus == FIELD + i * 2 {
                    p.accent
                } else {
                    p.border
                },
                p.field,
            );
        } else {
            c.label([26, y, 158, 31], "Logo color", 14, p.text, BOLD);
        }
        c.frame(
            [207, y, 141, 32],
            7,
            if v.focus == FIELD + i * 2 + 1 {
                p.accent
            } else {
                p.border
            },
            p.field,
        );
        c.dot(226, y + 16, 8, p.border);
        c.dot(226, y + 16, 7, v.colors[i].unwrap_or(p.field));
    }
    c.fill([375, 96, 1, 332], p.border);
    c.label([402, 93, 290, 26], "Button monitor", 18, p.text, BOLD);
    for (i, name) in BUTTON_NAMES.iter().enumerate() {
        let y = 132 + i as i32 * 33;
        let down = v.pressed & (1 << i) != 0;
        if down {
            c.round([396, y, 318, 31], 7, p.tint);
        }
        c.dot(411, y + 16, 4, if down { p.accent } else { p.border });
        c.label([427, y, 171, 31], name, 14, p.text, 0);
        c.label(
            [594, y, 110, 31],
            &v.counts[i].to_string(),
            14,
            if down { p.accent } else { p.dim },
            DT_RIGHT | BOLD,
        );
    }
    c.label(
        [402, 402, 310, 25],
        if v.running {
            "Stop before playing to restore side buttons."
        } else {
            "Start to test all eight buttons."
        },
        13,
        p.dim,
        0,
    );
}

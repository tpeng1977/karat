//! The window host: a display list in, a pixel buffer out.
//!
//! The language never touches the OS here. `karat run` builds a list of draw commands
//! (`Cmd`) and this module is the only thing that knows about Win32, GDI or a bitmap.
//! The same list renders to a window or, with `--shot`, to PNG frames — which is what
//! makes a GUI demo checkable in CI instead of "it looked fine on my machine".

use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

#[derive(Clone, Copy, Debug)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

#[derive(Clone, Debug)]
pub enum Cmd {
    Fill(Color),
    FillRect(Rect, Color),
    VGrad(Rect, Color, Color),
    RoundRect(Rect, i32, Color),
    Circle { x: i32, y: i32, r: i32, c: Color },
    Ring { x: i32, y: i32, r: i32, w: i32, c: Color },
    Line { x1: i32, y1: i32, x2: i32, y2: i32, w: i32, c: Color },
    Text { rect: Rect, s: String, size: i32, c: Color, centered: bool },
}

#[derive(Clone, Debug, Default)]
pub struct UiOpts {
    /// Stop after this many frames. `None` means "until the window is closed".
    pub frames: Option<u64>,
    /// Write PNG frames here instead of opening a window.
    pub shot_dir: Option<PathBuf>,
    /// With `shot_dir`, save every n-th frame.
    pub every: u64,
}

/// Runs the frame loop. `draw` is called once per frame with the current FPS estimate and
/// returns the display list. It is `FnMut` because the language-side closure it wraps keeps
/// its captured state between frames.
pub fn run_window(
    title: &str,
    w: i32,
    h: i32,
    opts: &UiOpts,
    draw: &mut dyn FnMut(f64) -> Vec<Cmd>,
) -> Result<(), String> {
    #[cfg(windows)]
    {
        win::run(title, w, h, opts, draw)
    }
    #[cfg(not(windows))]
    {
        let _ = (title, w, h, draw);
        let _ = opts;
        Err("the window host is Windows-only in v0.2; use `--shot` on a host with GDI".to_string())
    }
}

#[cfg(windows)]
use crate::png;

#[cfg(windows)]
mod win {
    use super::*;
    use std::ffi::c_void;
    use std::time::{Duration, Instant};

    type Handle = *mut c_void;
    type LResult = isize;

    #[repr(C)]
    struct WndClassExW {
        cb_size: u32,
        style: u32,
        wnd_proc: Option<unsafe extern "system" fn(Handle, u32, usize, isize) -> LResult>,
        cls_extra: i32,
        wnd_extra: i32,
        instance: Handle,
        icon: Handle,
        cursor: Handle,
        background: Handle,
        menu_name: *const u16,
        class_name: *const u16,
        icon_sm: Handle,
    }

    #[repr(C)]
    struct Msg {
        hwnd: Handle,
        message: u32,
        wparam: usize,
        lparam: isize,
        time: u32,
        pt_x: i32,
        pt_y: i32,
    }

    #[repr(C)]
    struct WinRect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    struct PaintStruct {
        hdc: Handle,
        erase: i32,
        rc: WinRect,
        restore: i32,
        inc_update: i32,
        reserved: [u8; 32],
    }

    #[repr(C)]
    struct BitmapInfoHeader {
        size: u32,
        width: i32,
        height: i32,
        planes: u16,
        bit_count: u16,
        compression: u32,
        size_image: u32,
        x_pels: i32,
        y_pels: i32,
        clr_used: u32,
        clr_important: u32,
    }

    #[repr(C)]
    struct RgbQuad {
        b: u8,
        g: u8,
        r: u8,
        a: u8,
    }

    #[repr(C)]
    struct BitmapInfo {
        header: BitmapInfoHeader,
        colors: [RgbQuad; 1],
    }

    #[repr(C)]
    struct Size {
        cx: i32,
        cy: i32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn RegisterClassExW(wc: *const WndClassExW) -> u16;
        fn CreateWindowExW(
            ex: u32,
            class: *const u16,
            title: *const u16,
            style: u32,
            x: i32,
            y: i32,
            w: i32,
            h: i32,
            parent: Handle,
            menu: Handle,
            instance: Handle,
            param: Handle,
        ) -> Handle;
        fn DefWindowProcW(hwnd: Handle, msg: u32, wp: usize, lp: isize) -> LResult;
        fn ShowWindow(hwnd: Handle, cmd: i32) -> i32;
        fn UpdateWindow(hwnd: Handle);
        fn PeekMessageW(msg: *mut Msg, hwnd: Handle, min: u32, max: u32, remove: u32) -> i32;
        fn TranslateMessage(msg: *const Msg) -> i32;
        fn DispatchMessageW(msg: *const Msg) -> LResult;
        fn PostQuitMessage(code: i32);
        fn DestroyWindow(hwnd: Handle) -> i32;
        fn BeginPaint(hwnd: Handle, ps: *mut PaintStruct) -> Handle;
        fn EndPaint(hwnd: Handle, ps: *const PaintStruct) -> i32;
        fn GetClientRect(hwnd: Handle, r: *mut WinRect) -> i32;
        fn GetDC(hwnd: Handle) -> Handle;
        fn ReleaseDC(hwnd: Handle, dc: Handle) -> i32;
        fn SetProcessDPIAware() -> i32;
        fn AdjustWindowRect(r: *mut WinRect, style: u32, menu: i32) -> i32;
        fn LoadCursorW(instance: Handle, name: *const u16) -> Handle;
        fn SetForegroundWindow(hwnd: Handle) -> i32;
        fn SetWindowTextW(hwnd: Handle, s: *const u16) -> i32;
        fn MessageBoxW(hwnd: Handle, text: *const u16, cap: *const u16, ty: u32) -> i32;
    }

    #[link(name = "gdi32")]
    extern "system" {
        fn CreateCompatibleDC(dc: Handle) -> Handle;
        fn CreateDIBSection(dc: Handle, bi: *const BitmapInfo, usage: u32, bits: *mut *mut c_void, section: Handle, offset: u32) -> Handle;
        fn SelectObject(dc: Handle, obj: Handle) -> Handle;
        fn DeleteObject(obj: Handle) -> i32;
        fn DeleteDC(dc: Handle) -> i32;
        fn CreateSolidBrush(color: u32) -> Handle;
        fn CreatePen(style: i32, width: i32, color: u32) -> Handle;
        fn GetStockObject(i: i32) -> Handle;
        fn SetTextColor(dc: Handle, color: u32) -> u32;
        fn SetBkMode(dc: Handle, mode: i32) -> i32;
        fn TextOutW(dc: Handle, x: i32, y: i32, s: *const u16, len: i32) -> i32;
        fn GetTextExtentPoint32W(dc: Handle, s: *const u16, len: i32, sz: *mut Size) -> i32;
        fn CreateFontW(
            height: i32,
            width: i32,
            esc: i32,
            orient: i32,
            weight: i32,
            italic: u32,
            underline: u32,
            strike: u32,
            charset: u32,
            out_precision: u32,
            clip_precision: u32,
            quality: u32,
            pitch: u32,
            face: *const u16,
        ) -> Handle;
        fn BitBlt(dst: Handle, x: i32, y: i32, w: i32, h: i32, src: Handle, sx: i32, sy: i32, rop: u32) -> i32;
        fn Ellipse(dc: Handle, l: i32, t: i32, r: i32, b: i32) -> i32;
        fn RoundRect(dc: Handle, l: i32, t: i32, r: i32, b: i32, ew: i32, eh: i32) -> i32;
        fn MoveToEx(dc: Handle, x: i32, y: i32, old: *mut c_void) -> i32;
        fn LineTo(dc: Handle, x: i32, y: i32) -> i32;
        fn SetTextAlign(dc: Handle, align: u32) -> u32;
    }

    const PM_REMOVE: u32 = 1;
    const WM_DESTROY: u32 = 2;
    const WM_PAINT: u32 = 15;
    const WM_CLOSE: u32 = 16;
    const WM_ERASEBKGND: u32 = 20;
    const WM_QUIT: u32 = 18;
    const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
    const SW_SHOW: i32 = 5;
    const TRANSPARENT: i32 = 1;
    const SRCCOPY: u32 = 0x00CC_0020;
    const NULL_BRUSH: i32 = 5;
    const NULL_PEN: i32 = 8;
    const DIB_RGB_COLORS: u32 = 0;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn colorref(c: Color) -> u32 {
        (c.r as u32) | ((c.g as u32) << 8) | ((c.b as u32) << 16)
    }

    /// A DIB-backed drawing surface. Everything the language draws lands here first, so a
    /// frame can be blitted to a window or written to a PNG without a second code path.
    pub struct Surface {
        dc: Handle,
        bmp: Handle,
        old: Handle,
        px: *mut u32,
        pub w: i32,
        pub h: i32,
        fonts: HashMap<(i32, i32), Handle>,
        brushes: HashMap<u32, Handle>,
        pens: HashMap<(u32, i32), Handle>,
    }

    impl Surface {
        pub fn new(w: i32, h: i32) -> Result<Surface, String> {
            unsafe {
                let screen = GetDC(std::ptr::null_mut());
                if screen.is_null() {
                    return Err("no screen: GDI has no device context".to_string());
                }
                let dc = CreateCompatibleDC(screen);
                let bi = BitmapInfo {
                    header: BitmapInfoHeader {
                        size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                        width: w,
                        height: -h, // top-down
                        planes: 1,
                        bit_count: 32,
                        compression: 0,
                        size_image: (w * h * 4) as u32,
                        x_pels: 0,
                        y_pels: 0,
                        clr_used: 0,
                        clr_important: 0,
                    },
                    colors: [RgbQuad { b: 0, g: 0, r: 0, a: 0 }],
                };
                let mut bits: *mut c_void = std::ptr::null_mut();
                let bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
                if bmp.is_null() || bits.is_null() {
                    ReleaseDC(std::ptr::null_mut(), screen);
                    return Err("CreateDIBSection failed".to_string());
                }
                let old = SelectObject(dc, bmp);
                ReleaseDC(std::ptr::null_mut(), screen);
                Ok(Surface {
                    dc,
                    bmp,
                    old,
                    px: bits as *mut u32,
                    w,
                    h,
                    fonts: HashMap::new(),
                    brushes: HashMap::new(),
                    pens: HashMap::new(),
                })
            }
        }

        pub fn fill_all(&mut self, c: Color) {
            let v = 0xFF00_0000u32 | ((c.r as u32) << 16) | ((c.g as u32) << 8) | (c.b as u32);
            let n = (self.w * self.h) as usize;
            unsafe {
                for i in 0..n {
                    *self.px.add(i) = v;
                }
            }
        }

        fn fill_rect(&mut self, r: Rect, c: Color) {
            let x0 = r.x.max(0);
            let y0 = r.y.max(0);
            let x1 = (r.x + r.w).min(self.w);
            let y1 = (r.y + r.h).min(self.h);
            let v = 0xFF00_0000u32 | ((c.r as u32) << 16) | ((c.g as u32) << 8) | (c.b as u32);
            for y in y0..y1 {
                for x in x0..x1 {
                    unsafe {
                        *self.px.add((y as isize * self.w as isize + x as isize) as usize) = v;
                    }
                }
            }
        }

        fn vgrad(&mut self, r: Rect, top: Color, bottom: Color) {
            let y0 = r.y.max(0);
            let y1 = (r.y + r.h).min(self.h);
            let span = (r.h - 1).max(1) as f32;
            for y in y0..y1 {
                let t = ((y - r.y) as f32 / span).clamp(0.0, 1.0);
                let c = Color {
                    r: (top.r as f32 + (bottom.r as f32 - top.r as f32) * t) as u8,
                    g: (top.g as f32 + (bottom.g as f32 - top.g as f32) * t) as u8,
                    b: (top.b as f32 + (bottom.b as f32 - top.b as f32) * t) as u8,
                };
                self.fill_rect(Rect { x: r.x, y, w: r.w, h: 1 }, c);
            }
        }

        fn brush(&mut self, c: Color) -> Handle {
            let key = colorref(c);
            if let Some(b) = self.brushes.get(&key) {
                return *b;
            }
            let b = unsafe { CreateSolidBrush(key) };
            self.brushes.insert(key, b);
            b
        }

        fn pen(&mut self, c: Color, w: i32) -> Handle {
            let key = (colorref(c), w);
            if let Some(p) = self.pens.get(&key) {
                return *p;
            }
            let p = unsafe { CreatePen(0, w.max(1), key.0) };
            self.pens.insert(key, p);
            p
        }

        fn font(&mut self, size: i32) -> Handle {
            let px = (size * 4 / 3).max(8);
            let weight = if size >= 26 { 600 } else { 400 };
            if let Some(f) = self.fonts.get(&(px, weight)) {
                return *f;
            }
            let face = wide("Segoe UI");
            let f = unsafe {
                CreateFontW(
                    -px,
                    0,
                    0,
                    0,
                    weight,
                    0,
                    0,
                    0,
                    1,
                    5, // CLEARTYPE_QUALITY
                    0,
                    4, // ANTIALIASED_QUALITY… kept for older drivers
                    0,
                    face.as_ptr(),
                )
            };
            self.fonts.insert((px, weight), f);
            f
        }

        pub fn exec(&mut self, cmd: &Cmd) {
            unsafe {
                match cmd {
                    Cmd::Fill(c) => self.fill_all(*c),
                    Cmd::FillRect(r, c) => self.fill_rect(*r, *c),
                    Cmd::VGrad(r, a, b) => self.vgrad(*r, *a, *b),
                    Cmd::RoundRect(r, radius, c) => {
                        let b = self.brush(*c);
                        let old_b = SelectObject(self.dc, b);
                        let old_p = SelectObject(self.dc, GetStockObject(NULL_PEN));
                        let rr = (*radius).max(0);
                        RoundRect(self.dc, r.x, r.y, r.x + r.w, r.y + r.h, rr * 2, rr * 2);
                        SelectObject(self.dc, old_p);
                        SelectObject(self.dc, old_b);
                    }
                    Cmd::Circle { x, y, r, c } => {
                        let b = self.brush(*c);
                        let old_b = SelectObject(self.dc, b);
                        let old_p = SelectObject(self.dc, GetStockObject(NULL_PEN));
                        let rad = (*r).max(1);
                        Ellipse(self.dc, x - rad, y - rad, x + rad, y + rad);
                        SelectObject(self.dc, old_p);
                        SelectObject(self.dc, old_b);
                    }
                    Cmd::Ring { x, y, r, w, c } => {
                        let p = self.pen(*c, *w);
                        let old_p = SelectObject(self.dc, p);
                        let old_b = SelectObject(self.dc, GetStockObject(NULL_BRUSH));
                        Ellipse(self.dc, x - r, y - r, x + r, y + r);
                        SelectObject(self.dc, old_b);
                        SelectObject(self.dc, old_p);
                    }
                    Cmd::Line { x1, y1, x2, y2, w, c } => {
                        let p = self.pen(*c, *w);
                        let old_p = SelectObject(self.dc, p);
                        MoveToEx(self.dc, *x1, *y1, std::ptr::null_mut());
                        LineTo(self.dc, *x2, *y2);
                        SelectObject(self.dc, old_p);
                    }
                    Cmd::Text { rect, s, size, c, centered } => {
                        let f = self.font(*size);
                        let old_f = SelectObject(self.dc, f);
                        SetTextColor(self.dc, colorref(*c));
                        SetBkMode(self.dc, TRANSPARENT);
                        SetTextAlign(self.dc, 0);
                        let u: Vec<u16> = s.encode_utf16().collect();
                        let mut sz = Size { cx: 0, cy: 0 };
                        GetTextExtentPoint32W(self.dc, u.as_ptr(), u.len() as i32, &mut sz);
                        let x = if *centered { rect.x + (rect.w - sz.cx) / 2 } else { rect.x };
                        let y = if rect.h > 0 { rect.y + (rect.h - sz.cy) / 2 } else { rect.y };
                        TextOutW(self.dc, x, y, u.as_ptr(), u.len() as i32);
                        SelectObject(self.dc, old_f);
                    }
                }
            }
        }

        pub fn bgra(&self) -> &[u8] {
            unsafe { std::slice::from_raw_parts(self.px as *const u8, (self.w * self.h * 4) as usize) }
        }
    }

    impl Drop for Surface {
        fn drop(&mut self) {
            unsafe {
                SelectObject(self.dc, self.old);
                for f in self.fonts.values() {
                    DeleteObject(*f);
                }
                for b in self.brushes.values() {
                    DeleteObject(*b);
                }
                for p in self.pens.values() {
                    DeleteObject(*p);
                }
                DeleteObject(self.bmp);
                DeleteDC(self.dc);
            }
        }
    }

    unsafe extern "system" fn wnd_proc(hwnd: Handle, msg: u32, wp: usize, lp: isize) -> LResult {
        match msg {
            WM_DESTROY => {
                PostQuitMessage(0);
                0
            }
            WM_CLOSE => {
                DestroyWindow(hwnd);
                0
            }
            WM_ERASEBKGND => 1,
            WM_PAINT => {
                let mut ps: PaintStruct = std::mem::zeroed();
                BeginPaint(hwnd, &mut ps);
                EndPaint(hwnd, &ps);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }

    pub fn run(
        title: &str,
        w: i32,
        h: i32,
        opts: &UiOpts,
        draw: &mut dyn FnMut(f64) -> Vec<Cmd>,
    ) -> Result<(), String> {
        if opts.shot_dir.is_some() {
            return render_frames(w, h, opts, draw);
        }
        unsafe {
            SetProcessDPIAware();
            let class = wide("KaratWindow");
            let wc = WndClassExW {
                cb_size: std::mem::size_of::<WndClassExW>() as u32,
                style: 0,
                wnd_proc: Some(wnd_proc),
                cls_extra: 0,
                wnd_extra: 0,
                instance: std::ptr::null_mut(),
                icon: std::ptr::null_mut(),
                cursor: LoadCursorW(std::ptr::null_mut(), 32512 as *const u16),
                background: std::ptr::null_mut(),
                menu_name: std::ptr::null(),
                class_name: class.as_ptr(),
                icon_sm: std::ptr::null_mut(),
            };
            if RegisterClassExW(&wc) == 0 {
                return Err("RegisterClassExW failed".to_string());
            }
            // Client area exactly w×h: the language draws in client coordinates.
            let mut wr = WinRect { left: 0, top: 0, right: w, bottom: h };
            AdjustWindowRect(&mut wr, WS_OVERLAPPEDWINDOW, 0);
            let (ww, wh) = (wr.right - wr.left, wr.bottom - wr.top);
            let t = wide(title);
            let hwnd = CreateWindowExW(
                0,
                class.as_ptr(),
                t.as_ptr(),
                WS_OVERLAPPEDWINDOW,
                120,
                90,
                ww,
                wh,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
            if hwnd.is_null() {
                return Err("CreateWindowExW failed (is there an interactive desktop?)".to_string());
            }
            ShowWindow(hwnd, SW_SHOW);
            UpdateWindow(hwnd);
            SetForegroundWindow(hwnd);

            let mut surf = Surface::new(w, h)?;
            let mut last = Instant::now();
            let mut fps = 60.0f64;
            let mut frames = 0u64;

            loop {
                let mut msg: Msg = std::mem::zeroed();
                let mut quit = false;
                while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                    if msg.message == WM_QUIT {
                        quit = true;
                        break;
                    }
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                if quit {
                    break;
                }
                let cmds = draw(fps);
                surf.fill_all(Color { r: 0, g: 0, b: 0 });
                for c in &cmds {
                    surf.exec(c);
                }
                let dc = GetDC(hwnd);
                if !dc.is_null() {
                    BitBlt(dc, 0, 0, w, h, surf.dc, 0, 0, SRCCOPY);
                    ReleaseDC(hwnd, dc);
                }
                let dt = last.elapsed().as_secs_f64();
                if dt > 0.0 {
                    fps = fps * 0.88 + (1.0 / dt) * 0.12;
                }
                last = Instant::now();
                frames += 1;
                if let Some(n) = opts.frames {
                    if frames >= n {
                        break;
                    }
                }
                std::thread::sleep(Duration::from_millis(14));
            }
            DestroyWindow(hwnd);
            Ok(())
        }
    }

    /// Offscreen: same display lists, no window, one PNG per `every`-th frame. This is the
    /// path CI uses, and the one that produces the screenshots in `docs/`.
    pub fn render_frames(
        w: i32,
        h: i32,
        opts: &UiOpts,
        draw: &mut dyn FnMut(f64) -> Vec<Cmd>,
    ) -> Result<(), String> {
        let dir = opts.shot_dir.clone().unwrap_or_else(|| PathBuf::from("."));
        std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
        let mut surf = Surface::new(w, h)?;
        let total = opts.frames.unwrap_or(1);
        let every = opts.every.max(1);
        for f in 0..total {
            let cmds = draw(60.0);
            surf.fill_all(Color { r: 0, g: 0, b: 0 });
            for c in &cmds {
                surf.exec(c);
            }
            if f % every == 0 {
                let path = dir.join(format!("frame_{f:04}.png"));
                let bgra = surf.bgra();
                let mut rgb = Vec::with_capacity((w * h * 3) as usize);
                for i in (0..bgra.len()).step_by(4) {
                    rgb.push(bgra[i + 2]);
                    rgb.push(bgra[i + 1]);
                    rgb.push(bgra[i]);
                }
                png::write_rgb(&path, w as u32, h as u32, &rgb)
                    .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
                println!("wrote {}", path.display().to_string().replace('\\', "/"));
            }
        }
        Ok(())
    }

    #[allow(dead_code)]
    fn alert(text: &str) {
        unsafe {
            let t = wide(text);
            let c = wide("karat");
            MessageBoxW(std::ptr::null_mut(), t.as_ptr(), c.as_ptr(), 0);
        }
    }

    #[allow(dead_code)]
    pub fn retitle(hwnd: Handle, title: &str) {
        unsafe {
            let t = wide(title);
            SetWindowTextW(hwnd, t.as_ptr());
        }
    }

    #[allow(dead_code)]
    pub fn client_size(hwnd: Handle) -> (i32, i32) {
        unsafe {
            let mut r = WinRect { left: 0, top: 0, right: 0, bottom: 0 };
            GetClientRect(hwnd, &mut r);
            (r.right - r.left, r.bottom - r.top)
        }
    }
}

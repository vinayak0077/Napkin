#![windows_subsystem = "windows"]
mod dialog;
mod history;
mod text;
use std::{cell::RefCell, path::PathBuf, ptr::{null, null_mut}};
use text::Doc;
use windows_sys::Win32::{Foundation::*, Graphics::{Dwm::*, Gdi::*}, System::{DataExchange::*, LibraryLoader::*, Memory::*},
    UI::{Controls::Dialogs::*, HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*}};

const fn rgb(r: u32, g: u32, b: u32) -> u32 { r | g << 8 | b << 16 }
const BG: u32 = rgb(10, 10, 12);
const BAR: u32 = rgb(16, 16, 19);
const TEAL: u32 = rgb(24, 188, 156);
const SEL: u32 = rgb(16, 62, 56);
const FG: u32 = rgb(222, 222, 224);
const DIM: u32 = rgb(130, 130, 136);

struct App { d: Doc, path: Option<PathBuf>, font: HFONT, ui: HFONT, lh: i32, s: f32, top: usize, left: i32, high: u16, drag: bool, wheel: i32, hover: i32, on: bool, id: String, list: Option<Vec<history::Note>> }
thread_local!(static APP: RefCell<Option<App>> = RefCell::new(None));
// Never hold this borrow across a modal dialog: the window repaints while it is open.
fn with<R>(f: impl FnOnce(&mut App) -> R) -> R { APP.with(|a| f(a.borrow_mut().as_mut().unwrap())) }
fn w(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }
fn shown(c: &[char]) -> Vec<u16> { c.iter().collect::<String>().replace('\t', "    ").encode_utf16().collect() }

impl App {
    fn px(&self, v: i32) -> i32 { (v as f32 * self.s) as i32 }
    unsafe fn width(&self, dc: HDC, a: usize, b: usize) -> i32 {
        let t = shown(&self.d.t[a..b]);
        let mut z: SIZE = std::mem::zeroed();
        GetTextExtentPoint32W(dc, t.as_ptr(), t.len() as i32, &mut z);
        z.cx
    }
    unsafe fn hit(&self, h: HWND, x: i32, y: i32) -> usize {
        let line = (self.top as i32 + (y - self.px(56)).div_euclid(self.lh)).clamp(0, self.d.lines.len() as i32 - 1) as usize;
        let (a, b) = self.d.line(line);
        let dc = GetDC(h);
        let old = SelectObject(dc, self.font);
        let x = x - self.px(20) + self.left;
        let (mut lo, mut hi) = (a, b);
        while lo < hi {
            let m = (lo + hi) / 2;
            if (self.width(dc, a, m) + self.width(dc, a, m + 1)) / 2 < x { lo = m + 1 } else { hi = m }
        }
        SelectObject(dc, old);
        ReleaseDC(h, dc);
        lo
    }
    unsafe fn rows(&self, h: HWND) -> usize {
        let mut r: RECT = std::mem::zeroed();
        GetClientRect(h, &mut r);
        ((r.bottom - self.px(84)) / self.lh).max(1) as usize
    }
    unsafe fn follow(&mut self, h: HWND) {
        let (l, rows) = (self.d.line_of(self.d.caret), self.rows(h));
        if l < self.top { self.top = l }
        if l >= self.top + rows { self.top = l + 1 - rows }
        let dc = GetDC(h);
        let old = SelectObject(dc, self.font);
        let x = self.width(dc, self.d.line(l).0, self.d.caret);
        SelectObject(dc, old);
        ReleaseDC(h, dc);
        let mut r: RECT = std::mem::zeroed();
        GetClientRect(h, &mut r);
        let view = r.right - self.px(44);
        if x < self.left { self.left = (x - view / 4).max(0) }
        if x > self.left + view { self.left = x - view * 3 / 4 }
    }
    unsafe fn fill(dc: HDC, l: i32, t: i32, r: i32, b: i32, c: u32) {
        SetDCBrushColor(dc, c);
        FillRect(dc, &RECT { left: l, top: t, right: r, bottom: b }, GetStockObject(DC_BRUSH));
    }
    fn button_at(&self, x: i32, y: i32) -> i32 {
        let (l, step) = (x - self.px(10), self.px(78));
        if y >= self.px(8) && y < self.px(38) && l >= 0 && l / step < 4 && l % step < self.px(72) { l / step } else { -1 }
    }
    unsafe fn label(&self, dc: HDC, x: i32, y: i32, s: &str, c: u32) {
        let t = w(s);
        SetTextColor(dc, c);
        TextOutW(dc, x, y, t.as_ptr(), t.len() as i32 - 1);
    }
    unsafe fn paint(&self, h: HWND) {
        let mut ps: PAINTSTRUCT = std::mem::zeroed();
        let screen = BeginPaint(h, &mut ps);
        let mut r: RECT = std::mem::zeroed();
        GetClientRect(h, &mut r);
        let dc = CreateCompatibleDC(screen);
        let bmp = CreateCompatibleBitmap(screen, r.right.max(1), r.bottom.max(1));
        let oldb = SelectObject(dc, bmp);
        let oldf = SelectObject(dc, self.font);
        SetBkMode(dc, TRANSPARENT as _);
        Self::fill(dc, 0, 0, r.right, r.bottom, BG);
        let (sa, sb) = self.d.sel();
        let x0 = self.px(20) - self.left;
        for i in self.top..self.d.lines.len().min(self.top + self.rows(h) + 1) {
            let y = self.px(56) + (i - self.top) as i32 * self.lh;
            let (a, b) = self.d.line(i);
            if sa < sb && sa <= b && sb > a {
                let from = x0 + self.width(dc, a, sa.max(a));
                let to = x0 + self.width(dc, a, sb.min(b)) + if sb > b { self.px(6) } else { 0 };
                Self::fill(dc, from, y, to, y + self.lh, SEL);
            }
            let t = shown(&self.d.t[a..b]);
            SetTextColor(dc, FG);
            // GDI limits one call to 8192 units
            TextOutW(dc, x0, y, t.as_ptr(), t.len().min(8192) as i32);
            if (a..=b).contains(&self.d.caret) && self.on && GetFocus() == h {
                let cx = x0 + self.width(dc, a, self.d.caret);
                Self::fill(dc, cx, y, cx + self.px(2), y + self.lh, TEAL);
            }
        }
        SelectObject(dc, self.ui);
        Self::fill(dc, 0, 0, r.right, self.px(46), BAR);
        SetTextAlign(dc, TA_CENTER);
        for (i, name) in ["New", "Open", "Save", "Recent"].iter().enumerate() {
            let x = self.px(10 + i as i32 * 78);
            let c = if i == 2 && self.d.dirty() { TEAL } else if self.hover == i as i32 { FG } else { rgb(176, 176, 182) };
            self.label(dc, x + self.px(36), self.px(13), name, c);
            if self.hover == i as i32 { Self::fill(dc, x + self.px(18), self.px(36), x + self.px(54), self.px(38), TEAL) }
        }
        SetTextAlign(dc, TA_RIGHT);
        if let Some(k) = ["Ctrl+N", "Ctrl+O", "Ctrl+S", "Ctrl+R"].get(self.hover as usize) { self.label(dc, r.right - self.px(16), self.px(14), k, DIM) }
        if let Some(list) = &self.list {
            SelectObject(dc, self.ui);
            Self::fill(dc, 0, self.px(46), r.right, r.bottom, BG);
            if list.is_empty() { self.label(dc, self.px(24), self.px(60), "No recent notes yet", DIM) }
            for (i, n) in list.iter().enumerate() {
                let y = self.px(56 + i as i32 * 32);
                let name = match (&n.path, &n.draft) {
                    (Some(p), _) => p.display().to_string(),
                    (None, Some(t)) => t.trim_start_matches('\u{feff}').trim().lines().next().unwrap_or("Blank note").chars().take(60).collect(),
                    _ => "Blank note".into(),
                };
                self.label(dc, self.px(24), y, &name, FG);
                if n.draft.is_some() {
                    SetTextAlign(dc, TA_RIGHT);
                    self.label(dc, r.right - self.px(24), y, "unsaved", TEAL);
                    SetTextAlign(dc, TA_LEFT);
                }
            }
        }
        let st = r.bottom - self.px(28);
        Self::fill(dc, 0, st, r.right, r.bottom, BAR);
        let l = self.d.line_of(self.d.caret);
        let info = format!("{}    UTF-8", if self.d.crlf { "CRLF" } else { "LF" });
        self.label(dc, r.right - self.px(16), st + self.px(5), &info, DIM);
        SetTextAlign(dc, TA_LEFT);
        self.label(dc, self.px(20), st + self.px(5), &format!("Ln {}, Col {}    {} characters", l + 1,
            self.d.caret - self.d.line(l).0 + 1, self.d.t.len()), DIM);
        BitBlt(screen, 0, 0, r.right, r.bottom, dc, 0, 0, SRCCOPY);
        SelectObject(dc, oldf);
        SelectObject(dc, oldb);
        DeleteObject(bmp);
        DeleteDC(dc);
        EndPaint(h, &ps);
    }
}

// Shows the caret solid and restarts its blink; no timer runs while unfocused.
unsafe fn blink(h: HWND) {
    with(|a| a.on = true);
    let t = GetCaretBlinkTime();
    if GetFocus() == h && t != 0 && t != u32::MAX { SetTimer(h, 1, t, None); }
    InvalidateRect(h, null(), 0);
}
unsafe fn refresh(h: HWND, follow: bool) {
    let title = with(|a| {
        if follow { a.follow(h) }
        let name = a.path.as_ref().and_then(|p| p.file_name()).map_or("Untitled".into(), |n| n.to_string_lossy().into_owned());
        format!("{}{name} - Napkin", if a.d.dirty() { "● " } else { "" })
    });
    SetWindowTextW(h, w(&title).as_ptr());
    SetTimer(h, 2, 1000, None);
    blink(h);
}
unsafe fn popup(h: HWND, text: &str, buttons: &'static [&'static str]) -> usize {
    let (font, s) = with(|a| (a.ui, a.s));
    dialog::show(h, text, buttons, font, s)
}
unsafe fn pick(h: HWND, save: bool) -> Option<PathBuf> {
    let mut buf = [0u16; 4096];
    let filter = w("Text files\0*.txt;*.md;*.log\0All files\0*.*\0");
    let ext = w("txt");
    let mut o: OPENFILENAMEW = std::mem::zeroed();
    o.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    o.hwndOwner = h;
    o.lpstrFilter = filter.as_ptr();
    o.lpstrFile = buf.as_mut_ptr();
    o.nMaxFile = buf.len() as u32;
    o.lpstrDefExt = ext.as_ptr();
    o.Flags = OFN_NOCHANGEDIR | if save { OFN_OVERWRITEPROMPT } else { OFN_FILEMUSTEXIST };
    let ok = if save { GetSaveFileNameW(&mut o) } else { GetOpenFileNameW(&mut o) };
    let n = buf.iter().position(|&c| c == 0).unwrap_or(0);
    (ok != 0).then(|| std::os::windows::ffi::OsStringExt::from_wide(&buf[..n])).map(|s: std::ffi::OsString| s.into())
}
unsafe fn save(h: HWND, ask: bool) -> bool {
    let Some(p) = with(|a| a.path.clone()).filter(|_| !ask).or_else(|| pick(h, true)) else { return false };
    let res = with(|a| {
        let r = text::write(&p, &a.d);
        if r.is_ok() { a.path = Some(p.clone()); a.d.mark_saved() }
        r
    });
    if let Err(e) = &res { popup(h, &format!("Could not save: {e}"), &["OK"]); }
    refresh(h, false);
    res.is_ok()
}
// Stores the current note so it can come back, saved or not.
fn remember() -> std::io::Result<()> {
    with(|a| {
        let empty = a.path.is_none() && a.d.t.is_empty();
        let id = a.path.as_deref().map_or_else(|| if a.id.contains('-') { a.id.clone() } else { history::new_id() }, history::id_for);
        if a.id != id { history::remove(&a.id); a.id = id }
        if empty { history::remove(&a.id); return history::set_last("") }
        let draft = a.d.dirty().then(|| text::encode(&a.d));
        history::put(&a.id, a.path.as_deref(), draft.as_deref())?;
        history::set_last(&a.id)
    })
}
unsafe fn keep(h: HWND) -> bool {
    match remember() {
        Ok(()) => true,
        Err(e) => !with(|a| a.d.dirty()) || popup(h, &format!("Could not keep this draft: {e}"), &["Discard", "Cancel"]) == 0,
    }
}
fn set(d: Doc, path: Option<PathBuf>, id: String) {
    with(|a| { a.d = d; a.path = path; a.id = id; a.top = 0; a.left = 0; a.list = None });
}
unsafe fn load(h: HWND, n: history::Note) {
    match (n.draft, n.path) {
        (Some(t), p) => { set(text::draft(&t), p, n.id); refresh(h, true) }
        (None, Some(p)) => open(h, p),
        _ => {}
    }
}
unsafe fn open(h: HWND, p: PathBuf) {
    let id = history::id_for(&p);
    if let Some(t) = history::get(&id).and_then(|n| n.draft) { set(text::draft(&t), Some(p), id) }
    else {
        match text::read(&p) {
            Ok(d) => set(d, Some(p), id),
            Err(e) => { popup(h, &format!("Could not open: {e}"), &["OK"]); }
        }
    }
    refresh(h, true);
}
unsafe fn command(h: HWND, c: u8) {
    if c != b'R' { with(|a| a.list = None) }
    match c {
        b'N' => if keep(h) { set(Doc::new(), None, history::new_id()); refresh(h, true) },
        b'O' => if let Some(p) = pick(h, false) { if keep(h) { open(h, p) } },
        b'R' => if with(|a| a.list.take()).is_none() && keep(h) { let v = history::recent(); with(|a| a.list = Some(v)) },
        _ => { save(h, GetKeyState(VK_SHIFT as i32) < 0); }
    }
    InvalidateRect(h, null(), 0);
}
unsafe fn copy(h: HWND) -> bool {
    let s = with(|a| { let (x, y) = a.d.sel(); a.d.t[x..y].iter().collect::<String>() });
    if s.is_empty() || OpenClipboard(h) == 0 { return false }
    let u = w(&s.replace('\n', "\r\n"));
    let g = GlobalAlloc(GMEM_MOVEABLE, u.len() * 2);
    let p = GlobalLock(g) as *mut u16;
    let ok = !p.is_null() && {
        std::ptr::copy_nonoverlapping(u.as_ptr(), p, u.len());
        GlobalUnlock(g);
        EmptyClipboard();
        SetClipboardData(13, g as _) != 0
    };
    CloseClipboard();
    ok
}
unsafe fn paste(h: HWND) {
    if OpenClipboard(h) == 0 { return }
    let g = GetClipboardData(13);
    if g != 0 {
        let p = GlobalLock(g as _) as *const u16;
        if !p.is_null() {
            let mut n = 0;
            while *p.add(n) != 0 { n += 1 }
            let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, n)).replace("\r\n", "\n");
            with(|a| a.d.insert(&s));
            GlobalUnlock(g as _);
        }
    }
    CloseClipboard();
}
unsafe fn key(h: HWND, k: u16) {
    let (ctrl, shift) = (GetKeyState(VK_CONTROL as i32) < 0, GetKeyState(VK_SHIFT as i32) < 0);
    if GetKeyState(VK_MENU as i32) < 0 { return } // AltGr arrives as Ctrl+Alt
    if with(|a| a.list.is_some()) && !ctrl {
        if k == VK_ESCAPE { with(|a| a.list = None); InvalidateRect(h, null(), 0); }
        return;
    }
    if ctrl {
        if !matches!(k as u8, b'N' | b'O' | b'R') { with(|a| a.list = None) }
        match k as u8 {
            b'N' | b'O' | b'S' | b'R' => return command(h, k as u8),
            b'C' => { copy(h); }
            b'X' => if copy(h) { with(|a| a.d.insert("")) },
            b'V' => paste(h),
            b'A' => with(|a| { a.d.anchor = 0; a.d.caret = a.d.t.len() }),
            b'Z' => with(|a| a.d.undo()),
            b'Y' => with(|a| a.d.redo()),
            _ => {}
        }
    }
    with(|a| {
        let (c, len) = (a.d.caret, a.d.t.len());
        let l = a.d.line_of(c);
        let col = c - a.d.line(l).0;
        let page = a.rows(h);
        let vert = |d: &Doc, n: usize| { let (s, e) = d.line(n.min(d.lines.len() - 1)); (s + col).min(e) };
        let to = match k {
            VK_LEFT if ctrl => a.d.word(c, false), VK_RIGHT if ctrl => a.d.word(c, true),
            VK_LEFT => c.saturating_sub(1), VK_RIGHT => (c + 1).min(len),
            VK_UP => vert(&a.d, l.saturating_sub(1)), VK_DOWN => vert(&a.d, l + 1),
            VK_PRIOR => vert(&a.d, l.saturating_sub(page)), VK_NEXT => vert(&a.d, l + page),
            VK_HOME => if ctrl { 0 } else { a.d.line(l).0 },
            VK_END => if ctrl { len } else { a.d.line(l).1 },
            VK_BACK | VK_DELETE => {
                if a.d.anchor == c {
                    a.d.anchor = match (k == VK_BACK, ctrl) { (true, true) => a.d.word(c, false), (true, false) => c.saturating_sub(1),
                        (false, true) => a.d.word(c, true), (false, false) => (c + 1).min(len) };
                }
                a.d.insert("");
                return;
            }
            _ => return,
        };
        a.d.caret = to;
        if !shift { a.d.anchor = to }
    });
    if !matches!(k, VK_SHIFT | VK_CONTROL) { refresh(h, true) }
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let (x, y) = ((lp & 0xffff) as i16 as i32, (lp >> 16) as i16 as i32);
    if APP.with(|a| a.try_borrow().map_or(true, |a| a.is_none())) { return DefWindowProcW(h, m, wp, lp) }
    match m {
        WM_PAINT => with(|a| a.paint(h)),
        WM_ERASEBKGND => return 1,
        WM_SIZE => { InvalidateRect(h, null(), 0); }
        WM_SETFOCUS => blink(h),
        WM_KILLFOCUS => { KillTimer(h, 1); InvalidateRect(h, null(), 0); }
        WM_TIMER if wp == 2 => { KillTimer(h, 2); let _ = remember(); }
        WM_TIMER => { with(|a| a.on = !a.on); InvalidateRect(h, null(), 0); }
        WM_SETCURSOR if (lp & 0xffff) as u32 == HTCLIENT => {
            let mut p: POINT = std::mem::zeroed();
            GetCursorPos(&mut p);
            ScreenToClient(h, &mut p);
            let mut r: RECT = std::mem::zeroed();
            GetClientRect(h, &mut r);
            let id = with(|a| if a.button_at(p.x, p.y) >= 0 { IDC_HAND } else if p.y < a.px(46) || p.y >= r.bottom - a.px(28) { IDC_ARROW } else if let Some(l) = &a.list { if p.y >= a.px(50) && p.y < a.px(50 + 32 * l.len() as i32) { IDC_HAND } else { IDC_ARROW } } else { IDC_IBEAM });
            SetCursor(LoadCursorW(0, id));
            return 1;
        }
        // WM_MOUSELEAVE
        0x02A3 => { with(|a| a.hover = -1); InvalidateRect(h, null(), 0); }
        WM_KEYDOWN => key(h, wp as u16),
        WM_CHAR => {
            let u = wp as u16;
            if with(|a| a.list.is_none()) && (u >= 32 && u != 127 || u == 13 || u == 9) {
                with(|a| {
                    if (0xD800..0xDC00).contains(&u) { a.high = u; return }
                    let units = if a.high != 0 { vec![a.high, u] } else { vec![u] };
                    a.high = 0;
                    a.d.insert(&String::from_utf16_lossy(&units).replace('\r', "\n"));
                });
                refresh(h, true);
            }
        }
        WM_LBUTTONDOWN => {
            SetFocus(h);
            let (btn, bar) = with(|a| (a.button_at(x, y), y < a.px(46)));
            if bar {
                if let Some(&c) = b"NOSR".get(btn as usize) { command(h, c) }
            } else if with(|a| a.list.is_some()) {
                let note = with(|a| {
                    let row = (y - a.px(50)).div_euclid(a.px(32));
                    let l = a.list.as_mut().unwrap();
                    (row >= 0 && (row as usize) < l.len()).then(|| l.remove(row as usize))
                });
                if let Some(n) = note { load(h, n) }
            } else {
                with(|a| { let i = a.hit(h, x, y); a.d.caret = i; if GetKeyState(VK_SHIFT as i32) >= 0 { a.d.anchor = i } a.drag = true });
                SetCapture(h);
                refresh(h, false);
            }
        }
        WM_LBUTTONDBLCLK if with(|a| a.list.is_none()) => {
            with(|a| if y >= a.px(46) { let i = a.hit(h, x, y); a.d.anchor = a.d.word((i + 1).min(a.d.t.len()), false); a.d.caret = a.d.word(i, true) });
            refresh(h, false);
        }
        WM_MOUSEMOVE => {
            let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
            TrackMouseEvent(&mut t);
            if with(|a| a.drag) { with(|a| a.d.caret = a.hit(h, x, y)); refresh(h, true) }
            else if with(|a| { let n = a.button_at(x, y); std::mem::replace(&mut a.hover, n) != n }) { InvalidateRect(h, null(), 0); }
        }
        WM_LBUTTONUP => { with(|a| a.drag = false); ReleaseCapture(); }
        WM_MOUSEWHEEL => {
            with(|a| {
                a.wheel += (wp >> 16) as i16 as i32;
                let n = a.wheel / 40;
                a.wheel %= 40;
                a.top = (a.top as i32 - n).clamp(0, a.d.lines.len() as i32 - 1) as usize;
            });
            InvalidateRect(h, null(), 0);
        }
        WM_CLOSE => if keep(h) { DestroyWindow(h); },
        WM_QUERYENDSESSION => return keep(h) as LRESULT,
        WM_DESTROY => PostQuitMessage(0),
        _ => return DefWindowProcW(h, m, wp, lp),
    }
    0
}

fn main() {
    unsafe {
        SetProcessDPIAware();
        let s = GetDpiForSystem() as f32 / 96.0;
        let font = |px: f32, face: &str| CreateFontW(-((px * s) as i32), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, w(face).as_ptr());
        let inst = GetModuleHandleW(null());
        let class = w("Napkin");
        let mut c: WNDCLASSW = std::mem::zeroed();
        c.style = CS_DBLCLKS;
        c.lpfnWndProc = Some(proc);
        c.hInstance = inst;
        c.hIcon = LoadIconW(inst, 1 as *const u16);
        c.hCursor = LoadCursorW(0, IDC_IBEAM);
        c.lpszClassName = class.as_ptr();
        RegisterClassW(&c);
        let h = CreateWindowExW(0, class.as_ptr(), class.as_ptr(), WS_OVERLAPPEDWINDOW, CW_USEDEFAULT, CW_USEDEFAULT,
            (900.0 * s) as i32, (600.0 * s) as i32, 0, 0, inst, null_mut());
        // dark title bar; caption colour needs Windows 11
        for (attr, v) in [(20u32, 1u32), (34, BAR), (35, BAR), (36, FG)] { DwmSetWindowAttribute(h, attr as _, &v as *const u32 as _, 4); }
        APP.with(|a| *a.borrow_mut() = Some(App { d: Doc::new(), path: None, font: font(17.0, "Consolas"), ui: font(15.0, "Segoe UI"),
            lh: (22.0 * s) as i32, s, top: 0, left: 0, high: 0, drag: false, wheel: 0, hover: -1, on: true, id: history::new_id(), list: None }));
        match std::env::args_os().nth(1) {
            Some(p) if std::path::Path::new(&p).exists() => open(h, p.into()),
            Some(p) => { with(|a| a.path = Some(p.into())); refresh(h, false) }
            // a second window starts blank so two windows never edit one draft
            None => match history::last().filter(|_| FindWindowExW(0, FindWindowExW(0, 0, class.as_ptr(), null()), class.as_ptr(), null()) == 0) {
                Some(n) => load(h, n),
                None => refresh(h, false),
            },
        }
        ShowWindow(h, SW_SHOWDEFAULT);
        let mut m: MSG = std::mem::zeroed();
        while GetMessageW(&mut m, 0, 0, 0) > 0 { TranslateMessage(&m); DispatchMessageW(&m); }
    }
}

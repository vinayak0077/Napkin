use std::cell::RefCell;
use windows_sys::Win32::{Foundation::*, Graphics::{Dwm::*, Gdi::*}, System::LibraryLoader::*,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*}};
use crate::{w, rgb, BAR, BG, DIM, FG, TEAL};

#[derive(Clone)]
struct Dlg { text: String, buttons: &'static [&'static str], focus: usize, result: Option<usize>, font: HFONT, s: f32 }
thread_local!(static DLG: RefCell<Option<Dlg>> = RefCell::new(None));
const W: i32 = 380;
const H: i32 = 150;
const BW: i32 = 110;

unsafe fn paint(h: HWND, d: &Dlg) {
    let px = |v: i32| (v as f32 * d.s) as i32;
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let dc = BeginPaint(h, &mut ps);
    let fill = |r: RECT, c: u32| { SetDCBrushColor(dc, c); FillRect(dc, &r, GetStockObject(DC_BRUSH)); };
    let text = |s: &str, mut r: RECT, c: u32, f: u32| {
        SetTextColor(dc, c);
        DrawTextW(dc, w(s).as_ptr(), -1, &mut r, f | DT_NOPREFIX);
    };
    SelectObject(dc, d.font);
    SetBkMode(dc, TRANSPARENT as _);
    fill(RECT { left: 0, top: 0, right: px(W), bottom: px(H) }, BG);
    fill(RECT { left: 0, top: px(96), right: px(W), bottom: px(H) }, BAR);
    text("Napkin", RECT { left: px(20), top: px(14), right: px(W - 20), bottom: px(34) }, DIM, DT_LEFT);
    text(&d.text, RECT { left: px(20), top: px(42), right: px(W - 20), bottom: px(92) }, FG, DT_WORDBREAK);
    let first = W - 12 - BW * d.buttons.len() as i32;
    for (i, b) in d.buttons.iter().enumerate() {
        let x = first + BW * i as i32;
        let on = i == d.focus;
        text(b, RECT { left: px(x), top: px(112), right: px(x + BW), bottom: px(134) }, if on { TEAL } else { FG }, DT_CENTER);
        if on { fill(RECT { left: px(x + 30), top: px(135), right: px(x + BW - 30), bottom: px(137) }, TEAL) }
    }
    EndPaint(h, &ps);
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let Some(mut d) = DLG.with(|d| d.borrow().clone()) else { return DefWindowProcW(h, m, wp, lp) };
    let n = d.buttons.len();
    let at = || {
        let (x, y) = (((lp & 0xffff) as i16 as f32 / d.s) as i32, ((lp >> 16) as i16 as f32 / d.s) as i32);
        let i = x - (W - 12 - BW * n as i32);
        (y >= 104 && y < H - 6 && i >= 0 && i < BW * n as i32).then(|| (i / BW) as usize)
    };
    match m {
        WM_PAINT => { paint(h, &d); return 0 }
        WM_MOUSEMOVE => match at() { Some(i) if i != d.focus => d.focus = i, _ => return 0 },
        WM_SETCURSOR => {
            let mut p: POINT = std::mem::zeroed();
            GetCursorPos(&mut p);
            ScreenToClient(h, &mut p);
            let (x, y) = ((p.x as f32 / d.s) as i32, (p.y as f32 / d.s) as i32);
            let hand = y >= 104 && x >= W - 12 - BW * n as i32 && x < W - 12;
            SetCursor(LoadCursorW(0, if hand { IDC_HAND } else { IDC_ARROW }));
            return 1;
        }
        WM_LBUTTONUP => d.result = at(),
        WM_KEYDOWN => match wp as u16 {
            VK_RETURN | VK_SPACE => d.result = Some(d.focus),
            VK_ESCAPE => d.result = Some(n - 1),
            VK_LEFT => d.focus = (d.focus + n - 1) % n,
            VK_RIGHT => d.focus = (d.focus + 1) % n,
            VK_TAB => d.focus = (d.focus + if GetKeyState(VK_SHIFT as i32) < 0 { n - 1 } else { 1 }) % n,
            _ => return 0,
        },
        WM_CLOSE => d.result = Some(n - 1),
        _ => return DefWindowProcW(h, m, wp, lp),
    }
    DLG.with(|s| *s.borrow_mut() = Some(d));
    InvalidateRect(h, std::ptr::null(), 0);
    0
}

/// Modal popup. The last button is the Escape answer.
pub unsafe fn show(owner: HWND, text: &str, buttons: &'static [&'static str], font: HFONT, s: f32) -> usize {
    let cancel = buttons.len() - 1;
    if DLG.with(|d| d.borrow().is_some()) { return cancel }
    let inst = GetModuleHandleW(std::ptr::null());
    let class = w("NapkinDialog");
    let mut c: WNDCLASSW = std::mem::zeroed();
    c.lpfnWndProc = Some(proc);
    c.hInstance = inst;
    c.lpszClassName = class.as_ptr();
    RegisterClassW(&c);
    let (cx, cy) = ((W as f32 * s) as i32, (H as f32 * s) as i32);
    let mut r: RECT = std::mem::zeroed();
    GetWindowRect(owner, &mut r);
    if IsIconic(owner) != 0 { ShowWindow(owner, SW_RESTORE); GetWindowRect(owner, &mut r); }
    DLG.with(|d| *d.borrow_mut() = Some(Dlg { text: text.into(), buttons, focus: 0, result: None, font, s }));
    let h = CreateWindowExW(0, class.as_ptr(), class.as_ptr(), WS_POPUP, (r.left + r.right - cx) / 2, (r.top + r.bottom - cy) / 2,
        cx, cy, owner, 0, inst, std::ptr::null());
    // rounded corners and a subtle border (Windows 11)
    for (attr, v) in [(33u32, 2u32), (34, rgb(48, 48, 56))] { DwmSetWindowAttribute(h, attr as _, &v as *const u32 as _, 4); }
    EnableWindow(owner, 0);
    ShowWindow(h, SW_SHOW);
    SetFocus(h);
    let mut m: MSG = std::mem::zeroed();
    let answer = loop {
        if let Some(a) = DLG.with(|d| d.borrow().as_ref().and_then(|d| d.result)) { break a }
        if GetMessageW(&mut m, 0, 0, 0) <= 0 { PostQuitMessage(0); break cancel }
        DispatchMessageW(&m);
        // no TranslateMessage: the dialog only needs key-down
    };
    EnableWindow(owner, 1);
    DestroyWindow(h);
    DLG.with(|d| *d.borrow_mut() = None);
    SetFocus(owner);
    answer
}

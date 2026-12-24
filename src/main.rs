#![windows_subsystem = "windows"]
//! Vega: Win+Shift+S ile anında ekran görüntüsü.
//! Pencere baştan hazır bekler; tuşa basılınca yalnız ekran kopyalanır ve gösterilir.
mod kart; mod oyun; mod tus;
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;
use windows::core::{w, BOOL, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Globalization::GetUserDefaultUILanguage;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Diagnostics::Debug::MessageBeep;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const CLASS: PCWSTR = w!("VegaPencere");
const TOAST: PCWSTR = w!("VegaBildirim");
const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const WM_TRAY: u32 = 0x8001;
const ACCENT: COLORREF = COLORREF(0x00A8C947);

fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }
fn pw(v: &[u16]) -> PCWSTR { PCWSTR(v.as_ptr()) }
fn tl(tr: &'static str, en: &'static str) -> &'static str {
    let t = match std::env::var("VEGA_DIL").as_deref() { Ok("en") => false, Ok("tr") => true, _ => unsafe { GetUserDefaultUILanguage() & 0x3FF == 0x1F } };
    if t { tr } else { en }
}

/// Bellekteki 32 bit resim.
#[derive(Clone, Copy)]
struct Img { dc: HDC, bmp: HBITMAP, old: HGDIOBJ, bits: *mut u32 }
impl Img {
    unsafe fn new(w: i32, h: i32) -> windows::core::Result<Img> {
        let bi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        let bmp = CreateDIBSection(None, &bi, DIB_RGB_COLORS, &mut bits, None, 0)?;
        let dc = CreateCompatibleDC(None);
        Ok(Img { dc, bmp, old: SelectObject(dc, bmp.into()), bits: bits as _ })
    }
    unsafe fn free(self) { SelectObject(self.dc, self.old); let _ = DeleteObject(self.bmp.into()); let _ = DeleteDC(self.dc); }
}
/// Seçilen parça: 24 bit, alttan üste (panonun istediği biçim).
struct Crop { w: i32, h: i32, stride: usize, px: Vec<u8> }

#[derive(Default)]
struct S {
    img: Cell<Option<(Img, Img)>>, org: Cell<(i32, i32)>, size: Cell<(i32, i32)>,
    from: Cell<Option<(i32, i32)>>, at: Cell<(i32, i32)>, cur: Cell<RECT>, wins: RefCell<Vec<RECT>>,
    prev: Cell<HWND>, toast: Cell<HWND>, taskbar: Cell<u32>,
}
thread_local! { static ST: S = S::default(); }

fn main() { unsafe { if let Err(e) = run() { let m = wide(&format!("Vega: {e}")); MessageBoxW(None, pw(&m), w!("Vega"), MB_ICONERROR); } } }

unsafe fn run() -> windows::core::Result<()> {
    let quiet = std::env::args().any(|a| a == "--sessiz");
    let _m = CreateMutexW(None, false, w!("Local\\VegaTekKopya"));
    if GetLastError() == ERROR_ALREADY_EXISTS {
        // İkinci kez açmak ekran görüntüsü almaya yarar.
        if !quiet { if let Ok(h) = FindWindowW(CLASS, None) { let mut p = 0; GetWindowThreadProcessId(h, Some(&mut p)); let _ = AllowSetForegroundWindow(p); let _ = PostMessageW(Some(h), WM_HOTKEY, WPARAM(1), LPARAM(0)); } }
        return Ok(());
    }
    let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    let _ = SetPriorityClass(GetCurrentProcess(), HIGH_PRIORITY_CLASS);
    // RAM dolunca Windows bu küçük programı diske atmasın; ilk basış da hızlı olsun.
    let _ = SetProcessWorkingSetSizeEx(GetCurrentProcess(), 5 << 20, 96 << 20, QUOTA_LIMITS_HARDWS_MIN_ENABLE | QUOTA_LIMITS_HARDWS_MAX_DISABLE);
    let hi: HINSTANCE = GetModuleHandleW(None)?.into();
    let icon = LoadIconW(Some(hi), PCWSTR(1 as _)).or_else(|_| LoadIconW(None, IDI_APPLICATION))?;
    RegisterClassExW(&WNDCLASSEXW { cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(proc), hInstance: hi, hIcon: icon, hCursor: LoadCursorW(None, IDC_CROSS)?, lpszClassName: CLASS, ..Default::default() });
    RegisterClassExW(&WNDCLASSEXW { cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(kart::toast_proc), hInstance: hi, hCursor: LoadCursorW(None, IDC_HAND)?, lpszClassName: TOAST, ..Default::default() });
    let h = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, CLASS, w!("Vega"), WS_POPUP, 0, 0, 10, 10, None, None, Some(hi), None)?;
    let t = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED, TOAST, w!("Vega bildirim"), WS_POPUP, 0, 0, 10, 10, None, None, Some(hi), None)?;
    let (on, round) = (BOOL(1), 1i32); // kart kendi köşesini yuvarlar
    let _ = DwmSetWindowAttribute(h, DWMWA_TRANSITIONS_FORCEDISABLED, &on as *const _ as _, 4);
    let _ = DwmSetWindowAttribute(t, DWMWA_TRANSITIONS_FORCEDISABLED, &on as *const _ as _, 4);
    let _ = DwmSetWindowAttribute(t, DWMWA_WINDOW_CORNER_PREFERENCE, &round as *const _ as _, 4);
    ST.with(|s| { s.toast.set(t); s.taskbar.set(RegisterWindowMessageW(w!("TaskbarCreated"))); });
    tray(h, NIM_ADD, None);
    if !tus::start(h) { tray(h, NIM_MODIFY, Some(tl("Win+Shift+S alınamadı. Simgeye tıklayarak kullanabilirsin.", "Could not take over Win+Shift+S. You can click this icon instead."))); }
    else if !quiet { tray(h, NIM_MODIFY, Some(tl("Hazır. Win+Shift+S artık Vega'yı açar.", "Ready. Win+Shift+S now opens Vega."))); }
    let mut m = MSG::default();
    while GetMessageW(&mut m, None, 0, 0).0 > 0 { DispatchMessageW(&m); }
    tray(h, NIM_DELETE, None);
    Ok(())
}

unsafe fn tray(h: HWND, op: NOTIFY_ICON_MESSAGE, msg: Option<&str>) {
    let mut n = NOTIFYICONDATAW { cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32, hWnd: h, uID: 1, uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP, uCallbackMessage: WM_TRAY, hIcon: HICON(GetClassLongPtrW(h, GCLP_HICON) as _), ..Default::default() };
    let put = |d: &mut [u16], s: &str| { let v: Vec<u16> = s.encode_utf16().take(d.len() - 1).collect(); d[..v.len()].copy_from_slice(&v); };
    put(&mut n.szTip, "Vega (Win+Shift+S)");
    if let Some(s) = msg { n.uFlags |= NIF_INFO; put(&mut n.szInfo, s); put(&mut n.szInfoTitle, "Vega"); }
    let _ = Shell_NotifyIconW(op, &n);
}

// ---- Çekim ----
/// Öndeki pencere bir ekranı tümüyle kaplıyorsa (oyun, video) o ekran.
unsafe fn full_screen(f: HWND) -> Option<RECT> {
    let mut n = [0u16; 32]; let k = GetClassNameW(f, &mut n) as usize;
    if f.is_invalid() || matches!(String::from_utf16_lossy(&n[..k]).as_str(), "Progman" | "WorkerW") { return None; }
    // Başlık çubuğu olan ya da büyütülmüş pencere oyun değildir; ekran kartı yolu boşuna yavaşlatır.
    let st = GetWindowLongPtrW(f, GWL_STYLE) as u32;
    if st & WS_CAPTION.0 == WS_CAPTION.0 || st & WS_MAXIMIZE.0 != 0 { return None; }
    let mut r = RECT::default(); GetWindowRect(f, &mut r).ok()?;
    let mut i = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    if !GetMonitorInfoW(MonitorFromWindow(f, MONITOR_DEFAULTTONEAREST), &mut i).as_bool() { return None; }
    let m = i.rcMonitor;
    (r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom).then_some(m)
}
/// choose: oyun ekranı tümüyle ele geçirmiş olsa bile alan seçtir (oyun simge durumuna iner).
unsafe fn grab(h: HWND, choose: bool) {
    let t0 = Instant::now();
    let toast = ST.with(|s| s.toast.get());
    if ST.with(|s| s.img.get().is_some()) { return; }
    if IsWindowVisible(toast).as_bool() { kart::hide(toast, false); let _ = DwmFlush(); }
    let (x, y, cx, cy) = (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN), GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN));
    let Ok(a) = Img::new(cx, cy) else { return };
    let Ok(b) = Img::new(cx, cy) else { a.free(); return };
    let sc = GetDC(None);
    let ok = BitBlt(a.dc, 0, 0, cx, cy, Some(sc), x, y, SRCCOPY).is_ok();
    ReleaseDC(None, sc);
    if !ok { a.free(); b.free(); return; }
    let _ = GdiFlush();
    let ta = t0.elapsed();
    // Tam ekran oyunlar normal kopyada siyah çıkar; o ekran ekran kartından alınır.
    let excl = SHQueryUserNotificationState().is_ok_and(|s| s == QUNS_RUNNING_D3D_FULL_SCREEN);
    if let Some(m) = full_screen(GetForegroundWindow()) {
        let at = RECT { left: m.left - x, top: m.top - y, right: m.right - x, bottom: m.bottom - y };
        let got = oyun::copy(m, std::slice::from_raw_parts_mut(a.bits, (cx * cy) as usize), cx, at).is_ok();
        if excl && !choose {
            // Oyundan atmamak için pencere açılmaz: tüm oyun ekranı hemen kopyalanır.
            let c = crop(std::slice::from_raw_parts(a.bits, (cx * cy) as usize), cx, at);
            a.free(); b.free();
            ST.with(|s| { s.org.set((x, y)); s.size.set((cx, cy)); });
            if !got && c.px.iter().all(|v| *v == 0) { tray(h, NIM_MODIFY, Some(tl("Oyunun ekranı alınamadı. Oyunu kenarlıksız pencere modunda dene.", "Could not capture the game. Try borderless window mode."))); return; }
            deliver(h, c, at, true);
            return;
        }
    }
    let tb = t0.elapsed();
    let n = (cx * cy) as usize;
    let (p, q) = (std::slice::from_raw_parts_mut(a.bits, n), std::slice::from_raw_parts_mut(b.bits, n));
    // Denemede gerçek ekran yerine desen kullanılır.
    if std::env::var_os("VEGA_DESEN").is_some() { for (i, v) in p.iter_mut().enumerate() { let (i, j) = (i as i32 % cx, i as i32 / cx); *v = ((i * 255 / cx) << 16 | (j * 255 / cy) << 8 | if (i / 40 + j / 40) % 2 == 0 { 90 } else { 150 }) as u32; } }
    for (d, s) in q.iter_mut().zip(p.iter()) { *d = (*s >> 1) & 0x7F7F7F; }
    let t1 = t0.elapsed();
    let mut c = POINT::default(); let _ = GetCursorPos(&mut c);
    ST.with(|s| { s.prev.set(GetForegroundWindow()); s.img.set(Some((a, b))); s.org.set((x, y)); s.size.set((cx, cy)); s.from.set(None); s.at.set((c.x - x, c.y - y)); s.cur.set(RECT::default()); s.wins.borrow_mut().clear(); });
    tus::OPEN.store(true, std::sync::atomic::Ordering::Relaxed);
    let _ = SetWindowPos(h, Some(HWND_TOPMOST), x, y, cx, cy, SWP_SHOWWINDOW);
    let _ = InvalidateRect(Some(h), None, false);
    let _ = UpdateWindow(h);
    let t2 = t0.elapsed();
    let _ = SetForegroundWindow(h);
    // Pencereler, ekran göründükten sonra aranır.
    let mut v: Vec<RECT> = vec![];
    let _ = EnumWindows(Some(each), LPARAM(&mut v as *mut _ as isize));
    for r in &mut v { *r = RECT { left: (r.left - x).max(0), top: (r.top - y).max(0), right: (r.right - x).min(cx), bottom: (r.bottom - y).min(cy) }; }
    v.retain(|r| r.right - r.left > 20 && r.bottom - r.top > 20);
    ST.with(|s| *s.wins.borrow_mut() = v);
    update(h);
    if let Some(f) = std::env::var_os("VEGA_OLC") {
        let _ = DwmFlush();
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(f) { let _ = writeln!(f, "(ekran {:.1}, oyun {:.1}) kopya {:.1} ms, gorundu {:.1} ms, hazir {:.1} ms", ta.as_secs_f64() * 1e3, tb.as_secs_f64() * 1e3, t1.as_secs_f64() * 1e3, t2.as_secs_f64() * 1e3, t0.elapsed().as_secs_f64() * 1e3); }
    }
}
unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
    let v = &mut *(l.0 as *mut Vec<RECT>);
    let mut pid = 0; GetWindowThreadProcessId(h, Some(&mut pid));
    if pid == GetCurrentProcessId() || !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() { return BOOL(1); }
    let mut cl = 0u32;
    let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cl as *mut _ as _, 4);
    if cl != 0 || GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT.0 != 0 { return BOOL(1); }
    let mut r = RECT::default();
    if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, 16).is_ok() { v.push(r); }
    BOOL(1)
}
fn has(r: &RECT, p: (i32, i32)) -> bool { p.0 >= r.left && p.0 < r.right && p.1 >= r.top && p.1 < r.bottom }
/// İmlecin bulunduğu ekran (pencere koordinatında).
unsafe fn monitor(p: (i32, i32)) -> RECT {
    let (o, z) = ST.with(|s| (s.org.get(), s.size.get()));
    let mut i = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    if !GetMonitorInfoW(MonitorFromPoint(POINT { x: p.0 + o.0, y: p.1 + o.1 }, MONITOR_DEFAULTTONEAREST), &mut i).as_bool() { return RECT { left: 0, top: 0, right: z.0, bottom: z.1 }; }
    RECT { left: i.rcMonitor.left - o.0, top: i.rcMonitor.top - o.1, right: i.rcMonitor.right - o.0, bottom: i.rcMonitor.bottom - o.1 }
}
/// Sürükleniyorsa seçilen alan, değilse imlecin altındaki pencere.
unsafe fn target() -> RECT {
    ST.with(|s| {
        let (p, z) = (s.at.get(), s.size.get());
        if let Some(a) = s.from.get() { if (a.0 - p.0).abs() > 3 || (a.1 - p.1).abs() > 3 {
            return RECT { left: a.0.min(p.0).max(0), top: a.1.min(p.1).max(0), right: (a.0.max(p.0) + 1).min(z.0), bottom: (a.1.max(p.1) + 1).min(z.1) };
        } }
        let v = s.wins.borrow().iter().find(|r| has(r, p)).copied();
        v.unwrap_or_else(|| monitor(p))
    })
}
fn scale() -> i32 { unsafe { GetDpiForSystem() as i32 } }
fn px(v: i32) -> i32 { v * scale() / 96 }
fn label(r: &RECT) -> RECT { let (w, h) = (px(104), px(24)); let y = if r.top >= h + 4 { r.top - h - 4 } else { r.top + 4 }; RECT { left: r.left, top: y, right: r.left + w, bottom: y + h } }
unsafe fn update(h: HWND) {
    let n = target();
    let o = ST.with(|s| s.cur.replace(n));
    if o == n { return; }
    for r in [o, n] { if r.right > r.left { let l = label(&r); let d = RECT { left: r.left - 3, top: r.top.min(l.top) - 3, right: r.right.max(l.right) + 3, bottom: r.bottom.max(l.bottom) + 3 }; let _ = InvalidateRect(Some(h), Some(&d), false); } }
}
unsafe fn font(size: i32, weight: i32) -> HFONT { CreateFontW(-px(size), 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI")) }
unsafe fn text(dc: HDC, r: RECT, s: &str, size: i32, weight: i32, c: u32, f: DRAW_TEXT_FORMAT) {
    let ft = font(size, weight); let old = SelectObject(dc, ft.into());
    SetBkMode(dc, TRANSPARENT); SetTextColor(dc, COLORREF(c));
    let mut v: Vec<u16> = s.encode_utf16().collect(); let mut r = r;
    DrawTextW(dc, &mut v, &mut r, f | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX);
    SelectObject(dc, old); let _ = DeleteObject(ft.into());
}
unsafe fn fill(dc: HDC, r: RECT, c: COLORREF) { let b = CreateSolidBrush(c); FillRect(dc, &r, b); let _ = DeleteObject(b.into()); }

unsafe fn paint(h: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let dc = BeginPaint(h, &mut ps);
    let d = ps.rcPaint; let (w, hh) = (d.right - d.left, d.bottom - d.top);
    if let (Some((a, b)), true) = (ST.with(|s| s.img.get()), w > 0 && hh > 0) {
        let m = CreateCompatibleDC(Some(dc)); let bm = CreateCompatibleBitmap(dc, w, hh); let old = SelectObject(m, bm.into());
        let _ = SetViewportOrgEx(m, -d.left, -d.top, None);
        let _ = BitBlt(m, d.left, d.top, w, hh, Some(b.dc), d.left, d.top, SRCCOPY);
        let r = ST.with(|s| s.cur.get());
        if r.right > r.left {
            let _ = BitBlt(m, r.left, r.top, r.right - r.left, r.bottom - r.top, Some(a.dc), r.left, r.top, SRCCOPY);
            let k = 2;
            for e in [RECT { bottom: r.top + k, ..r }, RECT { top: r.bottom - k, ..r }, RECT { right: r.left + k, ..r }, RECT { left: r.right - k, ..r }] { fill(m, e, ACCENT); }
            let l = label(&r); fill(m, l, COLORREF(0x201C18));
            text(m, l, &format!("{} × {}", r.right - r.left, r.bottom - r.top), 13, 600, 0xFFFFFF, DT_CENTER);
        }
        if ST.with(|s| s.from.get().is_none()) {
            let o = monitor(ST.with(|s| s.at.get()));
            let (cw, x) = (px(560), (o.left + o.right) / 2);
            let q = RECT { left: x - cw / 2, top: o.top + px(28), right: x + cw / 2, bottom: o.top + px(66) };
            fill(m, q, COLORREF(0x201C18));
            text(m, q, tl("Sürükle: alan seç    Tıkla: pencere    Enter: tüm ekran    Esc: vazgeç", "Drag: select area    Click: window    Enter: full screen    Esc: cancel"), 14, 400, 0xFFFFFF, DT_CENTER);
        }
        let _ = BitBlt(dc, d.left, d.top, w, hh, Some(m), d.left, d.top, SRCCOPY);
        SelectObject(m, old); let _ = DeleteObject(bm.into()); let _ = DeleteDC(m);
    }
    let _ = EndPaint(h, &ps);
}
unsafe fn close(h: HWND) {
    let Some((a, b)) = ST.with(|s| s.img.take()) else { return };
    tus::OPEN.store(false, std::sync::atomic::Ordering::Relaxed);
    let _ = ReleaseCapture();
    let active = GetForegroundWindow() == h;
    let prev = ST.with(|s| s.prev.get());
    if active && !prev.is_invalid() { let _ = SetForegroundWindow(prev); }
    let _ = ShowWindow(h, SW_HIDE);
    a.free(); b.free();
}
unsafe fn finish(h: HWND, r: RECT) {
    let Some((a, _)) = ST.with(|s| s.img.get()) else { return };
    let z = ST.with(|s| s.size.get());
    let r = RECT { left: r.left.max(0), top: r.top.max(0), right: r.right.min(z.0), bottom: r.bottom.min(z.1) };
    if r.right <= r.left || r.bottom <= r.top { close(h); return; }
    let c = crop(std::slice::from_raw_parts(a.bits, (z.0 * z.1) as usize), z.0, r);
    close(h);
    deliver(h, c, r, false);
}
unsafe fn deliver(h: HWND, c: Crop, r: RECT, game: bool) {
    let ok = std::env::var_os("VEGA_PANOSUZ").is_some() || to_clipboard(h, &c);
    if !ok { tray(h, NIM_MODIFY, Some(tl("Panoya kopyalanamadı.", "Could not copy to the clipboard."))); return; }
    kart::show(Arc::new(c), r, game);
}
fn crop(p: &[u32], w: i32, r: RECT) -> Crop {
    let (cw, ch) = (r.right - r.left, r.bottom - r.top);
    let stride = (cw as usize * 3 + 3) & !3;
    let mut o = vec![0u8; stride * ch as usize];
    for (i, row) in o.chunks_exact_mut(stride).enumerate() {
        let y = r.bottom as usize - 1 - i; let s = y * w as usize + r.left as usize;
        for (d, v) in row.chunks_exact_mut(3).zip(&p[s..s + cw as usize]) { d.copy_from_slice(&v.to_le_bytes()[..3]); }
    }
    Crop { w: cw, h: ch, stride, px: o }
}
fn header(c: &Crop) -> BITMAPINFOHEADER { BITMAPINFOHEADER { biSize: 40, biWidth: c.w, biHeight: c.h, biPlanes: 1, biBitCount: 24, biSizeImage: c.px.len() as u32, ..Default::default() } }
unsafe fn to_clipboard(h: HWND, c: &Crop) -> bool {
    for i in 0.. { if OpenClipboard(Some(h)).is_ok() { break; } if i == 15 { return false; } std::thread::sleep(std::time::Duration::from_millis(10)); }
    let mut ok = false;
    if EmptyClipboard().is_ok() { if let Ok(g) = GlobalAlloc(GMEM_MOVEABLE, 40 + c.px.len()) {
        let p = GlobalLock(g) as *mut u8;
        if !p.is_null() {
            std::ptr::copy_nonoverlapping(&header(c) as *const _ as *const u8, p, 40);
            std::ptr::copy_nonoverlapping(c.px.as_ptr(), p.add(40), c.px.len());
            let _ = GlobalUnlock(g);
            ok = SetClipboardData(8, Some(HANDLE(g.0))).is_ok();
        }
        if !ok { let _ = GlobalFree(Some(g)); }
    } }
    let _ = CloseClipboard();
    ok
}
fn to_png(c: &Crop, path: &std::path::Path) -> windows::core::Result<()> {
    if let Some(d) = path.parent() { std::fs::create_dir_all(d)?; }
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let r = (|| {
            let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            let s = f.CreateStream()?;
            let p = wide(&path.to_string_lossy());
            s.InitializeFromFilename(pw(&p), GENERIC_WRITE.0)?;
            let jpg = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("jpg") || e.eq_ignore_ascii_case("jpeg"));
            let e = f.CreateEncoder(if jpg { &GUID_ContainerFormatJpeg } else { &GUID_ContainerFormatPng }, std::ptr::null())?;
            e.Initialize(&s, WICBitmapEncoderNoCache)?;
            let mut fr = None;
            e.CreateNewFrame(&mut fr, std::ptr::null_mut())?;
            let fr = fr.unwrap();
            fr.Initialize(None)?;
            fr.SetSize(c.w as u32, c.h as u32)?;
            let mut g = GUID_WICPixelFormat24bppBGR;
            fr.SetPixelFormat(&mut g)?;
            for row in c.px.chunks_exact(c.stride).rev() { fr.WritePixels(1, c.stride as u32, row)?; }
            fr.Commit()?; e.Commit()
        })();
        CoUninitialize();
        r
    }
}

unsafe extern "system" fn each_monitor(_: HMONITOR, _: HDC, r: *mut RECT, l: LPARAM) -> BOOL { (*(l.0 as *mut Vec<RECT>)).push(*r); BOOL(1) }

// ---- Simge menüsü ----
unsafe fn autostart() -> bool { RegGetValueW(HKEY_CURRENT_USER, RUN, w!("Vega"), RRF_RT_REG_SZ, None, None, None).is_ok() }
unsafe fn set_autostart(on: bool) {
    if on { let d = wide(&format!("\"{}\" --sessiz", std::env::current_exe().unwrap_or_default().display())); let _ = RegSetKeyValueW(HKEY_CURRENT_USER, RUN, w!("Vega"), REG_SZ.0, Some(d.as_ptr() as _), d.len() as u32 * 2); }
    else { let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, w!("Vega")); }
}
unsafe fn menu(h: HWND) {
    let Ok(m) = CreatePopupMenu() else { return };
    let auto = autostart();
    let add = |id: usize, s: &str, c: bool| { let _ = AppendMenuW(m, MF_STRING | if c { MF_CHECKED } else { MF_UNCHECKED }, id, pw(&wide(s))); };
    add(1, tl("Ekran görüntüsü al\tWin+Shift+S", "Take screenshot\tWin+Shift+S"), false);
    let _ = AppendMenuW(m, MF_SEPARATOR, 0, None);
    add(4, tl("Windows ile başlat", "Start with Windows"), auto);
    let _ = AppendMenuW(m, MF_SEPARATOR, 0, None);
    add(5, tl("Çık", "Quit"), false);
    let mut p = POINT::default(); let _ = GetCursorPos(&mut p);
    let _ = SetForegroundWindow(h);
    let c = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, None, h, None).0;
    let _ = DestroyMenu(m);
    match c {
        1 => { SetTimer(Some(h), 2, 180, None); }
        4 => set_autostart(!auto),
        5 => { let _ = DestroyWindow(h); }
        _ => {}
    }
}

extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let at = || ((lp.0 & 0xFFFF) as i16 as i32, (lp.0 >> 16 & 0xFFFF) as i16 as i32);
        let busy = ST.with(|s| s.img.get().is_some());
        match m {
            WM_HOTKEY => { grab(h, false); LRESULT(0) }
            WM_TIMER if wp.0 == 2 => { let _ = KillTimer(Some(h), 2); grab(h, true); LRESULT(0) }
            WM_PAINT => { paint(h); LRESULT(0) }
            WM_ERASEBKGND => LRESULT(1),
            WM_MOUSEMOVE if busy => { ST.with(|s| s.at.set(at())); update(h); LRESULT(0) }
            WM_LBUTTONDOWN if busy => { SetCapture(h); ST.with(|s| { s.at.set(at()); s.from.set(Some(at())); }); let _ = InvalidateRect(Some(h), None, false); LRESULT(0) }
            WM_LBUTTONUP if busy && ST.with(|s| s.from.get().is_some()) => { ST.with(|s| s.at.set(at())); finish(h, target()); LRESULT(0) }
            WM_RBUTTONUP if busy => { close(h); LRESULT(0) }
            WM_KEYDOWN if busy => { match wp.0 { 0x1B => close(h), 0x0D => { let r = monitor(ST.with(|s| s.at.get())); finish(h, r); } _ => {} } LRESULT(0) }
            WM_ACTIVATE if busy && wp.0 & 0xFFFF == 0 => { close(h); LRESULT(0) }
            WM_DPICHANGED => LRESULT(0),
            WM_TRAY => { match lp.0 as u32 { WM_LBUTTONUP => { SetTimer(Some(h), 2, 60, None); } WM_RBUTTONUP => menu(h), _ => {} } LRESULT(0) }
            WM_DESTROY => { PostQuitMessage(0); LRESULT(0) }
            _ if m != 0 && m == ST.with(|s| s.taskbar.get()) => { tray(h, NIM_ADD, None); LRESULT(0) }
            _ => DefWindowProcW(h, m, wp, lp),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn kirpma_dogru_yeri_alir() {
        let p: Vec<u32> = (0..20).collect(); // 5x4
        let c = crop(&p, 5, RECT { left: 1, top: 1, right: 4, bottom: 3 });
        assert_eq!((c.w, c.h, c.stride, c.px.len()), (3, 2, 12, 24));
        assert_eq!([c.px[0], c.px[3], c.px[6]], [11, 12, 13]); // alt satır önce
        assert_eq!([c.px[12], c.px[15], c.px[18]], [6, 7, 8]);
    }
    #[test] fn png_yazilir() {
        let c = crop(&[0x112233; 64], 8, RECT { left: 0, top: 0, right: 8, bottom: 8 });
        let f = std::env::temp_dir().join(format!("vega-test-{}.png", std::process::id()));
        to_png(&c, &f).unwrap();
        let b = std::fs::read(&f).unwrap(); let _ = std::fs::remove_file(&f);
        assert_eq!(&b[..8], b"\x89PNG\r\n\x1a\n"); assert_eq!(&b[16..24], &[0, 0, 0, 8, 0, 0, 0, 8]);
    }
}

//! Çekimden sonra köşeye uçan kart. Görüntü zaten panodadır; Kaydet düğmesi yerini sorar.
use crate::*;

use windows::Win32::UI::Controls::Dialogs::*;

const BG: u32 = 0x201C18;
/// Arka planın koyuluğu: 0 görünmez, 255 kapalı.
const GLASS: f32 = 110.0;
struct Card { c: Arc<Crop>, thumb: Option<Img>, tw: i32, th: i32, t: f32, over: i32, glow: f32, note: &'static str, drag: Option<Drag> }
/// Fareyle sürükleme: başladığı x, kartın asıl yeri, gerçekten oynadı mı, başlangıç anı.
#[derive(Clone, Copy)]
struct Drag { x: i32, home: RECT, moved: bool, t: Instant }
thread_local! { static CARD: RefCell<Option<Card>> = const { RefCell::new(None) }; }

pub fn mix(a: u32, b: u32, t: f32) -> u32 { (0..3).fold(0, |o, i| { let s = i * 8; let (x, y) = ((a >> s & 255) as f32, (b >> s & 255) as f32); o | ((x + (y - x) * t.clamp(0.0, 1.0)) as u32) << s }) }
pub fn ease(t: f32) -> f32 { 1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3) }
fn lerp(a: RECT, b: RECT, t: f32) -> RECT { let f = |x: i32, y: i32| x + ((y - x) as f32 * t).round() as i32; RECT { left: f(a.left, b.left), top: f(a.top, b.top), right: f(a.right, b.right), bottom: f(a.bottom, b.bottom) } }
pub unsafe fn round(dc: HDC, r: RECT, c: u32, k: i32) {
    let b = CreateSolidBrush(COLORREF(c)); let (o, p) = (SelectObject(dc, b.into()), SelectObject(dc, GetStockObject(NULL_PEN)));
    let _ = RoundRect(dc, r.left, r.top, r.right + 1, r.bottom + 1, k, k); SelectObject(dc, o); SelectObject(dc, p); let _ = DeleteObject(b.into());
}
fn size() -> (i32, i32) { (px(330), px(250)) }
fn button() -> RECT { let (w, h) = size(); RECT { left: px(10), top: h - px(44), right: w - px(10), bottom: h - px(10) } }
fn picture() -> RECT { let (w, h) = size(); RECT { left: px(10), top: px(10), right: w - px(10), bottom: h - px(76) } }

pub unsafe fn show(c: Arc<Crop>, r: RECT, game: bool) {
    let mut m = monitor(((r.left + r.right) / 2, (r.top + r.bottom) / 2));
    let o = ST.with(|s| s.org.get());
    if game {
        // Kart oyunun değil öteki ekranın üstünde çıkar; tek ekran varsa kısa bir ses yeter.
        let mut v: Vec<RECT> = vec![];
        let _ = EnumDisplayMonitors(None, None, Some(each_monitor), LPARAM(&mut v as *mut _ as isize));
        match v.iter().find(|q| (q.left - o.0, q.top - o.1) != (m.left, m.top)) { Some(q) => m = RECT { left: q.left - o.0, top: q.top - o.1, right: q.right - o.0, bottom: q.bottom - o.1 }, None => { let _ = MessageBeep(MB_OK); return; } }
    }
    let mut i = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    let _ = GetMonitorInfoW(MonitorFromPoint(POINT { x: m.left + o.0 + 1, y: m.top + o.1 + 1 }, MONITOR_DEFAULTTONEAREST), &mut i);
    let (t, (w, h)) = (ST.with(|s| s.toast.get()), size());
    hide(t, false);
    let to = RECT { left: i.rcWork.right - w - px(16), top: i.rcWork.bottom - h - px(16), right: i.rcWork.right - px(16), bottom: i.rcWork.bottom - px(16) };
    let from = if game { RECT { top: to.top + px(40), bottom: to.bottom + px(40), ..to } } else { RECT { left: r.left + o.0, top: r.top + o.1, right: r.right + o.0, bottom: r.bottom + o.1 } };
    let p = picture(); let k = ((p.right - p.left) as f32 / c.w as f32).min((p.bottom - p.top) as f32 / c.h as f32).min(1.0);
    let (tw, th) = (((c.w as f32 * k) as i32).max(1), ((c.h as f32 * k) as i32).max(1));
    CARD.with(|s| *s.borrow_mut() = Some(Card { c: c.clone(), thumb: None, tw, th, t: 0.0, over: -1, glow: 0.0, note: tl("Kopyalandı, Ctrl+V ile yapıştırabilirsin", "Copied, paste it with Ctrl+V"), drag: None }));
    let t0 = Instant::now(); let mut frames = 0;
    loop {
        let q = t0.elapsed().as_secs_f32() / 0.34;
        // Uçuş sürerken yeni çekim istenirse beklemesin.
        let mut m = MSG::default();
        let end = q >= 1.0 || PeekMessageW(&mut m, None, WM_HOTKEY, WM_HOTKEY, PM_NOREMOVE).as_bool();
        CARD.with(|s| if let Some(s) = s.borrow_mut().as_mut() { s.t = if end { 1.0 } else { q }; });
        let a = lerp(from, to, if end { 1.0 } else { ease(q / 0.8) });
        render(t, a, 255);
        if frames == 0 { let _ = SetWindowPos(t, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_SHOWWINDOW | SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE); }
        frames += 1;
        if end { break; }
        let _ = DwmFlush();
    }
    if let Ok(g) = Img::new(tw, th) { stretch(g.dc, &c, RECT { left: 0, top: 0, right: tw, bottom: th }, true); CARD.with(|s| if let Some(s) = s.borrow_mut().as_mut() { s.thumb = Some(g); }); refresh(t); }
    if let Some(f) = std::env::var_os("VEGA_OLC") { use std::io::Write; if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(f) { let _ = writeln!(f, "kart: {frames} kare, {} ms", t0.elapsed().as_millis()); } }
    SetTimer(Some(t), 1, 7000, None);
}
pub unsafe fn stretch(dc: HDC, c: &Crop, r: RECT, fine: bool) {
    SetStretchBltMode(dc, if fine { HALFTONE } else { COLORONCOLOR });
    let bi = BITMAPINFO { bmiHeader: header(c), ..Default::default() };
    StretchDIBits(dc, r.left, r.top, r.right - r.left, r.bottom - r.top, 0, 0, c.w, c.h, Some(c.px.as_ptr() as _), &bi, DIB_RGB_COLORS, SRCCOPY);
}
pub unsafe fn hide(t: HWND, soft: bool) {
    let _ = KillTimer(Some(t), 1); let _ = KillTimer(Some(t), 2);
    if take_drag().is_some() { let _ = ReleaseCapture(); }
    if soft && IsWindowVisible(t).as_bool() {
        let t0 = Instant::now();
        loop { let q = t0.elapsed().as_secs_f32() / 0.14; if q >= 1.0 { break; } render(t, place(t), (255.0 * (1.0 - q)) as u8); let _ = DwmFlush(); }
    }
    let _ = ShowWindow(t, SW_HIDE);
    if let Some(c) = CARD.with(|s| s.borrow_mut().take()) { if let Some(g) = c.thumb { g.free(); } }
}
unsafe fn place(h: HWND) -> RECT { let mut r = RECT::default(); let _ = GetWindowRect(h, &mut r); r }
unsafe fn refresh(h: HWND) { render(h, place(h), 255); }
/// Kartı saydam arka planla çizip ekrandaki yerine koyar.
unsafe fn render(h: HWND, at: RECT, fade: u8) {
    let r = RECT { left: 0, top: 0, right: at.right - at.left, bottom: at.bottom - at.top };
    if r.right > 0 && r.bottom > 0 {
        let Ok(g) = Img::new(r.right, r.bottom) else { return }; let m = g.dc;
        let mut solid = RECT::default();
        fill(m, r, COLORREF(BG));
        CARD.with(|s| if let Some(s) = s.borrow().as_ref() {
            let p = picture(); let (x, y) = ((p.left + p.right - s.tw) / 2, (p.top + p.bottom - s.th) / 2);
            let end = RECT { left: x, top: y, right: x + s.tw, bottom: y + s.th };
            match s.thumb { Some(g) => { solid = end; let _ = BitBlt(m, x, y, s.tw, s.th, Some(g.dc), 0, 0, SRCCOPY); } None => { solid = lerp(r, end, ease(s.t / 0.8)); stretch(m, &s.c, solid, false) } }
            // Düğmeler kart yerine otururken alttan belirir.
            let a = ease((s.t - 0.6) / 0.4);
            if a > 0.0 {
                let (w, hh) = size(); let dy = ((1.0 - a) * px(16) as f32) as i32;
                text(m, RECT { left: px(12), top: hh - px(72) + dy, right: w - px(12), bottom: hh - px(48) + dy }, s.note, 12, 600, mix(BG, 0xFFFFFF, a), DT_LEFT);
                let mut b = button(); b.top += dy; b.bottom += dy;
                round(m, b, mix(BG, mix(0x35302A, 0x544B42, s.glow), a), px(10));
                text(m, b, tl("Kaydet…", "Save…"), 13, 600, mix(BG, 0xF0ECE8, a), DT_CENTER);
            }
        });
        let _ = GdiFlush();
        glass(std::slice::from_raw_parts_mut(g.bits, (r.right * r.bottom) as usize), r.right, r.bottom, solid, px(12) as f32);
        let b = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: fade, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
        let _ = UpdateLayeredWindow(h, None, Some(&POINT { x: at.left, y: at.top }), Some(&SIZE { cx: r.right, cy: r.bottom }), Some(m), Some(&POINT::default()), COLORREF(0), Some(&b), ULW_ALPHA);
        g.free();
    }
}
/// Saydamlık: resim tam görünür, arka plan yarı saydam, yazı ve düğme net kalır; köşeler yuvarlanır.
fn glass(p: &mut [u32], w: i32, h: i32, solid: RECT, k: f32) {
    let k = k.min(w.min(h) as f32 / 2.0); // ince seçimde köşe, kartın yarısını geçemez
    let bg = [(BG >> 16 & 255) as i32, (BG >> 8 & 255) as i32, (BG & 255) as i32]; // bellekteki sıra: mavi, yeşil, kırmızı
    for (y, row) in p.chunks_exact_mut(w as usize).enumerate() {
        let y = y as i32; let edge = (y as f32) < k || y as f32 >= h as f32 - k;
        for (x, v) in row.iter_mut().enumerate() {
            let x = x as i32; let c = *v;
            if !edge && has(&solid, (x, y)) { *v = c | 0xFF00_0000; continue; }
            let mut a = if has(&solid, (x, y)) { 255.0 } else {
                let d = (0..3).map(|i| ((c >> (i * 8) & 255) as i32 - bg[i as usize]).abs()).max().unwrap_or(0) as f32;
                GLASS + (255.0 - GLASS) * (d / 25.0).min(1.0)
            };
            if edge && ((x as f32) < k || x as f32 >= w as f32 - k) {
                let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5); let (cx, cy) = (fx.clamp(k, w as f32 - k), fy.clamp(k, h as f32 - k));
                a *= (k + 0.5 - ((fx - cx).powi(2) + (fy - cy).powi(2)).sqrt()).clamp(0.0, 1.0);
            }
            let a = a as u32; let m = |s: u32| (c >> s & 255) * a / 255;
            *v = a << 24 | m(16) << 16 | m(8) << 8 | m(0);
        }
    }
}
unsafe fn over(h: HWND, i: i32) { if CARD.with(|s| s.borrow_mut().as_mut().is_some_and(|s| std::mem::replace(&mut s.over, i) != i)) { SetTimer(Some(h), 2, 15, None); } }
fn save_as(c: Arc<Crop>, name: String, main: isize) {
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let mut f = [0u16; 1024]; for (d, s) in f.iter_mut().zip(name.encode_utf16()) { *d = s; }
        let filter: Vec<u16> = "PNG (*.png)\0*.png\0JPEG (*.jpg)\0*.jpg\0\0".encode_utf16().collect();
        let mut o = OPENFILENAMEW { lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32, lpstrFilter: pw(&filter), lpstrFile: windows::core::PWSTR(f.as_mut_ptr()), nMaxFile: 1024, lpstrDefExt: w!("png"), Flags: OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_EXPLORER, ..Default::default() };
        if GetSaveFileNameW(&mut o).as_bool() {
            let n = f.iter().position(|v| *v == 0).unwrap_or(0); let p = PathBuf::from(String::from_utf16_lossy(&f[..n]));
            let ok = to_png(&c, &p).is_ok();
            tray(HWND(main as _), NIM_MODIFY, Some(if ok { tl("Kaydedildi.", "Saved.") } else { tl("Resim dosyaya kaydedilemedi.", "The picture could not be saved to a file.") }));
        }
        CoUninitialize();
    });
}
// ---- Sağa sürükleyip kapatma ----
fn take_drag() -> Option<Drag> { CARD.with(|s| s.borrow_mut().as_mut().and_then(|s| s.drag.take())) }
/// Dörtte birinden fazla ya da hızlıca sağa itildiyse kapanır.
fn swiped(dx: i32, w: i32, ms: u128) -> bool { dx > w / 4 || (dx > w / 12 && dx as f32 / ms.max(1) as f32 > 0.6) }
unsafe fn shift(h: HWND, home: RECT, dx: i32) {
    let w = home.right - home.left; let q = (dx as f32 / w as f32).clamp(0.0, 1.0);
    render(h, RECT { left: home.left + dx, right: home.right + dx, ..home }, (255.0 * (1.0 - q)) as u8);
}
unsafe fn cursor_x() -> i32 { let mut p = POINT::default(); let _ = GetCursorPos(&mut p); p.x }
unsafe fn drag_move(h: HWND) {
    let Some(mut d) = CARD.with(|s| s.borrow().as_ref().and_then(|s| s.drag)) else { return };
    let dx = cursor_x() - d.x;
    if !d.moved {
        if dx.abs() <= px(5) { return; }
        d.moved = true; let _ = KillTimer(Some(h), 2);
        CARD.with(|s| if let Some(s) = s.borrow_mut().as_mut() { s.drag = Some(d); });
    }
    shift(h, d.home, dx.max(0));
}
/// Bırakınca ya sağa kayıp kapanır ya da yerine döner.
unsafe fn drag_end(h: HWND, d: Drag, close: bool) {
    let w = d.home.right - d.home.left; let from = (place(h).left - d.home.left).max(0);
    let to = if close { w } else { 0 }; let t0 = Instant::now();
    loop { let q = t0.elapsed().as_secs_f32() / 0.16; if q >= 1.0 { break; } shift(h, d.home, from + ((to - from) as f32 * ease(q)) as i32); let _ = DwmFlush(); }
    if close { hide(h, false); } else { shift(h, d.home, 0); SetTimer(Some(h), 2, 15, None); }
}
unsafe fn click(h: HWND, p: (i32, i32)) {
    if !has(&button(), p) { return; }
    let Some(c) = CARD.with(|s| s.borrow().as_ref().map(|s| s.c.clone())) else { return };
    let t = GetLocalTime();
    hide(h, true);
    save_as(c, format!("Vega {:04}-{:02}-{:02} {:02}.{:02}.{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond), FindWindowW(CLASS, None).unwrap_or_default().0 as isize);
}
pub extern "system" fn toast_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let at = ((lp.0 & 0xFFFF) as i16 as i32, (lp.0 >> 16 & 0xFFFF) as i16 as i32);
    unsafe {
        match m {
            WM_TIMER if wp.0 == 2 => {
                let more = CARD.with(|s| s.borrow_mut().as_mut().is_some_and(|s| { let t = (s.over == 0) as u8 as f32; let d = t - s.glow; let m = d.abs() >= 0.05; s.glow = if m { s.glow + d * 0.3 } else { t }; m }));
                if !more { let _ = KillTimer(Some(h), 2); }
                refresh(h);
            }
            WM_TIMER => {
                // Fare kartın üstündeyken kapanmaz.
                let (mut p, mut r) = (POINT::default(), RECT::default()); let _ = GetCursorPos(&mut p); let _ = GetWindowRect(h, &mut r);
                let held = CARD.with(|s| s.borrow().as_ref().is_some_and(|s| s.drag.is_some()));
                if held { SetTimer(Some(h), 1, 1500, None); } else if has(&r, (p.x, p.y)) && std::env::var_os("VEGA_DESEN").is_none() { SetTimer(Some(h), 1, 1500, None); } else { hide(h, true); }
            }
            WM_LBUTTONDOWN => { let d = Drag { x: cursor_x(), home: place(h), moved: false, t: Instant::now() }; CARD.with(|s| if let Some(s) = s.borrow_mut().as_mut() { s.drag = Some(d); }); SetCapture(h); }
            WM_MOUSEMOVE if GetCapture() == h => drag_move(h),
            WM_MOUSEMOVE => { over(h, if has(&button(), at) { 0 } else { -1 }); let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 }); }
            0x02A3 => over(h, -1), // WM_MOUSELEAVE
            WM_LBUTTONUP => if let Some(d) = take_drag() {
                let _ = ReleaseCapture();
                if d.moved { let dx = cursor_x() - d.x; drag_end(h, d, swiped(dx, d.home.right - d.home.left, d.t.elapsed().as_millis())); } else { click(h, at); }
            },
            WM_CAPTURECHANGED => if let Some(d) = take_drag() { if d.moved { drag_end(h, d, false); } },
            WM_RBUTTONUP => hide(h, true),
            WM_ERASEBKGND => return LRESULT(1),
            WM_PAINT => { let _ = ValidateRect(Some(h), None); }
            _ => return DefWindowProcW(h, m, wp, lp),
        }
        LRESULT(0)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn kucuk_secim_cokmez() {
        for w in 1..60 { for h in 1..60 { for k in [12.0, 15.0, 18.0, 24.0] { let mut p = vec![0u32; (w * h) as usize]; glass(&mut p, w, h, RECT { left: 0, top: 0, right: w, bottom: h }, k); } } }
    }
    #[test] fn saga_itince_kapanir() {
        assert!(swiped(100, 330, 2000) && swiped(40, 330, 40)); // uzun ya da hızlı itiş
        assert!(!swiped(40, 330, 500) && !swiped(10, 330, 5) && !swiped(-200, 330, 50)); // az, titreme, sola
    }
    #[test] fn saydamlik() {
        let bg = (BG & 255) << 16 | BG & 0xFF00 | BG >> 16; let mut p = vec![bg; 60 * 40]; p[20 * 60 + 5] = 0xFFFFFF;
        glass(&mut p, 60, 40, RECT { left: 20, top: 10, right: 40, bottom: 30 }, 8.0);
        assert_eq!(p[0], 0); assert_eq!(p[20 * 60 + 10] >> 24, GLASS as u32); assert_eq!(p[20 * 60 + 30] >> 24, 255); assert_eq!(p[20 * 60 + 5], 0xFFFFFFFF);
    }
}

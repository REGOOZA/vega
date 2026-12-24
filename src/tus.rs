//! Win+Shift+S'yi Windows'tan önce yakalar. Yalnız bu birleşime (ve seçim açıkken Esc/Enter'a) bakar;
//! başka hiçbir tuşu saklamaz, yazmaz, göndermez. Vega kapanınca tuş kendiliğinden Windows'a döner.
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering::Relaxed};
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Seçim ekranı açık mı?
pub static OPEN: AtomicBool = AtomicBool::new(false);
static WIN: AtomicIsize = AtomicIsize::new(0);
/// Basılışı yutulan tuş; bırakılışı da yutulur.
static HELD: AtomicU32 = AtomicU32::new(0);
/// Yutulan tuşun son basılış anı; bırakılışı kaçırılırsa sonraki basış boşa gitmesin.
static LAST: AtomicU32 = AtomicU32::new(0);
/// Dinleyici iş parçacığına: boş tuş gönder.
const BLANK: u32 = WM_APP + 1;

/// Ayrı iş parçacığında dinler ki ekran kopyalanırken klavye gecikmesin.
pub fn start(h: HWND) -> bool {
    WIN.store(h.0 as isize, Relaxed);
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        let mut k = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), None, 0);
        let _ = tx.send(k.is_ok());
        // Denemede: kancanın Windows tarafından düşürülmesini taklit eder.
        if std::env::var_os("VEGA_KANCA_DUS").is_some() { if let Ok(o) = k { let _ = UnhookWindowsHookEx(o); } }
        // Windows, bilgisayar yoğunken geciken kancayı haber vermeden düşürür; bu yüzden düzenli yenilenir.
        SetTimer(None, 0, 3000, None);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            match m.message {
                WM_TIMER => if let Ok(n) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), None, 0) { if let Ok(o) = std::mem::replace(&mut k, Ok(n)) { let _ = UnhookWindowsHookEx(o); } },
                BLANK => {
                    // Win tek başına basılmış sayılıp Başlat menüsü açılmasın diye boş bir tuş.
                    let k = |f| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(0xE8), dwFlags: f, ..Default::default() } } };
                    SendInput(&[k(KEYBD_EVENT_FLAGS(0)), k(KEYEVENTF_KEYUP)], std::mem::size_of::<INPUT>() as i32);
                }
                _ => {}
            }
        }
    });
    rx.recv().unwrap_or(false)
}
unsafe extern "system" fn hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let e = &*(lp.0 as *const KBDLLHOOKSTRUCT); let vk = e.vkCode;
        if matches!(vk, 0x53 | 0x1B | 0x0D) {
            let down = matches!(wp.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
            if HELD.load(Relaxed) == vk {
                // Basılı tutulan tuş sık sık yinelenir; uzun aradan sonraki basış yenidir.
                let repeat = e.time.wrapping_sub(LAST.swap(e.time, Relaxed)) < 1200;
                if !down { HELD.store(0, Relaxed); return LRESULT(1); }
                if repeat { return LRESULT(1); }
                HELD.store(0, Relaxed);
            }
            let on = |k: VIRTUAL_KEY| GetAsyncKeyState(k.0 as i32) < 0;
            let h = Some(HWND(WIN.load(Relaxed) as _));
            if down && vk == 0x53 && (on(VK_LWIN) || on(VK_RWIN)) && on(VK_SHIFT) && !on(VK_CONTROL) && !on(VK_MENU) {
                HELD.store(vk, Relaxed); LAST.store(e.time, Relaxed);
                // Kanca içinde oyalanılmaz: boş tuşu bu iş parçacığının döngüsü gönderir.
                let _ = PostThreadMessageW(GetCurrentThreadId(), BLANK, WPARAM(0), LPARAM(0));
                let _ = PostMessageW(h, WM_HOTKEY, WPARAM(1), LPARAM(0));
                return LRESULT(1);
            }
            if down && vk != 0x53 && OPEN.load(Relaxed) { HELD.store(vk, Relaxed); LAST.store(e.time, Relaxed); let _ = PostMessageW(h, WM_KEYDOWN, WPARAM(vk as usize), LPARAM(0)); return LRESULT(1); }
        }
    }
    CallNextHookEx(None, code, wp, lp)
}

//! Vega (Linux): Super+Shift+S ile ekran görüntüsü. X11'de doğrudan, Wayland'da masaüstü portalı ve XWayland ile çalışır.
mod gorsel; mod kur; mod portal;
use gorsel::{between, ease, mul, swiped, Buf, Font, Rect};
use std::{io::{Read, Write}, os::{fd::AsRawFd, unix::net::{UnixListener, UnixStream}}, path::PathBuf, rc::Rc, sync::Arc, time::{Duration, Instant}};
use x11rb::{connection::{Connection, RequestConnection}, protocol::{randr::ConnectionExt as _, xproto::*, Event}, rust_connection::RustConnection, wrapper::ConnectionExt as _, CURRENT_TIME, NONE};
type Res<T> = Result<T, Box<dyn std::error::Error>>;

const ACCENT: u32 = 0xFF47C9A8;
const BG: u32 = 0xFF181C20;
/// Kartın arka planının koyuluğu (0-1).
const GLASS: f32 = 0.43;
const HINT: (&str, &str) = ("Sürükle: alan seç    Tıkla: pencere    Enter: tüm ekran    Esc: vazgeç", "Drag: select area    Click: window    Enter: full screen    Esc: cancel");

pub fn tl(tr: &'static str, en: &'static str) -> &'static str {
    let l = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty())).unwrap_or_default();
    if l.starts_with("tr") { tr } else { en }
}
fn notify(s: &str) { eprintln!("Vega: {s}"); let _ = std::process::Command::new("notify-send").args(["-i", "vega", "Vega", s]).stderr(std::process::Stdio::null()).spawn().map(|mut c| std::thread::spawn(move || c.wait())); }
fn socket() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR").map(|d| PathBuf::from(d).join("vega.sock")).unwrap_or_else(|| format!("/tmp/vega-{}.sock", unsafe { libc::getuid() }).into())
}
/// Açık olan Vega'ya haber yollar: c = çek, q = kapan, h = yalnız açık mı.
pub fn send(b: u8) -> bool { UnixStream::connect(socket()).and_then(|mut s| s.write_all(&[b])).is_ok() }

fn main() {
    let a = std::env::args().nth(1).unwrap_or_default();
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some() || std::env::var("XDG_SESSION_TYPE").is_ok_and(|v| v == "wayland");
    match a.as_str() {
        "--kur" => { if let Err(e) = kur::install(wayland) { eprintln!("Vega: {e}"); std::process::exit(1); } return; }
        "--kaldir" => return kur::remove(),
        "--kapat" => { send(b'q'); return; }
        "" | "--cek" | "--sessiz" => {}
        _ => { println!("vega [--cek | --sessiz | --kapat | --kur | --kaldir]"); return; }
    }
    // Zaten açıksa ikinci kez açmak ekran görüntüsü almaya yarar.
    if send(if a == "--sessiz" { b'h' } else { b'c' }) { return; }
    if let Err(e) = App::new(wayland).and_then(|mut x| x.run(&a)) { notify(&e.to_string()); std::process::exit(1); }
}

x11rb::atom_manager! { Atoms: AtomsCookie {
    CLIPBOARD, TARGETS, INCR, PNG: b"image/png",
    _NET_CLIENT_LIST_STACKING, _NET_FRAME_EXTENTS, _GTK_FRAME_EXTENTS, _NET_WM_CM_S0, _NET_WM_NAME, UTF8_STRING,
} }

/// Açık seçim ekranı.
struct Sel { win: Window, shot: Buf, bright: Pixmap, dark: Pixmap, back: Pixmap, wins: Vec<Rect>, from: Option<(i32, i32)>, at: (i32, i32), cur: Rect }
enum Phase { Fly, Idle, Slide { from: i32, to: i32 } }
/// Köşedeki kart.
struct Card { img: Arc<Buf>, thumb: Buf, phase: Phase, t: Instant, start: Rect, home: Rect, hover: bool, glow: f32, drag: Option<(i32, bool, Instant)>, dx: i32, until: Instant }

struct App {
    c: RustConnection, root: Window, size: Rect, main: Window, card_win: Window, gc: Gcontext, gc32: Gcontext, cross: Cursor,
    at: Atoms, k: f32, font: Font, wayland: bool, keys: [Vec<u8>; 3], sel: Option<Sel>, card: Option<Card>,
    clip: Option<Rc<Vec<u8>>>, incr: Vec<(Window, Atom, usize, Rc<Vec<u8>>)>,
}
impl App {
    fn new(wayland: bool) -> Res<App> {
        let (c, n) = x11rb::connect(None).map_err(|e| format!("{} ({e})", tl("ekrana bağlanılamadı; Wayland'da XWayland gerekir", "cannot reach the display; on Wayland, XWayland is required")))?;
        let s = c.setup().roots[n].clone(); let root = s.root;
        if s.root_depth != 24 { return Err(tl("yalnız 24 bit renkli ekran destekleniyor", "only 24-bit displays are supported").into()); }
        let at = Atoms::new(&c)?.reply()?;
        let v32 = s.allowed_depths.iter().find(|d| d.depth == 32).and_then(|d| d.visuals.iter().find(|v| v.class == VisualClass::TRUE_COLOR)).ok_or("32 bit yok")?.visual_id;
        let id = || c.generate_id();
        let (main, card_win, map, gc, gc32, font, cross) = (id()?, id()?, id()?, id()?, id()?, id()?, id()?);
        c.create_window(0, main, root, -10, -10, 1, 1, 0, WindowClass::INPUT_ONLY, 0, &CreateWindowAux::new().override_redirect(1))?;
        c.create_colormap(ColormapAlloc::NONE, map, root, v32)?;
        c.create_window(32, card_win, root, 0, 0, 10, 10, 0, WindowClass::INPUT_OUTPUT, v32, &CreateWindowAux::new().override_redirect(1).border_pixel(0).background_pixel(0).colormap(map).event_mask(EventMask::EXPOSURE | EventMask::BUTTON_PRESS | EventMask::BUTTON_RELEASE | EventMask::POINTER_MOTION | EventMask::LEAVE_WINDOW))?;
        c.change_property8(PropMode::REPLACE, card_win, at._NET_WM_NAME, at.UTF8_STRING, "Vega kart".as_bytes())?;
        c.change_property8(PropMode::REPLACE, card_win, AtomEnum::WM_NAME, AtomEnum::STRING, b"Vega kart")?;
        c.create_gc(gc, root, &CreateGCAux::new().graphics_exposures(0).subwindow_mode(SubwindowMode::INCLUDE_INFERIORS))?;
        c.create_gc(gc32, card_win, &CreateGCAux::new().graphics_exposures(0))?;
        c.open_font(font, b"cursor")?; c.create_glyph_cursor(cross, font, font, 34, 35, 0, 0, 0, 65535, 65535, 65535)?;
        let dpi: f32 = x11rb::resource_manager::new_from_default(&c).ok().and_then(|d| d.get_value::<f32>("Xft.dpi", "Xft.Dpi").ok().flatten()).unwrap_or(96.0);
        // Tuş kodları: S, Esc, Enter.
        let (lo, hi) = (c.setup().min_keycode, c.setup().max_keycode);
        let m = c.get_keyboard_mapping(lo, hi - lo + 1)?.reply()?;
        let find = |q: &[u32]| m.keysyms.chunks(m.keysyms_per_keycode.max(1) as usize).enumerate().filter(|(_, k)| k.iter().any(|v| q.contains(v))).map(|(i, _)| lo + i as u8).collect::<Vec<u8>>();
        let keys = [find(&[0x73]), find(&[0xFF1B]), find(&[0xFF0D, 0xFF8D])];
        c.sync()?;
        Ok(App { root, size: Rect::new(0, 0, s.width_in_pixels as i32, s.height_in_pixels as i32), main, card_win, gc, gc32, cross, at, k: (dpi / 96.0).clamp(1.0, 3.0), font: Font::load(), wayland, keys, sel: None, card: None, clip: None, incr: vec![], c })
    }
    fn px(&self, v: i32) -> i32 { (v as f32 * self.k) as i32 }

    fn run(&mut self, arg: &str) -> Res<()> {
        let path = socket(); let _ = std::fs::remove_file(&path); let l = UnixListener::bind(&path)?; l.set_nonblocking(true)?;
        if self.wayland { if arg.is_empty() { notify(tl("Hazır. Wayland'da kısayol için bir kez \"vega --kur\" çalıştır.", "Ready. On Wayland, run \"vega --kur\" once to add the shortcut.")); } }
        else if self.hotkey()? { if arg.is_empty() { notify(tl("Hazır. Super+Shift+S ile ekran görüntüsü al.", "Ready. Press Super+Shift+S to take a screenshot.")); } }
        else { notify(tl("Super+Shift+S başka bir programda. O programda kapat ya da bir tuşa \"vega --cek\" komutunu ver.", "Super+Shift+S is used by another program. Free it there, or bind a key to \"vega --cek\".")); }
        if arg == "--cek" { self.capture(); }
        loop {
            self.c.flush()?;
            // Ardışık fare hareketlerinin yalnız sonuncusu işlenir.
            let mut last = None;
            while let Some(e) = self.c.poll_for_event()? {
                if let (Some(Event::MotionNotify(a)), false) = (&last, matches!(e, Event::MotionNotify(_))) { let a = *a; last = None; self.motion(&a)?; }
                if matches!(e, Event::MotionNotify(_)) { last = Some(e); } else { self.event(e)?; }
            }
            if let Some(Event::MotionNotify(m)) = last { self.motion(&m)?; }
            let wait = self.tick()?; self.c.flush()?;
            let mut f = [libc::pollfd { fd: self.c.stream().as_raw_fd(), events: libc::POLLIN, revents: 0 }, libc::pollfd { fd: l.as_raw_fd(), events: libc::POLLIN, revents: 0 }];
            unsafe { libc::poll(f.as_mut_ptr(), 2, wait) };
            if f[0].revents & (libc::POLLERR | libc::POLLHUP) != 0 { let _ = std::fs::remove_file(&path); return Ok(()); }
            while let Ok((mut s, _)) = l.accept() {
                let mut b = [0u8]; let _ = s.set_nonblocking(false); let _ = s.set_read_timeout(Some(Duration::from_millis(200)));
                if s.read(&mut b).is_ok() { match b[0] { b'c' => self.capture(), b'q' => { let _ = std::fs::remove_file(&path); return Ok(()); } _ => {} } }
            }
        }
    }
    fn hotkey(&self) -> Res<bool> {
        let mut ok = !self.keys[0].is_empty();
        for k in &self.keys[0] { for m in [ModMask::from(0u16), ModMask::LOCK, ModMask::M2, ModMask::LOCK | ModMask::M2] {
            ok &= self.c.grab_key(true, self.root, ModMask::M4 | ModMask::SHIFT | m, *k, GrabMode::ASYNC, GrabMode::ASYNC)?.check().is_ok();
        } }
        Ok(ok)
    }

    // ---- Çekim ----
    fn capture(&mut self) { if self.sel.is_none() { if let Err(e) = self.open() { self.close(); notify(&format!("{} ({e})", tl("Ekran görüntüsü alınamadı.", "Could not take the screenshot."))); } } }
    fn open(&mut self) -> Res<()> {
        if self.card.is_some() { self.hide()?; self.c.sync()?; std::thread::sleep(Duration::from_millis(40)); }
        let g = self.c.get_geometry(self.root)?.reply()?; self.size = Rect::new(0, 0, g.width as i32, g.height as i32); let (w, h) = (self.size.w(), self.size.h());
        let shot = if self.wayland { match portal::screenshot()? { Some(b) => Buf::from_png(&b)?, None => return Ok(()) } } else {
            let i = self.c.get_image(ImageFormat::Z_PIXMAP, self.root, 0, 0, g.width, g.height, !0)?.reply()?;
            Buf { w, h, px: i.data.chunks_exact(4).map(|p| u32::from_le_bytes([p[0], p[1], p[2], 255])).collect() }
        };
        if shot.px.len() != shot.w as usize * shot.h as usize { return Err("beklenmeyen resim biçimi".into()); }
        let id = || self.c.generate_id(); let (win, bright, dark, back) = (id()?, id()?, id()?, id()?);
        for p in [bright, dark, back] { self.c.create_pixmap(24, p, self.root, g.width, g.height)?; }
        // Ölçekli Wayland ekranında resim, XWayland'ın ekranından büyük olabilir; gösterilen küçültülür, kesilen asıl resimdir.
        let view = if (shot.w, shot.h) == (w, h) { None } else { Some(shot.scaled(w, h, true)) }; let v = view.as_ref().unwrap_or(&shot);
        self.put(bright, self.gc, 24, v, 0, 0)?; self.put(dark, self.gc, 24, &v.dark(), 0, 0)?;
        let wins = if self.wayland { vec![] } else { self.windows().unwrap_or_default() };
        let p = self.c.query_pointer(self.root)?.reply()?;
        let ev = EventMask::EXPOSURE | EventMask::BUTTON_PRESS | EventMask::BUTTON_RELEASE | EventMask::POINTER_MOTION | EventMask::KEY_PRESS;
        self.c.create_window(0, win, self.root, 0, 0, g.width, g.height, 0, WindowClass::INPUT_OUTPUT, 0, &CreateWindowAux::new().override_redirect(1).event_mask(ev).cursor(self.cross))?;
        self.c.change_property8(PropMode::REPLACE, win, self.at._NET_WM_NAME, self.at.UTF8_STRING, b"Vega")?;
        self.c.change_property8(PropMode::REPLACE, win, AtomEnum::WM_NAME, AtomEnum::STRING, b"Vega")?;
        self.sel = Some(Sel { win, shot, bright, dark, back, wins, from: None, at: (p.root_x as i32, p.root_y as i32), cur: Rect::default() });
        self.c.map_window(win)?; self.c.configure_window(win, &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE))?;
        self.paint(self.size)?; self.update()?; self.c.sync()?;
        // Kısayol tuşu hâlâ basılıyken klavye hemen alınamayabilir.
        let (mut a, mut b) = (false, false);
        for _ in 0..25 {
            a = a || self.c.grab_pointer(false, win, EventMask::BUTTON_PRESS | EventMask::BUTTON_RELEASE | EventMask::POINTER_MOTION, GrabMode::ASYNC, GrabMode::ASYNC, NONE, self.cross, CURRENT_TIME)?.reply()?.status == GrabStatus::SUCCESS;
            b = b || self.c.grab_keyboard(false, win, CURRENT_TIME, GrabMode::ASYNC, GrabMode::ASYNC)?.reply()?.status == GrabStatus::SUCCESS;
            if a && b || self.wayland { break; } std::thread::sleep(Duration::from_millis(10));
        }
        if !b { self.c.set_input_focus(InputFocus::POINTER_ROOT, win, CURRENT_TIME)?; }
        Ok(())
    }
    fn close(&mut self) {
        let Some(s) = self.sel.take() else { return };
        let _ = self.c.ungrab_pointer(CURRENT_TIME); let _ = self.c.ungrab_keyboard(CURRENT_TIME); let _ = self.c.destroy_window(s.win);
        for p in [s.bright, s.dark, s.back] { let _ = self.c.free_pixmap(p); }
        let _ = self.c.flush();
    }
    /// Pencereler, en üstteki önce.
    fn windows(&self) -> Res<Vec<Rect>> {
        let card = |w: Window, p: Atom| -> Res<[i32; 4]> { let r = self.c.get_property(false, w, p, AtomEnum::CARDINAL, 0, 4)?.reply()?; let v: Vec<i32> = r.value32().map(|i| i.map(|v| v as i32).collect()).unwrap_or_default(); Ok(v.try_into().unwrap_or([0; 4])) };
        let l = self.c.get_property(false, self.root, self.at._NET_CLIENT_LIST_STACKING, AtomEnum::WINDOW, 0, 4096)?.reply()?;
        let mut v: Vec<Window> = l.value32().map(|i| i.collect()).unwrap_or_default();
        if v.is_empty() { v = self.c.query_tree(self.root)?.reply()?.children; }
        let mut o = vec![];
        for w in v.into_iter().rev().filter(|w| *w != self.card_win && *w != self.main) {
            // Bu arada kapanan pencere hata verir, atlanır.
            let Ok(a) = self.c.get_window_attributes(w)?.reply() else { continue }; if a.map_state != MapState::VIEWABLE || a.class != WindowClass::INPUT_OUTPUT { continue; }
            let (Ok(g), Ok(t)) = (self.c.get_geometry(w)?.reply(), self.c.translate_coordinates(w, self.root, 0, 0)?.reply()) else { continue };
            let (f, s) = (card(w, self.at._NET_FRAME_EXTENTS).unwrap_or_default(), card(w, self.at._GTK_FRAME_EXTENTS).unwrap_or_default());
            let r = Rect::new(t.dst_x as i32, t.dst_y as i32, g.width as i32, g.height as i32);
            let r = Rect { l: r.l - f[0] + s[0], r: r.r + f[1] - s[1], t: r.t - f[2] + s[2], b: r.b + f[3] - s[3] }.clip(self.size);
            if r.w() > 20 && r.h() > 20 { o.push(r); }
        }
        Ok(o)
    }
    fn monitor(&self, p: (i32, i32)) -> Rect {
        let v: Vec<Rect> = self.c.randr_get_monitors(self.root, true).ok().and_then(|c| c.reply().ok()).map(|r| r.monitors.iter().map(|m| Rect::new(m.x as i32, m.y as i32, m.width as i32, m.height as i32).clip(self.size)).filter(|r| !r.empty()).collect()).unwrap_or_default();
        v.iter().find(|r| r.has(p)).or(v.first()).copied().unwrap_or(self.size)
    }
    /// Sürükleniyorsa seçilen alan, değilse imlecin altındaki pencere.
    fn target(&self) -> Rect {
        let Some(s) = &self.sel else { return Rect::default() };
        if let Some(a) = s.from { if (a.0 - s.at.0).abs() > 3 || (a.1 - s.at.1).abs() > 3 { return between(a, s.at, self.size); } }
        s.wins.iter().find(|r| r.has(s.at)).copied().unwrap_or_else(|| self.monitor(s.at))
    }
    fn tag(&self, r: &Rect) -> Rect { let (w, h) = (self.px(110), self.px(24)); Rect::new(r.l.min(self.size.r - w).max(0), if r.t >= h + 4 { r.t - h - 4 } else { r.t + 4 }, w, h) }
    fn update(&mut self) -> Res<()> {
        let n = self.target(); let Some(s) = &mut self.sel else { return Ok(()) };
        let o = std::mem::replace(&mut s.cur, n); if o == n { return Ok(()); }
        for r in [o, n] { if !r.empty() { let d = r.join(self.tag(&r)); self.paint(Rect { l: d.l - 3, t: d.t - 3, r: d.r + 3, b: d.b + 3 })?; } }
        Ok(())
    }
    fn paint(&self, d: Rect) -> Res<()> {
        let Some(s) = &self.sel else { return Ok(()) };
        let copy = |from: Drawable, to: Drawable, r: Rect| -> Res<()> { let r = r.clip(self.size); if !r.empty() { self.c.copy_area(from, to, self.gc, r.l as i16, r.t as i16, r.l as i16, r.t as i16, r.w() as u16, r.h() as u16)?; } Ok(()) };
        copy(s.dark, s.back, d)?;
        let r = s.cur;
        if !r.empty() {
            copy(s.bright, s.back, r.clip(d))?;
            self.c.change_gc(self.gc, &ChangeGCAux::new().foreground(ACCENT))?;
            let k = 2; let e: Vec<Rectangle> = [Rect { b: r.t + k, ..r }, Rect { t: r.b - k, ..r }, Rect { r: r.l + k, ..r }, Rect { l: r.r - k, ..r }].iter().map(|q| q.clip(r)).filter(|q| !q.empty()).map(|q| Rectangle { x: q.l as i16, y: q.t as i16, width: q.w() as u16, height: q.h() as u16 }).collect();
            self.c.poly_fill_rectangle(s.back, self.gc, &e)?;
            if self.font.found() { let g = self.tag(&r); let mut b = Buf::new(g.w(), g.h(), BG); b.text(&self.font, &format!("{} × {}", r.w(), r.h()), 13.0 * self.k, b.all(), true, !0, 1.0); self.put(s.back, self.gc, 24, &b, g.l, g.t)?; }
        }
        if s.from.is_none() && self.font.found() {
            let (o, t) = (self.monitor(s.at), tl(HINT.0, HINT.1)); let w = self.font.width(t, 14.0 * self.k) as i32 + self.px(32);
            let g = Rect::new((o.l + o.r - w) / 2, o.t + self.px(28), w, self.px(38));
            if !g.clip(d).empty() { let mut b = Buf::new(g.w(), g.h(), BG); b.text(&self.font, t, 14.0 * self.k, b.all(), true, !0, 1.0); self.put(s.back, self.gc, 24, &b, g.l, g.t)?; copy(s.back, s.win, g)?; }
        }
        copy(s.back, s.win, d)
    }
    fn put(&self, d: Drawable, gc: Gcontext, depth: u8, b: &Buf, x: i32, y: i32) -> Res<()> {
        let rows = ((self.c.maximum_request_bytes() - 64) / (b.w as usize * 4)).clamp(1, 1 << 14);
        for (i, q) in b.px.chunks(rows * b.w as usize).enumerate() {
            let v: Vec<u8> = q.iter().flat_map(|v| v.to_le_bytes()).collect();
            self.c.put_image(ImageFormat::Z_PIXMAP, d, gc, b.w as u16, (q.len() / b.w as usize) as u16, x as i16, (y + (i * rows) as i32) as i16, 0, depth, &v)?;
        }
        Ok(())
    }
    fn finish(&mut self, r: Rect) -> Res<()> {
        let Some(s) = &self.sel else { return Ok(()) }; let r = r.clip(self.size);
        if r.empty() { self.close(); return Ok(()); }
        let (fx, fy) = (s.shot.w as f64 / self.size.w() as f64, s.shot.h as f64 / self.size.h() as f64);
        let q = Rect { l: (r.l as f64 * fx) as i32, t: (r.t as f64 * fy) as i32, r: ((r.r as f64 * fx).round() as i32).max((r.l as f64 * fx) as i32 + 1), b: ((r.b as f64 * fy).round() as i32).max((r.t as f64 * fy) as i32 + 1) };
        let img = s.shot.crop(q); self.close();
        self.clip = Some(Rc::new(img.png()));
        self.c.set_selection_owner(self.main, self.at.CLIPBOARD, CURRENT_TIME)?;
        if self.c.get_selection_owner(self.at.CLIPBOARD)?.reply()?.owner != self.main { return Err(tl("panoya kopyalanamadı", "could not copy to the clipboard").into()); }
        self.show(img, r)
    }

    // ---- Köşedeki kart ----
    fn button(&self) -> Rect { let p = |v| self.px(v); Rect { l: p(10), t: p(206), r: p(320), b: p(240) } }
    fn show(&mut self, img: Buf, start: Rect) -> Res<()> {
        let (w, h) = (self.px(330), self.px(250)); let m = self.monitor(((start.l + start.r) / 2, (start.t + start.b) / 2));
        // Alttaki panel kartı örtmesin diye biraz yukarıda durur.
        let home = Rect::new(m.r - w - self.px(16), m.b - h - self.px(64), w, h);
        let (aw, ah) = (self.px(310) as f32, self.px(164) as f32); let q = (aw / img.w as f32).min(ah / img.h as f32).min(1.0);
        let thumb = img.scaled((img.w as f32 * q) as i32, (img.h as f32 * q) as i32, true); let now = Instant::now();
        self.card = Some(Card { img: Arc::new(img), thumb, phase: Phase::Fly, t: now, start, home, hover: false, glow: 0.0, drag: None, dx: 0, until: now + Duration::from_secs(7) });
        self.draw(start, 0.0, 1.0)?;
        self.c.map_window(self.card_win)?; self.c.configure_window(self.card_win, &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE))?; Ok(())
    }
    fn hide(&mut self) -> Res<()> { if self.card.take().is_some() { self.c.ungrab_pointer(CURRENT_TIME)?; self.c.unmap_window(self.card_win)?; } Ok(()) }
    /// t: uçuşun neresinde (0-1). Saydamlık için masaüstünde birleştirici gerekir; yoksa kart düz renk olur.
    fn draw(&self, at: Rect, t: f32, fade: f32) -> Res<()> {
        let Some(s) = &self.card else { return Ok(()) }; let at = Rect::new(at.l, at.t, at.w().max(1), at.h().max(1));
        let clear = self.c.get_selection_owner(self.at._NET_WM_CM_S0)?.reply()?.owner != NONE;
        let mut b = Buf::new(at.w(), at.h(), if clear { mul(BG, GLASS) } else { BG });
        let pic = Rect::new((self.px(330) - s.thumb.w) / 2, self.px(10) + (self.px(164) - s.thumb.h) / 2, s.thumb.w, s.thumb.h);
        if t >= 1.0 { b.blit(&s.thumb, pic.l, pic.t); } else { let r = b.all().lerp(pic, ease(t / 0.8)); b.blit(&s.thumb.scaled(r.w(), r.h(), false), r.l, r.t); }
        let a = ease((t - 0.6) / 0.4);
        if a > 0.0 {
            let dy = ((1.0 - a) * self.px(16) as f32) as i32; let p = |v| self.px(v);
            b.text(&self.font, tl("Kopyalandı, Ctrl+V ile yapıştırabilirsin", "Copied, paste it with Ctrl+V"), 13.0 * self.k, Rect { l: p(12), t: p(178) + dy, r: p(318), b: p(202) + dy }, false, !0, a);
            let mut q = self.button(); q.t += dy; q.b += dy;
            b.round(q, p(6) as f32, 0xFF2A3035, a); b.round(q, p(6) as f32, 0xFF566270, a * s.glow);
            b.text(&self.font, tl("Kaydet…", "Save…"), 14.0 * self.k, q, true, 0xFFE8ECF0, a);
        }
        if clear { b.finish(self.px(12) as f32, fade); }
        self.c.configure_window(self.card_win, &ConfigureWindowAux::new().x(at.l).y(at.t).width(at.w() as u32).height(at.h() as u32))?;
        self.put(self.card_win, self.gc32, 32, &b, 0, 0)
    }
    fn place(&self, dx: i32) -> Res<()> { let Some(s) = &self.card else { return Ok(()) }; let h = s.home; self.draw(Rect { l: h.l + dx, r: h.r + dx, ..h }, 1.0, 1.0 - (dx as f32 / h.w() as f32).clamp(0.0, 1.0)) }
    /// Canlandırmayı ilerletir; bir sonraki uyanmaya kaç ms kaldığını döndürür (-1: olay bekle).
    fn tick(&mut self) -> Res<i32> {
        let Some(s) = &mut self.card else { return Ok(-1) }; let e = s.t.elapsed().as_secs_f32();
        match s.phase {
            Phase::Fly => { let q = e / 0.34; let r = s.start.lerp(s.home, ease(q / 0.8)); if q >= 1.0 { s.phase = Phase::Idle; } self.draw(r, q.min(1.0), 1.0)?; Ok(12) }
            Phase::Slide { from, to } => {
                let q = (e / 0.16).min(1.0); let dx = from + ((to - from) as f32 * ease(q)) as i32; s.dx = dx;
                if q >= 1.0 { if to > 0 { self.hide()?; return Ok(-1); } s.phase = Phase::Idle; }
                self.place(dx)?; Ok(12)
            }
            Phase::Idle => {
                let g = s.hover as u8 as f32; let d = g - s.glow;
                if d != 0.0 && s.drag.is_none() { s.glow = if d.abs() < 0.05 { g } else { s.glow + d * 0.3 }; self.place(0)?; return Ok(15); }
                let now = Instant::now(); if now < s.until { return Ok((s.until - now).as_millis() as i32 + 1); }
                // Fare kartın üstündeyken kapanmaz.
                let p = self.c.query_pointer(self.root)?.reply()?; let on = s.home.has((p.root_x as i32, p.root_y as i32));
                if on || s.drag.is_some() { s.until = now + Duration::from_millis(1500); return Ok(1500); }
                let w = s.home.w(); s.t = now; s.phase = Phase::Slide { from: 0, to: w }; Ok(0)
            }
        }
    }
    fn save(&mut self) -> Res<()> {
        let Some(s) = &self.card else { return Ok(()) }; let img = s.img.clone(); self.hide()?;
        let mut t: libc::tm = unsafe { std::mem::zeroed() }; unsafe { let n = libc::time(std::ptr::null_mut()); libc::localtime_r(&n, &mut t); }
        let name = format!("Vega {:04}-{:02}-{:02} {:02}.{:02}.{:02}.png", t.tm_year + 1900, t.tm_mon + 1, t.tm_mday, t.tm_hour, t.tm_min, t.tm_sec);
        std::thread::spawn(move || match portal::save_place(tl("Ekran görüntüsünü kaydet", "Save screenshot"), &name) {
            Ok(None) => {}
            Ok(Some(mut p)) => { if p.extension().is_none() { p.set_extension("png"); } if let Err(e) = std::fs::write(&p, img.png()) { notify(&format!("{} ({e})", tl("Resim kaydedilemedi.", "The picture could not be saved."))); } }
            Err(e) => notify(&format!("{} ({e})", tl("Kaydetme penceresi açılamadı; xdg-desktop-portal ya da zenity gerekir.", "No save dialog; xdg-desktop-portal or zenity is needed."))),
        });
        Ok(())
    }

    // ---- Olaylar ----
    fn motion(&mut self, m: &MotionNotifyEvent) -> Res<()> {
        let p = (m.root_x as i32, m.root_y as i32);
        if let Some(s) = &mut self.sel { s.at = p; return self.update(); }
        if m.event != self.card_win { return Ok(()); }
        let (b, slack) = (self.button(), self.px(5)); let Some(s) = &mut self.card else { return Ok(()) };
        if let Some((x, moved, _)) = &mut s.drag {
            let dx = p.0 - *x; if !*moved && dx.abs() <= slack { return Ok(()); }
            *moved = true; s.dx = dx.max(0); let dx = s.dx; return self.place(dx);
        }
        s.hover = b.has((m.event_x as i32, m.event_y as i32)); Ok(())
    }
    fn event(&mut self, e: Event) -> Res<()> {
        match e {
            Event::KeyPress(k) => {
                if self.sel.is_some() {
                    if self.keys[1].contains(&k.detail) { self.close(); }
                    else if self.keys[2].contains(&k.detail) { let r = self.monitor(self.sel.as_ref().map_or((0, 0), |s| s.at)); self.finish(r)?; }
                } else if self.keys[0].contains(&k.detail) { self.capture(); }
            }
            Event::ButtonPress(b) if self.sel.is_some() => { if b.detail == 1 { if let Some(s) = &mut self.sel { s.at = (b.root_x as i32, b.root_y as i32); s.from = Some(s.at); } self.paint(self.size)?; } }
            Event::ButtonRelease(b) if self.sel.is_some() => {
                if b.detail == 3 { self.close(); }
                else if b.detail == 1 && self.sel.as_ref().is_some_and(|s| s.from.is_some()) { if let Some(s) = &mut self.sel { s.at = (b.root_x as i32, b.root_y as i32); } let r = self.target(); self.finish(r)?; }
            }
            Event::ButtonPress(b) if b.event == self.card_win && b.detail == 1 => if let Some(s) = &mut self.card { if matches!(s.phase, Phase::Idle) { s.drag = Some((b.root_x as i32, false, Instant::now())); } },
            Event::ButtonRelease(b) if b.event == self.card_win => {
                let btn = self.button(); let Some(s) = &mut self.card else { return Ok(()) }; let w = s.home.w();
                if b.detail == 3 { s.t = Instant::now(); s.phase = Phase::Slide { from: s.dx, to: w }; return Ok(()); }
                if b.detail != 1 { return Ok(()); }
                if let Some((x, moved, t)) = s.drag.take() {
                    if moved { let go = swiped(b.root_x as i32 - x, w, t.elapsed().as_millis()); s.t = Instant::now(); s.phase = Phase::Slide { from: s.dx, to: if go { w } else { 0 } }; }
                    else if btn.has((b.event_x as i32, b.event_y as i32)) { self.save()?; }
                }
            }
            Event::LeaveNotify(_) => if let Some(s) = &mut self.card { s.hover = false; },
            Event::Expose(x) => { let r = Rect::new(x.x as i32, x.y as i32, x.width as i32, x.height as i32); if self.sel.as_ref().is_some_and(|s| s.win == x.window) { self.paint(r)?; } else if x.window == self.card_win { if let Some(s) = &self.card { if matches!(s.phase, Phase::Idle) { let dx = s.dx; self.place(dx)?; } } } }
            Event::SelectionRequest(r) => self.give(r)?,
            Event::SelectionClear(_) => self.clip = None,
            Event::PropertyNotify(p) if p.state == Property::DELETE => {
                // Büyük resim parça parça verilir.
                if let Some(i) = self.incr.iter().position(|v| v.0 == p.window && v.1 == p.atom) {
                    let (w, a, o, d) = self.incr[i].clone(); let n = (d.len() - o).min(1 << 18);
                    self.c.change_property8(PropMode::REPLACE, w, a, self.at.PNG, &d[o..o + n])?;
                    if n == 0 { self.incr.remove(i); self.c.change_window_attributes(w, &ChangeWindowAttributesAux::new().event_mask(EventMask::NO_EVENT))?; } else { self.incr[i].2 += n; }
                }
            }
            _ => {}
        }
        Ok(())
    }
    /// Yapıştıran programa panodaki resmi verir.
    fn give(&mut self, r: SelectionRequestEvent) -> Res<()> {
        let mut p = if r.property == NONE { r.target } else { r.property };
        match &self.clip {
            Some(_) if r.target == self.at.TARGETS => { self.c.change_property32(PropMode::REPLACE, r.requestor, p, AtomEnum::ATOM, &[self.at.TARGETS, self.at.PNG])?; }
            Some(d) if r.target == self.at.PNG => {
                if d.len() > 1 << 20 || d.len() + 64 > self.c.maximum_request_bytes() {
                    self.c.change_window_attributes(r.requestor, &ChangeWindowAttributesAux::new().event_mask(EventMask::PROPERTY_CHANGE))?;
                    self.c.change_property32(PropMode::REPLACE, r.requestor, p, self.at.INCR, &[d.len() as u32])?;
                    self.incr.retain(|v| (v.0, v.1) != (r.requestor, p)); if self.incr.len() > 8 { self.incr.remove(0); }
                    self.incr.push((r.requestor, p, 0, d.clone()));
                } else { self.c.change_property8(PropMode::REPLACE, r.requestor, p, self.at.PNG, d)?; }
            }
            _ => p = NONE,
        }
        self.c.send_event(false, r.requestor, EventMask::NO_EVENT, SelectionNotifyEvent { response_type: SELECTION_NOTIFY_EVENT, sequence: 0, time: r.time, requestor: r.requestor, selection: r.selection, target: r.target, property: p })?;
        Ok(())
    }
}

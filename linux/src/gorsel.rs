//! Bellekteki resim: kesme, küçültme, PNG, yazı. Renk sırası 0xAARRGGBB, alfa önceden çarpılmış.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Rect { pub l: i32, pub t: i32, pub r: i32, pub b: i32 }
impl Rect {
    pub fn new(l: i32, t: i32, w: i32, h: i32) -> Rect { Rect { l, t, r: l + w, b: t + h } }
    pub fn w(&self) -> i32 { self.r - self.l }
    pub fn h(&self) -> i32 { self.b - self.t }
    pub fn empty(&self) -> bool { self.w() <= 0 || self.h() <= 0 }
    pub fn has(&self, p: (i32, i32)) -> bool { p.0 >= self.l && p.0 < self.r && p.1 >= self.t && p.1 < self.b }
    pub fn clip(&self, o: Rect) -> Rect { Rect { l: self.l.max(o.l), t: self.t.max(o.t), r: self.r.min(o.r), b: self.b.min(o.b) } }
    pub fn join(&self, o: Rect) -> Rect { if self.empty() { o } else if o.empty() { *self } else { Rect { l: self.l.min(o.l), t: self.t.min(o.t), r: self.r.max(o.r), b: self.b.max(o.b) } } }
    pub fn lerp(&self, o: Rect, t: f32) -> Rect { let f = |a: i32, b: i32| a + ((b - a) as f32 * t).round() as i32; Rect { l: f(self.l, o.l), t: f(self.t, o.t), r: f(self.r, o.r), b: f(self.b, o.b) } }
}
/// İki noktanın arasındaki alan (iki uç da dahil), ekranın içinde kalır.
pub fn between(a: (i32, i32), b: (i32, i32), z: Rect) -> Rect { Rect { l: a.0.min(b.0), t: a.1.min(b.1), r: a.0.max(b.0) + 1, b: a.1.max(b.1) + 1 }.clip(z) }
pub fn ease(t: f32) -> f32 { 1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3) }
/// Dörtte birinden fazla ya da hızlıca sağa itildiyse kapanır.
pub fn swiped(dx: i32, w: i32, ms: u128) -> bool { dx > w / 4 || (dx > w / 12 && dx as f32 / ms.max(1) as f32 > 0.6) }

/// Rengin tüm kanallarını (alfa dahil) q ile çarpar.
pub fn mul(c: u32, q: f32) -> u32 { let k = (q.clamp(0.0, 1.0) * 256.0) as u32; ((c & 0xFF00FF) * k >> 8 & 0xFF00FF) | ((c >> 8 & 0xFF00FF) * k & 0xFF00FF00) }
fn over(dst: u32, src: u32, a: f32) -> u32 { mul(src, a).wrapping_add(mul(dst, 1.0 - a)) }

#[derive(Clone)]
pub struct Buf { pub w: i32, pub h: i32, pub px: Vec<u32> }
impl Buf {
    pub fn new(w: i32, h: i32, c: u32) -> Buf { let (w, h) = (w.max(1), h.max(1)); Buf { w, h, px: vec![c; w as usize * h as usize] } }
    pub fn all(&self) -> Rect { Rect::new(0, 0, self.w, self.h) }
    fn row(&self, y: i32) -> &[u32] { let i = y as usize * self.w as usize; &self.px[i..i + self.w as usize] }
    pub fn crop(&self, r: Rect) -> Buf {
        let r = r.clip(self.all());
        Buf { w: r.w(), h: r.h(), px: (r.t..r.b).flat_map(|y| self.row(y)[r.l as usize..r.r as usize].iter().copied()).collect() }
    }
    pub fn dark(&self) -> Buf { Buf { w: self.w, h: self.h, px: self.px.iter().map(|v| v >> 1 & 0x7F7F7F).collect() } }
    /// fine: küçültürken komşu pikselleri ortalar.
    pub fn scaled(&self, w: i32, h: i32, fine: bool) -> Buf {
        let mut o = Buf::new(w, h, 0); let (w, h) = (o.w as usize, o.h as usize); let (sw, sh) = (self.w as usize, self.h as usize);
        let xs: Vec<(usize, usize)> = (0..w).map(|x| { let a = x * sw / w; (a, if fine { ((x + 1) * sw / w).clamp(a + 1, sw) } else { a + 1 }) }).collect();
        for y in 0..h {
            let y0 = y * sh / h; let y1 = if fine { ((y + 1) * sh / h).clamp(y0 + 1, sh) } else { y0 + 1 };
            for (x, &(x0, x1)) in xs.iter().enumerate() {
                let (mut s, n) = ([0u32; 3], ((x1 - x0) * (y1 - y0)) as u32);
                for yy in y0..y1 { for v in &self.px[yy * sw + x0..yy * sw + x1] { s[0] += v >> 16 & 255; s[1] += v >> 8 & 255; s[2] += v & 255; } }
                o.px[y * w + x] = 0xFF000000 | (s[0] / n) << 16 | (s[1] / n) << 8 | s[2] / n;
            }
        }
        o
    }
    pub fn png(&self) -> Vec<u8> {
        let mut o = vec![];
        let mut e = png::Encoder::new(&mut o, self.w as u32, self.h as u32);
        e.set_color(png::ColorType::Rgb); e.set_depth(png::BitDepth::Eight); e.set_compression(png::Compression::Fast);
        let d: Vec<u8> = self.px.iter().flat_map(|v| [(v >> 16) as u8, (v >> 8) as u8, *v as u8]).collect();
        let mut w = e.write_header().expect("png"); w.write_image_data(&d).expect("png"); w.finish().expect("png");
        o
    }
    pub fn from_png(b: &[u8]) -> Result<Buf, Box<dyn std::error::Error>> {
        let mut d = png::Decoder::new(b); d.set_transformations(png::Transformations::normalize_to_color8());
        let mut r = d.read_info()?; let mut v = vec![0; r.output_buffer_size()]; let i = r.next_frame(&mut v)?; v.truncate(i.buffer_size());
        let n = i.color_type.samples();
        let px = v.chunks_exact(n).map(|p| { let (r, g, b) = if n < 3 { (p[0], p[0], p[0]) } else { (p[0], p[1], p[2]) }; 0xFF000000 | (r as u32) << 16 | (g as u32) << 8 | b as u32 }).collect();
        Ok(Buf { w: i.width as i32, h: i.height as i32, px })
    }
    pub fn blit(&mut self, s: &Buf, x: i32, y: i32) {
        let r = Rect::new(x, y, s.w, s.h).clip(self.all()); if r.empty() { return; }
        for yy in r.t..r.b { let i = yy as usize * self.w as usize; let q = &s.row(yy - y)[(r.l - x) as usize..(r.r - x) as usize]; self.px[i + r.l as usize..i + r.r as usize].copy_from_slice(q); }
    }
    /// Köşesi yuvarlak dolu alan.
    pub fn round(&mut self, r: Rect, k: f32, c: u32, a: f32) {
        let v = r.clip(self.all());
        for y in v.t..v.b { for x in v.l..v.r { let i = (y * self.w + x) as usize; let q = a * corner(x - r.l, y - r.t, r.w(), r.h(), k); if q > 0.0 { self.px[i] = over(self.px[i], c, q); } } }
    }
    /// Köşeleri yuvarlar ve tümünü soldurur.
    pub fn finish(&mut self, k: f32, fade: f32) { let (w, h) = (self.w, self.h); for y in 0..h { for x in 0..w { let q = fade * corner(x, y, w, h, k); if q < 1.0 { let i = (y * w + x) as usize; self.px[i] = mul(self.px[i], q); } } } }
    pub fn text(&mut self, f: &Font, s: &str, size: f32, r: Rect, center: bool, c: u32, a: f32) {
        let Some(f) = &f.0 else { return };
        let mut x = if center { r.l as f32 + (r.w() as f32 - width(f, s, size)) / 2.0 } else { r.l as f32 };
        let base = (r.t + r.b) as f32 / 2.0 + size * 0.36;
        for ch in s.chars() {
            let (m, g) = f.rasterize(ch, size);
            for (i, v) in g.iter().enumerate().filter(|v| *v.1 > 0) {
                let p = (x as i32 + m.xmin + (i % m.width) as i32, base as i32 - m.ymin - m.height as i32 + (i / m.width) as i32);
                if self.all().has(p) { let j = (p.1 * self.w + p.0) as usize; self.px[j] = over(self.px[j], c, a * *v as f32 / 255.0); }
            }
            x += m.advance_width;
        }
    }
}
/// Yuvarlak köşede pikselin ne kadarı içeride kalır (0-1).
fn corner(x: i32, y: i32, w: i32, h: i32, k: f32) -> f32 {
    let k = k.min(w.min(h) as f32 / 2.0); let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
    let (dx, dy) = ((k - fx).max(fx - (w as f32 - k)).max(0.0), (k - fy).max(fy - (h as f32 - k)).max(0.0));
    if dx == 0.0 || dy == 0.0 { 1.0 } else { (k + 0.5 - (dx * dx + dy * dy).sqrt()).clamp(0.0, 1.0) }
}

/// Bilgisayardaki düz bir yazı tipi; bulunamazsa yazısız çalışır.
pub struct Font(Option<fontdue::Font>);
fn width(f: &fontdue::Font, s: &str, size: f32) -> f32 { s.chars().map(|c| f.metrics(c, size).advance_width).sum() }
impl Font {
    pub fn load() -> Font {
        let home = std::env::var("HOME").unwrap_or_default();
        let mut all = vec![];
        for d in ["/usr/share/fonts", "/usr/local/share/fonts", "/run/current-system/sw/share/X11/fonts", &format!("{home}/.local/share/fonts"), &format!("{home}/.fonts")] { walk(d.as_ref(), 0, &mut all); }
        let rank = |p: &std::path::PathBuf| {
            let n = p.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
            ["notosans-regular.ttf", "ubuntusans[wdth,wght].ttf", "ubuntu[wdth,wght].ttf", "ubuntu-r.ttf", "dejavusans.ttf", "liberationsans-regular.ttf", "opensans-regular.ttf", "roboto-regular.ttf", "freesans.ttf"].iter().position(|q| *q == n)
                .unwrap_or(if n.contains("sans") && n.contains("regular") && !n.contains("mono") { 50 } else { 99 })
        };
        all.sort_by_cached_key(|p| (rank(p), p.clone()));
        Font(all.iter().take(5).filter(|p| rank(p) < 99).find_map(|p| fontdue::Font::from_bytes(std::fs::read(p).ok()?, Default::default()).ok()).filter(|f| f.lookup_glyph_index('ş') != 0))
    }
    pub fn found(&self) -> bool { self.0.is_some() }
    pub fn width(&self, s: &str, size: f32) -> f32 { self.0.as_ref().map_or(0.0, |f| width(f, s, size)) }
}
fn walk(d: &std::path::Path, n: u32, o: &mut Vec<std::path::PathBuf>) {
    let Ok(l) = std::fs::read_dir(d) else { return };
    for p in l.flatten().map(|e| e.path()) { if p.is_dir() { if n < 5 { walk(&p, n + 1, o); } } else if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("ttf") || e.eq_ignore_ascii_case("otf")) { o.push(p); } }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn kirpma_ve_png() {
        let b = Buf { w: 5, h: 4, px: (0..20).map(|v| 0xFF000000 | v * 0x010203).collect() };
        let c = b.crop(Rect { l: 1, t: 1, r: 4, b: 3 });
        assert_eq!((c.w, c.h, c.px[0], c.px[5]), (3, 2, b.px[6], b.px[13]));
        let d = Buf::from_png(&c.png()).unwrap(); assert_eq!((d.w, d.h, d.px), (c.w, c.h, c.px));
    }
    #[test] fn kucuk_boylar_cokmez() {
        for w in 1..40 { for h in 1..40 { let mut b = Buf::new(w, h, 0xFFFFFFFF); b.finish(12.0, 0.5); b.round(Rect::new(-3, -3, w, h), 24.0, 0xFF112233, 0.7); b.scaled(330, 7, true); b.scaled(1, 1, true); } }
    }
    #[test] fn secim_ve_itme() {
        let z = Rect::new(0, 0, 100, 100);
        assert_eq!(between((50, 60), (10, 20), z), Rect { l: 10, t: 20, r: 51, b: 61 });
        assert_eq!(between((-5, 90), (300, 200), z), Rect { l: 0, t: 90, r: 100, b: 100 });
        assert!(swiped(100, 330, 2000) && swiped(40, 330, 40) && !swiped(40, 330, 500) && !swiped(-200, 330, 50));
    }
    #[test] fn renk() { assert_eq!(mul(0xFFFFFFFF, 1.0), 0xFFFFFFFF); assert_eq!(mul(0xFFFFFFFF, 0.0), 0); assert_eq!(over(0xFF000000, 0xFFFFFFFF, 1.0), 0xFFFFFFFF); }
}

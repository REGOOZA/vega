//! Masaüstünün kendi pencereleri (xdg-desktop-portal): Wayland'da ekran görüntüsü, her yerde "Farklı kaydet".
use std::{collections::HashMap, path::PathBuf, process::{Command, Stdio}};
use zbus::{blocking::{Connection, Proxy}, zvariant::{OwnedValue, Value}};
type Res<T> = Result<T, Box<dyn std::error::Error>>;
const BUS: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";

/// İsteği yollar, yanıtı bekler. None: kullanıcı vazgeçti.
fn ask(face: &str, method: &str, title: Option<&str>, mut o: HashMap<&str, Value>) -> Res<Option<HashMap<String, OwnedValue>>> {
    let c = Connection::session()?;
    let token = format!("vega{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos());
    let me = c.unique_name().ok_or("ad yok")?.trim_start_matches(':').replace('.', "_");
    let req = Proxy::new(&c, BUS, format!("{PATH}/request/{me}/{token}"), "org.freedesktop.portal.Request")?;
    let mut it = req.receive_signal("Response")?;
    o.insert("handle_token", Value::from(token.clone()));
    let p = Proxy::new(&c, BUS, PATH, face)?;
    match title { Some(t) => p.call_method(method, &("", t, o))?, None => p.call_method(method, &("", o))? };
    let m = it.next().ok_or("yanıt yok")?;
    let (code, r): (u32, HashMap<String, OwnedValue>) = m.body().deserialize()?;
    Ok((code == 0).then_some(r))
}
/// file:///a%20b -> /a b
pub fn from_uri(u: &str) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    let b = u.strip_prefix("file://")?.as_bytes(); let (mut o, mut i) = (vec![], 0);
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() { if let Some(v) = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|s| u8::from_str_radix(s, 16).ok()) { o.push(v); i += 3; continue; } }
        o.push(b[i]); i += 1;
    }
    Some(std::ffi::OsString::from_vec(o).into())
}
/// Wayland'da ekranı masaüstünden ister. Masaüstünün bıraktığı geçici dosya hemen silinir.
pub fn screenshot() -> Res<Option<Vec<u8>>> {
    let Some(r) = ask("org.freedesktop.portal.Screenshot", "Screenshot", None, HashMap::from([("interactive", Value::from(false))]))? else { return Ok(None) };
    let u: String = r.get("uri").ok_or("uri yok")?.try_clone()?.try_into()?;
    let p = from_uri(&u).ok_or("uri dosya değil")?; let b = std::fs::read(&p)?; let _ = std::fs::remove_file(&p);
    Ok(Some(b))
}
/// Kaydedilecek yeri sorar. Portal yoksa zenity ya da kdialog kullanılır.
pub fn save_place(title: &str, name: &str) -> Res<Option<PathBuf>> {
    match ask("org.freedesktop.portal.FileChooser", "SaveFile", Some(title), HashMap::from([("current_name", Value::from(name))])) {
        Ok(None) => return Ok(None),
        Ok(Some(r)) => { let v: Vec<String> = r.get("uris").ok_or("uris yok")?.try_clone()?.try_into()?; return Ok(v.first().and_then(|u| from_uri(u))); }
        Err(e) => eprintln!("vega: portal: {e}"),
    }
    let full = format!("{}/{name}", std::env::var("HOME").unwrap_or_default());
    // Eski zenity üstüne yazmadan önce sorsun diye ek seçenek ister; yenisi kendisi sorar ve o seçeneği tanımaz.
    let zen = |x: &[&str]| Command::new("zenity").args(["--file-selection", "--save", "--title", title, "--filename", &full]).args(x).stderr(Stdio::inherit()).output();
    let o = zen(&["--confirm-overwrite"]).and_then(|o| if matches!(o.status.code(), Some(0 | 1)) { Ok(o) } else { zen(&[]) })
        .or_else(|_| Command::new("kdialog").args(["--title", title, "--getsavefilename", &full]).stderr(Stdio::inherit()).output())?;
    // 1: kullanıcı vazgeçti. Başka bir kod, pencere hiç açılamadı demektir.
    if !matches!(o.status.code(), Some(0 | 1)) { return Err(format!("{}", o.status).into()); }
    let s = String::from_utf8_lossy(&o.stdout).trim_end_matches('\n').to_string();
    Ok((o.status.success() && !s.is_empty()).then(|| s.into()))
}
#[cfg(test)]
mod tests { #[test] fn uri() { assert_eq!(super::from_uri("file:///a%20b/%C5%9F.png").unwrap().to_str(), Some("/a b/ş.png")); assert_eq!(super::from_uri("file:///a%2").unwrap().to_str(), Some("/a%2")); assert!(super::from_uri("http://x").is_none()); } }

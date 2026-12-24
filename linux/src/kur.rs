//! `vega --kur`: menüye ve başlangıca ekler. `vega --kaldir`: hepsini geri alır. Yalnız kullanıcının kendi klasörüne yazar.
use std::{fs, path::{Path, PathBuf}, process::{Command, Stdio}};
use crate::tl;
const KEYS: &str = "org.gnome.settings-daemon.plugins.media-keys";
const SLOT: &str = "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/vega/";

struct Files { exe: PathBuf, icon: PathBuf, menu: PathBuf, auto: PathBuf }
fn files() -> Files {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let dir = |k: &str, d: &str| std::env::var_os(k).map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| home.join(d));
    let (data, conf) = (dir("XDG_DATA_HOME", ".local/share"), dir("XDG_CONFIG_HOME", ".config"));
    Files { exe: home.join(".local/bin/vega"), icon: data.join("icons/hicolor/48x48/apps/vega.png"), menu: data.join("applications/vega.desktop"), auto: conf.join("autostart/vega.desktop") }
}
fn put(p: &Path, b: &[u8]) -> std::io::Result<()> { if let Some(d) = p.parent() { fs::create_dir_all(d)?; } fs::write(p, b) }
fn entry(exe: &Path, arg: &str) -> String { format!("[Desktop Entry]\nType=Application\nName=Vega\nComment=Ekran görüntüsü\nExec=\"{}\" {arg}\nIcon=vega\nTerminal=false\nCategories=Utility;Graphics;\n", exe.display()) }
fn gs(a: &[&str]) -> Option<String> { let o = Command::new("gsettings").args(a).stderr(Stdio::null()).output().ok()?; o.status.success().then(|| String::from_utf8_lossy(&o.stdout).trim().to_string()) }
/// GNOME'un kısayol listesine Vega'yı ekler ya da çıkarır; öteki kısayollara dokunmaz.
pub fn slots(old: &str, add: bool) -> String {
    let mut v: Vec<&str> = old.trim().trim_start_matches("@as").trim().trim_matches(|c| c == '[' || c == ']').split(',').map(|s| s.trim().trim_matches('\'')).filter(|s| !s.is_empty() && *s != SLOT).collect();
    if add { v.push(SLOT); }
    if v.is_empty() { "@as []".into() } else { format!("[{}]", v.iter().map(|s| format!("'{s}'")).collect::<Vec<_>>().join(", ")) }
}
fn gnome(exe: Option<&Path>) -> bool {
    let Some(old) = gs(&["get", KEYS, "custom-keybindings"]) else { return false };
    let s = format!("{KEYS}.custom-keybinding:{SLOT}");
    if let Some(e) = exe {
        for (k, v) in [("name", "Vega".to_string()), ("command", format!("'\"{}\" --cek'", e.display().to_string().replace('\\', "\\\\").replace('\'', "\\'"))), ("binding", "<Super><Shift>s".into())] { if gs(&["set", &s, k, &v]).is_none() { return false; } }
    } else { let _ = gs(&["reset-recursively", &s]); }
    let new = slots(&old, exe.is_some());
    new == old || gs(&["set", KEYS, "custom-keybindings", &new]).is_some()
}
pub fn install(wayland: bool) -> std::io::Result<()> {
    let f = files(); let me = std::env::current_exe()?;
    if fs::canonicalize(&f.exe).ok() != fs::canonicalize(&me).ok() {
        // Çalışan dosyanın üstüne yazılamaz; yanına yazıp yer değiştirilir.
        let t = f.exe.with_extension("yeni"); put(&t, &fs::read(&me)?)?;
        use std::os::unix::fs::PermissionsExt; fs::set_permissions(&t, fs::Permissions::from_mode(0o755))?; fs::rename(&t, &f.exe)?;
    }
    put(&f.icon, include_bytes!("../vega.png"))?; put(&f.menu, entry(&f.exe, "--cek").as_bytes())?; put(&f.auto, entry(&f.exe, "--sessiz").as_bytes())?;
    println!("{}", tl("Vega kuruldu: uygulama menüsünde ve başlangıçta.", "Vega installed: in the app menu and at login."));
    if wayland {
        let g = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().to_lowercase();
        if (g.contains("gnome") || g.contains("unity")) && gnome(Some(&f.exe)) { println!("{}", tl("Kısayol eklendi: Super+Shift+S", "Shortcut added: Super+Shift+S")); }
        else { println!("{}\n  {} --cek", tl("Wayland'da kısayolu sen eklemelisin. Ayarlar > Klavye > Kısayollar bölümünde Super+Shift+S'e şu komutu ver:", "On Wayland you add the shortcut yourself. In Settings > Keyboard > Shortcuts, give Super+Shift+S this command:"), f.exe.display()); }
    }
    let _ = crate::send(b'q'); std::thread::sleep(std::time::Duration::from_millis(300));
    use std::os::unix::process::CommandExt;
    let mut c = Command::new(&f.exe); c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    unsafe { c.pre_exec(|| { libc::setsid(); Ok(()) }); }
    c.spawn()?; Ok(())
}
pub fn remove() {
    let _ = crate::send(b'q'); let f = files();
    for p in [f.exe, f.icon, f.menu, f.auto] { let _ = fs::remove_file(p); }
    if gs(&["get", KEYS, "custom-keybindings"]).is_some_and(|s| s.contains(SLOT)) { gnome(None); }
    println!("{}", tl("Vega kaldırıldı.", "Vega removed."));
}
#[cfg(test)]
mod tests { use super::*; #[test] fn kisayol_listesi() {
    assert_eq!(slots("@as []", true), format!("['{SLOT}']")); let two = slots("['/a/', '/b/']", true);
    assert_eq!(two, format!("['/a/', '/b/', '{SLOT}']")); assert_eq!(slots(&two, true), two); assert_eq!(slots(&two, false), "['/a/', '/b/']"); assert_eq!(slots(&slots("@as []", true), false), "@as []");
} }

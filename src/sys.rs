//! Всё, что зависит от системы. На Windows — настоящее, под Linux — заглушки для проверки.
use crate::model::*;
use std::{collections::HashMap, path::PathBuf, sync::{LazyLock, Mutex, OnceLock}};
pub const WIN: bool = cfg!(windows);
pub const SEP: char = std::path::MAIN_SEPARATOR;

pub fn fake_roots() -> &'static [String] { static R: OnceLock<Vec<String>> = OnceLock::new(); R.get_or_init(|| fakes().into_iter().map(|x| x.1).collect()) }
fn fakes() -> Vec<(String, String)> { if WIN { vec![] } else { std::env::var("XC_DRIVES").unwrap_or("Корень=/".into()).split(';').filter_map(|x| x.split_once('=')).map(|(a, b)| (a.into(), b.into())).collect() } }
pub fn is_system_root(p: &str) -> bool { static R: OnceLock<String> = OnceLock::new(); let r = R.get_or_init(|| if WIN { format!("{}\\", std::env::var("SystemDrive").unwrap_or("C:".into())) } else { fake_roots()[0].clone() }); r.eq_ignore_ascii_case(p) }
fn drive(name: String, path: String, d: Disk, total: u64, free: u64, fs: String) -> Item {
    let sysd = is_system_root(&path); let (kind, typ) = match d { _ if sysd => (Kind::SysDrive, tr!("Локальный диск", "Local disk")), Disk::Removable => (Kind::Usb, tr!("Съёмный диск", "Removable drive")), Disk::Cd => (Kind::Cd, tr!("Оптический диск", "Optical drive")), Disk::Net => (Kind::NetDrive, tr!("Сетевой диск", "Network drive")), _ => (Kind::Drive, tr!("Локальный диск", "Local disk")) };
    Item { name, path, dir: true, kind, disk: Some(d), total, free, fs, typ: typ.into(), ..Default::default() }
}
pub fn drives() -> Vec<Item> {
    #[cfg(windows)] { crate::win::drives().into_iter().map(|(root, d, label, total, free, fs)| { let l = root.trim_end_matches('\\').to_string(); let mut i = drive(String::new(), root, d, total, free, fs); i.name = format!("{} ({l})", if label.is_empty() { &i.typ } else { &label }); i }).collect() }
    #[cfg(not(windows))] { fakes().into_iter().enumerate().map(|(k, (l, r))| { let t = 447u64 << 30 >> (k / 2); drive(format!("{l} ({}:)", (b'C' + k as u8) as char), r, if k == 2 { Disk::Removable } else { Disk::Fixed }, t, t / (k as u64 * 5 + 3), if k == 2 { "FAT32" } else { "NTFS" }.into()) }).collect() }
}
/// Меняется, когда вставили или вынули диск. Жёсткие диски не трогает, чтобы не будить спящие.
pub fn drive_signature() -> String { #[cfg(windows)] { crate::win::drive_signature() } #[cfg(not(windows))] { "x".into() } }
pub fn space(p: &str) -> (u64, u64) { #[cfg(windows)] { crate::win::space(p) } #[cfg(not(windows))] { let _ = p; drives().iter().find(|d| d.path == p).map(|d| (d.total, d.free)).unwrap_or((1 << 40, 1 << 39)) } }
pub fn is_fixed(p: &str) -> bool { #[cfg(windows)] { crate::win::is_fixed(p) } #[cfg(not(windows))] { let _ = p; true } }

pub fn known(id: &str) -> Option<String> {
    static C: LazyLock<Mutex<HashMap<String, Option<String>>>> = LazyLock::new(Default::default); if let Some(v) = C.lock().unwrap().get(id) { return v.clone(); }
    #[cfg(windows)] let v = crate::win::known(id);
    #[cfg(not(windows))] let v = { let h = std::env::var("XC_HOME").or_else(|_| std::env::var("HOME")).unwrap_or("/".into()); match id { "desktop" => Some("Desktop"), "downloads" => Some("Downloads"), "documents" => Some("Documents"), "videos" => Some("Videos"), "pictures" => Some("Pictures"), "music" => Some("Music"), _ => None }.map(|n| join(&h, n)) };
    C.lock().unwrap().insert(id.into(), v.clone()); v
}
pub fn protected() -> &'static [String] {
    static P: OnceLock<Vec<String>> = OnceLock::new();
    P.get_or_init(|| {
        let mut l: Vec<String> = ["desktop", "downloads", "documents", "videos", "pictures", "music"].iter().filter_map(|k| known(k)).collect(); let v = |k: &str| std::env::var(k).ok();
        if WIN { for k in ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432", "ProgramData", "APPDATA", "LOCALAPPDATA", "USERPROFILE", "SystemRoot"] { l.extend(v(k)); } if let Some(u) = v("USERPROFILE").and_then(|u| parent_of(&u)) { l.push(u); } if let Some(w) = v("SystemRoot") { for x in ["System32", "SysWOW64", "WinSxS", "Boot", "Fonts"] { l.push(join(&w, x)); } } } l
    })
}
pub fn type_name(ext: &str) -> String {
    static C: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(Default::default); if let Some(v) = C.lock().unwrap().get(&format!("{}{ext}", crate::settings::en())) { return v.clone(); }
    #[cfg(windows)] let t = crate::win::type_name(ext); #[cfg(not(windows))] let t = String::new();
    let t = if !t.is_empty() { t } else if ext.is_empty() { tr!("Файл", "File").into() } else { tf!("Файл «{}»", "{} file", ext.trim_start_matches('.').to_uppercase()) }; C.lock().unwrap().insert(ext.into(), t.clone()); t
}
pub fn expand_env(s: &str) -> String { let mut o = String::new(); let mut r = s; while let Some(a) = r.find('%') { let Some(b) = r[a + 1..].find('%') else { break }; o.push_str(&r[..a]); let k = &r[a + 1..a + 1 + b]; match std::env::var(k) { Ok(v) if !k.is_empty() => o.push_str(&v), _ => { o.push('%'); o.push_str(k); o.push('%'); } } r = &r[a + b + 2..]; } o + r }
pub fn is_hidden(name: &str, m: &std::fs::Metadata) -> bool { #[cfg(windows)] { use std::os::windows::fs::MetadataExt; let _ = name; m.file_attributes() & 6 != 0 } #[cfg(not(windows))] { let _ = m; name.starts_with('.') } }
pub fn is_link(e: &std::fs::DirEntry) -> bool { #[cfg(windows)] { use std::os::windows::fs::MetadataExt; e.metadata().map(|m| m.file_attributes() & 0x400 != 0).unwrap_or(true) } #[cfg(not(windows))] { e.file_type().map(|t| t.is_symlink()).unwrap_or(true) } }
/// Пути длиннее 260 знаков Windows принимает только с особой приставкой.
pub fn long(p: &str) -> PathBuf { if WIN && p.len() > 240 && !p.starts_with(r"\\?\") { PathBuf::from(match p.strip_prefix(r"\\") { Some(r) => format!(r"\\?\UNC\{r}"), None => format!(r"\\?\{p}") }) } else { PathBuf::from(p) } }
fn vitem(name: String, path: String, comp: bool) -> Item { Item { name, path, dir: true, virt: comp, kind: if comp { Kind::Pc } else { Kind::Folder }, typ: if comp { tr!("Компьютер", "Computer") } else { tr!("Общая папка", "Shared folder") }.into(), ..Default::default() } }
pub fn computers() -> Vec<Item> { #[cfg(windows)] let l = crate::win::computers(); #[cfg(not(windows))] let l = vec![("NAS".to_string(), r"\\NAS".to_string())]; l.into_iter().map(|(n, p)| vitem(n, p, true)).collect() }
pub fn shares(s: &str) -> Result<Vec<Item>, String> { #[cfg(windows)] let l = crate::win::shares(s)?; #[cfg(not(windows))] let l = vec![tr!("Общая", "Shared").to_string()]; Ok(l.into_iter().map(|n| { let p = format!("{s}\\{n}"); vitem(n, p, false) }).collect()) }
pub fn open_default(p: &str) -> Option<String> { #[cfg(windows)] { crate::win::open(p) } #[cfg(not(windows))] { let _ = p; Some(tr!("Открытие внешней программой работает только в Windows.", "Opening in an external program only works on Windows.").into()) } }

/// Шрифты, установленные в системе.
pub fn font_list() -> &'static [String] {
    static L: OnceLock<Vec<String>> = OnceLock::new();
    L.get_or_init(|| { #[cfg(windows)] let mut l = crate::win::font_list(); #[cfg(not(windows))] let mut l: Vec<String> = std::process::Command::new("fc-list").args([":", "family"]).output().map(|o| String::from_utf8_lossy(&o.stdout).lines().map(|l| l.split(',').next().unwrap_or("").to_string()).collect()).unwrap_or_default(); l.retain(|x| !x.is_empty()); l.sort_by_key(|x| x.to_lowercase()); l.dedup(); l })
}
/// Файл шрифта и номер начертания в нём.
pub fn font_data(name: &str, bold: bool) -> Option<(Vec<u8>, u32)> {
    #[cfg(windows)] return crate::win::font_data(name, bold);
    #[cfg(not(windows))] { let o = std::process::Command::new("fc-match").args(["-f", "%{file}|%{index}", &format!("{name}:style={}", if bold { "Bold" } else { "Regular" })]).output().ok()?; let t = String::from_utf8_lossy(&o.stdout).into_owned(); let (f, i) = t.split_once('|')?; Some((std::fs::read(f).ok()?, i.parse::<u32>().unwrap_or(0) & 0xFFFF)) }
}

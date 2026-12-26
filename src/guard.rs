//! Единственное место, где решается, что можно копировать, переносить, удалять и куда.
//! Через него проходят перетаскивание, буфер обмена, F5/F6, архиватор, удаление и переименование.
use crate::{model::{name_of, parent_of}, sys};
use std::path::{Component, Path, PathBuf};

fn low(s: &str) -> String { if sys::WIN { s.to_lowercase() } else { s.into() } }
pub fn norm(p: &str) -> String {
    if p.trim().is_empty() { return p.into(); } let mut p = if sys::WIN { p.replace('/', "\\") } else { p.to_string() };
    if let Some(r) = p.strip_prefix(r"\\?\UNC\") { p = format!(r"\\{r}"); } else if let Some(r) = p.strip_prefix(r"\\?\") { p = r.into(); }
    if is_server(&p) { return p.trim_end_matches('\\').into(); } if p.starts_with(r"\\") { return p.trim_end_matches('\\').into(); }
    let mut o = PathBuf::new(); for c in Path::new(&p).components() { match c { Component::ParentDir => { o.pop(); } Component::CurDir => {} c => o.push(c) } } let s = o.to_string_lossy().into_owned();
    if s.len() == 2 && s.ends_with(':') { return s + "\\"; } if is_root(&s) { s } else { s.trim_end_matches(['\\', '/']).into() }
}
/// \\server — компьютер в сети, внутри у него только общие папки.
pub fn is_server(p: &str) -> bool { p.starts_with(r"\\") && p.len() > 2 && !p[2..].starts_with(['?', '.']) && !p[2..].trim_end_matches('\\').contains('\\') }
/// Корень диска (C:\) или общей папки (\\server\share).
pub fn is_root(p: &str) -> bool {
    if p.is_empty() { return false; } if p.starts_with(r"\\") { return p.split('\\').filter(|x| !x.is_empty()).count() <= 2; }
    let b = p.as_bytes(); if (b.len() == 2 || b.len() == 3) && b[1] == b':' && b[0].is_ascii_alphabetic() { return b.len() == 2 || b[2] == b'\\' || b[2] == b'/'; }
    !sys::WIN && (p == "/" || sys::fake_roots().iter().any(|r| r == p.trim_end_matches('/')))
}
pub fn same(a: &str, b: &str) -> bool { low(&norm(a)) == low(&norm(b)) }
pub fn inside(child: &str, parent: &str) -> bool { let (c, p) = (low(&norm(child)), low(&norm(parent))); c == p || c.starts_with(&if p.ends_with(sys::SEP) { p } else { format!("{p}{}", sys::SEP) }) }
const ROOT_NAMES: &[&str] = &["$recycle.bin", "system volume information", "recovery", "boot", "efi", "bootmgr", "bootnxt", "pagefile.sys", "swapfile.sys", "hiberfil.sys", "documents and settings", "config.msi"];

/// None — можно; иначе причина, почему нельзя.
pub fn can_take(src: &str, changes: bool) -> Option<String> { can_take_with(src, changes, sys::protected()) }
pub fn can_take_with(src: &str, changes: bool, prot: &[String]) -> Option<String> {
    if src.trim().is_empty() { return Some(tr!("Этот пункт — не файл и не папка.", "This item is not a file or folder.").into()); }
    let p = norm(src); if is_root(src) || is_root(&p) || is_server(src) { return Some(tf!("«{p}» — это диск целиком. Диски нельзя копировать, перемещать, упаковывать и удалять.", "“{p}” is a whole drive. Drives can't be copied, moved, archived or deleted.")); } if !changes { return None; }
    if parent_of(&p).is_some_and(|d| is_root(&d)) && ROOT_NAMES.contains(&name_of(&p).to_lowercase().as_str()) { return Some(tf!("«{}» — часть Windows. Её нельзя перемещать, переименовывать и удалять.", "“{}” is part of Windows. It can't be moved, renamed or deleted.", name_of(&p))); }
    if prot.iter().any(|s| inside(s, &p)) { return Some(tf!("«{}» — системная папка. Её нельзя перемещать, переименовывать и удалять.", "“{}” is a system folder. It can't be moved, renamed or deleted.", name_of(&p))); } None
}
/// Можно ли положить src в папку dest. None — можно.
pub fn check(src: &[String], dest: &str, mv: bool) -> Option<String> {
    if src.is_empty() { return Some(tr!("Нечего переносить.", "Nothing to transfer.").into()); } if dest.trim().is_empty() { return Some(tr!("Сюда нельзя положить файлы.", "You can't put files here.").into()); } if is_server(dest) { return Some(tr!("Файлы можно положить только в общую папку, а не в сам компьютер.", "Files can only be put in a shared folder, not in the computer itself.").into()); }
    for s in src {
        if let Some(w) = can_take(s, mv) { return Some(w); } if inside(dest, s) && !Path::new(s).is_file() { return Some(tf!("Нельзя положить папку «{}» в саму себя.", "The folder “{}” can't be put inside itself.", name_of(s))); }
        if mv && same_folder(s, dest) { return Some(tr!("Файлы уже лежат в этой папке.", "The files are already in this folder.").into()); }
    } None
}
pub fn same_folder(src: &str, dest: &str) -> bool { parent_of(&norm(src)).is_some_and(|d| same(&d, dest)) }
pub fn bad_name(n: &str) -> Option<String> {
    if n.trim().is_empty() { return Some(tr!("Введите имя.", "Enter a name.").into()); } if n.chars().any(|c| "\\/:*?\"<>|".contains(c) || (c as u32) < 32) { return Some(tr!("В имени нельзя использовать \\ / : * ? \" < > |", "A name can't contain \\ / : * ? \" < > |").into()); } if n.ends_with(['.', ' ']) { return Some(tr!("Имя не может заканчиваться точкой или пробелом.", "A name can't end with a period or a space.").into()); }
    let b = n.split('.').next().unwrap().to_uppercase(); if matches!(b.as_str(), "CON" | "PRN" | "AUX" | "NUL") || b.len() == 4 && (b.starts_with("COM") || b.starts_with("LPT")) && b.as_bytes()[3].is_ascii_digit() { return Some(tf!("Имя «{n}» зарезервировано Windows.", "The name “{n}” is reserved by Windows.")); } None
}
pub fn free_name(dir: &str, name: &str, is_dir: bool) -> String {
    let p = crate::model::join(dir, name); if !Path::new(&p).exists() { return p; } let (stem, ext) = if is_dir { (name, "") } else { name.rfind('.').filter(|i| *i > 0).map(|i| name.split_at(i)).unwrap_or((name, "")) };
    (2..).map(|i| crate::model::join(dir, &format!("{stem} ({i}){ext}"))).find(|p| !Path::new(p).exists()).unwrap()
}

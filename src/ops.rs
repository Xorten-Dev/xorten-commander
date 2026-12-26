//! Копирование, перенос, удаление, корзина и отмена. На Windows работу делает сама система: её окно прогресса, вопросы о замене, запрос прав.
use crate::{guard, model::*, sys};
use std::{fs, path::Path, sync::Mutex};
#[derive(Default, Debug)]
pub struct Res { pub ok: bool, pub aborted: bool, pub err: Option<String>, pub done: Vec<(String, String)> }
fn refuse(w: String) -> Res { Res { aborted: true, err: Some(w), ..Default::default() } }
fn ex(p: &str) -> bool { fs::symlink_metadata(sys::long(p)).is_ok() }

pub fn transfer(src: &[String], dest: &str, mv: bool) -> Res {
    if let Some(w) = guard::check(src, dest, mv) { return refuse(w); }      // последняя проверка — прямо перед действием
    let plan: Vec<(String, String, bool)> = src.iter().map(|s| { let s = guard::norm(s); let n = name_of(&s); let to = if guard::same_folder(&s, dest) { copy_name(dest, &n, Path::new(&s).is_dir()) } else { join(dest, &n) }; let e = ex(&to); (s, to, e) }).collect();
    let (mut err, mut aborted) = (None, false);
    if sys::WIN && !plan.iter().any(|p| p.0.encode_utf16().count() > 250 || p.1.encode_utf16().count() > 250) { #[cfg(windows)] { (err, aborted) = crate::win::file_op(if mv { 1 } else { 2 }, plan.iter().map(|p| p.0.as_str()), Some(plan.iter().map(|p| p.1.as_str()).collect()), 0x40 | 1 | 0x200); } }
    else { for (a, b, _) in &plan { if let Err(e) = managed(a, b, mv) { err = Some(io_ru(&e)); break; } } }
    let done = plan.into_iter().filter(|(a, b, e)| !e && ex(b) && (!mv || !ex(a))).map(|(a, b, _)| (a, b)).collect(); Res { ok: err.is_none() && !aborted, aborted, err, done }
}
fn copy_name(dir: &str, n: &str, is_dir: bool) -> String { let (s, e) = if is_dir { (n, "") } else { n.rfind('.').filter(|i| *i > 0).map(|i| n.split_at(i)).unwrap_or((n, "")) }; guard::free_name(dir, &tf!("{s} — копия{e}", "{s} - copy{e}"), is_dir) }
fn managed(a: &str, b: &str, mv: bool) -> std::io::Result<()> {
    let (la, lb) = (sys::long(a), sys::long(b)); let m = fs::symlink_metadata(&la)?;
    if !m.is_dir() { if ex(b) { return Err(std::io::Error::other(tf!("«{}» уже есть в этой папке.", "“{}” already exists in this folder.", name_of(b)))); } if mv && fs::rename(&la, &lb).is_ok() { return Ok(()); } fs::copy(&la, &lb)?; if mv { fs::remove_file(&la)?; } return Ok(()); }
    if mv && !ex(b) && fs::rename(&la, &lb).is_ok() { return Ok(()); } fs::create_dir_all(&lb)?; for e in fs::read_dir(&la)? { let n = e?.file_name().to_string_lossy().into_owned(); managed(&join(a, &n), &join(b, &n), mv)?; } if mv { fs::remove_dir(&la)?; } Ok(())
}
pub fn delete(src: &[String], forever: bool) -> Res {
    for s in src { if let Some(w) = guard::can_take(s, true) { return refuse(w); } }
    let long = src.iter().any(|s| s.encode_utf16().count() >= 259);
    #[cfg(windows)] if !long { let (err, aborted) = crate::win::file_op(3, src.iter().map(|s| s.as_str()), None, 0x10 | if forever { 0 } else { 0x40 | 0x4000 }); return Res { ok: err.is_none() && !aborted, aborted, err, done: vec![] }; }
    if sys::WIN && long && !forever { return refuse(tr!("Путь слишком длинный для корзины. Можно удалить навсегда: Shift+Del.", "The path is too long for the Recycle Bin. You can delete permanently: Shift+Del.").into()); }
    for s in src { let p = sys::long(s); let r = match fs::symlink_metadata(&p) { Ok(m) if m.is_dir() => fs::remove_dir_all(&p), Ok(_) => fs::remove_file(&p), Err(e) => Err(e) }; if let Err(e) = r { return Res { err: Some(io_ru(&e)), ..Default::default() }; } } Res { ok: true, ..Default::default() }
}
pub fn rename(path: &str, name: &str) -> Result<String, String> {
    if let Some(w) = guard::can_take(path, true) { return Err(w); } if let Some(w) = guard::bad_name(name) { return Err(w); } let to = join(&parent_of(path).ok_or(tr!("Нет папки", "No folder"))?, name); if to == path { return Ok(to); }
    let case = sys::WIN && to.to_lowercase() == path.to_lowercase(); if !case && ex(&to) { return Err(tf!("«{name}» уже есть в этой папке.", "“{name}” already exists in this folder.")); }
    if case { let tmp = format!("{path}~xc{}", std::process::id()); fs::rename(sys::long(path), sys::long(&tmp)).map_err(|e| io_ru(&e))?; if let Err(e) = fs::rename(sys::long(&tmp), sys::long(&to)) { let _ = fs::rename(sys::long(&tmp), sys::long(path)); return Err(io_ru(&e)); } } else { fs::rename(sys::long(path), sys::long(&to)).map_err(|e| io_ru(&e))?; } Ok(to)
}
static UNDO: Mutex<Vec<(String, Vec<(String, String)>)>> = Mutex::new(vec![]);
pub fn push_undo(t: String, m: Vec<(String, String)>) { if !m.is_empty() { UNDO.lock().unwrap().push((t, m)); } }
pub fn can_undo() -> bool { !UNDO.lock().unwrap().is_empty() }
pub fn undo() -> String {
    let Some((t, m)) = UNDO.lock().unwrap().pop() else { return tr!("Отменять нечего", "Nothing to undo").into() }; let n = m.len(); let (mut ok, mut err) = (0, String::new());
    for (from, to) in m { if ex(&from) { err = tf!("«{}» уже есть на прежнем месте", "“{}” already exists in the original place", name_of(&from)); continue; } if fs::rename(sys::long(&to), sys::long(&from)).is_ok() { ok += 1; continue; } let r = transfer(&[to], &parent_of(&from).unwrap_or_default(), true); if r.ok { ok += 1; } else { err = r.err.unwrap_or_default(); } }
    if ok == n { let _ = t; String::new() } else { tf!("Отменено {ok} из {n}. {err}", "Undone {ok} of {n}. {err}") }
}
// ---------- корзина ----------
fn bins() -> Vec<String> { #[cfg(windows)] { crate::win::bins() } #[cfg(not(windows))] { std::env::var("XC_BIN").into_iter().collect() } }
pub fn bin_parse(b: &[u8]) -> Option<(String, i64, i64)> {
    if b.len() < 26 { return None; } let q = |i: usize| i64::from_le_bytes(b[i..i + 8].try_into().unwrap()); let v2 = q(0) >= 2; let (a, z) = if v2 { (28.min(b.len()), (28 + i32::from_le_bytes(b[24..28].try_into().ok()?).clamp(0, 40000) as usize * 2).min(b.len())) } else { (24, 544.min(b.len())) };
    let w: Vec<u16> = b[a..z].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect(); Some((String::from_utf16_lossy(&w), q(8), q(16) / 10_000_000 - 11_644_473_600))
}
pub fn bin_list() -> Vec<Item> {
    let mut l = vec![]; for d in bins() { for e in fs::read_dir(&d).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().into_owned(); let Some(rest) = n.strip_prefix("$I") else { continue }; let r = join(&d, &format!("$R{rest}")); if !ex(&r) { continue; } let Some((orig, size, t)) = fs::read(e.path()).ok().and_then(|b| bin_parse(&b)) else { continue };
        let k = orig.rfind(['\\', '/']).unwrap_or(0); let mut i = Item::new(orig[k + 1..].into(), r.clone(), Path::new(&r).is_dir(), size, t, false); i.size = size; i.note = orig[..k].into(); i.bin = Some(e.path().to_string_lossy().into_owned()); l.push(i);
    } } l
}
pub fn bin_restore(i: &Item) -> Result<String, String> { let mut d = i.note.clone(); if d.ends_with(':') { d.push('\\'); } let r = (|| { fs::create_dir_all(&d)?; let to = guard::free_name(&d, &i.name, i.dir); if fs::rename(&i.path, &to).is_err() { managed(&i.path, &to, true)?; } let _ = fs::remove_file(i.bin.as_ref().unwrap()); Ok(to) })(); r.map_err(|e: std::io::Error| io_ru(&e)) }
pub fn bin_purge(i: &Item) -> Result<(), String> { let p = Path::new(&i.path); (if i.dir { fs::remove_dir_all(p) } else { let _ = fs::metadata(p).map(|m| { let mut x = m.permissions(); #[allow(clippy::permissions_set_readonly_false)] x.set_readonly(false); fs::set_permissions(p, x) }); fs::remove_file(p) }).and_then(|_| fs::remove_file(i.bin.as_ref().unwrap())).map_err(|e| io_ru(&e)) }
pub fn bin_empty() { #[cfg(windows)] crate::win::empty_bin(); #[cfg(not(windows))] for i in bin_list() { let _ = bin_purge(&i); } }

//! Поиск по имени и по содержимому.
use crate::{docs, model::*, sys};
use encoding_rs::*;
use regex::{Regex, RegexBuilder};
use std::{fs::File, io::Read, sync::{Arc, Mutex, atomic::{AtomicBool, AtomicU64, Ordering::Relaxed}, mpsc::sync_channel}};
#[derive(Clone, Debug)]
pub struct Query { pub roots: Vec<String>, pub name: String, pub text: String, pub sub: bool, pub case: bool, pub regex: bool, pub docs: bool, pub folders: bool, pub hidden: bool, pub min: i64, pub max: i64, pub after: i64, pub before: i64 }
impl Default for Query { fn default() -> Self { Query { roots: vec![], name: String::new(), text: String::new(), sub: true, case: false, regex: false, docs: true, folders: true, hidden: true, min: -1, max: -1, after: i64::MIN, before: i64::MAX } } }
#[derive(Default)] pub struct Live { pub found: Mutex<Vec<Item>>, pub seen: AtomicU64, pub place: Mutex<String>, pub stop: AtomicBool }
fn rx(p: &str, case: bool) -> Result<Regex, String> { RegexBuilder::new(p).case_insensitive(!case).build().map_err(|_| tr!("ошибка в регулярном выражении", "error in the regular expression").into()) }
/// «*.txt; отчёт» — маски через «;». Без * и ? ищется часть имени.
pub fn names(q: &Query) -> Result<Vec<Regex>, String> { if q.name.trim().is_empty() { return Ok(vec![]); } if q.regex { return Ok(vec![rx(&q.name, q.case)?]); } q.name.split(';').map(str::trim).filter(|p| !p.is_empty()).map(|p| if p.contains(['*', '?']) { let p = p.strip_suffix(".*").map(|x| format!("{x}*")).unwrap_or(p.into()); rx(&format!("(?s)^{}$", regex::escape(&p).replace(r"\*", ".*").replace(r"\?", ".")), q.case) } else { rx(&regex::escape(p), q.case) }).collect() }
pub fn hit(n: &[Regex], s: &str) -> bool { n.is_empty() || n.iter().any(|r| r.is_match(s)) }

pub fn run(q: &Query, live: &Arc<Live>) -> Result<(), String> {
    let nm = names(q)?; let content = !q.text.is_empty(); let tr = if content { Some(rx(&if q.regex { q.text.clone() } else { regex::escape(&q.text) }, q.case)?) } else { None };
    std::thread::scope(|s| {
        let (tx, rcv) = sync_channel::<Item>(2000); let rcv = Arc::new(Mutex::new(rcv)); if content { for _ in 0..(std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2) / 2).clamp(1, 4) { let (rcv, tr, live) = (rcv.clone(), tr.clone().unwrap(), live.clone()); s.spawn(move || loop { let Ok(i) = ({ let g = rcv.lock().unwrap(); g.recv() }) else { break }; if live.stop.load(Relaxed) { continue; } if contains(&i.path, &i.ext, q.docs, &tr, &live.stop) { live.found.lock().unwrap().push(i); } }); } }
        drop(rcv); let mut dirs: Vec<String> = q.roots.iter().rev().cloned().collect();
        while let Some(d) = dirs.pop() {
            if live.stop.load(Relaxed) { break; } *live.place.lock().unwrap() = d.clone(); let Ok(rd) = std::fs::read_dir(sys::long(&d)) else { continue }; let mut subs = vec![];
            for e in rd.flatten() {
                if live.stop.load(Relaxed) { break; } live.seen.fetch_add(1, Relaxed); let n = e.file_name().to_string_lossy().into_owned(); let Ok(m) = e.metadata() else { continue }; let hid = sys::is_hidden(&n, &m); if hid && !q.hidden { continue; } let dir = m.is_dir(); let p = join(&d, &n); if dir && q.sub && !sys::is_link(&e) { subs.push(p.clone()); }
                if dir && (!q.folders || content || q.min >= 0 || q.max >= 0) || !hit(&nm, &n) { continue; } let (sz, t) = (m.len() as i64, mtime(&m)); if !dir && (q.min >= 0 && sz < q.min || q.max >= 0 && sz > q.max) || t < q.after || t >= q.before { continue; } let mut i = Item::new(n, p, dir, sz, t, hid); i.note = d.clone(); if content { let _ = tx.send(i); } else { live.found.lock().unwrap().push(i); }
            } subs.reverse(); dirs.extend(subs);
        } *live.place.lock().unwrap() = if content { tr!("проверяю содержимое…", "checking contents…").into() } else { String::new() }; drop(tx);
    }); Ok(())
}
fn contains(p: &str, ext: &str, in_docs: bool, r: &Regex, stop: &AtomicBool) -> bool {
    if in_docs && (matches!(ext, ".pdf" | ".xlsx" | ".xlsm" | ".pptx" | ".ods" | ".odp") || docs::is_doc(p)) { return std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| docs::texts(p, &mut |t| !stop.load(Relaxed) && r.is_match(t)))).unwrap_or(false); } if is_media(ext) || kind_of(ext) == Kind::Archive { return false; }
    let Ok(mut f) = File::open(sys::long(p)) else { return false }; let mut head = vec![0u8; 1 << 16]; let mut n = 0; while n < head.len() { match f.read(&mut head[n..]) { Ok(0) | Err(_) => break, Ok(k) => n += k } } if n == 0 { return false; } let h = &head[..n];
    let e = docs::detect(h); let mut tries: Vec<&'static Encoding> = if e == WINDOWS_1251 || e == IBM866 { vec![WINDOWS_1251, IBM866] } else { vec![e] }; if e != UTF_16LE && e != UTF_16BE && h.contains(&0) { tries.push(UTF_16LE); }    // строки внутри программ
    for e in tries {
        let mut d = e.new_decoder(); let mut txt = String::new(); let mut buf = vec![0u8; 1 << 17]; let mut chunk = h.to_vec(); let mut f = match File::open(sys::long(p)) { Ok(f) => f, _ => return false }; use std::io::Seek; if f.seek(std::io::SeekFrom::Start(n as u64)).is_err() { return false; }
        loop { if stop.load(Relaxed) { return false; } let last = chunk.is_empty(); txt.reserve(d.max_utf8_buffer_length(chunk.len()).unwrap_or(chunk.len() * 3)); let _ = d.decode_to_string(&chunk, &mut txt, last); if r.is_match(&txt) { return true; } if last { break; } let mut k = txt.len().saturating_sub(4000); while !txt.is_char_boundary(k) { k += 1; } txt.drain(..k); match f.read(&mut buf) { Ok(k) => { chunk.clear(); chunk.extend_from_slice(&buf[..k]); } Err(_) => break } }
    } false
}

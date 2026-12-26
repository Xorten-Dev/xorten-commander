//! Свой архиватор: читает zip, 7z, rar, tar, gz, bz2, xz; создаёт zip, 7z и tar.gz.
use crate::{docs::decode_name, guard, model::*, sys};
use std::{collections::HashMap, fmt, fs::{self, File}, io::{self, BufReader, BufWriter, Read, Write}, sync::{Arc, LazyLock, Mutex, atomic::{AtomicBool, AtomicU64, Ordering::Relaxed}}};
#[derive(Debug, Clone, PartialEq)]
pub enum Err { Password(bool), Cancel, Msg(String) }
impl fmt::Display for Err { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { match self { Err::Password(_) => f.write_str(tr!("Архив защищён паролем", "The archive is password-protected")), Err::Cancel => f.write_str(tr!("Отменено", "Canceled")), Err::Msg(m) => f.write_str(m) } } }
impl From<io::Error> for Err { fn from(e: io::Error) -> Self { if e.to_string() == "XC-CANCEL" { Err::Cancel } else { Err::Msg(io_ru(&e)) } } }
type R<T> = Result<T, Err>;
#[derive(Clone, Debug)]
pub struct Entry { pub key: String, pub dir: bool, pub size: i64, pub time: i64 }
/// Ход работы: доля в миллионных и просьба остановиться.
#[derive(Default)] pub struct Prog { pub v: AtomicU64, pub stop: AtomicBool }
static PW: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(Default::default);
static IDX: LazyLock<Mutex<HashMap<String, (u64, i64, Arc<Vec<Entry>>)>>> = LazyLock::new(Default::default);
pub fn set_password(p: &str, w: &str) { PW.lock().unwrap().insert(p.into(), w.into()); IDX.lock().unwrap().remove(p); }
fn pw(p: &str) -> Option<String> { PW.lock().unwrap().get(p).cloned() }
fn clean(k: &str) -> String { k.replace('\\', "/").trim_matches('/').trim_start_matches("./").trim_matches('/').to_string() }
fn need(p: &str) -> Err { Err::Password(pw(p).is_some()) }
fn broken(_: impl fmt::Display) -> Err { Err::Msg(tr!("Архив повреждён или имеет неизвестный формат.", "The archive is damaged or has an unknown format.").into()) }

enum T { Zip, Seven, Rar, Tar(u8), Gz }
fn typ(p: &str) -> R<T> {
    let mut h = [0u8; 8]; let n = File::open(sys::long(p))?.read(&mut h)?; let h = &h[..n]; let l = p.to_lowercase(); let tar = l.contains(".tar.") || l.ends_with(".tgz") || l.ends_with(".tbz2") || l.ends_with(".txz");
    Ok(if h.starts_with(b"PK") { T::Zip } else if h.starts_with(b"7z\xBC\xAF") { T::Seven } else if h.starts_with(b"Rar!") { T::Rar } else if h.starts_with(&[0x1f, 0x8b]) { if tar { T::Tar(1) } else { T::Gz } } else if h.starts_with(b"BZh") { T::Tar(2) } else if h.starts_with(&[0xfd, b'7', b'z', b'X', b'Z']) { T::Tar(3) } else if l.ends_with(".tar") { T::Tar(0) } else { return Err(broken("")) })
}
fn zip_err(p: &str, e: zip::result::ZipError) -> Err { use zip::result::ZipError as Z; match e { Z::InvalidPassword => need(p), Z::UnsupportedArchive(m) if m.to_string().to_lowercase().contains("password") => need(p), Z::Io(e) => e.into(), e => broken(e) } }
fn seven_err(p: &str, e: sevenz_rust2::Error) -> Err { use sevenz_rust2::Error as S; match e { S::PasswordRequired | S::MaybeBadPassword(_) => need(p), S::Io(e, _) if e.to_string() == "XC-CANCEL" => Err::Cancel, S::ChecksumVerificationFailed | S::Io(..) | S::BadTerminatedHeader(_) | S::NextHeaderCrcMismatch if pw(p).is_some() => Err::Password(true), S::Other(m) if m.contains("XC-CANCEL") => Err::Cancel, e => broken(e) } }
fn dos_time(y: i32, mo: u32, d: u32, h: u32, m: u32, s: u32) -> i64 { use chrono::TimeZone; chrono::Local.with_ymd_and_hms(y, mo.max(1), d.max(1), h, m, s.min(59)).earliest().map(|d| d.timestamp()).unwrap_or(0) }
type Each<'a> = &'a mut dyn FnMut(&Entry, &mut dyn Read) -> R<()>;

/// Обходит архив один раз; содержимое читается по порядку, поэтому сплошные архивы распаковываются быстро.
fn walk(p: &str, data: bool, want: &dyn Fn(&str) -> bool, each: Each) -> R<()> {
    let none = &mut io::empty();
    match typ(p)? {
        T::Zip => {
            let mut z = zip::ZipArchive::new(BufReader::with_capacity(1 << 17, File::open(sys::long(p))?)).map_err(|e| zip_err(p, e))?; let w = pw(p);
            for i in 0..z.len() {
                let e = { let f = z.by_index_raw(i).map_err(|e| zip_err(p, e))?; let k = clean(&decode_name(f.name_raw())); if k.is_empty() || f.is_symlink() { continue; } let t = f.last_modified().map(|t| dos_time(t.year() as i32, t.month() as u32, t.day() as u32, t.hour() as u32, t.minute() as u32, t.second() as u32)).unwrap_or(0); (Entry { key: k, dir: f.is_dir() || f.name_raw().ends_with(b"/"), size: f.size() as i64, time: t }, f.encrypted()) };
                if !data || e.0.dir { each(&e.0, none)?; continue; } if !want(&e.0.key) { continue; }
                if e.1 { let Some(w) = &w else { return Err(need(p)) }; let mut f = z.by_index_decrypt(i, w.as_bytes()).map_err(|e| zip_err(p, e))?; let r = each(&e.0, &mut f); if let Err(Err::Msg(_)) = r { return Err(Err::Password(true)); } r?; } else { let mut f = z.by_index(i).map_err(|e| zip_err(p, e))?; each(&e.0, &mut f)?; }
            }
        }
        T::Seven => {
            let w = sevenz_rust2::Password::from(pw(p).unwrap_or_default().as_str()); let conv = |e: &sevenz_rust2::ArchiveEntry| Entry { key: clean(&e.name), dir: e.is_directory, size: e.size as i64, time: if e.has_last_modified_date { unix(e.last_modified_date.into()) } else { 0 } };
            if !data { let a = sevenz_rust2::Archive::open_with_password(sys::long(p), &w).map_err(|e| seven_err(p, e))?; for f in &a.files { let e = conv(f); if !e.key.is_empty() { each(&e, none)?; } } return Ok(()); }
            let mut rd = sevenz_rust2::ArchiveReader::open(sys::long(p), w).map_err(|e| seven_err(p, e))?; let mut stop = None;
            let r = rd.for_each_entries(|f, r| { let e = conv(f); let q = if e.key.is_empty() { Ok(()) } else if e.dir { each(&e, &mut io::empty()) } else if want(&e.key) { each(&e, r) } else { io::copy(r, &mut io::sink()).map(|_| ()).map_err(Err::from) }; match q { Ok(()) => Ok(true), Err(x) => { stop = Some(x); Ok(false) } } });
            if let Some(x) = stop { return Err(if matches!(x, Err::Msg(_)) && pw(p).is_some() { Err::Password(true) } else { x }); } r.map_err(|e| seven_err(p, e))?;
        }
        T::Tar(c) => {
            let f = BufReader::with_capacity(1 << 17, File::open(sys::long(p))?); let l = p.to_lowercase(); let single = c > 1 && !l.contains(".tar") && !l.ends_with(".tbz2") && !l.ends_with(".txz"); let mut r: Box<dyn Read> = match c { 1 => Box::new(flate2::read::MultiGzDecoder::new(f)), 2 => Box::new(bzip2::read::MultiBzDecoder::new(f)), 3 => Box::new(liblzma::read::XzDecoder::new_multi_decoder(f)), _ => Box::new(f) };
            if single { let n = name_of(p); return each(&Entry { key: n[..n.rfind('.').unwrap_or(n.len())].into(), dir: false, size: -1, time: 0 }, &mut r); }
            for e in tar::Archive::new(r).entries()? { let mut e = e.map_err(broken)?; let t = e.header().entry_type(); if !(t.is_file() || t.is_dir()) { continue; } let k = clean(&decode_name(&e.path_bytes())); if k.is_empty() { continue; } let x = Entry { key: k, dir: t.is_dir(), size: e.size() as i64, time: e.header().mtime().unwrap_or(0) as i64 }; if x.dir || !data || want(&x.key) { each(&x, &mut e)?; } }
        }
        T::Gz => { let n = name_of(p); let mut r = flate2::read::MultiGzDecoder::new(BufReader::new(File::open(sys::long(p))?)); each(&Entry { key: n[..n.rfind('.').unwrap_or(n.len())].into(), dir: false, size: -1, time: 0 }, &mut r)?; }
        T::Rar => rar(p, data, want, each)?,
    } Ok(())
}
#[cfg(not(windows))] fn rar(_: &str, _: bool, _: &dyn Fn(&str) -> bool, _: Each) -> R<()> { Err(Err::Msg(tr!("RAR читается только в Windows.", "RAR can only be read on Windows.").into())) }
#[cfg(windows)] fn rar(p: &str, data: bool, want: &dyn Fn(&str) -> bool, each: Each) -> R<()> {
    use unrar::{Archive, error::Code}; let w = pw(p); let er = |e: unrar::error::UnrarError| match e.code { Code::MissingPassword | Code::BadPassword => need(p), Code::BadData if pw(p).is_some() => Err::Password(true), _ => broken("") };
    let ent = |h: &unrar::FileHeader| { let t = h.file_time; Entry { key: clean(&h.filename.to_string_lossy()), dir: h.is_directory(), size: h.unpacked_size as i64, time: dos_time((t >> 25) as i32 + 1980, t >> 21 & 15, t >> 16 & 31, t >> 11 & 31, t >> 5 & 63, (t & 31) * 2) } };
    if !data { let a = match &w { Some(w) => Archive::with_password(p, w.as_bytes()).open_for_listing(), None => Archive::new(p).open_for_listing() }.map_err(er)?; for h in a { each(&ent(&h.map_err(er)?), &mut io::empty())?; } return Ok(()); }
    let mut a = match &w { Some(w) => Archive::with_password(p, w.as_bytes()).open_for_processing(), None => Archive::new(p).open_for_processing() }.map_err(er)?; let tmp = std::env::temp_dir().join(format!("xc-rar-{}", std::process::id()));
    while let Some(h) = a.read_header().map_err(er)? { let e = ent(h.entry()); if e.dir { each(&e, &mut io::empty())?; a = h.skip().map_err(er)?; continue; } if !want(&e.key) { a = h.skip().map_err(er)?; continue; } if h.entry().is_encrypted() && w.is_none() { return Err(need(p)); } a = h.extract_to(&tmp).map_err(er)?; let r = File::open(&tmp).map_err(Err::from).and_then(|mut f| each(&e, &mut f)); let _ = fs::remove_file(&tmp); r?; } Ok(())
}
pub fn index(p: &str) -> R<Arc<Vec<Entry>>> {
    let m = fs::metadata(sys::long(p))?; let k = (m.len(), mtime(&m)); if let Some((a, b, l)) = IDX.lock().unwrap().get(p) { if (*a, *b) == k { return Ok(l.clone()); } }
    let mut l = vec![]; walk(p, false, &|_| true, &mut |e, _| { l.push(e.clone()); Ok(()) })?; let l = Arc::new(l); IDX.lock().unwrap().insert(p.into(), (k.0, k.1, l.clone())); Ok(l)
}
pub fn item(p: &str, key: &str, dir: bool, size: i64, time: i64) -> Item { let mut i = Item::new(key.rsplit('/').next().unwrap().into(), format!("{p}|{key}"), dir, size, time, false); i.inner = Some(key.into()); i }
pub fn list(p: &str, inner: &str) -> R<Vec<Item>> {
    let pre = if inner.is_empty() { String::new() } else { format!("{inner}/") }; let mut m: HashMap<String, usize> = HashMap::new(); let mut v: Vec<Item> = vec![];
    for e in index(p)?.iter() { let Some(rest) = e.key.strip_prefix(&pre).filter(|r| !r.is_empty()) else { continue }; let (n, dir, own) = match rest.find('/') { Some(i) => (&rest[..i], true, false), None => (rest, e.dir, true) }; let k = *m.entry(n.to_string()).or_insert_with(|| { v.push(item(p, &format!("{pre}{n}"), dir, -1, 0)); v.len() - 1 }); if own { v[k].time = e.time; } if !e.dir { v[k].size = if dir { v[k].size.max(0) + e.size.max(0) } else { e.size }; } } Ok(v)
}
fn safe(dest: &str, rel: &str) -> Option<String> {
    let mut o = dest.to_string(); let mut n = 0; for p in rel.split('/').filter(|p| !p.is_empty() && *p != ".") { if p == ".." { return None; } let mut s: String = p.chars().map(|c| if (c as u32) < 32 || "\\:*?\"<>|".contains(c) { '_' } else { c }).collect(); s = s.trim_end_matches([' ', '.']).into(); if s.is_empty() { s = "_".into(); } if guard::bad_name(&s).is_some() { s = format!("_{s}"); } o = join(&o, &s); n += 1; } (n > 0 && guard::inside(&o, dest)).then_some(o)
}
/// Распаковывает inner (или всё) в dest. Существующие файлы не затирает — добавляет номер.
pub fn extract(p: &str, inner: Option<&[String]>, strip: &str, dest: &str, pr: &Prog) -> R<usize> {
    let want = |k: &str| inner.is_none_or(|l| l.iter().any(|i| k == i || k.strip_prefix(i.as_str()).is_some_and(|r| r.starts_with('/')))); let total: i64 = index(p)?.iter().filter(|e| !e.dir && want(&e.key)).map(|e| e.size.max(0)).sum(); let strip = if strip.is_empty() { String::new() } else { format!("{}/", strip.trim_end_matches('/')) };
    fs::create_dir_all(sys::long(dest))?; let (mut done, mut n) = (0i64, 0); let mut buf = vec![0u8; 1 << 17];
    walk(p, true, &want, &mut |e, r| {
        if pr.stop.load(Relaxed) { return Err(Err::Cancel); } if !want(&e.key) { return Ok(()); } let rel = e.key.strip_prefix(&strip).unwrap_or(&e.key); let Some(full) = safe(dest, rel) else { return Ok(()) }; if e.dir { fs::create_dir_all(sys::long(&full))?; return Ok(()); }
        let d = parent_of(&full).unwrap(); fs::create_dir_all(sys::long(&d))?; let full = guard::free_name(&d, &name_of(&full), false); let lf = sys::long(&full);
        let res = (|| -> R<()> { let mut f = fs::OpenOptions::new().write(true).create_new(true).open(&lf)?; loop { if pr.stop.load(Relaxed) { return Err(Err::Cancel); } let k = r.read(&mut buf)?; if k == 0 { break; } f.write_all(&buf[..k])?; done += k as i64; if total > 0 { pr.v.store((done as f64 / total as f64 * 1e6).min(1e6) as u64, Relaxed); } } if e.time > 315532800 { let _ = f.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(e.time as u64)); } Ok(()) })(); if res.is_err() { let _ = fs::remove_file(&lf); } res?; n += 1; Ok(())
    })?; Ok(n)
}
#[derive(Clone, Copy, PartialEq, Debug)] pub enum Fmt { Zip, Seven, TarGz }
impl Fmt { pub const ALL: [Fmt; 3] = [Fmt::Zip, Fmt::Seven, Fmt::TarGz]; pub fn ext(self) -> &'static str { match self { Fmt::Zip => ".zip", Fmt::Seven => ".7z", Fmt::TarGz => ".tar.gz" } } }
struct Count<'a> { f: File, pr: &'a Prog, done: &'a AtomicU64, total: u64 }
impl Read for Count<'_> { fn read(&mut self, b: &mut [u8]) -> io::Result<usize> { if self.pr.stop.load(Relaxed) { return Err(io::Error::other("XC-CANCEL")); } let n = self.f.read(b)?; let d = self.done.fetch_add(n as u64, Relaxed) + n as u64; self.pr.v.store((d as f64 / self.total.max(1) as f64 * 1e6).min(1e6) as u64, Relaxed); Ok(n) } }
/// Возвращает файлы, которые не удалось прочитать.
pub fn create(target: &str, f: Fmt, level: u8, src: &[String], pr: &Prog) -> R<Vec<String>> {
    for s in src { if guard::can_take(s, false).is_some() { return Err(Err::Msg(tr!("Диск целиком нельзя упаковать в архив.", "A whole drive can't be archived.").into())); } }
    let mut files: Vec<(String, String, bool, u64, i64)> = vec![]; let mut skip = vec![]; let mut stack: Vec<(String, String)> = src.iter().rev().map(|s| (guard::norm(s), name_of(s))).collect(); let mut total = 0;
    while let Some((p, rel)) = stack.pop() {
        if pr.stop.load(Relaxed) { return Err(Err::Cancel); } let Ok(m) = fs::metadata(sys::long(&p)) else { skip.push(p); continue }; if !m.is_dir() { if !guard::same(&p, target) { total += m.len(); files.push((p, rel, false, m.len(), mtime(&m))); } continue; } files.push((p.clone(), rel.clone(), true, 0, mtime(&m)));
        match fs::read_dir(sys::long(&p)) { Ok(rd) => for e in rd.flatten() { let link = sys::is_link(&e) && e.path().is_dir(); if link { continue; } let n = e.file_name().to_string_lossy().into_owned(); stack.push((join(&p, &n), format!("{rel}/{n}"))); }, Err(_) => skip.push(p) }
    }
    let tmp = format!("{target}.part"); let done = AtomicU64::new(0); let mut open = |p: &str, skip: &mut Vec<String>| match File::open(sys::long(p)) { Ok(f) => Some(Count { f, pr, done: &done, total }), Err(_) => { skip.push(p.into()); None } };
    let res = (|| -> R<()> {
        let out = BufWriter::with_capacity(1 << 17, File::create(sys::long(&tmp))?);
        match f {
            Fmt::Zip => {
                use zip::{CompressionMethod as M, write::SimpleFileOptions as O}; let mut z = zip::ZipWriter::new(out); let er = |e: zip::result::ZipError| match e { zip::result::ZipError::Io(e) => Err::from(e), e => Err::Msg(e.to_string()) };
                for (p, rel, dir, size, t) in &files {
                    use chrono::{Datelike, Local, TimeZone, Timelike}; let dt = Local.timestamp_opt(*t, 0).single().and_then(|d| zip::DateTime::from_date_and_time(d.year().clamp(0, 9999) as u16, d.month() as u8, d.day() as u8, d.hour() as u8, d.minute() as u8, d.second() as u8).ok()).unwrap_or_default();
                    let store = level == 0 || level < 2 && is_media(&ext_of(rel)); let o = O::default().last_modified_time(dt).large_file(*size > 0xF000_0000).compression_method(if store { M::Stored } else { M::Deflated }); let o = if store { o } else { o.compression_level(Some(if level == 2 { 9 } else { 6 })) };
                    if *dir { z.add_directory(format!("{rel}/"), o).map_err(er)?; continue; } let Some(mut r) = open(p, &mut skip) else { continue }; z.start_file(rel.as_str(), o).map_err(er)?; io::copy(&mut r, &mut z)?;
                } z.finish().map_err(er)?.flush()?;
            }
            Fmt::Seven => {
                let mut b = out; { let mut w = sevenz_rust2::ArchiveWriter::new(Seek2(&mut b)).map_err(broken)?; w.set_content_methods(vec![sevenz_rust2::encoder_options::Lzma2Options::from_level([1, 5, 9][level.min(2) as usize]).into()]);
                for (p, rel, dir, _, _) in &files { let e = sevenz_rust2::ArchiveEntry::from_path(sys::long(p), rel.clone()); let er = |e: sevenz_rust2::Error| match e { sevenz_rust2::Error::Io(e, _) => Err::from(e), e => Err::Msg(e.to_string()) }; if *dir { w.push_archive_entry::<&[u8]>(e, None).map_err(er)?; } else if let Some(r) = open(p, &mut skip) { w.push_archive_entry(e, Some(r)).map_err(er)?; } } w.finish()?; } b.flush()?;
            }
            Fmt::TarGz => {
                let mut t = tar::Builder::new(flate2::write::GzEncoder::new(out, flate2::Compression::new([1, 6, 9][level.min(2) as usize])));
                for (p, rel, dir, size, tm) in &files { let mut h = tar::Header::new_gnu(); h.set_mtime((*tm).max(0) as u64); h.set_mode(if *dir { 0o755 } else { 0o644 }); if *dir { h.set_entry_type(tar::EntryType::Directory); h.set_size(0); t.append_data(&mut h, format!("{rel}/"), io::empty())?; } else if let Some(r) = open(p, &mut skip) { h.set_size(*size); t.append_data(&mut h, rel, r.chain(io::repeat(0)).take(*size))?; } } t.into_inner()?.finish()?.flush()?;
            }
        } Ok(())
    })();
    match res { Ok(()) => { fs::rename(sys::long(&tmp), sys::long(target))?; Ok(skip) } Err(e) => { let _ = fs::remove_file(sys::long(&tmp)); Err(e) } }
}
struct Seek2<'a>(&'a mut BufWriter<File>);
impl Write for Seek2<'_> { fn write(&mut self, b: &[u8]) -> io::Result<usize> { self.0.write(b) } fn flush(&mut self) -> io::Result<()> { self.0.flush() } }
impl io::Seek for Seek2<'_> { fn seek(&mut self, p: io::SeekFrom) -> io::Result<u64> { self.0.seek(p) } }

//! Файлы, папки и места, которые показывает окно.
use crate::{guard, settings::st, sys};
use std::{cmp::Ordering, path::Path, sync::atomic::{AtomicBool, Ordering::Relaxed}, time::{Instant, SystemTime, UNIX_EPOCH}};

#[derive(Clone, PartialEq, Debug)]
pub enum Loc { Pc, Dir(String), Net, Bin, Arc(String, String) }
impl Loc {
    pub fn dir(p: &str) -> Loc { Loc::Dir(guard::norm(p)) }
    pub fn title(&self) -> String {
        match self {
            Loc::Pc => tr!("Этот компьютер", "This PC").into(), Loc::Net => tr!("Сеть", "Network").into(), Loc::Bin => tr!("Корзина", "Recycle Bin").into(),
            Loc::Arc(p, i) => if i.is_empty() { name_of(p) } else { i.rsplit('/').next().unwrap_or("").into() },
            Loc::Dir(p) => if guard::is_root(p) { p.clone() } else { name_of(p) },
        }
    }
    /// Полный адрес для строки ввода.
    pub fn full(&self) -> String { match self { Loc::Dir(p) => p.clone(), Loc::Arc(p, i) if !i.is_empty() => format!("{p}{}{}", sys::SEP, i.replace('/', &sys::SEP.to_string())), Loc::Arc(p, _) => p.clone(), _ => self.title() } }
    pub fn parent(&self) -> Option<Loc> {
        Some(match self {
            Loc::Pc => return None, Loc::Net | Loc::Bin => Loc::Pc,
            Loc::Arc(p, i) if i.is_empty() => Loc::dir(&parent_of(p)?),
            Loc::Arc(p, i) => Loc::Arc(p.clone(), i.rfind('/').map(|k| i[..k].to_string()).unwrap_or_default()),
            Loc::Dir(p) if guard::is_server(p) => Loc::Net,
            Loc::Dir(p) if guard::is_root(p) => if p.starts_with(r"\\") { Loc::Dir(p[..p.rfind('\\').unwrap()].into()) } else { Loc::Pc },
            Loc::Dir(p) => parent_of(p).map(|d| Loc::dir(&d)).unwrap_or(Loc::Pc),
        })
    }
    pub fn save(&self) -> String { match self { Loc::Pc => "::pc".into(), Loc::Net => "::net".into(), Loc::Bin => "::bin".into(), Loc::Dir(p) => p.clone(), Loc::Arc(p, _) => parent_of(p).unwrap_or("::pc".into()) } }
    pub fn parse(s: &str) -> Loc {
        let s = s.trim().trim_matches('"');
        match s.to_lowercase().as_str() { "" | "::pc" | "этот компьютер" | "this pc" => return Loc::Pc, "::net" | "сеть" | "network" => return Loc::Net, "::bin" | "корзина" | "recycle bin" => return Loc::Bin, _ => {} }
        if let Some(k) = s.strip_prefix("::") { return sys::known(k).map(|p| Loc::dir(&p)).unwrap_or(Loc::Pc); }
        let mut s = sys::expand_env(s); if s.len() == 2 && s.ends_with(':') { s.push('\\'); } Loc::dir(&s)
    }
    pub fn existing(self) -> Loc { match &self { Loc::Dir(p) if !guard::is_server(p) && !Path::new(p).is_dir() => Loc::Pc, _ => self } }
}
pub fn name_of(p: &str) -> String { let t = p.trim_end_matches(['\\', '/']); t.rsplit(|c| c == '\\' && sys::WIN || c == '/').next().unwrap_or(t).to_string() }
pub fn parent_of(p: &str) -> Option<String> { Path::new(p).parent().map(|x| x.to_string_lossy().into_owned()).filter(|x| !x.is_empty()) }
pub fn join(d: &str, n: &str) -> String { Path::new(d).join(n).to_string_lossy().into_owned() }
pub fn ext_of(n: &str) -> String { match n.rfind('.') { Some(i) if i > 0 => n[i..].to_lowercase(), _ => String::new() } }

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Kind { Folder, File, Text, Image, Video, Audio, Archive, Book, Code, Exe, Drive, SysDrive, Usb, Cd, NetDrive, Pc, Desktop, Downloads, Docs, Videos, Music, Star, Net, Bin, Iso, Torrent }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Disk { Fixed, Removable, Cd, Net, Other }

#[derive(Clone, Debug)]
pub struct Item { pub name: String, pub path: String, pub ext: String, pub dir: bool, pub hidden: bool, pub size: i64, pub time: i64, pub kind: Kind, pub disk: Option<Disk>, pub total: u64, pub free: u64, pub fs: String, pub virt: bool, pub note: String, pub inner: Option<String>, pub bin: Option<String>, pub typ: String }
impl Default for Item { fn default() -> Self { Item { name: String::new(), path: String::new(), ext: String::new(), dir: false, hidden: false, size: -1, time: 0, kind: Kind::File, disk: None, total: 0, free: 0, fs: String::new(), virt: false, note: String::new(), inner: None, bin: None, typ: String::new() } } }
impl Item {
    pub fn new(name: String, path: String, dir: bool, size: i64, time: i64, hidden: bool) -> Item {
        let ext = if dir { String::new() } else { ext_of(&name) }; let kind = if dir { Kind::Folder } else { kind_of(&ext) }; let typ = if dir { tr!("Папка", "Folder").into() } else { sys::type_name(&ext) };
        Item { name, path, ext, dir, hidden, size: if dir { -1 } else { size }, time, kind, typ, ..Default::default() }
    }
    pub fn from_path(p: &str) -> Option<Item> { let m = std::fs::metadata(p).ok()?; Some(Item::new(name_of(p), p.into(), m.is_dir(), m.len() as i64, mtime(&m), false)) }
    pub fn used(&self) -> f32 { if self.total > 0 { 1.0 - self.free as f32 / self.total as f32 } else { 0.0 } }
    pub fn group(&self) -> usize { match self.disk { Some(Disk::Fixed) => 0, Some(Disk::Removable) => 1, Some(Disk::Cd) => 2, Some(Disk::Net) => 3, _ => 4 } }
    /// Есть ли у пункта файл на диске, который можно прочитать: у лежащего в корзине он тоже есть.
    pub fn on_disk(&self) -> bool { self.disk.is_none() && !self.virt && self.inner.is_none() }
    pub fn real(&self) -> bool { self.disk.is_none() && !self.virt && self.inner.is_none() && self.bin.is_none() }
}
pub fn groups() -> [&'static str; 5] { [tr!("Жёсткие диски", "Hard drives"), tr!("Съёмные диски", "Removable drives"), tr!("Оптические диски", "Optical drives"), tr!("Сетевые диски", "Network drives"), tr!("Другие", "Other")] }
pub fn mtime(m: &std::fs::Metadata) -> i64 { m.modified().map(unix).unwrap_or(0) }
pub fn unix(t: SystemTime) -> i64 { match t.duration_since(UNIX_EPOCH) { Ok(d) => d.as_secs() as i64, Err(e) => -(e.duration().as_secs() as i64) } }

fn has(list: &str, e: &str) -> bool { !e.is_empty() && list.split(' ').any(|x| x == e) }
const IMG: &str = ".jpg .jpeg .jpe .jfif .png .gif .bmp .webp .ico .avif .heic .heif .tif .tiff .dng .cr2 .cr3 .nef .arw .orf .rw2 .psd .psb";
const VID: &str = ".mp4 .mkv .avi .mov .wmv .webm .flv .m4v .mpg .mpeg .ts .3gp .vob";
const AUD: &str = ".mp3 .wav .flac .ogg .m4a .aac .wma .opus .mid .midi .ape";
const ARC: &str = ".zip .7z .rar .tar .gz .tgz .bz2 .tbz2 .xz .txz .cbz .cbr .jar";
const BOOK: &str = ".pdf .fb2 .epub .docx .odt .rtf";
const CODE: &str = ".cs .js .ts .py .c .cpp .h .hpp .java .go .rs .php .html .htm .css .scss .xml .json .yaml .yml .sh .bat .cmd .ps1 .sql .lua .zs .acs .axaml .xaml .ini .cfg .conf .toml .reg .vbs .kt .swift .rb .tsx .jsx .vue .csproj .sln .gitignore";
const TXT: &str = ".txt .md .log .csv .tsv .nfo .diz .me .srt .sub .ass .lst .inf .tex";
pub fn kind_of(e: &str) -> Kind { if has(IMG, e) { Kind::Image } else if has(VID, e) { Kind::Video } else if has(AUD, e) { Kind::Audio } else if has(ARC, e) { Kind::Archive } else if has(BOOK, e) { Kind::Book } else if has(CODE, e) { Kind::Code } else if has(TXT, e) { Kind::Text } else if has(".exe .msi .com", e) { Kind::Exe } else if has(".iso .img .mdf .mds .nrg .vhd .vhdx .dmg", e) { Kind::Iso } else if e == ".torrent" { Kind::Torrent } else { Kind::File } }
fn zipped_book(p: &str) -> bool { p.to_lowercase().ends_with(".fb2.zip") }
pub fn is_image(p: &str) -> bool { has(IMG, &ext_of(p)) }
pub fn is_media(e: &str) -> bool { has(IMG, e) || has(VID, e) || has(AUD, e) }
pub fn is_archive(p: &str) -> bool { has(ARC, &ext_of(p)) && !zipped_book(p) }
pub fn opens_inside(p: &str) -> bool { let e = ext_of(p); has(IMG, &e) || has(BOOK, &e) || has(TXT, &e) || zipped_book(p) }
/// Открывается ли файл двойным щелчком прямо в программе: у фото своя настройка, у книг и текста своя.
pub fn goes_inside(p: &str) -> bool { opens_inside(p) && !crate::psd::is(p) && if is_image(p) { !crate::settings::photo_system() } else if has(TXT, &ext_of(p)) { !crate::settings::text_system() } else { st().open_inside } }
/// Обычный текст или код: такой файл можно править в редакторе.
pub fn editable(p: &str) -> bool { let e = ext_of(p); has(CODE, &e) || has(TXT, &e) }
pub fn can_preview(p: &str) -> bool { opens_inside(p) || has(CODE, &ext_of(p)) }

pub mod fmt {
    pub fn size(b: i64) -> String {
        if b < 0 { return String::new(); } let u = [tr!("Б", "B"), tr!("КБ", "KB"), tr!("МБ", "MB"), tr!("ГБ", "GB"), tr!("ТБ", "TB"), tr!("ПБ", "PB")]; let (mut v, mut i) = (b as f64, 0); while v >= 1024.0 && i < 5 { v /= 1024.0; i += 1; } if i > 0 && i < 5 && v.round() >= 1024.0 { v /= 1024.0; i += 1; }
        if i == 0 { return tf!("{b} Б", "{b} B"); } let mut s = if v < 10.0 { format!("{v:.2}") } else if v < 100.0 { format!("{v:.1}") } else { format!("{v:.0}") }; if s.contains('.') { s = s.trim_end_matches('0').trim_end_matches('.').into(); } format!("{} {}", if crate::settings::en() { s } else { s.replace('.', ",") }, u[i])
    }
    pub fn num(n: i64) -> String { let s = n.to_string(); let mut o = String::new(); for (i, c) in s.chars().enumerate() { if i > 0 && (s.len() - i) % 3 == 0 { o.push(if crate::settings::en() { ',' } else { '\u{a0}' }); } o.push(c); } o }
    pub fn date(t: i64) -> String { use chrono::{Local, TimeZone}; if t < 315532800 { return String::new(); } Local.timestamp_opt(t, 0).single().map(|d| d.format(tr!("%d.%m.%Y %H:%M", "%Y-%m-%d %H:%M")).to_string()).unwrap_or_default() }
    pub fn count(n: i64, one: &str, few: &str, many: &str) -> String { if crate::settings::en() { return format!("{} {}", num(n), if n.abs() == 1 { one } else { many }); } let (a, b) = (n.abs() % 100, n.abs() % 10); format!("{} {}", num(n), if a > 10 && a < 20 { many } else if b == 1 { one } else if b > 1 && b < 5 { few } else { many }) }
    pub fn files(n: i64) -> String { count(n, tr!("файл", "file"), tr!("файла", "files"), tr!("файлов", "files")) }
    pub fn dirs(n: i64) -> String { count(n, tr!("папка", "folder"), tr!("папки", "folders"), tr!("папок", "folders")) }
    pub fn objects(n: i64) -> String { count(n, tr!("объект", "item"), tr!("объекта", "items"), tr!("объектов", "items")) }
}

/// Ключ алфавита: регистр не важен, «ё» стоит сразу после «е».
fn fold(c: char) -> u32 { let c = if c.is_ascii() { c.to_ascii_lowercase() } else { c.to_lowercase().next().unwrap_or(c) }; (if c == 'ё' { 'е' as u32 * 2 + 1 } else { c as u32 * 2 }) + if c.is_alphanumeric() { 100000 } else { 0 } }
/// Естественный порядок: «Фото 2» раньше «Фото 10».
pub fn natural(a: &str, b: &str) -> Ordering {
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return a.cmp(b), (None, _) => return Ordering::Less, (_, None) => return Ordering::Greater,
            (Some(c), Some(d)) if c.is_ascii_digit() && d.is_ascii_digit() => {
                let mut n = |it: &mut std::iter::Peekable<std::str::Chars>| { let mut s = String::new(); while let Some(c) = it.peek().filter(|c| c.is_ascii_digit()) { if !(s.is_empty() && *c == '0') { s.push(*c); } it.next(); } s };
                let (p, q) = (n(&mut x), n(&mut y)); let o = p.len().cmp(&q.len()).then_with(|| p.cmp(&q)); if o != Ordering::Equal { return o; }
            }
            (Some(c), Some(d)) => { let o = fold(c).cmp(&fold(d)); if o != Ordering::Equal { return o; } x.next(); y.next(); }
        }
    }
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sort { Name = 0, Size = 1, Date = 2, Type = 3, Note = 4, Free = 5, Full = 6, Fs = 7 }
impl Sort { pub fn from(n: u8) -> Sort { [Sort::Name, Sort::Size, Sort::Date, Sort::Type, Sort::Note, Sort::Free, Sort::Full, Sort::Fs][(n as usize).min(7)] } }
pub fn sort(l: &mut [Item], k: Sort, desc: bool) {
    l.sort_by(|a, b| {
        if a.disk.is_some() && b.disk.is_some() && a.group() != b.group() { return a.group().cmp(&b.group()); } if a.dir != b.dir { return b.dir.cmp(&a.dir); }
        let name = || if a.disk.is_some() { a.path.to_lowercase().cmp(&b.path.to_lowercase()) } else { natural(&a.name, &b.name) };
        let o = match k { Sort::Name => name(), Sort::Size => if a.disk.is_some() { a.total.cmp(&b.total) } else { a.size.cmp(&b.size) }, Sort::Date => a.time.cmp(&b.time), Sort::Type => natural(&a.typ, &b.typ), Sort::Note => natural(&a.note, &b.note), Sort::Free => a.free.cmp(&b.free), Sort::Full => a.used().total_cmp(&b.used()), Sort::Fs => a.fs.cmp(&b.fs) };
        let o = if desc { o.reverse() } else { o }; if o == Ordering::Equal { name() } else { o }
    });
}

pub enum LoadErr { Password(bool), Msg(String), Gone }
pub fn load(l: &Loc, stop: &AtomicBool) -> Result<Vec<Item>, LoadErr> {
    match l {
        Loc::Pc => Ok(sys::drives()), Loc::Net => Ok(sys::computers()), Loc::Bin => Ok(crate::ops::bin_list()),
        Loc::Arc(p, i) => crate::arch::list(p, i).map_err(|e| match e { crate::arch::Err::Password(w) => LoadErr::Password(w), e => LoadErr::Msg(tf!("Не удалось прочитать архив. {e}", "Couldn't read the archive. {e}")) }),
        Loc::Dir(p) if guard::is_server(p) => sys::shares(p).map_err(LoadErr::Msg),
        Loc::Dir(p) => read_dir(p, stop).map_err(|e| match e.kind() { std::io::ErrorKind::PermissionDenied => LoadErr::Msg(tr!("Нет доступа к этой папке.", "You don't have access to this folder.").into()), std::io::ErrorKind::NotFound if guard::is_root(p) => LoadErr::Msg(tr!("Диск недоступен. Возможно, в устройстве нет носителя.", "The drive is unavailable. There may be no media in the device.").into()), std::io::ErrorKind::NotFound => LoadErr::Gone, _ => LoadErr::Msg(io_ru(&e)) }),
    }
}
pub fn io_ru(e: &std::io::Error) -> String { use std::io::ErrorKind::*; match e.kind() { NotFound => tr!("Файл или папка не найдены.", "File or folder not found.").into(), PermissionDenied => tr!("Нет доступа.", "Access denied.").into(), AlreadyExists => tr!("Такое имя уже занято.", "That name is already taken.").into(), StorageFull => tr!("На диске не хватает места.", "There isn't enough space on the drive.").into(), _ => match e.raw_os_error() { Some(32) if sys::WIN => tr!("Файл занят другой программой.", "The file is in use by another program.").into(), Some(21) if sys::WIN => tr!("Устройство не готово.", "The device is not ready.").into(), _ => e.to_string() } } }
pub fn read_dir(p: &str, stop: &AtomicBool) -> std::io::Result<Vec<Item>> {
    let mut v = Vec::with_capacity(256); let mut n = 0;
    for e in std::fs::read_dir(sys::long(p))? {
        n += 1; if n & 255 == 0 && stop.load(Relaxed) { break; } let Ok(e) = e else { continue }; let name = e.file_name().to_string_lossy().into_owned();
        // на Windows сведения уже пришли вместе со списком, отдельных обращений к диску нет
        let Ok(mut m) = e.metadata() else { continue }; if m.file_type().is_symlink() { if let Ok(t) = std::fs::metadata(e.path()) { if t.is_dir() { m = t; } } } let hidden = sys::is_hidden(&name, &m); v.push(Item::new(name.clone(), join(p, &name), m.is_dir(), m.len() as i64, mtime(&m), hidden));
    }
    Ok(v)
}
#[derive(Clone, Copy, Default, Debug)]
pub struct Stat { pub bytes: u64, pub files: u64, pub dirs: u64, pub done: bool }
/// Размер вместе с вложенными папками; по ссылкам не ходит.
pub fn stat(paths: &[String], stop: &AtomicBool, mut progress: impl FnMut(Stat)) -> Stat {
    let mut s = Stat::default(); let mut last = Instant::now(); let mut stack = vec![]; let mut n = 0u32;
    for p in paths { match std::fs::symlink_metadata(sys::long(p)) { Ok(m) if m.is_dir() => stack.push(sys::long(p)), Ok(m) => { s.files += 1; s.bytes += m.len(); } _ => {} } }
    while let Some(d) = stack.pop() {
        if stop.load(Relaxed) { return s; } let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let Ok(t) = e.file_type() else { continue }; if t.is_dir() { s.dirs += 1; if !sys::is_link(&e) { stack.push(e.path()); } } else { s.files += 1; if let Ok(m) = e.metadata() { s.bytes += m.len(); } }
            n += 1; if n & 511 == 0 { if stop.load(Relaxed) { return s; } if last.elapsed().as_millis() > 250 { last = Instant::now(); progress(s); } }
        }
    }
    s.done = true; s
}
pub fn show_name(i: &Item) -> &str { if i.dir || st().show_ext || i.ext.is_empty() || i.name.len() <= i.ext.len() { &i.name } else { &i.name[..i.name.len() - i.ext.len()] } }

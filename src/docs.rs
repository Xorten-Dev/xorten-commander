//! Разбор книг и текста: FB2 (и .fb2.zip), EPUB, DOCX, ODT, RTF, TXT и исходники.
use crate::{model::{Kind, ext_of, fmt, kind_of, name_of}, sys};
use encoding_rs::{Encoding, IBM866, UTF_16BE, UTF_16LE, UTF_8, WINDOWS_1251};
use std::{collections::HashMap, fs::File, io::{Cursor, Read}};
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum B { P, H1, H2, H3, Verse, Cite, Line, Image, Gap }
#[derive(Clone, Debug, Default)] pub struct Run { pub t: String, pub b: bool, pub i: bool }
#[derive(Clone, Debug)] pub struct Block { pub k: B, pub runs: Vec<Run>, pub img: Vec<u8>, href: String }
impl Block { fn new(k: B) -> Block { Block { k, runs: vec![], img: vec![], href: String::new() } } pub fn text(&self) -> String { self.runs.iter().map(|r| r.t.as_str()).collect() } }
#[derive(Default, Debug)] pub struct Doc { pub title: String, pub mono: bool, pub notice: Option<String>, pub blocks: Vec<Block>, pub toc: Vec<(String, usize, u8)> }
const LIMIT: u64 = 16 << 20;

pub fn is_doc(p: &str) -> bool { matches!(ext_of(p).as_str(), ".fb2" | ".epub" | ".docx" | ".odt" | ".rtf") || p.to_lowercase().ends_with(".fb2.zip") }
fn read(p: &str) -> Result<Vec<u8>, String> { std::fs::read(sys::long(p)).map_err(|e| crate::model::io_ru(&e)) }
pub fn load(p: &str) -> Result<Doc, String> {
    let e = if p.to_lowercase().ends_with(".fb2.zip") { ".fb2z".into() } else { ext_of(p) };
    let mut d = match e.as_str() { ".fb2" => fb2(&decode(&read(p)?)), ".fb2z" => fb2zip(p)?, ".epub" => epub(p)?, ".docx" => docx(p)?, ".odt" => odt(p)?, ".rtf" => rtf(&read(p)?), _ => plain(p)? }; if d.title.trim().is_empty() { d.title = name_of(p); }
    for (i, b) in d.blocks.iter().enumerate() { if matches!(b.k, B::H1 | B::H2) { let t = b.text().split_whitespace().collect::<Vec<_>>().join(" "); if !t.is_empty() { d.toc.push((t, i, (b.k == B::H2) as u8)); } } } Ok(d)
}
// ---------- кодировки ----------
pub fn detect(b: &[u8]) -> &'static Encoding {
    if b.starts_with(&[0xEF, 0xBB, 0xBF]) { return UTF_8; } if b.starts_with(&[0xFF, 0xFE]) { return UTF_16LE; } if b.starts_with(&[0xFE, 0xFF]) { return UTF_16BE; } let s = &b[..b.len().min(1 << 16)];
    if s.len() > 8 { let (mut ev, mut od) = (0, 0); for c in s.chunks_exact(2) { ev += (c[0] == 0) as usize; od += (c[1] == 0) as usize; } if od > s.len() / 6 && ev < s.len() / 40 { return UTF_16LE; } if ev > s.len() / 6 && od < s.len() / 40 { return UTF_16BE; } }
    match std::str::from_utf8(s) { Ok(_) => return UTF_8, Err(e) if e.error_len().is_none() => return UTF_8, _ => {} }
    let (mut dos, mut win, mut caps, mut art) = (0, 0, 0, 0); for c in s { match c { 0x80..=0xAF => dos += 1, 0xB0..=0xBF => art += 1, 0xC0..=0xDF => caps += 1, 0xE0..=0xEF => { win += 1; dos += 1; } 0xF0..=0xFF => win += 1, _ => {} } }
    if art * 3 < caps { win += caps; } if dos > win { IBM866 } else { WINDOWS_1251 }     // C0–DF в 1251 — заглавные, а в 866 — рамки таблиц
}
pub fn decode_name(b: &[u8]) -> String { match std::str::from_utf8(b) { Ok(s) => s.into(), Err(_) => detect(b).decode_without_bom_handling(b).0.into_owned() } }
/// Кодировка файла с учётом пометки encoding="…" в начале.
pub fn encoding(b: &[u8]) -> &'static Encoding {
    let mut e = detect(b); if e != UTF_16LE && e != UTF_16BE { let h = String::from_utf8_lossy(&b[..b.len().min(200)]).to_lowercase(); if let Some(i) = h.find("encoding=") { let r = &h[i + 10..]; if let Some(x) = r.find(['"', '\'']).and_then(|j| Encoding::for_label(r[..j].as_bytes())) { e = x; } } } e
}
fn decode(b: &[u8]) -> String { encoding(b).decode(b).0.trim_start_matches('\u{feff}').to_string() }
fn plain(p: &str) -> Result<Doc, String> {
    let f = File::open(sys::long(p)).map_err(|e| crate::model::io_ru(&e))?; let len = f.metadata().map(|m| m.len()).unwrap_or(0); let mut b = vec![]; f.take(LIMIT).read_to_end(&mut b).map_err(|e| e.to_string())?; let e = ext_of(p);
    let mut d = Doc { mono: kind_of(&e) != Kind::Text || matches!(e.as_str(), ".log" | ".nfo" | ".diz" | ".csv" | ".tsv"), ..Default::default() }; if len > LIMIT { d.notice = Some(tf!("Файл большой, показаны первые {} из {}.", "Large file: showing the first {} of {}.", fmt::size(LIMIT as i64), fmt::size(len as i64))); }
    let s = detect(&b).decode(&b).0.replace("\r\n", "\n").replace('\r', "\n").replace('\t', "    ").replace('\0', " "); for l in s.split('\n') { let mut r = l; loop { let mut k = r.len().min(4000); while !r.is_char_boundary(k) { k -= 1; } let mut x = Block::new(B::Line); x.runs.push(Run { t: r[..k].into(), ..Default::default() }); d.blocks.push(x); r = &r[k..]; if r.is_empty() { break; } } } Ok(d)
}
// ---------- терпимый разбор разметки: подходит и для FB2, и для HTML внутри EPUB ----------
struct Tag<'a> { n: &'a str, close: bool, slf: bool, a: &'a str }
impl Tag<'_> { fn attr(&self, n: &str) -> Option<String> { let l = self.a.to_ascii_lowercase(); let mut f = 0; while let Some(i) = l[f..].find(n) { let i = i + f; f = i + n.len(); if i > 0 && !matches!(l.as_bytes()[i - 1], b' ' | b'\n' | b'\t' | b'\r' | b':' | b'"' | b'\'') { continue; } let r = self.a[f..].trim_start(); let Some(r) = r.strip_prefix('=') else { continue }; let r = r.trim_start(); let q = r.chars().next()?; if q != '"' && q != '\'' { continue; } return r[1..].find(q).map(|e| unesc(&r[1..1 + e])); } None } }
fn unesc(s: &str) -> String {
    if !s.contains('&') { return s.into(); } let mut o = String::with_capacity(s.len()); let mut r = s; while let Some(i) = r.find('&') { o.push_str(&r[..i]); r = &r[i..]; let Some(e) = r.find(';').filter(|e| *e < 12) else { o.push('&'); r = &r[1..]; continue }; let n = &r[1..e];
        let c = match n { "amp" => Some('&'), "lt" => Some('<'), "gt" => Some('>'), "quot" => Some('"'), "apos" => Some('\''), "nbsp" => Some('\u{a0}'), "mdash" => Some('—'), "ndash" => Some('–'), "laquo" => Some('«'), "raquo" => Some('»'), "hellip" => Some('…'), "shy" => Some('\u{ad}'), "copy" => Some('©'), "ldquo" => Some('“'), "rdquo" => Some('”'), "lsquo" => Some('‘'), "rsquo" => Some('’'), "bdquo" => Some('„'), "bull" => Some('•'), _ => n.strip_prefix('#').and_then(|x| match x.strip_prefix(['x', 'X']) { Some(h) => u32::from_str_radix(h, 16).ok(), None => x.parse().ok() }).and_then(char::from_u32) };
        match c { Some(c) => { o.push(c); r = &r[e + 1..]; } None => { o.push('&'); r = &r[1..]; } } } o + r
}
enum Ev<'a> { Tag(Tag<'a>), Text(String), Raw(&'a str) }
fn markup(s: &str, mut raw: impl FnMut() -> bool, mut f: impl FnMut(Ev)) {
    let mut i = 0; while i < s.len() {
        let lt = s[i..].find('<').map(|k| k + i).unwrap_or(s.len()); if lt > i { if raw() { f(Ev::Raw(&s[i..lt])); } else { f(Ev::Text(unesc(&s[i..lt]))); } } if lt >= s.len() { break; }
        if s[lt..].starts_with("<!--") { i = s[lt..].find("-->").map(|k| lt + k + 3).unwrap_or(s.len()); continue; } if s[lt..].starts_with("<![CDATA[") { let e = s[lt..].find("]]>").map(|k| lt + k).unwrap_or(s.len()); f(Ev::Text(s[(lt + 9).min(e)..e].into())); i = (e + 3).min(s.len()); continue; }
        let Some(gt) = s[lt..].find('>').map(|k| k + lt) else { break }; i = gt + 1; let mut b = &s[lt + 1..gt]; if b.is_empty() || b.starts_with(['!', '?']) { continue; } let close = b.starts_with('/'); if close { b = &b[1..]; } let slf = b.ends_with('/'); if slf { b = &b[..b.len() - 1]; } let k = b.find(|c: char| c.is_whitespace()).unwrap_or(b.len()); let n = &b[..k]; let n = n.rsplit(':').next().unwrap_or(n); f(Ev::Tag(Tag { n, close, slf, a: &b[k..] }));
    }
}
struct Bld { d: Vec<Block>, k: B, b: bool, i: bool, cur: Option<Block>, pre: bool }
impl Bld {
    fn new() -> Bld { Bld { d: vec![], k: B::P, b: false, i: false, cur: None, pre: false } }
    fn text(&mut self, t: &str) {
        let mut s = String::with_capacity(t.len()); if self.pre { s.push_str(t); } else { let mut sp = self.cur.as_ref().and_then(|c| c.runs.last()).is_none_or(|r| r.t.ends_with([' ', '\n'])); for c in t.chars() { if matches!(c, ' ' | '\n' | '\r' | '\t') { if !sp { s.push(' '); sp = true; } } else { s.push(c); sp = false; } } }
        if s.is_empty() { return; } let (b, i, k) = (self.b, self.i, self.k); let c = self.cur.get_or_insert_with(|| Block::new(k)); if let Some(l) = c.runs.last_mut() { if l.b == b && l.i == i { l.t.push_str(&s); return; } } c.runs.push(Run { t: s, b, i });
    }
    fn nl(&mut self) { if let Some(c) = &mut self.cur { c.runs.push(Run { t: "\n".into(), ..Default::default() }); } }
    fn brk(&mut self) { if let Some(c) = self.cur.take() { if !c.text().trim().is_empty() { self.d.push(c); } } }
    fn add(&mut self, b: Block) { self.brk(); self.d.push(b); }
    fn gap(&mut self) { self.add(Block::new(B::Gap)); }
}
fn fb2zip(p: &str) -> Result<Doc, String> { let mut z = open_zip(p)?; let i = (0..z.len()).find(|i| z.by_index_raw(*i).is_ok_and(|f| f.name_raw().to_ascii_lowercase().ends_with(b".fb2"))).ok_or(tr!("В архиве нет книги FB2.", "There is no FB2 book in the archive."))?; let mut b = vec![]; z.by_index(i).map_err(|e| e.to_string())?.read_to_end(&mut b).map_err(|e| e.to_string())?; Ok(fb2(&decode(&b))) }
fn fb2(s: &str) -> Doc {
    use std::cell::Cell; let in_bin = Cell::new(false); let mut b = Bld::new(); let mut bin: HashMap<String, Vec<u8>> = HashMap::new(); let (mut body, mut ti, mut cov, mut covering) = (false, false, None::<String>, false); let mut field = ""; let mut bid = None::<String>; let (mut title, mut first, mut last) = (String::new(), String::new(), String::new()); let (mut depth, mut inh, mut cite, mut bodies) = (0i32, 0i32, 0i32, 0); let mut head: Vec<Run> = vec![];
    markup(s, || in_bin.get(), |ev| match ev {
        Ev::Raw(t) => if let Some(id) = &bid { use base64::Engine; let c: String = t.chars().filter(|c| !c.is_whitespace()).collect(); if let Ok(v) = base64::engine::general_purpose::STANDARD.decode(c) { bin.insert(id.clone(), v); } },
        Ev::Text(t) => if body { b.text(&t) } else { match field { "book-title" => title += &t, "first-name" if first.is_empty() => first = t.trim().into(), "last-name" if last.is_empty() => last = t.trim().into(), _ => {} } },
        Ev::Tag(t) => {
            match t.n { "title-info" => ti = !t.close, "book-title" | "first-name" | "last-name" if ti => field = if t.close { "" } else if t.n == "book-title" { "book-title" } else if t.n == "first-name" { "first-name" } else { "last-name" }, "coverpage" => covering = !t.close, "binary" => { bid = if t.close { None } else { t.attr("id") }; in_bin.set(!t.close && !t.slf); }
                "body" => { body = !t.close; depth = 0; if body { bodies += 1; if bodies > 1 { let mut h = Block::new(B::H1); h.runs.push(Run { t: tr!("Примечания", "Notes").into(), ..Default::default() }); b.add(h); } } else { b.brk(); } } "image" if !t.close => if let Some(h) = t.attr("href") { let h = h.trim_start_matches('#').to_string(); if covering { cov.get_or_insert(h); } else if body { let mut x = Block::new(B::Image); x.href = h; b.add(x); } }, _ => {} }
            if !body { return; } let kind = |inh: i32, cite: i32, depth: i32| if inh > 0 { if depth <= 1 { B::H1 } else { B::H2 } } else if cite > 0 { B::Cite } else { B::P }; let d = if t.close { -1 } else { 1 };
            match t.n {
                "section" => { if !t.slf { depth += d; } b.brk(); } "title" => { if t.close { if let Some(c) = b.cur.take() { if !head.is_empty() { head.push(Run { t: "\n".into(), ..Default::default() }); } head.extend(c.runs); } if !head.is_empty() { let mut h = Block::new(if depth <= 1 { B::H1 } else { B::H2 }); h.runs = std::mem::take(&mut head); b.d.push(h); } } else { b.brk(); head.clear(); } inh += d; b.k = kind(inh, cite, depth); }
                "epigraph" | "cite" | "annotation" => { b.brk(); cite += d; b.k = kind(inh, cite, depth); } "p" | "text-author" => { if inh > 0 && t.close { if let Some(c) = b.cur.take() { if !head.is_empty() { head.push(Run { t: "\n".into(), ..Default::default() }); } head.extend(c.runs); } } b.brk(); if !t.close { b.k = kind(inh, cite, depth); b.i = t.n == "text-author"; b.b = false; } }
                "subtitle" => { b.brk(); b.k = if t.close { B::P } else { B::H3 }; } "v" => { b.brk(); b.k = if t.close { B::P } else { B::Verse }; } "stanza" if t.close => b.gap(), "empty-line" if !t.close => b.gap(), "strong" => b.b = !t.close, "emphasis" => b.i = !t.close, _ => {}
            }
        }
    }); b.brk();
    let mut d = Doc { blocks: b.d, ..Default::default() }; if let Some(c) = cov.and_then(|c| bin.get(&c)) { let mut x = Block::new(B::Image); x.img = c.clone(); d.blocks.insert(0, x); } for x in &mut d.blocks { if x.k == B::Image && x.img.is_empty() { if let Some(v) = bin.get(&x.href) { x.img = v.clone(); } } } d.blocks.retain(|x| x.k != B::Image || !x.img.is_empty());
    let a = format!("{first} {last}"); let a = a.trim(); d.title = if a.is_empty() { title.trim().into() } else { format!("{a} — {}", title.trim()) }; d
}
type Z = zip::ZipArchive<Cursor<Vec<u8>>>;
fn open_zip(p: &str) -> Result<Z, String> { zip::ZipArchive::new(Cursor::new(read(p)?)).map_err(|_| tr!("Файл повреждён или на самом деле другого формата.", "The file is damaged or is really in another format.").to_string()) }
fn zb(z: &mut Z, n: &str) -> Option<Vec<u8>> { let i = (0..z.len()).find(|i| z.by_index_raw(*i).is_ok_and(|f| decode_name(f.name_raw()).eq_ignore_ascii_case(n)))?; let mut b = vec![]; z.by_index(i).ok()?.take(200 << 20).read_to_end(&mut b).ok()?; Some(b) }
fn zt(z: &mut Z, n: &str) -> Option<String> { zb(z, n).map(|b| decode(&b)) }
fn unpct(s: &str) -> String { let b = s.as_bytes(); let mut o = vec![]; let mut i = 0; while i < b.len() { if b[i] == b'%' && i + 2 < b.len() { if let Ok(v) = u8::from_str_radix(&String::from_utf8_lossy(&b[i + 1..i + 3]), 16) { o.push(v); i += 3; continue; } } o.push(b[i]); i += 1; } String::from_utf8_lossy(&o).into_owned() }
fn rel(base: &str, h: &str) -> String { let h = unpct(h.split('#').next().unwrap_or("")); let mut l: Vec<&str> = base.split('/').filter(|x| !x.is_empty()).collect(); for p in h.split('/') { match p { ".." => { l.pop(); } "." | "" => {} p => l.push(p) } } l.join("/") }
fn html(b: &mut Bld, s: &str, img: &mut dyn FnMut(&str) -> Option<Vec<u8>>) {
    let (mut skip, mut q) = (false, 0); markup(s, || false, |ev| match ev { Ev::Text(t) => if !skip { b.text(&t) }, Ev::Raw(_) => {}, Ev::Tag(t) => { let n = t.n.to_ascii_lowercase(); let base = |q: i32| if q > 0 { B::Cite } else { B::P }; match n.as_str() {
        "head" | "style" | "script" => skip = !t.close && !t.slf, "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => { b.brk(); b.k = if t.close { base(q) } else { match n.as_str() { "h1" => B::H1, "h2" => B::H2, _ => B::H3 } }; } "p" | "div" | "section" | "tr" | "table" | "ul" | "ol" | "dl" | "dt" | "dd" | "figure" | "figcaption" | "body" => b.brk(), "li" => { b.brk(); if !t.close { b.text("•\u{a0}"); } }
        "blockquote" => { b.brk(); q += if t.close { -1 } else { 1 }; b.k = base(q); } "pre" => { b.brk(); b.pre = !t.close; } "br" => b.nl(), "hr" if !t.close => b.gap(), "b" | "strong" => b.b = !t.close, "i" | "em" | "cite" => b.i = !t.close, "td" | "th" if t.close => { if let Some(c) = &mut b.cur { c.runs.push(Run { t: "   ".into(), ..Default::default() }); } } "img" | "image" if !t.close => if let Some(v) = t.attr("src").or_else(|| t.attr("href")).and_then(|r| img(&r)) { let mut x = Block::new(B::Image); x.img = v; b.add(x); }, _ => {} } } }); b.brk();
}
fn epub(p: &str) -> Result<Doc, String> {
    let mut z = open_zip(p)?; let mut opf = None; if let Some(c) = zt(&mut z, "META-INF/container.xml") { markup(&c, || false, |e| if let Ev::Tag(t) = e { if t.n == "rootfile" && opf.is_none() { opf = t.attr("full-path"); } }); } let opf = opf.ok_or(tr!("Это не книга EPUB.", "This is not an EPUB book."))?; let dir = opf.rfind('/').map(|i| &opf[..i]).unwrap_or("").to_string(); let c = zt(&mut z, &opf).ok_or(tr!("Это не книга EPUB.", "This is not an EPUB book."))?;
    let (mut man, mut spine, mut f, mut title, mut auth) = (HashMap::new(), vec![], 0, String::new(), String::new()); markup(&c, || false, |e| match e { Ev::Tag(t) => match t.n { "item" if !t.close => if let (Some(i), Some(h)) = (t.attr("id"), t.attr("href")) { man.insert(i, h); }, "itemref" if !t.close => spine.extend(t.attr("idref")), "title" => f = !t.close as i32, "creator" => f = !t.close as i32 * 2, _ => {} }, Ev::Text(t) => if f == 1 { title += &t } else if f == 2 { if !auth.is_empty() { auth += ", "; } auth += &t }, _ => {} });
    let mut b = Bld::new(); for id in spine { let Some(h) = man.get(&id) else { continue }; let full = rel(&dir, h); let my = full.rfind('/').map(|i| full[..i].to_string()).unwrap_or_default(); if let Some(t) = zt(&mut z, &full) { html(&mut b, &t, &mut |r| if r.starts_with("data:") { None } else { zb(&mut z, &rel(&my, r)) }); b.gap(); } } Ok(Doc { title: if auth.is_empty() { title } else { format!("{auth} — {title}") }, blocks: b.d, ..Default::default() })
}
fn docx(p: &str) -> Result<Doc, String> {
    let mut z = open_zip(p)?; let mut rels = HashMap::new(); if let Some(r) = zt(&mut z, "word/_rels/document.xml.rels") { markup(&r, || false, |e| if let Ev::Tag(t) = e { if t.n == "Relationship" { if let (Some(i), Some(g)) = (t.attr("id"), t.attr("target")) { rels.insert(i, g); } } }); } let x = zt(&mut z, "word/document.xml").ok_or(tr!("Это не документ Word.", "This is not a Word document."))?;
    let mut b = Bld::new(); b.pre = true; let (mut tx, mut rpr) = (false, false); let mut pend = vec![];
    markup(&x, || false, |e| match e { Ev::Text(t) => if tx { b.text(&t) }, Ev::Raw(_) => {}, Ev::Tag(t) => { let on = |t: &Tag| !matches!(t.attr("val").as_deref(), Some("0" | "false")); match t.n {
        "p" => { if !t.close { b.brk(); b.k = B::P; b.b = false; b.i = false; } if t.close || t.slf { b.brk(); b.d.append(&mut pend); } } "pStyle" => { let v = t.attr("val").unwrap_or_default().to_lowercase(); if v.contains("heading") || v.contains("title") || v.len() == 1 && v.as_bytes()[0].is_ascii_digit() { b.k = if v.ends_with('1') || v == "title" { B::H1 } else if v.ends_with('2') { B::H2 } else { B::H3 }; } }
        "r" if !t.close => { b.b = false; b.i = false; } "rPr" => rpr = !t.close && !t.slf, "b" if rpr => b.b = on(&t), "i" if rpr => b.i = on(&t), "numPr" if !t.close => b.text("•\u{a0}"), "t" => tx = !t.close && !t.slf, "tab" if !rpr && b.cur.is_some() => b.text("    "), "br" => b.text("\n"), "blip" if !t.close => if let Some(v) = t.attr("embed").and_then(|e| rels.get(&e)).and_then(|g| zb(&mut z, &g.strip_prefix('/').map(String::from).unwrap_or(format!("word/{g}")))) { let mut x = Block::new(B::Image); x.img = v; pend.push(x); }, _ => {} } } }); b.brk(); Ok(Doc { blocks: b.d, ..Default::default() })
}
fn odt(p: &str) -> Result<Doc, String> { let mut z = open_zip(p)?; let x = zt(&mut z, "content.xml").ok_or(tr!("Это не документ ODT.", "This is not an ODT document."))?; let mut b = Bld::new(); let mut body = false; markup(&x, || false, |e| match e { Ev::Text(t) => if body { b.text(&t) }, Ev::Raw(_) => {}, Ev::Tag(t) => match t.n { "body" => body = !t.close, "h" => { b.brk(); b.k = if t.close { B::P } else { match t.attr("outline-level").as_deref() { Some("1") => B::H1, Some("2") => B::H2, _ => B::H3 } }; } "p" => b.brk(), "line-break" => b.nl(), "s" | "tab" => b.text(" "), "image" if !t.close => if let Some(v) = t.attr("href").and_then(|h| zb(&mut z, &h)) { let mut x = Block::new(B::Image); x.img = v; b.add(x); }, _ => {} } }); b.brk(); Ok(Doc { blocks: b.d, ..Default::default() }) }
fn rtf(s: &[u8]) -> Doc {
    let head = String::from_utf8_lossy(&s[..s.len().min(4000)]).into_owned(); let cp = head.find("\\ansicpg").map(|i| head[i + 8..].chars().take_while(|c| c.is_ascii_digit()).collect::<String>()).and_then(|n| Encoding::for_label(format!("windows-{n}").as_bytes())).unwrap_or(WINDOWS_1251);
    let (mut out, mut cur, mut sb, mut by): (Vec<Block>, Vec<Run>, String, Vec<u8>) = (vec![], vec![], String::new(), vec![]); let mut st: Vec<(bool, bool, bool, usize)> = vec![]; let (mut skip, mut b, mut it, mut uc, mut drop) = (false, false, false, 1usize, 0usize);
    macro_rules! fb { () => { if !by.is_empty() { sb.push_str(&cp.decode_without_bom_handling(&by).0); by.clear(); } } } macro_rules! fl { () => { fb!(); if !sb.is_empty() { cur.push(Run { t: std::mem::take(&mut sb), b, i: it }); } } } macro_rules! par { () => { fl!(); let mut x = Block::new(if cur.is_empty() { B::Gap } else { B::P }); x.runs = std::mem::take(&mut cur); out.push(x); } } macro_rules! put { ($c:expr) => { if !skip { fb!(); sb.push($c); } } }
    let mut i = 0; while i < s.len() { let c = s[i]; i += 1; match c {
        b'{' => { fl!(); st.push((skip, b, it, uc)); } b'}' => { fl!(); if let Some(x) = st.pop() { (skip, b, it, uc) = x; } } b'\r' | b'\n' => {}
        b'\\' if i < s.len() => { let c = s[i]; i += 1; match c { b'\'' if i + 1 < s.len() => { if drop > 0 { drop -= 1; } else if !skip { if let Ok(v) = u8::from_str_radix(&String::from_utf8_lossy(&s[i..i + 2]), 16) { by.push(v); } } i += 2; } b'\\' | b'{' | b'}' => put!(c as char), b'~' => put!('\u{a0}'), b'*' => skip = true,
            c if c.is_ascii_alphabetic() => { let a = i - 1; while i < s.len() && s[i].is_ascii_alphabetic() { i += 1; } let w = std::str::from_utf8(&s[a..i]).unwrap_or(""); let n0 = i; if i < s.len() && s[i] == b'-' { i += 1; } while i < s.len() && s[i].is_ascii_digit() { i += 1; } let n: Option<i32> = std::str::from_utf8(&s[n0..i]).ok().and_then(|x| x.parse().ok()); if i < s.len() && s[i] == b' ' { i += 1; }
                match w { "fonttbl" | "colortbl" | "stylesheet" | "info" | "pict" | "header" | "footer" | "listtable" | "object" => skip = true, "par" | "line" | "sect" | "page" | "row" if !skip => { par!(); } "tab" | "cell" if !skip => { fb!(); sb.push_str("    "); } "b" => { fl!(); b = n != Some(0); } "i" => { fl!(); it = n != Some(0); } "plain" => { fl!(); b = false; it = false; } "uc" => uc = n.unwrap_or(1).max(0) as usize, "bin" => i += n.unwrap_or(0).max(0) as usize, "u" if !skip => { put!(char::from_u32(n.unwrap_or(63) as i16 as u16 as u32).unwrap_or('?')); drop = uc; } "emdash" => put!('—'), "endash" => put!('–'), "lquote" | "rquote" => put!('’'), "ldblquote" => put!('“'), "rdblquote" => put!('”'), _ => {} } } _ => {} } }
        c => if !skip { if drop > 0 { drop -= 1; } else { by.push(c); } } } } par!(); Doc { blocks: out, ..Default::default() }
}
/// Чистый текст — для поиска по содержимому. f возвращает true, если нашлось.
pub fn texts(p: &str, f: &mut dyn FnMut(&str) -> bool) -> bool {
    let l = p.to_lowercase(); if l.ends_with(".pdf") { return crate::pdf::Pdf::open(p, None).is_ok_and(|d| (0..d.pages.len()).any(|i| f(&d.text(i)))); }
    if [".xlsx", ".xlsm", ".pptx", ".ods", ".odp"].iter().any(|e| l.ends_with(e)) { let Ok(mut z) = open_zip(p) else { return false }; for i in 0..z.len() { let n = z.by_index_raw(i).map(|f| decode_name(f.name_raw())).unwrap_or_default(); if !n.ends_with(".xml") || !(n.contains("sharedStrings") || n.contains("slides/slide") || n == "content.xml" || n.contains("worksheets/")) { continue; } let mut b = vec![]; if z.by_index(i).ok().and_then(|f| f.take(200 << 20).read_to_end(&mut b).ok()).is_none() { continue; } let mut t = String::new(); markup(&decode(&b), || false, |e| match e { Ev::Text(x) => t += &x, Ev::Tag(x) if x.close && matches!(x.n, "si" | "p" | "c" | "is") => t.push('\n'), _ => {} }); if f(&t) { return true; } } return false; }
    load(p).is_ok_and(|d| d.blocks.iter().any(|b| !b.runs.is_empty() && f(&b.text())))
}

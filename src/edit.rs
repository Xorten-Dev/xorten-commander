//! Простой редактор текста. Главное правило: файл сохраняется в той же кодировке и с теми же концами строк.
use crate::{app::*, docs, gfx::*, model::*, settings::*, sys, viewer::IntoUs};
use egui::{self, *, containers::scroll_area::{ScrollBarVisibility, ScrollSource}, text::{CCursor, CCursorRange}, widgets::text_edit::TextEditState};
use encoding_rs::{Encoding, UTF_16BE, UTF_16LE, UTF_8};
use std::io::Write;
const LIMIT: u64 = 2 << 20;
type Stamp = Option<(std::time::SystemTime, u64)>;
#[derive(PartialEq, Clone, Copy)] enum Ask { No, Close, Changed, Utf8 }
#[derive(PartialEq, Clone, Copy, Debug)] pub enum Eol { Crlf, Lf, Cr }
/// Содержимое файла вместе с тем, как оно было записано.
pub struct Text { pub text: String, pub enc: &'static Encoding, pub bom: bool, pub eol: Eol, pub mixed: bool }
pub struct Edit { path: String, t: Text, orig: String, stamp: Stamp, ask: Ask, then_close: bool, err: String, first: bool, find: String, find_focus: bool, goto: Option<(usize, usize)>, again: Option<(usize, usize)>, off: Vec2, set: bool, at: (usize, usize) }

fn stamp(p: &str) -> Stamp { std::fs::metadata(sys::long(p)).ok().and_then(|m| Some((m.modified().ok()?, m.len()))) }
/// Текст в байты. None: в этой кодировке нет каких-то букв.
pub fn encode(t: &str, enc: &'static Encoding, bom: bool) -> Option<Vec<u8>> {
    let mut v = vec![]; if enc == UTF_16LE || enc == UTF_16BE { let le = enc == UTF_16LE; if bom { v.extend(if le { [0xFF, 0xFE] } else { [0xFE, 0xFF] }); } for u in t.encode_utf16() { v.extend(if le { u.to_le_bytes() } else { u.to_be_bytes() }); } return Some(v); }
    if enc == UTF_8 { if bom { v.extend([0xEF, 0xBB, 0xBF]); } v.extend(t.as_bytes()); return Some(v); } let (b, _, bad) = enc.encode(t); if bad { None } else { Some(b.into_owned()) }
}
pub fn parse(b: &[u8]) -> Result<Text, String> {
    let no = || tr!("Это не текстовый файл, редактировать его здесь нельзя.", "This isn't a text file, so it can't be edited here.").to_string();
    let mut enc = docs::encoding(b); let bom = b.starts_with(&[0xEF, 0xBB, 0xBF]) || b.starts_with(&[0xFF, 0xFE]) || b.starts_with(&[0xFE, 0xFF]); let body = if !bom { b } else if enc == UTF_8 { &b[3..] } else { &b[2..] };
    let mut s = enc.decode_without_bom_handling_and_without_replacement(body); if s.is_none() && enc == UTF_8 && !bom { enc = encoding_rs::WINDOWS_1251; s = enc.decode_without_bom_handling_and_without_replacement(body); } let s = s.ok_or_else(no)?.into_owned();
    // файл обязан собираться обратно байт в байт, иначе сохранение его испортит
    if s.contains('\0') || encode(&s, enc, bom).as_deref() != Some(b) { return Err(no()); }
    let crlf = s.matches("\r\n").count(); let lf = s.matches('\n').count() - crlf; let cr = s.matches('\r').count() - crlf; let eol = if crlf + lf + cr == 0 { if cfg!(windows) { Eol::Crlf } else { Eol::Lf } } else if crlf >= lf && crlf >= cr { Eol::Crlf } else if lf >= cr { Eol::Lf } else { Eol::Cr };
    let mixed = [crlf, lf, cr].iter().filter(|n| **n > 0).count() > 1; let text = if crlf + cr > 0 { s.replace("\r\n", "\n").replace('\r', "\n") } else { s }; Ok(Text { text, enc, bom, eol, mixed })
}
impl Text { pub fn bytes(&self) -> Option<Vec<u8>> { let t = match self.eol { Eol::Lf => self.text.clone(), Eol::Crlf => self.text.replace('\n', "\r\n"), Eol::Cr => self.text.replace('\n', "\r") }; encode(&t, self.enc, self.bom) } }
pub fn load(p: &str) -> Result<Edit, String> {
    let st = stamp(p); if st.is_some_and(|x| x.1 > LIMIT) { return Err(tf!("Файл больше {}. Откройте его внешней программой.", "The file is larger than {}. Open it in an external program.", fmt::size(LIMIT as i64))); }
    let t = parse(&std::fs::read(sys::long(p)).map_err(|e| io_ru(&e))?)?; Ok(Edit { path: p.into(), orig: t.text.clone(), t, stamp: st, ask: Ask::No, then_close: false, err: String::new(), first: true, find: String::new(), find_focus: false, goto: None, again: None, off: Vec2::ZERO, set: false, at: (1, 1) })
}
impl Edit {
    pub fn dirty(&self) -> bool { self.t.text != self.orig }
    pub fn want_close(&mut self) -> bool { if self.dirty() { self.ask = Ask::Close; false } else { true } }
    /// true: записано.
    fn save(&mut self, force: bool) -> bool {
        self.err.clear(); self.ask = Ask::No; if !force && stamp(&self.path) != self.stamp { self.ask = Ask::Changed; return false; } let Some(b) = self.t.bytes() else { self.ask = Ask::Utf8; return false };
        // пишем в тот же файл, а не подменяем новым: права, скрытость и прочие свойства остаются
        let r = std::fs::OpenOptions::new().write(true).create(true).truncate(true).open(sys::long(&self.path)).and_then(|mut f| { f.write_all(&b)?; f.sync_all() });
        match r { Ok(()) => { self.stamp = stamp(&self.path); self.orig = self.t.text.clone(); self.t.mixed = false; true } Err(e) => { self.err = tf!("Не удалось сохранить: {}", "Couldn't save: {}", io_ru(&e)); false } }
    }
    fn look(&mut self, from: usize) { let low = |s: &str| s.chars().map(|c| c.to_lowercase().next().unwrap_or(c)).collect::<Vec<char>>(); let (t, q) = (low(&self.t.text), low(&self.find)); if q.is_empty() || t.len() < q.len() { return; } let n = t.len() - q.len() + 1; if let Some(k) = (0..n).map(|k| (from + k) % n).find(|k| t[*k..].starts_with(&q)) { self.goto = Some((k, k + q.len())); self.err.clear(); } else { self.err = tr!("Не найдено", "Not found").into(); } }
}
impl App {
    pub fn can_edit(&self, p: &str) -> bool { editable(p) && !std::path::Path::new(p).starts_with(App::temp()) }
    pub fn edit_file(&mut self, p: &str) { let p = p.to_string(); self.bg(move || load(&p), |a, r| match r { Ok(e) => a.ask(Dlg::Edit(Box::new(e))), Err(e) => a.toast(e) }); }
    /// Файл, выбранный в списке или открытый в просмотре.
    pub fn edit_sel(&mut self) { let p = &self.panes[self.act]; let f = if p.mode == crate::pane::Mode::Reading { p.view.path.clone() } else { match p.chosen()[..] { [x] if !x.dir && x.real() => Some(x.path.clone()), _ => None } }; if let Some(f) = f.filter(|f| !std::path::Path::new(f).starts_with(App::temp())) { if editable(&f) || !opens_inside(&f) { self.edit_file(&f); } } }
    /// Содержимое окна редактора. true: закрыть.
    pub fn edit_ui(&mut self, ui: &mut Ui, r: Rect, e: &mut Edit, top: bool) -> bool {
        let s = sk(); let id = Id::new("xc-edit"); let bh = s.f + 16.0; let mut close = false; let mut save = None; let (ks, kf, kn, ent, fire) = if top { ui.input(|x| (x.modifiers.ctrl && x.key_pressed(Key::S), x.modifiers.ctrl && x.key_pressed(Key::F), x.key_pressed(Key::F3), x.key_pressed(Key::Enter), x.modifiers.ctrl && x.key_pressed(Key::F4))) } else { Default::default() };
        if ks { save = Some((false, false)); } if fire { close = e.want_close(); }
        // верх: перенос строк и поиск
        let wrap = st().edit_wrap; let fw = 230f32.min(r.width() * 0.45); let fr = Rect::from_min_size(pos2(r.right() - fw, r.top()), vec2(fw, bh)); if check(ui, "ed-w", Rect::from_min_size(r.min, vec2(r.width() - fw - 10.0, bh)), tr!("Переносить строки", "Wrap lines"), wrap) { edit(|s| s.edit_wrap = !s.edit_wrap); self.save_soon(); }
        let ff = std::mem::take(&mut e.find_focus) || kf; let q = self.edit_field(ui, "ed-f", fr, &mut e.find, tr!("Найти (Ctrl+F)", "Find (Ctrl+F)"), ff, ff, s.f); let cur = TextEditState::load(ui.ctx(), id).and_then(|x| x.cursor.char_range()).map(|c| c.sorted_cursors()[1].index.into_us()).unwrap_or(0); if q.lost_focus() && ent || kn { e.look(cur); }
        // низ: вопрос или сообщение, под ним кнопки
        let asking = e.ask != Ask::No; let bot = Rect::from_min_max(pos2(r.left(), r.bottom() - bh), r.max); let msg = match e.ask { Ask::Close => tr!("Сохранить изменения?", "Save changes?").to_string(), Ask::Changed => tr!("Файл за это время изменила другая программа. Записать поверх?", "Another program has changed this file meanwhile. Overwrite it?").into(), Ask::Utf8 => tf!("В кодировке {} нет некоторых из этих букв. Сохранить в UTF-8?", "Some of these characters don't exist in {}. Save as UTF-8?", e.t.enc.name()), Ask::No => e.err.clone() };
        let mh = if msg.is_empty() { 0.0 } else { let g = wrapped(ui.painter(), &msg, s.f, if asking { s.text } else { s.danger }, r.width(), 3, false); let h = g.size().y + 8.0; ui.painter().galley(pos2(r.left(), bot.top() - h), g, s.text); h };
        let mut x = r.right(); let mut b = |ui: &Ui, t: &str, kind: u8| { let w = (width(ui.painter(), t) + 28.0).max(96.0); x -= w; let hit = push_btn(ui, ("ed-b", t), Rect::from_min_size(pos2(x, bot.top()), vec2(w, bh)), t, kind, false); x -= 8.0; hit };
        match e.ask {
            Ask::No => { if b(ui, tr!("Закрыть", "Close"), 0) { close = e.want_close(); } if b(ui, tr!("Сохранить", "Save"), 1) { save = Some((false, false)); } }
            a => { if b(ui, tr!("Отмена", "Cancel"), 0) { e.ask = Ask::No; e.then_close = false; } match a { Ask::Close => { if b(ui, tr!("Не сохранять", "Don't save"), 0) { close = true; } if b(ui, tr!("Сохранить", "Save"), 1) { save = Some((false, true)); } } Ask::Changed => if b(ui, tr!("Записать поверх", "Overwrite"), 2) { save = Some((true, e.then_close)); }, _ => if b(ui, tr!("Сохранить в UTF-8", "Save as UTF-8"), 1) { e.t.enc = UTF_8; e.t.bom = false; save = Some((true, e.then_close)); } } }
        }
        let info = format!("{}{} · {}{} · {}", e.t.enc.name(), if e.t.bom && e.t.enc == UTF_8 { " BOM" } else { "" }, match e.t.eol { Eol::Crlf => "CRLF", Eol::Lf => "LF", Eol::Cr => "CR" }, if e.t.mixed { tr!(" (были разные)", " (mixed)") } else { "" }, tf!("строка {}, столбец {}", "line {}, column {}", e.at.0, e.at.1)); text(ui.painter(), Rect::from_min_max(bot.min, pos2(x, bot.bottom())), &info, s.f, s.muted, false, 0);
        // сам текст
        let area = Rect::from_min_max(pos2(r.left(), r.top() + bh + 8.0), pos2(r.right(), bot.top() - 10.0 - mh)); field(ui.painter(), area, false); let inn = area.shrink(2.0); let bw = bar_w(); let view = Rect::from_min_max(inn.min, inn.max - vec2(bw, if wrap { 0.0 } else { bw })); if view.height() < 20.0 { return close; }
        let mut cu = ui.new_child(UiBuilder::new().max_rect(view).id_salt("ed-a")); cu.set_clip_rect(view); let f = FontId::new(st().reader_font.clamp(10.0, 40.0) - 2.0, FontFamily::Name("mono".into())); if ui.rect_contains_pointer(view) { let z = ui.input(|x| x.zoom_delta()); if z != 1.0 { edit(|s| s.reader_font = (s.reader_font * z).clamp(10.0, 40.0)); self.save_soon(); } }
        let mut sa = ScrollArea::both().id_salt("ed-s").auto_shrink([false, false]).scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden).scroll_source(ScrollSource::MOUSE_WHEEL); if std::mem::take(&mut e.set) { sa = sa.scroll_offset(e.off); }
        let first = std::mem::take(&mut e.first); let goto = e.goto.take(); let again = e.again.take(); if first || goto.is_some() || again.is_some() { let (a, z) = goto.or(again).unwrap_or((0, 0)); let mut t = TextEditState::load(ui.ctx(), id).filter(|_| !first).unwrap_or_default(); t.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(a), CCursor::new(z)))); t.store(ui.ctx(), id); }
        let wrap_w = if wrap { view.width() } else { f32::INFINITY }; let o = sa.show(&mut cu, |ui| { ui.set_clip_rect(view); TextEdit::multiline(&mut e.t.text).id(id).font(f).text_color(s.text).frame(egui::Frame::NONE.inner_margin(Margin::symmetric(8, 6))).lock_focus(true).desired_width(wrap_w).min_size(view.size()).show(ui) });
        if first || goto.is_some() { o.inner.response.response.request_focus(); e.again = goto; ui.ctx().request_repaint(); } // получая фокус, поле сбрасывает выделение, поэтому в следующем кадре ставим его ещё раз
        let (g, pos) = (&o.inner.galley, o.inner.galley_pos); if let Some(c) = o.inner.cursor_range { let l = g.layout_from_cursor(c.primary); let mut n = 1; for row in &g.rows[..l.row.min(g.rows.len())] { n += row.ends_with_newline as usize; } let mut col = l.column.into_us(); let mut k = l.row.min(g.rows.len()); while k > 0 && !g.rows[k - 1].ends_with_newline { k -= 1; col += g.rows[k].row.glyphs.len(); } e.at = (n, col + 1); }
        e.off = o.state.offset(); if let Some((a, _)) = goto { let c = g.pos_from_cursor(CCursor::new(a)).translate(pos.to_vec2()); let local = c.min - view.min + e.off; e.off = vec2((local.x - view.width() * 0.6).max(0.0), (local.y - view.height() * 0.4).max(0.0)); e.set = true; ui.ctx().request_repaint(); }
        let sz = o.content_size; let mut v = e.off.y; if scrollbar(ui, Id::new("ed-sv"), Rect::from_min_max(pos2(view.right(), view.top()), pos2(inn.right(), view.bottom())), &mut v, sz.y, view.height(), true) { e.off.y = v; e.set = true; ui.ctx().request_repaint(); } if !wrap { let mut v = e.off.x; if scrollbar(ui, Id::new("ed-sh"), Rect::from_min_max(pos2(view.left(), view.bottom()), pos2(view.right(), inn.bottom())), &mut v, sz.x, view.width(), false) { e.off.x = v; e.set = true; ui.ctx().request_repaint(); } }
        if let Some((force, then)) = save { e.then_close = then; if e.save(force) { close |= then; let p = e.path.clone(); self.touched(&parent_of(&p).unwrap_or_default(), None); for i in 0..self.panes.len() { let v = &self.panes[i].view; if v.path.as_ref() == Some(&p) { v.save_pos(); let pv = v.is_preview(); self.view_open(i, &p, pv, None); } } } } close
    }
    pub fn edit_title(e: &Edit) -> String { format!("{}{}", if e.dirty() { "● " } else { "" }, name_of(&e.path)) }
    /// Закрывают программу, а в редакторе несохранённый текст: сначала спрашиваем.
    pub fn edit_blocks_exit(d: &mut Dlg) -> bool { if let Dlg::Edit(e) = d { !e.want_close() } else { false } }
}
pub fn esc(e: &mut Edit) -> bool { if e.ask != Ask::No { e.ask = Ask::No; e.then_close = false; false } else { e.want_close() } }

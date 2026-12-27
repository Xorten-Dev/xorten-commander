//! Простой редактор текста, работает прямо внутри окна. Главное правило: файл сохраняется в той же кодировке и с теми же концами строк.
use crate::{app::*, docs, gfx::*, model::*, pane::Mode, settings::*, sys, viewer::IntoUs};
use egui::{self, *, containers::scroll_area::{ScrollBarVisibility, ScrollSource}, text::{CCursor, CCursorRange}, widgets::text_edit::TextEditState};
use encoding_rs::{Encoding, UTF_16BE, UTF_16LE, UTF_8};
use std::io::Write;
const LIMIT: u64 = 2 << 20;
type Stamp = Option<(std::time::SystemTime, u64)>;
#[derive(PartialEq, Clone, Copy)] enum Ask { No, Close, Changed, Utf8 }
#[derive(PartialEq, Clone, Copy, Debug)] pub enum Eol { Crlf, Lf, Cr }
/// Что сделать, когда человек ответит на вопрос о сохранении.
type Then = Box<dyn FnOnce(&mut App) + Send>;
/// Содержимое файла вместе с тем, как оно было записано.
pub struct Text { pub text: String, pub enc: &'static Encoding, pub bom: bool, pub eol: Eol, pub mixed: bool }
pub struct Edit { path: String, t: Text, orig: String, stamp: Stamp, ask: Ask, then_close: bool, then: Option<Then>, from_list: bool, frac: f32, err: String, first: bool, find: String, find_on: bool, find_focus: bool, refocus: bool, had: u8, goto: Option<(usize, usize)>, again: Option<(usize, usize)>, off: Vec2, set: bool, at: (usize, usize) }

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
    let t = parse(&std::fs::read(sys::long(p)).map_err(|e| io_ru(&e))?)?; Ok(Edit { path: p.into(), orig: t.text.clone(), t, stamp: st, ask: Ask::No, then_close: false, then: None, from_list: false, frac: 0.0, err: String::new(), first: true, find: String::new(), find_on: false, find_focus: false, refocus: false, had: 0, goto: None, again: None, off: Vec2::ZERO, set: false, at: (1, 1) })
}
impl Edit {
    pub fn dirty(&self) -> bool { self.t.text != self.orig }
    pub fn want_close(&mut self) -> bool { if self.dirty() { self.ask = Ask::Close; false } else { true } }
    fn no_ask(&mut self) { self.ask = Ask::No; self.then = None; self.then_close = false; self.refocus = true; }
    /// true: записано.
    fn save(&mut self, force: bool) -> bool {
        self.err.clear(); self.ask = Ask::No; if !force && stamp(&self.path) != self.stamp { self.ask = Ask::Changed; return false; } let Some(b) = self.t.bytes() else { self.ask = Ask::Utf8; return false };
        // пишем в тот же файл, а не подменяем новым: права, скрытость и прочие свойства остаются
        let r = std::fs::OpenOptions::new().write(true).create(true).truncate(true).open(sys::long(&self.path)).and_then(|mut f| { f.write_all(&b)?; f.sync_all() });
        match r { Ok(()) => { self.stamp = stamp(&self.path); self.orig = self.t.text.clone(); self.t.mixed = false; true } Err(e) => { self.err = tf!("Не удалось сохранить: {}", "Couldn't save: {}", io_ru(&e)); false } }
    }
    fn look(&mut self, from: usize) { let low = |s: &str| s.chars().map(|c| c.to_lowercase().next().unwrap_or(c)).collect::<Vec<char>>(); let (t, q) = (low(&self.t.text), low(&self.find)); if q.is_empty() || t.len() < q.len() { return; } let n = t.len() - q.len() + 1; if let Some(k) = (0..n).map(|k| (from + k) % n).find(|k| t[*k..].starts_with(&q)) { self.goto = Some((k, k + q.len())); self.err.clear(); } else { self.err = tr!("Не найдено", "Not found").into(); } }
}
pub fn edit_id(i: usize) -> Id { Id::new(("xc-edit", i)) }
fn find_id(i: usize) -> (&'static str, usize) { ("ed-f", i) }
impl App {
    pub fn can_edit(&self, p: &str) -> bool { editable(p) && !std::path::Path::new(p).starts_with(App::temp()) }
    /// Включает правку в окне i: либо поверх открытого в нём просмотра, либо вместо списка файлов.
    pub fn edit_file(&mut self, i: usize, p: &str) {
        let q = p.to_string(); if !self.ed_gate(i, move |a| a.edit_file(i, &q)) { return; } let p = p.to_string();
        self.bg(move || { let e = load(&p); (p, e) }, move |a, (p, r)| { let mut e = match r { Ok(e) => e, Err(e) => return a.toast(e) }; let v = &a.panes[i]; if v.view.edit.is_some() { return; } let shown = v.mode != Mode::Files && v.view.path.as_ref() == Some(&p); if v.mode != Mode::Files && !shown { return; }
            if shown { e.frac = a.panes[i].view.doc_frac(); } else { e.from_list = true; let v = &mut a.panes[i]; v.view.info("", None); v.view.path = Some(p.clone()); v.mode = Mode::Reading; } a.panes[i].view.edit = Some(Box::new(e)); });
    }
    /// Файл, выбранный в списке или открытый в просмотре.
    pub fn edit_sel(&mut self) { let i = self.act; let p = &self.panes[i]; let f = if p.mode == Mode::Reading { p.view.path.clone() } else { match p.chosen()[..] { [x] if !x.dir && x.real() => Some(x.path.clone()), _ => None } }; if let Some(f) = f.filter(|f| !std::path::Path::new(f).starts_with(App::temp())) { if editable(&f) || !opens_inside(&f) { self.edit_file(i, &f); } } }
    /// Окно i хотят занять другим. true: можно. Если в нём несохранённый текст, сначала спрашиваем, а `then` выполнится после ответа.
    pub fn ed_gate(&mut self, i: usize, then: impl FnOnce(&mut App) + Send + 'static) -> bool { let v = &mut self.panes[i].view; let Some(e) = &mut v.edit else { return true }; if !e.dirty() { v.edit = None; return true; } e.ask = Ask::Close; e.then = Some(Box::new(then)); self.ctx.request_repaint(); false }
    /// Клавиши сейчас принадлежат редактору.
    pub fn ed_keys(&self) -> bool { self.panes[self.act].view.edit.is_some() || self.ed_focused() }
    fn ed_focused(&self) -> bool { let f = self.ctx.memory(|m| m.focused()); f.is_some() && (0..self.panes.len()).any(|i| self.panes[i].view.edit.is_some() && (f == Some(edit_id(i)) || f == Some(Id::new(find_id(i))))) }
    /// Программу закрывают, а где-то есть несохранённый текст: спрашиваем и закрываем уже после ответа.
    pub fn ed_blocks_exit(&mut self) -> bool { for i in 0..self.panes.len() { if self.panes[i].view.edit.as_ref().is_some_and(|e| e.dirty()) { self.ed_gate(i, |a| a.ctx.send_viewport_cmd(ViewportCommand::Close)); return true; } } false }
    /// Окно i в режиме правки.
    pub fn edit_ui(&mut self, ui: &mut Ui, i: usize, r: Rect) {
        let Some(mut e) = self.panes[i].view.edit.take() else { return }; let s = sk(); let id = edit_id(i); let pt = ui.painter().clone(); let bh = s.f + 15.0; let mut close = false; let mut save = None;
        let foc = ui.memory(|m| m.focused()); let had = e.had; let in_find = foc == Some(Id::new(find_id(i))) || foc.is_none() && had == 2; let mine = self.idle() && (foc == Some(id) || in_find || foc.is_none() && (self.act == i || had > 0)) // Esc снимает фокус с поля раньше, чем мы сюда попали, поэтому помним прошлый кадр
           ;
        let (ks, kf, kn, ent, esc) = if mine { ui.input(|x| (x.modifiers.ctrl && x.key_pressed(Key::S), x.modifiers.ctrl && x.key_pressed(Key::F), x.key_pressed(Key::F3), x.key_pressed(Key::Enter), x.key_pressed(Key::Escape))) } else { Default::default() }; if ks { save = Some((false, false)); }
        // шапка: назад, имя, кнопки
        let head = Rect::from_min_size(r.min, vec2(r.width(), 36.0)); if !s.retro() { fill(&pt, head, s.bg); } let y = head.center().y; let dirty = e.dirty(); let wrap = st().edit_wrap; let mut x = r.right() - 5.0;
        let t = tr!("Сохранить", "Save"); let w = width(&pt, t) + 24.0; if r.width() > w + 230.0 { x -= w; if dirty { if push_btn(ui, ("ed-s", i), Rect::from_min_size(pos2(x, y - 13.0), vec2(w, 26.0)), t, 1, false) { save = Some((false, false)); } } else { text(&pt, Rect::from_min_size(pos2(x, y - 13.0), vec2(w, 26.0)), t, s.f, s.muted, false, 2); } x -= 4.0; }
        let mut b = |n: &'static str, ic: &str, on: bool, off: bool, tip: &str| { x -= 30.0; button(ui, ("ed-h", i, n), Rect::from_center_size(pos2(x + 15.0, y), vec2(30.0, 30.0)), Btn { icon: ic, on, off, size: 19.0, ..Default::default() }, tip) };
        if r.width() <= w + 230.0 && b("s", "save", false, !dirty, tr!("Сохранить (Ctrl+S)", "Save (Ctrl+S)")) { save = Some((false, false)); } if b("f", "search", e.find_on, false, tr!("Найти (Ctrl+F)", "Find (Ctrl+F)")) { if e.find_on { e.find_on = false; } else { e.find_on = true; e.find_focus = true; } } if r.width() > 220.0 && b("w", "wrap", wrap, false, tr!("Переносить длинные строки", "Wrap long lines")) { edit(|s| s.edit_wrap = !s.edit_wrap); self.save_soon(); }
        if button(ui, ("ed-b", i), Rect::from_center_size(pos2(r.left() + 18.0, y), vec2(30.0, 30.0)), Btn { icon: "back", size: 19.0, ..Default::default() }, tr!("Закончить правку (Esc)", "Finish editing (Esc)")) { close = e.want_close(); }
        text(&pt, Rect::from_min_max(pos2(r.left() + 40.0, r.top()), pos2(x - 6.0, head.bottom())), &format!("{}{}", if dirty { "● " } else { "" }, name_of(&e.path)), s.f, s.text, false, 0); let mut top = head.bottom();
        // поиск
        if kf { e.find_on = true; e.find_focus = true; } let cur = TextEditState::load(ui.ctx(), id).and_then(|x| x.cursor.char_range()).map(|c| c.sorted_cursors()[1].index.into_us()).unwrap_or(0); let mut esc_find = false;
        if e.find_on { let row = Rect::from_min_size(pos2(r.left(), top), vec2(r.width(), bh + 6.0)); if !s.retro() { fill(&pt, row, s.bg); } let ff = std::mem::take(&mut e.find_focus); let fr = Rect::from_min_size(pos2(r.left() + 6.0, top), vec2(r.width() - 74.0, bh)); let q = self.edit_field(ui, find_id(i), fr, &mut e.find, tr!("Найти в тексте", "Find in text"), ff, ff, s.f);
            if button(ui, ("ed-n", i), Rect::from_min_size(pos2(r.right() - 64.0, top), vec2(30.0, bh)), Btn { icon: "down", ..Default::default() }, tr!("Дальше (F3)", "Next (F3)")) || q.lost_focus() && ent { e.look(cur); } if button(ui, ("ed-q", i), Rect::from_min_size(pos2(r.right() - 34.0, top), vec2(30.0, bh)), Btn { icon: "close", ..Default::default() }, tr!("Закрыть поиск (Esc)", "Close search (Esc)")) || esc && in_find { e.find_on = false; e.refocus = true; esc_find = true; } top = row.bottom(); }
        if kn { if e.find.is_empty() { e.find_on = true; e.find_focus = true; } else { e.look(cur); } }
        if esc && !esc_find { if e.ask != Ask::No { e.no_ask(); } else { close = e.want_close(); if !close { e.refocus = true; } } }
        // вопрос или сообщение и кнопки ответа, которые переносятся в узком окне
        let msg = match e.ask { Ask::Close => tr!("Сохранить изменения?", "Save changes?").to_string(), Ask::Changed => tr!("Файл за это время изменила другая программа. Записать поверх?", "Another program has changed this file meanwhile. Overwrite it?").into(), Ask::Utf8 => tf!("В кодировке {} нет некоторых из этих букв. Сохранить в UTF-8?", "Some of these characters don't exist in {}. Save as UTF-8?", e.t.enc.name()), Ask::No => e.err.clone() };
        if !msg.is_empty() { let asking = e.ask != Ask::No; let g = wrapped(&pt, &msg, s.f, if asking { s.text } else { s.danger }, r.width() - 20.0, 4, false);
            let btns: Vec<(u8, &str, u8)> = match e.ask { Ask::No => vec![], Ask::Close => vec![(1, tr!("Сохранить", "Save"), 1), (2, tr!("Не сохранять", "Don't save"), 0), (0, tr!("Отмена", "Cancel"), 0)], Ask::Changed => vec![(3, tr!("Записать поверх", "Overwrite"), 2), (0, tr!("Отмена", "Cancel"), 0)], Ask::Utf8 => vec![(4, tr!("Сохранить в UTF-8", "Save as UTF-8"), 1), (0, tr!("Отмена", "Cancel"), 0)] };
            let mut at = vec2(10.0, 6.0 + g.size().y + 6.0); let mut rs = vec![]; for (_, t, _) in &btns { let w = width(&pt, t) + 24.0; if at.x > 10.0 && at.x + w > r.width() - 8.0 { at = vec2(10.0, at.y + bh + 6.0); } rs.push(Rect::from_min_size(pos2(r.left(), top) + at, vec2(w, bh))); at.x += w + 8.0; } let h = if btns.is_empty() { g.size().y + 12.0 } else { at.y + bh + 8.0 };
            let bar = Rect::from_min_size(pos2(r.left(), top), vec2(r.width(), h)); if !s.retro() { fill(&pt, bar, s.bg); } pt.galley(bar.min + vec2(10.0, 6.0), g, s.text); top = bar.bottom();
            for ((n, t, k), q) in btns.iter().zip(rs) { if push_btn(ui, ("ed-a", i, *n), q, t, *k, false) { match n { 0 => e.no_ask(), 1 => save = Some((false, true)), 2 => close = true, 3 => save = Some((true, e.then_close)), _ => { e.t.enc = UTF_8; e.t.bom = false; save = Some((true, e.then_close)); } } e.refocus = true; } } }
        // нижняя строка
        let bot = Rect::from_min_max(pos2(r.left(), r.bottom() - 26.0), r.max); if !s.retro() { hl(&pt, r.left(), r.right(), top, s.border); top += 1.0; fill(&pt, bot, s.bg); hl(&pt, r.left(), r.right(), bot.top(), s.border); }
        let at = tf!("строка {}, столбец {}", "line {}, column {}", e.at.0, e.at.1); let enc = format!("{}{} · {}{}", e.t.enc.name(), if e.t.bom && e.t.enc == UTF_8 { " BOM" } else { "" }, match e.t.eol { Eol::Crlf => "CRLF", Eol::Lf => "LF", Eol::Cr => "CR" }, if e.t.mixed { tr!(" (были разные)", " (mixed)") } else { "" }); let in_b = bot.shrink2(vec2(10.0, 0.0)); let w = text(&pt, in_b, &at, s.f, s.muted, false, 0); if width(&pt, &enc) + w + 20.0 < in_b.width() { text(&pt, in_b, &enc, s.f, s.muted, false, 1); }
        // сам текст
        let area = Rect::from_min_max(pos2(r.left(), top), pos2(r.right(), bot.top())); let inn = if s.retro() { let a = area.shrink2(vec2(3.0, 0.0)); field(&pt, a, false); a.shrink(2.0) } else { fill(&pt, area, s.panel); area }; let bw = bar_w(); let f = FontId::new(st().reader_font.clamp(10.0, 40.0), FontFamily::Name("mono".into()));
        // полоса с номерами строк; в совсем узком окне её нет, чтобы осталось место тексту
        let lines = e.t.text.bytes().filter(|b| *b == b'\n').count() + 1; let gw = if inn.width() < 200.0 { 0.0 } else { let n = "0".repeat(lines.to_string().len().max(2)); (pt.layout_no_wrap(n, f.clone(), s.muted).size().x + 18.0).round() }; let gut = Rect::from_min_max(inn.min, pos2(inn.left() + gw, inn.bottom()));
        let view = Rect::from_min_max(pos2(gut.right(), inn.top()), inn.max - vec2(bw, if wrap { 0.0 } else { bw }));
        if view.height() > 20.0 && view.width() > 40.0 {
            let mut cu = ui.new_child(UiBuilder::new().max_rect(view).id_salt(("ed-a", i))); cu.set_clip_rect(view); if ui.rect_contains_pointer(view) { let z = ui.input(|x| x.zoom_delta()); if z != 1.0 { edit(|s| s.reader_font = (s.reader_font * z).clamp(10.0, 40.0)); self.save_soon(); } }
            let mut sa = ScrollArea::both().id_salt(("ed-s", i)).auto_shrink([false, false]).scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden).scroll_source(ScrollSource::MOUSE_WHEEL); let first = std::mem::take(&mut e.first); if std::mem::take(&mut e.set) || first { sa = sa.scroll_offset(if first { Vec2::ZERO } else { e.off }); }
            let goto = e.goto.take(); let again = e.again.take(); if first || goto.is_some() || again.is_some() { let (a, z) = goto.or(again).unwrap_or((0, 0)); let mut t = TextEditState::load(ui.ctx(), id).filter(|_| !first).unwrap_or_default(); t.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(a), CCursor::new(z)))); t.store(ui.ctx(), id); }
            let wrap_w = if wrap { view.width() } else { f32::INFINITY }; let o = sa.show(&mut cu, |ui| { ui.set_clip_rect(view); TextEdit::multiline(&mut e.t.text).id(id).font(f.clone()).text_color(s.text).frame(egui::Frame::NONE.inner_margin(Margin::symmetric(14, 10))).lock_focus(true).desired_width(wrap_w).min_size(view.size()).show(ui) });
            if first || goto.is_some() || std::mem::take(&mut e.refocus) && self.idle() { o.inner.response.response.request_focus(); e.again = goto.or(again); ui.ctx().request_repaint(); } // получая фокус, поле сбрасывает выделение, поэтому в следующем кадре ставим его ещё раз
            let (g, pos) = (&o.inner.galley, o.inner.galley_pos); if let Some(c) = o.inner.cursor_range { let l = g.layout_from_cursor(c.primary); let mut n = 1; for row in &g.rows[..l.row.min(g.rows.len())] { n += row.ends_with_newline as usize; } let mut col = l.column.into_us(); let mut k = l.row.min(g.rows.len()); while k > 0 && !g.rows[k - 1].ends_with_newline { k -= 1; col += g.rows[k].row.glyphs.len(); } e.at = (n, col + 1); }
            e.off = o.state.offset(); let sz = o.content_size; if let Some((a, _)) = goto { let c = g.pos_from_cursor(CCursor::new(a)).translate(pos.to_vec2()); let local = c.min - view.min + e.off; e.off = vec2((local.x - view.width() * 0.6).max(0.0), (local.y - view.height() * 0.4).max(0.0)); e.set = true; ui.ctx().request_repaint(); }
            if gw > 0.0 {
                let gp = pt.with_clip_rect(gut.intersect(pt.clip_rect())); fill(&gp, gut, s.bg); fill(&gp, Rect::from_min_max(pos2(gut.right() - 1.0, gut.top()), gut.max), s.border);
                // щелчок по номеру выделяет всю строку
                let q = ui.interact(gut, Id::new(("ed-g", i)), Sense::click()); let hit = if q.clicked() { q.interact_pointer_pos().map(|p| p.y) } else { None }; let (mut n, mut ch, mut start, mut pick) = (0, 0usize, true, None::<(usize, usize)>);
                for (k, row) in g.rows.iter().enumerate() { let t = pos.y + row.min_y(); let b = pos.y + row.max_y(); if start { n += 1; } let from = ch; ch += row.char_count_including_newline().into_us();
                    if start && b >= gut.top() && t <= gut.bottom() { let l = gp.layout_no_wrap(n.to_string(), f.clone(), if n == e.at.0 { s.text } else { s.muted }); gp.galley(pos2(gut.right() - 9.0 - l.size().x, t), l, s.muted); }
                    if start && pick.is_some_and(|x| x.1 == usize::MAX) { pick = pick.map(|x| (x.0, from)); } if start && hit.is_some_and(|y| y >= t && (y < b || g.rows[k..].iter().skip_while(|r| !r.ends_with_newline).nth(1).is_some_and(|r| y < pos.y + r.min_y()))) { pick = Some((from, usize::MAX)); } start = row.ends_with_newline; }
                if let Some((a, z)) = pick { e.again = Some((a, z.min(ch))); e.refocus = true; ui.ctx().request_repaint(); }
            }
            // правку начинаем с того места, где человек читал
            if first && e.frac > 0.0 { let y = (sz.y * e.frac).min((sz.y - view.height()).max(0.0)); e.off = vec2(0.0, y); e.set = true; let c = g.cursor_from_pos(vec2(0.0, y + 4.0)).index.into_us(); e.again = Some((c, c)); } if !first { e.frac = if sz.y > 0.0 { e.off.y / sz.y } else { 0.0 }; }
            let mut v = e.off.y; if scrollbar(ui, Id::new(("ed-sv", i)), Rect::from_min_max(pos2(view.right(), view.top()), pos2(inn.right(), view.bottom())), &mut v, sz.y, view.height(), true) { e.off.y = v; e.set = true; ui.ctx().request_repaint(); } if !wrap { let mut v = e.off.x; if scrollbar(ui, Id::new(("ed-sh", i)), Rect::from_min_max(pos2(view.left(), view.bottom()), pos2(view.right(), inn.bottom())), &mut v, sz.x, view.width(), false) { e.off.x = v; e.set = true; ui.ctx().request_repaint(); } }
        }
        if let Some((force, then)) = save { e.then_close = then; if e.save(force) { close |= then; let p = e.path.clone(); self.touched(&parent_of(&p).unwrap_or_default(), None);
            for k in 0..self.panes.len() { let v = &self.panes[k].view; if k != i && v.edit.is_none() && v.path.as_ref() == Some(&p) { v.save_pos(); let pv = v.is_preview(); self.view_open(k, &p, pv, None); } } } }
        let foc = ui.memory(|m| m.focused()); e.had = if foc == Some(id) { 1 } else if foc == Some(Id::new(find_id(i))) { 2 } else { 0 };
        if !close { self.panes[i].view.edit = Some(e); return; }
        // правка закончена: дальше то, ради чего спрашивали, иначе назад к просмотру или к списку
        ui.memory_mut(|m| m.surrender_focus(id)); if let Some(f) = e.then.take() { return f(self); } if e.from_list { return self.close_reading(i); } let pv = self.panes[i].view.is_preview(); let p = e.path.clone(); self.view_open(i, &p, pv, None); self.panes[i].view.frac = Some(e.frac); if pv { self.update_preview(); }
    }
}

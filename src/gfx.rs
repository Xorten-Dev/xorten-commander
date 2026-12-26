//! Скины и рисование: цвета, рельеф, текст, значки кнопок и типов файлов.
use crate::model::Kind;
use egui::{self, *, epaint::{Mesh, Shape, StrokeKind, text::{LayoutJob, TextWrapping}}};
use std::{cell::RefCell, collections::HashMap, sync::{Arc, RwLock}};

#[derive(Clone, Copy, Debug)]
pub struct Skin { pub id: u8, pub bg: Color32, pub panel: Color32, pub field: Color32, pub text: Color32, pub muted: Color32, pub border: Color32, pub accent: Color32, pub accent_text: Color32, pub hover: Color32, pub sel: Color32, pub sel_text: Color32, pub sel_dim: Color32, pub stripe: Color32, pub title: Color32, pub title_text: Color32, pub btn: Color32, pub danger: Color32, pub alt: Color32, pub r: f32, pub f: f32, pub row: f32 }
pub const fn c(h: u32) -> Color32 { Color32::from_rgb((h >> 16) as u8, (h >> 8) as u8, h as u8) }
pub fn ca(h: u32, a: u8) -> Color32 { let k = c(h); Color32::from_rgba_unmultiplied(k.r(), k.g(), k.b(), a) }
fn make(id: &str, dark: bool) -> Skin {
    match id {
        "win95" => Skin { id: 1, bg: c(0xC0C0C0), panel: c(0xC0C0C0), field: c(0xF8FCF9), text: c(0), muted: c(0x4A4A52), border: c(0x606068), accent: c(0x28345F), accent_text: c(0xFFFFFF), hover: Color32::TRANSPARENT, sel: c(0xB3C2EE), sel_text: c(0), sel_dim: c(0xCACAD2), stripe: c(0x4F7DF0), title: c(0x0B0D16), title_text: c(0xFFFFFF), btn: c(0xC0C0C0), danger: c(0xA32020), alt: c(0xE6EBEB), r: 0.0, f: 13.0, row: 22.0 },
        "commander" => Skin { id: 2, bg: c(0x000A5C), panel: c(0x00107A), field: c(0x000F75), text: c(0xA8FAFA), muted: c(0x8FD3EC), border: c(0x3FB9C9), accent: c(0x12A5A5), accent_text: c(0x00083F), hover: ca(0x4FE0C0, 42), sel: c(0x17A3A3), sel_text: c(0x00062E), sel_dim: c(0x2B4FC0), stripe: c(0xFFF05A), title: c(0x00073F), title_text: c(0xFFF05A), btn: c(0x0A1E95), danger: c(0xFF7A6B), alt: c(0x001C96), r: 0.0, f: 14.0, row: 23.0 },
        _ if dark => Skin { id: 0, bg: c(0x14171A), panel: c(0x1C2024), field: c(0x22272C), text: c(0xFFFFFF), muted: c(0xC6CDD3), border: c(0x4A545C), accent: c(0xE8A33D), accent_text: c(0x1B1407), hover: ca(0xFFFFFF, 18), sel: ca(0xE8A33D, 66), sel_text: c(0xFFFFFF), sel_dim: ca(0xFFFFFF, 28), stripe: c(0xFFB648), title: c(0x14171A), title_text: c(0xC9CFD4), btn: c(0x2A3036), danger: c(0xF0776A), alt: c(0x252B30), r: 6.0, f: 13.0, row: 27.0 },
        _ => Skin { id: 0, bg: c(0xB9B9BD), panel: c(0xECECEE), field: c(0xFFFFFF), text: c(0x000000), muted: c(0x26262C), border: c(0x6C6C76), accent: c(0x35437A), accent_text: c(0xFFFFFF), hover: ca(0, 20), sel: ca(0x4A66C8, 61), sel_text: c(0x000000), sel_dim: ca(0, 30), stripe: c(0x4F7DF0), title: c(0x14161F), title_text: c(0xFFFFFF), btn: c(0xD2D2D6), danger: c(0xA32020), alt: c(0xD5D6DB), r: 4.0, f: 13.0, row: 27.0 },
    }
}
static SK: RwLock<Option<Skin>> = RwLock::new(None);
thread_local! { static LIST: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }
/// Пока жив этот знак, текст рисуется шрифтом списка файлов. Остальная программа выбранный шрифт не берёт.
pub struct ListFont(bool); impl Drop for ListFont { fn drop(&mut self) { LIST.set(self.0); } }
pub fn list_font() -> ListFont { ListFont(LIST.replace(true)) }
pub fn sk() -> Skin { let mut s = SK.read().unwrap().unwrap_or_else(|| make("modern", true)); if LIST.get() { let c = crate::settings::st(); if c.font_size > 0.0 { s.f = c.font_size; } else if !win_text() && s.id == 0 { s.f = 13.5; } s.row = s.row.max((s.f * 1.65).round());
    // заметность полос: 0 — их нет, 1 — как задумано в стиле, 3 — втрое сильнее
    let (a, b) = (if s.retro() { s.field } else { s.panel }.to_array(), s.alt.to_array()); let m = |i: usize| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * c.zebra).round().clamp(0.0, 255.0) as u8; s.alt = Color32::from_rgb(m(0), m(1), m(2)); } s }
impl Skin {
    pub fn retro(&self) -> bool { self.id == 1 } pub fn tui(&self) -> bool { self.id == 2 } pub fn cr(&self) -> CornerRadius { CornerRadius::same(self.r as u8) } pub fn crs(&self) -> CornerRadius { CornerRadius::same((self.r * 0.7) as u8) }
    pub fn fam(&self, bold: bool) -> FontFamily { let l = LIST.get(); FontFamily::Name(match (self.id, bold) { (1, false) if l => "lr", (1, true) if l => "lrb", (2, false) if l => "lc", (2, true) if l => "lcb", (_, false) if l => "lm", _ if l => "lmb", (1, false) => "r", (1, true) => "rb", (2, false) => "c", (2, true) => "cb", (_, false) => "m", _ => "mb" }.into()) } }

pub fn apply(ctx: &Context, id: &str, dark: bool, scale: f32) {
    let s = make(id, dark); let cfg = crate::settings::st(); let win = gdi_text(s.id); *SK.write().unwrap() = Some(s); ctx.set_zoom_factor(scale);
    #[cfg(windows)] { use epaint::text::{FontPriority, GlyphRasterizer}; let light = s.text.r() < 100; let (s_id, lists) = (s.id, cfg.win_text); let own = cfg.font.clone(); ctx.set_glyph_rasterizers(if !win { vec![] } else { vec![GlyphRasterizer::new(format!("gdi {own} {light} {} {}", s.id, cfg.win_text), move |q| crate::win::glyph(q, &own, light, s_id != 1, lists)).with_priority(FontPriority::Highest)] }); }
    ctx.all_styles_mut(|st| {
        let v = &mut st.visuals; v.dark_mode = s.panel.r() < 100; v.override_text_color = Some(s.text); v.text_options.color_transfer_function = if win { epaint::FontColorTransferFunction::Off } else if v.dark_mode { epaint::FontColorTransferFunction::DARK_MODE_DEFAULT } else { epaint::FontColorTransferFunction::Gamma(0.8) }; v.panel_fill = s.bg; v.window_fill = s.panel; v.window_stroke = Stroke::new(1.0, s.border); v.window_corner_radius = s.cr(); v.menu_corner_radius = s.cr(); v.window_shadow = Shadow::NONE; v.popup_shadow = if s.retro() { Shadow { offset: [2, 2], blur: 0, spread: 0, color: Color32::from_black_alpha(80) } } else { Shadow { offset: [0, 5], blur: 14, spread: 0, color: Color32::from_black_alpha(90) } };
        v.selection.bg_fill = if s.id == 0 { s.accent.gamma_multiply(0.5) } else { s.sel }; v.selection.stroke = Stroke::new(1.0, s.sel_text); v.text_cursor.stroke = Stroke::new(1.6, s.text); v.extreme_bg_color = s.field; v.weak_text_color = Some(s.muted); st.interaction.tooltip_delay = 0.55; st.spacing.menu_margin = Margin::symmetric(8, 5);
        for (_, f) in st.text_styles.iter_mut() { *f = FontId::new(s.f, s.fam(false)); }
    });
}
/// Есть ли на экране буквы, нарисованные Windows: интерфейс современного стиля и Commander всегда, списки по выбору.
pub fn gdi_text(id: u8) -> bool { cfg!(windows) && (id != 1 || crate::settings::st().win_text) }
/// Рисует ли буквы в списках файлов сама Windows (ClearType, как в Проводнике), а не программа.
pub fn win_text() -> bool { cfg!(windows) && crate::settings::st().win_text }
/// Шрифты берём из системы; запасные для редких письменностей egui найдёт сам.
pub fn fonts() -> FontDefinitions {
    let mut d = FontDefinitions::default(); let dir = if cfg!(windows) { format!("{}\\Fonts\\", std::env::var("SystemRoot").unwrap_or("C:\\Windows".into())) } else { String::new() }; let lib = "/usr/share/fonts/truetype/liberation2/Liberation"; let fira = "/usr/share/fonts/truetype/firacode/FiraCode-";
    let sets: [(&str, Vec<String>); 10] = if cfg!(windows) { [("m", vec!["segoeui.ttf"]), ("mb", vec!["segoeuib.ttf"]), ("r", vec!["tahoma.ttf", "micross.ttf"]), ("rb", vec!["tahomabd.ttf"]), ("c", vec!["consola.ttf"]), ("cb", vec!["consolab.ttf"]), ("mono", vec!["consola.ttf"]), ("serif", vec!["georgia.ttf", "cambria.ttc"]), ("serifb", vec!["georgiab.ttf"]), ("serifi", vec!["georgiai.ttf"])].map(|(k, v)| (k, v.into_iter().map(|f| format!("{dir}{f}")).collect())) }
        else { [("m", format!("{lib}Sans-Regular.ttf")), ("mb", format!("{lib}Sans-Bold.ttf")), ("r", format!("{lib}Sans-Regular.ttf")), ("rb", format!("{lib}Sans-Bold.ttf")), ("c", format!("{fira}Regular.ttf")), ("cb", format!("{fira}Bold.ttf")), ("mono", format!("{lib}Mono-Regular.ttf")), ("serif", format!("{lib}Serif-Regular.ttf")), ("serifb", format!("{lib}Serif-Bold.ttf")), ("serifi", format!("{lib}Serif-Italic.ttf"))].map(|(k, v)| (k, vec![v])) };
    let own = crate::settings::st().font.clone(); let mut own_f: [Option<String>; 2] = [None, None]; if !own.is_empty() { for (i, b) in [false, true].into_iter().enumerate() { if let Some((data, index)) = crate::sys::font_data(&own, b) { let n = format!("own{i}"); let mut f = FontData::from_owned(data); f.index = index; d.font_data.insert(n.clone(), Arc::new(f)); own_f[i] = Some(n); } } }
    let base = d.families[&FontFamily::Proportional].clone(); let mut seen: HashMap<String, String> = HashMap::new(); let mut first = None;
    for (k, files) in sets { let mut l = vec![]; for f in files { if let Some(n) = seen.get(&f) { l.push(n.clone()); break; } if let Ok(b) = std::fs::read(&f) { d.font_data.insert(f.clone(), Arc::new(FontData::from_owned(b))); seen.insert(f.clone(), f.clone()); l.push(f); break; } } if k == "m" { first = l.first().cloned(); } if let Some(m) = &first { if !l.contains(m) { l.push(m.clone()); } } l.extend(base.iter().cloned()); if ["m", "mb", "r", "rb", "c", "cb"].contains(&k) { let mut o = l.clone(); if let Some(n) = &own_f[k.ends_with('b') as usize] { o.insert(0, n.clone()); } d.families.insert(FontFamily::Name(format!("l{k}").into()), o); } d.families.insert(FontFamily::Name(k.into()), l.clone()); if k == "m" { d.families.insert(FontFamily::Proportional, l); } else if k == "mono" { d.families.insert(FontFamily::Monospace, l); } } d
}

// ---------- текст ----------
pub fn gal(p: &Painter, s: &str, size: f32, col: Color32, bold: bool, max: f32) -> Arc<Galley> { let bold = bold && size < 11.0; let mut j = LayoutJob::simple_singleline(s.to_string(), FontId::new(size, sk().fam(bold)), col); if max.is_finite() { j.wrap = TextWrapping::truncate_at_width(max.max(1.0)); } p.layout_job(j) }
pub fn wrapped(p: &Painter, s: &str, size: f32, col: Color32, w: f32, rows: usize, center: bool) -> Arc<Galley> { let mut j = LayoutJob::simple(s.to_string(), FontId::new(size, sk().fam(false)), col, w.max(10.0)); j.wrap.max_rows = rows; j.halign = if center { Align::Center } else { Align::Min }; p.layout_job(j) }
pub fn width(p: &Painter, s: &str) -> f32 { gal(p, s, sk().f, Color32::WHITE, false, f32::INFINITY).size().x }
/// Строка, выровненная по вертикали в прямоугольнике. al: 0 слева, 1 справа, 2 по центру.
pub fn text(p: &Painter, r: Rect, s: &str, size: f32, col: Color32, bold: bool, al: u8) -> f32 { let g = gal(p, s, size, col, bold, r.width()); let w = g.size().x; let x = match al { 1 => r.right() - w, 2 => r.center().x - w / 2.0, _ => r.left() }; p.galley(pos2(x, r.center().y - g.size().y / 2.0), g, col); w }
// ---------- фигуры ----------
pub fn grad(p: &Painter, r: Rect, stops: &[(f32, Color32)], horiz: bool) { let mut m = Mesh::default(); for (k, col) in stops { let (a, b) = if horiz { let x = r.left() + r.width() * k; (pos2(x, r.top()), pos2(x, r.bottom())) } else { let y = r.top() + r.height() * k; (pos2(r.left(), y), pos2(r.right(), y)) }; m.colored_vertex(a, *col); m.colored_vertex(b, *col); } for i in 0..stops.len() as u32 - 1 { let q = i * 2; m.add_triangle(q, q + 1, q + 2); m.add_triangle(q + 1, q + 2, q + 3); } p.add(Shape::mesh(m)); }
pub fn vgrad(p: &Painter, r: Rect, a: u32, b: u32) { grad(p, r, &[(0.0, c(a)), (1.0, c(b))], false) }
pub fn fill(p: &Painter, r: Rect, col: Color32) { p.rect_filled(r, 0.0, col); }
/// Прямоугольник в точках экрана: рисуется без размытия при любом масштабе.
pub fn dots(p: &Painter, x: i32, y: i32, w: i32, h: i32, col: Color32) { let k = p.pixels_per_point(); let r = Rect::from_min_size(pos2(x as f32 / k, y as f32 / k), vec2(w as f32 / k, h as f32 / k)); let mut m = Mesh::default(); m.add_colored_rect(r, col); p.add(Shape::mesh(m)); }
fn grid(p: &Painter, r: Rect) -> (i32, i32, i32, i32) { let k = p.pixels_per_point(); let f = |v: f32| (v * k).round() as i32; (f(r.left()), f(r.top()), f(r.right()), f(r.bottom())) }
/// Прямоугольник, края которого попадают ровно на точки экрана.
pub fn snap(p: &Painter, r: Rect) -> Rect { let k = p.pixels_per_point(); let (a, b, c, d) = grid(p, r); Rect::from_min_max(pos2(a as f32 / k, b as f32 / k), pos2(c as f32 / k, d as f32 / k)) }
pub fn stripe(p: &Painter, r: Rect, h: f32, col: Color32) { let (a, b, c, d) = grid(p, Rect::from_min_size(r.min, vec2(r.width(), h))); dots(p, a, b, c - a, d - b, col); }
/// Толщина «одной точки» при нынешнем масштабе.
fn unit(p: &Painter) -> i32 { (p.pixels_per_point() * 0.9).round().max(1.0) as i32 }
/// Квадрат с плюсом или минусом: рамка и знак строго по точкам, знак точно в середине.
pub fn plus_box(p: &Painter, c0: Pos2, size: f32, open: bool) {
    let k = p.pixels_per_point(); let t = ((size * k / 11.0).round() as i32).max(1); let mut n = (size * k).round() as i32; if (n - t) % 2 != 0 { n += 1; } let u = unit(p); let (x, y) = ((c0.x * k - n as f32 / 2.0).round() as i32, (c0.y * k - n as f32 / 2.0).round() as i32);
    dots(p, x, y, n, n, c(0x606068)); dots(p, x + u, y + u, n - 2 * u, n - 2 * u, Color32::WHITE); let g = (n as f32 * 0.24).round() as i32; let m = (n - t) / 2; dots(p, x + g, y + m, n - 2 * g, t, Color32::BLACK); if !open { dots(p, x + m, y + g, t, n - 2 * g, Color32::BLACK); }
}
/// Затемнение правого края заголовка: фон с разводами виден, но кнопки на нём читаются.
pub fn shade(p: &Painter, r: Rect, soft: f32) { let k = soft / r.width(); grad(p, r, &[(0.0, Color32::TRANSPARENT), (k, Color32::from_black_alpha(165)), (1.0, Color32::from_black_alpha(190))], true) }
pub fn hl(p: &Painter, x0: f32, x1: f32, y: f32, col: Color32) { let (a, b, z, _) = grid(p, Rect::from_min_max(pos2(x0, y), pos2(x1, y + 1.0))); dots(p, a, b, z - a, unit(p), col) }
fn edge(p: &Painter, k: i32, r: Rect, a: Color32, b: Color32) { let u = unit(p); let (x0, y0, x1, y1) = grid(p, r); let (x0, y0, x1, y1) = (x0 + k * u, y0 + k * u, x1 - k * u, y1 - k * u); dots(p, x0, y0, x1 - x0, u, a); dots(p, x0, y0, u, y1 - y0, a); dots(p, x0, y1 - u, x1 - x0, u, b); dots(p, x1 - u, y0, u, y1 - y0, b); }
/// Рельеф ретро-скина.
pub fn bevel(p: &Painter, r: Rect, up: bool, thin: bool) { let (line, lite, soft, mid) = (c(0x303034), c(0xFFFFFF), c(0x808084), c(0x78787C)); if up { edge(p, 0, r, lite, if thin { mid } else { line }); if !thin { edge(p, 1, r, c(0xD8D8D8), soft); } } else { edge(p, 0, r, mid, lite); if !thin { edge(p, 1, r, line, soft); } } }
/// Выпуклая кнопка: ровный цвет без переливов, объём дают только края.
pub fn push(p: &Painter, r: Rect, down: bool) { let r = snap(p, r); fill(p, r, if down { c(0xA6A6AA) } else { c(0xC6C6C8) }); bevel(p, r, !down, false); }
pub fn bar(p: &Painter, r: Rect) { fill(p, r, c(0xC4C4C6)); bevel(p, r, true, true); }
/// Тёмный заголовок с синими разводами.
pub fn marble(p: &Painter, r: Rect) { grad(p, r, &[(0.0, c(0x0A0B12)), (0.16, c(0x101424)), (0.27, c(0x2A3E78)), (0.36, c(0x141A30)), (0.5, c(0x0C0E18)), (0.62, c(0x33498C)), (0.7, c(0x18203C)), (0.82, c(0x0D101C)), (0.92, c(0x283A70)), (1.0, c(0x10131F))], true) }
/// Панель: в ретро вдавленная, в остальных с тонкой линией. Возвращает внутренность.
pub fn frame(p: &Painter, r: Rect, f: Color32, sunken: bool, line: Color32) -> Rect { let s = sk(); if s.retro() { fill(p, r, f); bevel(p, r, !sunken, false); r.shrink(2.0) } else { p.rect(r, 0.0, f, Stroke::new(1.0, line), StrokeKind::Inside); r.shrink(1.0) } }
pub fn field(p: &Painter, r: Rect, focus: bool) { let s = sk(); if s.retro() { fill(p, r, s.field); bevel(p, r, false, false); } else { p.rect(r, s.cr(), s.field, Stroke::new(1.0, if focus { s.accent } else { s.border }), StrokeKind::Inside); } }

// ---------- элементы ----------
pub struct Btn<'a> { pub icon: &'a str, pub text: &'a str, pub on: bool, pub off: bool, pub size: f32, pub tint: Option<Color32> }
impl Default for Btn<'_> { fn default() -> Self { Btn { icon: "", text: "", on: false, off: false, size: 20.0, tint: None } } }
pub fn btn_w(p: &Painter, b: &Btn) -> f32 { if b.text.is_empty() { b.size + 11.0 } else { width(p, b.text) + if b.icon.is_empty() { 16.0 } else { b.size + 19.0 } } }
/// Плоская кнопка: рельеф или подсветка появляются при наведении.
pub fn button(ui: &Ui, id: impl std::hash::Hash + std::fmt::Debug, r: Rect, b: Btn, tip: &str) -> bool {
    let s = sk(); let p = ui.painter(); let resp = ui.interact(r, Id::new(id), Sense::click()); let (over, down) = (resp.hovered() && !b.off, resp.is_pointer_button_down_on() && !b.off); let mut fg = b.tint.unwrap_or(s.text); if b.off { fg = fg.gamma_multiply(0.4); }
    if s.retro() { if b.on || down { push(p, r, true); } else if over { push(p, r, false); } } else if b.on { p.rect_filled(r, s.crs(), if s.tui() { s.accent } else { s.sel }); if s.tui() { fg = s.accent_text; } } else if over { p.rect_filled(r, s.crs(), s.hover); }
    let d = if s.retro() && down { 1.0 } else { 0.0 }; if b.text.is_empty() { glyph(p, b.icon, Rect::from_center_size(r.center() + vec2(d, d), Vec2::splat(b.size)), fg); } else { let mut x = r.left() + 7.0 + d; if !b.icon.is_empty() { glyph(p, b.icon, Rect::from_min_size(pos2(x, r.center().y - b.size / 2.0 + d), Vec2::splat(b.size)), fg); x += b.size + 6.0; } else { x += 1.0; } text(p, Rect::from_min_max(pos2(x, r.top() + d), pos2(r.right() - 2.0, r.bottom() + d)), b.text, s.f, fg, false, 0); }
    let hit = resp.clicked() && !b.off; if !tip.is_empty() { resp.on_hover_text(tip); } hit
}
/// Кнопка диалога. kind: 0 обычная, 1 главная, 2 опасная.
pub fn push_btn(ui: &Ui, id: impl std::hash::Hash + std::fmt::Debug, r: Rect, t: &str, kind: u8, left: bool) -> bool {
    let s = sk(); let p = ui.painter(); let q = ui.interact(r, Id::new(id), Sense::click()); let down = q.is_pointer_button_down_on(); let mut fg = if kind == 2 { s.danger } else { s.text }; let mut d = 0.0;
    if s.retro() { // как в старых системах: главная кнопка отличается чёрной рамкой, а не заливкой
        let mut r = snap(p, r); if kind == 1 { fill(p, r, Color32::BLACK); r = r.shrink(unit(p) as f32 / p.pixels_per_point()); } push(p, r, down); if q.hovered() && !down { fill(p, r.shrink(2.0), c(0xD2D2D5)); } if down { d = 1.0; } }
    else { let f = if kind == 1 { fg = s.accent_text; s.accent } else { s.field }; p.rect(r, s.cr(), f, Stroke::new(1.0, if kind == 1 { s.accent } else { s.border }), StrokeKind::Inside); if q.hovered() { p.rect_filled(r, s.cr(), if kind == 1 { Color32::from_white_alpha(28) } else { s.hover }); } }
    text(p, r.shrink2(vec2(10.0, 0.0)).translate(vec2(d, d)), t, s.f, fg, false, if left { 0 } else { 2 }); q.clicked()
}
/// Поле со стрелкой: стрелка на своей выпуклой кнопке, видно, что список раскрывается.
pub fn drop_field(ui: &Ui, id: Id, r: Rect, t: &str) -> bool {
    let s = sk(); let p = ui.painter(); let q = ui.interact(r, id, Sense::click()); let down = q.is_pointer_button_down_on(); field(p, r, q.hovered()); let b = Rect::from_min_max(pos2(r.right() - r.height() + 2.0, r.top() + 2.0), r.max - vec2(2.0, 2.0)); let m = b.center() + if down { vec2(1.0, 1.0) } else { Vec2::ZERO };
    if s.retro() { push(p, b, down); } else { p.rect_filled(b, s.crs(), if q.hovered() { s.sel } else { s.hover }); } p.add(Shape::convex_polygon(vec![m + vec2(-4.0, -2.0), m + vec2(4.0, -2.0), m + vec2(0.0, 2.5)], s.text, Stroke::NONE)); text(p, Rect::from_min_max(pos2(r.left() + 8.0, r.top()), pos2(b.left() - 4.0, r.bottom())), t, s.f, s.text, false, 0); q.clicked()
}
pub fn check(ui: &Ui, id: impl std::hash::Hash + std::fmt::Debug, r: Rect, t: &str, v: bool) -> bool {
    let s = sk(); let p = ui.painter(); let q = ui.interact(r, Id::new(id), Sense::click()); let b = snap(p, Rect::from_center_size(pos2(r.left() + 8.0, r.center().y), Vec2::splat(16.0))); let hot = q.hovered();
    if s.retro() { // вдавленное поле и плотная галочка по клеточкам
        fill(p, b, if q.is_pointer_button_down_on() { c(0xD8DCE2) } else { s.field }); bevel(p, b, false, false); if v { let l = ["........#", ".......##", "#.....###", "##...###.", "###.###..", ".#####...", "..###....", "...#....."]; let (x0, y0, x1, y1) = grid(p, b); let u = ((x1 - x0) / 13).max(1); let (x, y) = (x0 + (x1 - x0 - 9 * u) / 2, y0 + (y1 - y0 - 8 * u) / 2); for (j, t) in l.iter().enumerate() { for (i, k) in t.chars().enumerate() { if k == '#' { dots(p, x + i as i32 * u, y + j as i32 * u, u, u, Color32::BLACK); } } } } }
    else { // включённая галочка залита цветом: видно с одного взгляда
        p.rect(b, if s.tui() { 0.0 } else { 4.0 }, if v { s.accent } else { s.field }, Stroke::new(if hot && !v { 1.5 } else { 1.0 }, if v || hot { s.accent } else { s.border }), StrokeKind::Inside); if v { let o = b.min.to_vec2(); p.add(Shape::line(vec![pos2(4.0, 8.4) + o, pos2(7.0, 11.4) + o, pos2(12.2, 5.0) + o], Stroke::new(2.0, s.accent_text))); } }
    text(p, Rect::from_min_max(pos2(r.left() + 25.0, r.top()), r.max), t, s.f, s.text, false, 0); q.clicked()
}
/// Полоса прокрутки. Возвращает true, если положение поменяли мышью.
pub fn scrollbar(ui: &Ui, id: Id, r: Rect, v: &mut f32, content: f32, view: f32, vertical: bool) -> bool {
    let s = sk(); let p = ui.painter(); let max = (content - view).max(0.0); if max < 0.5 { return false; } let ax = |a: Pos2| if vertical { a.y } else { a.x }; let mk = |a: f32, b: f32| if vertical { Rect::from_min_max(pos2(r.left(), a), pos2(r.right(), b)) } else { Rect::from_min_max(pos2(a, r.top()), pos2(b, r.bottom())) }; let (mut a, mut b) = (ax(r.min), ax(r.max)); let old = *v; let w = if vertical { r.width() } else { r.height() };
    let u = unit(p); let k = p.pixels_per_point(); let up = u as f32 / k; let r = snap(p, r);
    if s.retro() { // тёмная рамка вокруг всей полосы и тёмные линии между стрелками, ползунком и дорожкой
        fill(p, r, c(0x2C2C36)); let n = w - 2.0 * up; for (j, at, back) in [(0, a + up, true), (1, b - 2.0 * (n + up), true), (2, b - n - up, false)] {
            let q = if vertical { Rect::from_min_size(pos2(r.left() + up, at), vec2(n, n)) } else { Rect::from_min_size(pos2(at, r.top() + up), vec2(n, n)) }; let z = ui.interact(q, id.with(j), Sense::click_and_drag()); let down = z.is_pointer_button_down_on(); cell(p, q, if down { 0xACACB2 } else { 0xC8C8CA }, !down); if down { *v += if back { -8.0 } else { 8.0 }; ui.ctx().request_repaint(); }
            let m = q.center(); let d = if back { -2.0 } else { 2.0 }; let t = if vertical { vec![m + vec2(-3.5, -d), m + vec2(3.5, -d), m + vec2(0.0, d)] } else { vec![m + vec2(-d, -3.5), m + vec2(-d, 3.5), m + vec2(d, 0.0)] }; p.add(Shape::convex_polygon(t, Color32::BLACK, Stroke::NONE));
        } a += n + 2.0 * up; b -= 2.0 * (n + up) + up; let t = if vertical { Rect::from_min_max(pos2(r.left() + up, a), pos2(r.right() - up, b)) } else { Rect::from_min_max(pos2(a, r.top() + up), pos2(b, r.bottom() - up)) }; cell(p, t, 0x9B9BA4, false); }
    let len = ((b - a) * view / content).max(26.0).min(b - a); let pos = a + (b - a - len) * (*v / max).clamp(0.0, 1.0); let resp = ui.interact(mk(a, b), id, Sense::click_and_drag()); let grab = id.with("grab");
    if let Some(m) = resp.interact_pointer_pos() { let m = ax(m); if resp.is_pointer_button_down_on() { let off = ui.data(|d| d.get_temp::<f32>(grab)); let off = off.unwrap_or_else(|| { let o = if m >= pos && m <= pos + len { m - pos } else { len / 2.0 }; ui.data_mut(|d| d.insert_temp(grab, o)); o }); *v = (m - off - a) / (b - a - len).max(1.0) * max; } } else { ui.data_mut(|d| d.remove::<f32>(grab)); }
    *v = v.clamp(0.0, max); let pos = a + (b - a - len) * (*v / max); let t = mk(pos, pos + len); let hot = resp.hovered() || resp.dragged(); if s.retro() { let e = snap(p, if vertical { Rect::from_min_max(pos2(r.left() + up, t.top()), pos2(r.right() - up, t.bottom())) } else { Rect::from_min_max(pos2(t.left(), r.top() + up), pos2(t.right(), r.bottom() - up)) }); fill(p, if vertical { e.expand2(vec2(0.0, up)) } else { e.expand2(vec2(up, 0.0)) }, c(0x2C2C36)); let t = e; cell(p, t, if hot { 0xD8D8DC } else { 0xC8C8CA }, true);
        // насечки посередине плашки, как на старых полосах прокрутки
        if len > 34.0 { let (x0, y0, x1, y1) = grid(p, t); let u = unit(p); for k in -1..=1 { if vertical { let y = (y0 + y1) / 2 + k * 3 * u; dots(p, x0 + 4 * u, y, x1 - x0 - 8 * u, u, c(0x5A5A60)); dots(p, x0 + 4 * u, y + u, x1 - x0 - 8 * u, u, Color32::WHITE); } else { let x = (x0 + x1) / 2 + k * 3 * u; dots(p, x, y0 + 4 * u, u, y1 - y0 - 8 * u, c(0x5A5A60)); dots(p, x + u, y0 + 4 * u, u, y1 - y0 - 8 * u, Color32::WHITE); } } } }
    else { let line = if vertical { Rect::from_min_size(r.min, vec2(1.0, r.height())) } else { Rect::from_min_size(r.min, vec2(r.width(), 1.0)) }; fill(p, r, s.bg); fill(p, line, s.border); let t = if vertical { t.shrink2(vec2(2.5, 1.0)) } else { t.shrink2(vec2(1.0, 2.5)) }; let light = s.panel.r() > 100; p.rect_filled(t, if s.tui() { 0.0 } else { 3.0 }, if s.tui() { if hot { s.stripe } else { s.accent } } else if light { if hot { c(0x15151A) } else { c(0x4A4A54) } } else if hot { c(0xE6EAED) } else { c(0x8D979F) }); } (*v - old).abs() > 0.01
}
/// Клетка полосы прокрутки: ровный цвет, светлая кромка слева и сверху, серая справа и снизу.
fn cell(p: &Painter, r: Rect, col: u32, up: bool) { let r = snap(p, r); fill(p, r, c(col)); if up { edge(p, 0, r, Color32::WHITE, c(0x9A9AA2)); } }
pub fn bar_w() -> f32 { if sk().retro() { 17.0 } else { 12.0 } }

// ---------- значки ----------
thread_local! { static TEX: RefCell<HashMap<(String, u32), TextureHandle>> = RefCell::new(HashMap::new()); }
pub fn raster(svg: &str, px: u32) -> ColorImage {
    let mut m = resvg::tiny_skia::Pixmap::new(px.max(1), px.max(1)).unwrap(); if let Ok(t) = resvg::usvg::Tree::from_str(svg, &Default::default(), &Default::default()) { let k = px as f32 / t.size().width(); resvg::render(&t, resvg::tiny_skia::Transform::from_scale(k, k), &mut m.as_mut()); } ColorImage::from_rgba_premultiplied([px as usize, px as usize], m.data())
}
fn tex(p: &Painter, key: &str, r: Rect, col: Color32, svg: impl FnOnce(f32) -> String) {
    let ppp = p.ctx().pixels_per_point(); let px = (r.width().min(r.height()) * ppp).round().clamp(4.0, 512.0) as u32; TEX.with(|t| { let mut t = t.borrow_mut(); if t.len() > 600 { t.clear(); } let h = t.entry((key.to_string(), px)).or_insert_with(|| p.ctx().load_texture(key, raster(&svg(px as f32), px), TextureOptions::LINEAR)); let z = px as f32 / ppp; let m = r.center() - Vec2::splat(z / 2.0); let m = pos2((m.x * ppp).round() / ppp, (m.y * ppp).round() / ppp); p.image(h.id(), Rect::from_min_size(m, Vec2::splat(z)), Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), col); });
}
fn glyph_path(n: &str) -> &'static str { match n {
    "back" => "M15,5 L8,12 L15,19", "fwd" => "M9,5 L16,12 L9,19", "up" => "M12,20 V5 M6,11 L12,5 L18,11", "refresh" => "M19,8 A8,8 0 1 0 20,13 M20,4 V9 H15", "search" => "M10.5,4 A6.5,6.5 0 1 0 10.5,17 A6.5,6.5 0 1 0 10.5,4 M15.5,15.5 L20.5,20.5", "eye" => "M2.5,12 C6,5.5 18,5.5 21.5,12 C18,18.5 6,18.5 2.5,12 Z M12,9 A3,3 0 1 0 12,15 A3,3 0 1 0 12,9", "gear" => "M4,7 H13 M18,7 H20 M4,17 H6 M11,17 H20 M15.5,4.5 A2.5,2.5 0 1 0 15.5,9.5 A2.5,2.5 0 1 0 15.5,4.5 M8.5,14.5 A2.5,2.5 0 1 0 8.5,19.5 A2.5,2.5 0 1 0 8.5,14.5",
    "newfolder" => "M12.5,18.5 H3 V5.5 H9 L11,8 H21 V11 P18,17.5 3.6", "copy" => "M8.5,8.5 H20 V20 H8.5 Z M15.5,8.5 V4 H4 V15.5 H8.5", "move" => "M3,12 H15 M11,7.5 L15.5,12 L11,16.5 M20,4 V20", "trash" => "M4,6.5 H20 M9,6.5 V4 H15 V6.5 M6,6.5 L7,20 H17 L18,6.5 M10,10.5 V16.5 M14,10.5 V16.5", "archive" => "M3.5,4 H20.5 V9 H3.5 Z M5,9 V20 H19 V9 M10,13 H14", "extract" => "M4,13 V20 H20 V13 M12,15 V4 M7.5,8.5 L12,4 L16.5,8.5", "row" => "M3,5 H21 V19 H3 Z M9,5 V19 M15,5 V19", "square" => "M3,5 H21 V19 H3 Z M12,5 V19 M3,12 H21",
    "vlarge" => "M4,4 H10.5 V10.5 H4 Z M13.5,4 H20 V10.5 H13.5 Z M4,13.5 H10.5 V20 H4 Z M13.5,13.5 H20 V20 H13.5 Z", "vsmall" => "M4,5 H7 V8 H4 Z M9.5,6.5 H12 M14,5 H17 V8 H14 Z M19,6.5 H21 M4,11 H7 V14 H4 Z M9.5,12.5 H12 M14,11 H17 V14 H14 Z M19,12.5 H21 M4,17 H7 V20 H4 Z M9.5,18.5 H12 M14,17 H17 V20 H14 Z M19,18.5 H21", "vlist" => "M4,6 H5.5 M8.5,6 H20 M4,10 H5.5 M8.5,10 H20 M4,14 H5.5 M8.5,14 H20 M4,18 H5.5 M8.5,18 H20", "vdetails" => "M3,5 H21 V19 H3 Z M3,9.5 H21 M3,14.2 H21 M11,5 V19 M16,5 V19",
    "close" => "M6,6 L18,18 M18,6 L6,18", "min" => "M6,17 H18", "max" => "M6,6 H18 V18 H6 Z", "restore" => "M8,8 V5 H19 V16 H16 M5,8 H16 V19 H5 Z", "lock" => "M5.5,10.5 H18.5 V20 H5.5 Z M8.5,10.5 V7.5 A3.5,3.5 0 0 1 15.5,7.5 V10.5 M12,14 V16.5", "unlock" => "M5.5,10.5 H18.5 V20 H5.5 Z M8.5,10.5 V6.5 A3.5,3.5 0 0 1 15,4.8 M12,14 V16.5", "star" => "M12,3.5 L14.6,9 L20.5,9.7 L16.1,13.8 L17.3,19.7 L12,16.7 L6.7,19.7 L7.9,13.8 L3.5,9.7 L9.4,9 Z", "plus" => "P12,12 7", "minus" => "M5,12 H19", "fit" => "M4,9 V4 H9 M15,4 H20 V9 M20,15 V20 H15 M9,20 H4 V15", "rotate" => "M20,12 A8,8 0 1 1 16,5 M12,4.5 H16.5 V9", "full" => "M14,4 H20 V10 M20,4 L13.5,10.5 M10,20 H4 V14 M4,20 L10.5,13.5", "toc" => "M4,6 H20 M7,12 H20 M7,18 H20", "check" => "M5,12 L10,17 L19,7",
    "cut" => "M6,15 A2.8,2.8 0 1 0 6,20.6 A2.8,2.8 0 1 0 6,15 M18,15 A2.8,2.8 0 1 0 18,20.6 A2.8,2.8 0 1 0 18,15 M7.8,15.8 L16.5,3.5 M16.2,15.8 L7.5,3.5", "paste" => "M8,5 H5 V20 H19 V5 H16 M9,3.5 H15 V7 H9 Z", "rename" => "M4,20 L5,15.5 L16,4.5 L19.5,8 L8.5,19 Z", "open" => "M13,4 H20 V11 M20,4 L11,13 M9,5 H4 V20 H19 V15", "info" => "M12,3.5 A8.5,8.5 0 1 0 12,20.5 A8.5,8.5 0 1 0 12,3.5 M12,11 V16 M12,7.5 V8.3", "skin" => "M12,3.5 A8.5,8.5 0 1 0 12,20.5 A8.5,8.5 0 1 0 12,3.5 M12,3.5 V20.5 M12,8 H18.5 M12,12 H20.3 M12,16 H18.5", "down" => "M6,9 L12,15 L18,9", "terminal" => "M3,5 H21 V19 H3 Z M6.5,9 L9.5,12 L6.5,15 M12,15 H16", "undo" => "M8,5 L4,9 L8,13 M4,9 H14 A5,5 0 0 1 14,19 H9", _ => "" } }
/// Подгоняет рисунок под точки экрана: прямые линии выходят чёткими, а не размытыми на две точки.
fn hint(d: &str, k: f32, w: f32) -> String {
    let odd = w as i32 % 2 == 1; let mid = if odd { (12.0 * k - 0.5).round() + 0.5 } else { (12.0 * k).round() }; let q = |v: f32| mid + ((v - 12.0) * k).round(); let mut o = String::new(); let (mut a, mut b) = ((0.0f32, 0.0f32), (0.0f32, 0.0f32)); // точка в исходной сетке и на экране
    let t: Vec<&str> = d.split_whitespace().collect(); let mut i = 0; let xy = |s: &str| { let (x, y) = s.split_once(',').unwrap_or(("0", "0")); (x.parse::<f32>().unwrap_or(0.0), y.parse::<f32>().unwrap_or(0.0)) };
    while i < t.len() { let (c, r) = t[i].split_at(1); match c {
        "M" | "L" => { a = xy(r); b = (q(a.0), q(a.1)); o += &format!("{c}{},{} ", b.0, b.1); } "H" => { a.0 = r.parse().unwrap_or(0.0); b.0 = q(a.0); o += &format!("H{} ", b.0); } "V" => { a.1 = r.parse().unwrap_or(0.0); b.1 = q(a.1); o += &format!("V{} ", b.1); }
        "A" => { let rr = xy(r).0; let e = xy(t[i + 4]); let f = (q(e.0), q(e.1)); let l = |a: (f32, f32), b: (f32, f32)| ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt(); let z = rr * l(b, f) / l(a, e).max(0.01); o += &format!("A{z},{z} {} {} {} {},{} ", t[i + 1], t[i + 2], t[i + 3], f.0, f.1); a = e; b = f; i += 4; }
        "P" => { let (x, y) = xy(r); let n = (t[i + 1].parse::<f32>().unwrap_or(3.0) * k).round().max(2.0); let (x, y) = (q(x), q(y)); o += &format!("M{},{y} H{} M{x},{} V{} ", x - n, x + n, y - n, y + n); i += 1; }
        "C" => { let v = [xy(r), xy(t[i + 1]), xy(t[i + 2])]; a = v[2]; b = (q(a.0), q(a.1)); o += &format!("C{},{} {},{} {},{} ", v[0].0 * k, v[0].1 * k, v[1].0 * k, v[1].1 * k, b.0, b.1); i += 2; } _ => { o += t[i]; o.push(' '); } } i += 1; } o
}
/// Цветные значки кнопок: обычно только в ретро, но набор можно выбрать в настройках.
pub fn colored() -> bool { match crate::settings::st().icon_set { 1 => true, 2 => false, _ => sk().retro() } }
pub fn glyph_svg(n: &str, px: f32, col: &str) -> String { if let Some(s) = color_svg(n, px).filter(|_| colored()) { return s.replace('@', if col == "#fff" { "#E6EAED" } else { "#1B1B22" }); } let w = (px / 14.5).round().max(1.0); format!(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {px} {px}" width="{px}" height="{px}"><path d="{}" fill="none" stroke="{col}" stroke-width="{w}" stroke-linecap="round" stroke-linejoin="round"/></svg>"##, hint(glyph_path(n), px / 24.0, w)) }
/// Объёмные значки кнопок: та же манера, что у папок и файлов в списках.
fn color_svg(n: &str, px: f32) -> Option<String> {
    let k = px / 32.0; let mut s = Svg { d: String::new(), b: String::new(), n: 0, w: (0.95 / k).max(1.0), k, big: px >= 30.0 }; let ink = "#17171F";
    let win = |s: &mut Svg| { s.part("#FFFFFF", "#D2D6E2", "M2.5,4 H29.5 V28 H2.5 Z"); s.part("#6D86D8", "#28345F", "M2.5,4 H29.5 V9.5 H2.5 Z"); };
    match n {
        "newfolder" => return Some(newfolder(px)), "trash" => return Some(kind_svg(Kind::Bin, px)), "archive" => return Some(kind_svg(Kind::Archive, px)), "star" => return Some(kind_svg(Kind::Star, px)), "open" => return Some(kind_svg(Kind::Folder, px)), "terminal" => return Some(kind_svg(Kind::Exe, px)),
        "copy" => { s.part("#F4F5FA", "#AEB3C4", "M3,2.5 H15 L19,6.5 V21 H3 Z"); s.part("#FFFFFF", "#CDD1DE", "M12,10 H23 L29,16 V29.5 H12 Z"); s.part("#E6E9F4", "#8C90A4", "M23,10 V16 H29 Z"); s.line("#35437A", "M15.5,19.5 H25 M15.5,23 H25 M15.5,26.3 H21.5", 1.7); }
        "move" => { s.part("#FFFFFF", "#C4C9D8", "M3,3 H14 L20,9 V29 H3 Z"); s.line("#8A8FA2", "M6.5,10 H12 M6.5,24.5 H15", 1.7); s.part("#7FA4FF", "#1D3FB0", "M9,14 H20 V8.5 L30.5,17.5 L20,26.5 V21 H9 Z"); }
        "extract" => { s.part("#D9A864", "#8A5A24", "M3,17 L6,13.5 H26 L29,17 V29.5 H3 Z"); s.part("#F2D4A0", "#C2904C", "M3,17 H29 V20.5 H3 Z"); s.part("#8BE37A", "#0F7A2E", "M16,1.8 L25.5,11.5 H20 V22 H12 V11.5 H6.5 Z"); }
        "eye" => { s.part("#FFFFFF", "#C3CCE4", "M1.8,16.5 C8,5.5 24,5.5 30.2,16.5 C24,27.5 8,27.5 1.8,16.5 Z"); s.part("#7FB0FF", "#1D3FA0", "M16,9.8 A6.7,6.7 0 1 0 16,23.2 A6.7,6.7 0 1 0 16,9.8"); s.flat(ink, "M16,13.2 A3.3,3.3 0 1 0 16,19.8 A3.3,3.3 0 1 0 16,13.2"); s.flat("#FFFFFF", "M13.6,11.8 A1.8,1.8 0 1 0 13.6,15.4 A1.8,1.8 0 1 0 13.6,11.8"); }
        "search" => { s.part("#C98A4A", "#6B3A12", "M18.8,21.8 L22,18.6 L30.5,27 L27,30.5 Z"); s.part("#FFFFFF", "#8C93A8", "M13,2 A11,11 0 1 0 13,24 A11,11 0 1 0 13,2"); s.part("#E4F2FF", "#7DB2EE", "M13,5.4 A7.6,7.6 0 1 0 13,20.6 A7.6,7.6 0 1 0 13,5.4"); s.line("#FFFFFF", "M8.8,12 C9.2,9.8 10.6,8.6 12.6,8.3", 1.8); }
        "refresh" => { let d = "M24.8,10.2 A10.6,10.6 0 1 0 26.6,18.5"; s.line(ink, d, 7.0); s.line("#2FA04A", d, 4.2); s.part("#8BE37A", "#0F7A2E", "M29,2.5 V14.5 H17 Z"); }
        "lock" | "unlock" => { let shut = n == "lock"; let d = if shut { "M9.8,16 V10.5 A6.2,6.2 0 0 1 22.2,10.5 V16" } else { "M9.8,16 V8.6 A6.2,6.2 0 0 1 21.9,7.2" }; s.line(ink, d, 6.4); s.line("#DDE1EA", d, 3.4); let (a, b) = if shut { ("#FFE07A", "#C07F12") } else { ("#F4F5F8", "#9EA3B2") }; s.part(a, b, "M5,14.5 H27 V29.5 H5 Z"); s.flat(ink, "M16,18.2 A2.5,2.5 0 0 0 14.8,22.8 V26 H17.2 V22.8 A2.5,2.5 0 0 0 16,18.2 Z"); }
        "gear" => { let mut d = String::new(); for i in 0..32 { let r = if i % 4 < 2 { 14.0f32 } else { 10.4 }; let t = (i as f32 + [0.35, -0.35][i % 2] - 0.5) * std::f32::consts::TAU / 32.0; d += &format!("{}{:.2},{:.2} ", if i == 0 { "M" } else { "L" }, 16.0 + r * t.cos(), 16.0 + r * t.sin()); } s.part("#F4F5F8", "#7C8294", &(d + "Z")); s.part("#5E6478", "#C9CDD9", "M16,11 A5,5 0 1 0 16,21 A5,5 0 1 0 16,11"); }
        "skin" => { s.part("#FBE6C0", "#C79352", "M16,2.8 C7.5,2.8 2,9 2,16 C2,23.5 8,29.4 15.5,29.4 C19.5,29.4 18,25.6 19.4,23.6 C21,21.4 30,24.2 30,15.4 C30,8 23.5,2.8 16,2.8 Z"); for (x, y, c) in [(9.0, 12.0, "#D8342A"), (16.0, 7.8, "#F2B705"), (23.2, 11.6, "#2E9E48"), (8.6, 19.6, "#2F5FD8")] { s.flat(c, &format!("M{x},{} A2.7,2.7 0 1 0 {x},{} A2.7,2.7 0 1 0 {x},{}", y - 2.7, y + 2.7, y - 2.7)); } }
        "vlarge" => for (x, y) in [(3, 3), (17, 3), (3, 17), (17, 17)] { s.part("#9DBBFF", "#28449C", &format!("M{x},{y} h12 v12 h-12 Z")); },
        "vsmall" => for (x, y) in [(3, 3), (3, 13), (3, 23), (18, 3), (18, 13), (18, 23)] { s.part("#9DBBFF", "#28449C", &format!("M{x},{y} h6 v6 h-6 Z")); s.line("@", &format!("M{},{} h3.5", x + 8, y + 3), 2.0); },
        "vlist" => for y in [3, 10, 17, 24] { s.part("#9DBBFF", "#28449C", &format!("M3,{y} h5 v5 h-5 Z")); s.line("@", &format!("M12,{}.5 h17", y + 2), 2.0); },
        "vdetails" => { win(&mut s); s.line("#8E94A8", "M3.5,15.5 H28.5 M3.5,21.7 H28.5 M12,10 V27.5 M21,10 V27.5", 1.3); }
        "row" => { win(&mut s); s.line("#35437A", "M11.5,10 V27.5 M20.5,10 V27.5", 1.8); } "square" => { win(&mut s); s.line("#35437A", "M16,10 V27.5 M3.5,18.7 H28.5", 1.8); }
        "rename" => { s.part("#FFD873", "#D07A14", "M22.5,3 L29,9.5 L12,26.5 L5.5,20 Z"); s.part("#F6DDB4", "#D0A870", "M5.5,20 L12,26.5 L3,29 Z"); s.part("#F39A9A", "#B03A3A", "M22.5,3 L25,1.5 L30.5,7 L29,9.5 Z"); }
        "paste" => { s.part("#D9A864", "#8A5A24", "M4,5 H26 V29.5 H4 Z"); s.part("#FFFFFF", "#CDD1DE", "M7.5,9 H22.5 V26.5 H7.5 Z"); s.part("#F4F5F8", "#8C93A8", "M10,2.5 H20 V8 H10 Z"); s.line("#35437A", "M10.5,14 H19.5 M10.5,18 H19.5 M10.5,22 H16", 1.6); }
        "info" => { s.part("#8FB4FF", "#1D3FA0", "M16,2.5 A13.5,13.5 0 1 0 16,29.5 A13.5,13.5 0 1 0 16,2.5"); s.line("#FFFFFF", "M16,14.5 V23 M16,9 V9.3", 3.4); }
        _ => return None,
    } Some(s.done())
}
fn newfolder(px: f32) -> String { let k = 32.0 / px; let t = (px / 9.0).round().max(2.0); let n = ((px * 0.42).round() + if ((px * 0.42).round() - t) % 2.0 != 0.0 { 1.0 } else { 0.0 }).max(t + 4.0); let (x, y) = (px - n - 1.0, px - n - 1.0); let m = (n - t) / 2.0; let q = |a: f32, b: f32, w: f32, h: f32, e: f32, c: &str| format!(r##"<rect x="{}" y="{}" width="{}" height="{}" fill="{c}"/>"##, (a - e) * k, (b - e) * k, (w + 2.0 * e) * k, (h + 2.0 * e) * k); let cross = |e: f32, c: &str| q(x + m, y, t, n, e, c) + &q(x, y + m, n, t, e, c); kind_svg(Kind::Folder, px).replace("</svg>", &(cross(1.0, "#fff") + &cross(0.0, "#0B7A2B") + "</svg>")) }
pub fn glyph(p: &Painter, n: &str, r: Rect, col: Color32) {
    if n.is_empty() { return; } let light = sk().panel.r() > 100; let key = format!("{}-{n}", if light { "l" } else { "d" }); let has = colored() && matches!(n, "newfolder" | "trash" | "archive" | "star" | "open" | "terminal" | "copy" | "move" | "extract" | "eye" | "search" | "refresh" | "lock" | "unlock" | "gear" | "skin" | "vlarge" | "vsmall" | "vlist" | "vdetails" | "row" | "square" | "rename" | "paste" | "info");
    if has { return tex(p, &key, r.expand(1.0), Color32::WHITE.gamma_multiply(col.a() as f32 / 255.0), |px| color_svg(n, px).unwrap_or_default().replace('@', if light { "#1B1B22" } else { "#E6EAED" })); } tex(p, n, r, col, |px| glyph_svg(n, px, "#fff"))
}
/// Логотип: в мелком размере рисунок с меньшим числом деталей.
pub fn logo(p: &Painter, r: Rect) { tex(p, "logo", r, Color32::WHITE, |px| if px <= 26.0 { include_str!("../assets/logo_small.svg") } else { include_str!("../assets/logo.svg") }.into()) }
pub fn icon(p: &Painter, k: Kind, r: Rect, alpha: f32) { tex(p, &format!("k{k:?}"), r, Color32::WHITE.gamma_multiply(alpha), |px| kind_svg(k, px)) }
/// Один набор значков для всех скинов: объёмные, свет слева сверху, сетка 32×32.
struct Svg { d: String, b: String, n: usize, w: f32, k: f32, big: bool }
impl Svg {
    fn part(&mut self, a: &str, b: &str, d: &str) { self.n += 1; let n = self.n; self.d += &format!(r##"<linearGradient id="g{n}" x1=".1" y1="0" x2=".9" y2="1"><stop offset="0" stop-color="{a}"/><stop offset="1" stop-color="{b}"/></linearGradient>"##); self.b += &format!(r##"<path d="{d}" fill="url(#g{n})" stroke="#17171F" stroke-width="{}" stroke-linejoin="round"/>"##, self.w); }
    fn done(&self) -> String { format!(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32" width="32" height="32"><defs>{}</defs>{}</svg>"##, self.d, self.b) }
    fn flat(&mut self, c: &str, d: &str) { self.b += &format!(r##"<path d="{d}" fill="{c}"/>"##); }
    fn line(&mut self, c: &str, d: &str, m: f32) { let w = (1.05 / self.k).max(m); self.b += &format!(r##"<path d="{d}" fill="none" stroke="{c}" stroke-width="{w}" stroke-linecap="round" stroke-linejoin="round"/>"##); }
    fn fine(&mut self, c: &str, d: &str) { if self.big { self.b += &format!(r##"<path d="{d}" fill="none" stroke="{c}" stroke-width=".8" stroke-linecap="round"/>"##); } }
    fn shadow(&mut self, d: &str) { if self.big { self.b += &format!(r##"<path d="{d}" fill="#000010" fill-opacity=".28"/>"##); } }
    fn folder(&mut self) { self.shadow("M7,30 L31.5,30 L32,18 L28,28 Z"); self.part("#C99A52", "#7E5420", "M2.5,27 V7.5 L4.5,5 H11.5 L13.8,8 H25.5 V27 Z"); self.part("#FFFFFF", "#C9CCD6", "M6.5,9.5 L23.5,7 L26,21 L8,24 Z"); self.fine("#8F93A6", "M9.5,12 L21.5,10.3 M10,14.6 L18,13.4"); self.part("#FBE3A6", "#C08A36", "M2.5,28 L8,13.5 H30.5 L25.5,28 Z"); self.fine("#FFF7DC", "M8.8,14.6 H29"); self.fine("#8A5F22", "M4.2,26.8 H24.8"); }
    fn page(&mut self, m: &str, d: &str) { self.shadow("M9,31 H28 V12 L26,28.5 Z"); self.part("#FFFFFF", "#C4C7D2", "M5.5,2.5 H19 L25.5,9 V29 H5.5 Z"); self.part("#F4F5FA", "#8C90A4", "M19,2.5 V9 H25.5 Z"); if !d.is_empty() { self.line(m, d, 1.6); } }
    fn monitor(&mut self, t: &str) { self.b += &format!(r##"<g transform="{t}">"##); self.part("#E9E9EC", "#85858F", "M8,24 H22 L25,28.5 H5 Z"); self.part("#F6F6F8", "#8D8D98", "M2.5,4.5 L5,2.5 H29.5 V20.5 L27,23.5 H2.5 Z"); self.part("#D9D9DE", "#6D6D7A", "M27,5 L29.5,2.5 V20.5 L27,23.5 Z"); self.part("#5868A8", "#0C1024", "M5,7 H24.5 V20.5 H5 Z"); self.fine("#B8C6F4", "M7,9 H14 M7,9 V13"); self.b += "</g>"; }
}
pub fn kind_svg(kind: Kind, px: f32) -> String {
    let k = px / 32.0; let mut s = Svg { d: String::new(), b: String::new(), n: 0, w: (0.9 / k).max(0.9), k, big: px >= 30.0 };
    match kind {
        Kind::Folder => s.folder(), Kind::Downloads => { s.folder(); s.part("#B9F2A8", "#1F7A34", "M18,1.5 H23.5 V10 H28.5 L20.8,18.5 L13,10 H18 Z"); }
        Kind::Archive => { s.shadow("M18,31 L32,24 V14 L29.5,24 Z"); s.part("#F2D4A0", "#D0A262", "M16,2 L29.5,8 L16,14.5 L2.5,8 Z"); s.part("#D2A263", "#9A6930", "M2.5,8 L16,14.5 V30 L2.5,23 Z"); s.part("#A06E34", "#5F3C16", "M29.5,8 L16,14.5 V30 L29.5,23 Z"); s.part("#6474B4", "#28345F", "M7.6,5.7 L10.8,4.3 L24.4,10.4 L21.2,12 Z"); s.part("#3B4A82", "#141A34", "M21.2,12 L24.4,10.4 V25.6 L21.2,27.2 Z"); s.part("#FFF0B0", "#B8862A", "M20.2,16.2 L25.4,13.6 V18.8 L20.2,21.4 Z"); s.fine("#5F3C16", "M22,17.4 L23.8,16.5 V18 L22,18.9 Z"); s.fine("#FFEFC8", "M3.6,9 L16,15.2"); }
        Kind::Image => { s.shadow("M6,30 L31,27 L30.5,10 L28,25.5 Z"); s.part("#FFFFFF", "#C8CAD4", "M2.5,7 L27,3.5 L29.5,24.5 L5,28 Z"); s.part("#8FB4EE", "#3A3F86", "M5.2,9 L25.2,6.2 L27,20 L7,22.8 Z"); s.flat("#FFE59A", "M20.5,8.8 A2.3,2.3 0 1 0 20.6,13.4 A2.3,2.3 0 1 0 20.5,8.8"); s.flat("#1E3B3A", "M6.6,20 L11.8,14.6 L16,18.2 L19.5,14.8 L26.4,17 L27,20 L7,22.8 Z"); }
        Kind::Video | Kind::Videos => { s.shadow("M5,29 H31 V13 L29.5,27 Z"); s.part("#5A5A68", "#121218", "M2.5,12 H29.5 V27 H2.5 Z"); s.part("#F4F4F6", "#8A8A96", "M2.5,11.5 L1.8,7.5 L28,2.5 L29,6.6 Z"); s.flat("#17171F", "M6.5,6.6 L10,5.9 L13,9.4 L9.4,10.1 Z M14,5.2 L17.5,4.5 L20.5,8 L17,8.7 Z M21.4,3.8 L25,3.1 L27.8,6.7 L24.4,7.3 Z"); s.flat("#F4F4F6", "M12.5,14.8 L20.5,19.5 L12.5,24.2 Z"); }
        Kind::Music => { s.shadow("M12,29 L30,24 V8 L27,20 Z"); s.part("#8C7ED8", "#2E2564", "M10,6.5 L27.5,2.5 V9 L13.5,12.2 V24 H10 Z"); s.part("#8C7ED8", "#2E2564", "M24,6 H27.5 V21 H24 Z"); s.part("#B4A8F2", "#4A3E8C", "M8.2,19.6 A5.4,4.4 0 1 0 8.3,28.4 A5.4,4.4 0 1 0 8.2,19.6"); s.part("#B4A8F2", "#4A3E8C", "M22.2,16.6 A5.4,4.4 0 1 0 22.3,25.4 A5.4,4.4 0 1 0 22.2,16.6"); }
        Kind::Audio => { s.page("#4A3E8C", "M12.5,23 V13.5 L20,12 V21"); s.part("#8C7ED8", "#2E2564", "M10.6,20.6 A2.4,2 0 1 0 10.7,24.8 A2.4,2 0 1 0 10.6,20.6"); s.part("#8C7ED8", "#2E2564", "M18,18.8 A2.4,2 0 1 0 18.1,23 A2.4,2 0 1 0 18,18.8"); }
        Kind::Book => { s.shadow("M8,31 L31,27.5 V12 L28.5,25 Z"); s.part("#FFFFFF", "#B9BCC8", "M4.5,24.5 L9,28.5 L29,25 V21 L8,24 Z"); s.part("#D85A4A", "#6A120E", "M3,6 L23.5,2.5 L29,21 L8.5,25 Z"); s.part("#A83226", "#4A0A08", "M3,6 L8.5,25 L8.8,29 L4,24.5 L2,9 Z"); s.line("#FFE59A", "M9.5,9.2 L20.8,7.2 M10.8,13.2 L18.5,11.8", 1.5); }
        Kind::Text | Kind::Docs => { s.page(if kind == Kind::Docs { "#35437A" } else { "#5A5C6C" }, "M8.8,12.5 H19 M8.8,16.5 H21.5 M8.8,20.5 H17"); s.part("#F0B44A", "#A85A18", "M29.5,9.5 L31.5,12 L19.5,25.5 L17,23.5 Z"); s.part("#F6DDB4", "#D0A870", "M17,23.5 L19.5,25.5 L15.6,27.2 Z"); }
        Kind::Code => s.page("#35437A", "M12.5,13.5 L8.8,18 L12.5,22.5 M18.5,13.5 L22.2,18 L18.5,22.5"),
        Kind::Exe => { s.shadow("M6,29.5 H31.5 V10 L29.5,27 Z"); s.part("#F2F2F4", "#A6A6B0", "M2.5,4.5 H29.5 V27 H2.5 Z"); s.part("#4A5CA0", "#0A0B12", "M2.5,4.5 H29.5 V10.5 H2.5 Z"); s.flat("#FFFFFF", "M25,6.3 H27.4 V8.7 H25 Z"); s.line("#28345F", "M7,15.5 L10.8,18.8 L7,22 M13.5,22.5 H19.5", 1.6); }
        Kind::Drive | Kind::NetDrive | Kind::SysDrive => { s.shadow("M8,28 H31 L31.5,14 L29.5,24 Z"); s.part("#FAFAFB", "#B4B4BE", "M8,7.5 H26.5 L29.5,16 H2.5 Z"); s.part("#CFCFD6", "#74747F", "M2.5,16 H29.5 V25.5 H2.5 Z"); s.fine("#FFFFFF", "M3.5,17 H28.5"); s.part("#4A4A56", "#15151C", "M5,19 H18.5 V21.2 H5 Z"); s.flat("#5BE36A", "M24.2,19.4 H27 V21.8 H24.2 Z"); if kind == Kind::NetDrive { s.line("#35437A", "M16,26 V30 M7,30 H25", 2.0); }
            if kind == Kind::SysDrive { let w = (1.0 / k).max(1.1); s.b += &format!(r##"<path d="M1,12.5 H18.5 V31 H1 Z" fill="#2347C8" stroke="#fff" stroke-width="{w}"/>"##); s.line("#FFFFFF", "M13.8,17.6 C12,15.4 5.9,15.6 5.9,18.9 C5.9,22.6 13.9,21.2 13.9,25 C13.9,28.5 7.3,28.5 5.4,26.2", 2.7); } }
        Kind::Usb => { s.shadow("M11,31 L27,29 L27.5,13 L24.5,27.5 Z"); s.part("#FFFFFF", "#94949F", "M11.5,2.5 H20.5 V10.5 H11.5 Z"); s.flat("#17171F", "M13.2,5 H15 V7 H13.2 Z M17,5 H18.8 V7 H17 Z"); s.part("#6474B4", "#141A34", "M8.5,10.5 H23.5 V26 L21,29 H11 L8.5,26 Z"); s.flat("#5BE36A", "M14.6,22 H17.4 V24.6 H14.6 Z"); s.fine("#AEBBEE", "M10,12 H22"); }
        Kind::Cd => { s.part("#FFFFFF", "#9A9AA8", "M16,3 A13,13 0 1 0 16,29 A13,13 0 1 0 16,3"); s.part("#E8E8EC", "#C0C0C0", "M16,12.4 A3.6,3.6 0 1 0 16,19.6 A3.6,3.6 0 1 0 16,12.4"); }
        Kind::Pc => { s.shadow("M7,30 H28 L32,24 V9 L29.5,22 Z"); s.monitor("scale(1)"); }
        Kind::Desktop => { s.part("#8E86C4", "#38305E", "M2.5,4.5 H29.5 V27.5 H2.5 Z"); s.part("#E8E8EA", "#A8A8B2", "M7.5,8 H22 V19 H7.5 Z"); s.part("#33498C", "#0A0B12", "M7.5,8 H22 V11 H7.5 Z"); s.part("#DADADE", "#9A9AA4", "M2.5,23.5 H29.5 V27.5 H2.5 Z"); s.flat("#28345F", "M4.2,24.8 H9 V26.3 H4.2 Z"); }
        Kind::Star => { s.part("#FFF3B4", "#C98A1C", "M16,2.5 L20,11.4 L29.2,12.5 L22.4,18.8 L24.2,28 L16,23.4 L7.8,28 L9.6,18.8 L2.8,12.5 L12,11.4 Z"); s.fine("#FFFFFF", "M15.6,5.6 L12.8,12.3 L6,13.2"); }
        Kind::Net => { s.part("#7FA2F0", "#121A48", "M13,2 A11,11 0 1 0 13,24 A11,11 0 1 0 13,2"); s.flat("#4FA86A", "M6,6.5 L12,4 L15,6 L12.5,10 L8.5,11 L7,15.5 L4,12.5 Z M15,12 L20,10.5 L22.5,13 L20.5,18.5 L16.5,20.5 Z"); s.monitor("translate(14.6 14) scale(.56)"); }
        Kind::Bin => { s.shadow("M11,31 H26 L30,12 L24,28 Z"); s.part("#F2F2F4", "#75757F", "M6.5,9.5 H25.5 L23.4,29.5 H8.6 Z"); s.line("#5C5C68", "M11.4,13 L12.2,26 M16,13 V26 M20.6,13 L19.8,26", 1.4); s.part("#FFFFFF", "#9A9AA4", "M4,6 H28 V9.8 H4 Z"); s.part("#E0E0E4", "#85858F", "M12.5,2.8 H19.5 V6 H12.5 Z"); }
        // образ диска: диск выглядывает из конверта
        Kind::Iso => { s.shadow("M5,31 H22 L31,24 L30,20 L20,29 Z"); s.part("#FFFFFF", "#8F97B4", "M19.5,5.5 A10.8,10.8 0 1 0 19.5,27.1 A10.8,10.8 0 1 0 19.5,5.5"); s.flat("#9ED0FF", "M19.5,16.3 L28.6,9.6 A11,11 0 0 1 30.3,14.6 Z"); s.flat("#FFC6E4", "M19.5,16.3 L30.3,17.6 A11,11 0 0 1 28.4,22.6 Z"); s.part("#6E88DE", "#25337C", "M2.5,3 H17.5 A13.5,13.5 0 0 0 17.5,29.5 H2.5 Z"); s.line("#FFFFFF", "M6,8 H11.5 M6,12 H10", 1.7); s.part("#E8E8EC", "#A9ADBC", "M19.5,13.2 A3.1,3.1 0 1 0 19.5,19.4 A3.1,3.1 0 1 0 19.5,13.2"); }
        // торрент: магнит, как у magnet-ссылок
        Kind::Torrent => { s.shadow("M10,31 H24 L31,22 L28,20 L22,29 Z"); s.part("#FF8A7A", "#A81E1A", "M3,3 H12 V17 A4,4 0 0 0 20,17 V3 H29 V17.5 A13,12.5 0 0 1 3,17.5 Z"); s.part("#FFFFFF", "#A9AEBD", "M3,3 H12 V10 H3 Z"); s.part("#FFFFFF", "#A9AEBD", "M20,3 H29 V10 H20 Z"); s.fine("#FFC9C0", "M5,13 V18 C5.6,22 8,25 11,26.4"); }
        Kind::File => s.page("", ""),
    } s.done()
}
/// Место мыши. В кадре нажатия — точка самого нажатия: при быстром движении мышь уже успела уйти дальше.
pub fn mouse(x: &InputState) -> Option<Pos2> { if x.pointer.any_pressed() { x.pointer.press_origin().or(x.pointer.latest_pos()) } else { x.pointer.latest_pos() } }

//! Настройки. Файл тот же, что у прежней версии: %AppData%\XORTEN COMMANDER\settings.json
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, path::PathBuf, sync::{Arc, LazyLock, RwLock}};

macro_rules! cfg { ($n:ident { $($f:ident : $t:ty = $d:expr),* $(,)? }) => { #[derive(Clone, Serialize, Deserialize, Debug)] #[serde(default, rename_all = "PascalCase")] pub struct $n { $(pub $f: $t),* } impl Default for $n { fn default() -> Self { $n { $($f: $d),* } } } } }
cfg!(Side { id: String = String::new(), visible: bool = true, expanded: bool = false });
cfg!(Fav { title: String = String::new(), path: String = String::new() });
cfg!(PaneCfg { start: String = "::pc".into(), last: String = "::pc".into(), view: u8 = 3, pc_view: u8 = 3, sort: u8 = 0, desc: bool = false, locked: bool = false, lock_w: f32 = 0.0 });
cfg!(Settings {
    version: u32 = 0, lang: String = "en".into(), skin: String = "modern".into(), dark: bool = true, font_scale: f32 = 1.0, font: String = String::new(), font_size: f32 = 0.0, win_text: bool = false, pane_count: usize = 2, square: bool = false,
    row_ratios: Vec<f32> = vec![1.0; 4], grid_ratios: Vec<f32> = vec![1.0; 6], side_width: f32 = 220.0, side_locked: bool = false, side_scale: f32 = 1.0,
    panes: Vec<PaneCfg> = vec![], side: Vec<Side> = vec![], favorites: Vec<Fav> = vec![], col_widths: Vec<f32> = vec![84.0, 126.0, 120.0, 200.0],
    show_hidden: bool = false, hidden_dirs: HashMap<String, bool> = HashMap::new(), hover_tip: bool = true, icon_set: u8 = 0, show_ext: bool = true, ask_on_drop: bool = true, confirm_delete: bool = true, open_inside: bool = true, photo_system: Option<bool> = None, text_system: Option<bool> = None, archive_system: bool = false, view_part: f32 = 0.0, full_row: bool = false,
    preview_pane: i32 = -1, last_preview_pane: i32 = 1, new_pane: String = "::pc".into(), reader_font: f32 = 17.0, edit_wrap: bool = true, read_pos: HashMap<String, f64> = HashMap::new(), jump_list: bool = true, zebra: f32 = 1.0, visits: HashMap<String, (f64, i64)> = HashMap::new(),
    win: Option<[f32; 4]> = None, max: bool = false,
});
pub const SIDE: [&str; 10] = ["desktop", "downloads", "documents", "pictures", "music", "videos", "fav", "pc", "net", "bin"];
static S: LazyLock<RwLock<Arc<Settings>>> = LazyLock::new(|| RwLock::new(Arc::new(Settings::default())));
/// Текущие настройки (снимок, дёшево).
pub fn st() -> Arc<Settings> { S.read().unwrap().clone() }
static EN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
/// Язык программы английский? Иначе русский.
pub fn en() -> bool { EN.load(std::sync::atomic::Ordering::Relaxed) }
pub fn set_en(v: bool) { EN.store(v, std::sync::atomic::Ordering::Relaxed); }
pub fn edit(f: impl FnOnce(&mut Settings)) { let mut g = S.write().unwrap(); f(Arc::make_mut(&mut g)); set_en(g.lang != "ru"); }
/// Показывать ли скрытое в этой папке: своя отметка папки важнее общей настройки.
pub fn hidden_in(d: &str) -> bool { let s = st(); if s.hidden_dirs.is_empty() { return s.show_hidden; } s.hidden_dirs.get(&crate::guard::norm(d).to_lowercase()).copied().unwrap_or(s.show_hidden) }
/// Отмечает, что человек побывал в папке. Старые посещения постепенно теряют вес: за две недели вдвое.
pub fn visit(d: &str) { let now = chrono::Utc::now().timestamp(); edit(|s| { let k = crate::guard::norm(d); let old = s.visits.keys().find(|x| crate::guard::same(x, &k)).cloned().unwrap_or(k); let v = s.visits.entry(old).or_insert((0.0, now)); *v = (weight(*v, now) + 1.0, now); if s.visits.len() > 200 { let mut l: Vec<_> = s.visits.iter().map(|(k, v)| (k.clone(), weight(*v, now))).collect(); l.sort_by(|a, b| a.1.total_cmp(&b.1)); for (k, _) in l.into_iter().take(50) { s.visits.remove(&k); } } }); }
fn weight(v: (f64, i64), now: i64) -> f64 { v.0 * 0.5f64.powf((now - v.1).max(0) as f64 / (14.0 * 86400.0)) }
/// Частые папки, самые нужные первыми.
pub fn frequent(n: usize) -> Vec<String> { let now = chrono::Utc::now().timestamp(); let s = st(); let mut l: Vec<_> = s.visits.iter().map(|(k, v)| (k.clone(), weight(*v, now))).collect(); l.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0))); l.into_iter().map(|x| x.0).take(n).collect() }
/// То же для простых текстовых файлов.
pub fn text_system() -> bool { let s = st(); s.text_system.unwrap_or(!s.open_inside) }
/// Открывать ли фото программой, выбранной в Windows, а не своим просмотром.
pub fn photo_system() -> bool { let s = st(); s.photo_system.unwrap_or(!s.open_inside) }
pub fn dir() -> PathBuf { let b = if crate::sys::WIN { std::env::var("APPDATA") } else { std::env::var("XDG_CONFIG_HOME").or_else(|_| std::env::var("HOME").map(|h| h + "/.config")) }; PathBuf::from(b.unwrap_or(".".into())).join("XORTEN COMMANDER") }
pub fn parse(t: &str) -> Option<Settings> {
    let mut v: serde_json::Value = serde_json::from_str(t).ok()?; let o = v.as_object_mut()?; o.retain(|_, v| v.as_str() != Some("NaN")); if let Some(m) = o.get_mut("ReadPos").and_then(|m| m.as_object_mut()) { m.retain(|_, v| v.is_number()); } let mut s: Settings = serde_json::from_value(v).ok()?; s.fix(); Some(s)
}
pub fn load() { let f = dir().join("settings.json"); let mut s = Settings::default(); s.fix(); if let Ok(t) = std::fs::read_to_string(&f) { match parse(t.trim_start_matches('\u{feff}')) { Some(x) => s = x, None => { let _ = std::fs::copy(&f, f.with_extension("json.bad")); } } } set_en(s.lang != "ru"); *S.write().unwrap() = Arc::new(s); }
pub fn save() -> Result<(), String> { let d = dir(); let r = (|| { std::fs::create_dir_all(&d)?; let t = d.join("settings.tmp"); std::fs::write(&t, serde_json::to_vec_pretty(&*st())?)?; std::fs::rename(&t, d.join("settings.json")) })(); r.map_err(|e: std::io::Error| e.to_string()) }
impl Settings {
    fn fix(&mut self) {
        self.pane_count = self.pane_count.clamp(2, 4); self.zebra = if self.zebra.is_finite() { self.zebra.clamp(0.0, 3.0) } else { 1.0 }; self.font_size = if self.font_size >= 9.0 && self.font_size <= 20.0 { self.font_size } else { 0.0 }; self.side_scale = if self.side_scale.is_finite() { self.side_scale.clamp(0.7, 1.6) } else { 1.0 }; self.font_scale = if self.font_scale.is_finite() { self.font_scale.clamp(0.7, 1.6) } else { 1.0 }; self.reader_font = self.reader_font.clamp(10.0, 40.0); self.side_width = self.side_width.clamp(120.0, 500.0);
        for (i, s) in ["::pc", "::desktop", "::downloads", "::documents"].iter().enumerate() { if self.panes.len() <= i { self.panes.push(PaneCfg { start: s.to_string(), last: s.to_string(), ..Default::default() }); } } self.panes.truncate(4);
        if self.version < 2 { for p in &mut self.panes { p.pc_view = 3; } self.version = 2; } for p in &mut self.panes { p.view = p.view.min(3); p.pc_view = p.pc_view.min(3); }
        let bad = |v: &Vec<f32>, n: usize| v.len() != n || v.iter().any(|x| !(*x > 0.05 && x.is_finite())); if bad(&self.row_ratios, 4) { self.row_ratios = vec![1.0; 4]; } if bad(&self.grid_ratios, 6) { self.grid_ratios = vec![1.0; 6]; } if bad(&self.col_widths, 4) { self.col_widths = Settings::default().col_widths; }
        if self.preview_pane >= self.pane_count as i32 && self.preview_pane != 4 { self.preview_pane = -1; } self.side.retain(|s| SIDE.contains(&s.id.as_str())); 
        // недостающий пункт встаёт сразу за тем, после которого идёт в обычном порядке
        for (k, id) in SIDE.iter().enumerate() { if !self.side.iter().any(|s| s.id == *id) { let at = k.checked_sub(1).and_then(|k| self.side.iter().position(|s| s.id == SIDE[k])).map_or(if k == 0 { 0 } else { self.side.len() }, |p| p + 1); self.side.insert(at, Side { id: id.to_string(), visible: true, expanded: *id == "pc" || *id == "fav" }); } }
        if self.read_pos.len() > 300 { let k: Vec<_> = self.read_pos.keys().take(100).cloned().collect(); for k in k { self.read_pos.remove(&k); } }
    }
}
pub fn side_title(id: &str) -> &'static str { match id { "pc" => tr!("Этот компьютер", "This PC"), "desktop" => tr!("Рабочий стол", "Desktop"), "downloads" => tr!("Загрузки", "Downloads"), "documents" => tr!("Документы", "Documents"), "pictures" => tr!("Изображения", "Pictures"), "music" => tr!("Музыка", "Music"), "videos" => tr!("Видео", "Videos"), "fav" => tr!("Избранное", "Favorites"), "net" => tr!("Сеть", "Network"), _ => tr!("Корзина", "Recycle Bin") } }
pub fn log(e: impl std::fmt::Display) { let f = dir().join("errors.log"); if std::fs::metadata(&f).map(|m| m.len() > 1 << 20).unwrap_or(false) { let _ = std::fs::remove_file(&f); } let _ = std::fs::create_dir_all(dir()); if let Ok(mut h) = std::fs::OpenOptions::new().create(true).append(true).open(f) { use std::io::Write; let _ = writeln!(h, "{} {e}", chrono::Local::now().format("%F %T")); } }

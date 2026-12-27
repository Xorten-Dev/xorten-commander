#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
//! XORTEN COMMANDER — файловый менеджер на Rust.
/// Строка на языке программы: сначала русский вариант, потом английский.
macro_rules! tr { ($r:literal, $e:literal) => { if crate::settings::en() { $e } else { $r } }; }
/// То же для `format!`.
macro_rules! tf { ($r:literal, $e:literal $(, $($a:tt)*)?) => { if crate::settings::en() { format!($e $(, $($a)*)?) } else { format!($r $(, $($a)*)?) } }; }
#[allow(dead_code)] mod arch; #[allow(dead_code)] mod docs; mod edit; mod glass; #[allow(dead_code)] mod gfx; #[allow(dead_code)] mod guard; mod host; #[allow(dead_code)] mod model; mod app; mod ops; mod pane; mod pdf; mod psd; mod raster; mod search; #[allow(dead_code)] mod settings; mod side; #[allow(dead_code)] mod sys; mod viewer; #[cfg(windows)] #[allow(dead_code)] mod win;
mod selftest;
pub static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
fn main() {
    let _ = START.set(std::time::Instant::now()); let args: Vec<String> = std::env::args().skip(1).collect(); if args.first().is_some_and(|a| a == "--selftest") { std::process::exit(selftest::run(args.get(1))); } settings::load(); #[cfg(windows)] if let Some(v) = args.iter().find_map(|a| a.strip_prefix("--default=")) { if let Err(e) = win::set_default(v == "on") { settings::log(e); std::process::exit(1); } return; } let s = settings::st(); std::panic::set_hook(Box::new(|i| settings::log(format!("сбой: {i}"))));
    let icon = image::load_from_memory(include_bytes!("../assets/icon.png")).map(|i| { let i = i.to_rgba8(); egui::IconData { width: i.width(), height: i.height(), rgba: i.into_raw() } }).unwrap_or_default();
    let mut v = egui::ViewportBuilder::default().with_title("XORTEN COMMANDER").with_app_id("XortenCommander").with_icon(icon).with_decorations(false).with_has_shadow(true).with_min_inner_size([640.0, 400.0]).with_inner_size(s.win.map(|w| [w[2].max(640.0), w[3].max(400.0)]).unwrap_or([1360.0, 820.0])).with_maximized(s.max); if let Some(w) = s.win { v = v.with_position([w[0], w[1]]); }
    let bench = args.iter().any(|a| a == "--bench"); let show = args.iter().any(|a| a == "--show"); let set = args.iter().any(|a| a == "--settings");
    // корень диска Windows передаёт как "D:\", и кавычка после косой черты остаётся в имени
    let arg = args.into_iter().find(|a| !a.starts_with("--")).map(|a| match a.strip_suffix('"') { Some(b) => format!("{b}\\"), None => a });
    // папку, открытую из Windows, показывает уже запущенная программа
    #[cfg(windows)] if set && win::send_open("::settings") { return; }
    #[cfg(windows)] if (show || arg.as_ref().is_some_and(|a| std::path::Path::new(a).is_dir())) && win::send_open(arg.as_deref().unwrap_or("")) { return; } let _ = show; let arg = if set { Some("::settings".to_string()) } else { arg };
    if let Err(e) = host::run(v, arg, bench) { settings::log(format!("окно не открылось: {e}")); #[cfg(windows)] win::message(tr!("Не удалось открыть окно программы.\n\nПодробности записаны в %AppData%\\XORTEN COMMANDER\\errors.log", "The program window couldn't be opened.\n\nDetails are in %AppData%\\XORTEN COMMANDER\\errors.log")); }
}

//! Окно и цикл событий: winit принимает ввод, raster рисует, softbuffer выводит на экран.
use crate::{app::App, raster::Raster, settings::st};
use egui::{ViewportBuilder, ViewportCommand, ViewportId, ViewportInfo};
use std::{num::NonZeroU32, rc::Rc, sync::Mutex, time::{Duration, Instant}};
use winit::{application::ApplicationHandler, dpi::PhysicalPosition, event::WindowEvent, event_loop::{ActiveEventLoop, ControlFlow, EventLoop, OwnedDisplayHandle}, window::{Window, WindowId}};
type Surf = softbuffer::Surface<OwnedDisplayHandle, Rc<Window>>;
struct Live { win: Rc<Window>, state: egui_winit::State, surf: Surf, info: ViewportInfo, app: App, shown: bool }
struct Host { ctx: egui::Context, build: ViewportBuilder, arg: Option<String>, bench: bool, live: Option<Live>, r: Raster, next: Option<Instant>, last: Instant, err: Option<String>, size: (u32, u32), idle: u32 }
pub fn run(build: ViewportBuilder, arg: Option<String>, bench: bool) -> Result<(), String> {
    let el = EventLoop::<Instant>::with_user_event().build().map_err(|e| e.to_string())?; let ctx = egui::Context::default(); let px = Mutex::new(el.create_proxy()); ctx.set_request_repaint_callback(move |i| { if let Some(t) = Instant::now().checked_add(i.delay) { let _ = px.lock().unwrap().send_event(t); } });
    let mut h = Host { ctx, build, arg, bench, live: None, r: Raster::default(), next: None, last: Instant::now(), err: None, size: (0, 0), idle: 0 }; el.run_app(&mut h).map_err(|e| e.to_string())?; h.err.map_or(Ok(()), Err)
}
impl Host {
    fn start(&mut self, el: &ActiveEventLoop) -> Result<(), String> {
        let win = Rc::new(egui_winit::create_window(&self.ctx, el, &self.build.clone().with_visible(false)).map_err(|e| e.to_string())?);
        // место из прошлого раза могло остаться на отключённом мониторе
        let sz = win.outer_size(); let seen = st().win.is_some() && win.outer_position().is_ok_and(|p| el.available_monitors().any(|m| { let (a, s) = (m.position(), m.size()); let (cx, cy) = (p.x + sz.width as i32 / 2, p.y + 15); cx > a.x && cx < a.x + s.width as i32 && cy >= a.y && cy < a.y + s.height as i32 })); if !seen { if let Some(m) = win.current_monitor().or(el.primary_monitor()) { let (a, s) = (m.position(), m.size()); win.set_outer_position(PhysicalPosition::new(a.x + (s.width as i32 - sz.width as i32).max(0) / 2, a.y + (s.height as i32 - sz.height as i32).max(0) / 2)); } }
        let cx = softbuffer::Context::new(el.owned_display_handle()).map_err(|e| e.to_string())?; let surf = Surf::new(&cx, win.clone()).map_err(|e| e.to_string())?; let mut state = egui_winit::State::new(self.ctx.clone(), ViewportId::ROOT, &*win, Some(win.scale_factor() as f32), None, Some(16384)); state.set_clipboard_shortcuts(false); let mut info = ViewportInfo::default(); egui_winit::update_viewport_info(&mut info, &self.ctx, &win, true);
        let app = App::new(&self.ctx, &win, self.arg.take(), self.bench); self.live = Some(Live { win, state, surf, info, app, shown: false }); self.frame(el); Ok(())
    }
    fn frame(&mut self, el: &ActiveEventLoop) {
        let Some(l) = &mut self.live else { return }; let sz = l.win.inner_size(); let (Some(nw), Some(nh)) = (NonZeroU32::new(sz.width), NonZeroU32::new(sz.height)) else { return }; let fast = self.last.elapsed() < Duration::from_millis(25); self.last = Instant::now(); self.next = None;
        egui_winit::update_viewport_info(&mut l.info, &self.ctx, &l.win, false); let mut raw = l.state.take_egui_input(&l.win); raw.viewports.insert(ViewportId::ROOT, l.info.take()); l.app.raw_input_hook(&self.ctx, &mut raw); let close = raw.viewport().close_requested(); let app = &mut l.app; let mut out = self.ctx.run_ui(raw, |ui| app.ui(ui));
        let (mut cancel, mut live) = (false, false); if let Some(v) = out.viewport_output.remove(&ViewportId::ROOT) { cancel = v.commands.contains(&ViewportCommand::CancelClose); live = v.repaint_delay.is_zero(); egui_winit::process_viewport_commands(&self.ctx, &mut l.info, v.commands, &l.win, &mut vec![]); if l.info.close_requested() { live = true; l.win.request_redraw(); } }
        if close && !cancel && !self.bench { out.textures_delta.clear(); l.win.set_visible(false); l.app.on_exit(); el.exit(); return; } // в буфере обмена Windows строки разделяются парой знаков, иначе старые программы склеят их в одну
        for c in &mut out.platform_output.commands { if let egui::OutputCommand::CopyText(t) = c { if cfg!(windows) && t.contains('\n') { *t = t.replace("\r\n", "\n").replace('\n', "\r\n"); } } }
        l.state.handle_platform_output(&l.win, out.platform_output);
        self.r.textures(&out.textures_delta); let prims = self.ctx.tessellate(out.shapes, out.pixels_per_point); let mut d = self.r.draw(sz.width as i32, sz.height as i32, out.pixels_per_point, &prims); if self.bench && close { let mut b = |w: i32, h: i32| { let t = Instant::now(); for _ in 0..20 { self.r.reset(); self.r.draw(w, h, out.pixels_per_point, &prims); } println!("весь экран {w}x{h}: {:.1} мс", t.elapsed().as_secs_f32() * 50.0); }; b(sz.width as i32, sz.height as i32); b(2560, 1440); } self.r.free(&out.textures_delta); out.textures_delta.clear();
        if self.size != (sz.width, sz.height) { if l.surf.resize(nw, nh).is_err() { return; } self.size = (sz.width, sz.height); d = vec![[0, 0, sz.width as i32, sz.height as i32]]; }
        // На экран всегда выводится окно целиком: система может стереть любую его часть (показ, перекрытие, смена размера), не сообщая какую.
        let r = &self.r; let mut show = |l: &mut Live, d: &[[i32; 4]]| -> bool { let Ok(mut b) = l.surf.buffer_mut() else { return false }; let w = sz.width as usize; if b.age() == 1 { for r1 in d { for y in r1[1] as usize..(r1[1] + r1[3]) as usize { let a = y * w + r1[0] as usize; let z = a + r1[2] as usize; b[a..z].copy_from_slice(&r.px[a..z]); } } } else { b.copy_from_slice(&r.px); } l.win.pre_present_notify(); b.present().is_ok() };
        if !show(l, &d) { self.size = (0, 0); self.ctx.request_repaint(); }
        // первый показ: окно уже «видимое», но спрятано от глаз, пока в него не выведен готовый кадр
        if !l.shown { l.shown = true; #[cfg(windows)] l.app.cloak(true); l.win.set_visible(true); let _ = show(l, &[]); #[cfg(windows)] l.app.cloak(false); l.win.focus_window(); l.win.request_redraw(); }
        if close && !cancel { el.exit(); } #[cfg(windows)] if live && fast { crate::win::vsync(); } let _ = (live, fast);
    }
}
impl ApplicationHandler<Instant> for Host {
    fn resumed(&mut self, el: &ActiveEventLoop) { if self.live.is_none() { if let Err(e) = self.start(el) { self.err = Some(e); el.exit(); } } }
    fn user_event(&mut self, _: &ActiveEventLoop, t: Instant) { self.idle = 0; self.next = Some(self.next.map_or(t, |n| n.min(t))); }
    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, e: WindowEvent) {
        self.idle = 0;
        if matches!(e, WindowEvent::RedrawRequested) { return self.frame(el); } let Some(l) = &mut self.live else { return }; let r = l.state.on_window_event(&l.win, &e); match e { WindowEvent::CloseRequested => l.info.events.push(egui::ViewportEvent::Close), WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } | WindowEvent::Focused(_) | WindowEvent::Occluded(false) => {} _ => if !r.repaint { return; } } l.win.request_redraw();
    }
    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        // система иногда будит программу без причины: холостые круги не должны занимать процессор
        self.idle += 1; if self.idle > 4 { std::thread::sleep(Duration::from_millis(8)); }
        let Some(l) = &self.live else { return }; match self.next { None => el.set_control_flow(ControlFlow::Wait), Some(t) => { let t = t.max(self.last + Duration::from_millis(5)); if t <= Instant::now() { self.next = None; el.set_control_flow(ControlFlow::Wait); l.win.request_redraw(); } else { el.set_control_flow(ControlFlow::WaitUntil(t)); } } } }
}

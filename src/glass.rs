//! Современный стиль «жидкое стекло»: фон с мягкими волнами и плашки, которые преломляют его у краёв. Углы прямые: круглые пользователь отклонил.
use crate::gfx::{c, sk};
use egui::{self, *, epaint::{Mesh, Shape, StrokeKind}};
use std::cell::RefCell;
const W: usize = 960; const H: usize = 600; const SW: usize = 120; const SH: usize = 75;
struct Wall { dark: bool, sharp: TextureHandle, soft: TextureHandle, scr: Rect }
thread_local! { static WALL: RefCell<Option<Wall>> = const { RefCell::new(None) }; }
type C3 = [f32; 3];
fn rgb(h: u32) -> C3 { [(h >> 16 & 255) as f32, (h >> 8 & 255) as f32, (h & 255) as f32] }
fn mix(a: C3, b: C3, k: f32) -> C3 { [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * k) }
/// Небо и пять волн: каждая светлее у гребня и тает книзу.
fn paint_wall(w: usize, h: usize, dark: bool) -> Vec<C3> {
    let (top, bot) = if dark { (rgb(0x0E0F10), rgb(0x191A1C)) } else { (rgb(0xBFD9EE), rgb(0xF4E3D3)) };
    // высота, размах, частота, сдвиг, цвет, сила
    let l: [(f32, f32, f32, f32, u32, f32); 5] = if dark { [(0.10, 0.07, 0.75, 0.3, 0x2B2D30, 0.90), (0.30, 0.10, 0.95, 2.1, 0x3A3D41, 0.85), (0.50, 0.09, 0.70, 4.0, 0x26282B, 0.85), (0.70, 0.10, 1.05, 0.9, 0x45484C, 0.80), (0.87, 0.06, 0.80, 3.0, 0x1D1F21, 0.95)] }
        else { [(0.10, 0.07, 0.75, 0.3, 0xE9F3FB, 0.85), (0.30, 0.10, 0.95, 2.1, 0x8FBCE8, 0.80), (0.50, 0.09, 0.70, 4.0, 0x9CD3CB, 0.80), (0.70, 0.10, 1.05, 0.9, 0xF6C9A4, 0.85), (0.87, 0.06, 0.80, 3.0, 0xB9C8EC, 0.90)] };
    let crest: Vec<[f32; 5]> = (0..w).map(|x| { let u = x as f32 / w as f32 * std::f32::consts::TAU; l.map(|q| q.0 + q.1 * (u * q.2 + q.3).sin() + q.1 * 0.35 * (u * q.2 * 2.3 + q.3 * 1.7).sin()) }).collect(); let edge = 1.6 / h as f32;
    let mut v = vec![[0f32; 3]; w * h]; let n = std::thread::available_parallelism().map_or(1, |n| n.get()).min(8); let part = h.div_ceil(n); let crest = &crest; std::thread::scope(|s| for (j, out) in v.chunks_mut(part * w).enumerate() { s.spawn(move || for (z, line) in out.chunks_mut(w).enumerate() { let y = j * part + z; let t = y as f32 / h as f32; let sky = mix(top, bot, t); for (x, o) in crest.iter().zip(line) { let mut k = sky; for (i, q) in l.iter().enumerate() { let d = t - x[i]; if d > -edge { let aa = ((d + edge) / (2.0 * edge)).min(1.0); let fall = 1.0 - d.max(0.0) / (0.42 + d.max(0.0)); let lit = 1.0 + 0.22 * (1.0 - (d.max(0.0) / 0.05).min(1.0)); k = mix(k, rgb(q.4).map(|c| c * lit), q.5 * fall * aa); } } *o = k; } }); }); v
}
fn blur(v: Vec<C3>, w: usize, h: usize, n: i32) -> Vec<C3> { let pass = |v: &[C3], w: usize, h: usize, hor: bool| -> Vec<C3> { (0..w * h).map(|k| { let (x, y) = ((k % w) as i32, (k / w) as i32); let mut s = [0.0; 3]; for d in -n..=n { let (x, y) = if hor { ((x + d).clamp(0, w as i32 - 1), y) } else { (x, (y + d).clamp(0, h as i32 - 1)) }; let q = v[y as usize * w + x as usize]; for i in 0..3 { s[i] += q[i]; } } s.map(|c| c / (2 * n + 1) as f32) }).collect() }; let mut v = v; for _ in 0..2 { v = pass(&v, w, h, true); v = pass(&v, w, h, false); } v }
/// Округление с лёгким шумом: на плавных переходах не видно полос.
fn image(v: Vec<C3>, w: usize, h: usize) -> ColorImage { let mut r = 0x2545F491u32; let px = v.iter().map(|q| { r ^= r << 13; r ^= r >> 17; r ^= r << 5; let n = (r >> 24) as f32 / 255.0; let f = |c: f32| (c + n).clamp(0.0, 255.0) as u8; Color32::from_rgb(f(q[0]), f(q[1]), f(q[2])) }).collect(); ColorImage::new([w, h], px) }
/// Фон всего окна. Звать первым в кадре: по нему стекло узнаёт, что под ним.
pub fn backdrop(p: &Painter, scr: Rect) {
    let dark = sk().dark(); WALL.with(|w| { let mut w = w.borrow_mut(); if w.as_ref().is_none_or(|x| x.dark != dark) { let load = |n: &str, i| p.ctx().load_texture(n, i, TextureOptions::LINEAR); let sharp = load("wall", image(paint_wall(W, H, dark), W, H)); let soft = load("wall-soft", image(blur(paint_wall(SW, SH, dark), SW, SH, 4), SW, SH)); *w = Some(Wall { dark, sharp, soft, scr }); } let w = w.as_mut().unwrap(); w.scr = scr; p.image(w.sharp.id(), scr, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE); });
}
const N: usize = 3; const RAD: f32 = 1.5;
/// Контур скруглённого прямоугольника, сдвинутый внутрь на d: точка и направление наружу.
fn path(r: Rect, rad: f32, d: f32) -> Vec<(Pos2, Vec2)> { let r = r.shrink(d); let k = (rad - d).max(0.0); let mut v = Vec::with_capacity(4 * N); for (i, o) in [pos2(r.left() + k, r.top() + k), pos2(r.right() - k, r.top() + k), pos2(r.right() - k, r.bottom() - k), pos2(r.left() + k, r.bottom() - k)].into_iter().enumerate() { for j in 0..N { let a = std::f32::consts::PI * (1.0 + i as f32 / 2.0 + j as f32 / (N - 1) as f32 / 2.0); let n = vec2(a.cos(), a.sin()); v.push((o + n * k, n)); } } v }
/// Кольца от края внутрь и середина. f даёт цвет и точку на картинке.
fn rings(tex: TextureId, r: Rect, rad: f32, ds: &[f32], core: bool, f: impl Fn(usize, Pos2, Vec2) -> (Color32, Pos2)) -> Shape {
    let mut m = Mesh::with_texture(tex); let n = (4 * N) as u32; for (i, d) in ds.iter().enumerate() { for (q, nn) in path(r, rad, *d) { let (color, uv) = f(i, q, nn); m.vertices.push(epaint::Vertex { pos: q, uv, color }); } }
    for i in 0..ds.len() as u32 - 1 { for j in 0..n { let k = (j + 1) % n; let (a, b, c, d) = (i * n + j, i * n + k, (i + 1) * n + j, (i + 1) * n + k); m.indices.extend([a, b, c, c, b, d]); } }
    if core { let o = (ds.len() as u32 - 1) * n; let z = N as u32; m.indices.extend([o, o + z, o + 2 * z, o, o + 2 * z, o + 3 * z]); } Shape::mesh(m)
}
#[derive(Clone, Copy)] pub struct Look { pub rad: f32, pub tint: Color32, pub sheen: f32, pub shadow: u8, pub rim: Option<Color32>, pub back: bool }
/// Плашка из стекла: преломлённый фон, тон, блик сверху и светлая кромка.
pub fn glass(ppp: f32, r: Rect, k: Look) -> Shape {
    let deep = k.rad.min(r.height() / 2.0).min(r.width() / 2.0); let rad = RAD; let dark = sk().dark(); let mut v = vec![]; let h = 0.5 / ppp; let zero = Pos2::ZERO;
    if k.shadow > 0 { v.push(Shadow { offset: [0, 3], blur: 14, spread: 0, color: Color32::from_black_alpha(k.shadow) }.as_shape(r, CornerRadius::same(rad as u8)).into()); }
    if k.back { WALL.with(|w| if let Some(w) = w.borrow().as_ref() { let z = w.scr; let bend = [52.0, 52.0, 26.0, 9.0, 0.0].map(|b| b * (deep / 14.0).min(1.0)); v.push(rings(w.soft.id(), r, rad, &[-h, h, deep * 0.25, deep * 0.55, deep], true, |i, q, n| { let q = q - n * bend[i]; let t = if i == 0 { Color32::TRANSPARENT } else { Color32::WHITE }; (t, pos2((q.x - z.left()) / z.width(), (q.y - z.top()) / z.height())) })); }); }
    // тон: вверху чуть светлее
    let t = Rgba::from(k.tint); let lite = |y: f32| { let a = ((r.bottom() - y) / r.height()).clamp(0.0, 1.0); let g = k.sheen * a * a; let c = k.tint.to_array(); let m = |i: usize| (c[i] as f32 + (255.0 - c[i] as f32) * g).round().min(255.0) as u8; let _ = t; Color32::from_rgba_premultiplied(m(0), m(1), m(2), m(3)) }; v.push(rings(TextureId::default(), r, rad, &[-h, h, deep.max(1.0)], true, |i, q, _| (if i == 0 { Color32::TRANSPARENT } else { lite(q.y) }, zero)));
    // граница: тёмная волосяная линия снаружи и блик внутри, ярче там, куда падает свет
    let line = k.rim.unwrap_or(if dark { Color32::from_black_alpha(110) } else { Color32::from_black_alpha(74) }); let u = 1.0 / ppp; v.push(rings(TextureId::default(), r, rad, &[-h, h, u, u + h], false, |i, _, _| (if i == 0 || i == 3 { Color32::TRANSPARENT } else { line }, zero)));
    let light = vec2(-0.55, -0.835); v.push(rings(TextureId::default(), r, rad, &[u, u + h, 2.0 * u, 2.0 * u + 1.2], false, |i, _, n| { let d = n.dot(light); let a = (if d > 0.0 { d * d } else { d * d * 0.45 }) * if dark { 150.0 } else { 255.0 } + if dark { 16.0 } else { 70.0 }; (if i == 0 || i == 3 { Color32::TRANSPARENT } else { Color32::from_white_alpha(a.min(255.0) as u8) }, zero) })); Shape::Vec(v)
}
fn tint(dark: u32, da: u8, light: u32, la: u8) -> Color32 { let (h, a) = if sk().dark() { (dark, da) } else { (light, la) }; let k = c(h); Color32::from_rgba_unmultiplied(k.r(), k.g(), k.b(), a) }
/// Большая панель со списком. Тон плотный, чтобы текст читался на любой волне.
pub fn pane(p: &Painter, r: Rect, rim: Option<Color32>) { let s = glass(p.pixels_per_point(), r, Look { rad: 13.0, tint: tint(0x101112, 140, 0xFFFFFF, 156), sheen: 0.05, shadow: if sk().dark() { 90 } else { 46 }, rim, back: true }); p.add(s); }
/// Меню, вопросы, подсказки: лежат поверх списков, поэтому почти непрозрачны.
pub fn popup(p: &Painter, r: Rect, rim: Option<Color32>) { let s = glass(p.pixels_per_point(), r, Look { rad: if r.height() < 60.0 { 11.0 } else { 14.0 }, tint: tint(0x1E2022, 214, 0xFBFCFE, 200), sheen: 0.07, shadow: 120, rim, back: true }); p.add(s); }
/// Продолговатая плашка под группой кнопок.
pub fn capsule(p: &Painter, r: Rect) -> Shape { glass(p.pixels_per_point(), r, Look { rad: 18.0, tint: tint(0x1C1E20, 118, 0xFFFFFF, 128), sheen: 0.10, shadow: if sk().dark() { 80 } else { 40 }, rim: None, back: true }) }
/// Маленькая капля: включённая или нажатая кнопка.
pub fn drop(p: &Painter, r: Rect, col: Color32, rad: f32) { let s = glass(p.pixels_per_point(), r, Look { rad, tint: col, sheen: 0.22, shadow: 0, rim: Some(Color32::TRANSPARENT), back: false }); p.add(s); }
pub fn line(p: &Painter, r: Rect, rad: CornerRadius, col: Color32) { p.rect_stroke(r, rad, Stroke::new(1.0, col), StrokeKind::Inside); }

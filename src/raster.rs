//! Рисование окна процессором. Видеокарта не нужна: программа не похожа на игру для оверлеев и работает на любом драйвере.
//! Экран поделён на плитки; перерисовываются только те, где что-то изменилось.
use egui::{ClippedPrimitive, Color32, ImageData, TextureId, TexturesDelta, epaint::Primitive};
use std::{collections::HashMap, sync::atomic::{AtomicUsize, Ordering::Relaxed}};
const TW: i32 = 256; const TH: i32 = 64;
struct Level { w: usize, h: usize, px: Vec<u32> }
struct Tex { l: Vec<Level>, ver: u64, solid: bool }
#[derive(Clone, Copy)] struct V { x: f32, y: f32, u: f32, v: f32, c: Color32 }
#[derive(Clone, Copy)] enum Kind { Fill(u32), Blit { r: [f32; 4], uv: [f32; 4], c: u32, t: TextureId }, Tri { v: [V; 3], t: Option<TextureId>, flat: bool } }
struct Op { b: [i32; 4], k: Kind, h: u64 }
#[derive(Default)] pub struct Raster { tex: HashMap<TextureId, Tex>, pub w: i32, pub h: i32, pub px: Vec<u32>, hash: Vec<u64>, ver: u64 }
#[inline(always)] fn pack(c: Color32) -> u32 { let [r, g, b, a] = c.to_array(); (a as u32) << 24 | (r.min(a) as u32) << 16 | (g.min(a) as u32) << 8 | b.min(a) as u32 }
/// Умножение всех четырёх каналов на k/255.
#[inline(always)] fn scale(c: u32, k: u32) -> u32 { let f = |x: u32| { let t = x * k + 0x0080_0080; ((t + ((t >> 8) & 0x00FF_00FF)) >> 8) & 0x00FF_00FF }; f(c & 0x00FF_00FF) | f(c >> 8 & 0x00FF_00FF) << 8 }
#[inline(always)] fn over(d: &mut u32, s: u32) { let a = s >> 24; if a == 255 { *d = s; } else if s != 0 { *d = s + scale(*d, 255 - a); } }
#[inline(always)] fn mul(a: u32, b: u32) -> u32 { let m = |s: u32| { let t = (a >> s & 255) * (b >> s & 255) + 128; ((t + (t >> 8)) >> 8) << s }; m(0) | m(8) | m(16) | m(24) }
/// Точка картинки s, окрашенная цветом c. У букв ClearType прозрачность нулевая, а каналы хранят покрытие отдельно для красного, зелёного и синего.
#[inline(always)] fn put(d: &mut u32, s: u32, c: u32) { if s >> 24 != 0 { over(d, if c == u32::MAX { s } else { mul(s, c) }); } else { let a = c >> 24; let f = |k: u32| { let (m, v, b) = (s >> k & 255, c >> k & 255, *d >> k & 255); let t = m * v * 255 + b * (255 * 255 - m * a) + 32512; (t / 65025).min(255) << k }; *d = 0xFF00_0000 | f(16) | f(8) | f(0); } }
#[inline(always)] fn lerp(a: u32, b: u32, k: u32) -> u32 { let f = |a: u32, b: u32| ((a * (256 - k) + b * k) >> 8) & 0x00FF_00FF; f(a & 0x00FF_00FF, b & 0x00FF_00FF) | f(a >> 8 & 0x00FF_00FF, b >> 8 & 0x00FF_00FF) << 8 }
impl Level {
    /// Точка с плавным переходом; u, v — в точках картинки, 16.16.
    #[inline(always)] fn at(&self, u: i64, v: i64) -> u32 { let (u, v) = (u - 32768, v - 32768); let (x, y) = (u >> 16, v >> 16); let (kx, ky) = ((u >> 8 & 255) as u32, (v >> 8 & 255) as u32); let cx = |x: i64| x.clamp(0, self.w as i64 - 1) as usize; let cy = |y: i64| y.clamp(0, self.h as i64 - 1) as usize * self.w; let (x0, x1, y0, y1) = (cx(x), cx(x + 1), cy(y), cy(y + 1)); lerp(lerp(self.px[y0 + x0], self.px[y0 + x1], kx), lerp(self.px[y1 + x0], self.px[y1 + x1], kx), ky) }
    fn half(&self) -> Level { let (w, h) = ((self.w / 2).max(1), (self.h / 2).max(1)); let mut px = Vec::with_capacity(w * h); for y in 0..h { let (a, b) = (y * 2 * self.w, (y * 2 + 1).min(self.h - 1) * self.w); for x in 0..w { let (l, r) = (x * 2, (x * 2 + 1).min(self.w - 1)); let q = [self.px[a + l], self.px[a + r], self.px[b + l], self.px[b + r]]; let f = |s: u32| { let t = q.iter().map(|c| c >> s & 0x00FF_00FF).sum::<u32>() + 0x0002_0002; t >> 2 & 0x00FF_00FF }; px.push(f(0) | f(8) << 8); } } Level { w, h, px } }
}
impl Tex { fn level(&self, s: f32) -> &Level { let k = (s.max(1.0).log2() + 0.5) as usize; &self.l[k.min(self.l.len() - 1)] } }
struct Out(*mut u32); unsafe impl Sync for Out {}
fn mix(h: u64, v: u64) -> u64 { (h.rotate_left(5) ^ v).wrapping_mul(0x517c_c1b7_2722_0a95) }

impl Raster {
    pub fn textures(&mut self, d: &TexturesDelta) {
        for (id, l) in &d.set { for i in l { self.ver += 1; let ImageData::Color(c) = &i.image; let [w, h] = c.size(); let src = c.pixels(); let lut = (*id == TextureId::Managed(0) && crate::gfx::gdi_text(crate::gfx::sk().id)).then(|| { let light = crate::gfx::sk().text.r() < 100; std::array::from_fn::<u8, 256, _>(|i| { let v = i as f32 / 255.0; ((if light { v.powf(0.8) } else { 2.0 * v - v * v }) * 255.0 + 0.5) as u8 }) }); let conv = |c: &Color32| { let [mut r, mut g, mut b, mut a] = c.to_array(); if let Some(l) = &lut { if r == a && g == a && b == a { let k = l[a as usize]; (r, g, b, a) = (k, k, k, k); } } (a as u32) << 24 | (r as u32) << 16 | (g as u32) << 8 | b as u32 };
            if let Some([x, y]) = i.pos { if let Some(t) = self.tex.get_mut(id) { let l = &mut t.l[0]; for j in 0..h { if y + j < l.h && x + w <= l.w { for (d, s) in l.px[(y + j) * l.w + x..][..w].iter_mut().zip(&src[j * w..]) { *d = conv(s); } } } t.ver = self.ver; t.solid = false; } continue; }
            let mut l = vec![Level { w, h, px: src.iter().map(conv).collect() }]; if i.options.mipmap_mode.is_some() { while l.last().unwrap().w.min(l.last().unwrap().h) > 8 { let n = l.last().unwrap().half(); l.push(n); } } let solid = l[0].px.iter().all(|c| c >> 24 == 255); self.tex.insert(*id, Tex { l, ver: self.ver, solid }); } }
    }
    pub fn reset(&mut self) { self.hash.fill(0); }
    pub fn free(&mut self, d: &TexturesDelta) { for i in &d.free { self.tex.remove(i); } }
    /// Рисует кадр. Возвращает изменившиеся прямоугольники (x, y, w, h).
    pub fn draw(&mut self, w: i32, h: i32, ppp: f32, prims: &[ClippedPrimitive]) -> Vec<[i32; 4]> {
        let (nx, ny) = ((w + TW - 1) / TW, (h + TH - 1) / TH); if (w, h) != (self.w, self.h) { (self.w, self.h) = (w, h); self.px = vec![0xFF00_0000; (w * h) as usize]; self.hash = vec![0; (nx * ny) as usize]; }
        let mut ops: Vec<Op> = Vec::with_capacity(4096); for p in prims { let c = &p.clip_rect; let r = |v: f32, m: i32| ((v * ppp).round() as i32).clamp(0, m); let clip = [r(c.min.x, w), r(c.min.y, h), r(c.max.x, w), r(c.max.y, h)]; if clip[0] < clip[2] && clip[1] < clip[3] { if let Primitive::Mesh(m) = &p.primitive { self.mesh(m, ppp, clip, &mut ops); } } }
        let n = (nx * ny) as usize; let mut bins: Vec<Vec<u32>> = vec![vec![]; n]; let mut hash = vec![1u64; n]; for (i, o) in ops.iter().enumerate() { for y in o.b[1] / TH..=(o.b[3] - 1) / TH { for x in o.b[0] / TW..=(o.b[2] - 1) / TW { let k = (y * nx + x) as usize; bins[k].push(i as u32); hash[k] = mix(hash[k], o.h); } } }
        let dirty: Vec<usize> = (0..n).filter(|k| hash[*k] != self.hash[*k]).collect(); self.hash = hash; if dirty.is_empty() { return vec![]; }
        let out = Out(self.px.as_mut_ptr()); let next = AtomicUsize::new(0); let tex = &self.tex; let work = || { let out = &out; loop { let Some(&k) = dirty.get(next.fetch_add(1, Relaxed)) else { break }; let (x, y) = (k as i32 % nx * TW, k as i32 / nx * TH); let t = [x, y, (x + TW).min(w), (y + TH).min(h)];
            // плитки не пересекаются, поэтому потоки пишут каждый в своё место
            let row = |y: i32, a: i32, b: i32| unsafe { std::slice::from_raw_parts_mut(out.0.add((y * w + a) as usize), (b - a) as usize) }; // всё, что лежит под последней сплошной заливкой на всю плитку, рисовать незачем
            let full = |o: &Op| o.b[0] <= t[0] && o.b[1] <= t[1] && o.b[2] >= t[2] && o.b[3] >= t[3] && match &o.k { Kind::Fill(c) => c >> 24 == 255, Kind::Blit { c, t, .. } => *c == u32::MAX && tex.get(t).is_some_and(|t| t.solid), _ => false }; let from = bins[k].iter().rposition(|i| full(&ops[*i as usize])); if from.is_none() { for y in t[1]..t[3] { row(y, t[0], t[2]).fill(0xFF00_0000); } }
            for i in &bins[k][from.unwrap_or(0)..] { let o = &ops[*i as usize]; let b = [o.b[0].max(t[0]), o.b[1].max(t[1]), o.b[2].min(t[2]), o.b[3].min(t[3])]; if b[0] < b[2] && b[1] < b[3] { paint(&o.k, b, tex, &row); } } } };
        let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1).min(8).min(dirty.len() / 6 + 1); if threads == 1 { work(); } else { std::thread::scope(|s| { for _ in 1..threads { s.spawn(work); } work(); }); }
        let mut r: Vec<[i32; 4]> = vec![]; for k in dirty { let (x, y) = (k as i32 % nx * TW, k as i32 / nx * TH); let q = [x, y, TW.min(w - x), TH.min(h - y)]; match r.last_mut() { Some(l) if l[1] == y && l[0] + l[2] == x => l[2] += q[2], _ => r.push(q) } } r
    }
    fn mesh(&self, m: &egui::epaint::Mesh, ppp: f32, clip: [i32; 4], ops: &mut Vec<Op>) {
        let Some(tex) = self.tex.get(&m.texture_id) else { return }; let white = m.texture_id == TextureId::Managed(0); let base = mix(mix(7, tex.ver), match m.texture_id { TextureId::Managed(i) => i, TextureId::User(i) => !i }); let base0 = mix(9, 9); let g = |i: u32| { let v = &m.vertices[i as usize]; V { x: v.pos.x * ppp, y: v.pos.y * ppp, u: v.uv.x, v: v.uv.y, c: v.color } };
        let px = |a: f32| (a - 0.5).ceil() as i32; let mut i = 0; let ix = &m.indices; while i + 3 <= ix.len() {
            let v = [g(ix[i]), g(ix[i + 1]), g(ix[i + 2])]; let plain = |v: &V| white && v.u == 0.0 && v.v == 0.0; let flat = plain(&v[0]) && plain(&v[1]) && plain(&v[2]);
            if i + 6 <= ix.len() { let q = [v[0], v[1], v[2], g(ix[i + 3]), g(ix[i + 4]), g(ix[i + 5])]; if let Some((a, b)) = rect(&q) { let bb = [px(a.x).max(clip[0]), px(a.y).max(clip[1]), px(b.x).min(clip[2]), px(b.y).min(clip[3])]; i += 6; let c = pack(a.c); if bb[0] < bb[2] && bb[1] < bb[3] && c != 0 { let h0 = bb.iter().fold(if flat { base0 } else { base }, |h, x| mix(h, *x as u64)); if flat { ops.push(Op { b: bb, k: Kind::Fill(c), h: mix(h0, c as u64) }); } else { let r = [a.x, a.y, b.x, b.y]; let uv = [a.u, a.v, b.u, b.v]; let h = r.iter().chain(&uv).fold(mix(h0, c as u64), |h, x| mix(h, x.to_bits() as u64)); ops.push(Op { b: bb, k: Kind::Blit { r, uv, c, t: m.texture_id }, h }); } } continue; } }
            i += 3; if v.iter().all(|v| v.c == Color32::TRANSPARENT) { continue; } let f = |k: fn(&V) -> f32| (v.iter().map(k).fold(f32::MAX, f32::min), v.iter().map(k).fold(f32::MIN, f32::max)); let ((x0, x1), (y0, y1)) = (f(|v| v.x), f(|v| v.y)); let bb = [(x0.floor() as i32).max(clip[0]), (y0.floor() as i32).max(clip[1]), (x1.ceil() as i32).min(clip[2]), (y1.ceil() as i32).min(clip[3])]; if bb[0] >= bb[2] || bb[1] >= bb[3] { continue; }
            let mut h = bb.iter().fold(if flat { base0 } else { base }, |h, x| mix(h, *x as u64)); for v in &v { h = mix(mix(h, (v.x.to_bits() as u64) << 32 | v.y.to_bits() as u64), u32::from_ne_bytes(v.c.to_array()) as u64); if !flat { h = mix(h, (v.u.to_bits() as u64) << 32 | v.v.to_bits() as u64); } } ops.push(Op { b: bb, k: Kind::Tri { v, t: (!flat).then_some(m.texture_id), flat: v[0].c == v[1].c && v[1].c == v[2].c }, h });
        }
    }
}
/// Два треугольника образуют прямоугольник одного цвета? Тогда левый верхний и правый нижний углы.
fn rect(q: &[V; 6]) -> Option<(V, V)> {
    let c = q[0].c; if q.iter().any(|v| v.c != c) { return None; } let (mut a, mut b) = (q[0], q[0]); for v in q { if v.x <= a.x && v.y <= a.y { a = *v; } if v.x >= b.x && v.y >= b.y { b = *v; } } if a.x >= b.x || a.y >= b.y { return None; } let mut n = [0u8; 4]; for v in q { let (l, t) = (v.x == a.x, v.y == a.y); if !(l || v.x == b.x) || !(t || v.y == b.y) || v.u != if l { a.u } else { b.u } || v.v != if t { a.v } else { b.v } { return None; } n[(!l) as usize + (!t) as usize * 2] += 1; }
    // общая диагональ встречается дважды, остальные углы — по разу
    (n == [1, 2, 2, 1] || n == [2, 1, 1, 2]).then_some((a, b))
}
fn paint<'a>(k: &Kind, b: [i32; 4], tex: &HashMap<TextureId, Tex>, row: &impl Fn(i32, i32, i32) -> &'a mut [u32]) {
    match *k {
        Kind::Fill(c) => for y in b[1]..b[3] { let r = row(y, b[0], b[2]); if c >> 24 == 255 { r.fill(c); } else { let k = 255 - (c >> 24); for d in r { *d = c + scale(*d, k); } } },
        Kind::Blit { r, uv, c, t } => { let Some(t) = tex.get(&t) else { return }; let l0 = &t.l[0]; let (sx, sy) = ((uv[2] - uv[0]) * l0.w as f32 / (r[2] - r[0]), (uv[3] - uv[1]) * l0.h as f32 / (r[3] - r[1])); let l = t.level(sx.abs().min(sy.abs())); let (kx, ky) = (l.w as f64 / l0.w as f64, l.h as f64 / l0.h as f64); let (dx, dy) = (sx as f64 * kx, sy as f64 * ky);
            let u0 = uv[0] as f64 * l.w as f64 + (b[0] as f64 + 0.5 - r[0] as f64) * dx; let v0 = uv[1] as f64 * l.h as f64 + (b[1] as f64 + 0.5 - r[1] as f64) * dy; let near = |x: f64| ((x - 0.5) - (x - 0.5).round()).abs() < 0.04; let one = (dx - 1.0).abs() < 2e-3 && (dy - 1.0).abs() < 2e-3 && near(u0) && near(v0) && near(u0 + (b[2] - b[0] - 1) as f64 * dx);
            // сплошная картинка с увеличением (фон окна): сначала смешиваем две строки источника, потом идём по точкам
            if t.solid && c == u32::MAX && dx > 0.0 && dx < 1.0 && dy > 0.0 && dy < 1.0 { let cx = |x: i64| x.clamp(0, l.w as i64 - 1) as usize; let cy = |y: i64| y.clamp(0, l.h as i64 - 1) as usize * l.w; let a = ((u0 - 0.5).floor() as i64) - 1; let n = ((b[2] - b[0]) as f64 * dx) as usize + 5; let mut line = vec![0u32; n]; let du = (dx * 65536.0) as i64;
                for y in b[1]..b[3] { let v = ((v0 + (y - b[1]) as f64 * dy) * 65536.0) as i64 - 32768; let (y0, y1, ky) = (cy(v >> 16), cy((v >> 16) + 1), (v >> 8 & 255) as u32); for (i, q) in line.iter_mut().enumerate() { let x = cx(a + i as i64); *q = lerp(l.px[y0 + x], l.px[y1 + x], ky); } let mut u = (u0 * 65536.0) as i64 - 32768 - (a << 16); for d in row(y, b[0], b[2]) { let i = (u >> 16) as usize; *d = lerp(line[i.min(n - 2)], line[(i + 1).min(n - 1)], (u >> 8 & 255) as u32) | 0xFF00_0000; u += du; } } return; }
            for y in b[1]..b[3] { let v = v0 + (y - b[1]) as f64 * dy; let r = row(y, b[0], b[2]); if one { let vy = (v.floor().max(0.0) as usize).min(l.h - 1); let x0 = u0.floor() as i64; for (i, d) in r.iter_mut().enumerate() { let s = l.px[vy * l.w + (x0 + i as i64).clamp(0, l.w as i64 - 1) as usize]; if s != 0 { put(d, s, c); } } } else { let v = (v * 65536.0) as i64; let mut u = (u0 * 65536.0) as i64; let du = (dx * 65536.0) as i64; for d in r { let s = l.at(u, v); u += du; if s != 0 { put(d, s, c); } } } } }
        Kind::Tri { mut v, t, flat } => {
            let f = |x: f32| (x * 256.0).round() as i64; let area = |v: &[V; 3]| (f(v[1].x) - f(v[0].x)) * (f(v[2].y) - f(v[0].y)) - (f(v[1].y) - f(v[0].y)) * (f(v[2].x) - f(v[0].x)); let mut a = area(&v); if a == 0 { return; } if a < 0 { v.swap(1, 2); a = -a; }
            // рёбра: E(x) = A*x + B, внутри E >= 0; ребро, общее для двух треугольников, принадлежит ровно одному
            let e = [(0, 1), (1, 2), (2, 0)].map(|(i, j)| { let (x0, y0, x1, y1) = (f(v[i].x), f(v[i].y), f(v[j].x), f(v[j].y)); let (ax, ay) = (y0 - y1, x1 - x0); let top = ax > 0 || ax == 0 && ay > 0; (ax * 256, ay * 256, -(ax * x0 + ay * y0) + (ax + ay) * 128 - (!top) as i64) });
            let ar = a as f64 / 65536.0; let grad = |g: [f64; 3]| { let (x, y) = (|i: usize| f(v[i].x) as f64 / 256.0, |i: usize| f(v[i].y) as f64 / 256.0); let (d1, d2) = (g[1] - g[0], g[2] - g[0]); let gx = (d1 * (y(2) - y(0)) - d2 * (y(1) - y(0))) / ar; let gy = (d2 * (x(1) - x(0)) - d1 * (x(2) - x(0))) / ar; (g[0] + gx * (0.5 - x(0)) + gy * (0.5 - y(0)), gx, gy) };
            let ch = |n: usize| grad([0, 1, 2].map(|i| v[i].c.to_array()[n] as f64)); let col = pack(v[0].c); let cg = if flat { [(0.0, 0.0, 0.0); 4] } else { [ch(0), ch(1), ch(2), ch(3)] }; let tx = t.and_then(|t| tex.get(&t)); if t.is_some() && tx.is_none() { return; } let (ug, vg) = (grad([0, 1, 2].map(|i| v[i].u as f64)), grad([0, 1, 2].map(|i| v[i].v as f64))); let lv = tx.map(|t| { let l = &t.l[0]; let s = ((ug.1 * l.w as f64).hypot(vg.1 * l.h as f64)).min((ug.2 * l.w as f64).hypot(vg.2 * l.h as f64)); t.level(s as f32) });
            for y in b[1]..b[3] { let (mut lo, mut hi) = (b[0] as i64, b[2] as i64); for (ax, ay, c) in e { let q = ay * y as i64 + c; if ax > 0 { lo = lo.max((-q + ax - 1).div_euclid(ax)); } else if ax < 0 { hi = hi.min(q.div_euclid(-ax) + 1); } else if q < 0 { hi = lo; } } if lo >= hi { continue; } let r = row(y, lo as i32, hi as i32); let (x, y) = (lo as f64, y as f64);
                if flat && lv.is_none() { for d in r { over(d, col); } continue; } let st = |g: (f64, f64, f64)| (g.0 + g.1 * x + g.2 * y) as f32; let mut c = cg.map(st); let dc = cg.map(|g| g.1 as f32); let (mut u, mut w, du, dw) = match lv { Some(l) => (((ug.0 + ug.1 * x + ug.2 * y) * l.w as f64 * 65536.0) as i64, ((vg.0 + vg.1 * x + vg.2 * y) * l.h as f64 * 65536.0) as i64, (ug.1 * l.w as f64 * 65536.0) as i64, (vg.1 * l.h as f64 * 65536.0) as i64), None => (0, 0, 0, 0) };
                for d in r { let mut s = if flat { col } else { let a = (c[3] + 0.5).clamp(0.0, 255.0) as u32; let q = |v: f32| ((v + 0.5).max(0.0) as u32).min(a); a << 24 | q(c[0]) << 16 | q(c[1]) << 8 | q(c[2]) }; if let Some(l) = lv { s = mul(s, l.at(u, w)); u += du; w += dw; } if !flat { for i in 0..4 { c[i] += dc[i]; } } over(d, s); } }
        }
    }
}

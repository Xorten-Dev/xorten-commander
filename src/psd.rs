//! Файлы Photoshop (psd, psb): читается готовая сведённая картинка, которую Photoshop кладёт в конец файла. Слои не нужны.
use std::io::{Error, Read, Result, Seek, SeekFrom};
struct Head { big: bool, ch: usize, h: usize, w: usize, depth: usize, mode: u16 }
fn n<const N: usize>(r: &mut impl Read) -> Result<u64> { let mut b = [0u8; N]; r.read_exact(&mut b)?; Ok(b.iter().fold(0, |a, x| a << 8 | *x as u64)) }
fn bad() -> Error { Error::other("psd") }
fn head(r: &mut impl Read) -> Result<Head> {
    let mut s = [0u8; 4]; r.read_exact(&mut s)?; let v = n::<2>(r)?; if &s != b"8BPS" || !(1..=2).contains(&v) { return Err(bad()); } n::<6>(r)?;
    let (ch, h, w, depth, mode) = (n::<2>(r)? as usize, n::<4>(r)? as usize, n::<4>(r)? as usize, n::<2>(r)? as usize, n::<2>(r)? as u16); if w == 0 || h == 0 || ch == 0 || ch > 56 || w.saturating_mul(h) > 200_000_000 { return Err(bad()); } Ok(Head { big: v == 2, ch, h, w, depth, mode })
}
fn open(p: &str) -> Result<std::io::BufReader<std::fs::File>> { Ok(std::io::BufReader::with_capacity(1 << 18, std::fs::File::open(crate::sys::long(p))?)) }
pub fn is(p: &str) -> bool { matches!(crate::model::ext_of(p).as_str(), ".psd" | ".psb") }
pub fn size(p: &str) -> Option<(u32, u32)> { let h = head(&mut open(p).ok()?).ok()?; Some((h.w as u32, h.h as u32)) }
pub fn load(p: &str) -> Option<image::RgbaImage> { read(&mut open(p).ok()?).ok() }
fn read(r: &mut (impl Read + Seek)) -> Result<image::RgbaImage> {
    let hd = head(r)?; let bytes = match hd.depth { 8 => 1, 16 => 2, _ => return Err(bad()) }; let (w, h) = (hd.w, hd.h);
    let pal_len = n::<4>(r)?; let mut pal = vec![]; if hd.mode == 2 && pal_len == 768 { pal = vec![0u8; 768]; r.read_exact(&mut pal)?; } else { r.seek(SeekFrom::Current(pal_len as i64))?; }
    let res = n::<4>(r)?; r.seek(SeekFrom::Current(res as i64))?; let lay = if hd.big { n::<8>(r)? } else { n::<4>(r)? }; let end = r.stream_position()? + lay;
    // отрицательное число слоёв значит, что первый лишний канал — общая прозрачность, а не сохранённое выделение
    let mut clear = false; if lay > 8 { let info = if hd.big { n::<8>(r)? } else { n::<4>(r)? }; if info > 1 { clear = (n::<2>(r)? as u16 as i16) < 0; } } r.seek(SeekFrom::Start(end))?;
    let base = match hd.mode { 1 | 2 | 8 => 1, 3 => 3, 4 => 4, _ => return Err(bad()) }; if hd.ch < base { return Err(bad()); } let used = base + (clear && hd.ch > base) as usize; let row = w * bytes; let pack = n::<2>(r)?;
    let mut ch = vec![vec![0u8; w * h]; used]; let mut line = vec![0u8; row];
    let lens: Vec<usize> = match pack { 0 => vec![], 1 => { let k = if hd.big { 4 } else { 2 }; let mut b = vec![0u8; hd.ch * h * k]; r.read_exact(&mut b)?; b.chunks_exact(k).map(|c| c.iter().fold(0, |a, x| a << 8 | *x as usize)).collect() } _ => return Err(bad()) };
    let mut z = vec![]; for (c, out) in ch.iter_mut().enumerate() { for y in 0..h {
        if pack == 0 { r.read_exact(&mut line)?; } else { let l = lens[c * h + y]; if l > row * 2 + 256 { return Err(bad()); } z.resize(l, 0); r.read_exact(&mut z)?; let (mut i, mut o) = (0, 0); while i < l && o < row { let k = z[i] as i8; i += 1; if k >= 0 { let m = (k as usize + 1).min(row - o).min(l - i); line[o..o + m].copy_from_slice(&z[i..i + m]); i += k as usize + 1; o += m; } else if k != -128 { if i >= l { break; } let m = (1 - k as isize) as usize; let e = (o + m).min(row); line[o..e].fill(z[i]); i += 1; o = e; } } }
        let d = &mut out[y * w..][..w]; if bytes == 1 { d.copy_from_slice(&line); } else { for (x, q) in d.iter_mut().zip(line.chunks_exact(2)) { *x = q[0]; } }
    } }
    let mut px = Vec::with_capacity(w * h * 4); for i in 0..w * h {
        let v = ch[0][i]; let c = match hd.mode { 2 if pal.len() == 768 => { let v = v as usize; [pal[v], pal[256 + v], pal[512 + v]] } 3 => [v, ch[1][i], ch[2][i]], 4 => { let k = ch[3][i] as u32; [0, 1, 2].map(|j| (ch[j][i] as u32 * k / 255) as u8) } _ => [v; 3] };
        let a = if used > base { ch[base][i] } else { 255 }; let c = if used > base && a > 0 && a < 255 { c.map(|v| ((v as i32 - 255 + a as i32) * 255 / a as i32).clamp(0, 255) as u8) } else { c }; px.extend_from_slice(&[c[0], c[1], c[2], a]);
    } image::RgbaImage::from_raw(w as u32, h as u32, px).ok_or_else(bad)
}

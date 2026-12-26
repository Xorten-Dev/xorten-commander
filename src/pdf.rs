//! Чтение PDF через PDFium. Библиотека лежит внутри программы и распаковывается при первом открытии PDF.
use libloading::Library;
use std::{ffi::{c_int, c_ulong, c_void}, fs::File, io::{Read, Seek, SeekFrom}, sync::{Mutex, OnceLock}};
#[cfg(windows)] static DLL: &[u8] = include_bytes!("../pdfium/pdfium.dll");
type P = *mut c_void;
#[repr(C)] struct Access { len: c_ulong, get: extern "C" fn(P, c_ulong, *mut u8, c_ulong) -> c_int, param: P }
struct Api { load: unsafe extern "C" fn(*mut Access, *const u8) -> P, err: unsafe extern "C" fn() -> c_ulong, close: unsafe extern "C" fn(P), count: unsafe extern "C" fn(P) -> c_int, size: unsafe extern "C" fn(P, c_int, *mut [f32; 2]) -> c_int, page: unsafe extern "C" fn(P, c_int) -> P, page_close: unsafe extern "C" fn(P), bmp: unsafe extern "C" fn(c_int, c_int, c_int, *mut u8, c_int) -> P, bmp_free: unsafe extern "C" fn(P), render: unsafe extern "C" fn(P, P, c_int, c_int, c_int, c_int, c_int, c_int), tpage: unsafe extern "C" fn(P) -> P, tclose: unsafe extern "C" fn(P), tcount: unsafe extern "C" fn(P) -> c_int, tget: unsafe extern "C" fn(P, c_int, c_int, *mut u16) -> c_int }
unsafe impl Send for Api {} unsafe impl Sync for Api {}
static LOCK: Mutex<()> = Mutex::new(());      // PDFium не многопоточный: все вызовы под одним замком
fn api() -> Result<&'static Api, String> {
    static A: OnceLock<Result<Api, String>> = OnceLock::new();
    A.get_or_init(|| unsafe {
        #[cfg(windows)] let path = { let d = std::env::var("LOCALAPPDATA").map(std::path::PathBuf::from).unwrap_or(std::env::temp_dir()).join("XORTEN COMMANDER"); let p = d.join("pdfium.dll"); if std::fs::read(&p).map(|b| b != DLL).unwrap_or(true) { let _ = std::fs::create_dir_all(&d); let t = d.join(format!("pdfium-{}.tmp", std::process::id())); std::fs::write(&t, DLL).map_err(|e| e.to_string())?; std::fs::rename(&t, &p).map_err(|e| e.to_string())?; } p };
        #[cfg(not(windows))] let path = concat!(env!("CARGO_MANIFEST_DIR"), "/pdfium/libpdfium.so");
        let l = Box::leak(Box::new(Library::new(path).map_err(|e| tf!("Не загрузилась библиотека PDF: {e}", "The PDF library didn't load: {e}"))?)); macro_rules! f { ($n:literal) => { *l.get($n).map_err(|e| e.to_string())? } }
        let init: unsafe extern "C" fn() = f!(b"FPDF_InitLibrary"); init();
        Ok(Api { load: f!(b"FPDF_LoadCustomDocument"), err: f!(b"FPDF_GetLastError"), close: f!(b"FPDF_CloseDocument"), count: f!(b"FPDF_GetPageCount"), size: f!(b"FPDF_GetPageSizeByIndexF"), page: f!(b"FPDF_LoadPage"), page_close: f!(b"FPDF_ClosePage"), bmp: f!(b"FPDFBitmap_CreateEx"), bmp_free: f!(b"FPDFBitmap_Destroy"), render: f!(b"FPDF_RenderPageBitmap"), tpage: f!(b"FPDFText_LoadPage"), tclose: f!(b"FPDFText_ClosePage"), tcount: f!(b"FPDFText_CountChars"), tget: f!(b"FPDFText_GetText") })
    }).as_ref().map_err(|e| e.clone())
}
extern "C" fn get(p: P, pos: c_ulong, b: *mut u8, n: c_ulong) -> c_int { let f = unsafe { &mut *(p as *mut File) }; let s = unsafe { std::slice::from_raw_parts_mut(b, n as usize) }; (f.seek(SeekFrom::Start(pos as u64)).is_ok() && f.read_exact(s).is_ok()) as c_int }
pub struct Pdf { doc: P, _acc: Box<Access>, file: *mut File, pub pages: Vec<(f32, f32)> }
unsafe impl Send for Pdf {} unsafe impl Sync for Pdf {}
pub enum PErr { Password(bool), Msg(String) }
impl Pdf {
    pub fn open(p: &str, pw: Option<&str>) -> Result<Pdf, PErr> {
        let f = File::open(crate::sys::long(p)).map_err(|e| PErr::Msg(crate::model::io_ru(&e)))?; let len = f.metadata().map(|m| m.len()).unwrap_or(0); let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner()); let a = api().map_err(PErr::Msg)?;
        let file = Box::into_raw(Box::new(f)); let mut acc = Box::new(Access { len: len as c_ulong, get, param: file as P }); let pwz = pw.map(|w| { let mut b = w.as_bytes().to_vec(); b.push(0); b }); let doc = unsafe { (a.load)(&mut *acc, pwz.as_ref().map(|b| b.as_ptr()).unwrap_or(std::ptr::null())) };
        if doc.is_null() { let e = unsafe { (a.err)() }; drop(unsafe { Box::from_raw(file) }); return Err(if e == 4 { PErr::Password(pw.is_some()) } else { PErr::Msg(tr!("PDF повреждён или имеет неизвестный формат.", "The PDF is damaged or has an unknown format.").into()) }); }
        let n = unsafe { (a.count)(doc) }; let pages = (0..n).map(|i| { let mut s = [0f32; 2]; unsafe { (a.size)(doc, i, &mut s) }; if s[0] > 1.0 && s[1] > 1.0 { (s[0], s[1]) } else { (595.0, 842.0) } }).collect(); Ok(Pdf { doc, _acc: acc, file, pages })
    }
    /// Страница в RGBA.
    pub fn render(&self, i: usize, w: usize, h: usize) -> Vec<u8> {
        let mut px = vec![255u8; w * h * 4]; let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner()); let Ok(a) = api() else { return px }; unsafe { let p = (a.page)(self.doc, i as c_int); if !p.is_null() { let b = (a.bmp)(w as c_int, h as c_int, 4, px.as_mut_ptr(), (w * 4) as c_int); (a.render)(b, p, 0, 0, w as c_int, h as c_int, 0, 1 | 0x10); (a.bmp_free)(b); (a.page_close)(p); } } for c in px.chunks_exact_mut(4) { c[3] = 255; } px     // 0x10 — сразу порядок RGB
    }
    pub fn text(&self, i: usize) -> String { let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner()); let Ok(a) = api() else { return String::new() }; unsafe { let p = (a.page)(self.doc, i as c_int); if p.is_null() { return String::new(); } let t = (a.tpage)(p); let mut s = String::new(); if !t.is_null() { let n = (a.tcount)(t); if n > 0 { let mut b = vec![0u16; n as usize + 1]; let k = (a.tget)(t, 0, n, b.as_mut_ptr()); s = String::from_utf16_lossy(&b[..(k.max(1) - 1) as usize]); } (a.tclose)(t); } (a.page_close)(p); s } }
}
impl Drop for Pdf { fn drop(&mut self) { let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner()); if let Ok(a) = api() { unsafe { (a.close)(self.doc); drop(Box::from_raw(self.file)); } } } }

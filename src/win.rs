//! Вызовы Windows: диски, корзина, значки, меню, буфер обмена, сеть, перетаскивание наружу.
use crate::model::Disk;
use std::{ffi::c_void, mem::size_of, ptr};
use windows::{core::*, Win32::{Foundation::*, Graphics::Gdi::*, NetworkManagement::NetManagement::*, Security::Authorization::*, Security::*, Storage::FileSystem::*, System::{Com::*, DataExchange::*, LibraryLoader::*, Memory::*, Ole::*, Threading::*}, UI::{Input::KeyboardAndMouse::*, Shell::*, Shell::Common::*, WindowsAndMessaging::*}}};
fn w(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }
fn pc(v: &[u16]) -> PCWSTR { PCWSTR(v.as_ptr()) }
fn s16(b: &[u16]) -> String { String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())]) }
/// COM в текущем потоке; у оболочки Windows должен быть STA.
pub fn com() { unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE); } }

// ---------- диски ----------
fn roots() -> Vec<(String, u32)> { let m = unsafe { GetLogicalDrives() }; (0..26).filter(|i| m >> i & 1 == 1).map(|i| { let r = format!("{}:\\", (b'A' + i) as char); let t = unsafe { GetDriveTypeW(pc(&w(&r))) }; (r, t) }).filter(|x| x.1 > 1).collect() }
pub fn space(p: &str) -> (u64, u64) { let (mut a, mut t) = (0u64, 0u64); let p = if p.ends_with('\\') { p.to_string() } else { format!("{p}\\") }; unsafe { let _ = GetDiskFreeSpaceExW(pc(&w(&p)), Some(&mut a), Some(&mut t), None); } (t, a) }
fn volume(r: &str) -> Option<(String, String)> { let (mut l, mut f) = ([0u16; 261], [0u16; 64]); unsafe { GetVolumeInformationW(pc(&w(r)), Some(&mut l), None, None, None, Some(&mut f)).ok()?; } Some((s16(&l), s16(&f))) }
pub fn drives() -> Vec<(String, Disk, String, u64, u64, String)> {
    unsafe { let _ = SetErrorMode(1u32.into_mode()); }
    roots().into_iter().map(|(r, t)| { let d = match t { 2 => Disk::Removable, 3 => Disk::Fixed, 4 => Disk::Net, 5 => Disk::Cd, _ => Disk::Other }; let (l, f) = volume(&r).unwrap_or_default(); let (total, free) = if f.is_empty() { (0, 0) } else { space(&r) }; (r, d, l, total, free, f) }).collect()
}
trait IntoMode { fn into_mode(self) -> windows::Win32::System::Diagnostics::Debug::THREAD_ERROR_MODE; } impl IntoMode for u32 { fn into_mode(self) -> windows::Win32::System::Diagnostics::Debug::THREAD_ERROR_MODE { windows::Win32::System::Diagnostics::Debug::THREAD_ERROR_MODE(self) } }
#[allow(non_snake_case)] unsafe fn SetErrorMode(m: windows::Win32::System::Diagnostics::Debug::THREAD_ERROR_MODE) -> u32 { unsafe { windows::Win32::System::Diagnostics::Debug::SetErrorMode(m).0 } }
pub fn drive_signature() -> String { roots().into_iter().map(|(r, t)| if t == 2 || t == 5 { format!("{r}{}", volume(&r).is_some()) } else { r }).collect() }
pub fn is_fixed(p: &str) -> bool { p.len() > 2 && unsafe { GetDriveTypeW(pc(&w(&p[..3.min(p.len())]))) } == 3 }

// ---------- папки, типы, запуск ----------
pub fn known(id: &str) -> Option<String> {
    let g = match id { "desktop" => FOLDERID_Desktop, "downloads" => FOLDERID_Downloads, "documents" => FOLDERID_Documents, "videos" => FOLDERID_Videos, "pictures" => FOLDERID_Pictures, "music" => FOLDERID_Music, _ => return None };
    unsafe { let p = SHGetKnownFolderPath(&g, KF_FLAG_DONT_VERIFY, None).ok()?; let s = p.to_string().ok(); CoTaskMemFree(Some(p.0 as *const c_void)); s }
}
pub fn type_name(ext: &str) -> String { let mut f = SHFILEINFOW::default(); let n = w(&format!("x{ext}")); unsafe { SHGetFileInfoW(pc(&n), FILE_ATTRIBUTE_NORMAL, Some(&mut f), size_of::<SHFILEINFOW>() as u32, SHGFI_USEFILEATTRIBUTES | SHGFI_TYPENAME); } s16(&f.szTypeName) }
pub fn open(p: &str) -> Option<String> {
    let d = crate::model::parent_of(p).unwrap_or_default(); let r = unsafe { ShellExecuteW(None, w!("open"), pc(&w(p)), None, pc(&w(&d)), SW_SHOWNORMAL) }.0 as isize; if r > 32 { return None; }
    match r { 31 => { verb(p, "openas", 0); None } 5 => Some(tr!("Нет доступа.", "Access denied.").into()), 2 | 3 => Some(tr!("Файл не найден.", "File not found.").into()), _ => { let e = unsafe { GetLastError() }; if e == ERROR_CANCELLED { None } else { Some(tr!("Windows не смогла открыть файл.", "Windows couldn't open the file.").into()) } } }
}
pub fn verb(p: &str, v: &str, h: isize) { let (p, v) = (w(p), w(v)); let mut i = SHELLEXECUTEINFOW { cbSize: size_of::<SHELLEXECUTEINFOW>() as u32, fMask: 0xC, hwnd: HWND(h as _), lpVerb: pc(&v), lpFile: pc(&p), nShow: 5, ..Default::default() }; unsafe { let _ = ShellExecuteExW(&mut i); } }
pub fn terminal(d: &str) { let dw = w(d); for (e, a) in [("wt.exe", "-d ."), ("powershell.exe", "")] { if unsafe { ShellExecuteW(None, w!("open"), pc(&w(e)), pc(&w(a)), pc(&dw), SW_SHOWNORMAL) }.0 as isize > 32 { return; } } }

// ---------- операции с файлами ----------
fn multi<'a>(l: impl Iterator<Item = &'a str>) -> Vec<u16> { let mut v = vec![]; for s in l { v.extend(s.encode_utf16()); v.push(0); } v.push(0); v }
pub fn file_op<'a>(f: u32, from: impl Iterator<Item = &'a str>, to: Option<Vec<&'a str>>, flags: u16) -> (Option<String>, bool) {
    com(); let from = multi(from); let to = to.map(|t| multi(t.into_iter())); let mut op = SHFILEOPSTRUCTW { wFunc: f, pFrom: pc(&from), pTo: to.as_ref().map(|t| pc(t)).unwrap_or(PCWSTR::null()), fFlags: flags, ..Default::default() }; let r = unsafe { SHFileOperationW(&mut op) };
    if r == 0x4C7 || r == 0x75 { return (None, true); } ((r != 0).then(|| tf!("Windows не смогла выполнить операцию (код 0x{r:X}).", "Windows couldn't complete the operation (code 0x{r:X}).")), op.fAnyOperationsAborted.as_bool())
}
pub fn empty_bin() { com(); unsafe { let _ = SHEmptyRecycleBinW(None, None, SHERB_NOCONFIRMATION | SHERB_NOSOUND); } }
pub fn bins() -> Vec<String> {
    let sid = unsafe { (|| -> Option<String> { let mut t = HANDLE::default(); OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut t).ok()?; let mut n = 0; let _ = GetTokenInformation(t, TokenUser, None, 0, &mut n); let mut b = vec![0u64; n as usize / 8 + 1]; let r = GetTokenInformation(t, TokenUser, Some(b.as_mut_ptr() as _), n, &mut n); let _ = CloseHandle(t); r.ok()?; let u = &*(b.as_ptr() as *const TOKEN_USER); let mut s = PWSTR::null(); ConvertSidToStringSidW(u.User.Sid, &mut s).ok()?; let o = s.to_string().ok(); let _ = LocalFree(Some(HLOCAL(s.0 as _))); o })() };
    let Some(sid) = sid else { return vec![] }; roots().into_iter().filter(|x| x.1 == 3 || x.1 == 2).map(|x| format!("{}$Recycle.Bin\\{sid}", x.0)).filter(|p| std::path::Path::new(p).is_dir()).collect()
}

// ---------- значки и миниатюры ----------
/// Картинка RGBA без предумножения.
pub fn image(p: &str, size: i32, icon: bool, thumb: bool) -> Option<(Vec<u8>, usize, usize)> {
    unsafe {
        let f: IShellItemImageFactory = SHCreateItemFromParsingName(pc(&w(p)), None).ok()?; let h = f.GetImage(SIZE { cx: size, cy: size }, if icon { SIIGBF_ICONONLY } else if thumb { SIIGBF_THUMBNAILONLY } else { SIIGBF_RESIZETOFIT }).ok()?; let mut b = BITMAP::default(); let r = GetObjectW(h.into(), size_of::<BITMAP>() as i32, Some(&mut b as *mut _ as _)); let (bw, bh) = (b.bmWidth, b.bmHeight.abs());
        if r == 0 || bw <= 0 || bh <= 0 { let _ = DeleteObject(h.into()); return None; } let mut px = vec![0u8; (bw * bh * 4) as usize]; let mut bi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: bw, biHeight: -bh, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() }; let dc = GetDC(None); let ok = GetDIBits(dc, h, 0, bh as u32, Some(px.as_mut_ptr() as _), &mut bi, DIB_RGB_COLORS); ReleaseDC(None, dc); let _ = DeleteObject(h.into()); if ok == 0 { return None; }
        let seen = px.chunks_exact(4).filter(|c| c[3] != 0).count(); if seen > 0 && seen < px.len() / 200 { return None; }      // почти пустая картинка — лучше свой значок
        for c in px.chunks_exact_mut(4) { c.swap(0, 2); if seen == 0 { c[3] = 255; } } Some((px, bw as usize, bh as usize))
    }
}
/// Есть ли у типа файла своя программа со значком. Без неё Windows даёт пустой лист, тогда лучше наш значок.
pub fn has_program(ext: &str) -> bool { let mut n = 0u32; unsafe { let _ = AssocQueryStringW(ASSOCF_INIT_IGNOREUNKNOWN, ASSOCSTR_DEFAULTICON, pc(&w(ext)), None, None, &mut n); } n > 1 }
// ---------- буфер обмена (совместим с Проводником) ----------
struct Clip; impl Clip { fn open(h: isize) -> Option<Clip> { for _ in 0..10 { if unsafe { OpenClipboard(Some(HWND(h as _))) }.is_ok() { return Some(Clip); } std::thread::sleep(std::time::Duration::from_millis(15)); } None } } impl Drop for Clip { fn drop(&mut self) { unsafe { let _ = CloseClipboard(); } } }
unsafe fn put(f: u32, b: &[u8]) { unsafe { if let Ok(h) = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, b.len()) { ptr::copy_nonoverlapping(b.as_ptr(), GlobalLock(h) as *mut u8, b.len()); let _ = GlobalUnlock(h); let _ = SetClipboardData(f, Some(HANDLE(h.0))); } } }
fn effect() -> u32 { unsafe { RegisterClipboardFormatW(w!("Preferred DropEffect")) } }
pub fn set_files(l: &[String], cut: bool, h: isize) -> bool { let Some(_c) = Clip::open(h) else { return false }; unsafe { let _ = EmptyClipboard(); let mut b = vec![0u8; 20]; b[0] = 20; b[16] = 1; for c in multi(l.iter().map(|s| s.as_str())) { b.extend(c.to_le_bytes()); } put(15, &b); put(effect(), &(if cut { 2u32 } else { 5 }).to_le_bytes()); } true }
pub fn get_files(h: isize) -> (Vec<String>, bool) {
    let Some(_c) = Clip::open(h) else { return (vec![], false) }; unsafe { let Ok(d) = GetClipboardData(15) else { return (vec![], false) }; let d = HDROP(d.0); let n = DragQueryFileW(d, u32::MAX, None); let l = (0..n).map(|i| { let mut b = vec![0u16; DragQueryFileW(d, i, None) as usize + 1]; DragQueryFileW(d, i, Some(&mut b)); s16(&b) }).collect(); let cut = GetClipboardData(effect()).is_ok_and(|e| { let g = HGLOBAL(e.0); let p = GlobalLock(g) as *const u32; let c = !p.is_null() && *p & 2 != 0; let _ = GlobalUnlock(g); c }); (l, cut) }
}
pub fn get_text(h: isize) -> Option<String> { let _c = Clip::open(h)?; unsafe { let d = GetClipboardData(13).ok()?; let g = HGLOBAL(d.0); let p = GlobalLock(g) as *const u16; if p.is_null() { return None; } let s = PCWSTR(p).to_string().ok(); let _ = GlobalUnlock(g); s } }
pub fn clear_clip(h: isize) { if let Some(_c) = Clip::open(h) { unsafe { let _ = EmptyClipboard(); } } }

// ---------- сеть ----------
pub fn computers() -> Vec<(String, String)> {
    let (tx, rx) = std::sync::mpsc::channel(); std::thread::spawn(move || { com(); let _ = unsafe { (|| -> Result<()> { let root: IShellItem = SHGetKnownFolderItem(&FOLDERID_NetworkFolder, KF_FLAG_DEFAULT, None)?; let en: IEnumShellItems = root.BindToHandler(None, &BHID_EnumItems)?; loop { let mut a = [None]; let mut n = 0; en.Next(&mut a, Some(&mut n))?; let Some(i) = a[0].take() else { break }; let nm = |f| i.GetDisplayName(f).ok().and_then(|p: PWSTR| { let s = p.to_string().ok(); CoTaskMemFree(Some(p.0 as _)); s }); if let Some(p) = nm(SIGDN_DESKTOPABSOLUTEPARSING).filter(|p| p.starts_with(r"\\")) { let p = p.trim_end_matches('\\').to_string(); let _ = tx.send((nm(SIGDN_NORMALDISPLAY).unwrap_or(p.trim_start_matches('\\').into()), p)); } } Ok(()) })() }; });
    let end = std::time::Instant::now() + std::time::Duration::from_secs(20); let mut l: Vec<(String, String)> = vec![]; while let Ok(x) = rx.recv_timeout(end.saturating_duration_since(std::time::Instant::now())) { if !l.iter().any(|y| y.1.eq_ignore_ascii_case(&x.1)) { l.push(x); } } l
}
pub fn shares(s: &str) -> std::result::Result<Vec<String>, String> {
    unsafe { let mut b: *mut u8 = ptr::null_mut(); let (mut n, mut t) = (0, 0); let r = NetShareEnum(pc(&w(s)), 1, &mut b, MAX_PREFERRED_LENGTH, &mut n, &mut t, None); if r != 0 { return Err(if r == 5 { tf!("Нет доступа к {s}. Нужны логин и пароль этого компьютера.", "No access to {s}. You need a user name and password for that computer.") } else { tf!("Компьютер {s} не отвечает (код {r}).", "Computer {s} is not responding (code {r}).") }); } let l = std::slice::from_raw_parts(b as *const SHARE_INFO_1, n as usize).iter().filter(|x| x.shi1_type.0 & 0xFF == 0).filter_map(|x| x.shi1_netname.to_string().ok()).filter(|n| !n.ends_with('$')).collect(); NetApiBufferFree(Some(b as _)); Ok(l) }
}
// ---------- меню Windows и перетаскивание наружу ----------
struct Pidls(Vec<*mut ITEMIDLIST>); impl Drop for Pidls { fn drop(&mut self) { for p in &self.0 { unsafe { CoTaskMemFree(Some(*p as _)); } } } }
unsafe fn select(l: &[String]) -> Option<(IShellFolder, Pidls, Vec<*const ITEMIDLIST>)> { unsafe { let mut full = Pidls(vec![]); let mut kids = vec![]; let mut fo = None; for p in l { let mut id = ptr::null_mut(); if SHParseDisplayName(pc(&w(p)), None, &mut id, 0, None).is_err() { continue; } full.0.push(id); let mut c = ptr::null_mut(); if let Ok(f) = SHBindToParent::<IShellFolder>(id, Some(&mut c)) { fo.get_or_insert(f); kids.push(c as *const ITEMIDLIST); } } Some((fo?, full, kids)) } }
thread_local! { static CM: std::cell::RefCell<Option<IContextMenu2>> = const { std::cell::RefCell::new(None) }; }
unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT { unsafe { if matches!(m, WM_INITMENUPOPUP | WM_DRAWITEM | WM_MEASUREITEM) { if let Some(c) = CM.with(|c| c.borrow().clone()) { let _ = c.HandleMenuMsg(m, wp, lp); return LRESULT((m != WM_INITMENUPOPUP) as isize); } } DefWindowProcW(h, m, wp, lp) } }
fn host(owner: isize) -> HWND { thread_local! { static H: std::cell::Cell<isize> = const { std::cell::Cell::new(0) }; } H.with(|h| { if h.get() == 0 { unsafe { let i = GetModuleHandleW(None).unwrap_or_default(); let c = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: i.into(), lpszClassName: w!("XortenMenuHost"), ..Default::default() }; RegisterClassW(&c); if let Ok(x) = CreateWindowExW(WS_EX_TOOLWINDOW, w!("XortenMenuHost"), None, WS_POPUP, 0, 0, 0, 0, Some(HWND(owner as _)), None, Some(i.into()), None) { h.set(x.0 as isize); } } } HWND(h.get() as _) }) }
pub struct NI { pub sub: Vec<NI>, pub text: String, pub icon: Option<Vec<u8>>, pub sep: bool, pub check: bool }
pub enum Pick { Ours(usize), Verb(String), Done, None, Failed, New(std::collections::HashSet<String>) }
pub fn shift() -> bool { unsafe { GetAsyncKeyState(0x10) < 0 } }
pub fn menu_px(h: isize) -> i32 { let d = unsafe { windows::Win32::UI::HiDpi::GetDpiForWindow(HWND(h as _)) }; (16 * d.max(96) as i32 + 48) / 96 }
/// Тёмные меню Windows включаются только этими безымянными функциями; если их нет, меню останется светлым.
pub fn menu_theme(dark: bool) -> bool { unsafe {
    #[repr(C)] struct V { size: u32, major: u32, minor: u32, build: u32, plat: u32, csd: [u16; 128] } let mut v = V { size: size_of::<V>() as u32, major: 0, minor: 0, build: 0, plat: 0, csd: [0; 128] }; let Ok(n) = GetModuleHandleW(w!("ntdll.dll")) else { return false }; let Some(f) = GetProcAddress(n, s!("RtlGetVersion")) else { return false }; let f: extern "system" fn(*mut V) -> i32 = std::mem::transmute(f); f(&mut v); if v.major < 10 || v.build < 18362 { return false; }
    let Ok(u) = LoadLibraryW(w!("uxtheme.dll")) else { return false }; let (Some(a), Some(b)) = (GetProcAddress(u, PCSTR(135 as _)), GetProcAddress(u, PCSTR(136 as _))) else { return false }; let (a, b): (extern "system" fn(i32) -> i32, extern "system" fn()) = (std::mem::transmute(a), std::mem::transmute(b)); a(if dark { 2 } else { 3 }); b(); dark
} }
fn verb_of(cm: &IContextMenu, k: usize) -> String { let mut b = [0u16; 260]; unsafe { if cm.GetCommandString(k, GCS_VERBW, None, PSTR(b.as_mut_ptr() as *mut u8), 259).is_err() { return String::new(); } } s16(&b).to_lowercase() }
/// Ставит наши пункты в начало меню; номера идут подряд, вложенные — сразу за своим пунктом.
unsafe fn add_items(m: HMENU, l: &[NI], px: i32, n: &mut u32, pics: &mut Vec<HBITMAP>) -> u32 { unsafe {
    let mut pos = 0; for i in l { let id = *n; *n += 1;
        if i.sep { let _ = InsertMenuW(m, pos, MF_BYPOSITION | MF_SEPARATOR, 0, None); pos += 1; continue; } let sub = if i.sub.is_empty() { None } else { CreatePopupMenu().ok() }; if let Some(h) = sub { add_items(h, &i.sub, px, n, pics); }
        let _ = InsertMenuW(m, pos, MF_BYPOSITION | MF_STRING | if i.check { MF_CHECKED } else { MF_UNCHECKED } | if sub.is_some() { MF_POPUP } else { MF_STRING }, sub.map_or(id as usize, |h| h.0 as usize), pc(&w(&i.text)));
        if let Some(b) = &i.icon { let bi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: px, biHeight: -px, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() }; let mut bits = ptr::null_mut(); if let Ok(h) = CreateDIBSection(None, &bi, DIB_RGB_COLORS, &mut bits, None, 0) { ptr::copy_nonoverlapping(b.as_ptr(), bits as *mut u8, b.len().min((px * px * 4) as usize)); let mi = MENUITEMINFOW { cbSize: size_of::<MENUITEMINFOW>() as u32, fMask: MIIM_BITMAP, hbmpItem: h, ..Default::default() }; let _ = SetMenuItemInfoW(m, pos, true, &mi); pics.push(h); } } pos += 1;
    } pos
} }
/// Пункт id лежит во вложенном меню. Для пустого места папки это почти всегда «Создать».
unsafe fn in_sub(m: HMENU, id: u32) -> bool { unsafe { (0..GetMenuItemCount(Some(m)).max(0)).map(|k| GetSubMenu(m, k)).filter(|h| !h.is_invalid()).any(|h| (0..GetMenuItemCount(Some(h)).max(0)).any(|k| GetMenuItemID(h, k) == id)) } }
/// Меню Windows для файлов (или для пустого места папки) с нашими пунктами сверху. Звать из главного потока.
#[allow(clippy::too_many_arguments)]
pub fn shell_menu(back: Option<&str>, l: &[String], ours: &[NI], px: i32, owner: isize, at: (i32, i32), one_dir: bool) -> Pick {
    const OUR: u32 = 0x7000; com();
    unsafe {
        let ow = HWND(owner as _); let mut hold = None; let cm: Option<IContextMenu> = if let Some(d) = back { (|| { let mut id = ptr::null_mut(); SHParseDisplayName(pc(&w(d)), None, &mut id, 0, None).ok()?; let f: Result<IShellFolder> = SHBindToObject(None, id, None); hold = Some(Pidls(vec![id])); f.ok()?.CreateViewObject::<IContextMenu>(ow).ok() })() } else { select(l).and_then(|(f, full, kids)| { let r = f.GetUIObjectOf::<IContextMenu>(ow, &kids, None).ok(); hold = Some(full); r }) }; let _hold = hold;
        let Ok(m) = CreatePopupMenu() else { return Pick::Failed }; if let Some(cm) = &cm { let _ = cm.QueryContextMenu(m, 0, 1, OUR - 1, CMF_NORMAL | if back.is_none() { CMF_CANRENAME } else { 0 } | if shift() { CMF_EXTENDEDVERBS } else { 0 }); }
        let mut pics = vec![]; let mut n = OUR; let pos = add_items(m, ours, px, &mut n, &mut pics); if pos > 0 && cm.is_some() { let _ = InsertMenuW(m, pos, MF_BYPOSITION | MF_SEPARATOR, 0, None); }
        CM.with(|c| *c.borrow_mut() = cm.as_ref().and_then(|c| c.cast().ok())); let h = host(owner); let mut p = POINT { x: at.0, y: at.1 }; let _ = ClientToScreen(ow, &mut p); let _ = SetForegroundWindow(h); let id = TrackPopupMenuEx(m, (TPM_RETURNCMD | TPM_RIGHTBUTTON).0, p.x, p.y, h, None).0 as u32; let _ = PostMessageW(Some(h), WM_NULL, WPARAM(0), LPARAM(0)); let _ = SetForegroundWindow(ow);
        let r = if id == 0 { Pick::None } else if id >= OUR { Pick::Ours((id - OUR) as usize) } else if let Some(cm) = &cm {
            let k = (id - 1) as usize; let v = verb_of(cm, k); let mine = match v.as_str() { "cut" | "copy" | "delete" | "rename" => back.is_none(), "paste" | "newfolder" => back.is_some(), "open" => one_dir, _ => false }; if mine { Pick::Verb(v) } else {
                let dir = w(back.map(|s| s.to_string()).or(l.first().and_then(|p| crate::model::parent_of(p))).unwrap_or_default().as_str()); let i = CMINVOKECOMMANDINFOEX { cbSize: size_of::<CMINVOKECOMMANDINFOEX>() as u32, fMask: 0x4000 | 0x2000_0000, hwnd: ow, lpVerb: PCSTR(k as *const u8), lpVerbW: PCWSTR(k as *const u16), lpDirectoryW: pc(&dir), nShow: 1, ptInvoke: p, ..Default::default() }; // создают новый файл: запоминаем, что в папке уже было, чтобы потом найти новый и сразу дать его назвать
                let was = back.filter(|_| v != "newlink" && in_sub(m, id)).map(|d| std::fs::read_dir(crate::sys::long(d)).map(|r| r.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default());
                let _ = cm.InvokeCommand(&i as *const _ as *const CMINVOKECOMMANDINFO); match was { Some(w) => Pick::New(w), None => Pick::Done } }
        } else { Pick::Failed };
        CM.with(|c| *c.borrow_mut() = None); let _ = DestroyMenu(m); for h in pics { let _ = DeleteObject(h.into()); } r
    }
}
/// Куда ведёт ярлык .lnk. Сам ярлык при этом не чинится и ничего не спрашивает.
pub fn link_target(p: &str) -> Option<String> { com(); unsafe { let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?; let f: IPersistFile = l.cast().ok()?; f.Load(pc(&w(p)), STGM_READ).ok()?; let mut b = [0u16; 1024]; l.GetPath(&mut b, ptr::null_mut(), 0).ok()?; let s = s16(&b); (!s.is_empty()).then_some(s) } }
/// Похожа ли картинка на обычную жёлтую папку Windows того же размера.
pub fn plain_folder(i: &(Vec<u8>, usize, usize), size: i32) -> bool {
    static C: std::sync::Mutex<Vec<(i32, Option<(Vec<u8>, usize, usize)>)>> = std::sync::Mutex::new(vec![]); let old = C.lock().unwrap().iter().find(|x| x.0 == size).map(|x| x.1.clone());
    let p = match old { Some(p) => p, None => { let p = image(&format!(r"{}\System32", std::env::var("SystemRoot").unwrap_or(r"C:\Windows".into())), size, true, false); C.lock().unwrap().push((size, p.clone())); p } };
    let Some(p) = p else { return false }; if (p.1, p.2) != (i.1, i.2) { return false; } let d: u64 = p.0.chunks_exact(4).zip(i.0.chunks_exact(4)).map(|(a, b)| if a[3] < 16 && b[3] < 16 { 0 } else { (0..4).map(|k| a[k].abs_diff(b[k]) as u64).sum() }).sum(); d < p.0.len() as u64 * 6
}
/// Значок файла прежним способом: на случай, когда новый ничего не дал.
pub fn small_icon(p: &str) -> Option<(Vec<u8>, usize, usize)> { com(); unsafe {
    let mut f = SHFILEINFOW::default(); if SHGetFileInfoW(pc(&w(p)), Default::default(), Some(&mut f), size_of::<SHFILEINFOW>() as u32, SHGFI_ICON) == 0 || f.hIcon.is_invalid() { return None; } let mut i = ICONINFO::default(); let ok = GetIconInfo(f.hIcon, &mut i).is_ok(); let _ = DestroyIcon(f.hIcon); if !ok { return None; }
    let r = (|| { let mut b = BITMAP::default(); if GetObjectW(i.hbmColor.into(), size_of::<BITMAP>() as i32, Some(&mut b as *mut _ as _)) == 0 { return None; } let (bw, bh) = (b.bmWidth, b.bmHeight.abs()); let read = |h: HBITMAP| { let mut px = vec![0u8; (bw * bh * 4) as usize]; let mut bi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: bw, biHeight: -bh, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() }; let dc = GetDC(None); let n = GetDIBits(dc, h, 0, bh as u32, Some(px.as_mut_ptr() as _), &mut bi, DIB_RGB_COLORS); ReleaseDC(None, dc); (n != 0).then_some(px) };
        let mut px = read(i.hbmColor)?; let plain = px.chunks_exact(4).all(|c| c[3] == 0); let mask = if plain { read(i.hbmMask) } else { None }; for (k, c) in px.chunks_exact_mut(4).enumerate() { c.swap(0, 2); if plain { c[3] = if mask.as_ref().is_some_and(|m| m[k * 4] != 0) { 0 } else { 255 }; } } if px.chunks_exact(4).filter(|c| c[3] > 16).count() < px.len() / 4 * 15 / 100 { return None; } Some((px, bw as usize, bh as usize)) })();
    let _ = DeleteObject(i.hbmColor.into()); let _ = DeleteObject(i.hbmMask.into()); r
} }
/// Есть ли у ярлыка на папку свой значок: заданный в самом ярлыке или у папки, на которую он ведёт.
pub fn link_icon(p: &str, target: &str) -> bool {
    com(); let own = (|| unsafe { let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?; let f: IPersistFile = l.cast().ok()?; f.Load(pc(&w(p)), STGM_READ).ok()?; let mut b = [0u16; 1024]; let mut n = 0; l.GetIconLocation(&mut b, &mut n).ok()?; let s = s16(&b).to_lowercase(); Some(!s.is_empty() && !(s.ends_with("shell32.dll") && matches!(n, 3 | 4 | -4 | -5)) && !(s.ends_with("imageres.dll") && matches!(n, 3 | 4 | -3))) })().unwrap_or(false);
    own || std::fs::read(std::path::Path::new(target).join("desktop.ini")).is_ok_and(|b| { let t = b.iter().filter(|c| **c != 0).map(|c| c.to_ascii_lowercase() as char).collect::<String>(); t.contains("iconresource") || t.contains("iconfile") })
}
/// Отдаёт файлы другим программам. Только копия: оригиналы чужая программа не заберёт.
pub fn drag_out(l: &[String], owner: isize) { unsafe { let _ = OleInitialize(None); let Some((f, _full, kids)) = select(l) else { return }; if let Ok(d) = f.GetUIObjectOf::<IDataObject>(HWND(owner as _), &kids, None) { let _ = SHDoDragDrop(Some(HWND(owner as _)), &d, None, DROPEFFECT_COPY); } } }
pub fn mouse_down() -> bool { unsafe { GetAsyncKeyState(1) < 0 || GetAsyncKeyState(2) < 0 } }
/// Положение мыши в точках экрана внутри окна.
pub fn cursor_in(h: isize) -> (i32, i32) { unsafe { let mut p = POINT::default(); let _ = GetCursorPos(&mut p); let _ = ScreenToClient(HWND(h as _), &mut p); (p.x, p.y) } }
/// Свой выбор папки не нужен: берём системный.
pub fn pick_folder(owner: isize) -> Option<String> { com(); unsafe { let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?; d.SetOptions(d.GetOptions().ok()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM).ok()?; d.Show(Some(HWND(owner as _))).ok()?; let p = d.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?; let s = p.to_string().ok(); CoTaskMemFree(Some(p.0 as _)); s } }
/// При сборке из Linux библиотека unrar не берёт свой файл с этой функцией. Ответ один: Windows 10 и новее.
#[cfg(cross)] #[unsafe(export_name = "_Z5WinNTv")] pub extern "C" fn winnt() -> u32 { 0x0A00 }
#[cfg(cross)] #[unsafe(export_name = "_Z20IsWindows11OrGreaterv")] pub extern "C" fn win11() -> bool { false }
pub fn message(t: &str) { use windows::{Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW}, core::HSTRING}; unsafe { MessageBoxW(None, &HSTRING::from(t), &HSTRING::from("XORTEN COMMANDER"), MB_ICONERROR); } }
/// Ждёт обновления экрана: прокрутка идёт ровно, без лишних кадров.
pub fn vsync() { unsafe { let _ = windows::Win32::Graphics::Dwm::DwmFlush(); } }
/// Окно работает, но на экране его не видно: так при запуске не мелькает пустой прямоугольник.
pub fn cloak(h: isize, v: bool) { unsafe { let b = BOOL::from(v); let _ = windows::Win32::Graphics::Dwm::DwmSetWindowAttribute(HWND(h as _), windows::Win32::Graphics::Dwm::DWMWA_CLOAK, &b as *const _ as *const c_void, 4); } }

// ---------- программа по умолчанию для папок ----------
use windows::Win32::System::Registry::*;
const VERB: &str = "XortenCommander"; const OWN: &str = r"Software\XORTEN COMMANDER"; const WIN_E: &str = r"Software\Classes\CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}";
fn reg_get(k: &str, n: &str) -> Option<String> { let mut b = [0u16; 2048]; let mut z = 4096u32; (unsafe { RegGetValueW(HKEY_CURRENT_USER, pc(&w(k)), pc(&w(n)), RRF_RT_REG_SZ, None, Some(b.as_mut_ptr().cast()), Some(&mut z)) } == ERROR_SUCCESS).then(|| s16(&b)) }
fn reg_set(k: &str, n: &str, v: &str) -> std::result::Result<(), String> { let v = w(v); let r = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, pc(&w(k)), pc(&w(n)), REG_SZ.0, Some(v.as_ptr().cast()), v.len() as u32 * 2) }; if r == ERROR_SUCCESS { Ok(()) } else { Err(tf!("Windows не дала изменить настройку (код {})", "Windows didn't allow the change (code {})", r.0)) } }
fn reg_del(k: &str, n: &str) { unsafe { let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, pc(&w(k)), pc(&w(n))); } }
fn reg_tree(k: &str) { unsafe { let _ = RegDeleteTreeW(HKEY_CURRENT_USER, pc(&w(k))); } }
fn shell_key(c: &str) -> String { format!(r"Software\Classes\{c}\shell") }
/// Папки Windows сейчас открывает наша программа?
pub fn is_default() -> bool { reg_get(&shell_key("Directory"), "").as_deref() == Some(VERB) }
/// Включает или выключает открытие папок Windows здесь. Меняет только раздел текущего пользователя и помнит, что было раньше.
pub fn set_default(on: bool) -> std::result::Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?.to_string_lossy().into_owned(); let e_cmd = format!(r"{WIN_E}\shell\opennewwindow\command");
    if on {
        for c in ["Directory", "Drive"] { let k = shell_key(c); let old = reg_get(&k, "").unwrap_or_default(); if old != VERB { reg_set(OWN, c, &old)?; } let v = format!(r"{k}\{VERB}"); reg_set(&v, "", tr!("Открыть в XORTEN COMMANDER", "Open in XORTEN COMMANDER"))?; reg_set(&v, "Icon", &format!("\"{exe}\",0"))?; reg_set(&format!(r"{v}\command"), "", &format!("\"{exe}\" \"%1\""))?; reg_set(&k, "", VERB)?; }
        let old = reg_get(&e_cmd, "").unwrap_or_default(); if !old.ends_with("--show") { reg_set(OWN, "WinE", &old)?; } reg_set(&e_cmd, "DelegateExecute", "")?; reg_set(&e_cmd, "", &format!("\"{exe}\" --show"))?;
    } else {
        for c in ["Directory", "Drive"] { let k = shell_key(c); if reg_get(&k, "").as_deref() == Some(VERB) { match reg_get(OWN, c).filter(|o| !o.is_empty()) { Some(o) => reg_set(&k, "", &o)?, None => reg_del(&k, "") } } reg_tree(&format!(r"{k}\{VERB}")); }
        if reg_get(&e_cmd, "").is_some_and(|c| c.ends_with("--show")) { match reg_get(OWN, "WinE").filter(|o| !o.is_empty()) { Some(o) => reg_set(&e_cmd, "", &o)?, None => { reg_tree(&format!(r"{WIN_E}\shell\opennewwindow")); for k in [format!(r"{WIN_E}\shell"), WIN_E.to_string()] { unsafe { let _ = RegDeleteKeyW(HKEY_CURRENT_USER, pc(&w(&k))); } } } } } reg_tree(OWN);
    }
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None); } Ok(())
}

// ---------- одна программа на все папки ----------
static INBOX: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(vec![]); static CTX: std::sync::OnceLock<egui::Context> = std::sync::OnceLock::new();
const CLASS: PCWSTR = w!("XortenCommanderOpen");
/// Папки, которые Windows попросила открыть; пустая строка значит «просто показать окно».
pub fn inbox() -> Vec<String> { std::mem::take(&mut *INBOX.lock().unwrap()) }
unsafe extern "system" fn open_proc(h: HWND, m: u32, a: WPARAM, l: LPARAM) -> LRESULT { unsafe {
    if m == WM_COPYDATA { let d = &*(l.0 as *const COPYDATASTRUCT); if d.dwData != 0x584F || d.cbData > 65536 || d.cbData % 2 != 0 { return LRESULT(0); } let v = if d.cbData == 0 || d.lpData.is_null() { String::new() } else { String::from_utf16_lossy(std::slice::from_raw_parts(d.lpData as *const u16, d.cbData as usize / 2)) }; INBOX.lock().unwrap().push(v); if let Some(c) = CTX.get() { c.request_repaint(); } return LRESULT(1); }
    DefWindowProcW(h, m, a, l)
} }
pub fn listen(ctx: egui::Context) { let _ = CTX.set(ctx); std::thread::spawn(|| unsafe { let i: HINSTANCE = GetModuleHandleW(None).map(|m| m.into()).unwrap_or_default(); let c = WNDCLASSW { lpfnWndProc: Some(open_proc), hInstance: i, lpszClassName: CLASS, ..Default::default() }; RegisterClassW(&c); if CreateWindowExW(Default::default(), CLASS, w!(""), Default::default(), 0, 0, 0, 0, Some(HWND_MESSAGE), None, Some(i), None).is_err() { return; } let mut m = MSG::default(); while GetMessageW(&mut m, None, 0, 0).0 > 0 { DispatchMessageW(&m); } }); }
/// Передаёт папку уже запущенной программе. false: никто не ответил, нужно открыть своё окно.
pub fn send_open(p: &str) -> bool { unsafe {
    let Ok(h) = FindWindowExW(Some(HWND_MESSAGE), None, CLASS, None) else { return false }; let mut id = 0; GetWindowThreadProcessId(h, Some(&mut id)); let _ = AllowSetForegroundWindow(id); let v: Vec<u16> = p.encode_utf16().collect(); let d = COPYDATASTRUCT { dwData: 0x584F, cbData: v.len() as u32 * 2, lpData: v.as_ptr() as *mut c_void }; let mut r = 0usize;
    SendMessageTimeoutW(h, WM_COPYDATA, WPARAM(0), LPARAM(&d as *const _ as isize), SMTO_ABORTIFHUNG, 3000, Some(&mut r)).0 != 0 && r == 1
} }
pub fn front(h: isize) { let h = HWND(h as _); unsafe { if IsIconic(h).as_bool() { let _ = ShowWindow(h, SW_RESTORE); } let _ = SetForegroundWindow(h); } }

// ---------- шрифты ----------
/// Сглаживание, выбранное в Windows: ClearType, обычное или никакого.
fn smoothing() -> FONT_QUALITY { let get = |k| { let mut v = 0u32; unsafe { let _ = SystemParametersInfoW(k, 0, Some(&mut v as *mut _ as *mut c_void), Default::default()); } v }; if get(SPI_GETFONTSMOOTHING) == 0 { NONANTIALIASED_QUALITY } else if get(SPI_GETFONTSMOOTHINGTYPE) == 2 { CLEARTYPE_QUALITY } else { ANTIALIASED_QUALITY } }
fn make_font(name: &str, bold: bool, px: i32) -> HFONT { unsafe { CreateFontW(-px, 0, 0, 0, if bold { 700 } else { 400 }, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, smoothing(), 0, pc(&w(name))) } }
pub fn font_list() -> Vec<String> {
    unsafe extern "system" fn each(f: *const LOGFONTW, m: *const TEXTMETRICW, t: u32, l: LPARAM) -> i32 { unsafe { let (v, f, m) = (&mut *(l.0 as *mut Vec<String>), &*f, &*m); let n = s16(&f.lfFaceName); if (t & 4 != 0 || m.tmPitchAndFamily.0 & 4 != 0) && f.lfCharSet != SYMBOL_CHARSET && !n.starts_with('@') && v.last() != Some(&n) { v.push(n); } 1 } }
    let mut v: Vec<String> = vec![]; unsafe { let dc = GetDC(None); let f = LOGFONTW { lfCharSet: DEFAULT_CHARSET, ..Default::default() }; EnumFontFamiliesExW(dc, &f, Some(each), LPARAM(&mut v as *mut _ as isize), 0); ReleaseDC(None, dc); } v
}
pub fn font_data(name: &str, bold: bool) -> Option<(Vec<u8>, u32)> { unsafe {
    let dc = CreateCompatibleDC(None); let f = make_font(name, bold, 16); let old = SelectObject(dc, f.into()); let get = |t: u32| { let n = GetFontData(dc, t, 0, None, 0); if n == u32::MAX || n == 0 { return None; } let mut b = vec![0u8; n as usize]; (GetFontData(dc, t, 0, Some(b.as_mut_ptr().cast()), n) == n).then_some(b) };
    // сборник из нескольких шрифтов (ttc): нужен весь файл и номер внутри него
    let r = match get(0x6663_7474) { Some(all) => { let one = GetFontData(dc, 0, 0, None, 0) as usize; let be = |o: usize| all.get(o..o + 4).map_or(0, |b| u32::from_be_bytes([b[0], b[1], b[2], b[3]])) as usize; let at = all.len().wrapping_sub(one); let i = (0..be(8).min(64)).find(|i| be(12 + i * 4) == at).unwrap_or(0); Some((all, i as u32)) } None => get(0).map(|b| (b, 0)) };
    SelectObject(dc, old); let _ = DeleteObject(f.into()); let _ = DeleteDC(dc); r
} }
struct Gdi { dc: HDC, px: *mut u32, w: i32, h: i32, fonts: std::collections::HashMap<(String, bool, i32), HFONT> }
/// Буква, нарисованная самой Windows. Доли красного, зелёного и синего лежат в цвете, а прозрачность равна нулю: по ней raster.rs узнаёт такие точки.
pub fn glyph(q: &egui::epaint::text::GlyphRasterizerRequest<'_>, own: &str, light: bool, ui: bool, lists: bool) -> Option<egui::epaint::text::RasterizedGlyph> {
    use egui::epaint::{Color32, ColorImage, text::{FontFamily, GlyphBitmap, RasterizedGlyph}};
    thread_local! { static G: std::cell::RefCell<Option<Gdi>> = const { std::cell::RefCell::new(None) }; }
    let FontFamily::Name(fam) = q.family else { return None }; if !(if fam.starts_with('l') { lists } else { ui }) { return None; } let own = if fam.starts_with('l') { own } else { "" }; let (name, bold) = match fam.trim_start_matches('l') { "m" => ("Segoe UI", false), "mb" => ("Segoe UI", true), "r" => ("Tahoma", false), "rb" => ("Tahoma", true), "c" => ("Consolas", false), "cb" => ("Consolas", true), _ => return None }; let name = if own.is_empty() { name } else { own };
    let mut it = q.cluster.chars(); let c = it.next()?; if it.next().is_some() || c.is_control() || c as u32 > 0xFFFF { return None; } let ch = [c as u16]; let px = q.font_size_px.round() as i32; if !(4..=96).contains(&px) { return None; }
    G.with(|g| unsafe {
        let mut g = g.borrow_mut(); let g = g.get_or_insert_with(|| { let (w, h) = (400, 300); let dc = CreateCompatibleDC(None); let i = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() }; let mut p = ptr::null_mut(); if let Ok(b) = CreateDIBSection(Some(dc), &i, DIB_RGB_COLORS, &mut p, None, 0) { SelectObject(dc, b.into()); } SetTextAlign(dc, TA_BASELINE | TA_LEFT); SetBkMode(dc, TRANSPARENT); Gdi { dc, px: p.cast(), w, h, fonts: Default::default() } }); if g.px.is_null() { return None; }
        if g.fonts.len() > 40 { SelectObject(g.dc, GetStockObject(SYSTEM_FONT)); for (_, f) in g.fonts.drain() { let _ = DeleteObject(f.into()); } } let f = *g.fonts.entry((name.to_string(), bold, px)).or_insert_with(|| make_font(name, bold, px)); SelectObject(g.dc, f.into());
        let mut id = 0u16; if GetGlyphIndicesW(g.dc, PCWSTR([c as u16, 0].as_ptr()), 1, &mut id, GGI_MARK_NONEXISTING_GLYPHS) == u32::MAX || id == 0xFFFF { return None; } let mut z = SIZE::default(); if !GetTextExtentPoint32W(g.dc, &ch, &mut z).as_bool() { return None; }
        let back = if light { 0x00FF_FFFF } else { 0 }; let (ox, oy) = (px, px * 2); let (w, h) = ((px * 4).min(g.w), (px * 3).min(g.h)); let _ = GdiFlush(); let all = std::slice::from_raw_parts_mut(g.px, (g.w * g.h) as usize); for y in 0..h { all[(y * g.w) as usize..][..w as usize].fill(back); }
        SetTextColor(g.dc, COLORREF(back ^ 0x00FF_FFFF)); let _ = TextOutW(g.dc, ox, oy, &ch); let _ = GdiFlush(); let (mut a, mut b) = ((w, h), (-1, -1)); for y in 0..h { for x in 0..w { if all[(y * g.w + x) as usize] & 0x00FF_FFFF != back { a = (a.0.min(x), a.1.min(y)); b = (b.0.max(x), b.1.max(y)); } } }
        let adv = z.cx as f32; if b.0 < 0 { return Some(RasterizedGlyph { bitmap: GlyphBitmap { image: ColorImage::new([1, 1], vec![Color32::TRANSPARENT]), offset_px: egui::Vec2::ZERO, is_color: false }, advance_px: adv }); }
        let (w1, h1) = (b.0 - a.0 + 1, b.1 - a.1 + 1); let mut v = Vec::with_capacity((w1 * h1) as usize); for y in a.1..=b.1 { for x in a.0..=b.0 { let c = (all[(y * g.w + x) as usize] ^ back) & 0x00FF_FFFF; v.push(Color32::from_rgba_premultiplied((c >> 16) as u8, (c >> 8) as u8, c as u8, 0)); } }
        Some(RasterizedGlyph { bitmap: GlyphBitmap { image: ColorImage::new([w1 as usize, h1 as usize], v), offset_px: egui::vec2((a.0 - ox) as f32, (a.1 - oy) as f32), is_color: false }, advance_px: adv })
    })
}

// ---------- меню программы на панели задач ----------
use windows::Win32::{System::Com::StructuredStorage::PROPVARIANT, UI::Shell::PropertiesSystem::IPropertyStore};
/// Значок для папки в этом меню: свой у папки, стандартный у «Загрузок» и других, иначе жёлтая папка.
fn dir_icon(p: &str) -> (String, i32) {
    let mut f = SHFILEINFOW::default(); if unsafe { SHGetFileInfoW(pc(&w(p)), Default::default(), Some(&mut f), size_of::<SHFILEINFOW>() as u32, SHGFI_ICONLOCATION) } != 0 { let s = s16(&f.szDisplayName); if !s.is_empty() { return (s, f.iIcon); } }
    for (id, n) in [("desktop", -183), ("downloads", -184), ("documents", -112), ("pictures", -113), ("music", -108), ("videos", -189)] { if crate::sys::known(id).is_some_and(|k| crate::guard::same(&k, p)) { return ("imageres.dll".into(), n); } }
    ("shell32.dll".into(), if crate::guard::is_root(p) { 8 } else { 3 })
}
fn jump_item(exe: &str, args: &str, title: &str, tip: &str, icon: (String, i32)) -> Result<IShellLinkW> { unsafe {
    let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?; l.SetPath(pc(&w(exe)))?; l.SetArguments(pc(&w(args)))?; l.SetDescription(pc(&w(tip)))?; l.SetIconLocation(pc(&w(&icon.0)), icon.1)?;
    let s: IPropertyStore = l.cast()?; let k = PROPERTYKEY { fmtid: GUID::from_u128(0xF29F85E0_4FF9_1068_AB91_08002B27B3D9), pid: 2 }; s.SetValue(&k, &PROPVARIANT::from(title))?; s.Commit()?; Ok(l)
} }
/// Обновляет меню. Возвращает папки, которые человек сам убрал из него: их больше не показываем.
pub fn jump_list(dirs: &[String], on: bool) -> std::result::Result<Vec<String>, String> {
    com(); let exe = std::env::current_exe().map_err(|e| e.to_string())?.to_string_lossy().into_owned();
    (|| unsafe {
        let d: ICustomDestinationList = CoCreateInstance(&DestinationList, None, CLSCTX_INPROC_SERVER)?; let mut slots = 10u32; let gone: IObjectArray = d.BeginList(&mut slots)?; let mut out: Vec<String> = vec![];
        for i in 0..gone.GetCount().unwrap_or(0) { if let Ok(l) = gone.GetAt::<IShellLinkW>(i) { let mut b = [0u16; 1024]; if l.GetArguments(&mut b).is_ok() { out.push(s16(&b).trim_matches('"').to_string()); } } }
        if on { let c: IObjectCollection = CoCreateInstance(&EnumerableObjectCollection, None, CLSCTX_INPROC_SERVER)?; let mut n = 0; for p in dirs { if n >= slots.max(1) { break; } if out.iter().any(|g| crate::guard::same(g, p)) || !p.starts_with(r"\\") && !std::path::Path::new(p).is_dir() { continue; } c.AddObject(&jump_item(&exe, &format!("\"{p}\""), &crate::model::Loc::dir(p).title(), p, dir_icon(p))?)?; n += 1; }
            // Windows может запрещать такие списки в своих настройках: остальное меню от этого не страдает
            if n > 0 { if let Err(e) = d.AppendCategory(pc(&w(tr!("Частые папки", "Frequent folders"))), &c.cast::<IObjectArray>()?) { crate::settings::log(format!("частые папки: {e}")); } } }
        let t: IObjectCollection = CoCreateInstance(&EnumerableObjectCollection, None, CLSCTX_INPROC_SERVER)?; t.AddObject(&jump_item(&exe, "", tr!("Новое окно", "New window"), "", (exe.clone(), 0))?)?; t.AddObject(&jump_item(&exe, "--settings", tr!("Настройки", "Settings"), "", ("shell32.dll".into(), 21))?)?; d.AddUserTasks(&t.cast::<IObjectArray>()?)?;
        d.CommitList()?; Ok(out)
    })().map_err(|e: Error| e.to_string())
}

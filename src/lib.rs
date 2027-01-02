pub mod bc7;
pub mod body;
pub mod bsa;
pub mod chosen;
pub mod copy;
pub mod high;
pub mod dds;
pub mod esp;
pub mod espw;
pub mod face;
pub mod faces;
pub mod hairs;
pub mod home;
pub mod likes;
pub mod links;
pub mod moving;
pub mod nif;
pub mod nifw;
pub mod old;
pub mod outfit;
pub mod places;
pub mod preset;
pub mod render;
pub mod save;
pub mod scene;
pub mod settings;
pub mod setup;
pub mod shades;
pub mod skypatch;
pub mod spot;
pub mod standing;
pub mod suggest;
pub mod tattoos;
pub mod tri;
pub mod vfs;
pub mod vortex;
pub mod wear;
pub mod whose;

/// Little-endian cursor that returns None instead of panicking on short data.
pub struct Rd<'a> { pub d: &'a [u8], pub p: usize }
impl<'a> Rd<'a> {
    pub fn new(d: &'a [u8]) -> Self { Rd { d, p: 0 } }
    pub fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let e = self.p.checked_add(n)?;
        let s = self.d.get(self.p..e)?;
        self.p = e;
        Some(s)
    }
    pub fn skip(&mut self, n: usize) -> Option<()> { self.take(n).map(|_| ()) }
    pub fn u8(&mut self) -> Option<u8> { Some(self.take(1)?[0]) }
    pub fn u16(&mut self) -> Option<u16> { Some(u16::from_le_bytes(self.take(2)?.try_into().ok()?)) }
    pub fn u32(&mut self) -> Option<u32> { Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?)) }
    pub fn i32(&mut self) -> Option<i32> { self.u32().map(|v| v as i32) }
    pub fn u64(&mut self) -> Option<u64> { Some(u64::from_le_bytes(self.take(8)?.try_into().ok()?)) }
    pub fn f32(&mut self) -> Option<f32> { self.u32().map(f32::from_bits) }
    pub fn v3(&mut self) -> Option<[f32; 3]> { Some([self.f32()?, self.f32()?, self.f32()?]) }
}
/// Skyrim text: UTF-8 when valid, otherwise in the letters this PC uses for programs without Unicode, as the game itself does.
pub fn text(b: &[u8]) -> String {
    let b = b.split(|c| *c == 0).next().unwrap_or(&[]);
    match std::str::from_utf8(b) { Ok(s) => s.to_string(), Err(_) => ansi(b) }
}
/// Windows-1252, the letters of Western Europe.
pub fn western(b: &[u8]) -> String {
    const HIGH: [char; 32] = ['€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ'];
    b.iter().map(|&c| if (0x80..0xa0).contains(&c) { HIGH[c as usize - 0x80] } else { c as char }).collect()
}
#[cfg(windows)]
fn ansi(b: &[u8]) -> String {
    use windows_sys::Win32::Globalization::*; let n = b.len() as i32; if n == 0 { return String::new(); }
    unsafe { let l = MultiByteToWideChar(CP_ACP, 0, b.as_ptr(), n, std::ptr::null_mut(), 0); if l <= 0 { return western(b); } let mut w = vec![0u16; l as usize]; MultiByteToWideChar(CP_ACP, 0, b.as_ptr(), n, w.as_mut_ptr(), l); String::from_utf16_lossy(&w) }
}
#[cfg(not(windows))]
fn ansi(b: &[u8]) -> String { western(b) }
/// A plugin's name the way the game reads it from another plugin. None when it has letters this PC can't write that way: the game could not find that plugin either.
#[cfg(windows)]
pub fn to_ansi(s: &str) -> Option<Vec<u8>> {
    use windows_sys::Win32::Globalization::*; if s.is_ascii() { return Some(s.into()); } let w: Vec<u16> = s.encode_utf16().collect();
    let utf8 = unsafe { GetACP() } == CP_UTF8; let flags = if utf8 { 0 } else { WC_NO_BEST_FIT_CHARS }; let mut bad = 0; let used: *mut i32 = if utf8 { std::ptr::null_mut() } else { &mut bad };
    unsafe { let l = WideCharToMultiByte(CP_ACP, flags, w.as_ptr(), w.len() as i32, std::ptr::null_mut(), 0, std::ptr::null(), used); if l <= 0 || bad != 0 { return None; } let mut b = vec![0u8; l as usize]; WideCharToMultiByte(CP_ACP, flags, w.as_ptr(), w.len() as i32, b.as_mut_ptr(), l, std::ptr::null(), std::ptr::null_mut()); Some(b) }
}
#[cfg(not(windows))]
pub fn to_ansi(s: &str) -> Option<Vec<u8>> { s.chars().map(|c| if c.is_ascii() { Some(c as u8) } else { (0x80..=0xffu8).find(|b| western(&[*b]).starts_with(c)) }).collect() }
#[cfg(test)]
#[test]
fn letters() {
    assert_eq!(text("Björn\0x".as_bytes()), "Björn"); assert_eq!(text(b"Bj\xf6rn\x92s"), "Björn’s"); assert_eq!(to_ansi("Björn’s.esp").as_deref(), Some(&b"Bj\xf6rn\x92s.esp"[..])); assert_eq!(to_ansi("Имя.esp"), None);
}
/// Normalise an asset path: lower case, backslashes, no leading slash.
pub fn norm(p: &str) -> String {
    let s: String = p.chars().map(|c| if c == '/' { '\\' } else { c.to_ascii_lowercase() }).collect();
    let mut out = String::with_capacity(s.len());
    for part in s.split('\\').filter(|x| !x.is_empty()) { if !out.is_empty() { out.push('\\'); } out.push_str(part); }
    out
}
/// Path as written in a record or mesh -> path under Data (adds the root folder when missing).
pub fn rooted(root: &str, p: &str) -> String {
    let n = norm(p);
    let n = n.strip_prefix("data\\").unwrap_or(&n).to_string();
    let r = format!("{root}\\");
    if n.starts_with(&r) { n } else { r + &n }
}

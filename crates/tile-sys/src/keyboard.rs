//! The keyboard layouts in Windows' input switcher: which are installed, which is in use, and
//! switching between them.

use windows_sys::Win32::{
    Globalization::{GetLocaleInfoEx, LCIDToLocaleName, LOCALE_SISO3166CTRYNAME},
    UI::{
        Input::KeyboardAndMouse::{GetKeyboardLayout, GetKeyboardLayoutList, HKL},
        WindowsAndMessaging::{
            GetForegroundWindow, GetWindowThreadProcessId, PostMessageW, WM_INPUTLANGCHANGEREQUEST,
        },
    },
};
use winsafe::{self as w, co};

/// Where Windows describes every keyboard layout it has, by layout id (KLID).
const LAYOUTS_KEY: &str = r"SYSTEM\CurrentControlSet\Control\Keyboard Layouts";

/// An installed keyboard layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    /// The layout's handle, as Windows switches by it.
    pub hkl: isize,
    /// What Windows calls the layout, like `United States-Dvorak`.
    pub name: String,
    /// Two letters for it, like the taskbar's input indicator: `DV` for Dvorak, otherwise the
    /// country it is for, like `US`.
    pub short: String,
}

/// The installed layouts, in the input switcher's order.
pub fn layouts() -> Vec<Layout> {
    // SAFETY: a null buffer with length 0 asks only for the count.
    let count = unsafe { GetKeyboardLayoutList(0, std::ptr::null_mut()) };
    let mut list: Vec<HKL> = vec![std::ptr::null_mut(); count.max(0) as usize];
    // SAFETY: `list` has room for `count` handles.
    let filled = unsafe { GetKeyboardLayoutList(count, list.as_mut_ptr()) };
    list.truncate(filled.max(0) as usize);
    list.into_iter().map(|hkl| describe(hkl as isize)).collect()
}

/// The layout the foreground window types with, which the input switcher shows.
pub fn current() -> isize {
    // SAFETY: plain queries; a missing foreground window gives thread 0, the calling thread.
    unsafe {
        let thread = GetWindowThreadProcessId(GetForegroundWindow(), std::ptr::null_mut());
        GetKeyboardLayout(thread) as isize
    }
}

/// Switches the foreground window to the layout `hkl`, as picking it in the input switcher
/// does; Windows applies it to every window unless set to remember one per app.
pub fn activate(hkl: isize) -> bool {
    // SAFETY: posting takes no pointers; the HKL travels as the message's value.
    unsafe {
        let window = GetForegroundWindow();
        !window.is_null() && PostMessageW(window, WM_INPUTLANGCHANGEREQUEST, 0, hkl) != 0
    }
}

/// The layout id (KLID) of `hkl`, like `00010409` for US Dvorak.
fn klid(hkl: isize) -> Option<String> {
    let device = ((hkl as usize) >> 16) as u16;
    if device & 0xF000 != 0xF000 {
        return Some(format!("{:08X}", u32::from(device)));
    }
    // A variant layout: its KLID is the one whose `Layout Id` matches.
    let id = format!("{:04x}", device & 0x0FFF);
    let key = w::HKEY::LOCAL_MACHINE
        .RegOpenKeyEx(Some(LAYOUTS_KEY), co::REG_OPTION::default(), co::KEY::READ)
        .ok()?;
    key.RegEnumKeyEx().ok()?.flatten().find(|klid| {
        matches!(
            key.RegGetValue(Some(klid), Some("Layout Id"), co::RRF::RT_REG_SZ),
            Ok(w::RegistryValue::Sz(value)) if value.eq_ignore_ascii_case(&id)
        )
    })
}

/// `hkl` with its name and short form.
fn describe(hkl: isize) -> Layout {
    let klid = klid(hkl);
    let name = klid
        .as_deref()
        .and_then(|klid| {
            match w::HKEY::LOCAL_MACHINE.RegGetValue(
                Some(&format!(r"{LAYOUTS_KEY}\{klid}")),
                Some("Layout Text"),
                co::RRF::RT_REG_SZ,
            ) {
                Ok(w::RegistryValue::Sz(text)) => Some(text),
                _ => None,
            }
        })
        .unwrap_or_else(|| format!("{:08X}", hkl as usize as u32));
    // The language the layout was made for is the KLID's low word; the HKL's own language may
    // be a different one that borrows it.
    let language = klid
        .as_deref()
        .and_then(|k| u32::from_str_radix(k, 16).ok())
        .map_or(hkl as usize as u32 & 0xFFFF, |k| k & 0xFFFF);
    let short = short_name(&name, country(language).as_deref());
    Layout { hkl, name, short }
}

/// The two-letter country code of the language id `language`, like `US`.
fn country(language: u32) -> Option<String> {
    let mut locale = [0u16; 85];
    // SAFETY: the buffer's length is passed with it.
    let len = unsafe { LCIDToLocaleName(language, locale.as_mut_ptr(), locale.len() as i32, 0) };
    if len <= 0 {
        return None;
    }
    let mut code = [0u16; 10];
    // SAFETY: `locale` is NUL-terminated by the call above; the buffer's length is passed.
    let len = unsafe {
        GetLocaleInfoEx(
            locale.as_ptr(),
            LOCALE_SISO3166CTRYNAME,
            code.as_mut_ptr(),
            code.len() as i32,
        )
    };
    (len > 1).then(|| String::from_utf16_lossy(&code[..len as usize - 1]))
}

/// What the input indicator shows for the layout `name`: `DV` for any Dvorak, `CM` for
/// Colemak, otherwise `country`, otherwise the name's first two letters.
fn short_name(name: &str, country: Option<&str>) -> String {
    let lower = name.to_lowercase();
    if lower.contains("dvorak") {
        return "DV".to_owned();
    }
    if lower.contains("colemak") {
        return "CM".to_owned();
    }
    country
        .map_or_else(
            || {
                name.chars()
                    .filter(char::is_ascii_alphabetic)
                    .take(2)
                    .collect::<String>()
            },
            str::to_owned,
        )
        .to_uppercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortens_like_the_input_indicator() {
        assert_eq!(short_name("United States-Dvorak", Some("US")), "DV");
        assert_eq!(short_name("Colemak", Some("US")), "CM");
        assert_eq!(short_name("US", Some("US")), "US");
        assert_eq!(short_name("German", Some("DE")), "DE");
        assert_eq!(short_name("Odd", None), "OD");
    }

    #[test]
    fn finds_variant_layout_ids() {
        assert_eq!(klid(0x0409_0409).as_deref(), Some("00000409"));
        assert_eq!(
            klid(0xF002_0409_u32 as i32 as isize).as_deref(),
            Some("00010409")
        );
    }

    #[test]
    fn names_layouts_from_the_registry() {
        let dvorak = describe(0xF002_0409_u32 as i32 as isize);
        assert_eq!(dvorak.name, "United States-Dvorak");
        assert_eq!(dvorak.short, "DV");
        let us_in_australia = describe(0x0409_0C09);
        assert_eq!(
            (
                us_in_australia.name.as_str(),
                us_in_australia.short.as_str()
            ),
            ("US", "US")
        );
        assert_eq!(describe(0x0809_0809).short, "GB");
    }

    #[test]
    fn lists_the_installed_layouts() {
        // A session without a desktop (a service, WSL's interop) has none.
        let layouts = layouts();
        assert!(
            layouts
                .iter()
                .all(|l| !l.name.is_empty() && l.short.len() == 2)
        );
        println!("{layouts:?}, current {:x}", current());
    }
}

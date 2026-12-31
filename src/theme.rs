//! Light and dark colors, following the app mode chosen in the Windows settings.
use crate::{sampler::wide, settings, win::*};
use std::{mem::transmute, ptr::{null, null_mut}};

const fn rgb(r: u32, g: u32, b: u32) -> u32 { r | g << 8 | b << 16 }

pub struct Button { pub edge: u32, pub face: u32, pub ink: u32 }

pub struct Theme {
    pub back: u32,
    pub ink: u32,
    pub label: u32,
    pub rule: u32,
    pub head_line: u32,
    pub cell_line: u32,
    pub selected: u32,
    /// Column titles: normal, busy, nearly full.
    pub head: [u32; 3],
    /// Shades of the cells, from idle to heavy.
    pub heat: [u32; 5],
    pub button: Button,
    pub button_off: Button,
}

pub const LOGO: u32 = rgb(0, 120, 215);

pub static LIGHT: Theme = Theme {
    back: rgb(255, 255, 255),
    ink: rgb(0, 0, 0),
    label: rgb(76, 96, 122),
    rule: rgb(160, 160, 160),
    head_line: rgb(208, 208, 208),
    cell_line: rgb(234, 213, 160),
    selected: rgb(204, 232, 255),
    head: [rgb(255, 255, 255), rgb(255, 219, 144), rgb(255, 198, 61)],
    heat: [rgb(255, 244, 196), rgb(249, 236, 168), rgb(255, 228, 135), rgb(255, 210, 100), rgb(255, 198, 61)],
    button: Button { edge: rgb(173, 173, 173), face: rgb(225, 225, 225), ink: rgb(0, 0, 0) },
    button_off: Button { edge: rgb(191, 191, 191), face: rgb(204, 204, 204), ink: rgb(131, 131, 131) },
};

pub static DARK: Theme = Theme {
    back: rgb(32, 32, 32),
    ink: rgb(240, 240, 240),
    label: rgb(182, 198, 218),
    rule: rgb(96, 96, 96),
    head_line: rgb(62, 62, 62),
    cell_line: rgb(74, 64, 42),
    selected: rgb(36, 76, 116),
    head: [rgb(32, 32, 32), rgb(98, 72, 22), rgb(138, 96, 20)],
    heat: [rgb(44, 40, 30), rgb(58, 50, 31), rgb(80, 65, 31), rgb(108, 81, 28), rgb(138, 96, 20)],
    button: Button { edge: rgb(112, 112, 112), face: rgb(60, 60, 60), ink: rgb(240, 240, 240) },
    button_off: Button { edge: rgb(64, 64, 64), face: rgb(44, 44, 44), ink: rgb(125, 125, 125) },
};

/// The theme that matches the current Windows setting.
pub fn current() -> &'static Theme {
    let light = settings::read("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize", "AppsUseLightTheme");
    if light == Some(0) { &DARK } else { &LIGHT }
}

pub fn is_dark(theme: &Theme) -> bool { theme.back == DARK.back }

/// Gives the title bar and the right-click menu the same look as the window.
pub unsafe fn apply(hwnd: H, theme: &Theme) {
    let dark = is_dark(theme) as i32;
    DwmSetWindowAttribute(hwnd, 20, (&raw const dark).cast(), 4); // DWMWA_USE_IMMERSIVE_DARK_MODE
    // Windows 10 only redraws the title bar when the window becomes active or inactive.
    let active = (GetForegroundWindow() == hwnd) as usize;
    SendMessageW(hwnd, 0x86, 1 - active, 0); // WM_NCACTIVATE
    SendMessageW(hwnd, 0x86, active, 0);

    // Menus have no documented setting. These two functions only have numbers, so they are looked
    // up at run time; if a Windows version does not have them, the menu simply stays light.
    let ux = LoadLibraryExW(wide("uxtheme.dll").as_ptr(), null_mut(), 0x800);
    if ux.is_null() { return }
    let (mode, flush) = (GetProcAddress(ux, 135 as _), GetProcAddress(ux, 136 as _));
    if !mode.is_null() && !flush.is_null() {
        let set_mode: unsafe extern "system" fn(i32) -> i32 = transmute(mode);
        let flush: unsafe extern "system" fn() = transmute(flush);
        set_mode(if dark != 0 { 2 } else { 3 }); // always dark, always light
        flush();
    }
    InvalidateRect(hwnd, null(), 1);
}

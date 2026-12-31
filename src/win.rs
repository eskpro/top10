//! Hand-written declarations for the few Win32 functions the app uses.
#![allow(non_snake_case, clippy::upper_case_acronyms)]
use std::ffi::c_void;

pub type H = *mut c_void;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct RECT { pub l: i32, pub t: i32, pub r: i32, pub b: i32 }
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct POINT { pub x: i32, pub y: i32 }
#[repr(C)]
pub struct MSG { pub hwnd: H, pub msg: u32, pub w: usize, pub l: isize, pub time: u32, pub pt: POINT, pub private: u32 }
#[repr(C)]
pub struct WNDCLASSW {
    pub style: u32,
    pub wndproc: unsafe extern "system" fn(H, u32, usize, isize) -> isize,
    pub cls_extra: i32, pub wnd_extra: i32,
    pub instance: H, pub icon: H, pub cursor: H, pub background: H,
    pub menu: *const u16, pub class: *const u16,
}
#[repr(C)]
pub struct PAINTSTRUCT { pub hdc: H, pub erase: i32, pub rc: RECT, pub restore: i32, pub inc: i32, pub reserved: [u8; 32] }
#[repr(C)]
#[derive(Default)]
pub struct MEMORYSTATUSEX {
    pub len: u32, pub load: u32, pub total: u64, pub avail: u64,
    pub total_page: u64, pub avail_page: u64, pub total_virt: u64, pub avail_virt: u64, pub avail_ext: u64,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct UNICODE_STRING { pub len: u16, pub max: u16, pub buf: *mut u16 }

/// SYSTEM_PROCESS_INFORMATION, 64-bit layout (the thread array that follows is not needed).
#[repr(C)]
pub struct ProcInfo {
    pub next: u32, pub threads: u32,
    pub private_ws: i64,
    pub hard_faults: u32, pub threads_peak: u32, pub cycles: u64,
    pub create: i64, pub user: i64, pub kernel: i64,
    pub image: UNICODE_STRING,
    pub prio: i32,
    pub pid: usize, pub parent: usize,
    pub handles: u32, pub session: u32,
    pub mem: [usize; 13],
    pub ops: [i64; 3],
    pub read_bytes: i64, pub write_bytes: i64, pub other_bytes: i64,
}
#[cfg(not(target_pointer_width = "64"))]
compile_error!("ProcInfo describes the 64-bit layout only");
const _: () = {
    assert!(std::mem::offset_of!(ProcInfo, image) == 56);
    assert!(std::mem::offset_of!(ProcInfo, pid) == 80);
    assert!(std::mem::offset_of!(ProcInfo, mem) == 104);
    assert!(std::mem::offset_of!(ProcInfo, read_bytes) == 232);
};

#[repr(C)]
pub struct ProcIdInfo { pub pid: usize, pub image: UNICODE_STRING }

/// Start of SYSTEM_PROCESS_INFORMATION_EXTENSION, which follows the threads of each process
/// in SystemExtendedProcessInformation.
#[repr(C)]
pub struct ProcExt {
    pub disk_read: u64, pub disk_written: u64,
    pub skip: [u64; 17],
    pub net_bytes: u64,
}
pub const THREAD_SIZE: usize = 136;
pub const EXT_SIZE: usize = 368;
const _: () = assert!(std::mem::offset_of!(ProcExt, net_bytes) == 152);

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct AdapterInfo { pub handle: u32, pub luid: [u32; 2], pub sources: u32, pub precise: i32 }
#[repr(C)]
pub struct EnumAdapters { pub count: u32, pub list: *mut AdapterInfo }
/// D3DKMT_QUERYADAPTERINFO
#[repr(C)]
pub struct AdapterQuery { pub handle: u32, pub kind: u32, pub data: *mut c_void, pub len: u32 }
/// D3DKMT_ADAPTER_PERFDATA
#[repr(C)]
#[derive(Default)]
pub struct GpuPerf { pub index: u32, pub clocks: [u64; 5], pub fan: u32, pub power: u32, pub temperature: u32, pub state: u8 }
const _: () = assert!(size_of::<GpuPerf>() == 64 && std::mem::offset_of!(GpuPerf, temperature) == 56);
#[repr(C)]
pub struct MONITORINFO { pub len: u32, pub monitor: RECT, pub work: RECT, pub flags: u32 }
#[repr(C)]
pub struct WINDOWPLACEMENT { pub len: u32, pub flags: u32, pub show: u32, pub min: POINT, pub max: POINT, pub normal: RECT }
#[repr(C)]
#[derive(Default)]
pub struct PROCESS_INFORMATION { pub ids: [usize; 2], pub numbers: [u32; 2] }
/// HKEY_CURRENT_USER
pub const CURRENT_USER: H = 0x8000_0001u32 as i32 as isize as H;

/// D3DKMT_QUERYSTATISTICS
#[repr(C)]
pub struct GpuQuery { pub kind: u32, pub luid: [u32; 2], pub process: H, pub result: [u64; 97], pub id: u64 }
const _: () = assert!(size_of::<GpuQuery>() == 808 && std::mem::offset_of!(GpuQuery, id) == 800);

#[link(name = "ntdll", kind = "raw-dylib")]
extern "system" {
    pub fn NtQuerySystemInformation(class: u32, buf: *mut c_void, len: u32, ret: *mut u32) -> i32;
}
#[link(name = "kernel32")]
extern "system" {
    pub fn GetModuleHandleW(name: *const u16) -> H;
    pub fn LoadLibraryExW(name: *const u16, zero: H, flags: u32) -> H;
    pub fn GetProcAddress(module: H, name: *const u8) -> H;
    pub fn CreateProcessW(app: *const u16, line: *mut u16, sec: H, thread_sec: H, inherit: i32, flags: u32, env: H, dir: *const u16, start: *const c_void, info: *mut PROCESS_INFORMATION) -> i32;
    pub fn GlobalMemoryStatusEx(s: *mut MEMORYSTATUSEX) -> i32;
    pub fn GetActiveProcessorCount(group: u16) -> u32;
    pub fn GetLogicalDrives() -> u32;
    pub fn QueryDosDeviceW(dev: *const u16, out: *mut u16, max: u32) -> u32;
    pub fn GetWindowsDirectoryW(buf: *mut u16, len: u32) -> u32;
    pub fn TerminateProcess(h: H, code: u32) -> i32;
    pub fn GetProcessTimes(h: H, create: *mut i64, exit: *mut i64, kernel: *mut i64, user: *mut i64) -> i32;
    pub fn OpenProcess(access: u32, inherit: i32, pid: u32) -> H;
    pub fn CloseHandle(h: H) -> i32;
    pub fn CreateFileW(name: *const u16, access: u32, share: u32, sec: H, disp: u32, flags: u32, tmpl: H) -> H;
    pub fn DeviceIoControl(h: H, code: u32, i: *const c_void, il: u32, o: *mut c_void, ol: u32, ret: *mut u32, ov: H) -> i32;
}
#[link(name = "iphlpapi")]
extern "system" {
    pub fn GetBestInterface(ip: u32, index: *mut u32) -> u32;
    pub fn GetIfEntry2(row: *mut c_void) -> u32;
}
#[link(name = "powrprof")]
extern "system" {
    pub fn CallNtPowerInformation(level: i32, i: *const c_void, il: u32, o: *mut c_void, ol: u32) -> i32;
}
#[link(name = "advapi32")]
extern "system" {
    pub fn RegGetValueW(root: H, key: *const u16, name: *const u16, flags: u32, kind: *mut u32, data: *mut c_void, len: *mut u32) -> u32;
    pub fn RegSetKeyValueW(root: H, key: *const u16, name: *const u16, kind: u32, data: *const c_void, len: u32) -> u32;
}
#[link(name = "dwmapi")]
extern "system" {
    pub fn DwmSetWindowAttribute(h: H, attribute: u32, value: *const c_void, len: u32) -> i32;
}
#[link(name = "version")]
extern "system" {
    pub fn GetFileVersionInfoSizeW(file: *const u16, handle: *mut u32) -> u32;
    pub fn GetFileVersionInfoW(file: *const u16, handle: u32, len: u32, data: *mut c_void) -> i32;
    pub fn VerQueryValueW(block: *const c_void, sub: *const u16, out: *mut *const c_void, len: *mut u32) -> i32;
}
#[link(name = "user32")]
extern "system" {
    pub fn SetProcessDpiAwarenessContext(ctx: isize) -> i32;
    pub fn GetDpiForWindow(h: H) -> u32;
    pub fn AdjustWindowRectExForDpi(rc: *mut RECT, style: u32, menu: i32, ex: u32, dpi: u32) -> i32;
    pub fn RegisterClassW(c: *const WNDCLASSW) -> u16;
    pub fn CreateWindowExW(ex: u32, class: *const u16, title: *const u16, style: u32, x: i32, y: i32, w: i32, h: i32, parent: H, menu: H, inst: H, param: H) -> H;
    pub fn ShowWindow(h: H, cmd: i32) -> i32;
    pub fn SetWindowPos(h: H, after: H, x: i32, y: i32, w: i32, hh: i32, flags: u32) -> i32;
    pub fn GetWindowRect(h: H, rc: *mut RECT) -> i32;
    pub fn GetWindowPlacement(h: H, p: *mut WINDOWPLACEMENT) -> i32;
    pub fn GetForegroundWindow() -> H;
    pub fn MonitorFromWindow(h: H, flags: u32) -> H;
    pub fn GetMonitorInfoW(m: H, info: *mut MONITORINFO) -> i32;
    pub fn GetMessageW(m: *mut MSG, h: H, min: u32, max: u32) -> i32;
    pub fn DispatchMessageW(m: *const MSG) -> isize;
    pub fn DefWindowProcW(h: H, m: u32, w: usize, l: isize) -> isize;
    pub fn PostQuitMessage(code: i32);
    pub fn SetCoalescableTimer(h: H, id: usize, ms: u32, f: H, tolerance: u32) -> usize;
    pub fn KillTimer(h: H, id: usize) -> i32;
    pub fn InvalidateRect(h: H, rc: *const RECT, erase: i32) -> i32;
    pub fn BeginPaint(h: H, ps: *mut PAINTSTRUCT) -> H;
    pub fn EndPaint(h: H, ps: *const PAINTSTRUCT) -> i32;
    pub fn DrawTextW(dc: H, s: *const u16, n: i32, rc: *mut RECT, fmt: u32) -> i32;
    pub fn DrawIconEx(dc: H, x: i32, y: i32, icon: H, w: i32, h: i32, step: u32, brush: H, flags: u32) -> i32;
    pub fn PrivateExtractIconsW(file: *const u16, idx: i32, cx: i32, cy: i32, icon: *mut H, id: *mut u32, n: u32, flags: u32) -> u32;
    pub fn LoadIconW(inst: H, name: *const u16) -> H;
    pub fn LoadImageW(inst: H, name: *const u16, kind: u32, w: i32, h: i32, flags: u32) -> H;
    pub fn SendMessageW(h: H, m: u32, w: usize, l: isize) -> isize;
    pub fn LoadCursorW(inst: H, name: *const u16) -> H;
    pub fn MessageBoxW(h: H, text: *const u16, title: *const u16, kind: u32) -> i32;
    pub fn CreatePopupMenu() -> H;
    pub fn AppendMenuW(m: H, flags: u32, id: usize, text: *const u16) -> i32;
    pub fn TrackPopupMenu(m: H, flags: u32, x: i32, y: i32, zero: i32, h: H, rc: *const RECT) -> i32;
    pub fn DestroyMenu(m: H) -> i32;
    pub fn ClientToScreen(h: H, p: *mut POINT) -> i32;
    pub fn DestroyIcon(h: H) -> i32;
}
#[link(name = "gdi32")]
extern "system" {
    pub fn CreateFontW(h: i32, w: i32, esc: i32, ori: i32, weight: i32, it: u32, ul: u32, so: u32, cs: u32, op: u32, cp: u32, q: u32, pf: u32, face: *const u16) -> H;
    pub fn SelectObject(dc: H, o: H) -> H;
    pub fn DeleteObject(o: H) -> i32;
    pub fn SetTextColor(dc: H, c: u32) -> u32;
    pub fn SetBkColor(dc: H, c: u32) -> u32;
    pub fn SetBkMode(dc: H, m: i32) -> i32;
    pub fn ExtTextOutW(dc: H, x: i32, y: i32, opt: u32, rc: *const RECT, s: *const u16, n: u32, dx: *const i32) -> i32;
    pub fn RectVisible(dc: H, rc: *const RECT) -> i32;
    pub fn D3DKMTEnumAdapters2(e: *mut EnumAdapters) -> i32;
    pub fn D3DKMTQueryAdapterInfo(q: *mut AdapterQuery) -> i32;
    pub fn D3DKMTCloseAdapter(handle: *const u32) -> i32;
    pub fn D3DKMTQueryStatistics(q: *mut GpuQuery) -> i32;
    pub fn CreatePen(style: i32, w: i32, c: u32) -> H;
    pub fn Polyline(dc: H, p: *const POINT, n: i32) -> i32;
}

//! Top10: a very light process monitor.
//! The ten heaviest programs, one row per program, and one row for all of Windows.
#![windows_subsystem = "windows"]

mod devices;
mod sampler;
mod settings;
mod theme;
mod win;

use sampler::{wide, Group, Sampler, Sort, WINDOWS};
use std::{ptr::null_mut, ptr::null, sync::atomic::{AtomicPtr, Ordering}};
use theme::Theme;
use win::*;

const REFRESH_MS: u32 = 2000;
const FIRST_REFRESH_MS: u32 = 500; // CPU needs two readings, so the second one comes sooner

// Sizes at 100 % display scaling.
const NAME_W: i32 = 180;
const HEAD_H: i32 = 58; // caption, percentage and label
const ROW_H: i32 = 28;
const TOP: usize = 10;
const ROWS: usize = TOP + 3; // the programs, then Windows, all other programs, and shared + system memory
const OTHER: usize = usize::MAX; // these two stand for a group in the last rows
const SHARED: usize = usize::MAX - 1;
const GAP: i32 = 6; // between the programs and the last rows
const FOOT_H: i32 = 40;
const BUTTON_W: i32 = 120;
const CHECK_W: i32 = 110; // "Always on top" with its box
const HEIGHT: i32 = HEAD_H + ROWS as i32 * ROW_H + GAP + FOOT_H;

const COLS: [(Sort, &str, i32); 5] = [
    (Sort::Cpu, "CPU", 73), (Sort::Mem, "Memory", 84), (Sort::Disk, "Disk", 73), (Sort::Net, "Network", 73), (Sort::Gpu, "GPU", 84),
];
const N: usize = COLS.len();
const WIDTH: i32 = col_x(N);
/// Left edge of a column.
const fn col_x(c: usize) -> i32 { let (mut x, mut i) = (NAME_W, 0); while i < c { x += COLS[i].2; i += 1; } x }

#[derive(PartialEq, Clone, Default)]
struct Cell { text: String, shade: usize }

/// Column title: the percentage, a caption above it such as "used/total", and a note beside the
/// label, which is the temperature of the graphics card.
#[derive(PartialEq, Clone, Default)]
struct Head { load: String, caption: String, note: String, shade: usize }

#[derive(PartialEq, Clone, Default)]
struct Row { group: Option<usize>, selected: bool, name: String, cells: [Cell; N] }

struct App {
    dpi: i32,
    theme: &'static Theme,
    fonts: [H; 3], // normal, percentages, captions
    sampler: Sampler,
    sort: Sort,
    selected: Option<usize>, // the program that "end task" applies to
    running: bool,
    button_on: bool,
    asking: bool, // a question about ending a program is open
    on_top: bool,
    head: [Head; N],
    rows: Vec<Row>,
}

static APP: AtomicPtr<App> = AtomicPtr::new(null_mut());

/// Only ever used from the window procedure on the single UI thread.
unsafe fn app<'a>() -> &'a mut App { &mut *APP.load(Ordering::Relaxed) }

/// 6463.04 -> "6,463.0"
fn number(v: f64, decimals: usize) -> String {
    let s = format!("{v:.decimals$}");
    let (int, frac) = s.split_once('.').unwrap_or((&s, ""));
    let mut out = String::new();
    for (i, c) in int.chars().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 { out.push(',') }
        out.push(c);
    }
    if !frac.is_empty() { out.push('.'); out.push_str(frac) }
    out
}

fn percent_cell(v: f64) -> Cell {
    let text = if v < 0.05 { "0%".into() } else { format!("{}%", number(v, 1)) };
    Cell { text, shade: shade(v, [0.05, 10.0, 25.0, 50.0]) }
}
fn mem_cell(bytes: i64, total: u64) -> Cell {
    let share = bytes as f64 / total.max(1) as f64 * 100.0;
    Cell { text: format!("{} MB", number(bytes as f64 / 1048576.0, 1)), shade: shade(share, [0.0, 4.0, 12.0, 30.0]) }
}
fn rate_cell(v: f64, unit: &str) -> Cell {
    let text = if v < 0.05 { format!("0 {unit}") } else { format!("{} {unit}", number(v, if v < 100.0 { 1 } else { 0 })) };
    Cell { text, shade: shade(v, [0.05, 5.0, 10.0, 20.0]) }
}
fn shade(v: f64, steps: [f64; 4]) -> usize { steps.iter().filter(|&&s| v >= s).count() }

impl App {
    fn s(&self, v: i32) -> i32 { (v * self.dpi + 48) / 96 }

    fn rect(&self, x: i32, y: i32, w: i32, h: i32) -> RECT {
        RECT { l: self.s(x), t: self.s(y), r: self.s(x + w), b: self.s(y + h) }
    }
    fn row_y(i: usize) -> i32 {
        HEAD_H + i as i32 * ROW_H + if i >= TOP { GAP } else { 0 }
    }
    fn head_rect(&self, c: usize) -> RECT { self.rect(col_x(c), 0, COLS[c].2, HEAD_H) }
    fn name_rect(&self, r: usize) -> RECT { self.rect(0, Self::row_y(r), NAME_W, ROW_H) }
    fn cell_rect(&self, r: usize, c: usize) -> RECT {
        self.rect(col_x(c), Self::row_y(r), COLS[c].2, ROW_H)
    }

    fn button_rect(&self) -> RECT { self.rect(WIDTH - BUTTON_W - 10, HEIGHT - FOOT_H + 8, BUTTON_W, FOOT_H - 16) }

    fn check_rect(&self) -> RECT { self.rect(12, HEIGHT - FOOT_H + 8, CHECK_W, FOOT_H - 16) }

    /// The program in the row at this height. Windows and the other collective rows do not count.
    fn program_at(&self, y: i32) -> Option<usize> {
        (0..TOP).find(|&r| { let rc = self.name_rect(r); y >= rc.t && y < rc.b }).and_then(|r| self.rows[r].group)
    }

    fn make_fonts(&mut self) {
        for (i, (px, weight)) in [(12, 400), (16, 400), (11, 400)].into_iter().enumerate() {
            unsafe {
                if !self.fonts[i].is_null() { DeleteObject(self.fonts[i]); }
                self.fonts[i] = CreateFontW(-self.s(px), 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, 5, 0, wide("Segoe UI").as_ptr());
            }
        }
    }

    /// Rebuilds the texts from the latest reading and repaints only what is different.
    fn refresh(&mut self, hwnd: H) {
        let s = &self.sampler;
        let gb = |b: u64| format!("{}gb", number(b as f64 / 1073741824.0, 1));
        let share = |used: u64, total: u64| if total > 0 { format!("{}/{}", gb(used), gb(total)) } else { String::new() };
        let title = |load: f64, caption: String| Head {
            load: format!("{load:.0}%"),
            caption,
            note: String::new(),
            shade: if load >= 90.0 { 2 } else if load >= 60.0 { 1 } else { 0 },
        };
        let mut head = [
            title(s.cpu, if s.clock.ghz > 0.0 { format!("{}ghz", number(s.clock.ghz, 2)) } else { String::new() }),
            title(s.mem_load as f64, share(s.mem_used, s.mem_total)),
            title(s.disks.percent, rate_cell(s.disks.speed / 1048576.0, "MB/s").text),
            title(s.network.percent, String::new()),
            title(s.gpu_load, share(s.gpu.mem_used, s.gpu.mem_total)),
        ];
        if let Some(c) = s.gpu.celsius { head[4].note = format!("{c}°C") }
        let row = |i: usize, g: &Group| {
            Row {
                group: Some(i),
                selected: false,
                name: if g.count > 1 { format!("{} ({})", g.name, g.count) } else { g.name.clone() },
                cells: [
                    percent_cell(g.cpu), mem_cell(g.mem, s.mem_total),
                    rate_cell(g.disk / 1048576.0, "MB/s"), rate_cell(g.net * 8.0 / 1e6, "Mbps"), percent_cell(g.gpu),
                ],
            }
        };
        let top = s.top(self.sort);
        let mut rows: Vec<Row> = top.iter().map(|&i| row(i, &s.groups[i])).collect();
        rows.resize(TOP, Row::default());
        rows.push(row(WINDOWS, &s.groups[WINDOWS]));
        rows.push(row(OTHER, &s.others(&top)));
        let mut shared = Row { group: Some(SHARED), name: "Shared + system".into(), ..Default::default() };
        shared.cells[1] = mem_cell(s.shared_mem(), s.mem_total); // the others are not known for this row
        rows.push(shared);
        let before = self.selected;
        for r in &mut rows { r.selected = r.group.is_some() && r.group == self.selected }
        if !rows.iter().any(|r| r.selected) { self.selected = None } // it has left the list

        let dirty = |rc: RECT| unsafe { InvalidateRect(hwnd, &rc, 0); };
        for c in 0..N { if head[c] != self.head[c] { dirty(self.head_rect(c)) } }
        for (r, new) in rows.iter().enumerate() {
            let old = &self.rows[r];
            if new.group != old.group || new.name != old.name || new.selected != old.selected { dirty(self.name_rect(r)) }
            for c in 0..N { if new.cells[c] != old.cells[c] { dirty(self.cell_rect(r, c)) } }
        }
        if before.is_some() != self.selected.is_some() || before.is_some() != self.button_on { dirty(self.button_rect()) }
        self.button_on = self.selected.is_some();
        self.head = head;
        self.rows = rows;
    }

    unsafe fn paint(&mut self, dc: H) {
        let t = self.theme;
        SetBkMode(dc, 1);
        let old_font = SelectObject(dc, self.fonts[0]);

        let rc = self.rect(0, 0, NAME_W, HEAD_H);
        if RectVisible(dc, &rc) != 0 {
            fill(dc, &rc, t.back);
            SelectObject(dc, self.fonts[0]);
            text(dc, "Name", self.rect(12, 0, 100, HEAD_H - 5), t.label, LEFT | BOTTOM);
            fill(dc, &RECT { t: rc.b - 1, ..rc }, t.rule);
        }
        for (c, (sort, label, width)) in COLS.iter().enumerate() {
            let rc = self.head_rect(c);
            if RectVisible(dc, &rc) == 0 { continue }
            fill(dc, &rc, t.head[self.head[c].shade]);
            let x = col_x(c);
            SelectObject(dc, self.fonts[1]);
            text(dc, &self.head[c].load, self.rect(x + 2, 14, width - 9, 21), t.ink, RIGHT | MIDDLE);
            SelectObject(dc, self.fonts[2]);
            text(dc, &self.head[c].caption, self.rect(x + 1, 1, width - 8, 15), t.label, RIGHT | MIDDLE);
            text(dc, &self.head[c].note, self.rect(x + 8, 0, width - 8, HEAD_H - 6), t.label, LEFT | BOTTOM);
            SelectObject(dc, self.fonts[0]);
            text(dc, label, self.rect(x, 0, width - 7, HEAD_H - 5), t.label, RIGHT | BOTTOM);
            fill(dc, &RECT { r: rc.l + 1, ..rc }, t.head_line);
            fill(dc, &RECT { t: rc.b - 1, ..rc }, t.rule);
            if *sort == self.sort {
                let (cx, y, d) = (rc.l + self.s(13), rc.t + self.s(21), self.s(4));
                let pen = CreatePen(0, 1, t.label);
                let old = SelectObject(dc, pen);
                let pts = [POINT { x: cx - d, y }, POINT { x: cx, y: y + d }, POINT { x: cx + d + 1, y: y - 1 }];
                Polyline(dc, pts.as_ptr(), 3);
                SelectObject(dc, old);
                DeleteObject(pen);
            }
        }

        let gap = self.rect(0, Self::row_y(TOP) - GAP, WIDTH, GAP);
        if RectVisible(dc, &gap) != 0 {
            fill(dc, &gap, t.back);
            let mid = (gap.t + gap.b) / 2;
            fill(dc, &RECT { t: mid, b: mid + 1, ..gap }, t.head_line);
        }

        SelectObject(dc, self.fonts[0]);
        let px = self.s(16);
        for r in 0..ROWS {
            let rc = self.name_rect(r);
            if RectVisible(dc, &rc) != 0 {
                fill(dc, &rc, if self.rows[r].selected { t.selected } else { t.back });
                if let Some(g) = self.rows[r].group {
                    let (x, y) = (self.s(12), (rc.t + rc.b - px) / 2);
                    if g == WINDOWS {
                        windows_logo(dc, x, y, px);
                    } else if g == OTHER {
                        dots(dc, x, y, px, t.label);
                    } else if g == SHARED {
                        bars(dc, x, y, px, t.label);
                    } else {
                        let mut icon = self.sampler.icon(g, px);
                        if icon.is_null() { icon = LoadIconW(null_mut(), 32512 as _) }
                        DrawIconEx(dc, x, y, icon, px, px, 0, null_mut(), 3);
                    }
                    let inner = self.rect(36, Self::row_y(r), NAME_W - 42, ROW_H);
                    text(dc, &self.rows[r].name, inner, t.ink, LEFT | MIDDLE | ELLIPSIS);
                }
            }
            for c in 0..N {
                let rc = self.cell_rect(r, c);
                if RectVisible(dc, &rc) == 0 { continue }
                let cell = &self.rows[r].cells[c];
                if self.rows[r].group.is_none() { fill(dc, &rc, t.back); continue }
                fill(dc, &RECT { l: rc.l + 1, ..rc }, t.heat[cell.shade]);
                fill(dc, &RECT { r: rc.l + 1, ..rc }, t.cell_line);
                text(dc, &cell.text, RECT { r: rc.r - self.s(7), ..rc }, t.ink, RIGHT | MIDDLE);
            }
        }
        let rc = self.button_rect();
        if RectVisible(dc, &rc) != 0 {
            let b = if self.button_on { &t.button } else { &t.button_off };
            fill(dc, &rc, b.edge);
            fill(dc, &RECT { l: rc.l + 1, t: rc.t + 1, r: rc.r - 1, b: rc.b - 1 }, b.face);
            text(dc, END_TASK, rc, b.ink, CENTER | MIDDLE);
        }
        let rc = self.check_rect();
        if RectVisible(dc, &rc) != 0 {
            fill(dc, &rc, t.back);
            let (side, one) = (self.s(13), self.s(1));
            let y = (rc.t + rc.b - side) / 2;
            let edge = RECT { l: rc.l, t: y, r: rc.l + side, b: y + side };
            fill(dc, &edge, t.label);
            fill(dc, &RECT { l: edge.l + one, t: edge.t + one, r: edge.r - one, b: edge.b - one }, t.back);
            if self.on_top {
                let pen = CreatePen(0, self.s(2), t.ink);
                let old = SelectObject(dc, pen);
                let at = |x: i32, y: i32| POINT { x: edge.l + self.s(x), y: edge.t + self.s(y) };
                Polyline(dc, [at(3, 6), at(5, 9), at(10, 3)].as_ptr(), 3);
                SelectObject(dc, old);
                DeleteObject(pen);
            }
            text(dc, "Always on top", RECT { l: edge.r + self.s(6), ..rc }, t.ink, LEFT | MIDDLE);
        }
        SelectObject(dc, old_font);
    }
}

const END_TASK: &str = "End task";
const OPEN_FILE: &str = "Open file location";

const LEFT: u32 = 0;
const CENTER: u32 = 1;
const RIGHT: u32 = 2;
const MIDDLE: u32 = 4;
const BOTTOM: u32 = 8;
const ELLIPSIS: u32 = 0x8000;

unsafe fn fill(dc: H, rc: &RECT, color: u32) {
    SetBkColor(dc, color);
    ExtTextOutW(dc, 0, 0, 2, rc, null(), 0, null());
}
unsafe fn text(dc: H, s: &str, mut rc: RECT, color: u32, flags: u32) {
    if s.is_empty() { return } // an empty text has no valid address to hand to Windows
    let w: Vec<u16> = s.encode_utf16().collect();
    SetTextColor(dc, color);
    DrawTextW(dc, w.as_ptr(), w.len() as i32, &mut rc, flags | 0x20 | 0x800); // single line, no '&' prefix
}
unsafe fn dots(dc: H, x: i32, y: i32, px: i32, color: u32) {
    let d = (px / 5).max(2);
    for i in 0..3 {
        let (l, t) = (x + i * (px - d) / 2, y + (px - d) / 2);
        fill(dc, &RECT { l, t, r: l + d, b: t + d }, color);
    }
}
unsafe fn bars(dc: H, x: i32, y: i32, px: i32, color: u32) {
    let h = (px / 5).max(2);
    for i in 0..3 {
        let t = y + px / 8 + i * (px * 3 / 4 - h) / 2;
        fill(dc, &RECT { l: x, t, r: x + px, b: t + h }, color);
    }
}
unsafe fn windows_logo(dc: H, x: i32, y: i32, px: i32) {
    let gap = (px / 12).max(1);
    let side = (px - gap) / 2;
    for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
        let (l, t) = (x + dx * (side + gap), y + dy * (side + gap));
        fill(dc, &RECT { l, t, r: l + side, b: t + side }, theme::LOGO);
    }
}

const APP_ICON: *const u16 = 1 as _; // number of the icon in assets/top10.rc

/// Title bar and taskbar icons in the exact size for the screen, so that they stay sharp.
unsafe fn set_window_icon(hwnd: H) {
    let dpi = GetDpiForWindow(hwnd) as i32;
    for (kind, size) in [(0, 16), (1, 32)] {
        let px = size * dpi / 96;
        let icon = LoadImageW(GetModuleHandleW(null()), APP_ICON, 1, px, px, 0x8000);
        SendMessageW(hwnd, 0x80, kind, icon as isize); // WM_SETICON
    }
}

unsafe fn set_on_top(hwnd: H, on: bool) {
    app().on_top = on;
    let place = if on { -1isize } else { -2 }; // HWND_TOPMOST, HWND_NOTOPMOST
    SetWindowPos(hwnd, place as H, 0, 0, 0, 0, 0x13); // keeps position and size, does not take the focus
    InvalidateRect(hwnd, &app().check_rect(), 0);
}

/// The screen the window is on, or the nearest one.
unsafe fn monitor(hwnd: H) -> MONITORINFO {
    let mut m = MONITORINFO { len: size_of::<MONITORINFO>() as u32, monitor: RECT::default(), work: RECT::default(), flags: 0 };
    GetMonitorInfoW(MonitorFromWindow(hwnd, 2), &mut m);
    m
}

/// Moves the window back into view if its old place is no longer there, for example because
/// a screen was unplugged.
unsafe fn keep_on_screen(hwnd: H) {
    let (mut rc, work) = (RECT::default(), monitor(hwnd).work);
    GetWindowRect(hwnd, &mut rc);
    let edge = app().s(8); // windows have an invisible frame of this width
    let x = rc.l.min(work.r + edge - (rc.r - rc.l)).max(work.l - edge);
    let y = rc.t.min(work.b + edge - (rc.b - rc.t)).max(work.t);
    if (x, y) != (rc.l, rc.t) { SetWindowPos(hwnd, null_mut(), x, y, 0, 0, 0x15); }
}

/// Remembers place, sorting and "always on top" for the next start.
unsafe fn save(hwnd: H) {
    let mut p: WINDOWPLACEMENT = std::mem::zeroed();
    p.len = size_of::<WINDOWPLACEMENT>() as u32;
    if GetWindowPlacement(hwnd, &mut p) != 0 {
        // This is the place when not minimized, counted from the corner of the area without the taskbar.
        let m = monitor(hwnd);
        settings::save("X", (p.normal.l + m.work.l - m.monitor.l) as u32);
        settings::save("Y", (p.normal.t + m.work.t - m.monitor.t) as u32);
    }
    settings::save("Sort", COLS.iter().position(|c| c.0 == app().sort).unwrap_or(1) as u32);
    settings::save("OnTop", app().on_top as u32);
}

const TIMER: usize = 1;

/// Takes a reading now and starts the timer. Nothing runs while the window is minimized.
unsafe fn start(hwnd: H) {
    let a = app();
    a.running = true;
    a.sampler.sample();
    a.refresh(hwnd);
    SetCoalescableTimer(hwnd, TIMER, FIRST_REFRESH_MS, null_mut(), 0);
}

/// Asks, then ends the selected program. `app()` is not kept while a dialog is open, because the
/// window keeps refreshing behind it.
unsafe fn end_task(hwnd: H) {
    if app().asking { return }
    let Some(group) = app().selected else { return };
    let g = &app().sampler.groups[group];
    let name = g.name.clone();
    let count = if g.count > 1 { format!(" ({} processes)", g.count) } else { String::new() };
    let question = format!("End {name}{count}?\n\nUnsaved work in this program will be lost.");
    // Yes and No with a warning sign; No is the default.
    app().asking = true;
    let answer = MessageBoxW(hwnd, wide(&question).as_ptr(), wide(END_TASK).as_ptr(), 0x134);
    app().asking = false;
    if answer != 6 { return }
    let (_, refused) = app().sampler.end(group);
    if app().running { SetCoalescableTimer(hwnd, TIMER, 300, null_mut(), 0); }
    if refused > 0 {
        let note = format!("{name}: {refused} of its processes could not be ended.\n\nWindows did not allow it. The program may be protected or need administrator rights.");
        MessageBoxW(hwnd, wide(&note).as_ptr(), wide(END_TASK).as_ptr(), 0x30);
    }
}

unsafe extern "system" fn wndproc(hwnd: H, msg: u32, w: usize, l: isize) -> isize {
    if APP.load(Ordering::Relaxed).is_null() { return DefWindowProcW(hwnd, msg, w, l) }
    match msg {
        // WM_TIMER
        0x113 => {
            let a = app();
            a.sampler.sample();
            a.refresh(hwnd);
            SetCoalescableTimer(hwnd, TIMER, REFRESH_MS, null_mut(), 0);
        }
        // WM_PAINT
        0x0F => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(hwnd, &mut ps);
            app().paint(dc);
            EndPaint(hwnd, &ps);
        }
        // WM_ERASEBKGND
        0x14 => {
            let a = app();
            fill(w as H, &a.rect(0, 0, WIDTH, HEIGHT), a.theme.back);
            return 1;
        }
        // WM_SETTINGCHANGE: perhaps Windows was switched to light or dark
        0x1A => {
            let new = theme::current();
            if theme::is_dark(new) != theme::is_dark(app().theme) {
                app().theme = new;
                theme::apply(hwnd, new);
            }
        }
        // WM_SIZE
        0x05 => {
            let minimized = w == 1;
            if minimized && app().running {
                KillTimer(hwnd, TIMER);
                app().running = false;
            } else if !minimized && !app().running {
                start(hwnd);
            }
        }
        // WM_LBUTTONDOWN: a click on a column title sorts by it
        0x201 => {
            let (x, y) = (l as i16 as i32, (l >> 16) as i16 as i32);
            let a = app();
            for c in 0..N {
                let rc = a.head_rect(c);
                if x >= rc.l && x < rc.r && y >= rc.t && y < rc.b && a.sort != COLS[c].0 {
                    a.sort = COLS[c].0;
                    InvalidateRect(hwnd, &a.rect(NAME_W, 0, WIDTH - NAME_W, HEAD_H), 0);
                    a.refresh(hwnd);
                }
            }
            let over = |rc: RECT| x >= rc.l && x < rc.r && y >= rc.t && y < rc.b;
            if over(a.button_rect()) {
                end_task(hwnd);
            } else if over(a.check_rect()) {
                set_on_top(hwnd, !a.on_top);
            } else if let Some(g) = a.program_at(y) {
                a.selected = Some(g);
                a.refresh(hwnd);
            }
        }
        // WM_RBUTTONUP: menu for the program under the mouse
        0x205 => {
            let mut p = POINT { x: l as i16 as i32, y: (l >> 16) as i16 as i32 };
            let Some(g) = app().program_at(p.y) else { return 0 };
            app().selected = Some(g);
            app().refresh(hwnd);
            ClientToScreen(hwnd, &mut p);
            let menu = CreatePopupMenu();
            AppendMenuW(menu, 0, 1, wide(END_TASK).as_ptr());
            let known = app().sampler.file(g).is_some();
            AppendMenuW(menu, !known as u32, 2, wide(OPEN_FILE).as_ptr()); // 1 = grayed
            let choice = TrackPopupMenu(menu, 0x100, p.x, p.y, 0, hwnd, null());
            DestroyMenu(menu);
            // Only if the program is still the selected one after the menu was open.
            if choice == 1 && app().selected == Some(g) { end_task(hwnd) }
            if choice == 2 { app().sampler.show_file(g) }
        }
        // WM_KEYDOWN: Delete
        0x100 if w == 0x2E => end_task(hwnd),
        // WM_DPICHANGED: moved to a screen with another scaling
        0x2E0 => {
            let a = app();
            a.dpi = (w & 0xFFFF) as i32;
            a.make_fonts();
            a.sampler.drop_icons();
            set_window_icon(hwnd);
            let rc = *(l as *const RECT);
            SetWindowPos(hwnd, null_mut(), rc.l, rc.t, rc.r - rc.l, rc.b - rc.t, 0x14);
            InvalidateRect(hwnd, null(), 1);
        }
        // WM_ENDSESSION: Windows is shutting down, and WM_DESTROY will not come
        0x16 if w != 0 => save(hwnd),
        // WM_DESTROY
        0x02 => {
            save(hwnd);
            PostQuitMessage(0);
        }
        _ => return DefWindowProcW(hwnd, msg, w, l),
    }
    0
}

fn main() {
    unsafe {
        SetProcessDpiAwarenessContext(-4); // per monitor, v2
        let inst = GetModuleHandleW(null());
        let class = wide("Top10Window");
        RegisterClassW(&WNDCLASSW {
            style: 0, wndproc, cls_extra: 0, wnd_extra: 0, instance: inst, icon: LoadIconW(inst, APP_ICON),
            cursor: LoadCursorW(null_mut(), 32512 as _), background: null_mut(),
            menu: null(), class: class.as_ptr(),
        });
        const STYLE: u32 = 0x00CA_0000; // title bar, system menu, minimize button
        const DEFAULT: u32 = 1 << 31; // Windows picks the place
        let (x, y) = match (settings::load("X"), settings::load("Y")) {
            (Some(x), Some(y)) => (x as i32, y as i32),
            _ => (DEFAULT as i32, DEFAULT as i32),
        };
        let on_top = settings::load("OnTop") == Some(1);
        let hwnd = CreateWindowExW(if on_top { 8 } else { 0 }, class.as_ptr(), wide("Top10").as_ptr(), STYLE,
            x, y, 100, 100, null_mut(), null_mut(), inst, null_mut());
        if hwnd.is_null() { return }
        set_window_icon(hwnd);

        let mut a = App {
            dpi: GetDpiForWindow(hwnd) as i32, theme: theme::current(), fonts: [null_mut(); 3], sampler: Sampler::new(),
            sort: settings::load("Sort").and_then(|i| COLS.get(i as usize)).map_or(Sort::Mem, |c| c.0), selected: None, running: true, button_on: false, asking: false,
            on_top, head: Default::default(), rows: vec![Row::default(); ROWS],
        };
        a.make_fonts();
        let mut rc = RECT { l: 0, t: 0, r: a.s(WIDTH), b: a.s(HEIGHT) };
        AdjustWindowRectExForDpi(&mut rc, STYLE, 0, 0, a.dpi as u32);
        APP.store(Box::into_raw(Box::new(a)), Ordering::Relaxed);
        SetWindowPos(hwnd, null_mut(), 0, 0, rc.r - rc.l, rc.b - rc.t, 0x16);
        keep_on_screen(hwnd);
        theme::apply(hwnd, app().theme);
        start(hwnd);
        ShowWindow(hwnd, 5);

        let mut m: MSG = std::mem::zeroed();
        while GetMessageW(&mut m, null_mut(), 0, 0) > 0 { DispatchMessageW(&m); }
    }
}

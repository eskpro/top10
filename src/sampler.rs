//! Reads all processes with one system call and adds them up per program.
use crate::{devices::*, win::*};
use std::{collections::HashMap, ffi::c_void, mem::zeroed, ptr::null_mut, time::Instant};

/// Group 0 always collects everything that belongs to Windows itself.
pub const WINDOWS: usize = 0;

#[derive(Clone, Copy, PartialEq)]
pub enum Sort { Cpu, Mem, Disk, Net, Gpu }

pub struct Group {
    pub name: String,
    pub count: u32,
    pub cpu: f64,  // percent of the whole machine
    pub mem: i64,  // private working set, bytes
    pub disk: f64, // bytes per second
    pub net: f64,  // bytes per second
    pub gpu: f64,  // percent of the busiest engine
    cpu_ticks: i64,
    disk_bytes: i64,
    net_bytes: i64,
    net_recent: f64, // own count with the last rounds fading out
    gpu_ticks: Vec<i64>, // per engine
    main_mem: i64,
    main_path: usize,
    /// None = not loaded yet. Icons are only loaded once a group is actually shown.
    pub icon: Option<H>,
}

struct Proc {
    create: i64, cpu: i64, disk: i64, net: i64,
    group: usize, path: usize, round: u32,
    handle: H,             // null if Windows does not let us look at it
    gpu: Option<Vec<i64>>, // time used per engine; None = does not use the graphics card
}
impl Drop for Proc {
    fn drop(&mut self) { if !self.handle.is_null() { unsafe { CloseHandle(self.handle) }; } }
}
struct ExePath { wide: Vec<u16>, group: usize }

pub struct Sampler {
    buf: Vec<u64>,
    filled: usize,
    procs: HashMap<usize, Proc>,
    paths: Vec<ExePath>,
    path_ids: HashMap<String, usize>,
    group_ids: HashMap<String, usize>,
    pub groups: Vec<Group>,
    windir: String,
    cpus: f64,
    round: u32,
    last: Instant,
    pub cpu: f64,
    pub mem_load: u32,
    pub mem_used: u64,
    pub mem_total: u64,
    pub disks: Disks,
    pub network: Network,
    pub clock: Clock,
    pub gpu: Gpu,
    pub gpu_load: f64,
    gpu_time: f64, // length of the last round in 100 ns units
}

pub fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }

fn new_group(name: String) -> Group {
    Group {
        name, count: 0, cpu: 0.0, mem: 0, disk: 0.0, net: 0.0, gpu: 0.0,
        cpu_ticks: 0, disk_bytes: 0, net_bytes: 0, net_recent: 0.0, gpu_ticks: Vec::new(),
        main_mem: -1, main_path: usize::MAX, icon: None,
    }
}

impl Sampler {
    pub fn new() -> Self {
        let mut w = [0u16; 260];
        let n = unsafe { GetWindowsDirectoryW(w.as_mut_ptr(), 260) } as usize;
        Sampler {
            buf: vec![0; 100 * 1024],
            filled: 0,
            procs: HashMap::new(),
            paths: Vec::new(),
            path_ids: HashMap::new(),
            group_ids: HashMap::new(),
            groups: vec![new_group("Windows".into())],
            windir: String::from_utf16_lossy(&w[..n.min(260)]).to_lowercase() + "\\",
            cpus: unsafe { GetActiveProcessorCount(0xFFFF) }.max(1) as f64,
            round: 0,
            last: Instant::now(),
            cpu: 0.0, mem_load: 0, mem_used: 0, mem_total: 0,
            disks: Disks::default(), network: Network::default(), clock: Clock::new(), gpu: Gpu::open(), gpu_load: 0.0, gpu_time: 1.0,
        }
    }

    pub fn sample(&mut self) {
        let Some(()) = self.query() else { return };
        let secs = self.last.elapsed().as_secs_f64().max(0.001);
        self.last = Instant::now();
        self.round = self.round.wrapping_add(1);
        let round = self.round;
        let first = round == 1;
        let engines = self.gpu.nodes.len();
        for g in &mut self.groups {
            g.count = 0; g.mem = 0; g.cpu_ticks = 0; g.disk_bytes = 0; g.net_bytes = 0; g.main_mem = -1;
            g.gpu_ticks.clear();
        }

        let mut idle = 0;
        let mut system_net = 0;
        let mut offset = 0usize;
        loop {
            // The kernel filled the buffer; entries are 8-byte aligned and chained by `next`.
            let base = unsafe { self.buf.as_ptr().cast::<u8>().add(offset) };
            let p = unsafe { &*base.cast::<ProcInfo>() };
            let ext = size_of::<ProcInfo>() + p.threads as usize * THREAD_SIZE;
            let end = if p.next == 0 { self.filled - offset } else { p.next as usize };
            let (disk, net) = if ext + EXT_SIZE <= end {
                let e = unsafe { &*base.add(ext).cast::<ProcExt>() };
                ((e.disk_read + e.disk_written) as i64, e.net_bytes as i64)
            } else { (0, 0) };
            let cpu = p.user + p.kernel;

            let known = self.procs.get(&p.pid).is_some_and(|o| o.create == p.create);
            if !known {
                let (group, path) = self.identify(p.pid);
                let handle = if p.pid > 4 && p.threads > 0 { unsafe { OpenProcess(0x400, 0, p.pid as u32) } } else { null_mut() };
                // A program started since the last round: all it has used is new.
                let (c, d, n) = if first { (cpu, disk, net) } else { (0, 0, 0) };
                self.procs.insert(p.pid, Proc { create: p.create, cpu: c, disk: d, net: n, group, path, round, handle, gpu: None });
            }
            let o = self.procs.get_mut(&p.pid).unwrap();
            let (dcpu, ddisk, dnet) = ((cpu - o.cpu).max(0), (disk - o.disk).max(0), (net - o.net).max(0));
            (o.cpu, o.disk, o.net, o.round) = (cpu, disk, net, round);
            if p.threads == 0 && !o.handle.is_null() {
                // It has ended and only our handle keeps it listed.
                unsafe { CloseHandle(o.handle) };
                o.handle = null_mut();
            }
            if !o.handle.is_null() && o.gpu.is_none() && (!known || (round as usize + p.pid / 4) % 8 == 0)
                && engines > 0 && self.gpu.process_time(0, o.handle).is_some()
            {
                o.gpu = Some((0..engines).map(|n| self.gpu.process_time(n, o.handle).unwrap_or(0)).collect());
            }

            if p.pid == 0 {
                idle = dcpu;
            } else {
                let g = &mut self.groups[o.group];
                g.count += 1;
                g.mem += p.private_ws;
                g.cpu_ticks += dcpu;
                g.disk_bytes += ddisk;
                if p.pid == 4 { system_net = dnet } else { g.net_bytes += dnet }
                if p.private_ws > g.main_mem { g.main_mem = p.private_ws; g.main_path = o.path; }
            }
            if p.next == 0 { break }
            offset += p.next as usize;
        }
        self.procs.retain(|_, p| p.round == round);
        self.sample_gpu(secs);
        self.network.update(secs);
        self.share_net(system_net);

        let capacity = secs * 1e7 * self.cpus; // CPU time is counted in 100 ns units
        for g in &mut self.groups {
            g.cpu = (g.cpu_ticks as f64 / capacity * 100.0).min(100.0);
            g.disk = g.disk_bytes as f64 / secs;
            g.net = g.net_bytes as f64 / secs;
        }
        self.cpu = if first { 0.0 } else { (100.0 - idle as f64 / capacity * 100.0).clamp(0.0, 100.0) };
        self.disks.update();
        self.clock.update();

        let mut m = MEMORYSTATUSEX { len: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        unsafe { GlobalMemoryStatusEx(&mut m) };
        self.mem_load = m.load;
        self.mem_total = m.total;
        self.mem_used = m.total - m.avail;
    }

    fn sample_gpu(&mut self, secs: f64) {
        if !self.gpu.update(self.round) {
            self.gpu = Gpu::open();
            for p in self.procs.values_mut() { p.gpu = None }
        }
        let engines = self.gpu.nodes.len();
        for g in &mut self.groups { g.gpu_ticks.resize(engines, 0) }
        for n in 0..engines {
            let mut rest = self.gpu.nodes[n].busy;
            if rest == 0 { continue } // nobody used this engine, so there is nobody to ask
            for p in self.procs.values_mut() {
                let Some(last) = &mut p.gpu else { continue };
                let Some(now) = self.gpu.process_time(n, p.handle) else { continue };
                let used = (now - last[n]).clamp(0, rest);
                last[n] = now;
                self.groups[p.group].gpu_ticks[n] += used;
                rest -= used;
            }
            // What is left was used by processes Windows does not let us look at, which is
            // mainly its own desktop window manager.
            self.groups[WINDOWS].gpu_ticks[n] += rest.max(0);
        }
        self.gpu_time = secs * 1e7;
        for i in 0..self.groups.len() { self.groups[i].gpu = self.gpu_percent(&self.groups[i].gpu_ticks) }
        let busy: Vec<i64> = self.gpu.nodes.iter().map(|n| n.busy).collect();
        self.gpu_load = self.gpu_percent(&busy);
    }

    /// Load of the busiest engine.
    fn gpu_percent(&self, engines: &[i64]) -> f64 {
        (engines.iter().copied().max().unwrap_or(0) as f64 / self.gpu_time * 100.0).min(100.0)
    }

    /// Turns the network counters of the programs into real traffic.
    ///
    /// Windows counts data for a program only if it is waiting for it when it arrives, and books
    /// the rest under "System". It also counts traffic that never leaves the PC. The adapter knows
    /// the exact total, so that total is divided by how much each program counted recently.
    /// No program gets more than twelve times its own count, so that real System traffic, such as
    /// copying to a shared folder, ends up with Windows and not with whoever sent a few bytes.
    fn share_net(&mut self, system: i64) {
        for g in &mut self.groups {
            g.net_recent = if g.count == 0 { 0.0 } else { g.net_recent * 0.7 + g.net_bytes as f64 };
        }
        let own: f64 = self.groups.iter().map(|g| g.net_recent).sum();
        let Some(total) = self.network.moved else {
            self.groups[WINDOWS].net_bytes += system;
            return;
        };
        let ratio = if own > 0.0 { (total as f64 / own).min(12.0) } else { 0.0 };
        let mut rest = total;
        for g in &mut self.groups {
            g.net_bytes = (g.net_recent * ratio) as i64;
            rest -= g.net_bytes;
        }
        self.groups[WINDOWS].net_bytes += rest.max(0);
    }

    /// The ten heaviest programs that are not part of Windows.
    pub fn top(&self, sort: Sort) -> Vec<usize> {
        let mut v: Vec<usize> = (1..self.groups.len()).filter(|&i| self.groups[i].count > 0).collect();
        let key = |i: usize| {
            let g = &self.groups[i];
            match sort { Sort::Cpu => g.cpu, Sort::Mem => g.mem as f64, Sort::Disk => g.disk, Sort::Net => g.net, Sort::Gpu => g.gpu }
        };
        v.sort_unstable_by(|&a, &b| key(b).total_cmp(&key(a)).then(self.groups[b].mem.cmp(&self.groups[a].mem)));
        v.truncate(10);
        v
    }

    /// Shows the program's file in Explorer: the one of its process that uses the most memory.
    pub fn show_file(&self, group: usize) {
        let Some(path) = self.file(group) else { return };
        let explorer = format!("{}explorer.exe", self.windir);
        let mut line = wide(&format!("\"{explorer}\" /select,\"{path}\""));
        let mut start = [0u64; 13]; // STARTUPINFOW, with only its size filled in
        start[0] = 104;
        let mut info = PROCESS_INFORMATION::default();
        unsafe {
            let none = null_mut();
            if CreateProcessW(wide(&explorer).as_ptr(), line.as_mut_ptr(), none, none, 0, 0, none, wide(&self.windir).as_ptr(), start.as_ptr().cast(), &mut info) != 0 {
                for h in info.ids { CloseHandle(h as H); }
            }
        }
    }

    /// Path of the program's file, if it is on a drive that has a letter.
    pub fn file(&self, group: usize) -> Option<String> {
        let path = &self.paths.get(self.groups[group].main_path)?.wide;
        (path.get(1) == Some(&(b':' as u16))).then(|| String::from_utf16_lossy(&path[..path.len() - 1]))
    }

    /// Ends all processes of a program. Returns how many were ended and how many Windows refused.
    pub fn end(&self, group: usize) -> (u32, u32) {
        let (mut ended, mut refused) = (0, 0);
        if group == WINDOWS { return (0, 0) }
        for (&pid, p) in self.procs.iter().filter(|(_, p)| p.group == group) {
            unsafe {
                let h = OpenProcess(0x1001, 0, pid as u32); // terminate + query
                if h.is_null() {
                    // 5 = access denied; anything else means it has already ended
                    if std::io::Error::last_os_error().raw_os_error() == Some(5) { refused += 1 }
                    continue;
                }
                // The number of an ended process can be given to a new one, so make sure it is the same.
                let mut t = [0i64; 4];
                let [create, exit, kernel, user] = &mut t;
                if GetProcessTimes(h, create, exit, kernel, user) != 0 && t[0] == p.create {
                    if TerminateProcess(h, 1) != 0 { ended += 1 } else { refused += 1 }
                }
                CloseHandle(h);
            }
        }
        (ended, refused)
    }

    /// Memory in use that is not private to any program: files and memory shared between
    /// programs, drivers, and what Windows itself needs. With it, all rows add up to `mem_used`.
    pub fn shared_mem(&self) -> i64 {
        (self.mem_used as i64 - self.groups.iter().map(|g| g.mem).sum::<i64>()).max(0)
    }

    /// Everything that is neither in `top` nor part of Windows, added up.
    pub fn others(&self, top: &[usize]) -> Group {
        let mut sum = new_group("Other".into());
        let mut engines = vec![0i64; self.gpu.nodes.len()];
        for (i, g) in self.groups.iter().enumerate() {
            if i == WINDOWS || top.contains(&i) { continue }
            sum.count += g.count;
            sum.cpu += g.cpu;
            sum.mem += g.mem;
            sum.disk += g.disk;
            sum.net += g.net;
            for (e, t) in engines.iter_mut().zip(&g.gpu_ticks) { *e += t }
        }
        sum.gpu = self.gpu_percent(&engines);
        sum
    }

    pub fn icon(&mut self, group: usize, px: i32) -> H {
        if let Some(i) = self.groups[group].icon { return i }
        let main = self.groups[group].main_path;
        let others = (0..self.paths.len()).filter(|&i| i != main && self.paths[i].group == group);
        let mut icon: H = null_mut();
        for i in std::iter::once(main).chain(others) {
            let Some(p) = self.paths.get(i) else { continue };
            let mut id = 0;
            unsafe { PrivateExtractIconsW(p.wide.as_ptr(), 0, px, px, &mut icon, &mut id, 1, 0) };
            if !icon.is_null() { break }
        }
        self.groups[group].icon = Some(icon);
        icon
    }

    pub fn drop_icons(&mut self) {
        for g in &mut self.groups {
            if let Some(i) = g.icon.take() { if !i.is_null() { unsafe { DestroyIcon(i) }; } }
        }
    }

    fn query(&mut self) -> Option<()> {
        const TOO_SMALL: i32 = 0xC000_0004u32 as i32;
        for _ in 0..8 {
            let mut need = 0u32;
            let len = (self.buf.len() * 8) as u32;
            match unsafe { NtQuerySystemInformation(57, self.buf.as_mut_ptr().cast(), len, &mut need) } {
                0 => { self.filled = need as usize; return Some(()) }
                TOO_SMALL => self.buf = vec![0; (need.max(len) as usize + 64 * 1024) / 8],
                _ => return None,
            }
        }
        None
    }

    /// Finds which group a new process belongs to. Runs once per process;
    /// the version information of a file is read once per program.
    fn identify(&mut self, pid: usize) -> (usize, usize) {
        let Some(path) = image_path(pid) else { return (WINDOWS, usize::MAX) };
        let lower = path.to_lowercase();
        if let Some(&i) = self.path_ids.get(&lower) { return (self.paths[i].group, i) }

        let w = wide(&path);
        let in_windows = lower.starts_with(&self.windir)
            || lower.contains("\\windowsapps\\microsoft.windows")
            || lower.contains("\\windowsapps\\microsoftwindows.")
            || lower.contains("\\microsoft\\edgewebview\\");
        let product = if in_windows { None } else { product_name(&w) };
        let group = if in_windows || product.as_ref().is_some_and(|p| p.contains("Microsoft® Windows®")) {
            WINDOWS
        } else {
            let name = product.map(|p| p.replace(['®', '™'], "")).unwrap_or_else(|| {
                let file = path.rsplit('\\').next().unwrap_or(&path);
                file.strip_suffix(".exe").unwrap_or(file).to_string()
            });
            let groups = &mut self.groups;
            *self.group_ids.entry(name.to_lowercase()).or_insert_with(|| {
                groups.push(new_group(name));
                groups.len() - 1
            })
        };
        self.paths.push(ExePath { wide: w, group });
        self.path_ids.insert(lower, self.paths.len() - 1);
        (group, self.paths.len() - 1)
    }
}

/// Full path of a process' exe. Needs no rights on the process, so it also works for
/// protected ones such as an antivirus.
fn image_path(pid: usize) -> Option<String> {
    if pid == 0 || pid == 4 { return None }
    let mut buf = vec![0u16; 2048];
    let mut info = ProcIdInfo { pid, image: UNICODE_STRING { len: 0, max: 4096, buf: buf.as_mut_ptr() } };
    let len = size_of::<ProcIdInfo>() as u32;
    if unsafe { NtQuerySystemInformation(88, (&raw mut info).cast(), len, null_mut()) } < 0 { return None }
    let nt = String::from_utf16_lossy(&buf[..info.image.len as usize / 2]);
    if !nt.starts_with('\\') { return None }

    // \Device\HarddiskVolume3\... -> C:\...
    let drives = unsafe { GetLogicalDrives() };
    for d in (0..26u8).filter(|d| drives >> d & 1 == 1) {
        let letter = (b'A' + d) as char;
        let mut dev = [0u16; 260];
        unsafe { QueryDosDeviceW(wide(&format!("{letter}:")).as_ptr(), dev.as_mut_ptr(), 260) };
        let end = dev.iter().position(|&c| c == 0).unwrap_or(0);
        let dev = String::from_utf16_lossy(&dev[..end]);
        if let Some(rest) = nt.strip_prefix(&dev).filter(|r| !dev.is_empty() && r.starts_with('\\')) {
            return Some(format!("{letter}:{rest}"));
        }
    }
    Some(nt)
}

/// Product name from the exe's version information, or its description if it has none.
fn product_name(path: &[u16]) -> Option<String> {
    unsafe {
        let size = GetFileVersionInfoSizeW(path.as_ptr(), null_mut());
        if size == 0 { return None }
        let mut data = vec![0u32; size as usize / 4 + 1];
        if GetFileVersionInfoW(path.as_ptr(), 0, size, data.as_mut_ptr().cast()) == 0 { return None }
        let get = |key: &str| {
            let (mut p, mut n): (*const c_void, u32) = (zeroed(), 0);
            let ok = VerQueryValueW(data.as_ptr().cast(), wide(key).as_ptr(), &mut p, &mut n);
            (ok != 0 && !p.is_null() && n > 0).then_some((p.cast::<u16>(), n as usize))
        };
        let mut langs = vec![(0x0409u16, 0x04B0u16), (0x0409, 0x04E4), (0, 0x04B0)];
        if let Some((p, _)) = get("\\VarFileInfo\\Translation").filter(|t| t.1 >= 4) {
            langs.insert(0, (*p, *p.add(1)));
        }
        for field in ["ProductName", "FileDescription"] {
            for (lang, cp) in &langs {
                if let Some((p, n)) = get(&format!("\\StringFileInfo\\{lang:04x}{cp:04x}\\{field}")) {
                    let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
                    let s = s.split('\0').next().unwrap_or("").trim();
                    if !s.is_empty() { return Some(s.to_string()) }
                }
            }
        }
        None
    }
}

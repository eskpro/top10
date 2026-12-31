//! Readings for whole devices: graphics card, disks and network adapter.
use crate::{sampler::wide, win::*};
use std::{mem::zeroed, ptr::{null, null_mut}};

pub struct Node { luid: [u32; 2], id: u32, last: i64, pub busy: i64, idle_rounds: u32 }

/// The graphics card's engines (3D, copy, video...) and its own memory.
pub struct Gpu {
    pub nodes: Vec<Node>,
    memory: Option<([u32; 2], Vec<u32>)>, // adapter and its on-card memory segments
    adapter: u32, // open handle of that adapter, 0 = none
    pub mem_used: u64,
    pub mem_total: u64,
    /// Degrees Celsius; None if the card does not report it.
    pub celsius: Option<u32>,
}
impl Drop for Gpu {
    fn drop(&mut self) { if self.adapter != 0 { unsafe { D3DKMTCloseAdapter(&self.adapter) }; } }
}

fn ask(kind: u32, luid: [u32; 2], id: u32, process: H) -> Option<[u64; 97]> {
    let mut q = GpuQuery { kind, luid, process, result: [0; 97], id: id as u64 };
    (unsafe { D3DKMTQueryStatistics(&mut q) } == 0).then_some(q.result)
}

impl Gpu {
    pub fn open() -> Self {
        let mut gpu = Gpu { nodes: Vec::new(), memory: None, adapter: 0, mem_used: 0, mem_total: 0, celsius: None };
        let mut list = [AdapterInfo::default(); 16];
        let mut e = EnumAdapters { count: 16, list: list.as_mut_ptr() };
        if unsafe { D3DKMTEnumAdapters2(&mut e) } != 0 { return gpu }
        for a in &list[..e.count.min(16) as usize] {
            let mut spare = a.handle; // closed at the end, unless this turns out to be the main card
            let Some(r) = ask(0, a.luid, 0, null_mut()) else { unsafe { D3DKMTCloseAdapter(&spare) }; continue };
            let (segments, nodes) = (r[0] as u32, (r[0] >> 32) as u32);
            for id in 0..nodes.min(64) {
                // Some adapters list engines that cannot be read; those are left out.
                if let Some(r) = ask(5, a.luid, id, null_mut()) {
                    gpu.nodes.push(Node { luid: a.luid, id, last: r[0] as i64, busy: 0, idle_rounds: 0 });
                }
            }
            let (mut total, mut ids) = (0, Vec::new());
            for id in 0..segments.min(64) {
                // r[5] low half: "aperture", meaning shared system memory rather than the card's own
                if let Some(r) = ask(3, a.luid, id, null_mut()).filter(|r| r[5] as u32 == 0) {
                    total += r[0];
                    ids.push(id);
                }
            }
            if total > gpu.mem_total {
                gpu.mem_total = total;
                gpu.memory = Some((a.luid, ids));
                std::mem::swap(&mut gpu.adapter, &mut spare);
            }
            if spare != 0 { unsafe { D3DKMTCloseAdapter(&spare) }; }
        }
        gpu
    }

    /// Updates how long each engine was busy since the last call. False if the card is gone
    /// (driver restarted), in which case it must be opened again.
    pub fn update(&mut self, round: u32) -> bool {
        for n in &mut self.nodes {
            // Asking the driver about an engine is slow (0.2 ms), so one that has been idle for
            // a while is only checked every fourth round.
            let resting = n.idle_rounds >= 4;
            n.busy = 0;
            if resting && (round + n.id) % 4 != 0 { continue }
            let Some(r) = ask(5, n.luid, n.id, null_mut()) else { return false };
            let now = r[0] as i64;
            let used = (now - n.last).max(0);
            n.idle_rounds = if used == 0 { n.idle_rounds.saturating_add(1) } else { 0 };
            // After a rest the time covers several rounds, so counting starts with the next one.
            if !resting { n.busy = used }
            n.last = now;
        }
        if let Some((luid, ids)) = &self.memory {
            self.mem_used = ids.iter().filter_map(|&id| ask(3, *luid, id, null_mut())).map(|r| r[2]).sum();
        }
        self.celsius = self.temperature();
        true
    }

    fn temperature(&self) -> Option<u32> {
        if self.adapter == 0 { return None }
        let mut perf = GpuPerf::default();
        let mut q = AdapterQuery { handle: self.adapter, kind: 62, data: (&raw mut perf).cast(), len: size_of::<GpuPerf>() as u32 };
        let ok = unsafe { D3DKMTQueryAdapterInfo(&mut q) } == 0;
        // Given in tenths of a degree. Cards that cannot measure it answer 0.
        (ok && (1..2000).contains(&perf.temperature)).then_some((perf.temperature + 5) / 10)
    }

    /// Total time a process has used one engine; None if it does not use the card.
    pub fn process_time(&self, node: usize, process: H) -> Option<i64> {
        let n = &self.nodes[node];
        ask(6, n.luid, n.id, process).map(|r| r[0] as i64)
    }
}

/// Highest "active time" of all disks.
#[derive(Default)]
pub struct Disks {
    last: [(i64, i64, i64); 8], // idle time, time, bytes
    pub percent: f64,
    pub speed: f64, // bytes read and written per second, all disks together
}

impl Disks {
    pub fn update(&mut self) {
        self.percent = 0.0;
        self.speed = 0.0;
        for (i, last) in self.last.iter_mut().enumerate() {
            let mut perf = [0i64; 11]; // DISK_PERFORMANCE: [0] read, [1] written, [4] idle time, [7] time of the query
            let mut n = 0;
            // Opened without read or write access and closed at once, so a USB disk can still be ejected.
            let ok = unsafe {
                let h = CreateFileW(wide(&format!("\\\\.\\PhysicalDrive{i}")).as_ptr(), 0, 3, null_mut(), 3, 0, null_mut());
                if h as isize == -1 { *last = (0, 0, 0); continue }
                let ok = DeviceIoControl(h, 0x70020, null(), 0, perf.as_mut_ptr().cast(), 88, &mut n, null_mut());
                CloseHandle(h);
                ok != 0
            };
            if !ok { *last = (0, 0, 0); continue }
            let (idle, time, bytes) = (perf[4], perf[7], perf[0] + perf[1]);
            if last.1 != 0 && time > last.1 {
                let busy = 100.0 - (idle - last.0) as f64 / (time - last.1) as f64 * 100.0;
                self.percent = self.percent.max(busy.clamp(0.0, 100.0));
                self.speed += (bytes - last.2).max(0) as f64 / ((time - last.1) as f64 / 1e7);
            }
            *last = (idle, time, bytes);
        }
    }
}

/// Load of the adapter that leads to the internet.
#[derive(Default)]
pub struct Network {
    index: u32, last: u64, rounds: u32,
    pub percent: f64,
    /// Bytes in and out since the last update; None if that is not known.
    pub moved: Option<i64>,
}

impl Network {
    pub fn update(&mut self, secs: f64) {
        let mut index = self.index;
        if self.rounds % 16 == 0 {
            // Only looks in the local routing table; nothing is sent.
            if unsafe { GetBestInterface(0x0808_0808, &mut index) } != 0 { index = 0 }
        }
        self.rounds = self.rounds.wrapping_add(1);
        self.percent = 0.0;
        self.moved = None;
        let mut row: [u64; 169] = unsafe { zeroed() }; // MIB_IF_ROW2
        row[1] = index as u64;
        if index == 0 || unsafe { GetIfEntry2(row.as_mut_ptr().cast()) } != 0 { self.index = 0; return }
        let (speed, total) = (row[149].max(row[150]), row[151] + row[160]);
        if index == self.index {
            let moved = total.saturating_sub(self.last);
            self.moved = Some(moved as i64);
            if speed > 0 { self.percent = (moved as f64 * 8.0 / secs / speed as f64 * 100.0).min(100.0) }
        }
        (self.index, self.last) = (index, total);
    }
}

/// Real speed of the processor, including turbo.
pub struct Clock { rated_mhz: f64, buf: Vec<u64>, last: (f64, f64), pub ghz: f64 }

impl Clock {
    pub fn new() -> Self {
        let mut info = vec![0u32; 6 * 256]; // PROCESSOR_POWER_INFORMATION: [1] rated speed
        let ok = unsafe { CallNtPowerInformation(11, null(), 0, info.as_mut_ptr().cast(), info.len() as u32 * 4) } == 0;
        Clock { rated_mhz: if ok { info[1] as f64 } else { 0.0 }, buf: vec![0; 2048], last: (0.0, 0.0), ghz: 0.0 }
    }

    /// Windows counts how often each core ran at which percentage of its rated speed.
    /// The average of what was added since the last call is the current speed.
    pub fn update(&mut self) {
        let mut len = 0;
        let size = self.buf.len() * 8;
        let status = unsafe { NtQuerySystemInformation(100, self.buf.as_mut_ptr().cast(), size as u32, &mut len) };
        if status == 0xC000_0004u32 as i32 && len as usize > size && len < 1 << 20 {
            self.buf = vec![0; len as usize / 8 + 64]; // enough for the next round
        }
        if status != 0 { self.ghz = 0.0; return }
        let end = (len as usize).min(size);
        let base = self.buf.as_ptr().cast::<u8>();
        let u32_at = |o: usize| if o + 4 <= end { unsafe { base.add(o).cast::<u32>().read_unaligned() } } else { 0 };
        let (mut hits, mut sum) = (0.0, 0.0);
        for core in 0..u32_at(0) as usize {
            let at = u32_at(4 + core * 4) as usize;
            for state in 0..u32_at(at + 4) as usize {
                let o = at + 8 + state * 16;
                if o + 16 > end { break }
                let n = unsafe { base.add(o).cast::<u64>().read_unaligned() } as f64;
                hits += n;
                sum += n * (u32_at(o + 8) & 0xFF) as f64;
            }
        }
        let (dh, ds) = (hits - self.last.0, sum - self.last.1);
        if dh > 0.0 { self.ghz = self.rated_mhz / 1000.0 * ds / dh / 100.0 }
        self.last = (hits, sum);
    }
}

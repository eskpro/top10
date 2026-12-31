<p align="center">
  <img src="assets/icon.png" width="112" alt="Top10 icon">
</p>

<h1 align="center">Top10</h1>

<p align="center">
  A tiny native Windows process monitor.<br>
  Your ten heaviest programs, one row each. Everything else out of the way.
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011-1f6feb" alt="Windows 10 and 11">
  <img src="https://img.shields.io/badge/Rust-no%20dependencies-ff7a1a" alt="Rust, no dependencies">
  <img src="https://img.shields.io/badge/memory-2.5%20MB-2ea043" alt="2.5 MB of memory">
  <img src="https://img.shields.io/badge/license-MIT-8250df" alt="MIT license">
</p>

<p align="center">
  <img src="assets/screenshot.png" width="49%" alt="Top10 window with one row per program and columns for CPU, memory, disk, network and GPU">
  <img src="assets/screenshot-dark.png" width="49%" alt="The same window in dark mode">
  <br>
  <sub>Names and values in these pictures are sample data.</sub>
</p>

## Why Top10

A process list with 250 entries hides the answer to a simple question: *what is slowing my PC down?*

| Instead of | Top10 gives you |
|---|---|
| Hundreds of processes | Ten programs |
| A browser spread over 12 entries | One row, `Web Browser (12)` |
| Windows processes between your programs | One `Windows` row at the bottom |
| Memory rows that never add up to the total | `Other` and `Shared + system` rows that close the gap |
| An installer or a background service | One small exe that you start when you need it |

## Features

- **One row per program.** All processes of a program are added together, for example `Web Browser (12)`.
- **Top ten by any column.** Click CPU, Memory, Disk, Network or GPU to sort.
- **Windows in one row.** The 150 or so processes of Windows itself do not clutter the list.
- **Memory that adds up.** `Other` and `Shared + system` account for the rest, so the rows match the total.
- **Details above the percentages.** CPU clock including turbo, RAM and video memory used / total, disk throughput.
- **GPU temperature** next to the GPU label, if the graphics card reports it.
- **Dark mode.** Follows the app mode chosen in the Windows settings, also while Top10 is running.
- **Always on top.** One click keeps the window visible over your other windows.
- **End task.** Use the button, the right-click menu or the `Delete` key. It always asks first, and Windows' own row cannot be ended.
- **Open file location.** Right-click a program to see where it is stored.
- **Remembers** its place on the screen, the sorted column and "Always on top".
- **No administrator rights, no installer, no background service, no network access.**

## Light on resources

Both programs measured on the same PC (Windows 10, Ryzen 5 3600, 16 GB RAM, about 230 processes):

| | Top10 | Windows Task Manager |
|---|---|---|
| Private memory | **2.5 MB** | 25.9 MB |
| CPU | **about 0.05 %** | about 0.25 % |
| Refresh | every 2 seconds | every second (default) |

These numbers are from version 1.0.0. Version 1.1.0 needs the same: running side by side on a busier PC
(about 300 processes), both used 2.6 MB and 0.08 % CPU.

That is roughly **a tenth of the memory**. Part of the CPU difference comes from the slower refresh, and Task Manager
also does much more: graphs, services, startup apps and details of every process. Top10 does one thing.

How it stays small:

- One system call returns CPU, memory, disk and network counters for every process at once.
- Only cells whose value changed are drawn again.
- While minimized, nothing is measured or drawn.
- The whole program is a single exe of about 310 KB, written in Rust without any dependencies.

## Download

Get `Top10.exe` from the [Releases](../../releases) page and start it. There is nothing to install.

Top10 stores four numbers in the registry, under `HKEY_CURRENT_USER\Software\Top10`: the window position (two),
the sorted column and "Always on top". To remove Top10 completely, delete the exe and that key.

The exe is not code-signed, so Windows SmartScreen may warn you the first time. You can also build it yourself.

**Requirements:** 64-bit Windows 10 or 11. So far it has only been tested on Windows 10 (build 19045).

## Build

You need [Rust](https://rustup.rs) and the Visual Studio C++ build tools with the Windows SDK.

```powershell
cargo build --release
```

The result is `target\release\top10.exe`. There are no crate dependencies. If the build fails with an
"in use by another process" error, try a folder with a shorter path.

## How it works

| File | Purpose |
|---|---|
| `src/main.rs` | Window, drawing and input, using plain Win32 and GDI |
| `src/sampler.rs` | Reads all processes with one system call and adds them up per program |
| `src/devices.rs` | Graphics card, disks, network adapter and CPU clock |
| `src/theme.rs` | Light and dark colors |
| `src/settings.rs` | Remembers the window between runs |
| `src/win.rs` | Declarations of the Windows functions in use |

Programs are grouped by the product name stored in their exe.

## Limitations

- **Network per program is an estimate.** Windows books part of the traffic under "System" when no administrator
  rights are available. Top10 divides the exact total of the network adapter by what each program is known to have
  transferred. The percentage in the header is exact.
- **Some GPU use is shown under Windows** because Windows does not reveal which protected process caused it.
- **No CPU temperature.** Windows does not offer a reliable value without a driver and administrator rights.
- **"Always on top" does not cover games that run in exclusive full screen.**
- **The "End task" question stays light** in dark mode, because it is a standard Windows message.
- **Protected programs**, such as antivirus software, cannot be ended.
- Several readings come from Windows interfaces that are not officially documented, so a future Windows update could break them.

## License

[MIT](LICENSE)

<p align="center">
  <img src="assets/icon.png" width="112" alt="Top10 icon">
</p>

<h1 align="center">Top10</h1>

<p align="center">
  A tiny native Windows process monitor.<br>
  Your ten heaviest programs, one row each. Everything else out of the way.
</p>

<p align="center">
  <img src="assets/screenshot.png" alt="Top10 window with one row per program and columns for CPU, memory, disk, network and GPU">
  <br>
  <sub>Names and values in this picture are sample data.</sub>
</p>

## Why

A process list with 250 entries hides the answer to a simple question: *what is slowing my PC down?*
Top10 shows only the programs that matter, adds up their processes, and uses almost nothing itself.

## Features

- **One row per program.** All processes of a program are added together, for example `Web Browser (12)`.
- **Top ten by any column.** Click CPU, Memory, Disk, Network or GPU to sort.
- **Windows in one row.** The 150 or so processes of Windows itself do not clutter the list.
- **Memory that adds up.** `Other` and `Shared + system` account for the rest, so the rows match the total.
- **Details above the percentages.** CPU clock including turbo, RAM and video memory used / total, disk throughput.
- **End task.** Use the button, the right-click menu or the `Delete` key. It always asks first, and Windows' own row cannot be ended.
- **No administrator rights, no installer, no background service, no network access.**

## Cost

Measured on Windows 10 with a Ryzen 5 3600 and about 230 running processes:

| | Top10 |
|---|---|
| CPU | about 0.05 % |
| Private memory | about 3 MB |
| Exe size | about 310 KB |
| While minimized | nothing is measured or drawn |

It refreshes every two seconds and repaints only the cells that changed.

## Download

Get `Top10.exe` from the [Releases](../../releases) page and start it. There is nothing to install.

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
| `src/win.rs` | Declarations of the Windows functions in use |

Programs are grouped by the product name stored in their exe.

## Limitations

- **Network per program is an estimate.** Windows books part of the traffic under "System" when no administrator
  rights are available. Top10 divides the exact total of the network adapter by what each program is known to have
  transferred. The percentage in the header is exact.
- **Some GPU use is shown under Windows** because Windows does not reveal which protected process caused it.
- **Protected programs**, such as antivirus software, cannot be ended.
- Several readings come from Windows interfaces that are not officially documented, so a future Windows update could break them.

## License

[MIT](LICENSE)

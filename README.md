# mouse-batt

Ultralight native Windows system tray battery monitor for wireless ATK 8K mice, written in pure Rust using Win32 (`Shell_NotifyIconW`, GDI32) and `hidapi`.

![mouse-batt preview](assets/preview.png)

## Tested Hardware

- **Receiver:** ATK `8k dongle-L1` (`VID_373B:PID_1155`)
- **HID Interface:** Vendor interface `MI_03` (`Usage Page 0xFF05`, `Usage 0x0001`)
- **Protocol:** Read-only battery query (`Report ID 0x08`, `cmd 0x07`). Never opens the 8K mouse HID interface (`MI_01`) and never writes configuration or flash commands.
- **OS:** Windows 10 / 11 (x64)

## Features

- **Minimal resource usage:** Pure Win32 + GDI32 icon rendering (**~2 MB private RAM, 0 MB VRAM**, zero UI frameworks, 100% user-mode and anticheat-safe).
- **Dynamic tray icon (DPI-aware):**
  - Default Windows 11-style horizontal battery icon with proportional fill bar.
  - Color levels: white (`> 25%`), amber (`<= 25%`), red (`<= 15%`).
  - Right-click toggle to switch on the fly between **Battery icon** and **Numeric percentage** modes.
- **Sleep & disconnect resilience:** When the mouse sleeps (`resp[2] != 0x00`) or the dongle is unplugged, retains the last known percentage with a dimmed icon instead of flashing `0%`, and recovers automatically upon reconnect.
- **8K-polling safe:** Queries once every 90 seconds (opening and closing `MI_03` per read without holding a persistent handle), plus instant refresh on left-click or via the tray menu.
- **Low-battery notification:** Displays a single discreet Windows tray notification when battery drops below `15%` (resets once recharged above `15%`).

## Build & Run

Requires the Rust toolchain (`edition = "2024"`, MSVC target on Windows):

```powershell
cargo build --release
```

The standalone binary is emitted at `target\release\mouse-batt.exe` (~200–300 KB). Run it directly or add a shortcut to `shell:startup` to start automatically with Windows.

## License

MIT — see [LICENSE](LICENSE).

# M55 Control

Windows utility for the wired Corsair M55 RGB PRO (USB `1B1C:1B70`).
The first version reads the mouse's operating mode and DPI and monitors the
side buttons and DPI switch. It uses Windows HID and runs only on demand.

## Build and run

Use stable Rust with the Windows MSVC toolchain.

```powershell
cargo build --release --locked
.\target\release\m55-control.exe status
.\target\release\m55-control.exe watch
```

Mode 1 is hardware mode. Mode 2 is software mode. The monitor waits for
button reports from the mouse's vendor interface. Press Ctrl+C to exit.
The firmware may only expose these reports in software mode.

The status command sends property queries. Other software controlling the
mouse can issue queries at the same time. Run one status check at a time
and close other mouse software if the values look inconsistent.

## Scope

The current build only reads device state. DPI adjustment, logo and indicator
lighting, and support for using both sides at once are under development.
The utility does not inject input or interact with games.

Protocol reference and button mapping from
[ckb-next](https://github.com/ckb-next/ckb-next/tree/e22eaf2fba7f93764b4c6d4413bb83eeca75d10a/src/daemon)
(`bragi_proto.h`, `bragi_common.c`, `keymap.c`). Licensed under GPL-2.0-only.

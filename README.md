# M55 Control

Windows utility for the wired Corsair M55 RGB PRO (USB `1B1C:1B70`).
The utility reads the operating mode and DPI, monitors button reports and
previews sensitivity and lighting through Windows HID.

## Build and run

Use stable Rust with the Windows MSVC toolchain.

```powershell
cargo build --release --locked
.\target\release\m55-control.exe
.\target\release\m55-control.exe status
.\target\release\m55-control.exe monitor
.\target\release\m55-control.exe game
.\target\release\m55-control.exe watch
```

Double-click `m55-control.exe` to open **Device**. The utility starts in
**Dark** on a fresh install. Select **Light** or **Dark** in the top right
on either tab. The app remembers your choice in
`%LOCALAPPDATA%\M55 Control\theme.txt` independently of the mouse profile.
Changing themes sends no settings to the mouse.

## Software profile

Opening **Software** lets you edit five DPI stages, indicator colors and
the logo color without switching the mouse out of hardware mode. Enter RGB
colors as six hexadecimal digits. **Save profile** stores your settings in
`%LOCALAPPDATA%\M55 Control\profile.txt`. **Start** activates the current
fields and starts the eight-button monitor. The `monitor` command opens
this tab and starts monitoring immediately.

The monitor starts on the stage matching the current DPI, or the first stage
if there is no match. Press the DPI button to cycle through stages. Use
**Apply & save** to update the running profile. Choose **Stop**, switch to
**Device** or close the window to return to hardware mode.
If the mouse disconnects, the panel retries the connection and reapplies
the active stage and logo color when the same model becomes available.

Mode 1 is hardware mode. Mode 2 is software mode. The `watch` command waits
for button reports from the mouse's vendor interface. Press Ctrl+C to exit.
The firmware may only expose these reports in software mode.

The status command sends property queries. Other software controlling the
mouse can issue queries at the same time. Run one status check at a time
and close other mouse software if the values look inconsistent.

## Preview

Exit iCUE from the system tray and confirm that `status` reports mode 1.
The following command requests 1600 DPI, a red DPI indicator and a cyan logo.

```powershell
.\target\release\m55-control.exe preview 1600 FF0000 00FFFF
```

The preview uses software mode for ten seconds. Mouse clicks may be unavailable
during this interval. Let the command finish so it can restore hardware mode.
If the process is interrupted, unplug and reconnect the mouse. The command
accepts DPI values from 200 to 12400 and two six-digit RGB colors.

## DPI cycling

With iCUE closed, run a 30-second test with two to five stages. The first
color controls the logo. Each stage specifies the DPI and indicator color.
Press the DPI button to advance. The same click limitations as preview apply.

```powershell
.\target\release\m55-control.exe cycle 00FFFF 800=FF0000 1600=00FF00 3200=0000FF
```

## Device settings

Exit iCUE from the tray. Launch the app normally or use the `game` command
to open **Device**. It reads the current settings on launch. Choose 800 or
3000 DPI, or unlock the linked primary button and side pair.
The panel keeps the mouse in hardware mode. Check the stage shown in the
window before clicking a DPI button. Use the physical DPI button to switch
stages, then press **Refresh**. Use Alt+Tab if the game covers the window.

- On stages 1–3 the DPI buttons **overwrite the displayed stage** on the
  mouse. They set both axes and the indicator (800 DPI red, 3000 DPI green).
  To restore the original third stage on a factory-configured M55, select
  stage 3, refresh and click **3000 DPI**.
- On stages 4–5 the buttons only change live sensitivity. The stored stage
  and its indicator stay unchanged because the axis mapping is uncertain.

On the tested M55, stage 3 retained 800 DPI on both axes and a red indicator
after a USB power cycle with the app closed. Stages 1 and 2 have not been
power-cycle tested. This does not save the logo color or change the Windows
profile. Run `status` to compare live DPI with stage DPI on stages 1–3.

## Hardware brightness

On **Device**, drag the **Brightness** slider or enter a whole number from
0 to 100. Click **Apply** to write the value to the mouse.
The same setting controls the rear logo and the DPI indicator. **Refresh**
reads the mouse without changing it.

```powershell
.\target\release\m55-control.exe brightness 25
.\target\release\m55-control.exe status
.\target\release\m55-control.exe brightness 100
```

The utility skips unchanged writes and verifies the result. On the tested
M55 RGB PRO, 25% brightness survived a USB power cycle with the app closed.
No background process is required.

## Logo lighting

On **Software**, select **Start**, then **Pick** beside **Logo color**.
Choose a color and confirm with **OK** to preview it immediately. This
updates the lights without rewriting sensitivity. Select **Apply & save**
to reuse the color next time. **Stop**, **Device** and closing the window
restore the mouse's hardware lighting.

The rear logo and the DPI indicator use different controls. The monitor
applies the logo color in software mode. Saving the profile stores that color
on the PC. The hardware-mode panel does not save logo lighting to the mouse.
On the tested M55 RGB PRO (firmware 4.7.23), iCUE 5.54.46 showed DPI but no
logo effect editor in Device Memory Mode. A successful response to a live
lighting command alone does not confirm that an onboard effect was saved.

## Mouse buttons

The M55 uses a single hardware setting for the primary click and the active
side pair. Choose **Left** for left primary and left side buttons, or **Right**
for right primary and right side buttons. Windows may swap the logical clicks
separately. M55 Control leaves that system setting untouched.

The labels refer to the physical buttons. **Left** corresponds to iCUE's
left-handed mode switched **off**. In hardware mode, `status` reports the
primary button and active side pair read from the mouse. If iCUE is running
in the tray, exit it before checking or changing hardware settings.

The M55 reports all four side buttons separately on its second vendor HID
interface in software mode. The monitor displays these events. In a Windows
Raw Input comparison, both left side buttons appeared on the vendor interface
but did not produce standard mouse button events. Games such as CS2 may miss
these presses while the software monitor is running.

The side selection is locked by default. Choose **Unlock** on **Device**
to enable the **Left** and **Right** controls. **Lock** prevents accidental
changes. The app remembers this preference. Only choosing a side changes
handedness. The utility verifies the device response. Only one pair is
active in hardware mode.

With the panel and iCUE closed, the same control is available from the CLI.

```powershell
.\target\release\m55-control.exe side left
.\target\release\m55-control.exe side right
```

In a CS2 test after
closing the panel and restarting the game, the right rear button bound to
`Mouse4` and the right front button bound to `Mouse5`. This is consistent
with left-handed mode. In the factory right-handed mode the left side pair
is active. The right pair is disabled.

With iCUE and M55 Control closed, hold both right side buttons for five
seconds to select the left pair. Hold both left side buttons for five
seconds to select the right pair. Release them after the LEDs flash red
three times.
See the [Corsair quick start guide](https://assets.corsair.com/image/upload/corsairmedia/sys_master/productcontent/49_001824_revAA_AP_M55_RGB_PRO_QSG.pdf).
The utility does not inject input or interact with games.

Protocol reference and button mapping from
[ckb-next](https://github.com/ckb-next/ckb-next/tree/e22eaf2fba7f93764b4c6d4413bb83eeca75d10a/src/daemon)
(`bragi_proto.h`, `bragi_common.c`, `keymap.c`). Licensed under GPL-2.0-only.

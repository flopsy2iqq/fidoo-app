<p align="center"><img src="docs/banner.png" alt="Fidoo App"></p>

Fidoo App sets up CIDOO QK61 V1, QK61 V2 and QK75 keyboards in place of VIA. It is a single file: nothing to install, no JSON to look for. It runs on Windows and Linux.

[Русский](README.md)

## Download

| System | File |
| --- | --- |
| Windows 10 and 11 | [fidoo-app-windows-x64.exe](https://github.com/flopsy2iqq/fidoo-app/releases/latest/download/fidoo-app-windows-x64.exe) |
| Linux x86-64 | [fidoo-app-linux-x64](https://github.com/flopsy2iqq/fidoo-app/releases/latest/download/fidoo-app-linux-x64) |

The Windows file is not signed, so the system may warn about an unknown publisher on the first start. Checksums are next to the files in `SHA256SUMS.txt`.

No keyboard at hand? Any model can be opened as an example from the first screen.

## What it does

**Lighting.** 45 modes on the QK61 V2 and QK75, 38 on the QK61 V1. Each one has a live miniature, and brightness, speed and colour change on the keyboard right away. The QK61 V2 indicator and the QK61 V1 underglow have settings of their own.

![Lighting page](docs/light.en.png)

**Keys.** Click a key, then an action. Actions are sorted into groups and can be found by meaning: "louder", "screenshot". One key can do two jobs: Caps Lock can be Esc when tapped and Ctrl when held. Drag one key onto another to swap them.

![Keymap editor](docs/keys.en.png)

**Macros.** Text, shortcuts and pauses are put together from plain steps.

**Copies.** Save a keymap to a file, share it, or bring an old one back.

**Factory firmware.** For the QK61 V2 the app downloads it from CIDOO, checks its checksum and shows how to install it.

## Your keymap is safe

When a keyboard is connected, Fidoo only reads it, and on the first connection it also saves the keymap to a file. Edits collect in a draft, and nothing changes in the keyboard until you press "Write to the keyboard".

When writing, the app:

1. saves the current keymap to a file and checks that file, and stops if there is no copy;
2. writes only the keys that changed;
3. reads everything again and compares.

## Cable and dongle

Settings are changed over the cable: set the switch on the keyboard to cable mode. With the factory firmware the 2.4 GHz dongle carries key presses only, not settings or the battery level. Once the app has read the keyboard over the cable, you can prepare the keymap and lighting over the dongle too: the edits wait for the next connection.

The factory firmware also cannot colour single keys, show the battery level on the screen or change the sleep time from the computer. That takes a custom firmware, which is planned.

## Linux

```sh
chmod +x fidoo-app-linux-x64
./fidoo-app-linux-x64
```

To let the app open the keyboard without root, add a udev rule once and plug the keyboard in again:

```sh
printf 'KERNEL=="hidraw*", ATTRS{idVendor}=="36b0", TAG+="uaccess"\nKERNEL=="hidraw*", ATTRS{idVendor}=="28e9", ATTRS{idProduct}=="3008", TAG+="uaccess"\n' | sudo tee /etc/udev/rules.d/60-fidoo.rules && sudo udevadm control --reload
```

## Where files are kept

Copies and drafts are in `%APPDATA%\fidoo-app` on Windows and `~/.local/share/fidoo-app` on Linux. To carry everything with you, create a `fidoo-data` folder next to the program and it will use that.

## What has been tested

The models, keycodes and modes come from CIDOO's official VIA files. Reading, writing and copies are checked automatically against a keyboard made of memory. Testing on real keyboards is still going on: if something behaves oddly, tell us in [Issues](https://github.com/flopsy2iqq/fidoo-app/issues).

## Build it yourself

```sh
cargo build --release
```

Needs Rust 1.95 or newer. `cargo test` checks the app against a keyboard made of memory, no real one is needed. The design is described in [docs/DESIGN.md](docs/DESIGN.md).

## Support

The app is free. You can support its author, [flopsy2iqq](https://github.com/flopsy2iqq), on [Ko-fi](https://ko-fi.com/flopsy2iq).

## Licence

[MIT](LICENSE). The Onest font is under the [OFL 1.1](assets/fonts/OFL.txt). An independent project, not affiliated with CIDOO.

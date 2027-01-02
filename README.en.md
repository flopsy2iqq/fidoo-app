<p align="center"><img src="docs/banner.png" alt="Fidoo App"></p>

Fidoo App sets up CIDOO QK61 V1, QK61 V2 and QK75 keyboards in place of VIA. It is a single file: nothing to install, no JSON to look for. It runs on Windows and Linux.

[Website](https://flopsy2iqq.github.io/fidoo-app/en/) | [Русский](README.md)

## Download

| System | File |
| --- | --- |
| Windows 10 and 11 | [fidoo-app-windows-x64.exe](https://github.com/flopsy2iqq/fidoo-app/releases/latest/download/fidoo-app-windows-x64.exe) |
| Linux x86-64 | [fidoo-app-linux-x64](https://github.com/flopsy2iqq/fidoo-app/releases/latest/download/fidoo-app-linux-x64) |

The Windows file is not signed, so the system may warn about an unknown publisher on the first start. Checksums are next to the files in `SHA256SUMS.txt`.

No keyboard at hand? Any model can be opened as an example from the first screen.

## What it does

**Lighting.** 45 factory modes on the QK61 V2 and QK75, 38 on the QK61 V1. With the Fidoo firmware the QK61 V2 gets 56 more: northern lights, night city, snake, a ticker and others. Each one has a live miniature, and brightness, speed and colour change on the keyboard right away. The QK61 V2 indicator and the QK61 V1 underglow have settings of their own.

![Lighting page](docs/light.en.png)

**Games.** Snake, ping-pong, falling blocks, the chase and the highway can be played on the keys themselves: the keyboard is the field, and W, A, S and D steer. The games live in the Fidoo firmware, so they run without the app, over the cable, the dongle and Bluetooth. If nobody touches these keys, the mode plays by itself.

![Snake on the keys](docs/game.en.png)

**The equaliser** listens to what the computer plays and moves its bars to the music. The sound stays on the computer: the app neither records nor sends it. The keyboard cannot hear anything itself, so this needs the open app and a QK61 V2 with the Fidoo firmware on the cable. Over the dongle and with the factory firmware the bars follow the music only on the screen.

**Drawings.** Paint every key separately with a brush, a fill or a gradient. A drawing can breathe, twinkle, run in a wave or answer to key presses. A keyboard with the Fidoo firmware holds eight of them.

![Painting key by key](docs/drawing.en.png)

**Keys.** Click a key, then an action. Actions are sorted into groups and can be found by meaning: "louder", "screenshot". One key can do two jobs: Caps Lock can be Esc when tapped and Ctrl when held. Drag one key onto another to swap them.

![Keymap editor](docs/keys.en.png)

**Presets.** Lighting, keys, macros and sleep times are kept together under one name. A click puts a preset on, and so do Ctrl and its digit on every page. What was there before stays next to it on a card called "As it was".

![Page with presets](docs/presets.en.png)

**Macros.** Text, shortcuts and pauses are put together from plain steps.

**Sharing.** Layers and lighting can be passed on in a file: there is a "Share" link on the Keys, Lighting and Presets pages. You pick what goes into the file: the lighting, each layer on its own, macros, sleep times. Macros do not go along by themselves, because people keep passwords in them.

![Settings from a file](docs/share.en.png)

Drop a file from somebody else on the window of the app, or open it on the Presets page. You see what is in it and how many keys change, and only what you leave picked is taken. Your macros stay and theirs go to free places, and your settings from before wait on the card "As it was". A file fits the same model of keyboard, and both of you need version 0.1.9 or later.

**Copies.** Save a whole keymap, or bring an old one back.

**Firmware.** For the QK61 V2 the app downloads the Fidoo firmware or the factory's, checks its checksum, installs it and puts the keymap and lighting back.

![Installing the firmware](docs/install.en.png)

**Updates.** When there is a new version, an "Update" button lights up at the top. The app loads the file, compares its checksum, takes the place of the old one and starts again, and then offers the new firmware as well if there is one. It asks GitHub for the number of the latest version every six hours; the About page can switch this off.

## Your keymap is safe

When a keyboard is connected, Fidoo only reads it, and on the first connection it also saves the keymap to a file. Edits collect in a draft, and nothing changes in the keyboard until you press "Write to the keyboard".

When writing, the app:

1. saves the current keymap to a file and checks that file, and stops if there is no copy;
2. writes only the keys that changed;
3. reads everything again and compares.

## The Fidoo firmware

The factory firmware has its limits, so the QK61 V2 has one of ours:

| | Factory | Fidoo |
| --- | --- | --- |
| Light modes for the keys | 45 | 101 |
| Modes of the indicator | 5 | 27 |
| Drawings key by key | no | 8 |
| Settings over the 2.4 GHz dongle | no, cable only | yes |
| Battery level on the computer | no | in percent |
| Sleep time | fixed | from a minute to never |

**It is still a trial build:** so far it has run on three real QK61 V2. It leaves the keyboard's loader alone, so the factory firmware goes back in the same way. With Esc held down the loader opens even if the firmware does not start.

There are two factory versions to go back to:

- **0.0.6**, the newest one known. CIDOO has not published it: the file was read out of a keyboard that was sold with it, and it lies [apart from the app](https://github.com/flopsy2iqq/fidoo-app/releases/tag/qk61-v2-0.0.6).
- **0.0.2** of 7 November 2024, the only one CIDOO has published itself. The app takes it from CIDOO's site.

The Settings page shows which one you have. A factory firmware newer than 0.0.6, such as 0.0.7, cannot be brought back: the app does not have its file.

While a QK61 V2 has the factory firmware, the app begins with the installation of Fidoo, and the rest opens after it. It is one button, the same on Windows and on Linux:

1. The app downloads the file and checks it, then saves a copy of the keymap, macros and lighting.
2. You hold Esc on the keyboard. Its loader opens in no other way, so the app cannot do this for you. A keyboard with the Fidoo firmware restarts by itself. With the factory firmware you unplug the cable, press Esc and plug the cable in again while holding it.
3. The app writes the firmware and puts the keymap, macros, lighting, drawings and sleep times back.

Whoever goes back to the factory firmware later is not locked out: Fidoo can be installed again on the Settings page.

The source and the checks are described in [firmware](firmware/README.md). There is no such firmware for the QK75 and the QK61 V1 yet.

## Cable and dongle

With the factory firmware settings are changed over the cable only: set the switch on the keyboard to cable mode. The 2.4 GHz dongle carries nothing but key presses. Once the app has read the keyboard over the cable, you can prepare the keymap and lighting over the dongle too: the edits wait for the next connection.

With the Fidoo firmware of version 0.1.5 or later no cable is needed. The dongle passes no data of programs, so Fidoo talks to the keyboard with the lamps of Num, Caps and Scroll Lock, and the keyboard answers with codes of media keys that mean nothing to the system. This is slower than the cable: lighting changes in half a second, and the first reading of an unknown keyboard takes half a minute. After that the app reads only what has changed. If the keyboard is asleep, new lighting waits until you press any key on it.

## Linux

```sh
chmod +x fidoo-app-linux-x64
./fidoo-app-linux-x64
```

Linux keeps programs away from the keyboard and the dongle until a udev rule lets them in. The app notices this and shows a button, "Allow access": the system asks for your password, and everything works at once. This command does the same, and it is needed only once:

```sh
printf 'KERNEL=="hidraw*", ATTRS{idVendor}=="36b0", TAG+="uaccess"\nKERNEL=="hidraw*", ATTRS{idVendor}=="28e9", ATTRS{idProduct}=="3008", TAG+="uaccess"\n' | sudo tee /etc/udev/rules.d/60-fidoo.rules && sudo udevadm control --reload && sudo udevadm trigger --subsystem-match=hidraw
```

## Where files are kept

Copies and drafts are in `%APPDATA%\fidoo-app` on Windows and `~/.local/share/fidoo-app` on Linux. To carry everything with you, create a `fidoo-data` folder next to the program and it will use that.

The diary `log.txt` lies there too: what was plugged in, what the system has refused, how far an installation has got. If something does not work, attach it to your report. It holds no keys and no macros. The About page opens it.

## What has been tested

The models, keycodes and modes come from CIDOO's official VIA files. Reading, writing, copies and bringing the keymap back after flashing are checked automatically against a keyboard made of memory. Every build opens the Linux window on a virtual screen and compares it with a picture from this file. For the checks the Linux kernel itself makes a dongle and the drive of the loader: the app reads a whole keyboard through this dongle, and the firmware file reaches the drive complete. On a real QK61 V2, reading and writing the keymap, all modes of the keys and the indicator, replacing the factory firmware 0.0.6 with Fidoo and going back to it, and bringing the keymap, macros and lighting back from the copy have been tested. Drawings, lighting and the keymap survive a restart there. Over the dongle everything was read from it and compared with the copy, a key and a light were written, and it answered 200 questions out of 200. There was no real QK61 V1 or QK75 at hand: if something behaves oddly, tell us in [Issues](https://github.com/flopsy2iqq/fidoo-app/issues).

## Build it yourself

```sh
cargo build --release
```

Needs Rust 1.95 or newer and a C compiler. `cargo test` checks the app against a keyboard made of memory, no real one is needed. The design is described in [docs/DESIGN.md](docs/DESIGN.md).

## Support

The app is free. You can support its author, [flopsy2iqq](https://github.com/flopsy2iqq), on [Ko-fi](https://ko-fi.com/flopsy2iq) or [Patreon](https://www.patreon.com/c/flopsy2iq).

## Licence

[MIT](LICENSE), except for the firmware: the `firmware` folder is under the GPL 2.0 or later, and the finished firmware file under the GPL 3.0, because it contains ChibiOS. The Onest font is under the [OFL 1.1](assets/fonts/OFL.txt). An independent project, not affiliated with CIDOO.

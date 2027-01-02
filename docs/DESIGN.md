# Design

## Rules that must not be broken

1. Connecting a keyboard only reads it. The first keymap ever read is saved as a backup.
2. Every keymap or macro write starts with a backup file that is read back and compared. No backup, no write. Only a switch between presets makes do with an older copy, if that holds just the same keymap.
3. Only changed keys are written, then the whole keymap is read again and compared.
4. VIA's commands for keymap reset (`06`), EEPROM reset (`0A`), bootloader (`0B`) and macro reset (`10`) are not implemented at all. The Fidoo firmware has a command of its own that restarts the keyboard, so that the loader can open. It takes the word LOAD and the cable, and the app sends it only from the steps that come after a fresh copy.
5. Keycodes that erase the keyboard's memory are shown if a keymap has them, but never offered.
6. The app writes firmware only after a click, a file with the right checksum and a fresh copy of the keymap. It puts the file on one drive only: the one that belongs to the loader, which it knows by its USB id and its size. Until then the installer can be left at any moment.
7. A keyboard that comes back from the installer gets the copy from a minute before at once, and every key is compared afterwards. If the app was closed in between or the firmware was flashed by hand, the copy goes into the draft, and nothing is written before the answer. Lights, sleep times and the mode for Windows or the Mac come back at once in both cases.
8. A QK61 V2 with the factory's firmware opens nothing but the installation of Fidoo's. It opens everything once that has been in the keyboard, also after going back to the factory's, or once the user says that it is the first QK61, which may have the same USB id.
9. Putting a preset on is an answer already, so its keys are written without another question. What no preset holds is kept first, as the card "As it was".
10. A file from somebody else changes nothing before the user has seen what is in it and picked what to take. Its macros never replace the user's own, and its keys that erase the memory, or might, are left out. Macros go into a file only when the user asks for them, because there may be a password in them.

## Parts

| File | Job |
| --- | --- |
| `board.rs` | The three keyboards: keys, effects, limits, vendor keycodes |
| `keycodes.rs` | Keycodes as actions a person can read and search |
| `via.rs` | The VIA raw HID protocol over a `Transport` |
| `hid.rs` | Finding the keyboard or its dongle and opening it |
| `lamps.rs` | The `Transport` through the dongle: packets made of lock lamps and media codes |
| `demo.rs` | A keyboard made of memory, for the example mode and the tests |
| `worker.rs` | The only thread that talks to the keyboard |
| `draft.rs` | What the keyboard has and what the user wants, kept apart |
| `store.rs` | Backups, drafts, presets, settings |
| `log.rs` | The diary for reports from other computers |
| `preset.rs`, `ui/presets.rs` | Everything about a keyboard under one name |
| `ui/share.rs` | Parts of it in a file for others, and the window that opens such a file |
| `macros.rs` | Macro steps and their byte format |
| `effects.rs` | On-screen version of the light effects |
| `update.rs` | Looks for a newer release of the app and puts it in the place of the running one |
| `firmware.rs` | Download and check of the factory's firmware and of Fidoo's |
| `loader.rs` | Finds the drive of the loader on Windows and Linux and puts the file there |
| `access.rs` | The rule of udev that lets the app in on Linux |
| `engine.rs`, `light/` | The light engine, written in C, because the firmware runs the same code |
| `sound.rs`, `ui/live.rs` | The equaliser that hears the computer: its ear, and its part of the window |
| `drawing.rs`, `stage.rs` | Drawings, and what the keys on the screen show |
| `app.rs`, `ui/` | The window |

The window never waits for the keyboard. It sends an `Order` to the worker and gets an `Event` back. An order to write or to copy always gets an answer, also when there is nobody to do it.

A way to the keyboard that has failed once is never used again: the worker closes it and opens another one. Otherwise a keyboard that was unplugged for a moment would stay silent, because it looks the same to the system when it is back. Behind the dongle a keyboard calls only once when it connects. So the worker listens all the time, and it asks a keyboard that is known to answer every few seconds.

Light and drawings reach the keyboard as soon as they change. Keys and macros wait in the draft for the button. Behind the dongle the keyboard may be asleep: then the newest order of each kind waits until it answers again. The app never replaces or deletes a drawing here with one from the keyboard, it only fills empty places.

### Files for others

`Preset::only` makes a preset of the chosen parts. A layer that is not in it has no keys, and a missing light is `None`. `fidoo` stays as long as there are keys, because it tells how the firmware of the sender numbers them. `Draft::joined` brings such a part in: a macro keeps its number if that place is free, gets another one if not, and the keys follow it. The file has an envelope around the preset, so that versions before 0.1.9, which knew only whole presets, refuse it.

### Updates

`releases/latest` on GitHub leads to an address with the number of the newest version, so nothing but one request for a page goes out. After the click the app loads the file of its system next to itself, compares it with `SHA256SUMS.txt` of the release, and asks it for its version (`--version`), which shows that it starts here. Then the files change their names. Windows does not let go of a running program, so the old file is called `.old` until the next start. Only builds that know the checksum of their firmware, that is those of a release, look for updates. `.github/update.sh` lets a real build replace itself, on Windows and on Linux.

### Games

The rules of the games are in `light/games.c`, so they run in the keyboard without the app. `light_press` hears of every key that goes down and finds W, A, S and D by their places, whatever the keymap says. The keys go on typing. Nine seconds after the last of them the game steers itself again, as it did all the time before.

### The equaliser

The keyboard cannot hear the computer, so the app computes every frame of the equaliser. The window shows it, and over the cable the worker sends it to a keyboard with the Fidoo firmware as a drawing in a borrowed place, only the parts that have changed. Nothing of this may wear out the flash memory of the keyboard. It saves a drawing when it is told to (`09`), so orders to save wait until the place is given back. A frame has the unused bits of its painted keys set. So the app knows it from a drawing of the user, and removes it at the next connection if a crash or a pulled cable has left it there. `<keyboard>-live.json` remembers what was in its place before.

The equaliser listens on a thread of its own: through the loopback of WASAPI on Windows, through `parec` or `pw-record` on Linux. `.github/sound.sh` checks both ways on Linux with a tone.

`firmware/` has a [description of its own](../firmware/README.md), and [PROTOCOL.md](PROTOCOL.md) tells how the app talks to it.

## Look

The interface is grey, with one white key in it. White marks what is chosen or matters most: the selected key, the active option, the main button. The only colours on the screen are those of the backlight. Legends sit in the corner of a key, as on the logo. Buttons are keys too: they sink when pressed.

## Website

`site/build.py` puts the pages in `site/pages` together with the pictures from `docs/`, and `.github/workflows/pages.yml` publishes them after every change on `main`. The keyboard on the home page plays frames of the real light engine: `cargo test the_site_gets_its_lights -- --ignored` writes them to `site/lights.png`.

## Keyboards

| | QK61 V1 | QK61 V2 | QK75 |
| --- | --- | --- | --- |
| USB id | `28E9:3008` | `36B0:3035` | `36B0:30CC` |
| Matrix | 5 × 14 | 6 × 16 | 6 × 16 |
| Effects, with "off" | 39 | 46 | 46 |
| Second light | underglow, 15 modes with "off" | indicator of three lights, 6 modes with "off" | none |

The settings interface has HID usage page `FF60`, usage `61`, and 32-byte reports.

The brightness of the keys goes from 0 to 255 on all of them. The firmware brings it down to its own limit, 200 on the QK61 V2. CIDOO's files for VIA stop at 160 or 200 and so never reach full brightness. The indicator of the QK61 V2 takes its brightness as it is, up to 200.

The QK61 V2 exists with at least two firmware generations that share one USB id. Their vendor keycodes are numbered differently. The version in the USB descriptor tells which one it is: 0.0.2 belongs to the older one, 0.0.6 to the newer. For the versions between them the app looks for keys of the Fn layers that are still where the factory has put them. If there are none, the user picks it. The older one is the default because in it the number of "secondary sleep" is a memory reset.

## The 2.4 GHz dongle

`36B0:3002` has the same settings interface as the keyboard, but with the factory firmware of the QK61 V2 it never answers on it: seven read commands were each sent six times to an awake keyboard, with no reply. The lock lamps do travel from the computer to the keyboard. Lighting one every ten seconds does not keep the keyboard awake: it went to sleep after about four minutes.

The wireless module does not pass such packets on, whatever the firmware does. But the lamps of the locks reach the keyboard, and its media keys reach the computer, so the Fidoo firmware and `lamps.rs` talk with these. [PROTOCOL.md](PROTOCOL.md#through-the-dongle) describes how.

This way is slow: a small question takes half a second, and reading everything takes half a minute. So behind the dongle the app keeps what it knows, asks only for digests, and reads what has changed. The lamps of a keyboard that does not understand them flicker at a question, so after three questions the app leaves it alone until it calls by itself.

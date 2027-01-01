# Fidoo firmware

A replacement for the factory firmware of the CIDOO QK61 V2. It is the [open QMK port](https://github.com/aliveoutside/qmk_firmware) for this keyboard plus one file, [`qk61/fidoo.c`](qk61/fidoo.c), and the light engine from [`light/`](../light). It adds:

- 56 light modes for the keys and 22 for the indicator, next to the 45 and 5 of the factory;
- games on the keys: W, A, S and D steer the snake, ping-pong, the falling blocks, the chase and the highway;
- eight drawings, painted key by key, with eight kinds of motion;
- all settings through the 2.4 GHz dongle, without a cable. The dongle passes no data, so [they travel in the lamps of the locks and in media keys](../docs/PROTOCOL.md#through-the-dongle);
- the battery level in percent;
- times of your own after which the lights go out and the keyboard falls asleep, or never does.

**This is a trial build.** It passes every check below, but so far it has run on three real keyboards only.

It is only for the QK61 **V2**. Other models have other wiring.

## Installing it and going back

Fidoo App does both, the first time on its start screen and later on its Settings page: it fetches the right file, compares its checksum, saves a copy of the keymap and shows the steps. By hand:

1. Save the keymap to a file. Flashing may erase it.
2. Unplug the cable and set the switch on the keyboard to cable mode.
3. Hold Esc and plug the cable in. A drive appears.
4. Copy the firmware file to that drive. The keyboard restarts by itself.

The loader that shows this drive is not part of the firmware and stays as it is, so the factory's file goes in the same way.

The loader looks at Esc itself before it starts the firmware. So it opens even if the firmware is broken. A restart from the app with Esc held down opens it as well, without touching the cable.

There are two versions of the factory's firmware to go back to:

- 0.0.6 is the newest one known. CIDOO has not published it. The file was read out of a keyboard that was sold with it, through the drive of its loader, and lies in [a release of its own](https://github.com/flopsy2iqq/fidoo-app/releases/tag/qk61-v2-0.0.6).
- 0.0.2, V0102 in its own words, is the only one CIDOO has published. The app takes it from CIDOO's site.

## How it is checked

A change reaches a real keyboard only after all of this:

- `test/run.sh` builds `fidoo.c` for the computer, against stand-ins for the chip, the flash memory, the wireless module and QMK. The test talks to it as the app does, over the cable and over the dongle, restarts it, cuts the power at every step of saving, and throws thousands of random packets and key presses at it. It runs with the address and undefined behaviour sanitizers.
- `qk61/apply.py` patches the port. Every change names the text it replaces, so another version of the port stops the build.
- `qk61/check.py` looks at the finished file: size, vectors, USB numbers, free memory, and that nothing pulls in `malloc`, `printf` or floating point.
- `stack.py` adds up the deepest use of the stack from the disassembly.
- The pins, the matrix, the positions of the lights, the numbers of the effects and the place of the keymap were compared with the factory's firmware V0102 and are the same.

## Building it

[`.github/workflows/firmware.yml`](../.github/workflows/firmware.yml) is the whole recipe: a container with a pinned digest, the port at a pinned commit, the patch, the build and the checks. In the source archive of a release the patch is already applied, so this is enough:

```sh
docker run --rm -v "$PWD:/qmk" -w /qmk ghcr.io/qmk/qmk_cli@sha256:2dc05fc9f32efebd6b05c2b8676ee548358bc7e151e9dbf4dac6b6eed4513b07 \
  make -r -R -f builddefs/build_keyboard.mk KEYBOARD=qk61 KEYMAP=default QMK_BIN=qmk SKIP_GIT=yes SKIP_VERSION=yes LTO_ENABLE=yes
```

## Memory

The chip has 128 KB of flash memory. Addresses count from its start.

| From | What |
| --- | --- |
| `0x00000` | The loader. A byte of the firmware file ends up on its drive `0x5800` below its address in the memory |
| `0x08000` | The firmware, 77,824 bytes at most |
| `0x1B000` | Drawings: four pages of 512 bytes with two drawings each, and one page to spare |
| `0x1BA00` | Settings: two pages with a ring of records of 64 bytes |
| `0x1BE00` | Private data of the port |
| `0x1C000` | Keymap and macros: two halves of 8 KB, written in turn |

A record or a page of drawings is valid only with its last byte and its checksum, and the old one stays until the new one is complete. So a power cut costs the last change at most.

When Windows puts files of its own on the loader's drive, they end up behind the firmware. So whatever is neither a whole record nor a whole page of drawings is erased as soon as its place is needed.

The keymap of the factory's firmware is taken over if it is still there. On the one keyboard tried so far it was gone after flashing, on the way back to 0.0.6 as well, and the app brought it back from its copy.

## Licence

`firmware/` is under GPL-2.0-or-later, like QMK. The finished file also contains ChibiOS, so as a whole it is under GPL-3.0. Releases carry its complete source as `fidoo-firmware-qk61-v2-source.tar.gz`.

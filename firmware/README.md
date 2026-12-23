# Fidoo firmware

A replacement for the factory firmware of the CIDOO QK61 V2. It is the [open QMK port](https://github.com/aliveoutside/qmk_firmware) for this keyboard plus one file, [`qk61/fidoo.c`](qk61/fidoo.c), and the light engine from [`light/`](../light). It adds:

- 56 light modes for the keys and 22 for the indicator, next to the 45 and 5 of the factory;
- eight drawings, painted key by key, with eight kinds of motion;
- all settings through the 2.4 GHz dongle, without a cable;
- the battery level in percent;
- times of your own after which the lights go out and the keyboard falls asleep, or never does.

**This is a trial build.** It passes every check below, but nobody has run it on a real keyboard yet.

It is only for the QK61 **V2**. Other models have other wiring.

## Installing it and going back

Fidoo App does both on its Keyboard page: it fetches the right file, compares its checksum, saves a copy of the keymap and shows the steps. By hand:

1. Save the keymap to a file. With the factory firmware step 3 erases it.
2. Unplug the cable and set the switch on the keyboard to cable mode.
3. Hold Esc and plug the cable in. A drive appears.
4. Copy the firmware file to that drive. The keyboard restarts by itself.

The loader that shows this drive is not part of the firmware and stays as it is, so the factory's file goes in the same way.

Esc works as long as the firmware runs, because the firmware looks at it and starts the loader. If the keyboard is dead after flashing, the reset button on the back of the circuit board opens the loader. The description of the open port names this button; for it the case has to come off.

The factory's file is version 0.0.2 of its firmware, V0102 in its own words. Keyboards are sold with newer ones, 0.0.6 has been seen, but CIDOO has not published them. So the way back may lead to an older firmware than the one the keyboard came with.

## How it is checked

There is no keyboard in the loop, so everything else is:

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
| `0x00000` | The loader. It takes files of up to about 82 KB; larger ones do not start |
| `0x02000` | The firmware |
| `0x1AA00` | Eight drawings, a page of 512 bytes each |
| `0x1BA00` | Settings: a ring of 16 records of 64 bytes |
| `0x1BE00` | Memory of the port: private data, then the keymap and macros from `0x1C000` |

A record or a drawing is valid only with its last byte and its checksum, and the previous record stays until the new one is complete. So a power cut costs the last change at most. If the two areas of Fidoo hold anything else, nothing is ever written there: the keyboard works, but forgets its Fidoo settings without power.

The keymap of the factory's firmware is taken over as it is.

## Licence

`firmware/` is under GPL-2.0-or-later, like QMK. The finished file also contains ChibiOS, so as a whole it is under GPL-3.0. Releases carry its complete source as `fidoo-firmware-qk61-v2-source.tar.gz`.

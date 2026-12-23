# The Fidoo channel

The Fidoo firmware answers every command of VIA and adds a channel of its own, `46`, to VIA's custom channels. It works over the cable and, byte for byte the same, through the 2.4 GHz dongle. Numbers in this document are hexadecimal in `code`, decimal elsewhere.

A packet has 32 bytes and goes through the HID interface with usage page `FF60` and usage `61`. The keyboard answers with the same packet, filled in. If it refuses one, the first byte of the answer is `FF`.

| Request | Meaning |
| --- | --- |
| `08 46 id …` | Read a value |
| `07 46 id …` | Change a value. It works at once |
| `09 46` | Save all changed values. Without it they are gone after a restart |

Values start at byte 3. Numbers of two or three bytes start with the lowest one.

| id | Value | Bytes from byte 3 |
| --- | --- | --- |
| `01` | What the firmware is, read only | version of this protocol (1), keyboard (1 is the QK61 V2, 2 the QK75), number of modes, of indicator modes, of motions, of places for drawings, year after 2000, month, day; then for a look inside: start of the program / 4096, whether settings can be saved, size of the program (3 bytes), requests in a row that the wireless module did not understand |
| `02` | State, read only | battery 0–100, charging 0 or 1, link (0 cable, 1 dongle, 2–4 Bluetooth), a bit for every place with a drawing, both times of `03`, and the value of `08` |
| `03` | Times without a key press | minutes until the lights go out, minutes until the keyboard sleeps. 0 is never |
| `04` | Text for the ticker and Morse modes, up to 32 characters | offset, count (27 at most), characters. A character is its place in the table in `light/text.c` |
| `05` | Colours of the "own" indicator mode | three times red, green, blue, from top to bottom |
| `06` | A part of a drawing | place 0–7, offset (2 bytes), count (25 at most), bytes. Reading an empty place gives count 0. Writing with count 0 throws the drawing away |
| `07` | Restart, write only | `4C 4F 41 44`, the word LOAD. Works only over the cable. The keyboard saves its drawings and the settings of this channel and restarts. The indicator and the layer at the bottom belong to the factory's part of the program, which saves them three seconds after a change, so wait that long before the restart. The loader starts first and looks at the Esc key: if it is down, the keyboard stays there and shows up as a drive |
| `08` | The layer at the bottom, write only | 0 for the one of Windows, 1 for the one of the Mac. The factory's keymap has two keys for it on the Fn layers. It is saved after three seconds |

## Drawings

A drawing of the QK61 has 196 bytes:

| Bytes | Meaning |
| --- | --- |
| 1 | Motion, a place in `LIGHT_MOTIONS` |
| 1 | Mode under the drawing, a place in `LIGHT_MODES`, or `FF` for the dark |
| 11 | A bit for every key that is painted, the lowest bit first |
| 3 × 61 | Red, green and blue of every key, from left to right and from top to bottom |

## Numbers of effects

The effect of the keys (channel 3, value 2) and of the indicator (channel 2, value 2) keep the factory's numbers and get new ones on top:

| Number | Keys | Indicator |
| --- | --- | --- |
| from 0 | off and the factory's effects | the same |
| 100 + n | mode n in `LIGHT_MODES` | mode n in `LIGHT_LAMP_MODES` |
| 200 + n | drawing in place n | |

## Through the dongle

The dongle `36B0:3002` has the same HID interface. It hands packets to the keyboard's wireless module, which says in every status frame whether it holds any (byte `13` of the frame is `BB`). The keyboard then fetches them with command `19` and sends answers with command `18`.

- Send the next request only after the answer to the last one. On the simulated keyboard the first answer takes about 180 ms, because the module gives its status only now and then, and a whole drawing about 240 ms.
- A keyboard that sleeps does not answer. Any key wakes it.
- The dongle does not say whether the keyboard is there. Ask for `01`.
- With the factory's firmware nothing answers.

# The Fidoo channel

The Fidoo firmware answers every command of VIA and adds a channel of its own, `46`, to VIA's custom channels. Over the cable the packets travel as they are. Through the 2.4 GHz dongle the same packets take [another way](#through-the-dongle). Numbers in this document are hexadecimal in `code`, decimal elsewhere.

A packet has 32 bytes and goes through the HID interface with usage page `FF60` and usage `61`. The keyboard answers with the same packet, filled in. If it refuses one, the first byte of the answer is `FF`.

| Request | Meaning |
| --- | --- |
| `08 46 id …` | Read a value |
| `07 46 id …` | Change a value. It works at once |
| `09 46` | Save all changed values. Without it they are gone after a restart |

Values start at byte 3. Numbers of two or three bytes start with the lowest one.

| id | Value | Bytes from byte 3 |
| --- | --- | --- |
| `01` | What the firmware is, read only | version of this protocol (2, before Fidoo App 0.1.5 it was 1), keyboard (1 is the QK61 V2, 2 the QK75), number of modes, of indicator modes, of motions, of places for drawings, year after 2000, month, day; then for a look inside: start of the program / 4096, whether settings can be saved, size of the program (3 bytes) |
| `02` | State, read only | battery 0–100, charging 0 or 1, link (0 cable, 1 dongle, 2–4 Bluetooth), a bit for every place with a drawing, both times of `03`, and the value of `08` |
| `03` | Times without a key press | minutes until the lights go out, minutes until the keyboard sleeps. 0 is never |
| `04` | Text for the ticker and Morse modes, up to 32 characters | offset, count (27 at most), characters. A character is its place in the table in `light/text.c` |
| `05` | Colours of the "own" indicator mode | three times red, green, blue, from top to bottom |
| `06` | A part of a drawing | place 0–7, offset (2 bytes), count (25 at most), bytes. Reading an empty place gives count 0. Writing with count 0 throws the drawing away |
| `07` | Restart, write only | `4C 4F 41 44`, the word LOAD. Works only over the cable. The keyboard saves its drawings and the settings of this channel and restarts. The indicator and the layer at the bottom belong to the factory's part of the program, which saves them three seconds after a change, so wait that long before the restart. The loader starts first and looks at the Esc key: if it is down, the keyboard stays there and shows up as a drive |
| `08` | The layer at the bottom, write only | 0 for the one of Windows, 1 for the one of the Mac. The factory's keymap has two keys for it on the Fn layers. It is saved after three seconds |
| `09` | Digests, read only, since version 2 | FNV-1a with 32 bits of the keymap as VIA reads it, of all macros, and of all drawings one after another, 4 bytes each; then brightness, effect, speed, hue and saturation of the keys and the same of the indicator. Whoever knows the content already sees here whether it has changed |

## Drawings

A drawing of the QK61 has 196 bytes:

| Bytes | Meaning |
| --- | --- |
| 1 | Motion, a place in `LIGHT_MOTIONS` |
| 1 | Mode under the drawing, a place in `LIGHT_MODES`, or `FF` for the dark |
| 11 | A bit for every key that is painted, the lowest bit first. The app sets the last four bits, which belong to no key, in the frames of a light that it plays itself |
| 3 × 61 | Red, green and blue of every key, from left to right and from top to bottom |

## Numbers of effects

The effect of the keys (channel 3, value 2) and of the indicator (channel 2, value 2) keep the factory's numbers and get new ones on top:

| Number | Keys | Indicator |
| --- | --- | --- |
| from 0 | off and the factory's effects | the same |
| 100 + n | mode n in `LIGHT_MODES` | mode n in `LIGHT_LAMP_MODES` |
| 200 + n | drawing in place n | |

## Through the dongle

The dongle `36B0:3002` has an interface with usage page `FF60` too, but nothing that is sent there reaches the keyboard: its wireless module does not pass it on, and nothing the keyboard gives the module as an answer comes out of the dongle. This was measured on a real QK61 V2 with more than a thousand attempts in each direction.

Two things do get through: the lamps of the three locks on the way to the keyboard, and media keys on the way back. So the packets travel in them. The firmware has done so since version 2 of this protocol.

"Lamps" means the state of the lamps that the computer sends, not the LEDs themselves: the firmware takes this state from the wireless module and reads the message in its changes. The LEDs do not flicker during a talk, and the locks of the computer stay as they are.

### To the keyboard

Num Lock is bit 0 of the lamps, Caps Lock bit 1 and Scroll Lock bit 2. Only changes count. Three lamps can change in seven ways, so every change is a digit from 0 to 6: the lamps that change, as a number, minus one. The eighth way would be no change at all, and there is no clock that would let the keyboard notice it.

1. A change of all three lamps at once begins a message. A keyboard at rest looks at the lamps every 120 ms, during a talk every 4 ms.
2. The message is the length of the packet without the zeros at its end, these bytes, and a checksum over both. It is filled up with a zero to an even number of bytes.
3. Every two bytes, the first one being the higher, are a number that is sent as six digits with the base seven, the highest first.

The checksum starts with `5A`. For every byte it is rotated to the left by one bit and then combined with the byte by exclusive or.

The keyboard repeats every change with the media code `0110` + lamps, and adds `08` if the change belongs to a message. The next change follows only after the right code. On the real keyboard the code comes after 24 ms, now and then after 36 ms, and the dongle loses about one change in two hundred. So lamps without an answer are shown again after 60 ms: showing the same lamps twice is not a change and does no harm. Another code means that somebody has pressed a lock meanwhile, and then the message starts again.

### From the keyboard

The answer has the length of what follows, the place where it begins in the packet, the bytes themselves and a checksum over all of it. Only the part that is not the same as in the request travels.

Its bits go out in groups of five, the highest first, and the last group is filled up with zeros. A group is the media code `0110` + group, plus `20` in the first, third, fifth code and so on. So two codes in a row are never the same, and a missing one is noticed. At the end comes the code 0, as when a key is released.

The 64 codes from `0110` on are free in the tables of USB, so they do nothing in any system.

### Rules

- Without a change for 200 ms in the middle of a message the keyboard forgets it. After a second without any traffic the talk is over. During a talk the keyboard shows the lamps as they were before it.
- A keyboard that has just connected or woken up sends the code `014F` by itself: it can be asked now. One that sleeps does not answer.
- With the factory's firmware and with version 1 of this protocol nothing answers, and the lamps of the keyboard flicker.
- After a failure show the lamps of the locks and wait until the keyboard has said nothing for 260 ms. Otherwise a new message may end up inside the old one.
- On the real keyboard a small question takes half a second, and reading everything takes half a minute.

### Example

The request `08 46 03` asks for the times until the lights go out and the keyboard sleeps. Num Lock is on, so the lamps are 1. The message is `03 08 46 03 12 00`, and the lamps become, one after another:

`6, 7, 6, 5, 7, 1, 6, 4, 5, 1, 3, 5, 1, 0, 2, 5, 1, 0, 3`

The answer is 44 and 45 minutes from byte 3 on: `02 03 2C 2D` and the checksum `CC`. The codes without `0110` are, in decimal:

`32, 8, 33, 18, 56, 11, 46, 12`

The tests of the app and of the firmware use this example as well.

### Setting the lamps

- **Windows** opens keyboards for itself only, but its driver sets the lamps for anybody: open the keyboard interface without any access rights and send `IOCTL_KEYBOARD_SET_INDICATORS`. The state of the locks does not change by this.
- **Linux** takes an output report through `hidraw`. Its number comes from the descriptor of the interface: the keyboard on interface 0 has reports without numbers, and the one on interface 2 has number 6.

The dongle shows up as two keyboards. The system lights the lamps of both, so the app does the same.

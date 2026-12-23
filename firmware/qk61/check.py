#!/usr/bin/env python3
"""Looks at a finished firmware before anybody flashes it.

usage: check.py <image.bin> <image.elf>

SPDX-License-Identifier: GPL-2.0-or-later
"""
import re
import struct
import subprocess
import sys

# The program begins behind the loader, at 0x8000 of the flash memory, and the drawings at 0x1B000, see fidoo.c.
GREATEST = 0x1B000 - 0x8000
RAM = 0x20000000, 0x20004000
FREE_RAM = 1024


def run(tool: str, *args: str) -> str:
    return subprocess.run([f"arm-none-eabi-{tool}", *args], capture_output=True, text=True, check=True).stdout


def main() -> None:
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    image, elf = open(sys.argv[1], "rb").read(), sys.argv[2]
    faults = []

    def expect(right: bool, what: str) -> None:
        print(("ok     " if right else "WRONG  ") + what)
        if not right:
            faults.append(what)

    symbols = {}
    sizes = []
    for line in run("nm", "-S", elf).splitlines():
        part = line.split()
        if len(part) >= 3:
            symbols[part[-1]] = int(part[0], 16)
        if len(part) == 4:
            sizes.append((int(part[1], 16), part[3], part[2]))

    expect(len(image) <= GREATEST, f"{len(image)} bytes, at most {GREATEST}")

    words = struct.unpack("<48I", image[: 48 * 4])
    expect(RAM[0] < words[0] <= RAM[1] and words[0] % 8 == 0, f"the stack starts at {words[0]:#x}")
    expect(words[1] & 1 and words[1] < len(image), f"the program starts at {words[1]:#x}")
    # The handlers of the wireless module and of the clock. With link-time optimisation they can get lost.
    for name in ("Vector5C", "Vector78"):
        there, right = words[int(name[6:], 16) // 4] & ~1, symbols.get(name, 1) & ~1
        expect(there == right and there != symbols.get("_unhandled_exception"), f"{name} is at {there:#x}")

    expect(b"\xb0\x36\x35\x30" in image, "the USB numbers are 36B0:3035")

    heap = re.search(r"\.heap\s+([0-9a-f]+)", run("objdump", "-h", elf))
    free = int(heap.group(1), 16) if heap else 0
    expect(free >= FREE_RAM, f"{free} bytes of RAM are free, at least {FREE_RAM}")

    for name in ("malloc", "printf_", "__aeabi_dadd", "__aeabi_dmul", "__aeabi_ddiv", "__aeabi_fdiv", "__aeabi_uldivmod", "rand"):
        expect(name not in symbols, f"no {name}")

    print("\nThe largest parts:")
    for size, name, kind in sorted(sizes, reverse=True)[:40]:
        print(f"{size:7} {kind} {name}")
    if faults:
        sys.exit(1)


if __name__ == "__main__":
    main()

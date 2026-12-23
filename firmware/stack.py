#!/usr/bin/env python3
"""Estimates how much stack a firmware needs in the worst case.

usage: stack.py <image.elf>

Adds up what every function puts on the stack along the longest chain of calls. A call through a pointer can lead
to every function whose address is stored in a table or loaded by the function that calls.

SPDX-License-Identifier: GPL-2.0-or-later
"""
import collections
import re
import struct
import subprocess
import sys

# An interrupt puts eight words on the stack of the main program, a change of the thread ten more.
THREAD = 0x800 - 18 * 4
INTERRUPTS = 0x400


def run(tool: str, *args: str) -> str:
    return subprocess.run([f"arm-none-eabi-{tool}", *args], capture_output=True, text=True, check=True).stdout


def registers(text: str) -> int:
    count = 0
    for part in text.strip("{} ").split(","):
        first, _, last = part.strip().partition("-")
        count += int(last[1:]) - int(first[1:]) + 1 if last else 1
    return count


class Function:
    def __init__(self, name: str) -> None:
        self.name, self.frame, self.pointers, self.odd = name, 0, 0, False
        self.calls, self.words = set(), set()


def functions(elf: str) -> dict:
    found, here, words, loads = {}, None, {}, []
    for line in run("objdump", "-d", "-z", elf).splitlines():
        if m := re.match(r"([0-9a-f]+) <(.+)>:$", line):
            here = found.setdefault(m[2], Function(m[2]))
            continue
        m = re.match(r"\s+([0-9a-f]+):\t[0-9a-f ]+\t(\S+)\s*(.*)", line)
        if not m or not here:
            continue
        place, what, rest = int(m[1], 16), m[2], m[3]
        if what == ".word":
            words[place] = int(rest.split()[0], 16)
        elif what == "push":
            here.frame += 4 * registers(rest)
        elif what == "sub" and rest.startswith("sp, #"):
            here.frame += int(rest[5:].split()[0].rstrip(";"))
        elif what == "add" and re.match(r"sp, r\d", rest):
            here.odd = True
        elif what in ("blx", "bx") and re.match(r"r\d", rest):
            here.pointers += 1
        elif what.startswith("b") and (t := re.search(r"<([^+>]+)>$", rest)) and t[1] != here.name:
            here.calls.add(t[1])
        if what == "ldr" and (t := re.search(r"\(([0-9a-f]+) <", rest)):
            loads.append((here, int(t[1], 16)))
    for f, place in loads:
        f.words.add(words.get(place, 0))
    return found


def main() -> None:
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    elf = sys.argv[1]
    code = functions(elf)

    addresses, tables = {}, []
    for line in run("nm", "-S", elf).splitlines():
        part = line.split()
        if len(part) == 4 and part[2] in "tTwW" and part[3] in code:
            addresses.setdefault(int(part[0], 16) & ~1 | 1, part[3])
        elif len(part) == 4 and part[2] in "rRdD":
            tables.append((int(part[0], 16), int(part[1], 16), part[3]))

    # Which functions stand in which table?
    stored = collections.defaultdict(set)
    for line in run("objdump", "-h", elf).splitlines():
        part = line.split()
        if len(part) >= 7 and part[0].isdigit() and part[1] in (".text", ".rodata", ".data"):
            size, start, offset = int(part[2], 16), int(part[3], 16), int(part[5], 16)
            raw = open(elf, "rb").read()[offset : offset + size]
            for at in range(0, size - 3, 4):
                name = addresses.get(struct.unpack_from("<I", raw, at)[0])
                if name:
                    for first, length, table in tables:
                        if first <= start + at < first + length:
                            stored[table].add(name)

    print("Functions in tables:")
    for table, names in sorted(stored.items()):
        print(f"  {table}: {', '.join(sorted(names))}")
    print("\nCalls through pointers:")
    for f in sorted(code.values(), key=lambda f: f.name):
        own = sorted(addresses[w] for w in f.words if w in addresses)
        if f.pointers or f.odd:
            print(f"  {f.name}: {f.pointers} calls, knows {', '.join(own) or 'nothing'}{', moves the stack itself' if f.odd else ''}")

    everywhere = {name for names in stored.values() for name in names}
    memory = {}

    def depth(name: str, above: tuple, jumps: int):
        """The most bytes from here on, and the way that leads there."""
        if name in above:
            return 0, (f"{name} again",)
        key = name, jumps
        if key in memory:
            return memory[key]
        f, best = code.get(name), (0, ())
        if not f:
            return 0, ()
        next_ones = {(c, jumps) for c in f.calls}
        if f.pointers and jumps:
            next_ones |= {(c, jumps - 1) for c in everywhere}
            next_ones |= {(addresses[w], jumps - 1) for w in f.words if w in addresses}
        for other, left in next_ones:
            best = max(best, depth(other, above + (name,), left))
        result = f.frame + best[0], (f"{name} {f.frame}",) + best[1]
        memory[key] = result
        return result

    print()
    for name, limit in (("main", THREAD), ("Reset_Handler", INTERRUPTS)):
        for jumps in (0, 1, 2):
            memory.clear()
            size, way = depth(name, (), jumps)
            print(f"{name}, {jumps} pointers deep: {size} of {limit} bytes: {' > '.join(way)}")
    print()
    for name in sorted(n for n in code if re.match(r"Vector[0-9A-F]+$|\w+_Handler$", n)):
        for jumps in (0, 1):
            memory.clear()
            size, way = depth(name, (), jumps)
            if size:
                print(f"{name}, {jumps} pointers deep: {size} bytes: {' > '.join(way)}")


if __name__ == "__main__":
    main()

#!/usr/bin/env python3
"""Runs the functions of small.S out of the finished firmware, on a processor made of software.

usage: parts.py <image.elf>        needs: pip install unicorn pyelftools

SPDX-License-Identifier: GPL-2.0-or-later
"""
import random
import sys

from elftools.elf.elffile import ELFFile
from unicorn import UC_ARCH_ARM, UC_MODE_MCLASS, UC_MODE_THUMB, Uc
from unicorn.arm_const import UC_ARM_REG_LR, UC_ARM_REG_R0, UC_ARM_REG_R1, UC_ARM_REG_R2, UC_ARM_REG_R4, UC_ARM_REG_R5
from unicorn.arm_const import UC_ARM_REG_R6, UC_ARM_REG_R7, UC_ARM_REG_SP

RAM, SIZE, TOP, BACK = 0x20000000, 0x4000, 0x20004000, 0x1FF00
KEPT = UC_ARM_REG_R4, UC_ARM_REG_R5, UC_ARM_REG_R6, UC_ARM_REG_R7

elf = ELFFile(open(sys.argv[1], "rb"))
names = {s.name: s["st_value"] for s in elf.get_section_by_name(".symtab").iter_symbols()}
chip = Uc(UC_ARCH_ARM, UC_MODE_THUMB | UC_MODE_MCLASS)
chip.mem_map(0, 0x20000)
chip.mem_map(RAM, SIZE)
for part in elf.iter_segments():
    if part["p_type"] == "PT_LOAD" and part["p_filesz"] and part["p_paddr"] < 0x20000:
        chip.mem_write(part["p_paddr"], part.data())


def call(name: str, *values: int) -> tuple:
    for register, value in zip((UC_ARM_REG_R0, UC_ARM_REG_R1, UC_ARM_REG_R2), values):
        chip.reg_write(register, value & 0xFFFFFFFF)
    before = [random.getrandbits(32) for _ in KEPT]
    for register, value in zip(KEPT, before):
        chip.reg_write(register, value)
    chip.reg_write(UC_ARM_REG_SP, TOP)
    chip.reg_write(UC_ARM_REG_LR, BACK | 1)
    chip.emu_start(names[name] | 1, BACK, count=200_000)
    assert chip.reg_read(UC_ARM_REG_SP) == TOP, f"{name} leaves something on the stack"
    assert [chip.reg_read(r) for r in KEPT] == before, f"{name} spoils a register"
    return chip.reg_read(UC_ARM_REG_R0), chip.reg_read(UC_ARM_REG_R1)


def signed(value: int) -> int:
    return value - (1 << 32) if value >> 31 else value


random.seed(1)
sizes = [0, 1, 2, 3, 4, 5, 63, 64, 65, 200, 256] + [random.randrange(300) for _ in range(150)]
for size in sizes:
    world = bytearray(random.randbytes(0x800))
    chip.mem_write(RAM, bytes(world))
    one, other = random.randrange(0x400), random.randrange(0x400)
    if random.random() < 0.5:
        other = max(0, min(0x3FF, one + random.randrange(-9, 10)))
    assert call("memmove", RAM + one, RAM + other, size)[0] == RAM + one
    world[one : one + size] = world[other : other + size]
    assert chip.mem_read(RAM, 0x800) == world, f"memmove of {size}"
    source, place = random.randrange(0x200), 0x500 + random.randrange(8)
    assert call("memcpy", RAM + place, RAM + source, size)[0] == RAM + place
    world[place : place + size] = world[source : source + size]
    assert chip.mem_read(RAM, 0x800) == world, f"memcpy of {size}"
    value = random.randrange(-300, 300)
    assert call("memset", RAM + one, value, size)[0] == RAM + one
    world[one : one + size] = bytes([value & 255]) * size
    assert chip.mem_read(RAM, 0x800) == world, f"memset of {size}"
    a, b = random.randbytes(size), random.randbytes(size)
    if random.random() < 0.6:
        b = bytearray(a)
        if size and random.random() < 0.6:
            b[random.randrange(size)] ^= 1 << random.randrange(8)
    chip.mem_write(RAM, bytes(a))
    chip.mem_write(RAM + 0x400, bytes(b))
    answer = signed(call("memcmp", RAM, RAM + 0x400, size)[0])
    assert (answer > 0) - (answer < 0) == (a > bytes(b)) - (a < bytes(b)), f"memcmp of {size}"
print(f"memory: {len(sizes)} sizes")

edges = [0, 1, 2, 3, 7, 10, 255, 256, 65535, 65536, 0x7FFFFFFE, 0x7FFFFFFF]
numbers = edges + [-n for n in edges] + [-0x80000000]
pairs = [(a, b) for a in numbers for b in numbers if b]
for _ in range(4000):
    pairs.append((signed(random.getrandbits(32)) >> random.randrange(32), signed(random.getrandbits(32)) >> random.randrange(31) or 1))
for a, b in pairs:
    if a == -0x80000000 and b == -1:
        continue
    quotient = abs(a) // abs(b) * (1 if (a < 0) == (b < 0) else -1)
    for name in ("__aeabi_idiv", "__aeabi_idivmod", "__divsi3"):
        got = call(name, a, b)
        assert signed(got[0]) == quotient, f"{a} / {b} = {signed(got[0])} instead of {quotient}"
        assert signed(got[1]) == a - quotient * b, f"the rest of {a} / {b} is {signed(got[1])}"
print(f"division: {len(pairs)} pairs")

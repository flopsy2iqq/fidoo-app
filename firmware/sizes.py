#!/usr/bin/env python3
"""Shows what fills the memory of a firmware: files, functions and who still calls floating point.

usage: sizes.py <image.elf> <image.map>        (the files only tell something without link-time optimisation)

SPDX-License-Identifier: GPL-2.0-or-later
"""
import collections
import re
import subprocess
import sys


def main() -> None:
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    elf, text = sys.argv[1], open(sys.argv[2], encoding="latin-1").read()

    files = collections.defaultdict(collections.Counter)
    text = text[text.index("Linker script and memory map"):]
    part = re.compile(r"^ (\.[\w.$*]+)\s+0x([0-9a-f]{8,16})\s+0x([0-9a-f]+) (\S+)$", re.M)
    for name, address, size, file in part.findall(re.sub(r"^( \.[\w.$*]+)\n +(?=0x)", r"\1 ", text, flags=re.M)):
        kind = {"text": "program", "rodata": "tables", "data": "tables", "bss": "ram", "noinit": "ram"}.get(name.split(".")[1])
        if kind and int(address, 16):
            files[re.sub(r".*obj_\w+/|.*/(?=lib)", "", file)][kind] += int(size, 16)
    print("  program   tables      ram  file")
    for file, c in sorted(files.items(), key=lambda f: -f[1]["program"] - f[1]["tables"])[:110]:
        print(f"{c['program']:9}{c['tables']:9}{c['ram']:9}  {file}")

    listing = subprocess.run(["arm-none-eabi-objdump", "-d", elf], capture_output=True, text=True, check=True).stdout
    callers, where = collections.defaultdict(set), ""
    for line in listing.splitlines():
        if m := re.match(r"[0-9a-f]+ <(.+)>:", line):
            where = m[1]
        elif (m := re.search(r"\bb\w*\s+[0-9a-f]+ <([^+>]+)>", line)) and m[1] != where:
            callers[m[1]].add(where)
    print("\nFloating point and its callers:")
    for name in sorted(callers):
        if re.match(r"__(aeabi_)?(\w*[df]2?\w*|[a-z]*[ds]f[23]?|\w*sf\w*|\w*df\w*)$", name) and "div" not in name[:14] or name.startswith("__aeabi_fdiv"):
            print(f"  {name}: {', '.join(sorted(callers[name])[:8])}")

    names = subprocess.run(["arm-none-eabi-nm", "-S", "--size-sort", "-r", elf], capture_output=True, text=True, check=True).stdout
    print("\nThe largest functions and tables:")
    for line in names.splitlines()[:420]:
        _, size, kind, name = line.split()
        if kind not in "bB":
            print(f"{int(size, 16):7} {kind} {name}")


if __name__ == "__main__":
    main()

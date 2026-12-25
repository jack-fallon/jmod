#!/usr/bin/env python3
"""Name the stacks of a JMOD_HEAP_PROFILE file and sum them.

usage: heap-profile.py <profile> <jmod-game.dSYM/Contents/Resources/DWARF/jmod-game> [frames shown] [rows]
(`dsymutil target/heap/perf/jmod-game` makes the dSYM.) Each row is the
innermost jmod frames of a stack (std and Bevy skipped).
"""
import collections, re, subprocess, sys

path, binary = sys.argv[1:3]
show = int(sys.argv[3]) if len(sys.argv) > 3 else 4
rows = int(sys.argv[4]) if len(sys.argv) > 4 else 40
lines = open(path).read().splitlines()
slide = int(lines[0].split()[1], 16)
stacks = []
for line in lines[1:]:
    size, count, frames = line.split(" ")
    stacks.append((int(size), [int(f, 16) - slide - 1 for f in frames.split(",")]))
addresses = sorted({a for _, frames in stacks for a in frames if 0x100000000 <= a < 0x140000000})
out = subprocess.run(["atos", "-o", binary, "-arch", "arm64"], input="\n".join(map(hex, addresses)),
                     capture_output=True, text=True).stdout.splitlines()
out = subprocess.run(["xcrun", "llvm-cxxfilt", "-n"], input="\n".join(re.sub("^_+R", "_R", t) for t in out), capture_output=True, text=True).stdout.splitlines()
names = {}
for address, text in zip(addresses, out):
    where = re.search(r"\(([\w.-]+\.rs:\d+)\)\s*$", text)
    name = re.sub(r"::h[0-9a-f]{16}|\[[0-9a-f]{12,}\]", "", text.split(" (in ")[0])
    name = re.sub(r"::<.*", "", name) if not name.startswith("<") else name
    names[address] = (name, where.group(1) if where else "")
skip = re.compile(r"^<*&?((alloc|core|std|hashbrown|rayon|rayon_core|bevy_\w+|async_\w+|diag|serde|backtrace)::|_*rust|0x)")
total = collections.Counter()
for size, frames in stacks:
    named = [names[a] for a in frames if a in names]
    ours = [f"{n[-70:]} {w}" for n, w in named if not skip.match(n)]
    total[" < ".join(ours[:show]) or "(system) " + " < ".join(n[-50:] for n, _ in named[:show])] += size
whole = sum(total.values())
print(f"live {whole / 2**30:.2f} GiB in {len(stacks)} stacks")
for name, size in total.most_common(rows):
    print(f"{size / 2**20:8.0f} MiB  {name}")

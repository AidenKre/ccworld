"""Prints each instrumented line of an lcov report and whether it ran, in a fixed order."""
import sys

rows, source = [], ""
for line in open(sys.argv[1], encoding="utf-8"):
    if line.startswith("SF:"):
        source = line[3:].strip()
    elif line.startswith("DA:"):
        number, count = line[3:].split(",")[:2]
        rows.append(f"{source}:{number} {int(int(count) > 0)}")
print("\n".join(sorted(rows)))

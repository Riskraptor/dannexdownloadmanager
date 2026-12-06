"""No code file over 1,000 lines: one grown past it is split by job into a module folder.

    python tools/dev/file_sizes.py

Run by CI (ci.yml, Windows lint) and tools/dev/check.ps1 / check.sh. WAITING lists the files
still to split; it only shrinks. vendor/ holds other projects' crates with a change of DDM's,
kept as their authors wrote them: not counted.
"""

import subprocess
import sys

LIMIT = 1000
WAITING = set()
KINDS = ["*.rs", "*.js", "*.mjs", "*.py", "*.ps1", "*.sh", "*.iss", "*.css"]


def main():
    out = subprocess.run(
        ["git", "ls-files", "-z", "--", *KINDS, ":(exclude)vendor/"],
        capture_output=True,
        check=True,
    ).stdout
    over = []
    for name in filter(None, out.decode().split("\0")):
        with open(name, "rb") as f:
            lines = f.read().count(b"\n")
        if lines > LIMIT and name not in WAITING:
            over.append(f"{name}: {lines} lines")
    print("\n".join(over) or "Every code file is within 1,000 lines.")
    sys.exit(1 if over else 0)


if __name__ == "__main__":
    main()

"""Zero-SDK example solution: no imports from adv, just print the answer.

adv passes `--part N` (among other flags); a plain script can read it or ignore it.
Run by hand:  python main.py --part 1 < input.txt
"""
import re
import sys

text = sys.stdin.read()
part = sys.argv[sys.argv.index("--part") + 1] if "--part" in sys.argv else "1"
if part == "1":
    print(sum(int(n) for n in re.findall(r"-?\d+", text)))
else:
    print(sum(1 for line in text.splitlines() if line.strip()))

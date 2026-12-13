"""Compare completed tests on two revisions in the same runner environment."""

import re
import subprocess
import sys

base, patch, *test_args = sys.argv[1:]

def failures(label, revision):
    subprocess.run(["git", "switch", "--detach", revision], check=True)
    cmd = ["cargo", "test", "--locked", *test_args]
    proc = subprocess.run(cmd, text=True, encoding="utf-8", errors="replace",
                          stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    print(f"::group::{label} {revision[:10]}", flush=True)
    print(proc.stdout, end="")
    print("::endgroup::", flush=True)
    summary = re.findall(r"^test result: (?:ok|FAILED)\. \d+ passed; (\d+) failed;", proc.stdout, re.M)
    failed = set(re.findall(r"^test (.+?) \.\.\. FAILED\s*$", proc.stdout, re.M))
    if not summary or sum(map(int, summary)) != len(failed) or bool(proc.returncode) != bool(failed):
        raise SystemExit(f"{label}: test process did not produce a consistent result (exit {proc.returncode})")
    return failed

before = failures("Official base", base)
after = failures("Patched revision", patch)
print("Official base failures:", sorted(before), flush=True)
print("Patched revision failures:", sorted(after), flush=True)
if before != after:
    print("Added failures:", sorted(after - before))
    print("Removed failures:", sorted(before - after))
    sys.exit(1)
print("The same tests fail on both revisions." if before else "Both revisions pass.")

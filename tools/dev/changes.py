"""Which checks a change needs: the one list CI (ci.yml's `changes` job) and tools/dev/check.ps1
and check.sh both read, so a file's checks are decided in one place.

    python tools/dev/changes.py --ci                 # CI: this push or pull request, to GITHUB_OUTPUT
    python tools/dev/changes.py [--base REF] [--json] # here: the work since REF (default origin/main)

Areas: `rust` (the workspace: build, clippy, tests), `extension` (tools/extension's tests and
packages), `android` (android/app's Gradle tests), `tunnel` (android/tunnel's cargo tests),
`website` (the site's build) and `pictures` (tools/shots' check). Locally `crates` also names the
workspace packages to check: the ones changed and every package depending on them, or "all"
when a file every package reads changed (Cargo.lock, the root Cargo.toml, i18n/, assets...).

A file no rule names counts as a Rust input: a new folder is checked until a rule says it needn't
be. Anything unknown (a push GitHub can't compare, a run by hand) checks everything.
"""

import argparse
import fnmatch
import json
import os
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]

# What no Rust build or test reads (fnmatch globs on repository paths; `*` crosses folders).
NOT_RUST = [
    "website/*",
    "android/*",
    "i18n/site/*",
    "tools/website/*",
    "tools/shots/*",
    "tools/extension/*",
    "tools/release/*",
    "docs/*",
    "*.md",
    ".github/workflows/*",
    "tools/dev/check*",
    ".impeccable/*",
    ".claude/*",
]
# ...except these, which a Rust build or test reads after all (or which decide the checks).
RUST_EVEN_SO = [
    # crates/app's help test reads the website's language list (the_site_languages_are_...).
    "tools/website/sitei18n.py",
    # crates/ipc's test checks the automation API against its published schema.
    "docs/*.json",
    ".github/workflows/ci.yml",
    "tools/dev/changes.py",
]
# Before CI's own paths: docs/*.md and the site tools were never CI's (the help test that reads
# docs/*.md runs with the next change to the code), kept as they were.

EXTENSION = [
    "extension/*",
    "tools/extension/*",
    # The native host's names and the page capture's limits the extension's tests compare with.
    "crates/ipc/*",
    "Cargo.toml",
    ".github/workflows/ci.yml",
    "tools/dev/changes.py",
]
ANDROID = ["android/*"]
TUNNEL = ["android/tunnel/*"]
WEBSITE = [
    "website/*",
    "docs/*",
    "CHANGELOG.md",
    "Cargo.toml",
    "i18n/languages.tsv",
    "i18n/site/*",
    "tools/website/*",
    "tools/contributors.py",
]
PICTURES = ["docs/*", "README.md", "website/*", "tools/shots/*"]


def matches(path, globs):
    return any(fnmatch.fnmatchcase(path, g) for g in globs)


def is_rust(path):
    return matches(path, RUST_EVEN_SO) or not matches(path, NOT_RUST)


def git(*args):
    return subprocess.run(
        ["git", *args], cwd=ROOT, capture_output=True, text=True, check=True
    ).stdout


def lines(text):
    return [l for l in text.splitlines() if l.strip()]


def ci_changed():
    """This push's or pull request's files, or None for "check everything"."""
    event = os.environ.get("GITHUB_EVENT_NAME", "")
    try:
        if event == "pull_request":
            # actions/checkout's merge commit (fetch-depth 2): its first parent is the base.
            return lines(git("diff", "--name-only", "HEAD^1", "HEAD"))
        if event == "push":
            with open(os.environ["GITHUB_EVENT_PATH"], encoding="utf-8") as f:
                before = json.load(f).get("before") or ""
            if not before.strip("0"):
                return None  # a new branch: nothing to compare with
            git("fetch", "--no-tags", "--depth=1", "origin", before)
            return lines(git("diff", "--name-only", before, "HEAD"))
    except (subprocess.CalledProcessError, OSError, KeyError, ValueError) as e:
        print(f"Can't tell what changed ({e}): checking everything.", file=sys.stderr)
    return None


def local_changed(base):
    """Files changed since the merge base with `base`, staged, unstaged and untracked."""
    try:
        since = git("merge-base", base, "HEAD").strip()
    except subprocess.CalledProcessError:
        print(f"No merge base with {base}: checking the uncommitted work only.", file=sys.stderr)
        since = "HEAD"
    files = set(lines(git("diff", "--name-only", since)))
    files |= set(lines(git("ls-files", "--others", "--exclude-standard")))
    return sorted(files)


def packages():
    """The workspace's packages: folder under crates/ -> (name, its workspace dependencies)."""
    meta = json.loads(
        subprocess.run(
            ["cargo", "metadata", "--no-deps", "--format-version", "1", "--offline"],
            cwd=ROOT, capture_output=True, text=True, check=True,
        ).stdout
    )
    names = {p["name"] for p in meta["packages"]}
    out = {}
    for p in meta["packages"]:
        folder = Path(p["manifest_path"]).parent.name
        deps = {d["name"] for d in p["dependencies"] if d["name"] in names}
        out[folder] = (p["name"], deps)
    return out


def affected_crates(files):
    """The packages to check: the changed ones and their dependents, or ["all"]."""
    changed = set()
    pkgs = None
    for f in files:
        if not is_rust(f):
            continue
        m = re.match(r"crates/([^/]+)/", f)
        if not m:
            return ["all"]  # Cargo.lock, i18n/, tools/installer/...: read across the workspace
        pkgs = pkgs or packages()
        if m.group(1) not in pkgs:
            return ["all"]
        changed.add(pkgs[m.group(1)][0])
    if not changed:
        return []
    users = {}
    for name, deps in pkgs.values():
        for d in deps:
            users.setdefault(d, set()).add(name)
    todo, seen = list(changed), set(changed)
    while todo:
        for u in users.get(todo.pop(), ()):
            if u not in seen:
                seen.add(u)
                todo.append(u)
    return sorted(seen)


def areas(files):
    if files is None:
        return dict.fromkeys(["rust", "extension", "android", "tunnel", "website", "pictures"], True)
    return {
        "rust": any(is_rust(f) for f in files),
        "extension": any(matches(f, EXTENSION) for f in files),
        "android": any(matches(f, ANDROID) and not matches(f, TUNNEL) for f in files),
        "tunnel": any(matches(f, TUNNEL) for f in files),
        "website": any(matches(f, WEBSITE) for f in files),
        "pictures": any(matches(f, PICTURES) for f in files),
    }


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--ci", action="store_true", help="GitHub Actions: write GITHUB_OUTPUT")
    ap.add_argument("--base", default="origin/main", help="compare with (default origin/main)")
    ap.add_argument("--json", action="store_true", help="print the areas as JSON")
    a = ap.parse_args()
    files = ci_changed() if a.ci else local_changed(a.base)
    result = areas(files)
    if a.ci:
        print("Changed:", "everything (no comparison)" if files is None else len(files), "files")
        for f in (files or [])[:200]:
            print("  " + f)
        with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as out:
            for k, v in result.items():
                print(f"{k}={'true' if v else 'false'}", file=out)
                print(f"{k}: {'yes' if v else 'no'}")
        return
    result["crates"] = ["all"] if files is None else affected_crates(files)
    result["files"] = files
    if a.json:
        print(json.dumps(result))
    else:
        for k, v in result.items():
            if k != "files":
                print(f"{k}: {v}")


if __name__ == "__main__":
    main()

#!/usr/bin/env bash
# The checks your work needs, and only those (Linux and macOS; tools/dev/check.ps1 on Windows,
# which says more): what changed since origin/main, as tools/dev/changes.py decides for CI too.
#
#   tools/dev/check.sh [--base REF] [--all] [--plan]
set -uo pipefail
cd "$(dirname "$0")/../.."

base=origin/main all=0 plan=0
while [ $# -gt 0 ]; do
  case "$1" in
    --base) base="$2"; shift 2 ;;
    --all) all=1; shift ;;
    --plan) plan=1; shift ;;
    *) echo "usage: tools/dev/check.sh [--base REF] [--all] [--plan]" >&2; exit 2 ;;
  esac
done

python3 -c '' 2> /dev/null && py=python3 || py=python
python3() { "$py" "$@"; }
export -f python3 2> /dev/null; export py

# Fast builds, as CI's: no debug info (set them yourself to choose otherwise).
export CARGO_PROFILE_DEV_DEBUG="${CARGO_PROFILE_DEV_DEBUG:-0}"
export CARGO_PROFILE_TEST_DEBUG="${CARGO_PROFILE_TEST_DEBUG:-0}"

if [ "$all" = 1 ]; then
  json='{"rust":true,"extension":true,"android":true,"tunnel":true,"website":true,"pictures":true,"crates":["all"],"files":[]}'
else
  json="$(python3 tools/dev/changes.py --base "$base" --json)" || { echo "tools/dev/changes.py failed" >&2; exit 1; }
fi
area() { python3 -c 'import json,sys; print("yes" if json.loads(sys.argv[1])[sys.argv[2]] else "")' "$json" "$1"; }
crates="$(python3 -c 'import json,sys; print(" ".join(json.loads(sys.argv[1])["crates"]))' "$json")"
if [ "$crates" = "all" ]; then pkgs=(--workspace); else pkgs=(); for c in $crates; do pkgs+=(-p "$c"); done; fi

names=() cmds=()
step() { names+=("$1"); cmds+=("$2"); }
step "no code file over 1,000 lines" "python3 tools/dev/file_sizes.py"
if [ -n "$(area rust)" ] && [ -n "$crates" ]; then
  step "cargo fmt" "cargo fmt --all --check"
  step "English catalog matches the code" "python3 tools/i18n/extract.py --check"
  step "clippy ($crates)" "cargo clippy ${pkgs[*]} --all-targets -- -D warnings"
  if command -v cargo-nextest > /dev/null; then
    step "tests, nextest ($crates)" "cargo nextest run ${pkgs[*]}"
    step "doc tests" "cargo test ${pkgs[*]} --doc"
  else
    step "tests ($crates)" "cargo test ${pkgs[*]}"
  fi
fi
[ -n "$(area extension)" ] && step "browser extension" "node tools/extension/test.mjs"
[ -n "$(area android)" ] && step "phone app (gradlew testDebugUnitTest)" "(cd android && ./gradlew testDebugUnitTest)"
[ -n "$(area tunnel)" ] && step "phone tunnel (cargo test)" "(cd android/tunnel && cargo test)"
[ -n "$(area website)" ] && step "website, English pages" "MDM_SITE_PREVIEW=1 python3 tools/website/build.py"
[ -n "$(area pictures)" ] && step "help pictures (make.py check)" "python3 tools/shots/make.py check"

for n in "${names[@]}"; do echo "  - $n"; done
[ "$plan" = 1 ] && exit 0

failed=() start=$SECONDS
for i in "${!names[@]}"; do
  echo "== ${names[$i]}"
  t=$SECONDS
  if bash -c "${cmds[$i]}"; then echo "   ok in $((SECONDS - t)) s"; else echo "   FAILED in $((SECONDS - t)) s"; failed+=("${names[$i]}"); fi
done
echo
if [ ${#failed[@]} -gt 0 ]; then
  printf 'Failed: %s\n' "${failed[*]}"
  exit 1
fi
echo "All ${#names[@]} checks passed in $((SECONDS - start)) s."

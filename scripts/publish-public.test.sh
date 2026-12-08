#!/usr/bin/env bash
# Tests for publish-public.sh in throwaway repos (nothing outside a temp folder is
# touched, nothing is pushed). Run: scripts/publish-public.test.sh
set -euo pipefail

here=$(dirname "$(realpath "$0")")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
# No personal git config may leak in.
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1
NAME='Test Maintainer'
EMAIL='1+test@users.noreply.github.com'

failures=0
pass() { echo "ok   $1"; }
bad() {
  echo "FAIL $1" >&2
  failures=$((failures + 1))
}
# expect_ok <name> <command...> / expect_fail <name> <message part> <command...>
expect_ok() {
  local name=$1
  shift
  if out=$("$@" 2>&1); then pass "$name"; else bad "$name: $out"; fi
}
expect_fail() {
  local name=$1 want=$2
  shift 2
  if out=$("$@" 2>&1); then
    bad "$name: should fail"
  elif [[ $out == *"$want"* ]]; then
    pass "$name"
  else
    bad "$name: wrong message: $out"
  fi
}
assert() {
  local name=$1
  shift
  if "$@"; then pass "$name"; else bad "$name"; fi
}

# A small private repo with this script in it.
repo=$tmp/private
mkdir -p "$repo/scripts" "$repo/src" "$repo/docs" "$tmp/elsewhere"
cp "$here/publish-public.sh" "$repo/scripts/"
git -C "$repo" init --quiet --initial-branch main
git -C "$repo" config user.name "$NAME"
git -C "$repo" config user.email "$EMAIL"
echo '# App' >"$repo/README.md"
echo 'export const a = 1; // see https://example.com/docs/a' >"$repo/src/a.ts"
echo 'export const b = 2;' >"$repo/src/b.ts"
echo 'private' >"$repo/docs/notes.md"
echo 'private' >"$repo/CLAUDE.md"
echo 'private' >"$repo/STATUS.md"
printf '*.local\n.env\n' >"$repo/.gitignore"
echo 'needed' >"$repo/keep.local"
git -C "$repo" add --all
git -C "$repo" add --force keep.local
git -C "$repo" commit --quiet -m one
git -C "$repo" tag v1
pub=$tmp/elsewhere/public
run() { (cd "$tmp/elsewhere" && "$repo/scripts/publish-public.sh" "$@"); }

expect_ok 'check passes (a URL with /docs/ is fine)' run check
expect_ok 'help works from another folder' bash -c "cd '$repo/scripts' && ./publish-public.sh --help"

# A relative folder is taken from where the command runs.
expect_ok 'first release into an empty folder' run public v1
first_out=$out
files=$(git -C "$pub" ls-files)
assert 'private files left out' bash -c "! grep -qE '^(docs/|CLAUDE.md|STATUS.md)' <<<'$files'"
assert 'force-added ignored file kept' grep -qx keep.local <<<"$files"
assert 'author is the repo identity' test "$(git -C "$pub" log -1 --format=%ae)" = "$EMAIL"
assert 'tag made' git -C "$pub" rev-parse --verify --quiet refs/tags/v1 >/dev/null
assert 'push hint says to add a remote first' grep -q 'remote add origin' <<<"$first_out"

# Second release: a deleted file goes, a stray ignored file in the clone stays out.
git -C "$repo" rm --quiet src/b.ts
printf '*.local\n' >"$repo/.gitignore"
git -C "$repo" commit --quiet -am two
git -C "$repo" tag v2
echo 'SECRET=1' >"$pub/.env"
expect_ok 'second release' run "$pub" v2
files=$(git -C "$pub" ls-files)
assert 'deleted file removed' bash -c "! grep -qx src/b.ts <<<'$files'"
assert 'stray ignored .env not committed' bash -c "! grep -qx .env <<<'$files'"
rm "$pub/.env"

# Same files as last time.
git -C "$repo" commit --quiet --allow-empty -m same
git -C "$repo" tag v3
expect_fail 'same files refused' 'nothing to publish' run "$pub" v3

# Wrong branch in the public clone.
git -C "$pub" switch --quiet -c other
expect_fail 'other branch refused' 'must be on main' run "$pub" v3
git -C "$pub" switch --quiet main

# A link into the private notes from code.
echo '// details in docs/notes.md' >>"$repo/src/a.ts"
git -C "$repo" commit --quiet -am leak
expect_fail 'link into docs/ from code caught' 'src/a.ts:2' run check
git -C "$repo" reset --quiet --hard HEAD~1

# No identity.
git -C "$repo" config --unset user.email
expect_fail 'missing email explained' 'set git user.name and user.email' run "$pub" v3
git -C "$repo" config user.email 'me@example.com'
expect_fail 'personal email refused' 'users.noreply.github.com' run "$pub" v3

if [ "$failures" -gt 0 ]; then
  echo "$failures failed" >&2
  exit 1
fi
echo 'all passed'

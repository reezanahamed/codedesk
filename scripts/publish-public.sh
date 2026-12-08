#!/usr/bin/env bash
# The public repo gets only the app code: every tracked file except the project's
# own notes below, as one commit per release (fresh history there).
#
#   scripts/publish-public.sh check              what would be published; fails on a leak
#   scripts/publish-public.sh <public-dir> <tag> that tag's files → one commit + tag on
#                                                `main` in <public-dir> (a clone of the
#                                                public repo, or an empty folder the
#                                                first time). Doesn't push: you check
#                                                and push.
set -euo pipefail

# Paths given by the user are relative to where they ran the command: resolve them
# before moving to the repo root.
script=$(realpath "$0")
public_dir=$(realpath -m -- "${1:-.}")
cd "$(dirname "$script")/.."

# Never published.
PRIVATE=(docs CLAUDE.md STATUS.md)
# A relative path into them (not part of a URL or another path: no `/`, letter or
# dot right before it).
PRIVATE_PATTERN='(^|[^/[:alnum:]._-])(\./|\.\./)*(docs/|STATUS\.md|CLAUDE\.md)'
# Published files that must name the private paths: ignore lists and this script.
MAY_NAME_PRIVATE=(.prettierignore eslint.config.js scripts/publish-public.sh scripts/publish-public.test.sh)
NOREPLY_DOMAIN='@users.noreply.github.com'
PUBLIC_BRANCH=main

fail() {
  echo "publish-public: $*" >&2
  exit 1
}

# Git pathspecs: everything, minus the private paths.
pathspecs() {
  printf '%s\n' .
  printf ':(exclude)%s\n' "${PRIVATE[@]}"
}

# The files of `ref` that would be published: exactly what `git archive` writes.
public_files() {
  local ref=$1
  mapfile -t specs < <(pathspecs)
  git archive --format=tar "$ref" -- "${specs[@]}" | tar -t --quoting-style=literal | grep -v '/$'
}

check() {
  local ref=$1 files leaked links
  files=$(public_files "$ref")
  [ -n "$files" ] || fail "nothing would be published"
  leaked=$(grep -E '^(docs/|CLAUDE\.md$|STATUS\.md$)' <<<"$files" || true)
  [ -z "$leaked" ] || fail "private files would be published: $leaked"
  mapfile -t specs < <(pathspecs)
  # git grep: 1 = no match (good), anything above = it couldn't search.
  links=$(git grep -I -n -E "$PRIVATE_PATTERN" "$ref" -- "${specs[@]}" \
    "${MAY_NAME_PRIVATE[@]/#/:(exclude)}") || [ $? -eq 1 ] || fail "could not search $ref"
  [ -z "$links" ] || fail "published files point at private files:
${links//"$ref:"/}"
}

case "${1:-}" in
  check)
    check HEAD
    echo "publish-public: $(public_files HEAD | wc -l) files would be published, none private"
    ;;
  "" | -h | --help)
    sed -n '2,10p' "$script"
    ;;
  *)
    dir=$public_dir
    tag=${2:?"give the release tag, e.g. v1.0.0"}
    # Public commits carry the identity this repo uses (its own config first), and it
    # must be a GitHub noreply address: never a personal email.
    name=$(git config user.name || true)
    email=$(git config user.email || true)
    [ -n "$name" ] && [ -n "$email" ] || fail "set git user.name and user.email in this repo first"
    [[ $email == *"$NOREPLY_DOMAIN" ]] || fail "git user.email here must end with $NOREPLY_DOMAIN"
    as_me=(-c "user.name=$name" -c "user.email=$email")
    git rev-parse --verify --quiet "refs/tags/$tag" >/dev/null || fail "no tag $tag here"
    check "$tag"
    mkdir -p "$dir"
    [ -d "$dir/.git" ] || git -C "$dir" init --quiet --initial-branch "$PUBLIC_BRANCH"
    branch=$(git -C "$dir" symbolic-ref --quiet --short HEAD || true)
    [ "$branch" = "$PUBLIC_BRANCH" ] || fail "$dir must be on $PUBLIC_BRANCH (it is on ${branch:-a detached HEAD})"
    [ -z "$(git -C "$dir" status --porcelain)" ] || fail "$dir has uncommitted changes"
    git -C "$dir" rev-parse --verify --quiet "refs/tags/$tag" >/dev/null &&
      fail "$dir already has $tag"
    # The same files as the tag: old ones go, so a file deleted here goes there too.
    git -C "$dir" rm -r --quiet --ignore-unmatch -- .
    mapfile -t specs < <(pathspecs)
    git archive --format=tar "$tag" -- "${specs[@]}" | tar -x -C "$dir"
    # Stage exactly the tag's files: `--force` keeps a file that matches .gitignore,
    # and an ignored file already lying in the folder (.env) is never picked up.
    public_files "$tag" | git -C "$dir" --literal-pathspecs add --force --pathspec-from-file=-
    git -C "$dir" diff --cached --quiet &&
      fail "$tag has the same files as the last commit in $dir: nothing to publish"
    git -C "$dir" "${as_me[@]}" commit --quiet -m "CodeDesk $tag"
    git -C "$dir" "${as_me[@]}" tag "$tag"
    echo "publish-public: $tag is committed and tagged in $dir. Check it, then:"
    git -C "$dir" remote get-url origin >/dev/null 2>&1 ||
      printf '  git -C %q remote add origin <public repo URL>\n' "$dir"
    printf '  git -C %q push origin %s %s\n' "$dir" "$PUBLIC_BRANCH" "$tag"
    ;;
esac

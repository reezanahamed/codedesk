#!/usr/bin/env bash
# Makes a test folder with many files, for the file panel budget
# (tech-spec §8: "Open folder with 10k entries — first paint ≤ 150 ms").
#
#   scripts/bench/make-big-folder.sh [folder] [count]
#   default: /tmp/aterminal-big-folder with 10000 files (+ 20 sub-folders)
set -euo pipefail

folder="${1:-/tmp/aterminal-big-folder}"
count="${2:-10000}"

mkdir -p "$folder"
for i in $(seq 1 20); do mkdir -p "$folder/dir$i"; done
for i in $(seq 1 "$count"); do : > "$folder/file$i.txt"; done
echo "Made $folder with $count files and 20 folders."

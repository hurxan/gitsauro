#!/bin/sh
# Regenerates the parser fixtures from real git output. Run from anywhere:
#   sh src-tauri/tests/fixtures/make_fixtures.sh
set -eu
out=$(cd "$(dirname "$0")" && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
cd "$tmp"
export LC_ALL=C GIT_AUTHOR_DATE="2020-01-01T00:00:00Z" GIT_COMMITTER_DATE="2020-01-01T00:00:00Z"
git init -q -b main .
git config user.name Test; git config user.email test@example.com; git config commit.gpgsign false

printf 'a\n' > mod.txt; printf 'x\n' > del.txt; printf 'same content\n' > 'old name.txt'
printf 'base\n' > conflict.txt; printf '\0\1\2' > bin.dat
git add -A; git commit -q -m init
git checkout -q -b other; printf 'theirs\n' > conflict.txt; git commit -qam theirs
git checkout -q main; printf 'ours\n' > conflict.txt; git commit -qam ours
git merge -q other >/dev/null 2>&1 || true

printf 'b\n' > mod.txt; rm del.txt
git mv 'old name.txt' 'new name.txt'
printf 'staged\n' > staged.txt; git add staged.txt
mkdir 'dir with space'; printf 'u\n' > 'dir with space/ünïcode é.txt'
printf 'n\n' > 'line
break.txt'
git status --porcelain=v2 -z --branch --untracked-files=all > "$out/status_mixed.bin"

git merge --abort
git reset -q --hard
printf 'one\ntwo\nthree\nfour\nfive\nsix\nseven\neight\nnine\nten\n' > mod.txt
git commit -qam lines
printf 'one\nTWO\nthree\nfour\nfive\nsix\nseven\neight\nnine\nten\neleven' > mod.txt
git diff --no-ext-diff --no-textconv -U1 -- mod.txt > "$out/diff_two_hunks.diff"
printf '\3\4' > bin.dat
git diff --no-ext-diff --no-textconv -- bin.dat > "$out/diff_binary.diff"
echo "fixtures written to $out"

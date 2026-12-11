#!/bin/sh
# Downloads Gutenberg's block fixtures into storage/fixtures/gutenberg for the
# block tests. They're GPL, so they aren't committed with this MIT code.
set -eu
TAG=v24.6.0
DIR=storage/fixtures/gutenberg
[ -f "$DIR/$TAG" ] && exit 0
rm -rf "$DIR" && mkdir -p "$DIR"
git clone --quiet --depth 1 --filter=blob:none --sparse --branch "$TAG" https://github.com/WordPress/gutenberg.git "$DIR/repo" 2>/dev/null
git -C "$DIR/repo" sparse-checkout set test/integration/fixtures/blocks
mv "$DIR/repo/test/integration/fixtures/blocks" "$DIR/blocks"
rm -rf "$DIR/repo"
touch "$DIR/$TAG"

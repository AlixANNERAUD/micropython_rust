#!/bin/sh
# Compare the headers of `build/tables.rs` with those of the Python scripts of MicroPython.
# The scripts are those of the submodule. CARGO selects the Cargo command, for example
# CARGO="cargo +stable".
set -eu

root="$(cd "$(dirname "$0")/.." && pwd)"
package="$root/crates/micropython-sys"
work="$root/target/compare-tables"
scripts="$package/micropython/py"
tag="v$(sed -n 's/^version = ".*+micropython\.\(.*\)"$/\1/p' "$package/Cargo.toml")"
cargo="${CARGO:-cargo}"

rm -rf "$work"
mkdir -p "$work"
# Python must not write a cache file in the submodule.
export PYTHONDONTWRITEBYTECODE=1

status=0
for features in none all; do
  if [ "$features" = all ]; then option=--all-features; else option=; fi
  $cargo build --manifest-path "$root/Cargo.toml" --package micropython-sys $option \
    --message-format json > "$work/build.json"
  headers="$(grep '"reason":"build-script-executed"' "$work/build.json" |
    grep micropython-sys | sed -n 's/.*"out_dir":"\([^"]*\)".*/\1/p')/genhdr"

  python="$work/$features"
  mkdir -p "$python"
  # The script puts the path of each source file in a file name, so the paths must be short.
  sed "s|\"$package/|\"|" "$headers/sources.preprocessed.c" > "$python/sources.i"
  for mode in qstr module root_pointer; do
    python3 "$scripts/makeqstrdefs.py" split "$mode" "$python/sources.i" "$python/$mode" _
    python3 "$scripts/makeqstrdefs.py" cat "$mode" _ "$python/$mode" "$python/$mode.collected" \
      > /dev/null
  done
  python3 "$scripts/makeqstrdata.py" "$headers/qstrdefs.preprocessed.h" \
    "$python/qstr.collected" > "$python/qstrdefs.generated.h"
  python3 "$scripts/makemoduledefs.py" "$python/module.collected" > "$python/moduledefs.h"
  python3 "$scripts/make_root_pointers.py" "$python/root_pointer.collected" \
    > "$python/root_pointers.h"
  MICROPY_GIT_TAG="$tag" SOURCE_DATE_EPOCH=0 \
    python3 "$scripts/makeversionhdr.py" "$python/mpversion.h" > /dev/null

  for header in qstrdefs.generated.h moduledefs.h root_pointers.h mpversion.h; do
    # Only the comment that names the generator can differ.
    for file in "$python/$header" "$headers/$header"; do
      grep -v -e '^// This file was' -e '^// Automatically generated' "$file" \
        > "$file.compare"
    done
    if diff "$python/$header.compare" "$headers/$header.compare"; then
      echo "features $features: $header is equal ($(wc -l < "$headers/$header") lines)"
    else
      echo "features $features: $header differs" >&2
      status=1
    fi
    rm "$headers/$header.compare"
  done
done
exit $status

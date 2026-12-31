#!/bin/sh
# Compile the Python files of the crate and of the bytecode tests with the `mpy-cross` of the
# MicroPython release.
# Only a contributor who changes one of these files needs it: the build of the crates does not.
#
# tools/compile-bytecode.sh --check
# fails if a compiled file in the repository is different.
set -eu

# The package on PyPI adds its own number after the release of MicroPython.
compiler=1.29.0.post2

root="$(cd "$(dirname "$0")/.." && pwd)"
release="$(sed -n 's/^version = ".*+micropython\.\(.*\)"$/\1/p' "$root/Cargo.toml")"
case "$compiler" in
  "$release" | "$release".post*) ;;
  *)
    echo "The crates have MicroPython $release. Write its version of mpy-cross in $0, not $compiler." >&2
    exit 1
    ;;
esac

# `asyncio.py` is a module of the crate, and the other files are for the tests.
for part in crates/micropython/python crates/micropython/tests/api/bytecode; do
  directory="$root/$part"
  output="$directory"
  if [ "${1:-}" = "--check" ]; then
    output="$root/target/bytecode/$part"
    rm -rf "$output"
  fi
  mkdir -p "$output"
  # The module of the crate has no line numbers, as the `asyncio` of MicroPython: they take flash.
  level=0
  [ "$part" = crates/micropython/python ] && level=3
  # The traceback has the name of the source file, so the command runs in its directory.
  cd "$directory"
  for source in *.py; do
    uvx --quiet --from "mpy-cross==$compiler" mpy-cross "-O$level" -o "$output/${source%.py}.mpy" "$source"
  done
  for compiled in *.mpy; do
    cmp "$compiled" "$output/$compiled" || {
      echo "$part/$compiled is not the output for its source. Run tools/compile-bytecode.sh" >&2
      exit 1
    }
  done
done

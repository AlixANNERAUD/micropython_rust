#!/usr/bin/env bash
# Prints the measurements of `documentation/explanation/alternatives.md`: flash, heap and stack of
# Rhai, size in WebAssembly, and speed. `tools/measure.sh` measures this crate on microcontrollers.
#
# It needs a recent Rust with the targets `thumbv7em-none-eabihf` and `wasm32-unknown-unknown`,
# `arm-none-eabi-size`, `qemu-system-arm`, Clang, Node, Python 3 and approximately 5 GB of disk.
#
# run.sh [flash] [browser] [speed]: the parts to measure (default: all).
set -euo pipefail
cd "$(dirname "$0")"
[ $# -gt 0 ] || set -- flash browser speed
programs=target/programs
mkdir -p "$programs"

if [ ! -f Cargo.lock ]; then
  cargo generate-lockfile --quiet
  # RustPython 0.6.0 does not compile with a later version of its parser.
  for part in parser ast trivia; do
    cargo update --quiet -p "rustpython-ruff_python_$part" --precise 0.16.5
  done
  cargo update --quiet -p rustpython-ruff_source_file --precise 0.16.5
  cargo update --quiet -p rustpython-ruff_text_size --precise 0.16.5
fi

flash() {
  local target=thumbv7em-none-eabihf features
  cargo run --release --quiet -p flash --features rhai/grain,rhai/no_optimize \
    --example compile "$programs/script.bytecode"
  for features in "" smallest compiled; do
    cargo build --release --quiet --target $target -p flash --features "$features"
    echo "Rhai ${features:-with its core and array packages}: flash=$(arm-none-eabi-size \
      target/$target/release/size | awk 'NR == 2 { print $1 + $2 }')" \
      "$(cargo run --release --quiet --target $target -p flash --features "$features" --bin measure 2>&1 | grep heap=)"
  done
}

# browser_module <feature> <script>
browser_module() {
  local file=$programs/$1.wasm
  cargo build --release --quiet --target wasm32-unknown-unknown -p browser --features "$1"
  cp target/wasm32-unknown-unknown/release/browser.wasm "$file"
  echo "$1: $(wc -c <"$file") bytes, $(gzip -9nc "$file" | wc -c) after gzip," \
    "result $(node browser/run.mjs "$file" "scripts/$2")"
}

browser() {
  browser_module micropython calls.py
  browser_module rhai calls.rhai
  browser_module rhai-core calls.rhai
  browser_module monty calls.py
  browser_module rustpython calls.py
}

# The shortest of 10 runs.
shortest() {
  for _ in $(seq 10); do "$@" | tr '\n' ' ' && echo; done | sort -g -k2 | head -1
}

speed() {
  local engine script extension
  for engine in micropython mlua monty rhai rhai-grain rustpython; do
    cargo build --release --quiet -p speed --features $engine
    cp target/release/speed "$programs/speed-$engine"
  done
  for script in calls loop list; do
    echo "$script, cpython: $(shortest python3 speed/cpython.py scripts/$script.py)"
    for engine in micropython mlua monty rhai rhai-grain rustpython; do
      case $engine in
        mlua) extension=lua ;;
        rhai*) extension=rhai ;;
        *) extension=py ;;
      esac
      echo "$script, $engine: $(shortest "$programs/speed-$engine" scripts/$script.$extension)"
    done
  done
}

for part in "$@"; do
  case $part in
    speed) speed ;;
    # These parts compare sizes: `z` gives the smallest programs.
    flash | browser) (export CARGO_PROFILE_RELEASE_OPT_LEVEL=z && $part) ;;
  esac
done

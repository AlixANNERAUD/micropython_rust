#!/bin/sh
# Check each access to the MicroPython heap, see `access.mjs`: with the tests, with the scripts of
# MicroPython, and with a wrong collector, in which the check must find errors.
set -eu

target=wasm32-unknown-unknown
features="--mvp-features --enable-mutable-globals --enable-sign-ext
  --enable-nontrapping-float-to-int --enable-exception-handling --enable-reference-types
  --enable-multivalue"

# The result is target/<name>.wasm. The small last stamp gives new numbers to the stamps often.
build() {
  CARGO_TARGET_DIR="target/$1" CFLAGS_wasm32_unknown_unknown="-DMICROPYTHON_LAST_STAMP=8 $2" \
    cargo build --release --target "$target" --features collect-always
  # The instrumentation does not see a bulk memory instruction, so the first command replaces each
  # one with a loop. The second command does not permit these instructions and fails if one stays.
  wasm-opt "target/$1/$target/release/micropython_webassembly.wasm" -o "target/$1.wasm" $features \
    --enable-bulk-memory --enable-bulk-memory-opt --llvm-memory-copy-fill-lowering \
    --strip-target-features --instrument-memory
  wasm-opt "target/$1.wasm" $features -o /dev/null
}

build access ""
build control "-DMICROPYTHON_KEEP_OLDER_BLOCKS=0"
node access.mjs target/access.wasm
node access.mjs --control target/control.wasm
tests=../crates/micropython-sys/micropython/tests
node access.mjs target/access.wasm 450 "$tests"/basics/*.py "$tests"/float/*.py "$tests"/micropython/*.py \
  "$tests"/misc/*.py "$tests"/stress/*.py "$tests"/unicode/*.py "$tests"/extmod/json*.py \
  "$tests"/extmod/time*.py "$tests"/extmod/random*.py

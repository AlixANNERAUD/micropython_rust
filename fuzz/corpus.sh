#!/bin/sh
# Fill the corpus of the target `script` with the scripts of `seeds/` and with small test scripts of
# MicroPython. These stay in the submodule: the corpus is not in the repository.
set -eu
cd "$(dirname "$0")"
tests=../crates/micropython-sys/micropython/tests
mkdir -p corpus/script
# The scripts that use the module in Rust and the host. After the null byte, `interrupt.txt` is not Python.
cp seeds/* corpus/script/
# Language and built-in functions, then the modules that the crates have.
find "$tests/basics" "$tests/float" "$tests"/extmod/json*.py "$tests"/extmod/time*.py \
    "$tests"/extmod/random*.py \
    "$tests"/import/import1b.py -name '*.py' -size -2k |
    while read -r file; do
        cp "$file" "corpus/script/$(basename "$(dirname "$file")")-$(basename "$file")"
    done

#!/bin/sh
# Move the MicroPython submodule to another release.
# Usage: tools/update-micropython.sh v1.29.0
#
# tools/update-micropython.sh --check
# fails if the submodule is not at the commit of the release that the version of the crates
# names, if the submodule has local changes, or if a file changed that the collector for WebAssembly
# or the loader of bytecode depends on. It needs the network if the tag is not there.
set -eu

root="$(cd "$(dirname "$0")/.." && pwd)"
path=crates/micropython-sys/micropython
submodule="$root/$path"
manifest="$root/Cargo.toml"

fail() {
  echo "$1" >&2
  exit 1
}

# The collector for WebAssembly depends on the text of these files. After you read a change, write the
# new hashes here: git hash-object py/vm.c
#
# The list of files finds a new caller of the virtual machine or a new safe point in another file. A
# new caller of `gc_collect` is safe, because this function only asks for a collection.
check_collector() {
  files="$(cd "$submodule" && grep -rlE 'mp_execute_bytecode|MICROPY_VM_HOOK_LOOP' --include='*.[ch]' \
    py extmod/modjson.c extmod/modtime.c | sort | tr '\n' ' ')"
  [ "$files" = "py/bc.h py/mpconfig.h py/objfun.c py/objgenerator.c py/vm.c " ] || {
    echo "These files call the virtual machine or have a safe point: $files" >&2
    changed=1
  }
  while read -r hash file; do
    [ "$(git -C "$submodule" hash-object "$file")" = "$hash" ] || {
      echo "$file is not the version for which the collector for WebAssembly was read." >&2
      changed=1
    }
  done << END
a75d26eca9eb3132bb418bfebafe803e30e987eb py/gc.c
959034e7cb1909a3fe85ccb092837d1331175714 py/malloc.c
5f2a10c6e4a2727b502fe418df7d6fc6b7ded678 py/objfun.c
a0cee5d481d59e642e85d5fd1fd60ed19352e034 py/objgenerator.c
ed0ddd693309e39140aa9dbfdcdce344830b4ca2 py/vm.c
END
  [ -z "${changed:-}" ] || fail "Read the start of crates/micropython-sys/interface/webassembly.c, and compare
each condition there with the new text of these files. Look for a new pointer that only a local
variable holds at a jump of the bytecode, a new caller of the virtual machine, an exception that
leaves it, and a change of the allocation table. Then run \`mise run test-access\` and write the new
hashes in $0."
}

# `build.rs` gives new names to these functions in `py/vm.c` and `py/obj.c`. The parser and the compiler
# call them for a new exception, which has no place outside the heap.
check_tracebacks() {
  files="$(cd "$submodule" && grep -rlE 'mp_obj_exception_(add|get)_traceback' --include='*.[ch]' \
    py extmod shared | LC_ALL=C sort | tr '\n' ' ')"
  [ "$files" = "py/compile.c py/obj.c py/obj.h py/objexcept.c py/parse.c py/parsenum.c py/vm.c " ] ||
    fail "These files use the traceback of an exception: $files
Read \`micropython_add_traceback\` in crates/micropython-sys/interface/interface.c. If a file uses an exception
that a script can raise, add the file to \`tracebacks\` in build.rs. Then write the new list in $0."
}

# With the feature `dynamic-modules`, `build.rs` gives new names to two functions in
# `py/builtinimport.c`: `micropython_find_module` asks the program for a module, and
# `micropython_load_path` reads `__path__`. Both depend on the text of this file. After you read a
# change, write the new hash here: git hash-object py/builtinimport.c
#
# The list of files finds a new caller of `mp_module_get_builtin` in another file.
check_modules() {
  files="$(cd "$submodule" && grep -rlw mp_module_get_builtin --include='*.c' py extmod shared |
    LC_ALL=C sort | tr '\n' ' ')"
  [ "$files" = "py/builtinimport.c py/objmodule.c " ] ||
    fail "These files look for a built-in module: $files
Read \`micropython_find_module\` in crates/micropython-sys/interface/interface.c. If a new file does an
\`import\`, add it to the renamed files in build.rs. Then write the new list in $0."
  [ "$(git -C "$submodule" hash-object py/builtinimport.c)" = dfdb6e297d702465b6d3c9702e6b144b1a1bdd7f ] ||
    fail "py/builtinimport.c is not the version for which the modules on demand were read.
Read \`micropython_find_module\` and \`micropython_load_path\` in crates/micropython-sys/interface/interface.c.
Then compare them with the new text: the order of the search, each call of \`mp_module_get_builtin\`
and of \`mp_load_method_maybe\`, and their arguments. Then write the new hash in $0."
}

# With the feature `bytecode`, `build.rs` compiles `py/persistentcode.c` with its own options, and gives new
# names to two functions that it calls. The collector has a hash of `py/vm.c` too, for another reason. After
# you read a change, write the new hashes here: git hash-object py/vm.c
check_bytecode() {
  [ "$(cd "$submodule" && git hash-object py/persistentcode.c py/vm.c | tr '\n' ' ')" = \
    "5a22287c6d9ee4d335a580f068b681503cc313c4 ed0ddd693309e39140aa9dbfdcdce344830b4ca2 " ] ||
    fail "py/persistentcode.c or py/vm.c is not the version for which the feature \`bytecode\` was read.
Read crates/micropython-sys/interface/bytecode.c. Then look in the new text of the loader for a function
that calls itself without a check of the stack, for a call that runs Python code or the program, and for
a new use of \`MICROPY_VFS_ROM\`. \`mpy-cross\` makes each opcode: look in the virtual machine for an
opcode, or a part of one, that an option removes. If this option is off without a feature, add it to
\`traced\` in build.rs. Then write the new hashes in $0."
}

# `interface/arguments.c` replaces two functions of `py/runtime.c`, which make a call with `*` or `**`.
check_arguments() {
  [ "$(sed -n '/mp_call_prepare_args_n_kw_var(.*{$/,/^}/p; /^mp_obj_t mp_call_method_n_kw_var(/,/^}/p' \
    "$submodule/py/runtime.c" | git hash-object --stdin)" = bb456ebd40c77c5842444d8fe7df2fcd7fe43997 ] ||
    fail "The functions that make a call with \`*\` or \`**\` changed in py/runtime.c.
Compare crates/micropython-sys/interface/arguments.c with their new text. If they now check the room of
each argument, remove arguments.c. Then write the new hash in $0."
}

[ $# -eq 1 ] || fail "usage: $0 <tag> | --check"
[ -e "$submodule/.git" ] || fail "no submodule. Run: git submodule update --init"
[ -z "$(git -C "$submodule" status --porcelain)" ] || fail "the submodule has local changes"

if [ "$1" = "--check" ]; then
  release="$(sed -n 's/^version = ".*+micropython\.\(.*\)"$/\1/p' "$manifest")"
  [ -n "$release" ] || fail "no release in the version of $manifest"
  tag="v$release"
  expected="$(git -C "$submodule" rev-parse --quiet --verify "refs/tags/$tag^{commit}" || true)"
  if [ -z "$expected" ]; then
    # An annotated tag has a second line, with the commit, after the line of the tag.
    remote="$(git -C "$submodule" ls-remote origin "refs/tags/$tag" "refs/tags/$tag^{}")" ||
      fail "cannot read the tags of MicroPython: the tag $tag is not in the submodule, so this check needs the network"
    expected="$(printf '%s\n' "$remote" | tail -n 1 | cut -f 1)"
  fi
  [ -n "$expected" ] || fail "no tag $tag"
  checkout="$(git -C "$submodule" rev-parse HEAD)"
  recorded="$(git -C "$root" ls-files --stage -- "$path" | cut -d ' ' -f 2)"
  [ "$checkout" = "$expected" ] || fail "the submodule is at $checkout, but $tag is $expected"
  [ "$recorded" = "$expected" ] || fail "the repository records $recorded, but $tag is $expected"
  echo "The submodule is at $tag."
  check_collector
  check_tracebacks
  check_modules
  check_bytecode
  check_arguments
else
  tag="$1"
  case "$tag" in
    v*) ;;
    *) fail "a tag starts with v, such as v1.29.0" ;;
  esac
  git -C "$submodule" fetch --quiet --depth 1 --no-tags origin "refs/tags/$tag:refs/tags/$tag"
  git -C "$submodule" -c advice.detachedHead=false checkout --quiet "$tag"
  sed "s/^\(version = \".*+micropython\.\).*\"$/\1${tag#v}\"/" "$manifest" > "$manifest.new"
  mv "$manifest.new" "$manifest"
  # Each `Cargo.lock` records the version too.
  for workspace in . emulation fuzz webassembly; do
    cargo update --quiet --manifest-path "$root/$workspace/Cargo.toml" --package micropython --package micropython-sys
  done
  git -C "$root" add "$path"
  echo "Updated to $tag. Compare interface/mpconfigport.h with the release notes, compare the"
  echo "file list of Cargo.toml with py/, then run: mise run check"
  echo "Write the version of mpy-cross in tools/compile-bytecode.sh, and run it."
fi

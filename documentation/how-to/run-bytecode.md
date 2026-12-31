# How to run a module as bytecode

`mpy-cross` compiles a Python module on your computer. Your program contains the result, and gives it when a script
imports the module. The parser does not run on the device, and the code, the names and the strings stay in flash. The
module thus needs less heap.

On an emulated Cortex-M4, a module of 43 lines with one class needed 576 bytes of heap as bytecode, and 4,672 bytes
as text.

**Use only bytecode that you made.** MicroPython does not verify bytecode: a file that is damaged, or that an attacker
made, can corrupt the memory of your program.

## 1. Turn on the feature

```sh
cargo add micropython --features bytecode
```

The feature also turns on `dynamic-modules`. See [how to load modules on demand](load-modules-on-demand.md).

## 2. Compile the module

Write `counter.py` in the directory `src` of your program:

```python
def add(a, b):
    return a + b
```

Compile it with the `mpy-cross` of the same release of MicroPython as the crate. With
[uv](https://docs.astral.sh/uv/):

```sh
cd src
uvx --from mpy-cross==1.29.0.post2 mpy-cross counter.py
```

This writes `counter.mpy`. Keep this file in your repository, and make it again after each change of `counter.py`. The
build of your program does not need `mpy-cross`. If `mpy-cross` fails, delete `counter.mpy`: it can contain a part of
the module.

A traceback shows the name of the source file, as you gave it in the command. The option `-s` gives another name.

## 3. Put the file in the program

```rust,ignore
use micropython::Bytecode;

// SAFETY: `counter.mpy` is the unchanged output of `mpy-cross` 1.29.0.
const MODULES: &[(&str, Bytecode)] =
    &[("counter", unsafe { Bytecode::new(include_bytes!("counter.mpy")) })];
```

`Bytecode::new` is `unsafe`, because the crate cannot check the data. With it, you promise that the data is the
complete and unchanged output of `mpy-cross` for this release.

## 4. Give the module to the interpreter

Implement `Host::module`:

```rust
use micropython::{Bytecode, Host, ModuleSource};

struct Console {
    modules: &'static [(&'static str, Bytecode)],
}

impl Host for Console {
    fn write(&mut self, text: &[u8]) {
        print!("{}", String::from_utf8_lossy(text));
    }

    fn module(&mut self, name: &str) -> Option<ModuleSource> {
        let (_, bytecode) = self.modules.iter().find(|(module, _)| *module == name)?;
        Some(ModuleSource::Bytecode(*bytecode))
    }
}
```

Give `Console { modules: MODULES }` to `Interpreter::run`. A script can then use the module:

```python
import counter

print(counter.add(2, 3))
```

## If your program receives the file

A program can receive a module, for example from a network. Before `Bytecode::new`, do these checks:

1. Check a cryptographic signature of the file, with a key that only you have. A checksum finds damage, but it does not
   stop an attacker.
2. Check that the file is for the release of MicroPython in your program. Sign the number of the release together with
   the file, and compare it in your program. The file has only the version of the format, and two releases can have the
   same version.

The data must be `'static`, and must not change while the interpreter exists. Do not erase or write its flash during
this time.

## Rules

- The body of the module runs at its first import. If it raises an exception, the script gets the exception, and the
  next `import` calls `Host::module` again. The same is true after a `MemoryError` or a stop of `Host::poll`.
- Data with a wrong header raises `ValueError`. This is a file for another format, or a file with native code (the
  option `-march`, with a native emitter).
- Without the [feature](../reference/features.md) that the text needs, some code raises an exception: `ValueError` for a
  `float` constant, `OverflowError` for a large integer constant, `NotImplementedError` for a slice. An f-string,
  `async`, `await` and `:=` work as bytecode without `extended-language`.
- A script cannot load bytecode. `import` does not load `.mpy` files of `Host::files`, and `exec` takes text only.

# How to run a script file and import other files

A script can import Python files that your program supplies. The files can be in a file system, in flash or in
memory.

## 1. Turn on the features

```sh
cargo add micropython --features import,sys
```

`import` adds `import` and `Python::run_file`. With `sys`, a script that `run_file` runs imports the files of its own
directory. Without `sys`, `import` looks only for paths from the root: `import helper` asks for `helper.py`, also if
the script file is `app/main.py`.

## 2. Implement the file functions of the host

The interpreter uses `path_kind`, `open`, `read` and `close`. It opens one file at a time. This host has its files in
a table:

```rust
use core::mem::MaybeUninit;

use micropython::{ErrorNumber, Host, Interpreter, Limits, PathKind};

const FILES: &[(&str, &str)] = &[
    ("app/main.py", "import helper\nprint(helper.greeting())"),
    ("app/helper.py", "def greeting():\n    return 'Hello from a file'"),
];

#[derive(Default)]
struct Files {
    /// The part of the open file that the interpreter did not read.
    open: &'static [u8],
    output: Vec<u8>,
}

impl Host for Files {
    fn write(&mut self, text: &[u8]) {
        self.output.extend_from_slice(text);
    }

    fn path_kind(&mut self, path: &str) -> PathKind {
        if FILES.iter().any(|(name, _)| *name == path) {
            PathKind::File
        } else if FILES.iter().any(|(name, _)| {
            name.strip_prefix(path)
                .is_some_and(|rest| rest.starts_with('/'))
        }) {
            PathKind::Directory
        } else {
            PathKind::Missing
        }
    }

    fn open(&mut self, path: &str) -> Result<(), ErrorNumber> {
        let (_, text) = FILES
            .iter()
            .find(|(name, _)| *name == path)
            .ok_or(ErrorNumber::NOT_FOUND)?;
        self.open = text.as_bytes();
        Ok(())
    }

    fn read(&mut self, buffer: &mut [u8]) -> Result<usize, ErrorNumber> {
        let (part, rest) = self.open.split_at(self.open.len().min(buffer.len()));
        buffer[..part.len()].copy_from_slice(part);
        self.open = rest;
        Ok(part.len())
    }

    fn close(&mut self) {
        self.open = &[];
    }
}

fn main() -> Result<(), micropython::SetupError> {
    let mut heap = [MaybeUninit::uninit(); 64 * 1024];
    let mut interpreter = Interpreter::new(&mut heap, Limits::default())?;
    let mut host = Files::default();
    interpreter.run(&mut host, |python| {
        if let Err(error) = python.run_file("app/main.py", &[]) {
            println!("{error}");
        }
    });
    assert_eq!(host.output, b"Hello from a file\n");
    Ok(())
}
```

## 3. Refuse paths that the script must not read

The script chooses the paths that your host receives. A script can change `sys.path` and can pass any text to
`__import__`. So `path_kind` and `open` can get an absolute path, or a path with `..`.

A host with a table, as above, finds only its own files. A host that opens files of a file system must check each
path. For example, this function accepts only a path below the current directory:

```rust
use std::path::{Component, Path};

fn is_below_the_directory(path: &str) -> bool {
    Path::new(path)
        .components()
        .all(|part| matches!(part, Component::Normal(_) | Component::CurDir))
}

assert!(is_below_the_directory("app/./helper.py"));
assert!(!is_below_the_directory("app/../../secret.py"));
assert!(!is_below_the_directory("/etc/secret.py"));
```

The function does not follow symbolic links.

## Result

- `import helper` loads `helper.py`, or the directory `helper`. A directory needs no `__init__.py`.
- Relative imports, such as `from . import sibling`, work in a file of a directory.
- A module stays loaded until the interpreter stops.
- `.mpy` files are not loaded. A module has no `__file__`.
- A file `time.py`, `json.py` or `io.py` replaces the module of this name. `math`, `sys`, `builtins` and your modules
  in Rust come before a file.
- Paths are at most 127 bytes on a 32-bit target, and 255 bytes on a 64-bit target: see [the limits](../reference/limits.md).

The example `desktop` in `crates/micropython/examples/` reads files of the file system. It does not check the paths.

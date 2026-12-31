# How to move from version 0.1 to version 0.2

Version 0.2 changes the traits, one error and the limits. The code of a program needs no change if all these conditions
are true:

- Its `Host` has only `write` and the functions for the time.
- It does not name `Error::Memory`.
- It makes each `Limits` with `Limits::default()` or `..Limits::default()`.
- It does not use `micropython-sys` directly.

## 1. Change the version

```toml
[dependencies]
micropython = "0.2"
```

If your program also has `micropython-sys` as a dependency, change its version to `0.2`.

## 2. Move the files to the trait `Files`

This step is necessary if your `Host` has `path_kind`, `open`, `read` or `close`. These functions are no longer in
`Host`. Implement the trait `Files`, and give it in `Host::files`. The same type can implement both traits.

| Version 0.1, in `Host` | Version 0.2, in `Files` |
| --- | --- |
| `path_kind(path) -> PathKind` | `status(path) -> Result<Status, ErrorNumber>` |
| `PathKind::Missing` | `Err(ErrorNumber::NOT_FOUND)` |
| `open(path) -> Result<(), ErrorNumber>` | `open(path, mode) -> Result<FileNumber, ErrorNumber>` |
| `read(buffer) -> Result<usize, ErrorNumber>` | `read(file, buffer) -> Result<usize, ErrorNumber>` |
| `close()` | `close(file) -> Result<(), ErrorNumber>` |

These four functions have no default. The other functions of `Files` have one.

- If your program has a type with the name `Files`, give it another name.
- Error 11 (`EAGAIN`) is now `ErrorNumber::NOT_READY`. It no longer raises `OSError`: the interpreter calls the function
  again.

For example, this is a host of version 0.1 with one file:

```rust,ignore
impl Host for Program {
    fn write(&mut self, text: &[u8]) { /* ... */ }

    fn path_kind(&mut self, path: &str) -> PathKind {
        if path == "helper.py" { PathKind::File } else { PathKind::Missing }
    }

    fn open(&mut self, path: &str) -> Result<(), ErrorNumber> {
        if path != "helper.py" {
            return Err(ErrorNumber::NOT_FOUND);
        }
        self.rest = HELPER;
        Ok(())
    }

    fn read(&mut self, buffer: &mut [u8]) -> Result<usize, ErrorNumber> {
        let (part, rest) = self.rest.split_at(self.rest.len().min(buffer.len()));
        buffer[..part.len()].copy_from_slice(part);
        self.rest = rest;
        Ok(part.len())
    }
}
```

This is the same host in version 0.2:

```rust
use micropython::{ErrorNumber, FileNumber, Files, Host, OpenMode, PathKind, Status};

const HELPER: &[u8] = b"def greeting():\n    return 'Hello'\n";

struct Program {
    /// The part of the open file that the interpreter did not read.
    rest: &'static [u8],
}

impl Host for Program {
    fn write(&mut self, text: &[u8]) {
        print!("{}", String::from_utf8_lossy(text));
    }

    fn files(&mut self) -> Option<&mut dyn Files> {
        Some(self)
    }
}

impl Files for Program {
    fn status(&mut self, path: &str) -> Result<Status, ErrorNumber> {
        if path != "helper.py" {
            return Err(ErrorNumber::NOT_FOUND);
        }
        Ok(Status {
            kind: PathKind::File,
            size: HELPER.len() as u64,
            modified: None,
        })
    }

    fn open(&mut self, path: &str, _: OpenMode) -> Result<FileNumber, ErrorNumber> {
        if path != "helper.py" {
            return Err(ErrorNumber::NOT_FOUND);
        }
        self.rest = HELPER;
        Ok(FileNumber(0))
    }

    fn read(&mut self, _: FileNumber, buffer: &mut [u8]) -> Result<usize, ErrorNumber> {
        let (part, rest) = self.rest.split_at(self.rest.len().min(buffer.len()));
        buffer[..part.len()].copy_from_slice(part);
        self.rest = rest;
        Ok(part.len())
    }

    fn close(&mut self, _: FileNumber) -> Result<(), ErrorNumber> {
        Ok(())
    }
}
```

`import` opens one file at a time, as in version 0.1. This host can thus ignore the mode and the number of the file. If
you turn on the feature `files`, a script can open many files: see [how to let a script open
files](give-files-to-scripts.md).

## 3. Change `poll` and `read_input`

`Host::poll` gives a `Control`, and `Host::read_input` gives an `Input`.

| Version 0.1 | Version 0.2 |
| --- | --- |
| `ControlFlow::Continue(())` in `poll` | `Control::Continue` |
| `ControlFlow::Break(())` in `poll` | `Control::Stop` |
| `Some(byte)` in `read_input` | `Input::Byte(byte)` |
| `None` in `read_input` | `Input::End` |

If no byte is there yet, `read_input` can now give `Input::NotReady`. A script that waits for input then does not
prevent a stop. To raise `KeyboardInterrupt` in the script, give `Control::Interrupt`: see [how to stop a
script](stop-a-script.md).

## 4. Change the matches of `Error::Memory`

`Error::Memory` now has a `MemoryPlace`: the file and the line at which the heap was full.

| Version 0.1 | Version 0.2 |
| --- | --- |
| The pattern `Error::Memory` | The pattern `Error::Memory(_)` |
| The value `Error::Memory` in a function of a module | `Error::Memory(MemoryPlace::default())` |

`Error::write_traceback` writes the place. If a test compares the text of a `MemoryError`, change this test.

## 5. Complete the limits

`Limits` has the new field `sleep_interval`. If your program gives all the fields, add `..Limits::default()`:

```rust
use micropython::Limits;

let limits = Limits {
    stack: 16 * 1024,
    ..Limits::default()
};
```

## If you use `micropython-sys` directly

The structure `Functions` has new fields and another order. `poll` now returns `CONTINUE`, `INTERRUPT` or `STOP`, and
the functions for files have other arguments and results. Read the comments of `interface/interface.h`, and change your
functions. The compiler does not find these changes:

- `read_input` gives `-1` at the end of the input, and `-11` (`EAGAIN`) if no byte is there.
- The values of `PATH_DIRECTORY` and `PATH_FILE` are different. `PATH_MISSING` does not exist: give the error 2
  (`ENOENT`).
- After the status `MEMORY`, the result can be a cell that has a place and no object. Give it only to
  `micropython_place_name`, `micropython_place_line` and `micropython_release`.

`micropython_enter` has the new argument `sleep_interval`.

## Result

The program compiles with version 0.2. A script needs no change. Version 0.2 also adds features that are off by default:
see [the list of features](../reference/features.md).

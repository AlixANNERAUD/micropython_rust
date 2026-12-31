# How to let a script open files

A script can call `open`, and read and write the files that your program supplies. With the functions of the module
`os`, it can also list, make, remove and rename them.

Two rules apply to each script:

- A script must close its files. Use `with open(...) as file:`.
- An open file belongs to one call of `Interpreter::run`. In the next call, a script cannot use it: a read or a write
  raises `OSError`.

## 1. Turn on the feature

```sh
cargo add micropython --features files
```

## 2. Give the files to the interpreter

Implement the trait `Files`, and give it in `Host::files`. `open` receives the mode, and gives a number for the open
file. The other functions receive this number. This program has one file in memory:

```rust
use core::mem::MaybeUninit;

use micropython::{
    ErrorNumber, FileNumber, Files, Host, Interpreter, Limits, OpenMode, SeekFrom, Status,
};

/// The file `log.txt`. A script opens it one time only.
#[derive(Default)]
struct Log {
    content: Vec<u8>,
    position: usize,
    is_open: bool,
}

impl Host for Log {
    fn write(&mut self, text: &[u8]) {
        print!("{}", String::from_utf8_lossy(text));
    }

    fn files(&mut self) -> Option<&mut dyn Files> {
        Some(self)
    }
}

impl Files for Log {
    // `import` and `os.stat` call this function.
    fn status(&mut self, _: &str) -> Result<Status, ErrorNumber> {
        Err(ErrorNumber::NOT_FOUND)
    }

    fn open(&mut self, path: &str, mode: OpenMode) -> Result<FileNumber, ErrorNumber> {
        if path != "log.txt" || self.is_open {
            return Err(ErrorNumber::NOT_FOUND);
        }
        // A script can only read the log and add text to it.
        if mode.write() && !mode.append() {
            return Err(ErrorNumber::READ_ONLY);
        }
        self.position = if mode.append() { self.content.len() } else { 0 };
        self.is_open = true;
        Ok(FileNumber(0))
    }

    fn read(&mut self, _: FileNumber, buffer: &mut [u8]) -> Result<usize, ErrorNumber> {
        let rest = &self.content[self.position..];
        let count = rest.len().min(buffer.len());
        buffer[..count].copy_from_slice(&rest[..count]);
        self.position += count;
        Ok(count)
    }

    // With `append`, each write goes to the end.
    fn write(&mut self, _: FileNumber, data: &[u8]) -> Result<usize, ErrorNumber> {
        self.content.extend_from_slice(data);
        self.position = self.content.len();
        Ok(data.len())
    }

    fn seek(&mut self, _: FileNumber, position: SeekFrom) -> Result<u64, ErrorNumber> {
        let position = match position {
            SeekFrom::Start(offset) => Some(offset),
            SeekFrom::End(offset) => (self.content.len() as u64).checked_add_signed(offset),
            SeekFrom::Current(offset) => (self.position as u64).checked_add_signed(offset),
        };
        match position {
            Some(position) if position <= self.content.len() as u64 => {
                self.position = position as usize;
                Ok(position)
            }
            _ => Err(ErrorNumber(22)), // The position is not valid.
        }
    }

    fn close(&mut self, _: FileNumber) -> Result<(), ErrorNumber> {
        self.is_open = false;
        Ok(())
    }
}

fn main() -> Result<(), micropython::SetupError> {
    let mut heap = [MaybeUninit::uninit(); 64 * 1024];
    let mut interpreter = Interpreter::new(&mut heap, Limits::default())?;
    let mut host = Log::default();
    interpreter.run(&mut host, |python| {
        let result = python.execute(
            "with open('log.txt', 'a') as file:
    file.write('started\\n')
with open('log.txt') as file:
    for line in file:
        print(line, end='')",
        );
        assert!(result.is_ok());
    });
    // The script can leave a file open.
    host.is_open = false;
    assert_eq!(host.content, b"started\n");
    Ok(())
}
```

The interpreter checks the mode of an open file: `write` receives no call for a file that a script opened with `r`.

`write`, `seek` and `flush` have a default. If your files cannot change, do not implement `write`, and refuse a mode for
which `OpenMode::write` is true.

## 3. Give the functions of `os`

Each function of the module `os` calls one function of `Files`. Implement the ones that your script needs:

| In the script | Functions of `Files` | Without them |
| --- | --- | --- |
| `os.stat` | `status` | It is required |
| `os.listdir`, `os.ilistdir` | `open_directory`, `next_entry`, `close` | `OSError` 95 |
| `os.mkdir`, `os.rmdir` | `create_directory`, `remove_directory` | `OSError` 30 |
| `os.remove`, `os.rename` | `remove_file`, `rename` | `OSError` 30 |

`next_entry` writes one name to the buffer, and gives its length and `PathKind`. `None` is the end. Do not give `.` and
`..`. `close` receives the numbers of files and of directories. Give each open file and each open directory a different
number.

The interpreter closes each directory before the function of the script returns, also after an error. A script cannot
keep one open. After a stop, the interpreter calls `close` one time: a directory stays open if `close` then gives
`NOT_READY`.

## 4. Close what stays open

A script can leave files open, also after an exception. A stop can leave a directory open. When `Interpreter::run`
returns, close all files and directories that are still open.

## 5. Check the paths

A script chooses each path and each mode. If your program opens files of a file system, check the path before you open
it: see [how to import files](import-files.md#3-refuse-paths-that-the-script-must-not-read). Check also the paths of
`status`, `open_directory` and each function that changes a file. A script that can write can also fill the storage.
The crate does not limit the size of a file.

## If a file is not ready

Give `ErrorNumber::NOT_READY`. The interpreter then calls `Host::poll`, and calls the function again. A script that waits
for a file thus does not prevent [a stop](stop-a-script.md).

After an interrupt or a stop, the interpreter does not repeat the call. The next call can have other arguments. Do not
give it the result of the operation that waited. If this operation opened a file or a directory, close it. Only `close` and the
calls of an `import` continue after an interrupt.

## Result

- `open` accepts the modes `r`, `w`, `a` and `x`, each with `b` and `+` if necessary.
- `read`, `readinto`, `readline`, `readlines`, `write`, `seek`, `tell`, `flush`, `close`, `for` and `with` work. See
  [the differences from CPython](../reference/language.md#behaviour-that-differs).
- `os.listdir`, `os.ilistdir`, `os.stat`, `os.mkdir`, `os.remove`, `os.rmdir` and `os.rename` work.
- An error of your functions raises `OSError` with its number.
- The feature `import` uses the same trait, and also calls `status`.

The example `desktop` in `crates/micropython/examples/` implements all functions for the file system. It does not check
the paths.

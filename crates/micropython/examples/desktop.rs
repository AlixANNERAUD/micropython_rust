//! Run a Python script from a file, with its arguments, and exit with its exit code. Control+C raises
//! `KeyboardInterrupt` in the script. If the script did not get it yet, a second one ends the program.
//!
//! ```sh
//! cargo run --example desktop --features import,files,sys,time,input,float -- script.py one two
//! ```

use std::collections::HashMap;
use std::fs::{File, OpenOptions, ReadDir};
use std::io::{Read, Seek, Write};
use std::mem::MaybeUninit;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, sync_channel};
use std::time::{Duration, Instant, SystemTime};

use micropython::{
    Control, ErrorNumber, FileNumber, Files, Host, Input, Interpreter, Limits, OpenMode, PathKind,
    SeekFrom, Status,
};

/// The user pressed Control+C, and the script does not know it yet.
static CONTROL_C: AtomicBool = AtomicBool::new(false);

/// The connection to the operating system.
struct Desktop {
    start: Instant,
    /// The bytes of the input, after the first call of `read_input`.
    input: Option<Receiver<u8>>,
    files: HashMap<u32, File>,
    directories: HashMap<u32, ReadDir>,
    /// The number of the last file or directory that was opened.
    last: u32,
}

impl Desktop {
    fn file(&mut self, file: FileNumber) -> Result<&mut File, ErrorNumber> {
        self.files.get_mut(&file.0).ok_or(ErrorNumber::INPUT_OUTPUT)
    }
}

fn number(error: std::io::Error) -> ErrorNumber {
    error
        .raw_os_error()
        .map_or(ErrorNumber::INPUT_OUTPUT, ErrorNumber)
}

impl Host for Desktop {
    fn write(&mut self, text: &[u8]) {
        let mut output = std::io::stdout();
        // A script cannot handle an error of the output.
        let _ = output.write_all(text).and_then(|()| output.flush());
    }

    fn read_input(&mut self) -> Input {
        // A read of the input waits, and Control+C does not end it. Another thread thus reads.
        let input = self.input.get_or_insert_with(|| {
            let (sender, receiver) = sync_channel(1024);
            std::thread::spawn(move || {
                let mut bytes = std::io::stdin().lock().bytes();
                while let Some(Ok(byte)) = bytes.next() {
                    if sender.send(byte).is_err() {
                        break;
                    }
                }
            });
            receiver
        });
        match input.recv_timeout(Duration::from_millis(10)) {
            Ok(byte) => Input::Byte(byte),
            Err(RecvTimeoutError::Timeout) => Input::NotReady,
            Err(RecvTimeoutError::Disconnected) => Input::End,
        }
    }

    fn files(&mut self) -> Option<&mut dyn Files> {
        Some(self)
    }

    fn monotonic(&mut self) -> u64 {
        self.start.elapsed().as_micros() as u64
    }

    fn wall_clock(&mut self) -> Option<u64> {
        let time = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
        time.ok().map(|time| time.as_secs())
    }

    fn sleep(&mut self, microseconds: u32) {
        std::thread::sleep(Duration::from_micros(microseconds.into()));
    }

    fn poll(&mut self) -> Control {
        if CONTROL_C.swap(false, Ordering::Relaxed) {
            Control::Interrupt
        } else {
            Control::Continue
        }
    }
}

// A script chooses the paths, also outside the directory of the script. A program must check them if it
// does not trust its scripts.
impl Files for Desktop {
    fn status(&mut self, path: &str) -> Result<Status, ErrorNumber> {
        let metadata = std::fs::metadata(path).map_err(number)?;
        let modified = metadata.modified().ok();
        Ok(Status {
            kind: if metadata.is_dir() {
                PathKind::Directory
            } else {
                PathKind::File
            },
            size: metadata.len(),
            modified: modified
                .and_then(|time| time.duration_since(SystemTime::UNIX_EPOCH).ok())
                .map(|time| time.as_secs()),
        })
    }

    fn open(&mut self, path: &str, mode: OpenMode) -> Result<FileNumber, ErrorNumber> {
        let mut file = OpenOptions::new()
            .read(mode.read())
            .write(mode.write())
            .append(mode.append())
            .create(mode.create())
            .create_new(mode.create_new())
            .truncate(mode.truncate())
            .open(path)
            .map_err(number)?;
        if mode.append() {
            file.seek(std::io::SeekFrom::End(0)).map_err(number)?;
        }
        self.last += 1;
        self.files.insert(self.last, file);
        Ok(FileNumber(self.last))
    }

    fn read(&mut self, file: FileNumber, buffer: &mut [u8]) -> Result<usize, ErrorNumber> {
        self.file(file)?.read(buffer).map_err(number)
    }

    fn close(&mut self, file: FileNumber) -> Result<(), ErrorNumber> {
        self.files.remove(&file.0);
        self.directories.remove(&file.0);
        Ok(())
    }

    fn write(&mut self, file: FileNumber, data: &[u8]) -> Result<usize, ErrorNumber> {
        self.file(file)?.write(data).map_err(number)
    }

    fn seek(&mut self, file: FileNumber, position: SeekFrom) -> Result<u64, ErrorNumber> {
        let position = match position {
            SeekFrom::Start(offset) => std::io::SeekFrom::Start(offset),
            SeekFrom::End(offset) => std::io::SeekFrom::End(offset),
            SeekFrom::Current(offset) => std::io::SeekFrom::Current(offset),
        };
        self.file(file)?.seek(position).map_err(number)
    }

    fn flush(&mut self, file: FileNumber) -> Result<(), ErrorNumber> {
        self.file(file)?.flush().map_err(number)
    }

    fn open_directory(&mut self, path: &str) -> Result<FileNumber, ErrorNumber> {
        let directory = std::fs::read_dir(path).map_err(number)?;
        self.last += 1;
        self.directories.insert(self.last, directory);
        Ok(FileNumber(self.last))
    }

    fn next_entry(
        &mut self,
        directory: FileNumber,
        name: &mut [u8],
    ) -> Result<Option<(usize, PathKind)>, ErrorNumber> {
        let directory = self.directories.get_mut(&directory.0);
        let Some(entry) = directory.ok_or(ErrorNumber::INPUT_OUTPUT)?.next() else {
            return Ok(None);
        };
        let entry = entry.map_err(number)?;
        let text = entry.file_name().into_encoded_bytes();
        let too_long = ErrorNumber(36); // `ENAMETOOLONG`
        name.get_mut(..text.len())
            .ok_or(too_long)?
            .copy_from_slice(&text);
        let kind = if entry.path().is_dir() {
            PathKind::Directory
        } else {
            PathKind::File
        };
        Ok(Some((text.len(), kind)))
    }

    fn create_directory(&mut self, path: &str) -> Result<(), ErrorNumber> {
        std::fs::create_dir(path).map_err(number)
    }

    fn remove_file(&mut self, path: &str) -> Result<(), ErrorNumber> {
        std::fs::remove_file(path).map_err(number)
    }

    fn remove_directory(&mut self, path: &str) -> Result<(), ErrorNumber> {
        std::fs::remove_dir(path).map_err(number)
    }

    fn rename(&mut self, from: &str, to: &str) -> Result<(), ErrorNumber> {
        std::fs::rename(from, to).map_err(number)
    }
}

fn main() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let [script, arguments @ ..] = arguments.as_slice() else {
        return Err("usage: desktop <script> [argument]...".into());
    };
    ctrlc::set_handler(|| {
        // One long operation in C, or a file that waits, does not call `poll`.
        if CONTROL_C.swap(true, Ordering::Relaxed) {
            std::process::exit(130);
        }
    })?;

    let mut heap = vec![MaybeUninit::uninit(); 1024 * 1024];
    let limits = Limits {
        stack: 1024 * 1024,
        ..Limits::default()
    };
    let mut interpreter = Interpreter::new(&mut heap, limits)?;
    let mut host = Desktop {
        start: Instant::now(),
        input: None,
        files: HashMap::new(),
        directories: HashMap::new(),
        last: 0,
    };
    let code = interpreter.run(&mut host, |python| {
        let Err(error) = python.run_file(script, arguments) else {
            return 0;
        };
        error.exit_code().unwrap_or_else(|| {
            let mut text = String::new();
            // A `String` accepts all text.
            let _ = error.write_traceback(&mut text);
            eprint!("{text}");
            1
        })
    });
    // As the operating system does, keep the lowest eight bits.
    Ok(ExitCode::from(code as u8))
}

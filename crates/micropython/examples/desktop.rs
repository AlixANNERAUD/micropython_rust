//! Run a Python script from a file, with its arguments, and exit with its exit code.
//!
//! ```sh
//! cargo run --example desktop --features import,sys,time,input,float -- script.py one two
//! ```

use std::fs::File;
use std::io::{Read, Write};
use std::mem::MaybeUninit;
use std::process::ExitCode;
use std::time::{Duration, Instant, SystemTime};

use micropython::{
    ErrorNumber, FileNumber, Files, Host, Interpreter, Limits, OpenMode, PathKind, Status,
};

/// The connection to the operating system.
struct Desktop {
    start: Instant,
    /// `import` opens one file at a time.
    file: Option<File>,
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

    fn read_input(&mut self) -> Option<u8> {
        let mut byte = [0];
        std::io::stdin().read_exact(&mut byte).ok()?;
        Some(byte[0])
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

    fn open(&mut self, path: &str, _: OpenMode) -> Result<FileNumber, ErrorNumber> {
        self.file = Some(File::open(path).map_err(number)?);
        Ok(FileNumber(0))
    }

    fn read(&mut self, _: FileNumber, buffer: &mut [u8]) -> Result<usize, ErrorNumber> {
        let file = self.file.as_mut().ok_or(ErrorNumber::INPUT_OUTPUT)?;
        file.read(buffer).map_err(number)
    }

    fn close(&mut self, _: FileNumber) -> Result<(), ErrorNumber> {
        self.file = None;
        Ok(())
    }
}

fn main() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let [script, arguments @ ..] = arguments.as_slice() else {
        return Err("usage: desktop <script> [argument]...".into());
    };

    let mut heap = vec![MaybeUninit::uninit(); 1024 * 1024];
    let limits = Limits {
        stack: 1024 * 1024,
        ..Limits::default()
    };
    let mut interpreter = Interpreter::new(&mut heap, limits)?;
    let mut host = Desktop {
        start: Instant::now(),
        file: None,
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

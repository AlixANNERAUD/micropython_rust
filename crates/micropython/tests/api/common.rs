//! A host for the tests.

use std::collections::HashMap;
use std::mem::MaybeUninit;
use std::ops::Range;
use std::sync::{Mutex, MutexGuard, PoisonError};

use micropython::*;

/// Only one interpreter can exist, so the tests run one after the other.
static LOCK: Mutex<()> = Mutex::new(());

pub fn lock() -> MutexGuard<'static, ()> {
    LOCK.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The stack of a test thread is larger than this limit.
pub const LIMITS: Limits = Limits {
    stack: 256 * 1024,
    poll_interval: 1,
    sleep_interval: 10_000,
};

#[derive(Default)]
pub struct TestHost {
    pub output: Vec<u8>,
    pub files: HashMap<String, &'static str>,
    /// The number of the open file, and its text that is not read yet.
    pub open: Option<(FileNumber, &'static [u8])>,
    /// The number of files that `open` opened. Each one gets another number.
    pub opened: u32,
    /// The name of each function of `Files` that the interpreter called.
    pub file_calls: Vec<&'static str>,
    /// The functions that wait (those of `Files` and `read_input`), and how many times each call gives
    /// `NOT_READY` first.
    pub not_ready: (Vec<&'static str>, usize),
    /// The number of times that the present call gave `NOT_READY`.
    pub waited: usize,
    /// `status` gives this error.
    pub status_error: Option<ErrorNumber>,
    /// `read` gives at most this number of bytes.
    pub block: Option<usize>,
    /// `read` gives this error.
    pub read_error: Option<ErrorNumber>,
    pub input: Vec<u8>,
    pub slept: u64,
    pub wall_clock: Option<u64>,
    pub polls: usize,
    /// `poll` stops the script after this number of calls.
    pub polls_before_stop: Option<usize>,
    /// `poll` gives `Interrupt` after these numbers of calls.
    pub interrupts: Range<usize>,
}

impl TestHost {
    #[cfg(feature = "import")]
    pub fn with_files(files: &[(&str, &'static str)]) -> Self {
        Self {
            files: files
                .iter()
                .map(|(path, text)| ((*path).to_owned(), *text))
                .collect(),
            ..Self::default()
        }
    }

    pub fn text(&self) -> &str {
        std::str::from_utf8(&self.output).unwrap()
    }

    fn call(&mut self, name: &'static str) -> Result<(), ErrorNumber> {
        self.file_calls.push(name);
        let (functions, count) = &self.not_ready;
        if functions.contains(&name) && self.waited < *count {
            self.waited += 1;
            return Err(ErrorNumber::NOT_READY);
        }
        self.waited = 0;
        Ok(())
    }

    /// The text of the open file. The interpreter must give the number of this file.
    fn opened(&mut self, file: FileNumber) -> &mut &'static [u8] {
        let (number, text) = self.open.as_mut().expect("no file is open");
        assert_eq!(*number, file);
        text
    }
}

impl Host for TestHost {
    fn write(&mut self, text: &[u8]) {
        self.output.extend_from_slice(text);
    }
    fn read_input(&mut self) -> Input {
        if self.call("read_input").is_err() {
            Input::NotReady
        } else if self.input.is_empty() {
            Input::End
        } else {
            Input::Byte(self.input.remove(0))
        }
    }
    fn files(&mut self) -> Option<&mut dyn Files> {
        Some(self)
    }
    fn monotonic(&mut self) -> u64 {
        self.slept
    }
    fn wall_clock(&mut self) -> Option<u64> {
        self.wall_clock
    }
    fn sleep(&mut self, microseconds: u32) {
        self.slept += u64::from(microseconds);
    }
    fn poll(&mut self) -> Control {
        self.polls += 1;
        match self.polls_before_stop {
            Some(count) if self.polls > count => Control::Stop,
            _ if self.interrupts.contains(&(self.polls - 1)) => Control::Interrupt,
            _ => Control::Continue,
        }
    }
}

impl Files for TestHost {
    fn status(&mut self, path: &str) -> Result<Status, ErrorNumber> {
        self.call("status")?;
        if let Some(error) = self.status_error {
            return Err(error);
        }
        let directory = format!("{path}/");
        let kind = if self.files.contains_key(path) {
            PathKind::File
        } else if self.files.keys().any(|name| name.starts_with(&directory)) {
            PathKind::Directory
        } else {
            return Err(ErrorNumber::NOT_FOUND);
        };
        Ok(Status {
            kind,
            size: self.files.get(path).map_or(0, |text| text.len() as u64),
            modified: None,
        })
    }
    fn open(&mut self, path: &str, mode: OpenMode) -> Result<FileNumber, ErrorNumber> {
        self.call("open")?;
        assert!(self.open.is_none(), "a second file is open");
        assert_eq!(mode, OpenMode::READ);
        let text = self.files.get(path).ok_or(ErrorNumber::NOT_FOUND)?;
        self.opened += 1;
        let file = FileNumber(u32::MAX - self.opened);
        self.open = Some((file, text.as_bytes()));
        Ok(file)
    }
    fn read(&mut self, file: FileNumber, buffer: &mut [u8]) -> Result<usize, ErrorNumber> {
        self.call("read")?;
        if let Some(error) = self.read_error {
            return Err(error);
        }
        let block = self.block.unwrap_or(usize::MAX);
        let text = self.opened(file);
        let (part, rest) = text.split_at(text.len().min(buffer.len()).min(block));
        buffer[..part.len()].copy_from_slice(part);
        *text = rest;
        Ok(part.len())
    }
    fn close(&mut self, file: FileNumber) -> Result<(), ErrorNumber> {
        self.call("close")?;
        self.opened(file);
        self.open = None;
        Ok(())
    }
}

pub fn heap(size: usize) -> Vec<MaybeUninit<u8>> {
    vec![MaybeUninit::uninit(); size]
}

/// Run a program with a new interpreter and one module.
pub fn with_module<R>(
    host: &mut TestHost,
    module: &Module<'_>,
    program: impl for<'python> FnOnce(Python<'python>) -> R,
) -> R {
    let _lock = lock();
    let mut heap = heap(256 * 1024);
    let mut interpreter = Interpreter::new(&mut heap, LIMITS).unwrap();
    interpreter.register(module).unwrap();
    interpreter.run(host, program)
}

/// Run a program with a new interpreter.
pub fn with<R>(host: &mut TestHost, program: impl for<'python> FnOnce(Python<'python>) -> R) -> R {
    const EMPTY: Module = Module {
        name: "empty",
        entries: &[],
    };
    with_module(host, &EMPTY, program)
}

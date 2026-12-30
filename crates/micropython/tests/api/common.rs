//! A host for the tests.

use std::collections::HashMap;
use std::mem::MaybeUninit;
use std::ops::ControlFlow;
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
};

#[derive(Default)]
pub struct TestHost {
    pub output: Vec<u8>,
    pub files: HashMap<String, &'static str>,
    /// The text of the open file that is not read yet.
    pub open: Option<&'static [u8]>,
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
}

impl Host for TestHost {
    fn write(&mut self, text: &[u8]) {
        self.output.extend_from_slice(text);
    }
    fn read_input(&mut self) -> Option<u8> {
        (!self.input.is_empty()).then(|| self.input.remove(0))
    }
    fn path_kind(&mut self, path: &str) -> PathKind {
        if self.files.contains_key(path) {
            PathKind::File
        } else if self
            .files
            .keys()
            .any(|name| name.starts_with(&format!("{path}/")))
        {
            PathKind::Directory
        } else {
            PathKind::Missing
        }
    }
    fn open(&mut self, path: &str) -> Result<(), ErrorNumber> {
        assert!(self.open.is_none(), "a second file is open");
        let text = self.files.get(path).ok_or(ErrorNumber::NOT_FOUND)?;
        self.open = Some(text.as_bytes());
        Ok(())
    }
    fn read(&mut self, buffer: &mut [u8]) -> Result<usize, ErrorNumber> {
        if let Some(error) = self.read_error {
            return Err(error);
        }
        let text = self.open.as_mut().expect("no file is open");
        let (part, rest) = text.split_at(
            text.len()
                .min(buffer.len())
                .min(self.block.unwrap_or(usize::MAX)),
        );
        buffer[..part.len()].copy_from_slice(part);
        *text = rest;
        Ok(part.len())
    }
    fn close(&mut self) {
        self.open.take().expect("no file is open");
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
    fn poll(&mut self) -> ControlFlow<()> {
        self.polls += 1;
        match self.polls_before_stop {
            Some(count) if self.polls > count => ControlFlow::Break(()),
            _ => ControlFlow::Continue(()),
        }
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

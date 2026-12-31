//! The small script of the measurements, and a host that has its module.

// Not each program of this package uses each item.
#![allow(dead_code)]

use core::mem::MaybeUninit;

use micropython::{
    ErrorNumber, FileNumber, Files, Host, Interpreter, Limits, OpenMode, PathKind, Status,
};

use crate::platform;

/// The module of the script: 66 lines. Without `import`, the program does not contain it.
const MODULE: &[u8] = if cfg!(feature = "import") {
    include_bytes!("module.py")
} else {
    b""
};

/// The script that needs no module.
pub const SMALL_SCRIPT: &str = "def mean(values):
    total = 0
    for value in values:
        total += value
    return total // len(values)
readings = [20, 22, 19, 25]
print('mean', mean(readings), {'max': max(readings)})";

/// With `import`, the script uses the module.
const SCRIPT: &str = if cfg!(feature = "import") {
    "import module
print(module.report([20, 22, 19, 25]))"
} else {
    SMALL_SCRIPT
};

/// The output goes to the emulator. The one file is `module.py`.
struct Script {
    module: &'static [u8],
    rest: &'static [u8],
}

impl Host for Script {
    fn write(&mut self, text: &[u8]) {
        platform::write(text);
    }

    fn files(&mut self) -> Option<&mut dyn Files> {
        Some(self)
    }
}

impl Files for Script {
    fn status(&mut self, path: &str) -> Result<Status, ErrorNumber> {
        if path != "module.py" {
            return Err(ErrorNumber::NOT_FOUND);
        }
        Ok(Status {
            kind: PathKind::File,
            size: self.module.len() as u64,
            modified: None,
        })
    }

    fn open(&mut self, _: &str, _: OpenMode) -> Result<FileNumber, ErrorNumber> {
        self.rest = self.module;
        Ok(FileNumber(0))
    }

    fn read(&mut self, _: FileNumber, buffer: &mut [u8]) -> Result<usize, ErrorNumber> {
        let count = buffer.len().min(self.rest.len());
        buffer[..count].copy_from_slice(&self.rest[..count]);
        self.rest = &self.rest[count..];
        Ok(count)
    }

    fn close(&mut self, _: FileNumber) -> Result<(), ErrorNumber> {
        Ok(())
    }
}

/// Run the script of the features in a new interpreter. False: it did not start, or the script did
/// not succeed.
pub fn run(heap: &mut [MaybeUninit<u8>], limits: Limits) -> bool {
    run_script(heap, limits, SCRIPT, MODULE)
}

/// As `run`, with a script and the source of its module.
#[inline(never)]
pub fn run_script(
    heap: &mut [MaybeUninit<u8>],
    limits: Limits,
    script: &str,
    module: &'static [u8],
) -> bool {
    let Ok(mut interpreter) = Interpreter::new(heap, limits) else {
        return false;
    };
    let mut host = Script { module, rest: &[] };
    interpreter.run(&mut host, |python| {
        // Without a call, the linker leaves out the functions of a prompt, and `measure.sh` would not
        // count them.
        #[cfg(feature = "interactive")]
        let _ = python
            .needs_more_lines("0")
            .and_then(|_| python.execute_interactive("0"));
        python.execute(script).is_ok()
    })
}

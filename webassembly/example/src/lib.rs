//! A program for a web page that runs Python scripts. `page/worker.js` loads it in a Web Worker,
//! because the page cannot answer while a script runs.

use std::mem::MaybeUninit;
use std::ops::ControlFlow;

use micropython::{
    Arguments, Error, Function, Host, Interpreter, Limits, Module, Object, Python, Value,
};

/// In milliseconds.
const TIME_LIMIT: f64 = 5000.0;

/// In bytes. The page becomes slow when a script prints without an end.
const OUTPUT_LIMIT: usize = 20_000;

// The functions of `page/worker.js`.
#[link(wasm_import_module = "worker")]
unsafe extern "C" {
    /// The time in milliseconds.
    safe fn now() -> f64;
    safe fn show_progress(part: f32);
    fn write(text: *const u8, length: usize);
    fn read_source(text: *mut u8, length: usize);
}

struct Page {
    end: f64,
    output: usize,
}

impl Host for Page {
    fn write(&mut self, text: &[u8]) {
        self.output += text.len();
        // SAFETY: The function reads the text during the call.
        unsafe { write(text.as_ptr(), text.len()) };
    }

    fn poll(&mut self) -> ControlFlow<()> {
        if now() < self.end && self.output < OUTPUT_LIMIT {
            ControlFlow::Continue(())
        } else {
            ControlFlow::Break(())
        }
    }
}

/// Show a number from 0 to 1 in the page.
fn progress<'python>(
    python: Python<'python>,
    arguments: Arguments<'_, 'python>,
) -> Result<Object<'python>, Error<'python>> {
    show_progress(arguments.get(0)?.extract()?);
    python.none()
}

const PAGE: Module = Module {
    name: "page",
    entries: &[("progress", Value::Function(Function(&progress)))],
};

/// Run a script of `length` bytes. Each script has a new interpreter.
#[unsafe(no_mangle)]
extern "C" fn run_script(length: usize) {
    let mut source = vec![0; length];
    // SAFETY: The function writes `length` bytes.
    unsafe { read_source(source.as_mut_ptr(), length) };
    let source = String::from_utf8(source).expect("`TextEncoder` gives UTF-8");

    let mut heap = vec![MaybeUninit::uninit(); 1024 * 1024];
    let limits = Limits {
        // The largest limit that has an effect on WebAssembly.
        stack: 48 * 1024,
        ..Limits::default()
    };
    let mut interpreter = Interpreter::new(&mut heap, limits).expect("the last one ended");
    interpreter
        .register(&PAGE)
        .expect("the heap has space for one module");
    let mut page = Page {
        end: now() + TIME_LIMIT,
        output: 0,
    };
    interpreter.run(&mut page, |mut python| {
        if let Err(error) = python.execute(&source) {
            // This fails only in a function of the host.
            let _ = error.write_traceback(&mut python);
        }
    });
}

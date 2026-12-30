//! Runs random source text in a small interpreter. Then the interpreter, or a new one, must still
//! run a simple script.
//!
//! The last byte of the input selects the size of the heap. The other bytes are the script, which
//! can use the module `host` without an `import`. They are also the file `module.py` and the input of
//! `input()`. For an odd last byte, the script runs as this file.

#![no_main]

use core::fmt::{self, Write};
use core::mem::MaybeUninit;
use core::ops::ControlFlow;

use libfuzzer_sys::fuzz_target;
use micropython::*;

/// A newline as the last byte, as in the files of the corpus, gives this heap. Another byte gives a
/// smaller one, down to about 2 KB.
const LARGEST_HEAP: usize = 64 * 1024;
/// A new interpreter with at least this heap has space for the simple script.
const ENOUGH_HEAP: usize = 8 * 1024;
/// The number of calls of `poll` that a script gets before it stops.
const POLLS: u32 = 2000;

struct Script<'input> {
    source: &'input [u8],
    input: &'input [u8],
    file: &'input [u8],
    polls: u32,
    clock: u64,
}

impl Host for Script<'_> {
    fn write(&mut self, _: &[u8]) {}

    fn read_input(&mut self) -> Option<u8> {
        let (&byte, rest) = self.input.split_first()?;
        self.input = rest;
        Some(byte)
    }

    fn files(&mut self) -> Option<&mut dyn Files> {
        Some(self)
    }

    fn monotonic(&mut self) -> u64 {
        self.clock += 1;
        self.clock
    }

    fn wall_clock(&mut self) -> Option<u64> {
        Some(1_800_000_000)
    }

    fn sleep(&mut self, microseconds: u32) {
        self.clock += u64::from(microseconds);
    }

    fn poll(&mut self) -> ControlFlow<()> {
        match self.polls.checked_sub(1) {
            Some(polls) => {
                self.polls = polls;
                ControlFlow::Continue(())
            }
            None => ControlFlow::Break(()),
        }
    }
}

impl Files for Script<'_> {
    fn status(&mut self, path: &str) -> Result<Status, ErrorNumber> {
        if path != "module.py" {
            return Err(ErrorNumber::NOT_FOUND);
        }
        Ok(Status {
            kind: PathKind::File,
            size: self.source.len() as u64,
            modified: None,
        })
    }

    fn open(&mut self, _: &str, _: OpenMode) -> Result<FileNumber, ErrorNumber> {
        self.file = self.source;
        Ok(FileNumber(0))
    }

    fn read(&mut self, _: FileNumber, buffer: &mut [u8]) -> Result<usize, ErrorNumber> {
        let (part, rest) = self.file.split_at(self.file.len().min(buffer.len()));
        buffer[..part.len()].copy_from_slice(part);
        self.file = rest;
        Ok(part.len())
    }

    fn close(&mut self, _: FileNumber) -> Result<(), ErrorNumber> {
        Ok(())
    }
}

/// Discards text. The interpreter still makes it.
struct Discard;

impl Write for Discard {
    fn write_str(&mut self, _: &str) -> fmt::Result {
        Ok(())
    }
}

type Outcome<'python> = Result<Object<'python>, Error<'python>>;

/// `host.call(function, argument, ...)`: Python calls Rust, and Rust calls Python.
fn call<'python>(_: Python<'python>, arguments: Arguments<'_, 'python>) -> Outcome<'python> {
    let function = arguments.get(0)?;
    let rest = (1..arguments.count())
        .map(|index| arguments.get(index))
        .collect::<Result<Vec<_>, _>>()?;
    let rest: Vec<&dyn ToObject<'python>> = rest.iter().map(|object| object as _).collect();
    function.call(&rest)
}

/// `host.convert(value)`: uses the value in each way, and makes new objects from it.
fn convert<'python>(
    python: Python<'python>,
    arguments: Arguments<'_, 'python>,
) -> Outcome<'python> {
    let value = arguments.get(0)?;
    let _ = write!(Discard, "{value}{value:?}{}", value.type_name());
    let _ = (value.extract::<i64>(), value.extract::<bool>());
    let _ = (value.extract::<f32>(), value.length(), value.item(0));
    let _ = (value.attribute("real"), value.set_item(0, &value));
    let text = python.object(value.as_str())?;
    let bytes = python.object(value.as_bytes())?;
    // A limit, because this loop does not call `poll` for each iterator.
    let items = value.iterate()?.take(16).collect::<Result<Vec<_>, _>>()?;
    let tuple = python.tuple(&items)?;
    python.dictionary([(python.object(items.len())?, tuple), (text, bytes)])
}

/// `host.run(source)`: runs source text while another script runs.
fn run<'python>(python: Python<'python>, arguments: Arguments<'_, 'python>) -> Outcome<'python> {
    let source = arguments.get(0)?;
    python.execute(source.extract()?)?;
    match python.global("result")? {
        Some(result) => Ok(result),
        None => python.none(),
    }
}

const HOST: Module = Module {
    name: "host",
    entries: &[
        ("call", Value::Function(Function(&call))),
        ("convert", Value::Function(Function(&convert))),
        ("run", Value::Function(Function(&run))),
        ("number", Value::Integer(-7)),
        ("ratio", Value::Float(0.5)),
        ("name", Value::Text("host")),
    ],
};

/// `None`: the heap is too small for the interpreter and its module.
fn start(heap: &mut [MaybeUninit<u8>]) -> Option<Interpreter<'_>> {
    let limits = Limits {
        poll_interval: 1,
        ..Limits::default()
    };
    let mut interpreter = Interpreter::new(heap, limits).ok()?;
    interpreter.register(&HOST).ok()?;
    Some(interpreter)
}

/// Run a simple script. `false`: the heap is full. It can use no name, because the script before
/// it can give each name another value.
fn works(interpreter: &mut Interpreter<'_>, host: &mut Script<'_>) -> bool {
    host.polls = POLLS;
    interpreter.run(host, |python| {
        match python
            .evaluate("(lambda value: value + 1)(1)")
            .and_then(|object| object.extract::<i32>())
        {
            Ok(2) => true,
            Err(Error::Memory(_)) => false,
            other => panic!("the interpreter is not usable: {other:?}"),
        }
    })
}

fuzz_target!(|data: &[u8]| {
    let Some((&selector, source)) = data.split_last() else {
        return;
    };
    let text = String::from_utf8_lossy(source);
    // A heap of the exact size, so that AddressSanitizer finds an access after its end.
    let size = LARGEST_HEAP - usize::from(selector ^ b'\n') * 248;
    let mut heap = vec![MaybeUninit::uninit(); size];
    let Some(mut interpreter) = start(&mut heap) else {
        // Without this check, each input passes without a run if `ASAN_OPTIONS` does not have
        // `detect_stack_use_after_return=0`: the interpreter needs the real stack.
        assert!(
            size < ENOUGH_HEAP,
            "the interpreter does not start: see `mise run fuzz`"
        );
        return;
    };
    let mut host = Script {
        source,
        input: source,
        file: &[],
        polls: POLLS,
        clock: 0,
    };
    interpreter.run(&mut host, |python| {
        // Without this line, the random scripts almost never reach the functions of the module.
        let _ = python.execute("import host");
        let outcome = if selector % 2 == 0 {
            python.execute(&text)
        } else {
            python.run_file("module.py", &["argument"])
        };
        if let Err(error) = outcome {
            let _ = write!(Discard, "{error}{}", error.exit_code().unwrap_or_default());
            let _ = error.write_traceback(&mut Discard);
        }
    });
    if !works(&mut interpreter, &mut host) {
        drop(interpreter);
        let mut interpreter = start(&mut heap).expect("a new interpreter starts");
        assert!(
            works(&mut interpreter, &mut host) || size < ENOUGH_HEAP,
            "no memory in a new interpreter"
        );
    }
});

//! Runs random source text in a small interpreter. Then the interpreter, or a new one, must still
//! run a simple script.
//!
//! The last byte of the input selects the size of the heap. The other bytes are the script, which
//! can use the module `host` without an `import`, and the objects of `host.thing`. They are also
//! the file `module.py`, the input of `input()`, the source of the random bytes and the environment
//! variable `SCRIPT`. For an odd last byte, the script runs as this file. For a last byte that is a
//! multiple of 4, it runs line by line, as at a prompt. The host also gives the module `lazy` at its
//! import, and the module `counter` as bytecode.
//!
//! The host also has a network: a socket receives the bytes of the input.
//!
//! A null byte ends the script. Each byte after it is the number of calls of `poll` before the next
//! `KeyboardInterrupt`.

#![no_main]

use core::fmt::{self, Write};
use core::mem::MaybeUninit;
use core::net::{IpAddr, SocketAddr};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};

use libfuzzer_sys::fuzz_target;
use micropython::*;

/// A newline as the last byte, as in the files of the corpus, gives this heap. Another byte gives a
/// smaller one, down to about 2 KB.
const LARGEST_HEAP: usize = 64 * 1024;
/// A new interpreter with at least this heap has space for the simple script.
const ENOUGH_HEAP: usize = 8 * 1024;
/// The number of calls of `poll` that a script gets before it stops.
const POLLS: u32 = 2000;
/// The limits of the files that a script writes.
const MOST_FILES: usize = 8;
const LARGEST_FILE: usize = 64 * 1024;

struct Script<'input> {
    source: &'input [u8],
    input: &'input [u8],
    files: HashMap<String, Vec<u8>>,
    /// The directories that the script made. The tree is flat: each directory is empty.
    directories: HashSet<String>,
    /// The path and the position of each open file.
    open: HashMap<u32, (String, usize)>,
    /// The names that each open directory did not give yet.
    listings: HashMap<u32, Vec<String>>,
    sockets: HashSet<u32>,
    opened: u32,
    polls: u32,
    /// The numbers of calls of `poll` before each interrupt.
    interrupts: &'input [u8],
    /// The number of calls since the last interrupt.
    calls: u8,
    clock: u64,
}

impl Host for Script<'_> {
    fn write(&mut self, _: &[u8]) {}

    fn read_input(&mut self) -> Input {
        if self.wait().is_err() {
            return Input::NotReady;
        }
        let Some((&byte, rest)) = self.input.split_first() else {
            return Input::End;
        };
        self.input = rest;
        Input::Byte(byte)
    }

    fn files(&mut self) -> Option<&mut dyn Files> {
        Some(self)
    }

    fn sockets(&mut self) -> Option<&mut dyn Sockets> {
        Some(self)
    }

    fn random(&mut self, buffer: &mut [u8]) -> Result<(), ErrorNumber> {
        self.wait()?;
        let &first = self.source.first().ok_or(ErrorNumber::NOT_SUPPORTED)?;
        buffer.fill(first);
        Ok(())
    }

    fn module(&mut self, name: &str) -> Option<ModuleSource> {
        match name {
            "lazy" => Some(ModuleSource::Rust(&HOST)),
            "counter" => Some(ModuleSource::Bytecode(COUNTER)),
            _ => None,
        }
    }

    fn environment_variable(&mut self, name: &str) -> Option<&str> {
        (name == "SCRIPT")
            .then(|| core::str::from_utf8(self.source).ok())
            .flatten()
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

    fn poll(&mut self) -> Control {
        let Some(polls) = self.polls.checked_sub(1) else {
            return Control::Stop;
        };
        self.polls = polls;
        match self.interrupts.split_first() {
            Some((&first, rest)) if first == self.calls => {
                (self.interrupts, self.calls) = (rest, 0);
                Control::Interrupt
            }
            _ => {
                self.calls = self.calls.wrapping_add(1);
                Control::Continue
            }
        }
    }
}

impl Script<'_> {
    /// Each `NOT_READY` causes a call of `poll`, so the next call of the same function does not wait.
    fn wait(&self) -> Result<(), ErrorNumber> {
        if self.polls.is_multiple_of(4) {
            return Err(ErrorNumber::NOT_READY);
        }
        Ok(())
    }

    fn open_file(&mut self, file: FileNumber) -> Result<(&mut Vec<u8>, &mut usize), ErrorNumber> {
        self.wait()?;
        let (path, position) = self.open.get_mut(&file.0).expect("the file is not open");
        // A script can remove or rename a file that is open.
        let content = self.files.get_mut(path).ok_or(ErrorNumber::NOT_FOUND)?;
        Ok((content, position))
    }
}

impl Files for Script<'_> {
    fn status(&mut self, path: &str) -> Result<Status, ErrorNumber> {
        self.wait()?;
        let (kind, size) = match self.files.get(path) {
            Some(content) => (PathKind::File, content.len() as u64),
            None if self.directories.contains(path) => (PathKind::Directory, 0),
            None => return Err(ErrorNumber::NOT_FOUND),
        };
        Ok(Status {
            kind,
            size,
            modified: self.source.first().map(|&byte| u64::from(byte) << 56),
        })
    }

    fn open(&mut self, path: &str, mode: OpenMode) -> Result<FileNumber, ErrorNumber> {
        self.wait()?;
        let is_full = self.files.len() >= MOST_FILES;
        match self.files.get_mut(path) {
            Some(_) if mode.create_new() => return Err(ErrorNumber(17)),
            Some(content) if mode.truncate() => content.clear(),
            Some(_) => {}
            None if mode.create() && !is_full => {
                self.files.insert(path.to_owned(), Vec::new());
            }
            None => return Err(ErrorNumber::NOT_FOUND),
        }
        let position = if mode.append() {
            self.files[path].len()
        } else {
            0
        };
        self.opened += 1;
        self.open.insert(self.opened, (path.to_owned(), position));
        Ok(FileNumber(self.opened))
    }

    fn read(&mut self, file: FileNumber, buffer: &mut [u8]) -> Result<usize, ErrorNumber> {
        let (content, position) = self.open_file(file)?;
        let rest = content.get(*position..).unwrap_or_default();
        let count = rest.len().min(buffer.len());
        buffer[..count].copy_from_slice(&rest[..count]);
        *position += count;
        Ok(count)
    }

    fn close(&mut self, file: FileNumber) -> Result<(), ErrorNumber> {
        self.wait()?;
        let was_open =
            self.open.remove(&file.0).is_some() || self.listings.remove(&file.0).is_some();
        assert!(was_open, "the file is not open");
        Ok(())
    }

    fn write(&mut self, file: FileNumber, data: &[u8]) -> Result<usize, ErrorNumber> {
        let (content, position) = self.open_file(file)?;
        let end = LARGEST_FILE.min(position.saturating_add(data.len()));
        let count = end.saturating_sub(*position);
        if count > 0 {
            content.resize(content.len().max(end), 0);
            content[*position..end].copy_from_slice(&data[..count]);
            *position = end;
        }
        Ok(count)
    }

    fn seek(&mut self, file: FileNumber, position: SeekFrom) -> Result<u64, ErrorNumber> {
        let (content, present) = self.open_file(file)?;
        let reached = match position {
            SeekFrom::Start(offset) => Some(offset),
            SeekFrom::End(offset) => (content.len() as u64).checked_add_signed(offset),
            SeekFrom::Current(offset) => (*present as u64).checked_add_signed(offset),
        };
        let reached = reached.ok_or(ErrorNumber(22))?;
        *present = reached as usize;
        Ok(reached)
    }

    fn flush(&mut self, file: FileNumber) -> Result<(), ErrorNumber> {
        self.open_file(file).map(drop)
    }

    fn open_directory(&mut self, _: &str) -> Result<FileNumber, ErrorNumber> {
        self.wait()?;
        let names = self
            .files
            .keys()
            .chain(&self.directories)
            .cloned()
            .collect();
        self.opened += 1;
        self.listings.insert(self.opened, names);
        Ok(FileNumber(self.opened))
    }

    fn next_entry(
        &mut self,
        directory: FileNumber,
        name: &mut [u8],
    ) -> Result<Option<(usize, PathKind)>, ErrorNumber> {
        self.wait()?;
        let names = self.listings.get_mut(&directory.0).expect("not open");
        let Some(text) = names.pop() else {
            return Ok(None);
        };
        // The length of a name that does not fit is not correct.
        let count = text.len().min(name.len());
        name[..count].copy_from_slice(&text.as_bytes()[..count]);
        Ok(Some((text.len(), PathKind::File)))
    }

    fn create_directory(&mut self, path: &str) -> Result<(), ErrorNumber> {
        self.wait()?;
        let is_full = self.directories.len() >= MOST_FILES;
        if is_full || self.files.contains_key(path) || !self.directories.insert(path.to_owned()) {
            return Err(ErrorNumber(17));
        }
        Ok(())
    }

    fn remove_file(&mut self, path: &str) -> Result<(), ErrorNumber> {
        self.wait()?;
        self.files.remove(path).ok_or(ErrorNumber::NOT_FOUND)?;
        Ok(())
    }

    fn remove_directory(&mut self, path: &str) -> Result<(), ErrorNumber> {
        self.wait()?;
        let removed = self.directories.remove(path);
        removed.then_some(()).ok_or(ErrorNumber::NOT_FOUND)
    }

    fn rename(&mut self, from: &str, to: &str) -> Result<(), ErrorNumber> {
        self.wait()?;
        let content = self.files.remove(from).ok_or(ErrorNumber::NOT_FOUND)?;
        self.files.insert(to.to_owned(), content);
        Ok(())
    }
}

impl Script<'_> {
    fn socket(&mut self, socket: SocketNumber) -> Result<(), ErrorNumber> {
        self.wait()?;
        assert!(self.sockets.contains(&socket.0), "the socket is not open");
        Ok(())
    }

    /// An address of the other side, of each length, from the input.
    fn peer(&self) -> SocketAddr {
        let mut bytes = [0xff; 16];
        let count = self.input.len().min(16);
        bytes[..count].copy_from_slice(&self.input[..count]);
        let address = if count % 2 == 0 {
            IpAddr::from(bytes)
        } else {
            IpAddr::from([bytes[0], bytes[1], bytes[2], bytes[3]])
        };
        SocketAddr::new(address, u16::from_le_bytes([bytes[4], bytes[5]]))
    }
}

impl Sockets for Script<'_> {
    fn open(&mut self, _: SocketKind) -> Result<SocketNumber, ErrorNumber> {
        self.wait()?;
        self.opened += 1;
        self.sockets.insert(self.opened);
        Ok(SocketNumber(self.opened))
    }

    fn connect(&mut self, socket: SocketNumber, _: &str, port: u16) -> Result<(), ErrorNumber> {
        self.socket(socket)?;
        if port == 0 {
            return Err(ErrorNumber(111));
        }
        Ok(())
    }

    fn send(&mut self, socket: SocketNumber, data: &[u8]) -> Result<usize, ErrorNumber> {
        self.socket(socket)?;
        // Some calls send a part, and some give a number that is not possible.
        Ok(match self.polls % 7 {
            0 => data.len() + 1,
            1 => data.len().min(3),
            _ => data.len(),
        })
    }

    fn receive(&mut self, socket: SocketNumber, buffer: &mut [u8]) -> Result<usize, ErrorNumber> {
        self.socket(socket)?;
        let block = if self.polls % 7 == 1 { 3 } else { usize::MAX };
        let count = buffer.len().min(self.input.len()).min(block);
        buffer[..count].copy_from_slice(&self.input[..count]);
        self.input = &self.input[count..];
        Ok(count)
    }

    fn close(&mut self, socket: SocketNumber) -> Result<(), ErrorNumber> {
        self.socket(socket)?;
        self.sockets.remove(&socket.0);
        Ok(())
    }

    fn bind(&mut self, socket: SocketNumber, _: &str, port: u16) -> Result<(), ErrorNumber> {
        self.socket(socket)?;
        if port == 0 {
            return Err(ErrorNumber(98));
        }
        Ok(())
    }

    fn listen(&mut self, socket: SocketNumber, _: u32) -> Result<(), ErrorNumber> {
        self.socket(socket)
    }

    fn accept(&mut self, socket: SocketNumber) -> Result<(SocketNumber, SocketAddr), ErrorNumber> {
        self.socket(socket)?;
        let peer = self.peer();
        Ok((Sockets::open(self, SocketKind::Stream)?, peer))
    }

    fn send_to(
        &mut self,
        socket: SocketNumber,
        data: &[u8],
        _: &str,
        _: u16,
    ) -> Result<usize, ErrorNumber> {
        self.send(socket, data)
    }

    fn receive_from(
        &mut self,
        socket: SocketNumber,
        buffer: &mut [u8],
    ) -> Result<(usize, SocketAddr), ErrorNumber> {
        let count = self.receive(socket, buffer)?;
        Ok((count, self.peer()))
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

/// The turns that `__next__` has left for this input. Without a limit, `sum` of an object does not end.
static TURNS: AtomicUsize = AtomicUsize::new(0);

static THING: Class = Class {
    name: "Thing",
    entries: &[
        ("apply", Member::method(&apply)),
        ("number", Member::method(&get)),
        ("__enter__", Member::method(&enter)),
        ("__exit__", Member::method(&exit)),
        ("__next__", Member::method(&next)),
        ("size", Member::Integer(1)),
    ],
};

/// `host.thing(number)`
fn thing<'python>(python: Python<'python>, arguments: Arguments<'_, 'python>) -> Outcome<'python> {
    python.instance(&THING, arguments.get(0)?.extract()?)
}

/// `thing.apply(function)`: a method that calls Python with its object.
fn apply<'python>(_: Python<'python>, arguments: Arguments<'_, 'python>) -> Outcome<'python> {
    arguments.get(1)?.call(&[&arguments.get(0)?])
}

fn get<'python>(python: Python<'python>, arguments: Arguments<'_, 'python>) -> Outcome<'python> {
    python.object(arguments.get(0)?.number(&THING)?)
}

fn enter<'python>(python: Python<'python>, arguments: Arguments<'_, 'python>) -> Outcome<'python> {
    python.object(&arguments.get(0)?)
}

/// An object with an odd number suppresses the exception.
fn exit<'python>(python: Python<'python>, arguments: Arguments<'_, 'python>) -> Outcome<'python> {
    python.object(arguments.get(0)?.number(&THING)? % 2 == 1)
}

fn next<'python>(python: Python<'python>, arguments: Arguments<'_, 'python>) -> Outcome<'python> {
    let number = arguments.get(0)?.number(&THING)?;
    TURNS
        .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |turns| {
            turns.checked_sub(1)
        })
        .map_err(|_| python.error(ExceptionKind::StopIteration, ""))?;
    python.object(number)
}

const HOST: Module = Module {
    name: "host",
    entries: &[
        ("call", Value::Function(Function(&call))),
        ("convert", Value::Function(Function(&convert))),
        ("run", Value::Function(Function(&run))),
        ("thing", Value::Function(Function(&thing))),
        ("number", Value::Integer(-7)),
        ("ratio", Value::Float(0.5)),
        ("name", Value::Text("host")),
    ],
};

// SAFETY: `tools/compile-bytecode.sh` makes the file with `mpy-cross`.
const COUNTER: Bytecode = unsafe {
    Bytecode::new(include_bytes!(
        "../../crates/micropython/tests/api/bytecode/counter.mpy"
    ))
};

/// Run the text as a program with a prompt does.
fn prompt(mut python: Python<'_>, text: &str) {
    let mut statement = String::new();
    for line in text.split('\n') {
        statement.push_str(line);
        if python.needs_more_lines(&statement).unwrap_or(false) {
            statement.push('\n');
        } else {
            if let Err(error) = python.execute_interactive(&statement) {
                let _ = error.write_traceback(&mut python);
            }
            statement.clear();
        }
    }
    let _ = python.execute_interactive(&statement);
}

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
    host.interrupts = &[];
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
    let end = source.iter().position(|&byte| byte == 0);
    let (source, interrupts) = source.split_at(end.unwrap_or(source.len()));
    let text = String::from_utf8_lossy(source);
    TURNS.store(100, Ordering::Relaxed);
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
        files: HashMap::from([("module.py".to_owned(), source.to_vec())]),
        directories: HashSet::new(),
        open: HashMap::new(),
        listings: HashMap::new(),
        sockets: HashSet::new(),
        opened: 0,
        polls: POLLS,
        interrupts: interrupts.get(1..).unwrap_or_default(),
        calls: 0,
        clock: 0,
    };
    interpreter.run(&mut host, |python| {
        // Without this line, the random scripts almost never reach the functions of the module.
        let _ = python.execute("import host");
        if selector % 4 == 0 {
            return prompt(python, &text);
        }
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

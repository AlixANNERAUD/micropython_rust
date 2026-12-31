//! The safe API of `micropython` on an emulated microcontroller.
//!
//! Each test prints one line that starts with `pass` or `FAIL`. The exit code of the emulator is 0
//! if all tests passed. A panic also gives a `FAIL` line, and the code 2. On Arm and RISC-V, a
//! processor fault gives a `FAIL` line and the code 3. On Xtensa, the startup of the toolchain
//! prints `PANIC:` for a fault, and gives the code 1.

#![no_std]
#![no_main]
// Only for the startup of Xtensa, whose toolchain is not a stable release.
#![cfg_attr(target_arch = "xtensa", feature(asm_experimental_arch))]

#[cfg(target_arch = "xtensa")]
mod jump;
mod platform;
mod text;

use core::hint::black_box;
use core::mem::MaybeUninit;
use core::net::SocketAddr;
use core::sync::atomic::{AtomicU32, Ordering};

use micropython::*;

use platform::println;
use text::Text;

/// The line of the check that failed.
type Check = Result<(), u32>;

macro_rules! check {
    ($condition:expr) => {
        if !$condition {
            return Err(line!());
        }
    };
}

/// The value of a result. An error is printed, and it is a failed check.
macro_rules! ok {
    ($result:expr) => {
        match $result {
            Ok(value) => value,
            Err(error) => {
                println!("{error}");
                return Err(line!());
            }
        }
    };
}

/// The output of a script, and the calls of `poll`.
struct Console {
    output: Text,
    /// `poll` stops the script after this number of calls.
    polls_left: u32,
    /// `poll` gives `Interrupt` when this number of calls is left.
    interrupt: Option<u32>,
}

impl Console {
    fn new() -> Self {
        Self {
            output: Text::new(),
            polls_left: u32::MAX,
            interrupt: None,
        }
    }
}

impl Host for Console {
    fn write(&mut self, text: &[u8]) {
        self.output.push(text);
    }

    fn random(&mut self, buffer: &mut [u8]) -> Result<(), ErrorNumber> {
        buffer.fill(7);
        Ok(())
    }

    fn environment_variable(&mut self, name: &str) -> Option<&str> {
        (name == "BOARD").then_some("emulated")
    }

    fn module(&mut self, name: &str) -> Option<ModuleSource> {
        match name {
            "lazy" => Some(ModuleSource::Rust(&NEST)),
            "counter" => Some(ModuleSource::Bytecode(COUNTER_AND_OBJECTS[0])),
            "objects" => Some(ModuleSource::Bytecode(COUNTER_AND_OBJECTS[1])),
            _ => None,
        }
    }

    fn poll(&mut self) -> Control {
        match self.polls_left.checked_sub(1) {
            Some(left) => {
                self.polls_left = left;
                if self.interrupt == Some(left) {
                    Control::Interrupt
                } else {
                    Control::Continue
                }
            }
            None => Control::Stop,
        }
    }
}

/// One file in memory.
struct OneFile {
    content: [u8; 16],
    length: usize,
    position: u64,
    output: Text,
}

impl Host for OneFile {
    fn write(&mut self, text: &[u8]) {
        self.output.push(text);
    }

    fn files(&mut self) -> Option<&mut dyn Files> {
        Some(self)
    }
}

impl OneFile {
    /// The part of `content` between the position and `end`.
    fn part(&mut self, end: usize, count: usize) -> &mut [u8] {
        let start = usize::try_from(self.position).unwrap_or(end).min(end);
        let count = count.min(end - start);
        self.position += count as u64;
        &mut self.content[start..start + count]
    }
}

impl Files for OneFile {
    fn status(&mut self, path: &str) -> Result<Status, ErrorNumber> {
        // `import os` also asks for a file of this name.
        if path != "file" {
            return Err(ErrorNumber::NOT_FOUND);
        }
        Ok(Status {
            kind: PathKind::File,
            size: self.length as u64,
            modified: Some(1 << 40),
        })
    }

    fn open(&mut self, _: &str, _: OpenMode) -> Result<FileNumber, ErrorNumber> {
        self.position = 0;
        Ok(FileNumber(u32::MAX))
    }

    fn read(&mut self, _: FileNumber, buffer: &mut [u8]) -> Result<usize, ErrorNumber> {
        let part = self.part(self.length, buffer.len());
        buffer[..part.len()].copy_from_slice(part);
        Ok(part.len())
    }

    fn close(&mut self, file: FileNumber) -> Result<(), ErrorNumber> {
        self.flush(file)
    }

    fn write(&mut self, _: FileNumber, data: &[u8]) -> Result<usize, ErrorNumber> {
        let part = self.part(self.content.len(), data.len());
        part.copy_from_slice(&data[..part.len()]);
        let count = part.len();
        self.length = self.length.max(self.position as usize);
        Ok(count)
    }

    fn seek(&mut self, _: FileNumber, position: SeekFrom) -> Result<u64, ErrorNumber> {
        let position = match position {
            SeekFrom::Start(offset) => Some(offset),
            SeekFrom::End(offset) => (self.length as u64).checked_add_signed(offset),
            SeekFrom::Current(offset) => self.position.checked_add_signed(offset),
        };
        self.position = position.ok_or(ErrorNumber(22))?;
        Ok(self.position)
    }

    fn flush(&mut self, file: FileNumber) -> Result<(), ErrorNumber> {
        if file == FileNumber(u32::MAX) {
            Ok(())
        } else {
            Err(ErrorNumber(9))
        }
    }
}

/// The stack is larger than the default, for the tests with deep calls.
const LIMITS: Limits = Limits {
    stack: 32 * 1024,
    poll_interval: 16,
    sleep_interval: 10_000,
};

type Heap = [MaybeUninit<u8>];

type Test = (&'static str, fn(&mut Heap) -> Check);

/// Start an interpreter with the module `nest`, and run `program` in it.
fn with(
    heap: &mut Heap,
    console: &mut Console,
    program: impl for<'python> FnOnce(Python<'python>) -> Check,
) -> Check {
    let mut interpreter = ok!(Interpreter::new(heap, LIMITS));
    ok!(interpreter.register(&NEST));
    interpreter.run(console, program)
}

// The module `nest`: Rust functions between two levels of Python.

/// The number of Rust functions that received `Error::Abort`.
static ABORTS: AtomicU32 = AtomicU32::new(0);

/// `nest.call(function)`
fn call<'python>(
    _: Python<'python>,
    arguments: Arguments<'_, 'python>,
) -> Result<Object<'python>, Error<'python>> {
    let result = arguments.get(0)?.call(&[]);
    if matches!(result, Err(Error::Abort)) {
        ABORTS.fetch_add(1, Ordering::Relaxed);
    }
    result
}

/// `nest.hold(text, list)`: make much garbage, then read the arguments. Only the C code holds them.
fn hold<'python>(
    python: Python<'python>,
    arguments: Arguments<'_, 'python>,
) -> Result<Object<'python>, Error<'python>> {
    python.execute(CHURN)?;
    python.tuple([arguments.get(0)?, arguments.get(1)?])
}

/// `nest.floats()`: the test of the floating-point registers, in a function that C calls.
fn floats<'python>(
    python: Python<'python>,
    _: Arguments<'_, 'python>,
) -> Result<Object<'python>, Error<'python>> {
    python.object(floats_across_exception(python).is_ok())
}

const NEST: Module = Module {
    name: "nest",
    entries: &[
        ("call", Value::Function(Function(&call))),
        ("hold", Value::Function(Function(&hold))),
        ("floats", Value::Function(Function(&floats))),
    ],
};

// SAFETY: `tools/compile-bytecode.sh` makes the files with `mpy-cross`.
#[expect(unsafe_code)]
const COUNTER_AND_OBJECTS: [Bytecode; 2] = unsafe {
    [
        Bytecode::new(include_bytes!(
            "../../crates/micropython/tests/api/bytecode/counter.mpy"
        )),
        Bytecode::new(include_bytes!(
            "../../crates/micropython/tests/api/bytecode/objects.mpy"
        )),
    ]
};

// The tests.

fn script_prints(heap: &mut Heap) -> Check {
    let mut console = Console::new();
    with(heap, &mut console, |python| {
        ok!(python.execute("for word in ['one', 'three']:\n    print(word, len(word))"));
        Ok(())
    })?;
    check!(console.output.bytes() == b"one 3\nthree 5\n");
    Ok(())
}

/// The positions have 64 bits in the C interface, also on a 32-bit processor.
fn script_uses_a_file(heap: &mut Heap) -> Check {
    let mut host = OneFile {
        content: [0; 16],
        length: 0,
        position: 0,
        output: Text::new(),
    };
    let mut interpreter = ok!(Interpreter::new(heap, LIMITS));
    interpreter.run(&mut host, |python| {
        ok!(python.execute(
            "with open('file', 'w+') as f:
    f.write('0123456789')
    print(f.seek(-3, 2), f.read(), f.seek(-9, 1), f.read(2), f.seek(2000000000), f.tell())
    try: f.seek(-1)
    except OSError as error: print(error)
    f.seek(0)
    try: f.write('x' * 17)
    except OSError as error: print(error)
import os
print(os.stat('file')[6], os.stat('file')[9])"
        ));
        Ok(())
    })?;
    let expected = b"7 789 1 12 2000000000 2000000000\n22\n5\n16 1099511627776\n";
    check!(host.output.bytes() == expected);
    Ok(())
}

fn exception_has_its_type(heap: &mut Heap) -> Check {
    with(heap, &mut Console::new(), |python| {
        let result = python.execute("def f():\n    raise ValueError('too large')\nf()");
        let Err(error) = result else {
            return Err(line!());
        };
        check!(error.is(ExceptionKind::ValueError));
        check!(!error.is(ExceptionKind::TypeError));
        check!(Text::format(format_args!("{error}")).bytes() == b"ValueError: too large");
        Ok(())
    })
}

fn poll_stops_nested_calls(heap: &mut Heap) -> Check {
    let mut console = Console::new();
    let mut interpreter = ok!(Interpreter::new(heap, LIMITS));
    ok!(interpreter.register(&NEST));
    console.polls_left = 50;
    ABORTS.store(0, Ordering::Relaxed);
    interpreter.run(&mut console, |python| {
        let result = python.execute(
            "import nest
def spin():
    while True:
        pass
def inner():
    nest.call(spin)
def middle():
    try:
        nest.call(inner)
    except BaseException:
        print('caught')
    finally:
        print('finally')
nest.call(middle)",
        );
        check!(matches!(result, Err(Error::Abort)));
        Ok(())
    })?;
    check!(ABORTS.load(Ordering::Relaxed) == 3);
    check!(console.output.bytes().is_empty());
    console.polls_left = u32::MAX;
    interpreter.run(&mut console, |python| {
        let value = ok!(python.evaluate("nest.call(lambda: 6 * 7)"));
        check!(ok!(value.extract::<i32>()) == 42);
        Ok(())
    })
}

fn interrupt_runs_finally(heap: &mut Heap) -> Check {
    for polls in 1..20 {
        let mut console = Console::new();
        console.polls_left = 100;
        console.interrupt = Some(100 - polls);
        with(heap, &mut console, |python| {
            let result = python.execute(
                "import nest
def spin():
    try:
        while True:
            pass
    finally:
        print('finally')
try:
    nest.call(spin)
except KeyboardInterrupt:
    print('caught')",
            );
            ok!(result);
            Ok(())
        })?;
        check!(console.output.bytes() == b"finally\ncaught\n");
    }
    Ok(())
}

/// Much garbage. A heap of this test does not hold it, so the collector runs.
const CHURN: &str = "for i in range(400):
    garbage = [str(i) * 16, [i] * 8, {i: str(i)}]";

/// A new string in the heap, and its text.
fn numbered<'python>(python: Python<'python>, number: u32) -> Result<Object<'python>, u32> {
    let object = python.evaluate(Text::format(format_args!("'object {number} ' * 3")).as_str());
    Ok(ok!(object))
}

fn is_numbered(object: &Object, number: u32) -> Check {
    let expected = Text::format(format_args!(
        "object {number} object {number} object {number} "
    ));
    check!(object.as_str().map(str::as_bytes) == Some(expected.bytes()));
    Ok(())
}

/// Hold objects in the frame of each level, and collect at the deepest one.
#[inline(never)]
fn hold_in_frames<'python>(python: Python<'python>, depth: u32) -> Check {
    let first = numbered(python, 100 + depth)?;
    let second = numbered(python, 200 + depth)?;
    if depth == 0 {
        ok!(python.execute(CHURN));
    } else {
        hold_in_frames(python, depth - 1)?;
    }
    is_numbered(&first, 100 + depth)?;
    is_numbered(&second, 200 + depth)
}

struct Held<'python> {
    name: Object<'python>,
    pair: (Object<'python>, Option<Object<'python>>),
}

/// The handles here are on the stack and in registers, where the collector also finds their objects
/// without the list of the cells. The host tests cover this list, with handles in `Box` and `Vec`
/// (`crates/micropython/tests/api/handles.rs`).
fn objects_stay_alive(heap: &mut Heap) -> Check {
    with(heap, &mut Console::new(), |python| {
        let local = numbered(python, 1)?;
        let array = [
            numbered(python, 2)?,
            numbered(python, 3)?,
            numbered(python, 4)?,
        ];
        let held = Held {
            name: numbered(python, 5)?,
            pair: (numbered(python, 6)?, Some(numbered(python, 7)?)),
        };
        let list = ok!(python.list([8, 9, 10]));
        ok!(python.execute(CHURN));
        hold_in_frames(python, 6)?;
        is_numbered(&local, 1)?;
        for (number, object) in (2..).zip(&array) {
            is_numbered(object, number)?;
        }
        is_numbered(&held.name, 5)?;
        is_numbered(&held.pair.0, 6)?;
        is_numbered(held.pair.1.as_ref().ok_or(line!())?, 7)?;
        check!(Text::format(format_args!("{list}")).bytes() == b"[8, 9, 10]");
        Ok(())
    })
}

/// Objects that only registers and frames of the C code hold, while the callee allocates.
fn arguments_stay_alive(heap: &mut Heap) -> Check {
    with(heap, &mut Console::new(), |python| {
        ok!(python.execute(
            "import nest
a = ['argument ' + str(i) for i in range(20)]
def generator(*a):
    yield from a
class Class:
    def __init__(self, *a):
        self.a = a
    def __iter__(self):
        return iter(self.a)
def outer():
    b = ()
    return lambda *a: b + a
closure = outer()
for f in (generator, Class, closure):
    if list(f(*a)) != a:
        raise ValueError(f)
def items(i):
    return (str(n + i) * 9 for n in range(3))
def collect(*a):
    return list(a)
e = [[str(n + i) * 9 for i in range(8)] for n in range(3)]
if list(map(collect, *[items(i) for i in range(8)])) != e:
    raise ValueError('map')
def lists(i):
    return ([str(n + i) * 9] for n in range(3))
z = map(zip, *[lists(i) for i in range(8)])
if [[list(b) for b in y] for y in z] != [[b] for b in e]:
    raise ValueError('zip')
x = nest.hold(str(1) * 30, [str(2) * 30])
if x != ('1' * 30, ['2' * 30]):
    raise ValueError(x)"
        ));
        Ok(())
    })
}

/// The level of each pin of `PIN`.
static PINS: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];

/// `pin.set(level)`: make much garbage, then read the object. Only the C code holds it.
fn set<'python>(
    python: Python<'python>,
    arguments: Arguments<'_, 'python>,
) -> Result<Object<'python>, Error<'python>> {
    python.execute(CHURN)?;
    let pin = &PINS[arguments.get(0)?.number(&PIN)?];
    pin.store(arguments.get(1)?.extract()?, Ordering::Relaxed);
    python.none()
}

static PIN: Class = Class {
    name: "Pin",
    entries: &[("set", Member::method(&set))],
};

fn script_uses_an_object(heap: &mut Heap) -> Check {
    with(heap, &mut Console::new(), |python| {
        let pin = ok!(python.instance(&PIN, 1));
        ok!(python.set_global("pin", pin));
        ok!(python.execute("set = pin.set\ndel pin\nset(5)"));
        check!(PINS[1].load(Ordering::Relaxed) == 5);
        Ok(())
    })
}

/// Floating-point values of the Rust caller, across an exception that the C code catches. The
/// compiler keeps them in the registers that a function preserves.
///
/// The test fails if a jump damages these registers. It does not show that `SAVE_FLOAT_REGISTERS`
/// of the C interface is necessary: it also passes without it, because no jump of this script skips
/// a function that changed an unprotected register.
#[inline(never)]
fn floats_across_exception(python: Python) -> Check {
    let seed = black_box(0.5f32);
    let (a, b, c, d) = (
        black_box(seed + 1.0),
        black_box(seed + 2.0),
        black_box(seed + 3.0),
        black_box(seed + 4.0),
    );
    let (e, f, g, h) = (
        black_box(seed + 5.0),
        black_box(seed + 6.0),
        black_box(seed + 7.0),
        black_box(seed + 8.0),
    );
    let (i, j, k, l) = (
        black_box(seed + 9.0),
        black_box(seed + 10.0),
        black_box(seed + 11.0),
        black_box(seed + 12.0),
    );
    let (m, n, o, p) = (
        black_box(seed + 13.0),
        black_box(seed + 14.0),
        black_box(seed + 15.0),
        black_box(seed + 16.0),
    );
    // The C code uses floating-point registers, and jumps out of several Python frames.
    let result = python.execute(
        "import math
def f(x, y, z, n):
    w = math.sin(x) * y + z
    if n == 0:
        raise ValueError(str([w, x / y, math.exp(x)]))
    return f(y, z, w, n - 1) + w
f(1.5, 2.5, 3.5, 6)",
    );
    check!(matches!(result, Err(ref error) if error.is(ExceptionKind::ValueError)));
    let after = black_box(0.5f32);
    let values = [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p];
    check!(
        (1u8..)
            .zip(values)
            .all(|(number, value)| value == after + f32::from(number))
    );
    Ok(())
}

fn floats_survive_exception(heap: &mut Heap) -> Check {
    with(heap, &mut Console::new(), |python| {
        floats_across_exception(python)?;
        let inner = ok!(python.evaluate("__import__('nest').floats()"));
        check!(ok!(inner.extract::<bool>()));
        Ok(())
    })
}

/// Exceptions across Rust frames at many depths, which hold values in registers. The test fails if
/// a jump damages these values, or `a0` to `a3` of its target on Xtensa. It does not show if the
/// jump restores `a4` to `a7`.
#[inline(never)]
fn level(python: Python, before: u32, inside: u32, x: u32) -> Check {
    let values = |s: u32| {
        [
            s ^ x,
            s.wrapping_add(x),
            s.wrapping_mul(5).wrapping_add(x),
            s.wrapping_sub(x.wrapping_mul(7)),
            s.wrapping_mul(x),
            s | x,
        ]
    };
    let [a, b, c, d, e, f] = values(black_box(0x1234567)).map(black_box);
    if before > 0 {
        level(python, before - 1, inside, x + 11)?;
    } else {
        let twice = ok!(python.global("twice")).ok_or(line!())?;
        let result = twice.call(&[&inside]);
        check!(matches!(result, Err(ref error) if error.is(ExceptionKind::KeyError)));
    }
    check!([a, b, c, d, e, f] == values(black_box(0x1234567)));
    Ok(())
}

fn jumps_keep_registers(heap: &mut Heap) -> Check {
    with(heap, &mut Console::new(), |python| {
        // `twice` catches two jumps to the same place, and lets the third one go to Rust.
        ok!(python.execute(
            "def dive(n):
    if n == 0:
        raise KeyError(n)
    dive(n - 1)
def twice(n):
    for _ in range(2):
        try:
            dive(n)
        except KeyError:
            pass
    dive(n)"
        ));
        for before in 0..12 {
            for inside in 0..14 {
                level(python, before, inside, before * 100 + inside)?;
            }
        }
        Ok(())
    })
}

/// Python code does not show if the jump of the C interface restores `a4` to `a7`.
#[cfg(target_arch = "xtensa")]
fn jump_restores_registers(_: &mut Heap) -> Check {
    check!(jump::registers_after_jump() == 0x0405_0607);
    Ok(())
}

fn recursion_gives_an_error(heap: &mut Heap) -> Check {
    with(heap, &mut Console::new(), |python| {
        for source in [
            "def f():\n    f()\nf()",
            "import nest\ndef g():\n    nest.call(g)\ng()",
        ] {
            let result = python.execute(source);
            check!(matches!(result, Err(ref error) if error.is(ExceptionKind::RuntimeError)));
            let value = ok!(python.evaluate("6 * 7"));
            check!(ok!(value.extract::<i32>()) == 42);
        }
        Ok(())
    })
}

/// Write addresses of the heap to the free part of the stack, as earlier calls do. A word that a
/// later function does not write then always keeps an object alive, and not only with bad luck.
#[inline(never)]
fn write_stack(heap: &Heap) {
    let mut words = [0; 2048];
    for (word, block) in words.iter_mut().zip(heap.chunks_exact(16).cycle()) {
        *word = block.as_ptr().addr();
    }
    black_box(&words);
}

/// Run the scripts with heaps of many sizes. `WORDS` moves the frames in the stack. `held` has addresses
/// of the heap, as an old word in a frame of the program can have. The collector must not read it. The
/// result is the number of failures.
#[inline(never)]
fn fill_and_continue<const WORDS: usize>(heap: &mut Heap, scripts: [&str; 2]) -> u32 {
    let space = black_box([0u32; WORDS]);
    let mut held = [0; 256];
    for (word, block) in held.iter_mut().zip(heap.chunks_exact(32)) {
        *word = block.as_ptr().addr();
    }
    black_box(&held);
    write_stack(heap);
    let mut failures = 0;
    for size in (8 * 1024..16 * 1024).step_by(520 + 16 * WORDS) {
        let result = with(&mut heap[..size], &mut Console::new(), |python| {
            ok!(python.execute(scripts[0]));
            for _ in 0..2 {
                ok!(python.execute(scripts[1]));
                if let Some(function) = ok!(python.global("attempt")) {
                    ok!(function.call(&[]));
                }
            }
            Ok(())
        });
        failures += u32::from(result.is_err());
    }
    black_box((&space, &held));
    failures
}

/// `fill` calls itself first: the old addresses are then deeper in the stack. `make` reaches them.
const FILL: &str = "
def fill(depth):
    if depth: fill(depth - 1)
    a = []
    while True: a.append([a])
def make(depth): return make(depth - 1) if depth else [0] * 100
";

fn caught_error_frees_the_memory(heap: &mut Heap) -> Check {
    for script in [
        "for i in range(3):\n    try: fill(0)\n    except MemoryError: pass\nb = [0] * 100",
        "for i in range(3):\n    try: fill(6)\n    except MemoryError: pass\n    make(5)",
        "import nest\nfor i in range(3):\n    try: nest.call(lambda: fill(3))\n    \
         except MemoryError: pass\n    make(5)",
        "def attempt():\n    for i in range(3):\n        try: fill(0)\n        \
         except MemoryError: pass\n    return [0] * 100",
    ] {
        let failures = [
            fill_and_continue::<0>(heap, [FILL, script]),
            fill_and_continue::<1>(heap, [FILL, script]),
            fill_and_continue::<2>(heap, [FILL, script]),
            fill_and_continue::<7>(heap, [FILL, script]),
        ];
        if failures != [0; 4] {
            println!("{failures:?} failures: {script}");
            return Err(line!());
        }
    }
    Ok(())
}

/// The script keeps all blocks of the heap, so the place needs memory from outside the heap.
fn memory_error_has_its_place(heap: &mut Heap) -> Check {
    with(&mut heap[..8 * 1024], &mut Console::new(), |python| {
        ok!(python.execute("def fill():\n    global a\n    a = None\n    while True: a = (a,)"));
        let result = python.execute("fill()");
        let Err(ref error @ Error::Memory(ref place)) = result else {
            return Err(line!());
        };
        check!(place.file() == Some("<string>"));
        check!(place.line() == Some(4));
        check!(place.function() == Some("fill"));
        let mut text = Text::new();
        check!(error.write_traceback(&mut text).is_ok());
        check!(
            text.bytes()
                == b"Traceback (most recent call last):\n  File \"<string>\", line 4, in fill\nMemoryError\n"
        );
        Ok(())
    })
}

/// The state of the generator of `random` is static, and each interpreter takes a new seed.
fn random_and_environment(heap: &mut Heap) -> Check {
    const SCRIPT: &str = "import os, random
print(random.getrandbits(16), os.urandom(2), os.getenv('BOARD'))";
    let mut outputs = [Console::new(), Console::new()];
    for console in &mut outputs {
        with(heap, console, |python| {
            ok!(python.execute(SCRIPT));
            Ok(())
        })?;
    }
    let [first, second] = outputs;
    check!(first.output.bytes() == second.output.bytes());
    check!(first.output.bytes().ends_with(b" b'\\x07\\x07' emulated\n"));
    Ok(())
}

fn host_gives_a_module(heap: &mut Heap) -> Check {
    with(heap, &mut Console::new(), |python| {
        ok!(python.execute(
            "import lazy
assert lazy.call(lambda: 6) == 6
import lazy as again
assert lazy is again"
        ));
        Ok(())
    })
}

fn host_gives_bytecode(heap: &mut Heap) -> Check {
    let mut console = Console::new();
    with(heap, &mut console, |python| {
        ok!(python.execute(
            "import counter
c = counter.Counter(2)
print(counter.add(2, 3), list(c.rest()), counter.NAMES[1])
try: c.next()
except ValueError as error: print(error)
c = counter = None
import objects
print(objects.total)"
        ));
        Ok(())
    })?;
    check!(console.output.bytes() == b"5 [1, 2] two\nthe counter is at its limit, 2\n39800\n");
    Ok(())
}

/// One connection that receives the data that it sent. Each first call of `receive` is not ready.
struct Echo {
    data: [u8; 16],
    length: usize,
    ready: bool,
    output: Text,
}

impl Host for Echo {
    fn write(&mut self, text: &[u8]) {
        self.output.push(text);
    }

    fn sockets(&mut self) -> Option<&mut dyn Sockets> {
        Some(self)
    }
}

impl Sockets for Echo {
    fn open(&mut self, _: SocketKind) -> Result<SocketNumber, ErrorNumber> {
        Ok(SocketNumber(3))
    }

    fn connect(&mut self, _: SocketNumber, host: &str, port: u16) -> Result<(), ErrorNumber> {
        let expected = (host, port) == ("example.com", 80);
        expected.then_some(()).ok_or(ErrorNumber::NOT_FOUND)
    }

    fn send(&mut self, _: SocketNumber, data: &[u8]) -> Result<usize, ErrorNumber> {
        let count = data.len().min(self.data.len() - self.length);
        self.data[self.length..][..count].copy_from_slice(&data[..count]);
        self.length += count;
        Ok(count)
    }

    fn receive(&mut self, _: SocketNumber, buffer: &mut [u8]) -> Result<usize, ErrorNumber> {
        self.ready = !self.ready;
        if !self.ready {
            return Err(ErrorNumber::NOT_READY);
        }
        let count = buffer.len().min(self.length);
        buffer[..count].copy_from_slice(&self.data[..count]);
        self.data.copy_within(count.., 0);
        self.length -= count;
        Ok(count)
    }

    fn close(&mut self, _: SocketNumber) -> Result<(), ErrorNumber> {
        Ok(())
    }

    // The server has one connection, whose data is that of the client.
    fn bind(&mut self, _: SocketNumber, _: &str, _: u16) -> Result<(), ErrorNumber> {
        Ok(())
    }

    fn listen(&mut self, _: SocketNumber, _: u32) -> Result<(), ErrorNumber> {
        Ok(())
    }

    fn accept(&mut self, _: SocketNumber) -> Result<(SocketNumber, SocketAddr), ErrorNumber> {
        Ok((SocketNumber(4), peer()))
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
        Ok((self.receive(socket, buffer)?, peer()))
    }
}

/// An address of IPv6, whose text the adapter formats.
fn peer() -> SocketAddr {
    SocketAddr::from(([0x2001, 0xdb8, 0, 0, 0, 0, 0, 1], 5000))
}

fn script_uses_a_socket(heap: &mut Heap) -> Check {
    let mut echo = Echo {
        data: [0; 16],
        length: 0,
        ready: false,
        output: Text::new(),
    };
    let mut interpreter = ok!(Interpreter::new(heap, LIMITS));
    interpreter.run(&mut echo, |python| {
        ok!(python.execute(
            "import socket
with socket.socket() as s:
    s.settimeout(1)
    s.connect(('example.com', 80))
    s.write(b'ping\\nrest')
    print(s.readline(), s.recv(9))"
        ));
        Ok(())
    })?;
    check!(echo.output.bytes() == b"b'ping\\n' b'rest'\n");

    echo.output = Text::new();
    interpreter.run(&mut echo, |python| {
        ok!(python.execute(
            "s = socket.socket(socket.AF_INET6, socket.SOCK_DGRAM)
s.bind(('', 5000))
s.listen()
connection, address = s.accept()
print(address, s.sendto(b'data', address), s.recvfrom(9)[0])"
        ));
        Ok(())
    })?;
    check!(echo.output.bytes() == b"('2001:db8::1', 5000) 4 b'data'\n");

    echo.output = Text::new();
    interpreter.run(&mut echo, |python| {
        ok!(python.execute(
            "import asyncio
async def main():
    reader, writer = await asyncio.open_connection('example.com', 80)
    writer.write(b'pong\\n')
    await writer.drain()
    print(await reader.readline())
    writer.close()
    await writer.wait_closed()
    async with await asyncio.start_server(print, '', 5000):
        pass
asyncio.run(main())"
        ));
        Ok(())
    })?;
    check!(echo.output.bytes() == b"b'pong\\n'\n");
    Ok(())
}

fn prompt_writes_a_value(heap: &mut Heap) -> Check {
    let mut console = Console::new();
    with(heap, &mut console, |python| {
        check!(ok!(python.needs_more_lines("for i in range(2):")));
        ok!(python.execute_interactive("for i in range(2):\n    i\n"));
        Ok(())
    })?;
    check!(console.output.bytes() == b"0\n1\n");
    Ok(())
}

fn start_stop_start(heap: &mut Heap) -> Check {
    let mut second = [MaybeUninit::uninit(); 4096];
    for _ in 0..3 {
        let mut interpreter = ok!(Interpreter::new(heap, LIMITS));
        check!(matches!(
            Interpreter::new(&mut second, LIMITS),
            Err(SetupError::AlreadyActive)
        ));
        interpreter.run(&mut Console::new(), |python| {
            check!(ok!(python.global("marker")).is_none());
            ok!(python.set_global("marker", 1));
            Ok(())
        })?;
    }
    Ok(())
}

fn program() -> i32 {
    let mut heap = [MaybeUninit::uninit(); 48 * 1024];
    let tests: &[Test] = &[
        ("a script prints", script_prints),
        ("a script uses a file", script_uses_a_file),
        ("an exception has its type", exception_has_its_type),
        (
            "poll stops nested Rust and Python calls",
            poll_stops_nested_calls,
        ),
        (
            "an interrupt runs each finally block",
            interrupt_runs_finally,
        ),
        ("objects that Rust holds stay alive", objects_stay_alive),
        ("arguments that C holds stay alive", arguments_stay_alive),
        (
            "a script uses an object of the program",
            script_uses_an_object,
        ),
        (
            "floating-point registers survive an exception",
            floats_survive_exception,
        ),
        (
            "jumps keep the registers at many depths",
            jumps_keep_registers,
        ),
        #[cfg(target_arch = "xtensa")]
        ("a jump restores a4 to a7", jump_restores_registers),
        ("deep recursion gives an error", recursion_gives_an_error),
        (
            "a script that catches a memory error can continue",
            caught_error_frees_the_memory,
        ),
        ("a memory error has its place", memory_error_has_its_place),
        ("start, stop, start", start_stop_start),
        ("a prompt writes a value", prompt_writes_a_value),
        ("a script uses a socket", script_uses_a_socket),
        ("the host gives a module", host_gives_a_module),
        ("the host gives bytecode", host_gives_bytecode),
        (
            "random numbers and environment variables",
            random_and_environment,
        ),
    ];
    let mut failures = 0;
    for (name, test) in tests {
        match test(&mut heap) {
            Ok(()) => println!("pass: {name}"),
            Err(line) => {
                println!("FAIL: {name}: line {line}");
                failures += 1;
            }
        }
    }
    println!("{failures} failures");
    i32::from(failures != 0)
}

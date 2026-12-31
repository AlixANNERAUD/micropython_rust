//! A full heap.

use std::cell::Cell;
use std::hint::black_box;
use std::ops::Range;
#[cfg(feature = "import")]
use std::sync::LazyLock;

use micropython::*;

use crate::common::*;

#[cfg(feature = "import")]
static FILE: LazyLock<String> =
    LazyLock::new(|| "def function(): return [1, 'text', 2]\n".repeat(60));

const SCRIPT: &str = "
start()
class Counter:
    def __init__(self, count): self.count = count
    def items(self): return [str(i) * 5 for i in range(self.count)]
def function(items, number):
    return sorted(Counter(number * 10).items() + items, key=lambda item: item[-1])
result = call(function)
text = str(result) + host.VALUE
";

/// The step in which the heap was full. Each step needs more memory than the one before, also if
/// each allocation collects.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    New,
    Register,
    Prepare,
    Compile,
    Run,
    InRust,
    Import,
    Complete,
}

/// Run all steps with a heap of this size, and return the first step that fails.
fn first_failure(size: usize) -> Step {
    let step = Cell::new(Step::Prepare);
    let start: &Callable = &|python, _| {
        step.set(Step::Run);
        python.none()
    };
    let call: &Callable = &|python, arguments| {
        step.set(Step::InRust);
        let list = python.list(["a text", "another text"])?;
        let copy = python.object(&list)?;
        let result = arguments.get(0)?.call(&[&list, &5])?;
        let result = python.dictionary([(1, &copy), (2, &result)])?;
        step.set(Step::Run);
        Ok(result)
    };
    let entries = [
        ("VALUE", Value::Text("a text of the module")),
        ("start", Value::Function(Function(start))),
        ("call", Value::Function(Function(call))),
    ];
    let module = Module {
        name: "host",
        entries: &entries,
    };
    let mut heap = heap(size);
    let mut interpreter = match Interpreter::new(&mut heap, LIMITS) {
        Ok(interpreter) => interpreter,
        Err(error) => {
            assert_eq!(error, SetupError::OutOfMemory);
            return Step::New;
        }
    };
    if let Err(error) = interpreter.register(&module) {
        assert_eq!(error, SetupError::OutOfMemory);
        return Step::Register;
    }
    let mut host = TestHost::default();
    // The compilation of this file needs more memory than the steps before.
    #[cfg(feature = "import")]
    host.files.insert("file.py".to_owned(), &FILE);
    interpreter.run(&mut host, |python| {
        let result = (|| {
            python.execute("import host\nfrom host import start, call")?;
            step.set(Step::Compile);
            python.execute(SCRIPT)?;
            step.set(Step::Import);
            #[cfg(feature = "import")]
            python.execute("import file")?;
            step.set(Step::Complete);
            Ok(())
        })();
        match result {
            Ok(()) | Err(Error::Memory(_)) => {}
            Err(error) => panic!("{size}: {error}"),
        }
    });
    assert!(host.open.is_none(), "a file stays open");
    // The memory of the failed step is free. In the smallest heaps, the interpreter uses all blocks.
    interpreter.run(&mut host, |python| match python.object("a text") {
        Ok(object) => assert_eq!(object.as_str(), Some("a text")),
        Err(error) => {
            assert!(matches!(error, Error::Memory(_)), "{size}: {error}");
            assert_eq!(step.get(), Step::Prepare, "{size}");
        }
    });
    step.get()
}

/// At each size, each step succeeds or gives `Error::Memory`. Then the interpreter works.
#[test]
fn each_size() {
    let _lock = lock();
    let failures: Vec<_> = (0..32 * 1024).step_by(104).map(first_failure).collect();
    for step in [
        Step::New,
        Step::Register,
        Step::Prepare,
        Step::Compile,
        Step::InRust,
        #[cfg(feature = "import")]
        Step::Import,
        Step::Complete,
    ] {
        assert!(failures.contains(&step), "no size gives {step:?}");
    }
}

/// Run a program with heaps of many sizes. It gets a function that writes the free part of the stack,
/// so that the result does not depend on the words that earlier calls left there.
///
/// On WebAssembly, these words get addresses of the heap, and must keep no object. On other targets,
/// the collector reads more frames, up to the outermost `protect`, and the words get 0.
fn at_many_sizes(mut program: impl FnMut(usize, &mut Interpreter, &dyn Fn())) {
    #[inline(never)]
    fn write_stack(heap: Range<usize>) {
        let mut words = [0usize; 40 * 1024 / size_of::<usize>()];
        if cfg!(target_family = "wasm") {
            for (word, address) in words.iter_mut().zip(heap.step_by(16).cycle()) {
                *word = address;
            }
        }
        black_box(&words);
    }
    let _lock = lock();
    for size in (16 * 1024..48 * 1024).step_by(1048) {
        let mut heap = heap(size);
        let start = heap.as_ptr().addr().next_multiple_of(16);
        let mut interpreter = Interpreter::new(&mut heap, LIMITS).unwrap();
        // Also the frame of `Interpreter::run`.
        write_stack(start..start + size);
        program(size, &mut interpreter, &|| write_stack(start..start + size));
    }
}

const FILL: &str = "def fill():\n  a = []\n  while True: a.append([a])\n";

/// The memory of a script is free after an error, if nothing refers to it. Without optimisation, the C
/// functions keep old addresses on the stack, and one of them can keep the memory.
#[test]
#[cfg_attr(debug_assertions, ignore = "needs optimised C code")]
fn usable_after_an_error() {
    at_many_sizes(|size, interpreter, write_stack| {
        for round in 0..3 {
            interpreter.run(&mut TestHost::default(), |python| {
                python.execute(FILL).unwrap();
                let error = python.execute("fill()").unwrap_err();
                assert!(matches!(error, Error::Memory(_)), "{error}");
                write_stack();
                // A script can catch the error.
                for script in ["try: fill()\nexcept MemoryError: pass", "b = [0] * 100"] {
                    let result = python.execute(script);
                    assert!(result.is_ok(), "{size}, round {round}: {script}");
                }
                assert!(!python.object(1).unwrap().to_string().is_empty());
            });
        }
    });
}

/// The memory is also free before the end of the script that catches the error.
#[test]
#[cfg_attr(debug_assertions, ignore = "needs optimised C code")]
fn usable_in_the_same_script() {
    at_many_sizes(|size, interpreter, write_stack| {
        for round in 0..3 {
            interpreter.run(&mut TestHost::default(), |python| {
                python.execute(FILL).unwrap();
                write_stack();
                let result = python.execute(
                    "for i in range(3):\n  try: fill()\n  except MemoryError: pass\n  \
                     for j in range(2): pass\nb = [0] * 100",
                );
                assert!(
                    result.is_ok(),
                    "{size}, round {round}: {}",
                    result.unwrap_err()
                );
            });
        }
    });
}

/// The arguments of a call are free after the call. On other targets, the collector reads more of the
/// stack, and an old word can keep them.
#[cfg(target_family = "wasm")]
#[test]
fn large_arguments() {
    at_many_sizes(|size, interpreter, write_stack| {
        interpreter.run(&mut TestHost::default(), |python| {
            python.execute("def function(*items): pass").unwrap();
            write_stack();
            for count in 1..9 {
                // Half of the heap.
                let list = python.evaluate(&format!("[0] * {}", size / 2 / size_of::<usize>()));
                let list = list.unwrap_or_else(|error| panic!("{size}, {count}: {error}"));
                let arguments: Vec<&dyn ToObject> = (0..count).map(|_| &list as _).collect();
                let function = python.global("function").unwrap().unwrap();
                function.call(&arguments).unwrap();
            }
        });
    });
}

/// The memory is also free before the call ends that catches the error.
#[cfg(target_family = "wasm")]
#[test]
fn usable_in_the_same_call() {
    at_many_sizes(|size, interpreter, write_stack| {
        for round in 0..3 {
            write_stack();
            interpreter.run(&mut TestHost::default(), |python| {
                python.execute(FILL).unwrap();
                python
                    .execute(
                        "def function():\n  for i in range(3):\n    try: fill()\n    except MemoryError: pass\n    \
                         for j in range(2): pass\n    b = [0] * 100",
                    )
                    .unwrap();
                let function = python.global("function").unwrap().unwrap();
                write_stack();
                let result = function.call(&[]);
                assert!(result.is_ok(), "{size}, round {round}: {}", result.unwrap_err());
            });
        }
    });
}

/// A full heap while Rust makes objects.
#[test]
fn in_conversions() {
    let _lock = lock();
    let mut heap = heap(16 * 1024);
    let mut interpreter = Interpreter::new(&mut heap, LIMITS).unwrap();
    interpreter.run(&mut TestHost::default(), |python| {
        let mut objects = Vec::new();
        let error = loop {
            match python.object("a string that is not in the table of names") {
                Ok(object) => objects.push(object),
                Err(error) => break error,
            }
        };
        assert!(matches!(error, Error::Memory(_)));
        // The smallest object uses the last blocks.
        while let Ok(object) = python.none() {
            objects.push(object);
        }
        assert!(matches!(
            python.error(ExceptionKind::ValueError, "text"),
            Error::Memory(_)
        ));
        // Without memory, an object still has a text that says so.
        assert_eq!(objects[0].to_string(), "<unprintable object>");
        objects.clear();
        python.execute("1 + 1").unwrap();
    });
}

/// A set that cannot grow keeps its objects.
#[test]
fn growth_of_a_set() {
    let _lock = lock();
    let mut heap = heap(32 * 1024);
    let mut interpreter = Interpreter::new(&mut heap, LIMITS).unwrap();
    interpreter.run(&mut TestHost::default(), |python| {
        let script = "
items = set()
count = 0
for _ in range(2):
    try:
        while True:
            items.add(count)
            count += 1
    except MemoryError:
        pass
    assert len(items) == count > 100
    for i in range(count): assert i in items
    assert count not in items
items.remove(0)
items.add(-1)
assert len(items) == count
";
        python.execute(script).unwrap();
    });
}

/// A function for a script: the operation must raise `MemoryError`.
const REFUSED: &str = "
def refused(operation):
    try:
        operation()
    except MemoryError:
        return
    raise AssertionError
";

/// Run a script that has the function `refused`, with a heap of 2 MB.
fn run_refused(script: &str) {
    let _lock = lock();
    let mut heap = heap(2 * 1024 * 1024);
    let mut interpreter = Interpreter::new(&mut heap, LIMITS).unwrap();
    interpreter.run(&mut TestHost::default(), |python| {
        python.execute(REFUSED).unwrap();
        if let Err(error) = python.execute(script) {
            let mut traceback = String::new();
            error.write_traceback(&mut traceback).unwrap();
            panic!("{traceback}");
        }
    });
}

/// UPSTREAM(#89): `vstr` cuts the size of its new buffer to 32 bits, and the sum can wrap. A
/// write after a far `seek` then clears memory outside the buffer.
#[cfg(any(feature = "files", feature = "json"))]
#[test]
fn write_after_a_far_seek() {
    // 4 times `0x3fffffff` is 2^32 - 4. A small integer of a 32-bit target cannot have 2^32.
    let script = "
import io
for stream, text in (io.BytesIO(), b'x'), (io.StringIO(), 'x'), (io.BytesIO(b'ab'), b'x'):
    for below in 40, 24, 20, 17, 8, 5:
        stream.seek(0)
        for step in 0x3fffffff, 0x3fffffff, 0x3fffffff, 0x3fffffff, 4 - below:
            # Without big integers, a 32-bit target cannot give the new position as a result.
            try:
                stream.seek(step, 1)
            except OverflowError:
                pass
        refused(lambda: stream.write(text))
    stream.seek(0)
    stream.write(text)
    stream.seek(0)
    assert stream.read(1) == text
";
    run_refused(script);
    #[cfg(target_pointer_width = "64")]
    run_refused(
        "
import io
for position in 1 << 32, (1 << 32) + 100, 1 << 33:
    stream = io.BytesIO()
    stream.seek(position)
    refused(lambda: stream.write(b'x'))
",
    );
}

/// UPSTREAM(#90): MicroPython multiplies and adds lengths with no check. It then allocates
/// the wrapped size and writes all items.
#[test]
fn size_of_a_sequence_that_wraps() {
    let bits = usize::BITS;
    // `5 * fifth` is the largest number of the target.
    let fifth = format!("0x{}", "3".repeat(bits as usize / 4));
    // With 2 items, the size of the tuple wraps to 0 bytes.
    let pairs = (usize::MAX / size_of::<usize>() - 1) / 2;
    run_refused(&format!(
        "
for sequence in 'abcdefghijklmnop', b'abcdefghijklmnop', [0] * 16, (0,) * 16:
    refused(lambda: sequence * (1 << ({bits} - 4)))
# Without the correction, this does not end on a 64-bit target.
for empty in '', b'', [], ():
    assert empty * (1 << ({bits} - 4)) == empty
refused(lambda: 'abcde' * {fifth})
refused(lambda: (0, 0) * {pairs})
"
    ));
    // Each result has 2^32 bytes.
    run_refused(
        "
long = 'x' * 65536
refused(lambda: long.join([''] * 65537))
refused(lambda: ''.join([long] * 65536))
refused(lambda: long.replace('x', long))
refused(lambda: bytes(65536).replace(b'\\0', bytes(65536)))
assert long.join(['a', 'b']) == 'a' + long + 'b'
assert 'aaa'.replace('a', 'bb') == 'bbbbbb'
assert 'ab'.replace('', '-') == '-a-b-'
assert 'aaa'.replace('aa', '') == 'a'
assert [1, 2] * 3 == [1, 2, 1, 2, 1, 2]
",
    );
}

/// UPSTREAM(#92): a width of 2^31 or more can become negative. MicroPython then reads after a table
/// of padding, and adds padding until the heap is full.
#[test]
fn width_of_a_format_that_wraps() {
    run_refused(
        "
assert '{:<02147483648_}'.format(1) == '1'
assert '{:02147483648,}'.format(-1234) == '-1,234'
assert '{:<02147483649,}'.format(1) == '1'
assert '{:09,}'.format(1234) == '0,001,234' and '{:_}'.format(12345) == '12_345'
",
    );
}

/// UPSTREAM(#91): MicroPython reads lengths, then copies the arguments of a call with no
/// check of the room.
#[test]
fn arguments_of_a_call() {
    // The compiler accepts a `*` only in the first arguments.
    let tail = "(0, 1), ".repeat(100);
    // The largest length of a `range`. In an array of objects, its size in bytes wraps.
    let many = usize::MAX >> 2;
    run_refused(&format!(
        "
def positional(*arguments):
    return arguments

def named(**arguments):
    return arguments

assert positional(*(9,), {tail}) == (9, {tail})

# A length that is not true.
class Lying:
    def __init__(self, length):
        self.length = length
    def __len__(self):
        return self.length
    def __iter__(self):
        return iter(())

items = tuple(range(4000))
for length in -3999, -1, {many}:
    assert positional(*Lying(length), *items) == items

# A list that grows after the call starts.
grown = [0]
def grow_list():
    grown.extend(items)
    yield 1
assert positional(*grow_list(), *grown, 2) == (1, 0) + items + (2,)

# A dictionary that grows, from a generator and from `keys`.
more = {{'k' + str(i): i for i in range(500)}}
def grow_dictionary():
    d.update(more)
    yield 1
class Grow:
    def keys(self):
        d.update(more)
        return []
d = {{'a': 0}}
def both(*first, **arguments):
    return arguments
assert both(*grow_dictionary(), **d, z=1) == dict(list(more.items()) + [('a', 0), ('z', 1)])
d = {{'a': 0}}
assert named(**Grow(), **d, z=1) == dict(list(more.items()) + [('a', 0), ('z', 1)])

# Keywords after a mapping that is not a dictionary.
class Mapping:
    def __init__(self, count):
        self.count = count
    def keys(self):
        return ['k' + str(i) for i in range(self.count)]
    def __getitem__(self, key):
        return key
for count in 2, 11, 43:
    result = named(**Mapping(count), a=1, b=2, c=3, d=4, e=5, f=6, g=7, h=8, i=9, j=10, l=11, m=12, n=13, o=14, p=15, q=16, r=17, s=18, t=19, u=20)
    assert len(result) == count + 20 and result['u'] == 20 and result['a'] == 1
    assert all([result[key] == key for key in Mapping(count).keys()])

# A dictionary whose length is too small, from `__eq__` that removes a key two times.
class Key:
    armed = False
    def __init__(self, other):
        self.other = other
    def __hash__(self):
        return 1
    def __eq__(self, x):
        if Key.armed and type(x) is Key:
            Key.armed = False
            del d[x.other]
        return True
d = {{'k' + str(i): i for i in range(500)}}
for i in range(490):
    stored = Key(None)
    d[stored] = 0
    Key.armed = True
    try:
        del d[Key(stored)]
    except KeyError:
        pass
assert len(d) < 20 < len(list(d))
assert len(named(**d)) == len(list(d))

# More arguments than the heap can hold.
refused(lambda: positional(*range({many})))
refused(lambda: positional(*range({many}), *range({many})))
"
    ));
}

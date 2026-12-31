//! Tests that run in a web browser and in Node. `page/tests.js` calls each one in a new instance.
#![allow(dead_code, reason = "`common.rs` has functions for other tests")]

#[path = "../../crates/micropython-sys/tests/interface/common.rs"]
mod common;
mod recursion;
mod session;

use std::mem::MaybeUninit;

use common::*;
use micropython_sys::*;

#[link(wasm_import_module = "host")]
unsafe extern "C" {
    fn report(text: *const u8, length: usize);
}

pub fn log(text: &str) {
    // SAFETY: The host reads the text during the call.
    unsafe { report(text.as_ptr(), text.len()) };
}

static TESTS: &[(&str, fn())] = &[
    ("Python calls Rust, which calls Python", nested_call),
    ("an abort through nested calls", nested_abort),
    (
        "an abort of a loop that catches all exceptions",
        caught_abort,
    ),
    ("nested activations after an abort", after_abort),
    ("an interrupt in nested activations", interrupted),
    ("a call from a host function", host_entry),
    ("a text from Rust to the host", write_output),
    ("each kind of recursion", recursion::each_kind),
    ("an allocation loop with live objects", allocation_loop),
    ("live objects in nested activations", nested_activations),
    ("objects that only a C function holds", held_by_c),
    ("a Rust function that allocates in a loop", rust_loop),
    ("a full heap, then a usable interpreter", full_heap),
    ("import of a file", import),
    ("import of bytecode", import_bytecode),
    ("start, stop, start", restart),
    ("another stack", another_stack),
];

#[unsafe(no_mangle)]
extern "C" fn test_count() -> usize {
    TESTS.len()
}

#[unsafe(no_mangle)]
extern "C" fn run_test(index: usize) {
    std::panic::set_hook(Box::new(|information| log(&information.to_string())));
    log(TESTS[index].0);
    (TESTS[index].1)();
}

/// Memory for the source text that `run_script` receives.
#[unsafe(no_mangle)]
extern "C" fn allocate(length: usize) -> *mut u8 {
    Box::leak(vec![0; length].into_boxed_slice()).as_mut_ptr()
}

/// Run source text in a heap of 128 KB. The result is the status.
#[unsafe(no_mangle)]
extern "C" fn run_script(source: *const u8, length: usize) -> i32 {
    // SAFETY: The page wrote the text to the memory of `allocate`.
    let source = unsafe { std::slice::from_raw_parts(source, length) };
    let mut host = Host {
        polls_before_stop: Some(100_000),
        ..Host::default()
    };
    let mut status = OK;
    with_heap(128 * 1024, &mut host, || {
        // SAFETY: The data comes from a slice.
        let outcome = outcome(|result| unsafe {
            micropython_run_source(source.as_ptr(), length, false, result)
        });
        status = outcome.map_or_else(|failure| failure.status, |_| OK);
    });
    status
}

fn with_heap(size: usize, host: &mut Host, program: impl FnOnce()) {
    let mut heap = vec![MaybeUninit::uninit(); size];
    assert_eq!(start(&mut heap), OK);
    run(host, STACK_LIMIT, program);
    stop();
}

fn describe(failure: &Failure) -> String {
    match &failure.exception {
        Some(exception) => exception.print(PRINT_TRACEBACK),
        None => format!("status {}", failure.status),
    }
}

fn succeed(source: &str) {
    if let Err(failure) = execute(source) {
        panic!("{}", describe(&failure));
    }
}

/// Calls its first argument with the others.
static CALL: Function = Function(|arguments| {
    let list = Handle::collection(LIST)?;
    for argument in &arguments[1..] {
        list.append(argument)?;
    }
    arguments[0].call(Some(&list)).map(Some)
});

fn set_call() {
    set_global("call", &Handle::function(&CALL).unwrap()).unwrap();
}

fn nested_call() {
    let mut host = Host::default();
    with(&mut host, || {
        set_call();
        succeed("print(call(lambda a, b: call(lambda c: c * 2, a + b), 20, 1))");
        succeed(
            "def f(): raise KeyError('k')\n\
             try:\n  call(call, f)\nexcept KeyError as e:\n  print(repr(e))",
        );
    });
    assert_eq!(host.output, "42\nKeyError('k',)\n");
}

fn assert_abort(source: &str) {
    let mut host = Host {
        polls_before_stop: Some(1000),
        ..Host::default()
    };
    with(&mut host, || {
        set_call();
        assert_eq!(execute(source).unwrap_err().status, ABORT);
    });
}

fn nested_abort() {
    assert_abort(
        "def f():\n  while True:\n    try:\n      while True: pass\n    except BaseException: pass\n\
         def g(): call(f)\n\
         call(lambda: [sorted([2, 1], key=lambda x: call(g))])",
    );
}

fn caught_abort() {
    assert_abort("while True:\n  try:\n    while True: pass\n  except BaseException: pass");
}

/// An abort leaves nested activations. The next call must start from the activation of the program.
fn after_abort() {
    let mut heap = vec![MaybeUninit::uninit(); 64 * 1024];
    assert_eq!(start(&mut heap), OK);
    let mut host = Host {
        polls_before_stop: Some(1000),
        ..Host::default()
    };
    run(&mut host, STACK_LIMIT, || {
        set_call();
        // `sorted` does not call the function for a list with one item.
        let source = "def deep(n):\n  if n: return call(lambda: sorted([1, 2], key=lambda x: deep(n - 1)))\n  while True: pass\ndeep(5)";
        assert_eq!(execute(source).unwrap_err().status, ABORT);
    });
    let mut host = Host::default();
    run(&mut host, STACK_LIMIT, run_nested_activations);
    stop();
    assert_eq!(host.output, "ok\n");
}

/// An interrupt at different places of nested activations. The objects that the script keeps are correct.
fn interrupted() {
    let interrupt_after = |polls: usize| {
        // The garbage of a call that waits stays. With 64 KB, some builds get a `MemoryError`.
        let mut heap = vec![MaybeUninit::uninit(); 128 * 1024];
        assert_eq!(start(&mut heap), OK);
        let mut host = Host {
            interrupts: polls..polls + 1,
            ..Host::default()
        };
        run(&mut host, STACK_LIMIT, || {
            set_call();
            succeed(LIVE);
            succeed(
                "def work(n):\n  print('try')\n  try:\n    for i in range(99): live[i % 20] = make(i % 20)\n    if n: call(work, n - 1)\n  finally: print('finally')\n\
                 def g():\n  for i in range(3): t = make(i); work(1); yield t\n\
                 def run():\n  sorted([2, 1], key=lambda x: (make(x), work(2)))\n  list(g())\n\
                 try: run()\nexcept KeyboardInterrupt: print('caught')",
            );
        });
        run(&mut Host::default(), STACK_LIMIT, || {
            succeed("check(); work(3); check()");
        });
        stop();
        let count = |text| host.output.matches(text).count();
        assert_eq!(count("try"), count("finally"), "{polls}");
        (host.polls, count("caught"))
    };
    let (polls, caught) = interrupt_after(usize::MAX - 1);
    assert_eq!(caught, 0);
    // The first and the last place are outside the `try` block.
    for first in (2..polls - 1).step_by(polls / 30) {
        assert_eq!(interrupt_after(first).1, 1, "{first}");
    }
}

/// `print` holds the list that `__str__` returned, and nothing in linear memory refers to it. A
/// collection during `write` frees it.
fn host_entry() {
    let mut host = Host {
        entries: Some(Vec::new()),
        ..Host::default()
    };
    with_heap(32 * 1024, &mut host, || {
        succeed(
            // The state of a function with many variables is not on the stack, where the result could
            // stay by accident.
            "class A:\n  def __str__(self):\n    a = b = c = d = e = f = g = h = j = k = l = m = 0\n    return [[str(i) * 9] for i in range(3)]\nprint(A())",
        );
    });
    assert_eq!(
        host.output,
        "[['000000000'], ['111111111'], ['222222222']]\n"
    );
    let entries = host.entries.unwrap();
    assert!(entries.len() > 10 && entries.iter().all(|&status| status == STACK));
}

/// The host tries to run a script during `write`.
fn write_output() {
    let mut host = Host {
        entries: Some(Vec::new()),
        ..Host::default()
    };
    with(&mut host, || {
        // SAFETY: The data comes from a string.
        assert!(unsafe { micropython_write_output("text".as_ptr(), 4) });
    });
    assert_eq!(host.output, "text");
    assert_eq!(host.entries.unwrap(), [STACK]);
}

/// `check` finds a live object that another object replaced.
const LIVE: &str = "
live = {}
def check():
    for k, v in live.items():
        assert v == [k, str(k), (k, [k] * 5)], (k, v)
def make(i):
    return [i, str(i), (i, [i] * 5)]
";

fn allocation_loop() {
    let mut host = Host::default();
    with_heap(64 * 1024, &mut host, || {
        succeed(LIVE);
        // About 100 times the heap.
        succeed(
            "for i in range(30000):\n  live[i % 50] = make(i % 50)\n  if i % 100 == 0: check()\n\
             check()\nprint(len(live))",
        );
    });
    assert_eq!(host.output, "50\n");
}

fn run_nested_activations() {
    let scripts = [
        "assert sorted([3, 1, 2], key=lambda x: (work(), x)[1]) == [1, 2, 3]",
        "class A:\n  def __init__(self): self.a = make(1); work(); self.b = make(2)\n  def __add__(self, o): t = make(3); work(); return t\n  @property\n  def p(self): work(); return self.b\nassert A().p == make(2)\nassert A() + A() == make(3)",
        "def g():\n  for i in range(3):\n    a = make(i); work(); yield a\nassert list(g()) == [make(i) for i in range(3)]",
        "def outer(n):\n  def inner():\n    t = make(n); work(); return t if n == 0 else [t, outer(n - 1)]\n  return inner()\nr = outer(5)\nfor i in range(5, 0, -1):\n  assert r[0] == make(i); r = r[1]",
        "assert call(lambda a: (work(), a)[1], make(4)) == make(4)",
        "assert [(work(), make(i))[1] for i in range(3)] == [make(i) for i in range(3)]",
        "assert max([make(1), make(2)], key=lambda x: (work(), x[0])[1]) == make(2)",
        "assert ','.join(map(lambda x: (work(), str(x))[1], range(3))) == '0,1,2'",
        // An exception goes through frames that hold objects, and into a generator.
        "def f(t): work(); raise ValueError(t)\ntry: sorted([1], key=lambda x: f(make(7)))\nexcept ValueError as e: assert e.args[0] == make(7)",
        "def g():\n  while True:\n    try: yield make(5)\n    except ValueError as e: work(); yield (make(6), e.args)\ni = g(); next(i)\nassert i.throw(ValueError(make(7))) == (make(6), (make(7),))",
    ];
    set_call();
    succeed(LIVE);
    succeed("def work():\n  for i in range(800): live[i % 20] = make(i % 20)\n  check()\n");
    for script in scripts {
        succeed(script);
    }
    succeed("check(); print('ok')");
}

fn nested_activations() {
    let mut host = Host::default();
    with_heap(64 * 1024, &mut host, run_nested_activations);
    assert_eq!(host.output, "ok\n");
}

/// The C functions hold new objects while Python code runs and collects.
fn held_by_c() {
    let mut host = Host::default();
    with_heap(64 * 1024, &mut host, || {
        succeed(LIVE);
        succeed(
            "def churn():\n  for i in range(1500): make(i)\n\
             class K:\n  def __init__(self, v): self.v = v\n  def __hash__(self): churn(); return hash(self.v)\n  def __eq__(self, o): churn(); return self.v == o.v\n  def __str__(self): churn(); return 'K' + str(self.v)\n  def __lt__(self, o): churn(); return self.v < o.v\n\
             d = {K(i): make(i) for i in range(4)}\n\
             assert d[K(2)] == make(2)\n\
             assert sorted([K(3), K(1), K(2)])[0].v == 1\n\
             def it():\n  for i in range(4): churn(); yield str(i) * 20\n\
             items = [str(i) * 20 for i in range(4)]\n\
             assert ''.join(it()) == ''.join(items)\n\
             assert list(zip(it(), it()))[3] == ('3' * 20, '3' * 20)\n\
             assert dict(zip(it(), it()))['2' * 20] == '2' * 20\n\
             assert tuple(it()) == tuple(items)\n\
             assert set(it()) == set(items)\n\
             assert (lambda *a, **k: (a, k))(*it(), **dict(zip(it(), it())))[1]['0' * 20] == '0' * 20\n\
             a, *b = it()\n\
             assert b == items[1:]\n\
             assert str(K(5)) == 'K5'\n\
             l = []\nl.extend(it())\nassert l == items\n\
             print('ok')",
        );
    });
    assert_eq!(host.output, "ok\n");
}

/// Makes many objects, and keeps some of them in handles.
static WORK: Function = Function(|arguments| {
    let text = |index: i32| format!("a long text with the number {index}");
    let mut kept = Vec::new();
    for index in 0..4000 {
        let object = Handle::string(&text(index))?;
        if index % 400 == 0 {
            kept.push((index, object));
        } else {
            Handle::collection(LIST)?.append(&object)?;
        }
    }
    arguments[0].call(None)?;
    for (index, object) in kept {
        assert_eq!(object.data(false), Some(text(index).as_bytes()));
    }
    Handle::string("result").map(Some)
});

fn rust_loop() {
    let mut host = Host::default();
    with_heap(32 * 1024, &mut host, || {
        set_global("work", &Handle::function(&WORK).unwrap()).unwrap();
        succeed(
            "def f():\n  for i in range(500): [i, str(i)]\nx = [str(i) for i in range(20)]\n\
             print(work(f), sorted([1, 2], key=lambda x: (work(f), x)[1]))\nassert x == [str(i) for i in range(20)]",
        );
        // With no call in progress.
        WORK.0(vec![evaluate("f").unwrap()]).unwrap();
    });
    assert_eq!(host.output, "result [1, 2]\n");
}

fn full_heap() {
    for size in (0..40 * 1024).step_by(1000) {
        let mut heap = vec![MaybeUninit::uninit(); size];
        let status = start(&mut heap);
        if size < 8 * 1024 && status == MEMORY {
            continue;
        }
        assert_eq!(status, OK, "heap {size}");
        let mut host = Host::default();
        run(&mut host, STACK_LIMIT, || {
            let source = "l = []\nwhile True: l.append([len(l)] * 3)";
            assert_eq!(execute(source).unwrap_err().status, MEMORY, "heap {size}");
            if size > 8 * 1024 {
                set_global("l", &Handle::constant(NONE).unwrap()).unwrap();
                succeed("print(1 + 1)");
            }
        });
        assert!(size <= 8 * 1024 || host.output == "2\n", "heap {size}");
        stop();
    }
}

fn import() {
    let mut host = Host::default();
    host.files
        .insert("main.py", b"import part.a\nprint(part.a.value)".to_vec());
    host.files.insert(
        "part/a.py",
        b"value = 0\nfor i in range(3000):\n  t = [i] * 9\n  value += len(t)\n".to_vec(),
    );
    with_heap(32 * 1024, &mut host, || {
        assert!(run_file("main.py", None).is_ok());
    });
    assert_eq!(host.output, "27000\n");
}

/// The loader holds its objects only in local variables, and has no safe point.
fn import_bytecode() {
    let modules: [(_, &[u8], _); 2] = [
        (
            "objects",
            include_bytes!("../../crates/micropython/tests/api/bytecode/objects.mpy"),
            "import objects\nprint(objects.total)",
        ),
        (
            "counter",
            include_bytes!("../../crates/micropython/tests/api/bytecode/counter.mpy"),
            "import counter\nprint(sum(counter.Counter(400).rest()), counter.NAMES)",
        ),
    ];
    let mut output = String::new();
    for (name, data, source) in modules {
        let mut host = Host {
            bytecode: Some((name, data)),
            ..Host::default()
        };
        with_heap(96 * 1024, &mut host, || succeed(source));
        output += &host.output;
    }
    let names = "('one', 'two', ('three', b'\\x00four'))";
    assert_eq!(output, format!("39800\n80200 {names}\n"));
}

fn restart() {
    for round in 0..5 {
        let mut host = Host::default();
        with(&mut host, || {
            assert_eq!(execute("print(x)").unwrap_err().status, EXCEPTION);
            succeed(&format!("x = {round}\nprint(x)"));
        });
        assert_eq!(host.output, format!("{round}\n"));
    }
}

/// A stack above the static data has no protection against an overflow.
fn another_stack() {
    let mut memory = vec![MaybeUninit::<u8>::uninit(); 64 * 1024];
    let mut stack = vec![0u8; 64 * 1024];
    let top = stack.as_mut_ptr_range().end.cast();
    // SAFETY: The function returns before it uses the heap or the stack.
    let status =
        unsafe { micropython_start(memory.as_mut_ptr().cast(), memory.len(), top, 32 * 1024) };
    assert_eq!(status, STACK);
}

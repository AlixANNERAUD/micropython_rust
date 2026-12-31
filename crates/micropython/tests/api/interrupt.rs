//! `Host::poll` raises `KeyboardInterrupt` in a script.

use micropython::*;

use crate::common::*;

/// Run a script. The error is the text of the traceback.
fn run(host: &mut TestHost, source: &str) -> Result<(), String> {
    host.polls = 0;
    host.output.clear();
    with(host, |python| python.execute(source).map_err(traceback))
}

fn traceback(error: Error) -> String {
    let mut text = String::new();
    error.write_traceback(&mut text).unwrap();
    text
}

/// A host that asks for one interrupt, after this number of calls of `poll`.
fn interrupt_after(polls: usize) -> TestHost {
    TestHost {
        interrupts: polls..polls + 1,
        ..TestHost::default()
    }
}

/// The host can ask again while the `finally` block runs. The traceback stays.
#[test]
fn runs_finally() {
    for first in [1, 7, 100] {
        for end in [first + 1, usize::MAX] {
            let mut host = TestHost {
                interrupts: first..end,
                ..TestHost::default()
            };
            let source = "try:\n    while True: pass\nfinally:\n    print('cleanup')";
            assert_eq!(
                run(&mut host, source).unwrap_err(),
                "Traceback (most recent call last):\n  File \"<string>\", line 2, in <module>\n\
                 KeyboardInterrupt: \n"
            );
            assert_eq!(host.text(), "cleanup\n");
        }
    }
}

#[test]
fn can_be_caught() {
    let mut host = interrupt_after(10);
    run(
        &mut host,
        "try:\n  while True: pass\nexcept KeyboardInterrupt: print('caught')\n\
         for i in range(3): print(i)",
    )
    .unwrap();
    assert_eq!(host.text(), "caught\n0\n1\n2\n");
}

#[test]
fn except_exception_does_not_catch_it() {
    let mut host = interrupt_after(10);
    let text = run(
        &mut host,
        "try:\n  while True: pass\nexcept Exception: print('no')",
    )
    .unwrap_err();
    assert!(text.ends_with("KeyboardInterrupt: \n"), "{text}");
    assert_eq!(host.text(), "");
}

/// No jump: the start of a function raises the exception.
#[test]
fn of_a_recursion() {
    let mut host = interrupt_after(10);
    run(
        &mut host,
        "def f(): f()\ntry: f()\nexcept KeyboardInterrupt: print('caught')",
    )
    .unwrap();
    assert_eq!(host.text(), "caught\n");
    assert!(host.polls < 20);
}

/// Each loop has a jump that goes back.
#[test]
fn of_each_endless_loop() {
    for source in [
        "while x: pass",
        "while x: continue",
        "while not y: pass",
        "while x and not y: pass",
        "while not (x and y): pass",
        "for _ in range(10**8): pass",
        "for _ in range(x, 10**8): continue",
        "[0 for _ in range(10**8)]",
        "while True:\n  try: continue\n  finally: y",
        "while True:\n  try: [][0]\n  except IndexError: pass",
        "while True:\n  for _ in (1,): break",
        "def g():\n  while True: yield 0\nsum(g())",
        "def g(): yield from range(10**8)\nfor _ in g(): pass",
    ] {
        let mut host = TestHost {
            interrupts: 20..21,
            polls_before_stop: Some(40),
            ..TestHost::default()
        };
        let text = run(&mut host, &format!("x = 1\ny = 0\n{source}")).unwrap_err();
        assert!(text.ends_with("KeyboardInterrupt: \n"), "{source}: {text}");
    }
}

/// An interrupt at each `poll`. After `work`, the script must print `release`.
fn releases(source: &str) {
    let mut host = TestHost::default();
    run(&mut host, source).unwrap();
    let mut interrupted = 0;
    for polls in 0..host.polls {
        host.interrupts = polls..polls + 1;
        interrupted += usize::from(run(&mut host, source).is_err());
        let count = |text| host.text().matches(text).count();
        assert_eq!(count("work"), count("release"), "{polls}: {source}");
    }
    assert!(interrupted > 3, "{source}");
}

const LOCK_IN_A_LOOP: &str = "
class Lock:
    def __enter__(self): print('work')
    def __exit__(self, *_): print('release')
for i in range(5):
    with Lock(): x = 1
";

#[test]
fn does_not_skip_exit() {
    releases(LOCK_IN_A_LOOP);
}

/// The stop does not wait for `__exit__`.
#[test]
fn stop_at_each_poll() {
    let mut host = TestHost::default();
    run(&mut host, LOCK_IN_A_LOOP).unwrap();
    for polls in 0..host.polls {
        host.polls_before_stop = Some(polls);
        run(&mut host, LOCK_IN_A_LOOP).unwrap_err();
        assert_eq!(host.polls, polls + 1);
    }
}

/// The start of `__exit__` does not raise the exception, but such a script ends.
#[test]
fn of_an_exit_without_an_end() {
    for (body, expected) in [
        ("self.__exit__()", "maximum recursion depth exceeded"),
        ("self.other()", "KeyboardInterrupt"),
        ("\n    while True: pass", "KeyboardInterrupt"),
    ] {
        let source = format!(
            "class Block:\n  def __enter__(self): pass\n  def __exit__(self, *_): {body}\n  \
             def other(self): self.__exit__()\nwith Block(): pass"
        );
        // With sanitizers, the stack is full after some 20 calls.
        for polls in 5..10 {
            let mut host = TestHost {
                interrupts: polls..usize::MAX,
                polls_before_stop: Some(5000),
                ..TestHost::default()
            };
            let text = run(&mut host, &source).unwrap_err();
            assert!(text.contains(expected), "{body}: {text}");
        }
    }
}

/// The compiler puts a jump in the block that calls `__aexit__`. This block starts only after the end of
/// `__aenter__`, which can be a `StopIteration`.
#[cfg(feature = "extended-language")]
#[test]
fn does_not_skip_the_end_of_async_with() {
    const SOURCE: &str = "
class Lock:
    def __aenter__(self): return self
    def __iter__(self): return self
    def __next__(self):
        print('work')
        raise StopIteration
    async def __aexit__(self, *_): print('release')
async def main():
    async with Lock():
        print('body')
        END
try: main().send(None)
except (StopIteration, IndexError): pass
for i in range(3): pass
";
    for end in ["pass", "return 1", "[][0]"] {
        releases(&SOURCE.replace("END", end));
    }
}

/// A generator that waits for another one does not raise the exception in its place.
#[test]
fn does_not_skip_the_generator_of_yield_from() {
    releases(
        "def inner():\n  try:\n    print('work')\n    yield 1\n    yield 2\n  finally: print('release')\n\
         def outer(): yield from inner()\n\
         g = outer()\ntry: next(g); next(g)\nfinally: g.close()\nfor i in range(3): pass",
    );
}

#[test]
fn does_not_skip_the_rest_of_finally_after_a_jump() {
    releases(
        "held = True\ntry: print('work')\nfinally:\n  if held: print('release')\nfor i in range(3): pass",
    );
}

/// Each `try` block prints a line before it starts and a line in `finally`. An interrupt can come at any
/// place: no `finally` block, `__exit__` or `__aexit__` is skipped, and none runs two times.
#[test]
fn does_not_skip_finally() {
    const SOURCE: &str = "
class Block:
    def __init__(self, name): self.name = name
    def __enter__(self): print('try', self.name)
    def __exit__(self, *_): print('finally', self.name)
def leave(n):
    print('try', n)
    try:
        if n == 1: return n
        raise ValueError(n)
    finally:
        if n: print('finally', n)
def loop(n):
    for i in range(3):
        print('try', n)
        try:
            print('try', n + 1)
            try:
                if i == 0: continue
                if i == 1: leave(2)
                with Block('with'):
                    print('try', n + 2)
                    try: break
                    finally: print('finally', n + 2)
            except ValueError as error:
                leave(1)
            finally:
                print('finally', n + 1 if n else 0)
        finally:
            print('finally', n)
def deep(n):
    print('try', n)
    try:
        if n < 24: deep(n + 1)
        else: [][0]
    finally:
        print('finally', n)
def values(n):
    print('try', n)
    try:
        for i in range(3): yield i
    finally: print('finally', n)
def delegate(n):
    yield from values(n)
    print('try', n)
    try: yield from values(n + 1)
    finally: print('finally', n)
def close(generator):
    print('try', 6)
    try:
        for i in generator:
            if i == 1: leave(1)
    finally:
        try: generator.close()
        finally: print('finally', 6)
print('try', 0)
try:
    print('try', 4)
    try:
        loop(10)
        close(delegate(13))
    finally:
        print('finally', 4)
    class Body:
        print('try', 7)
        try:
            for i in range(3): leave(1)
        finally: print('finally', 7)
    print('try', 5)
    try: deep(20)
    except IndexError: pass
    finally:
        print('finally', 5)
    sorted([2, 1], key=leave)
except ValueError: pass
finally:
    print('finally', 0)
";
    const ASYNCHRONOUS: &str = "
class Asynchronous(Block):
    async def __aenter__(self):
        await wait()
        self.__enter__()
    async def __aexit__(self, *_):
        print('finally', self.name)
def wait(): yield 1
async def main():
    for i in range(3):
        async with Block('unused') if i > 2 else Asynchronous('async with'):
            print('try', 8)
            try:
                await wait()
                if i == 0: continue
                if i == 1: [][0]
                return
            except IndexError: pass
            finally: print('finally', 8)
close(main())
";
    let mut source = SOURCE.to_owned();
    if cfg!(feature = "extended-language") {
        source += ASYNCHRONOUS;
    }
    source += "for i in range(3): pass";
    let mut host = TestHost::default();
    run(&mut host, &source).unwrap();
    let (complete, polls) = (host.text().to_owned(), host.polls);
    assert!(polls > 200, "{polls}");
    // At the last call, the loop is at its end: no place for the exception follows.
    host.interrupts = polls - 1..polls;
    run(&mut host, &source).unwrap();
    assert_eq!(host.text(), complete);
    for number in 0..polls - 1 {
        for end in [number + 1, usize::MAX] {
            host.interrupts = number..end;
            let text = run(&mut host, &source).unwrap_err();
            assert!(text.ends_with("KeyboardInterrupt: \n"), "{number}: {text}");
            let mut active = Vec::new();
            for line in host.text().lines().chain(["finally end"]) {
                match line.split_once(' ').unwrap() {
                    ("try", block) => active.push(block),
                    (_, block) => {
                        assert_eq!(active.pop().unwrap_or("end"), block, "{number}: {text}");
                    }
                }
            }
        }
    }
    assert!(complete.lines().count() > 40);
}

/// `print` holds the objects that it prints. The next jump raises the exception.
#[test]
fn during_print() {
    const SOURCE: &str = "print([1, 'two', (3, 4)], {5: 6})\nprint('end')";
    let mut host = TestHost::default();
    run(&mut host, SOURCE).unwrap();
    let complete = host.text().to_owned();
    for polls in 1..host.polls {
        host.interrupts = polls..polls + 1;
        run(&mut host, SOURCE).unwrap();
        assert_eq!(host.text(), complete);
        run(&mut host, &format!("{SOURCE}\nfor i in range(9): pass")).unwrap_err();
        assert_eq!(host.text(), complete);
    }
}

/// After an interrupt, a generator is at its end. It is not in execution.
#[test]
fn in_a_generator() {
    for polls in 3..40 {
        let mut host = interrupt_after(polls);
        run(
            &mut host,
            "def g():\n  yield 1\n  while True: pass\ni = g()\n\
             try:\n  next(i)\n  next(i)\nexcept KeyboardInterrupt: pass\n\
             assert list(i) == []\nprint('end')",
        )
        .unwrap();
        assert_eq!(host.text(), "end\n");
    }
}

/// The parser and the import continue. The files are closed, and the names are those of the script.
#[cfg(feature = "import")]
#[test]
fn during_an_import() {
    // More than two blocks of a file.
    const HELPER: &str =
        "'''The parser asks for this file in several blocks, and it calls `poll` after
each one. An interrupt then waits: the parser holds objects and has an open file.'''
VALUE = 'helper'
def f(): return VALUE
def g(): yield VALUE";
    let files = [
        (
            "main.py",
            "VALUE = 'main'\ntry:\n  import helper\n  helper.f()\n  for value in helper.g(): value\n\
             except KeyboardInterrupt: print('caught')\nprint(VALUE)",
        ),
        ("helper.py", HELPER),
    ];
    let mut host = TestHost::with_files(&files);
    let mut results = [0, 0, 0];
    for polls in 1.. {
        host.interrupts = polls..polls + 1;
        host.polls = 0;
        host.output.clear();
        let mut caught = false;
        with(&mut host, |python| {
            let result = python.run_file("main.py", &[]).map_err(traceback);
            // During the parse of `main.py`, the interrupt waits for the start of the script. It can
            // also come at the jump that leaves the `try` block.
            caught = result.is_ok();
            if let Err(text) = result {
                assert!(text.ends_with("KeyboardInterrupt: \n"), "{text}");
            }
            // The module is complete, or the next `import` loads it. The interrupt can also come here.
            let check = "import helper\nassert (helper.f(), next(helper.g())) == ('helper',) * 2";
            if let Err(error) = python.execute(check) {
                assert_eq!(error.to_string(), "KeyboardInterrupt: ");
                python.execute(check).unwrap();
            }
        });
        assert!(host.open.is_none());
        match host.text() {
            "" if !caught => {}
            "caught\nmain\n" => results[0] += 1,
            "main\n" => results[1] += 1,
            other => panic!("{other}"),
        }
        if host.polls <= polls {
            break;
        }
        results[2] += 1;
    }
    assert!(results.iter().all(|&count| count > 0), "{results:?}");
}

/// A Rust function gets the exception as each other one. It can give it to the script or hide it.
#[test]
fn in_python_that_rust_called() {
    const MODULE: Module = Module {
        name: "host",
        entries: &[
            (
                "call",
                Value::Function(Function(&|_, arguments| arguments.get(0)?.call(&[]))),
            ),
            (
                "hide",
                Value::Function(Function(&|python, arguments| {
                    let error = arguments.get(0)?.call(&[]).unwrap_err();
                    assert_eq!(error.to_string(), "KeyboardInterrupt: ");
                    python.none()
                })),
            ),
        ],
    };
    let mut host = interrupt_after(50);
    with_module(&mut host, &MODULE, |python| {
        python
            .execute(
                "import host\ndef loop():\n  try:\n    while True: pass\n  finally: print('inner')\n\
                 try: host.call(loop)\nexcept KeyboardInterrupt: print('caught')",
            )
            .unwrap();
    });
    (host.polls, host.interrupts) = (0, 50..51);
    with_module(&mut host, &MODULE, |python| {
        python
            .execute("import host\ndef loop():\n  while True: pass\nhost.hide(loop)\nprint('end')")
            .unwrap();
    });
    assert_eq!(host.text(), "inner\ncaught\nend\n");
}

#[test]
fn with_a_full_heap() {
    const SOURCE: &str = "
keep = []
def fill():
    size = 1024
    while size:
        try:
            while True: keep.append(bytes(size))
        except MemoryError: size //= 2
try:
    fill()
    while True: pass
except KeyboardInterrupt:
    keep.clear()
    print('caught')
";
    let _lock = lock();
    for polls in (1..600).step_by(3) {
        let mut heap = heap(12 * 1024);
        let mut interpreter = Interpreter::new(&mut heap, LIMITS).unwrap();
        let mut host = interrupt_after(polls);
        interpreter.run(&mut host, |python| {
            let result = python.execute(SOURCE).map_err(traceback);
            assert_eq!(result, Ok(()), "{polls}");
        });
        assert_eq!(host.text(), "caught\n", "{polls}");
    }
}

/// The exception is a static object, and its traceback is in the heap.
#[test]
fn the_traceback_stays_and_ends() {
    const CHURN: &str = "for i in range(3000): [i] * 9";
    let _lock = lock();
    let mut heap = heap(16 * 1024);
    let mut interpreter = Interpreter::new(&mut heap, LIMITS).unwrap();
    let mut host = interrupt_after(9);
    interpreter.run(&mut host, |python| {
        let error = python
            .execute("def f():\n  while True: pass\nf()")
            .unwrap_err();
        // The collector runs, and new objects get the memory that it makes free.
        python.execute(CHURN).unwrap();
        assert_eq!(
            traceback(error),
            "Traceback (most recent call last):\n  File \"<string>\", line 3, in <module>\n  \
             File \"<string>\", line 2, in f\nKeyboardInterrupt: \n"
        );
    });
    (host.polls, host.interrupts) = (0, 9..10);
    interpreter.run(&mut host, |python| {
        python
            .execute("try:\n  while True: pass\nexcept KeyboardInterrupt as e: saved = e")
            .unwrap();
    });
    // The script keeps the exception. It has no traceback in the next call of `run`.
    interpreter.run(&mut host, |python| {
        python.execute(CHURN).unwrap();
        let error = python.execute("\n\nraise saved").unwrap_err();
        assert_eq!(
            traceback(error),
            "Traceback (most recent call last):\n  File \"<string>\", line 3, in <module>\n\
             KeyboardInterrupt: \n"
        );
    });
}

#[test]
fn not_in_the_next_operation() {
    let _lock = lock();
    let mut heap = heap(65536);
    let mut interpreter = Interpreter::new(&mut heap, LIMITS).unwrap();
    // `poll` also runs at the start of the script.
    let mut host = interrupt_after(1);
    interpreter.run(&mut host, |python| {
        python.execute("print(1)").unwrap();
        python.execute("for i in range(3): pass").unwrap();
    });
    (host.polls, host.interrupts) = (0, 1..2);
    interpreter.run(&mut host, |python| python.execute("print(1)").unwrap());
    interpreter.run(&mut host, |python| {
        python.execute("for i in range(3): pass").unwrap();
    });
    assert_eq!(host.text(), "1\n1\n");
}

#[test]
fn stop_after_interrupt() {
    // The script catches the interrupt.
    let mut host = TestHost {
        interrupts: 5..6,
        polls_before_stop: Some(40),
        ..TestHost::default()
    };
    let source =
        "while True:\n  try:\n    while True: pass\n  except KeyboardInterrupt: print('caught')";
    let text = run(&mut host, source).unwrap_err();
    assert_eq!(text, "the program stopped the script\n");
    assert_eq!(host.text(), "caught\n");
    assert_eq!(host.polls, 41);

    // `poll` stops the script before a place that can raise the exception.
    let mut host = TestHost {
        interrupts: 1..3,
        polls_before_stop: Some(3),
        ..TestHost::default()
    };
    with(&mut host, |python| {
        let error = python
            .execute("try: print(1, 2, 3)\nfinally: print('no')")
            .unwrap_err();
        assert!(matches!(error, Error::Abort), "{error}");
        assert_eq!(python.object(5).unwrap().extract::<i32>().unwrap(), 5);
    });
}

#[cfg(feature = "time")]
#[test]
fn during_a_sleep() {
    const SOURCE: &str =
        "import time\ntry:\n  print('text')\n  time.sleep(1000)\nfinally: print('cleanup')";
    let mut host = TestHost::default();
    // The first ones are in `print`, before the sleep.
    let mut slept = Vec::new();
    for polls in 1..10 {
        host.interrupts = polls..polls + 1;
        host.slept = 0;
        let text = run(&mut host, SOURCE).unwrap_err();
        assert!(
            text.contains("line 4") && text.contains("KeyboardInterrupt"),
            "{text}"
        );
        assert_eq!(host.text(), "text\ncleanup\n");
        slept.push(host.slept / 10_000);
    }
    assert_eq!(slept, [0, 0, 1, 2, 3, 4, 5, 6, 7]);
}

#[cfg(feature = "input")]
#[test]
fn during_input() {
    const SOURCE: &str = "try: input('? ')\nfinally: print('cleanup')";
    for polls in 1..10 {
        let mut host = interrupt_after(polls);
        host.not_ready = (vec!["read_input"], usize::MAX);
        let text = run(&mut host, SOURCE).unwrap_err();
        assert!(
            text.contains("line 1") && text.contains("KeyboardInterrupt"),
            "{text}"
        );
        assert_eq!(host.text(), "? cleanup\n");
        // The first one is in the output of the prompt.
        assert_eq!(host.file_calls.len(), polls - 1);
    }
}

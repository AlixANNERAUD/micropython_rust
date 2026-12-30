# How to handle errors

An operation in Python gives a `Result`. The rustdoc of `Error` describes each case. This page shows what to do with
them.

## Read the error inside `run`, and keep your own value

An `Error` holds a Python object, so it cannot leave the closure of `run`. The compiler reports "lifetime may not live
long enough" if you try. Convert the error to a value of your program in the closure:

```rust
use core::fmt::Write;
use core::mem::MaybeUninit;

use micropython::{Error, ExceptionKind, Host, Interpreter, Limits};

#[derive(Debug, PartialEq)]
enum Outcome {
    Done,
    Exit(i32),
    MissingKey,
    Failed,
    Stopped,
}

fn run_script(
    interpreter: &mut Interpreter<'_>,
    host: &mut dyn Host,
    script: &str,
    log: &mut dyn Write,
) -> Outcome {
    interpreter.run(host, |python| {
        let Err(error) = python.execute(script) else {
            return Outcome::Done;
        };
        // `SystemExit` is not a failure.
        if let Some(code) = error.exit_code() {
            return Outcome::Exit(code);
        }
        if matches!(error, Error::Abort) {
            return Outcome::Stopped;
        }
        if error.is(ExceptionKind::KeyError) {
            return Outcome::MissingKey;
        }
        // The traceback, the type and the message. To write them where the script prints, give
        // `&mut python` to `write_traceback` instead.
        let _ = error.write_traceback(log);
        Outcome::Failed
    })
}

struct Silent;

impl Host for Silent {
    fn write(&mut self, _: &[u8]) {}
}

fn main() -> Result<(), micropython::SetupError> {
    let mut heap = [MaybeUninit::uninit(); 32 * 1024];
    let mut interpreter = Interpreter::new(&mut heap, Limits::default())?;
    let mut log = String::new();
    let mut run = |script| run_script(&mut interpreter, &mut Silent, script, &mut log);

    assert_eq!(run("x = 1"), Outcome::Done);
    assert_eq!(run("raise SystemExit(3)"), Outcome::Exit(3));
    assert_eq!(run("{}['a']"), Outcome::MissingKey);
    assert_eq!(run("1 // 0"), Outcome::Failed);
    assert!(log.ends_with("ZeroDivisionError: divide by zero\n"));
    Ok(())
}
```

## Find the line that filled the heap

`write_traceback` prints the innermost line of the script before `MemoryError`. To read the place in the program, match
`Error::Memory`:

```rust
use core::mem::MaybeUninit;

use micropython::{Error, Host, Interpreter, Limits};

struct Silent;

impl Host for Silent {
    fn write(&mut self, _: &[u8]) {}
}

fn main() -> Result<(), micropython::SetupError> {
    let mut heap = [MaybeUninit::uninit(); 32 * 1024];
    let mut interpreter = Interpreter::new(&mut heap, Limits::default())?;
    interpreter.run(&mut Silent, |python| {
        let result = python.execute("def f():\n    a = []\n    while True: a.append('x' * 100)\nf()");
        let Err(Error::Memory(place)) = result else {
            panic!("the heap is not full");
        };
        assert_eq!(place.file(), Some("<string>"));
        assert_eq!(place.line(), Some(3));
        assert_eq!(place.function(), Some("f"));
    });
    Ok(())
}
```

If you do not need the place, match `Error::Memory(_)`. Each part is `None` if it is not known, for example when no
script was running.

## Raise an exception from a module function

- Return `Err(python.error(ExceptionKind::ValueError, "message"))`.
- Use `?` to pass on an error of `extract` or of a call of Python. The script gets the same exception.
- `Error::Memory` becomes a new `MemoryError` in the script, and `Error::Stack` becomes `RuntimeError`. The place of the
  new `MemoryError` is the line that called your function: the first place is lost. To make this error, return
  `Err(Error::Memory(MemoryPlace::default()))`.
- If a call of Python gives `Error::Abort`, return it. The script stops in each case.

## Test for other exception types

`ExceptionKind` has only some types. For another type, such as `ZeroDivisionError`, read the name of the type. This
test does not find subclasses:

```rust
use core::mem::MaybeUninit;

use micropython::{Error, Host, Interpreter, Limits};

struct Silent;

impl Host for Silent {
    fn write(&mut self, _: &[u8]) {}
}

fn main() -> Result<(), micropython::SetupError> {
    let mut heap = [MaybeUninit::uninit(); 16 * 1024];
    let mut interpreter = Interpreter::new(&mut heap, Limits::default())?;
    interpreter.run(&mut Silent, |python| {
        let result = python.execute("1 // 0");
        assert!(matches!(
            result,
            Err(Error::Exception(exception)) if exception.type_name() == "ZeroDivisionError"
        ));
    });
    Ok(())
}
```

## After an error

The interpreter stays usable after each error, and global names stay. After `Error::Memory`, some memory can stay in
use: see [the limits](../reference/limits.md). To get all the memory back, drop the interpreter and make a new one.

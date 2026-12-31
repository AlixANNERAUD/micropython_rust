# How to give objects with methods to scripts

A module gives a script values and functions. A class gives a script objects with methods, for example
`board.Pin(2).on()`. See the rustdoc of `Class`, `Member`, `Python::instance` and `Object::number`.

An object is a class and one number, for example an index in an array of pins. The
[language reference](../reference/language.md#objects-of-the-program) says what a script can do with an object.

## Make a class

This example has a class `Pin` with two methods, a constant, and `__enter__` and `__exit__` for `with`.

```rust
use core::mem::MaybeUninit;
use core::sync::atomic::{AtomicBool, Ordering};

use micropython::{
    Arguments, Class, Error, ExceptionKind, Function, Host, Interpreter, Limits, Member, Module,
    Object, Python, Value,
};

/// The level of each pin. A class is a `static`, so its methods use `static` state.
static LEVELS: [AtomicBool; 4] = [const { AtomicBool::new(false) }; 4];

static PIN: Class = Class {
    name: "Pin",
    entries: &[
        ("on", Member::method(&on)),
        ("off", Member::method(&off)),
        ("__enter__", Member::method(&enter)),
        ("__exit__", Member::method(&exit)),
        ("COUNT", Member::Integer(4)),
    ],
};

/// The first argument of a method is the object.
fn set<'python>(object: &Object<'python>, level: bool) -> Result<(), Error<'python>> {
    let number = object.number(&PIN)?;
    LEVELS[number].store(level, Ordering::Relaxed);
    Ok(())
}

fn on<'python>(
    python: Python<'python>,
    arguments: Arguments<'_, 'python>,
) -> Result<Object<'python>, Error<'python>> {
    set(&arguments.get(0)?, true)?;
    python.none()
}

fn off<'python>(
    python: Python<'python>,
    arguments: Arguments<'_, 'python>,
) -> Result<Object<'python>, Error<'python>> {
    set(&arguments.get(0)?, false)?;
    python.none()
}

/// `with` gives the script the result of `__enter__`: here, the object itself.
fn enter<'python>(
    python: Python<'python>,
    arguments: Arguments<'_, 'python>,
) -> Result<Object<'python>, Error<'python>> {
    python.object(&arguments.get(0)?)
}

/// `with` calls `__exit__` at the end of the block, also after an exception.
fn exit<'python>(
    python: Python<'python>,
    arguments: Arguments<'_, 'python>,
) -> Result<Object<'python>, Error<'python>> {
    set(&arguments.get(0)?, false)?;
    // `None` does not suppress the exception.
    python.none()
}

/// `board.Pin(number)`
fn pin<'python>(
    python: Python<'python>,
    arguments: Arguments<'_, 'python>,
) -> Result<Object<'python>, Error<'python>> {
    let number: usize = arguments.get(0)?.extract()?;
    if number >= LEVELS.len() {
        return Err(python.error(ExceptionKind::ValueError, "no such pin"));
    }
    python.instance(&PIN, number)
}

const BOARD: Module = Module {
    name: "board",
    entries: &[("Pin", Value::Function(Function(&pin)))],
};

struct Console;

impl Host for Console {
    fn write(&mut self, text: &[u8]) {
        print!("{}", String::from_utf8_lossy(text));
    }
}

const SCRIPT: &str = "
from board import Pin

status = Pin(0)
status.on()
with Pin(2) as relay:
    relay.on()
    print(relay, 'of', relay.COUNT)
";

fn main() -> Result<(), micropython::SetupError> {
    let mut heap = [MaybeUninit::uninit(); 32 * 1024];
    let mut interpreter = Interpreter::new(&mut heap, Limits::default())?;
    interpreter.register(&BOARD)?;
    interpreter.run(&mut Console, |mut python| {
        if let Err(error) = python.execute(SCRIPT) {
            let _ = error.write_traceback(&mut python);
        }
    });
    assert!(LEVELS[0].load(Ordering::Relaxed));
    assert!(!LEVELS[2].load(Ordering::Relaxed));
    Ok(())
}
```

The script prints `<Pin> of 4`.

## Make a loop with `__next__`

`for` calls the method `__next__` until it returns an error of the kind `StopIteration`:

```rust
use core::sync::atomic::{AtomicUsize, Ordering};

use micropython::{Arguments, Class, Error, ExceptionKind, Member, Object, Python};

/// The number of samples that are left.
static LEFT: AtomicUsize = AtomicUsize::new(3);

static SAMPLES: Class = Class {
    name: "Samples",
    entries: &[("__next__", Member::method(&next))],
};

fn next<'python>(
    python: Python<'python>,
    arguments: Arguments<'_, 'python>,
) -> Result<Object<'python>, Error<'python>> {
    let _ = arguments.get(0)?.number(&SAMPLES)?;
    let left = LEFT.load(Ordering::Relaxed);
    if left == 0 {
        return Err(python.error(ExceptionKind::StopIteration, ""));
    }
    LEFT.store(left - 1, Ordering::Relaxed);
    python.object(left)
}
```

## Obey these rules

- Declare a class as a `static`, not as a `const`. `Object::number` compares the address of the class.
- The function of a method must be `Sync`, because a `static` is visible to each thread. Keep its state in a `static`
  of a `Sync` type, for example an atomic or a mutex. A closure with a `Cell` does not compile.
- Check the number of each object before you use it. A script can keep an object in a global name, and a later call of
  `Interpreter::run` can use it.
- Release a resource in a method or in `__exit__`. The collector removes an object without a call of your program.
- Put each resource in a safe state in your program after `Interpreter::run`. `__exit__` does not run after
  [`Control::Stop`](stop-a-script.md), and it can fail if the heap is full.
- Do not give a script the function of a method as a function of a module, unless it can accept each first argument.
  `Object::number` raises `TypeError` for an object of another class.

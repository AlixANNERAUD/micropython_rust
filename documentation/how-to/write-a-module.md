# How to write a Python module in Rust

A script calls your Rust program through a module. A module is a table of names and values. See the rustdoc of
`Module`, `Value` and `Function` for each type.

This example has a constant and three functions. The function `set` has arguments and can raise an exception. The
function `repeat` calls a function of the script. The function `count_presses` has a state.

```rust
use core::cell::Cell;
use core::mem::MaybeUninit;

use micropython::{
    Arguments, Callable, Error, ExceptionKind, Function, Host, Interpreter, Limits, Module, Object,
    Python, Value,
};

/// `led.set(number, level)`
fn set<'python>(
    python: Python<'python>,
    arguments: Arguments<'_, 'python>,
) -> Result<Object<'python>, Error<'python>> {
    let number: u8 = arguments.get(0)?.extract()?;
    let level: bool = arguments.get(1)?.extract()?;
    if number > 3 {
        return Err(python.error(ExceptionKind::ValueError, "no such LED"));
    }
    // Set the pin here.
    let _ = level;
    python.none()
}

/// `led.repeat(function, count)` calls `function(0)` to `function(count - 1)`.
fn repeat<'python>(
    python: Python<'python>,
    arguments: Arguments<'_, 'python>,
) -> Result<Object<'python>, Error<'python>> {
    let function = arguments.get(0)?;
    for index in 0..arguments.get(1)?.extract::<u32>()? {
        function.call(&[&index])?;
    }
    python.none()
}

struct Console;

impl Host for Console {
    fn write(&mut self, text: &[u8]) {
        print!("{}", String::from_utf8_lossy(text));
    }
}

const SCRIPT: &str = "
import led

def blink(index):
    led.set(index % led.COUNT, True)
    print(led.count_presses())

led.repeat(blink, 3)
try:
    led.set(9, True)
except ValueError as error:
    print(error)
";

fn main() -> Result<(), micropython::SetupError> {
    // The state, the closure and the table live longer than the interpreter: declare them first.
    let presses = Cell::new(0);
    let count_presses: &Callable = &|python, _arguments| {
        presses.set(presses.get() + 1);
        python.object(presses.get())
    };
    let entries = [
        ("COUNT", Value::Integer(4)),
        ("set", Value::Function(Function(&set))),
        ("repeat", Value::Function(Function(&repeat))),
        ("count_presses", Value::Function(Function(count_presses))),
    ];
    let led = Module {
        name: "led",
        entries: &entries,
    };

    let mut heap = [MaybeUninit::uninit(); 32 * 1024];
    let mut interpreter = Interpreter::new(&mut heap, Limits::default())?;
    interpreter.register(&led)?;
    interpreter.run(&mut Console, |mut python| {
        if let Err(error) = python.execute(SCRIPT) {
            let _ = error.write_traceback(&mut python);
        }
    });
    assert_eq!(presses.get(), 3);
    Ok(())
}
```

## Obey these rules

- Give a closure the type `&Callable` at its `let`. Without it, the compiler does not find the lifetimes.
- Declare the module, its table and its state **before** the interpreter. They must live longer than it.
- A function is `Fn`, because a script can call it while it runs. Keep changing state in a `Cell` or a `RefCell`.
- Do not hold a `RefCell` borrow while you call Python: the script can call the same function again.
- A function cannot keep an `Object`, a `Python` or its `Arguments` after it returns.
- A function takes positional arguments only. A keyword argument raises `TypeError`.
- A panic in a function stops the process. Return an error instead.
- If your program suspends coroutines inside one `run`, end the suspended calls of the interpreter in the reverse
  order of their start. If not, the process stops.
- `import led` and `from led import set` work. `from led import *` imports no name of the table.
- A module has no submodules: `import led.part` raises `ImportError`. With the feature `import` and without the
  feature [`dynamic-modules`](load-modules-on-demand.md), it raises `AttributeError`. Exception: with the feature
  `import`, a table with the entry `__path__` (the name of a directory) loads its submodules from the files of that
  directory.
- With the features `import` and `sys`, `import led` raises `ImportError` after `sys.path.clear()`, also if the script
  imported it before. With `dynamic-modules`, it works.

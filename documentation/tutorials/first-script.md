# Tutorial: run a Python script from a Rust program

In this lesson you make a desktop program in Rust that embeds Python. The program runs a script from a file. The script
calls a function that you write in Rust.

You need:

- a computer with Linux;
- Rust 1.85 or later, with Cargo;
- a C compiler (`cc`);
- Git.

You do not install Python.

## 1. Get the crates

The crates are not on crates.io. Make an empty folder, and get the source in it:

```sh
mkdir embed-python
cd embed-python
git clone https://github.com/AlixANNERAUD/micropython_rust
git -C micropython_rust submodule update --init
```

The last command gets the source of MicroPython. It can take some minutes. Do not add `--recursive`: it gets about
1.2 GB that the build does not need.

## 2. Make a program

```sh
cargo new hello-python
cd hello-python
cargo add --path ../micropython_rust/crates/micropython
```

## 3. Run one line of Python

Replace the content of `src/main.rs` with this program:

```rust
use std::io::Write;
use std::mem::MaybeUninit;

use micropython::{Host, Interpreter, Limits, SetupError};

/// The connection of the interpreter to your program.
struct Console;

impl Host for Console {
    fn write(&mut self, text: &[u8]) {
        let _ = std::io::stdout().write_all(text);
    }
}

fn main() -> Result<(), SetupError> {
    // All Python objects are in this buffer.
    let mut heap = [MaybeUninit::uninit(); 32 * 1024];
    let mut interpreter = Interpreter::new(&mut heap, Limits::default())?;

    interpreter.run(&mut Console, |python| {
        if let Err(error) = python.execute("print('Hello from Python')") {
            println!("{error}");
        }
    });
    Ok(())
}
```

Run it:

```sh
cargo run
```

The first build compiles MicroPython. The program then writes:

```text
Hello from Python
```

You have a Python interpreter in your program. The script has no function to open files or to use the network. This
is not a sandbox: run only scripts that you trust. See [the threat model](../explanation/threat-model.md).

## 4. Write the script in a file

Make the file `script.py` in the folder `hello-python`, beside `Cargo.toml`:

```python
import sensor

value = sensor.temperature()
if value < sensor.LIMIT:
    print("The temperature is", value)
else:
    print("Too hot")
```

The module `sensor` does not exist yet. Your program makes it in the next step.

## 5. Call Rust from Python

Replace the content of `src/main.rs` with this program:

```rust,no_run
use std::io::Write;
use std::mem::MaybeUninit;

use micropython::{
    Arguments, Error, Function, Host, Interpreter, Limits, Module, Object, Python, Value,
};

/// The connection of the interpreter to your program.
struct Console;

impl Host for Console {
    fn write(&mut self, text: &[u8]) {
        let _ = std::io::stdout().write_all(text);
    }
}

/// A Rust function that the script calls.
fn temperature<'python>(
    python: Python<'python>,
    _arguments: Arguments<'_, 'python>,
) -> Result<Object<'python>, Error<'python>> {
    python.object(21)
}

/// The Python module `sensor`.
const SENSOR: Module = Module {
    name: "sensor",
    entries: &[
        ("LIMIT", Value::Integer(30)),
        ("temperature", Value::Function(Function(&temperature))),
    ],
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let script = std::fs::read_to_string("script.py")?;

    let mut heap = [MaybeUninit::uninit(); 32 * 1024];
    let mut interpreter = Interpreter::new(&mut heap, Limits::default())?;
    interpreter.register(&SENSOR)?;

    interpreter.run(&mut Console, |python| {
        if let Err(error) = python.execute(&script) {
            let mut traceback = String::new();
            let _ = error.write_traceback(&mut traceback);
            eprint!("{traceback}");
        }
    });
    Ok(())
}
```

Run it:

```sh
cargo run
```

The program writes:

```text
The temperature is 21
```

Python called your Rust function `temperature`, and read your constant `LIMIT`.

## 6. Change the script

In `script.py`, change the line that starts with `value =` to:

```python
value = sensor.temperature() * 2
```

Run `cargo run` again. Cargo does not compile anything, and the program writes:

```text
Too hot
```

You changed the behaviour of the program without a new build.

## 7. Make an error

Add this line at the end of `script.py`:

```python
print(1 // 0)
```

Run `cargo run`. The program writes:

```text
Too hot
Traceback (most recent call last):
  File "<string>", line 8, in <module>
ZeroDivisionError: divide by zero
```

An error of the script does not stop your program. It comes to Rust as a value, and you decide what to do with it.

## Next steps

- [Write a module in Rust](../how-to/write-a-module.md), with arguments and state.
- [Handle errors](../how-to/handle-errors.md).
- [Stop a script](../how-to/stop-a-script.md) that does not end.
- [Run on bare metal](../how-to/run-on-bare-metal.md).
- [What Python a script can use](../reference/language.md).

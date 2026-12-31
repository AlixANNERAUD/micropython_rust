# How to stop or interrupt a script, or run other tasks

The interpreter calls `Host::poll` while a script runs. Use it to stop a script that takes too long, to interrupt it as
Control+C does, or to give the processor to other tasks. `Limits::poll_interval` sets how often.

## Stop a script

Give `Control::Stop` in `poll`. The script ends with `Error::Abort`. It cannot catch the stop, and its `finally`
blocks do not run.

This host stops after a number of calls. A firmware can instead read a timer, or a flag that an interrupt sets.

```rust
use core::mem::MaybeUninit;

use micropython::{Control, Error, Host, Interpreter, Limits};

struct Budget(u32);

impl Host for Budget {
    fn write(&mut self, _: &[u8]) {}

    fn poll(&mut self) -> Control {
        match self.0.checked_sub(1) {
            Some(left) => {
                self.0 = left;
                Control::Continue
            }
            None => Control::Stop,
        }
    }
}

fn main() -> Result<(), micropython::SetupError> {
    let mut heap = [MaybeUninit::uninit(); 16 * 1024];
    let mut interpreter = Interpreter::new(&mut heap, Limits::default())?;
    interpreter.run(&mut Budget(100), |python| {
        let result = python.execute("while True:\n    pass");
        assert!(matches!(result, Err(Error::Abort)));
    });
    Ok(())
}
```

The interpreter stays usable after the stop.

## Interrupt a script

Give `Control::Interrupt` in `poll`. The script gets a `KeyboardInterrupt`, and it can catch it. The active `finally`
blocks run, and also `__exit__` and `__aexit__`. If nothing catches the exception, the traceback shows the line of an
endless loop.

This host has a flag that a signal handler or an interrupt of a serial port sets when the user presses Control+C:

```rust
use core::mem::MaybeUninit;
use core::sync::atomic::{AtomicBool, Ordering};

use micropython::{Control, Host, Interpreter, Limits};

static CONTROL_C: AtomicBool = AtomicBool::new(false);

struct Terminal(String);

impl Host for Terminal {
    fn write(&mut self, text: &[u8]) {
        self.0.push_str(&String::from_utf8_lossy(text));
    }

    fn poll(&mut self) -> Control {
        if CONTROL_C.swap(false, Ordering::Relaxed) {
            Control::Interrupt
        } else {
            Control::Continue
        }
    }
}

fn main() -> Result<(), micropython::SetupError> {
    let mut heap = [MaybeUninit::uninit(); 16 * 1024];
    let mut interpreter = Interpreter::new(&mut heap, Limits::default())?;
    let mut terminal = Terminal(String::new());
    interpreter.run(&mut terminal, |mut python| {
        // The user presses Control+C during the loop.
        CONTROL_C.store(true, Ordering::Relaxed);
        let script = "try:\n    while True: pass\nfinally:\n    print('cleanup')";
        if let Err(error) = python.execute(script) {
            let _ = error.write_traceback(&mut python);
        }
    });
    assert!(terminal.0.starts_with("cleanup\nTraceback"));
    assert!(terminal.0.contains("line 2"));
    assert!(terminal.0.contains("KeyboardInterrupt"));
    Ok(())
}
```

The exception does not always come immediately:

- It comes when a loop starts its next turn, at the next start of a function, in a sleep or `input()`, or while a file or
  `random` waits. `os.listdir` and `os.ilistdir` can also raise it when they do not wait, and also each `__next__` of an
  [object of your program](give-objects-to-scripts.md).
- If the operation of Rust, such as `execute`, ends before that, the interrupt has no effect.
- If `close` waits, the interpreter first closes the file. The exception then comes.
- During an `import`, the interpreter first reads and parses the complete file. The exception then comes in the code of
  the module.
- If `close`, or a function of `Files` during an `import`, gives `NOT_READY` without an end, only `Control::Stop` ends
  the script.

It can also come during a clean-up, and then skip the rest of it. This occurs if a `finally` block, `__exit__` or
`__aexit__` contains a loop, a sleep, an `input()`, a file, a socket or `random` that waits, `os.listdir`, a `__next__` of an
object of your program, or a call of a Python function. The start of a function with the name `__exit__` or `__aexit__`
does not raise the exception. The wrapper of a decorator, a `lambda` and `__exit__ = release` have another name, so
their start raises it.

A script can catch each interrupt and continue. Give `Control::Stop` if the script does not end after some time.

## Interrupt a script that waits for input

`read_input` must not wait for a long time, because `poll` does not run during the call. If no byte is there, wait for
some milliseconds at most and give `Input::NotReady`. The interpreter then calls `poll`, and calls `read_input` again.

## Stop or interrupt a script during a long sleep

By default, one call of `sleep` asks for at most 10 milliseconds, and `poll` follows each call. A program that can end
a wait at the time of the request can use fewer, longer calls:

1. Set `Limits::sleep_interval` to a larger number of microseconds.
2. In `sleep`, wait for the time or for the request. Return at the first of the two.
3. Give `Control::Stop` or `Control::Interrupt` in the next call of `poll`.
4. Implement `Host::monotonic` with a clock that moves.

Step 4 is necessary. Until the clock moves, the interpreter counts the time that it asked for. If `sleep` returns early
for another reason, a sleep without a clock is thus shorter than the script asked for.

## Run other tasks

`poll` and `sleep` are normal functions, not `async` functions. To run other tasks during a script, run the
interpreter on its own stack, and leave that stack in `poll` and `sleep`:

- in a task of a real-time operating system, block or yield in `poll` and `sleep`;
- on one thread, run the interpreter in a coroutine, and suspend it in `poll` and `sleep`. The example
  [`cooperative`](../../crates/micropython/examples/cooperative.rs) does this.

Obey these rules:

- Let a suspended script come to its end. To end it early, give `Control::Stop` in `poll` and resume it until it returns.
- Do not drop a suspended coroutine: the unwind through the C code stops the process.
- If your program loses a suspended interpreter, see [how to recover it](recover-a-lost-interpreter.md).

## What `poll` does not stop

One long operation in C does not call `poll`, for example `sum(range(10000000))` or a sort of a large list. See
[the limits](../reference/limits.md).

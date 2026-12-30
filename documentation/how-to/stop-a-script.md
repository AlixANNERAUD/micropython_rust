# How to stop a script or run other tasks

The interpreter calls `Host::poll` while a script runs. Use it to stop a script that takes too long, or to give the
processor to other tasks. `Limits::poll_interval` sets how often.

## Stop a script

Give `ControlFlow::Break` in `poll`. The script ends with `Error::Abort`. It cannot catch the stop, and its `finally`
blocks do not run.

This host stops after a number of calls. A firmware can instead read a timer, or a flag that an interrupt sets.

```rust
use core::mem::MaybeUninit;
use core::ops::ControlFlow;

use micropython::{Error, Host, Interpreter, Limits};

struct Budget(u32);

impl Host for Budget {
    fn write(&mut self, _: &[u8]) {}

    fn poll(&mut self) -> ControlFlow<()> {
        match self.0.checked_sub(1) {
            Some(left) => {
                self.0 = left;
                ControlFlow::Continue(())
            }
            None => ControlFlow::Break(()),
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

## Stop a script during a long sleep

By default, one call of `sleep` asks for at most 10 milliseconds, and `poll` follows each call. A program that can end
a wait at the time of the stop can use fewer, longer calls:

1. Set `Limits::sleep_interval` to a larger number of microseconds.
2. In `sleep`, wait for the time or for the stop request. Return at the first of the two.
3. Give `Break` in the next call of `poll`.
4. Implement `Host::monotonic` with a clock that moves.

Step 4 is necessary. Until the clock moves, the interpreter counts the time that it asked for. If `sleep` returns early
for another reason than a stop, a sleep without a clock is thus shorter than the script asked for.

## Run other tasks

`poll` and `sleep` are normal functions, not `async` functions. To run other tasks during a script, run the
interpreter on its own stack, and leave that stack in `poll` and `sleep`:

- in a task of a real-time operating system, block or yield in `poll` and `sleep`;
- on one thread, run the interpreter in a coroutine, and suspend it in `poll` and `sleep`. The example
  [`cooperative`](../../crates/micropython/examples/cooperative.rs) does this.

Obey these rules:

- Let a suspended script come to its end. To end it early, give `Break` in `poll` and resume it until it returns.
- Do not drop a suspended coroutine: the unwind through the C code stops the process.
- If your program loses a suspended interpreter, see [how to recover it](recover-a-lost-interpreter.md).

## What `poll` does not stop

One long operation in C does not call `poll`, for example `sum(range(10000000))` or a sort of a large list. See
[the limits](../reference/limits.md).

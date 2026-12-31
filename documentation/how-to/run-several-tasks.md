# How to run several tasks in a script

With the feature `asyncio`, a script can run tasks that wait, for example one task that blinks a light and one that
reads a sensor each second. This page is about tasks of the script. To run other tasks of your program during a script,
see [how to stop a script or run other tasks](stop-a-script.md#run-other-tasks).

## 1. Turn on the feature

```sh
cargo add micropython --features asyncio
```

The feature also turns on `bytecode`, `extended-language` and `time`. The module is in your program: a script can
`import asyncio` without a line of Rust for it.

## 2. Give the host a clock

The module needs `Host::monotonic` with a clock that moves. Without it, a task that waits for a short time in a loop can
keep the other tasks from running.

```rust
use std::time::{Duration, Instant};

use core::mem::MaybeUninit;
use micropython::{Host, Interpreter, Limits};

struct Console(Instant);

impl Host for Console {
    fn write(&mut self, text: &[u8]) {
        print!("{}", String::from_utf8_lossy(text));
    }

    fn monotonic(&mut self) -> u64 {
        self.0.elapsed().as_micros() as u64
    }

    fn sleep(&mut self, microseconds: u32) {
        std::thread::sleep(Duration::from_micros(microseconds.into()));
    }
}

const SCRIPT: &str = "
import asyncio

async def blink():
    while True:
        print('blink')
        await asyncio.sleep_ms(10)

async def main():
    task = asyncio.create_task(blink())
    await asyncio.sleep_ms(35)
    task.cancel()

asyncio.run(main())
";

fn main() -> Result<(), micropython::SetupError> {
    let mut heap = [MaybeUninit::uninit(); 32 * 1024];
    let mut interpreter = Interpreter::new(&mut heap, Limits::default())?;
    interpreter.run(&mut Console(Instant::now()), |python| {
        python.execute(SCRIPT).unwrap();
    });
    Ok(())
}
```

## 3. Write the tasks

A task is a coroutine, which `async def` defines. `asyncio.run` runs one coroutine until it ends. In it:

- `asyncio.create_task` starts another task.
- `await asyncio.sleep(seconds)` and `await asyncio.sleep_ms(milliseconds)` let the other tasks run.
- `await asyncio.gather(a(), b())` runs coroutines together and gives their results.
- `await asyncio.wait_for(a(), seconds)` cancels `a` after a time, and raises `asyncio.TimeoutError`.
- `task.cancel()` raises `asyncio.CancelledError` in the task.

A task runs until it waits. A task that loops without `await` keeps all other tasks from running.
A [socket](give-network-access.md) that waits does the same. In a task, use
[the streams](use-connections-in-tasks.md).

When `run` ends, the tasks that did not end stop, and their `finally` blocks do not run. Cancel a task and await it if
its clean-up is necessary:

```python
task.cancel()
try:
    await task
except asyncio.CancelledError:
    pass
```

## 4. Wait for something that Rust knows

Rust cannot wake a task. A task asks a function of [your module](write-a-module.md) in a loop:

```python
async def pressed():
    while not board.button():
        await asyncio.sleep_ms(20)
```

## Stop a script with tasks

`Control::Stop` and `Control::Interrupt` of `Host::poll` work as in a script with no task, also while all tasks sleep.
The next `asyncio.run` starts with no task.

For all differences from CPython, see [the language page](../reference/language.md#the-module-asyncio).

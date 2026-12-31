//! The module `asyncio` of the crate. The clock of `TestHost` moves only in `sleep`.

use micropython::*;

use crate::common::*;

/// The functions that the scripts of this file use.
const PRELUDE: &str = "
import asyncio, time
async def after(milliseconds, value=None):
    await asyncio.sleep_ms(milliseconds)
    return value
async def fail(milliseconds, message='failed'):
    await asyncio.sleep_ms(milliseconds)
    raise ValueError(message)
def raises(kind, function):
    try:
        function()
    except kind as error:
        return str(error)
    raise AssertionError('no ' + str(kind))
";

/// Run a script after `PRELUDE`, and give its output.
fn output(host: &mut TestHost, script: &str) -> String {
    host.output.clear();
    with(host, |python| {
        python.execute(PRELUDE).unwrap();
        if let Err(error) = python.execute(script) {
            let mut text = String::new();
            error.write_traceback(&mut text).unwrap();
            panic!("{text}");
        }
    });
    host.text().to_owned()
}

fn check(script: &str) -> String {
    output(&mut TestHost::default(), script)
}

#[test]
fn run_and_sleep() {
    let mut host = TestHost::default();
    let script = "
async def main():
    print('start')
    await asyncio.sleep(1)
    await asyncio.sleep_ms(500)
    await asyncio.sleep_ms(-5)
    return 7
print(asyncio.run(main()))
print(asyncio.run(after(10, 'again')))
";
    assert_eq!(output(&mut host, script), "start\n7\nagain\n");
    assert_eq!(host.slept, 1_510_000);
}

/// The tasks wait at the same time, and run in the order of their times.
#[test]
fn several_tasks() {
    let mut host = TestHost::default();
    let script = "
log = []
async def step(name, milliseconds, count):
    for i in range(count):
        await asyncio.sleep_ms(milliseconds)
        log.append(name)
    return name
async def main():
    tasks = [asyncio.create_task(step('a', 30, 2)), asyncio.create_task(step('b', 20, 3))]
    assert not tasks[0].done()
    for task in tasks:
        print(await task, task.done())
    print(await tasks[0])
    # Tasks with the same time run in the order of their `sleep`.
    first = asyncio.create_task(step('c', 5, 1))
    second = asyncio.create_task(step('d', 5, 1))
    await second
asyncio.run(main())
print(''.join(log))
";
    assert_eq!(output(&mut host, script), "a True\nb True\na\nbababcd\n");
    assert_eq!(host.slept, 65_000);
}

#[test]
fn results_and_wrong_use() {
    let script = "
async def who():
    return asyncio.current_task()
async def nested():
    task = asyncio.create_task(who())
    assert await task is task
    assert asyncio.current_task() is not task
    other = after(1)
    print(raises(RuntimeError, lambda: asyncio.run(other)))
    print(raises(TypeError, lambda: asyncio.create_task(5)))
    task = asyncio.create_task(fail(1, 'twice'))
    for i in range(2):
        try:
            await task
        except ValueError as error:
            print(error)
    await asyncio.create_task(fail(1))
print(raises(ValueError, lambda: asyncio.run(nested())))
print(raises(TypeError, lambda: asyncio.run(5)))
print(raises(RuntimeError, asyncio.current_task))
coroutine = after(1)
print(raises(RuntimeError, lambda: asyncio.create_task(coroutine)))
print(asyncio.run(coroutine))
";
    assert_eq!(
        check(script),
        "run in a task\ncoroutine expected\ntwice\ntwice\nfailed\ncoroutine expected\n\
         no loop runs\nno loop runs\nNone\n"
    );
}
#[test]
fn cancel() {
    let script = "
async def forever(name):
    try:
        while True:
            await asyncio.sleep(100)
    except asyncio.CancelledError:
        print('cancelled', name)
        raise
async def waits(name, awaitable):
    try:
        await awaitable
    except asyncio.CancelledError:
        print('cancelled', name)
        raise
async def cancelled(task):
    try:
        await task
    except asyncio.CancelledError:
        assert task.done()
        return True
async def main():
    start = time.ticks_ms()
    # Before its start: the body does not run.
    task = asyncio.create_task(forever('new'))
    assert task.cancel()
    assert await cancelled(task)
    assert not task.cancel()
    # In a sleep.
    task = asyncio.create_task(forever('sleeping'))
    await asyncio.sleep_ms(1)
    assert task.cancel() and task.cancel()
    assert await cancelled(task)
    # A task that waits for another task: both end.
    inner = asyncio.create_task(forever('inner'))
    outer = asyncio.create_task(waits('outer', inner))
    await asyncio.sleep_ms(1)
    assert outer.cancel()
    assert await cancelled(outer)
    assert inner.done()
    # An event.
    event = asyncio.Event()
    task = asyncio.create_task(waits('event', event.wait()))
    await asyncio.sleep_ms(1)
    task.cancel()
    assert await cancelled(task)
    event.set()
    await asyncio.sleep_ms(1)
    # A complete task.
    task = asyncio.create_task(after(0))
    await task
    assert not task.cancel()
    # A task cannot cancel itself.
    print(raises(RuntimeError, asyncio.current_task().cancel))
    # A task that waits for this one passes its cancel to it.
    task = asyncio.create_task(waits('never', asyncio.current_task()))
    await asyncio.sleep_ms(1)
    print(raises(RuntimeError, task.cancel))
    assert time.ticks_diff(time.ticks_ms(), start) < 100
asyncio.run(main())
";
    assert_eq!(
        check(script),
        "cancelled sleeping\ncancelled inner\ncancelled outer\ncancelled event\n\
         cannot cancel the current task\ncannot cancel the current task\n"
    );
}

/// A cancel of the task that waits for a lock must not lose the lock.
#[test]
fn locks_and_events() {
    let script = "
async def use(lock, name, milliseconds=10):
    async with lock:
        print('in', name, lock.locked())
        await asyncio.sleep_ms(milliseconds)
    return name
async def waits(event, name):
    print(name, await event.wait())
async def main():
    event = asyncio.Event()
    tasks = [asyncio.create_task(waits(event, name)) for name in 'de']
    await asyncio.sleep_ms(1)
    assert not event.is_set()
    event.set()
    assert event.is_set()
    await asyncio.gather(*tasks)
    event.clear()
    assert not event.is_set()
    lock = asyncio.Lock()
    assert not lock.locked()
    print(raises(RuntimeError, lock.release))
    await asyncio.gather(use(lock, 'a'), use(lock, 'b'), use(lock, 'c'))
    assert not lock.locked()
    # `b` waits, and another task cancels it.
    tasks = [asyncio.create_task(use(lock, name)) for name in 'abc']
    await asyncio.sleep_ms(1)
    tasks[1].cancel()
    await tasks[2]
    # `a` releases the lock to `b`, then a cancel comes before `b` runs.
    assert await lock.acquire()
    tasks = [asyncio.create_task(use(lock, name)) for name in 'bc']
    await asyncio.sleep_ms(1)
    lock.release()
    assert lock.locked()
    # The lock is for `b`, so nobody can release it before `b` runs.
    print(raises(RuntimeError, lock.release))
    tasks[0].cancel()
    print(await tasks[1])
    assert not lock.locked()
asyncio.run(main())
";
    assert_eq!(
        check(script),
        "d True\ne True\nLock not acquired\nin a True\nin b True\nin c True\nin a True\nin c True\n\
         Lock not acquired\nin c True\nc\n"
    );
}

#[test]
fn gather() {
    let mut host = TestHost::default();
    let script = "
async def main():
    print(await asyncio.gather(after(30, 'a'), after(10, 'b'), asyncio.create_task(after(20, 'c'))))
    print(await asyncio.gather())
    # The first exception ends `gather`. The other task continues.
    other = asyncio.create_task(after(50, 'other'))
    try:
        await asyncio.gather(other, fail(10))
    except ValueError as error:
        print(error, other.done())
    print(await other)
    print(await asyncio.gather(fail(5), after(1, 'd'), return_exceptions=True))
    # A task that is complete, and the same task twice.
    task = asyncio.create_task(after(0, 'e'))
    await task
    print(await asyncio.gather(task, task))
    # A cancel of `gather` cancels its tasks.
    tasks = [asyncio.create_task(after(1000)) for i in range(2)]
    waiter = asyncio.create_task(asyncio.gather(*tasks))
    await asyncio.sleep_ms(1)
    waiter.cancel()
    try:
        await waiter
    except asyncio.CancelledError:
        await asyncio.sleep_ms(1)
        print('cancelled', [task.done() for task in tasks])
    # A cancelled task ends `gather`, and the other one continues.
    tasks = [asyncio.create_task(after(100)) for i in range(2)]
    waiter = asyncio.create_task(asyncio.gather(*tasks))
    await asyncio.sleep_ms(1)
    tasks[0].cancel()
    try:
        await waiter
    except asyncio.CancelledError:
        print('cancelled', [task.done() for task in tasks])
asyncio.run(main())
";
    assert_eq!(
        output(&mut host, script),
        "['a', 'b', 'c']\n[]\nfailed False\nother\n\
         [ValueError('failed',), 'd']\n['e', 'e']\ncancelled [True, True]\ncancelled [True, False]\n"
    );
}

#[test]
fn wait_for() {
    let mut host = TestHost::default();
    let script = "
async def timeout(awaitable):
    try:
        print(await awaitable)
    except asyncio.TimeoutError:
        print('timeout')
async def stubborn():
    try:
        await asyncio.sleep(100)
    except asyncio.CancelledError:
        return 'ignored the cancel'
async def main():
    await timeout(asyncio.wait_for(after(10, 'in time'), 1))
    await timeout(asyncio.wait_for_ms(after(1000), 10))
    await timeout(asyncio.wait_for_ms(after(10, 'no limit'), None))
    await timeout(asyncio.wait_for(after(10, 'no limit'), None))
    await timeout(asyncio.wait_for_ms(stubborn(), 10))
    # The task and the time end in the same turn.
    await timeout(asyncio.wait_for_ms(after(10, 'same time'), 10))
    task = asyncio.create_task(after(0, 'complete'))
    await task
    for i in range(3):
        await timeout(asyncio.wait_for_ms(task, 0))
    try:
        await asyncio.wait_for_ms(fail(1), 10)
    except ValueError as error:
        print(error)
    # A cancel of `wait_for` cancels the task.
    task = asyncio.create_task(after(1000))
    waiter = asyncio.create_task(asyncio.wait_for_ms(task, 500))
    await asyncio.sleep_ms(1)
    waiter.cancel()
    try:
        await waiter
    except asyncio.CancelledError:
        print('cancelled', task.done())
    # A wrong time raises in the caller, not in another task.
    for wrong in ([], 'ab', 1):
        try:
            await asyncio.wait_for_ms(wrong, 1)
        except TypeError:
            print('refused')
    for wrong in ('1', [], {}):
        try:
            await asyncio.wait_for_ms(after(1), wrong)
        except TypeError:
            print('refused')
asyncio.run(main())
";
    assert_eq!(
        output(&mut host, script),
        "in time\ntimeout\nno limit\nno limit\nignored the cancel\nsame time\n\
         complete\ncomplete\ncomplete\nfailed\ncancelled True\n\
         refused\nrefused\nrefused\nrefused\nrefused\nrefused\n"
    );
    assert!(host.slept < 100_000, "{}", host.slept);
}

/// A cancel from another task must have its effect when it comes near the end of the time.
#[test]
fn cancel_and_timeout() {
    let script = "
async def slow():
    try:
        await asyncio.sleep(100)
    except asyncio.CancelledError:
        await asyncio.sleep_ms(50)
        raise
async def outcome(awaitable):
    try:
        return await awaitable
    except asyncio.CancelledError:
        return 'cancelled'
    except asyncio.TimeoutError:
        return 'timeout'
async def main():
    # Before the end of the time, at this moment, and in the clean-up.
    for milliseconds in (8, 10, 12):
        task = asyncio.create_task(asyncio.wait_for_ms(slow(), 10))
        await asyncio.sleep_ms(milliseconds)
        task.cancel()
        print(await outcome(task))
    # A task that waits for its child refuses a cancel by it: this cancel does not count.
    async def child(parent):
        await asyncio.sleep_ms(1)
        print(raises(RuntimeError, parent.cancel))
        await asyncio.sleep_ms(100)
    task = asyncio.create_task(child(asyncio.current_task()))
    print(await outcome(asyncio.wait_for_ms(task, 10)))
    for inner, outer in ((10, 10), (10, 20), (20, 10)):
        print(await outcome(asyncio.wait_for_ms(asyncio.wait_for_ms(slow(), inner), outer)))
    # `wait_for` gives the lock to its caller, or nobody has it.
    lock = asyncio.Lock()
    await lock.acquire()
    task = asyncio.create_task(asyncio.wait_for_ms(lock.acquire(), 50))
    await asyncio.sleep_ms(1)
    lock.release()
    await asyncio.sleep_ms(0)
    task.cancel()
    assert lock.locked() == (await outcome(task) is True)
asyncio.run(main())
";
    assert_eq!(
        check(script),
        "cancelled\ncancelled\ncancelled\ncannot cancel the current task\ntimeout\n\
         timeout\ntimeout\ntimeout\n"
    );
}

/// The cancel of a task that waits for its own lock must not release the lock.
#[test]
fn lock_that_the_task_holds() {
    let script = "
async def twice(lock):
    async with lock:
        try:
            await lock.acquire()
        except asyncio.CancelledError:
            await asyncio.sleep_ms(5)
            print('out a')
async def use(lock, name):
    async with lock:
        print('in', name)
        await asyncio.sleep_ms(5)
        print('out', name)
async def main():
    lock = asyncio.Lock()
    tasks = [asyncio.create_task(task) for task in (twice(lock), use(lock, 'b'), use(lock, 'c'))]
    await asyncio.sleep_ms(1)
    tasks[0].cancel()
    await asyncio.gather(*tasks)
    assert not lock.locked()
asyncio.run(main())
";
    assert_eq!(check(script), "out a\nin b\nout b\nin c\nout c\n");
}

/// MicroPython waits without end here.
#[test]
fn all_tasks_wait() {
    let script = "
async def main():
    await asyncio.Event().wait()
print(raises(RuntimeError, lambda: asyncio.run(main())))
async def itself():
    await asyncio.current_task()
print(raises(RuntimeError, lambda: asyncio.run(itself())))
async def each_other():
    async def second():
        await first
    first = asyncio.current_task()
    await asyncio.create_task(second())
print(raises(RuntimeError, lambda: asyncio.run(each_other())))
print(asyncio.run(after(1, 'usable')))
";
    assert_eq!(
        check(script),
        "all tasks wait\ntasks await each other\ntasks await each other\nusable\n"
    );
}

/// The streams need the feature `socket`.
#[cfg(not(feature = "socket"))]
#[test]
fn no_streams() {
    let script = "
names = ('open_connection', 'start_server', 'Stream', 'StreamReader', 'StreamWriter')
for name in names:
    assert not hasattr(asyncio, name)
    raises(ImportError, lambda: exec('from asyncio import ' + name))
print('done')
";
    assert_eq!(check(script), "done\n");
}

/// An exception in a task that nobody awaits goes to the output.
#[test]
fn unretrieved_exception() {
    let script = "
async def main():
    asyncio.create_task(fail(1, 'lost'))
    awaited = asyncio.create_task(fail(1, 'seen'))
    try:
        await awaited
    except ValueError:
        pass
    await asyncio.sleep_ms(5)
    print('main continues')
    # This one fails in the last turn of the loop.
    asyncio.create_task(fail(0, 'last'))
    await asyncio.sleep_ms(0)
    await asyncio.sleep_ms(0)
asyncio.run(main())
print('end')
";
    assert_eq!(
        check(script),
        "Task exception wasn't retrieved: ValueError('lost',)\nmain continues\n\
         Task exception wasn't retrieved: ValueError('last',)\nend\n"
    );
}

/// A second `run` starts with no task.
#[test]
fn no_task_stays() {
    let script = "
async def log(name):
    await asyncio.sleep_ms(1)
    print(name)
async def main(fails):
    asyncio.create_task(log('old'))
    if fails:
        raise ValueError
raises(ValueError, lambda: asyncio.run(main(True)))
asyncio.run(main(False))
asyncio.run(after(10))
print('end')
";
    assert_eq!(check(script), "end\n");
}

/// `ticks_ms` of a 32-bit target wraps after 2^30 milliseconds.
#[test]
fn ticks_wrap() {
    for before in [0, 1, 15, 25] {
        let mut host = TestHost {
            slept: ((1 << 30) - before) * 1000,
            ..TestHost::default()
        };
        let start = host.slept;
        let script = "
async def log(name, milliseconds):
    await asyncio.sleep_ms(milliseconds)
    print(name)
async def main():
    await asyncio.gather(log('c', 30), log('a', 10), log('b', 20))
    print(await asyncio.wait_for_ms(after(10, 'in time'), 40))
asyncio.run(main())
";
        assert_eq!(output(&mut host, script), "a\nb\nc\nin time\n");
        assert_eq!(host.slept - start, 40_000);
    }
}

const LOOP: &str = "
async def main():
    try:
        while True:
            await asyncio.sleep_ms(50)
    finally:
        print('finally')
try:
    asyncio.run(main())
except KeyboardInterrupt:
    print('interrupt')
";

const AGAIN: &str = "
async def again():
    await asyncio.gather(after(5), after(1))
    print('again', asyncio.current_task() is not None)
asyncio.run(again())
";

/// A stop does not run the `finally` blocks, and the next `run` of `asyncio` works.
#[test]
fn stop_and_interrupt() {
    let _lock = lock();
    let mut heap = heap(65536);
    let mut interpreter = Interpreter::new(&mut heap, LIMITS).unwrap();
    let mut host = TestHost::default();
    interpreter.run(&mut host, |python| python.execute(PRELUDE).unwrap());
    // The calls of `poll` stop the script in the sleep of the loop, in the task and in between.
    for polls in (0..60).step_by(3) {
        host.output.clear();
        host.polls = 0;
        host.polls_before_stop = Some(polls);
        interpreter.run(&mut host, |python| {
            let error = python.execute(LOOP).unwrap_err();
            assert!(matches!(error, Error::Abort), "{error}");
        });
        assert_eq!(host.text(), "");
        host.polls_before_stop = None;
        interpreter.run(&mut host, |python| python.execute(AGAIN).unwrap());
        assert_eq!(host.text(), "again True\n");
    }
    // Also in the same `run` of the interpreter.
    host.output.clear();
    host.polls = 0;
    host.polls_before_stop = Some(30);
    interpreter.run(&mut host, |python| {
        assert!(matches!(python.execute(LOOP), Err(Error::Abort)));
    });
    host.polls_before_stop = None;
    interpreter.run(&mut host, |python| python.execute(AGAIN).unwrap());

    // The interrupt ends `run`, also through the `finally` block of the task.
    for first in (0..60).step_by(3) {
        host.output.clear();
        host.polls = 0;
        host.interrupts = first..first + 1;
        let caught = interpreter.run(&mut host, |python| {
            python.execute(LOOP).map_err(|error| error.to_string())
        });
        // Before the `try` of the script, the interrupt ends the script.
        match caught {
            Ok(()) => assert!(host.text().ends_with("interrupt\n"), "{first}"),
            Err(error) => assert!(error.contains("KeyboardInterrupt"), "{first}: {error}"),
        }
        host.interrupts = 0..0;
        host.output.clear();
        interpreter.run(&mut host, |python| python.execute(AGAIN).unwrap());
        assert_eq!(host.text(), "again True\n");
    }
}

/// Objects that the functions and the objects of `asyncio` do not expect. Each case ends with a
/// result or with a Python exception. A time from such an object can be long, so `poll` stops it.
#[test]
fn strange_objects() {
    const CASES: &str = "
import asyncio
saved = [(name, getattr(asyncio, name)) for name in ('_queue', '_current', '_loop', '_asyncio',
         'time', 'Task', 'Event', '_push', '_running', 'CancelledError')]
# New objects for each case: a case can change them.
def value(index):
    return (None, 0, -1, 1 << 29, 'x', b'x', [], [1], (), {}, {1: 2}, object(), int, print,
            asyncio, ValueError(), range(3), True, asyncio.Event(), asyncio.Lock(),
            asyncio.Task(None))[index]
async def call(index):
    for function in (asyncio.create_task, asyncio.sleep, asyncio.sleep_ms, asyncio.gather,
                     lambda v: asyncio.wait_for(v, 1), lambda v: asyncio.wait_for(after(1), v),
                     lambda v: asyncio.wait_for_ms(after(1), v), asyncio.Task.__iter__,
                     asyncio.Task.cancel, asyncio.Event.wait, asyncio.Event.set, asyncio.Lock.acquire,
                     asyncio.Lock.release, asyncio.Lock.__aenter__, asyncio.run, asyncio._push,
                     asyncio._report, asyncio._task, asyncio._sleep_until):
        try:
            await function(value(index))
        except BaseException:
            pass
async def change(name, index):
    event = asyncio.Event()
    lock = asyncio.Lock()
    await lock.acquire()
    tasks = [asyncio.create_task(after(1)), asyncio.create_task(event.wait()),
             asyncio.create_task(lock.acquire())]
    tasks.append(asyncio.create_task(asyncio.gather(tasks[0], tasks[1])))
    await asyncio.sleep_ms(0)
    for target in tasks + [event, lock]:
        if hasattr(target, name):
            setattr(target, name, value(index))
    for action in [task.cancel for task in tasks] + [event.set, lock.release]:
        try:
            action()
        except Exception:
            pass
    for task in tasks:
        try:
            await asyncio.wait_for_ms(task, 1)
        except BaseException:
            pass
async def replace(name, index):
    asyncio.create_task(after(1))
    setattr(asyncio, name, value(index))
    await asyncio.wait_for_ms(asyncio.gather(after(1), after(2)), 10)
def case(number):
    index, kind = divmod(number, 20)
    for name, original in saved:
        setattr(asyncio, name, original)
    if kind == 0:
        coroutine = call(index)
    elif kind <= 9:
        coroutine = change(('coroutine', 'data', 'waiting', 'cancelling', 'result', 'error',
                            'unseen', 'key', 'state')[kind - 1], index)
    else:
        coroutine = replace(saved[kind - 10][0], index)
    try:
        asyncio.run(coroutine)
    except BaseException:
        pass
";
    let _lock = lock();
    let mut heap = heap(256 * 1024);
    let mut interpreter = Interpreter::new(&mut heap, LIMITS).unwrap();
    let mut host = TestHost::default();
    interpreter.run(&mut host, |python| {
        python.execute(PRELUDE).unwrap();
        python.execute(CASES).unwrap();
    });
    for number in 0..21 * 20 {
        host.polls = 0;
        host.polls_before_stop = Some(20_000);
        let case = format!("case({number})");
        interpreter.run(&mut host, |python| match python.execute(&case) {
            Ok(()) | Err(Error::Abort) => {}
            Err(error) => panic!("case {number}: {error}"),
        });
    }
    host.polls_before_stop = None;
    interpreter.run(&mut host, |python| {
        python
            .execute("case(0)\nassert asyncio.run(after(1, 'usable')) == 'usable'")
            .unwrap();
    });
}

/// No memory stays after many turns of the loop.
#[test]
fn memory() {
    let _lock = lock();
    let mut heap = heap(32 * 1024);
    let mut interpreter = Interpreter::new(&mut heap, LIMITS).unwrap();
    let mut host = TestHost::default();
    let script = "
async def forever():
    while True:
        await asyncio.sleep(10)
async def use(lock, event):
    async with lock:
        event.set()
async def main():
    server = asyncio.create_task(forever())
    lock = asyncio.Lock()
    for i in range(10000):
        await asyncio.sleep_ms(1)
        event = asyncio.Event()
        await asyncio.gather(use(lock, event), event.wait())
        await asyncio.wait_for_ms(after(0), 5)
        try:
            await asyncio.wait_for_ms(after(5), 1)
        except asyncio.TimeoutError:
            pass
        try:
            await asyncio.gather(server, fail(0))
        except ValueError:
            pass
    print('end')
asyncio.run(main())
";
    interpreter.run(&mut host, |python| {
        python.execute(PRELUDE).unwrap();
        python.execute(script).unwrap();
    });
    assert_eq!(host.text(), "end\n");
}

/// The module of the crate comes before those of the program.
#[test]
fn before_the_program() {
    struct Records(TestHost, Vec<String>);

    impl Host for Records {
        fn write(&mut self, text: &[u8]) {
            Host::write(&mut self.0, text);
        }
        fn module(&mut self, name: &str) -> Option<ModuleSource> {
            self.1.push(name.to_owned());
            None
        }
    }

    let _lock = lock();
    let mut heap = heap(65536);
    let mut interpreter = Interpreter::new(&mut heap, LIMITS).unwrap();
    let mut host = Records(TestHost::default(), Vec::new());
    interpreter.run(&mut host, |python| {
        python
            .execute("import asyncio\nimport asyncio as again\nassert asyncio is again\nprint(asyncio.__name__)")
            .unwrap();
        assert!(python.execute("import other").is_err());
    });
    assert_eq!(host.1, ["other"]);
    assert_eq!(host.0.text(), "asyncio\n");
}

# MicroPython asyncio module
# MIT license; Copyright (c) 2019-2022 Damien P. George
#
# Changed for this crate: the streams are in `asyncio_streams.py`, and the queues are lists. A script
# can change each object of this module, so the module must stay in Python: only Python code checks
# each access.

import _asyncio
import time


class CancelledError(BaseException):
    pass


class TimeoutError(Exception):
    pass


# With the feature `socket`. The streams take heap only from their first use. A name that they do
# not have gives `AttributeError` too: a check of the names here would take more heap.
if _asyncio.streams:

    def __getattr__(name):
        import _asyncio_streams

        return getattr(_asyncio_streams, name)


# The tasks to run, in the order of their `key`, a time of `ticks_ms`.
_queue = []
# The task that runs.
_current = None
# The operation of Rust in which `run` waits. A stop leaves it, so `_running` compares it.
_loop = None


def _running():
    return _loop == _asyncio.operation()


def _push(task, key=None):
    task.data = None
    task.key = time.ticks_ms() if key is None else key
    index = len(_queue)
    while index and time.ticks_diff(task.key, _queue[index - 1].key) < 0:
        index -= 1
    _queue.insert(index, task)


class Task:
    def __init__(self, coroutine):
        self.coroutine = coroutine
        # What the task waits for: the list of an `Event` or a `Lock`, or a `Task`.
        self.data = None
        # The tasks and the events that wait for the end of the task. `None`: it ended.
        self.waiting = []
        self.cancelling = False
        # The number of cancels, so that `wait_for_ms` knows if there is one that is not its own.
        self.cancels = 0
        self.result = self.error = None
        # The exception that nobody got.
        self.unseen = None

    def done(self):
        return self.waiting is None

    def cancel(self):
        if self.done():
            return False
        # A task that waits for another task passes the cancel to it.
        task = self
        while isinstance(task.data, Task):
            task = task.data
        if task is _current:
            raise RuntimeError("cannot cancel the current task")
        waiter = self
        while waiter is not task:
            waiter.cancels += 1
            waiter = waiter.data
        task.cancels += 1
        queue = task.data if isinstance(task.data, list) else _queue
        if task in queue:
            queue.remove(task)
        _push(task)
        task.cancelling = True
        return True

    def __iter__(self):
        if not self.done():
            task = self
            while isinstance(task, Task):
                if task is _current:
                    raise RuntimeError("tasks await each other")
                task = task.data
            self.waiting.append(_current)
            _current.data = self
            yield
        self.unseen = None
        if self.error is not None:
            raise self.error
        return self.result

    def _end(self, result, error):
        self.result = result
        self.error = error
        waiting = self.waiting
        self.waiting = None
        for waiter in waiting:
            if isinstance(waiter, Event):
                waiter.set()
            else:
                _push(waiter)
        if not waiting and isinstance(error, Exception):
            # Report it at the next turn, if no task awaits it before.
            self.unseen = error
            _push(self)


def _report(task):
    if task.unseen is not None:
        print("Task exception wasn't retrieved:", repr(task.unseen))
        task.unseen = None


def create_task(coroutine):
    if not hasattr(coroutine, "send"):
        raise TypeError("coroutine expected")
    current_task()  # Raises if no loop runs.
    task = Task(coroutine)
    _push(task)
    return task


def current_task():
    if not _running():
        raise RuntimeError("no loop runs")
    return _current


def run(coroutine):
    global _current, _loop
    if _running():
        raise RuntimeError("run in a task")
    _queue.clear()
    _loop = _asyncio.operation()
    try:
        main = create_task(coroutine)
        while not main.done():
            if not _queue:
                raise RuntimeError("all tasks wait")
            task = _queue.pop(0)
            delay = time.ticks_diff(task.key, time.ticks_ms())
            if delay > 0:
                time.sleep_ms(delay)
            if task.done():
                _report(task)
                continue
            _current = task
            try:
                if task.cancelling:
                    task.cancelling = False
                    task.coroutine.throw(CancelledError)
                else:
                    task.coroutine.send(None)
            except StopIteration as stop:
                task._end(stop.value, None)
            except (CancelledError, Exception) as error:  # noqa: BLE001, the task has it
                task._end(None, error)
        main.unseen = None
        for task in _queue:
            _report(task)
        if main.error is not None:
            raise main.error
        return main.result
    finally:
        _queue.clear()
        _current = _loop = None


# The key is computed at the call, so a wrong time raises in the caller.
def sleep_ms(milliseconds):
    return _sleep_until(time.ticks_add(time.ticks_ms(), max(0, milliseconds)))


def _sleep_until(key):
    _push(_current, key)
    yield


def sleep(seconds):
    return sleep_ms(int(seconds * 1000))


def _task(awaitable):
    return awaitable if isinstance(awaitable, Task) else create_task(awaitable)


async def wait_for_ms(awaitable, timeout):
    if not hasattr(awaitable, "send") and not isinstance(awaitable, Task):
        raise TypeError("coroutine expected")
    if timeout is None:
        return await awaitable
    caller = _current
    cancels = caller.cancels
    expired = []
    delay = sleep_ms(timeout)

    async def expire():
        await delay
        expired.append(caller.cancel())

    timer = create_task(expire())
    try:
        return await awaitable
    except CancelledError:
        if expired and caller.cancels == cancels + 1:
            raise TimeoutError  # noqa: UP041, the class of this module
        raise
    finally:
        timer.cancel()
        if expired:
            caller.cancels -= 1


def wait_for(awaitable, timeout):
    return wait_for_ms(awaitable, None if timeout is None else int(timeout * 1000))


async def gather(*awaitables, return_exceptions=False):
    tasks = [_task(awaitable) for awaitable in awaitables]
    event = Event()
    for task in tasks:
        task.unseen = None
        if not task.done():
            task.waiting.append(event)
    try:
        while True:
            results = []
            for task in tasks:
                if task.done():
                    if task.error is None:
                        results.append(task.result)
                    elif return_exceptions:
                        results.append(task.error)
                    else:
                        raise task.error
            if len(results) == len(tasks):
                return results
            event.clear()
            try:
                await event.wait()
            except CancelledError:
                for task in tasks:
                    task.cancel()
                raise
    finally:
        for task in tasks:
            if not task.done() and event in task.waiting:
                task.waiting.remove(event)


class Event:
    def __init__(self):
        self.state = False
        self.waiting = []

    def is_set(self):
        return self.state

    def set(self):
        self.state = True
        while self.waiting:
            _push(self.waiting.pop(0))

    def clear(self):
        self.state = False

    def wait(self):
        if not self.state:
            self.waiting.append(_current)
            _current.data = self.waiting
            yield
        return True


class Lock:
    def __init__(self):
        # `True`: a task holds the lock. A `Task`: `release` gave it the lock, and it did not run yet.
        self.state = None
        self.waiting = []

    def locked(self):
        return self.state is not None

    def release(self):
        if self.state is not True:
            raise RuntimeError("Lock not acquired")
        self.state = None
        if self.waiting:
            self.state = self.waiting.pop(0)
            _push(self.state)

    def acquire(self):
        if not self.locked():
            self.state = True
        else:
            self.waiting.append(_current)
            _current.data = self.waiting
            try:
                yield
            except CancelledError:
                # The cancel came after `release` gave the lock to this task.
                if self.state is _current:
                    self.state = True
                    self.release()
                raise
            self.state = True
        return True

    __aenter__ = acquire

    async def __aexit__(self, kind, error, traceback):
        self.release()

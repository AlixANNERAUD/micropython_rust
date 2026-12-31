# What Python a script can use

The crates embed MicroPython 1.29.0, which implements Python 3.4 and
[parts of later versions](https://docs.micropython.org/en/latest/genrst/index.html). The crates start from the
smallest configuration of MicroPython. This page lists what differs from CPython.

## Syntax that is available

Functions with default, variable and keyword-only arguments, closures, `lambda`, `nonlocal`, decorators, classes with
single inheritance, `super`, `property`, `staticmethod`, `classmethod`, generators, `yield from`, comprehensions,
`with`, exceptions with `else` and `finally`, `a, *b = items`, annotations and `1_000_000`.

With the feature `extended-language`: slices such as `text[1:3]`, f-strings, `%` with strings, `async`, `await` and
`:=`.

With the feature `extended-methods`: `super().__init__()` in a class with no base. Without the feature, it raises
`AttributeError`.

## Syntax that is missing

| Missing | Result |
| --- | --- |
| Without `extended-language`: slices, f-strings, `:=`, `async`, `await` | `SyntaxError` |
| Without `extended-language`: `%` with strings. Use `str.format` | `TypeError` |
| Without `float`: literals such as `1.5`, and `/` | `SyntaxError`, `TypeError` |
| `match`, `except*`, positional-only `/` in a definition, `type X = int`, `def f[T]()` | `SyntaxError` |
| Unpacking in a display: `[*a]`, `{**d}`, `(*a, 1)`. In a call, `f(*a, **d)` works | `SyntaxError` |
| Async comprehensions | `SyntaxError` |
| Multiple inheritance | `NotImplementedError` |
| Keywords in a class statement, such as `metaclass=` | `TypeError` |
| Complex numbers | `SyntaxError` |

## Behaviour that differs

- A dictionary does **not** keep the order of insertion. `collections.OrderedDict` keeps it.
- `list.sort` and `sorted` do not keep the order of items with equal keys.
- `bool` is not a subclass of `int`: `isinstance(True, int)` is `False`. `True + 1` is 2.
- `range(5) == range(5)` is `False`.
- `locals()` in a function gives the global names.
- A function has no attributes: `f.x = 1` raises `AttributeError`.
- Many built-in functions refuse keyword arguments or optional arguments, for example `print(flush=True)`,
  `json.dumps(indent=2)`, `json.dumps(sort_keys=True)`, `int.from_bytes(signed=True)`, `zip(strict=True)` and
  `iter(function, value)`.
- With `extended-language`, a slice with a step, such as `[::2]`, works on a `list` only. On `str`, `bytes`,
  `bytearray` and `tuple`, it raises `NotImplementedError`.
- A function has no `__name__`. A class has a `__name__` only with `extended-methods`. A class and a function have no
  `__doc__`. An exception has no `__traceback__` and no `__cause__`. To write a traceback in a script, use
  `sys.print_exception` (feature `sys`).
- In the `__init__` of a subclass of a built-in type, such as `list`, call `super().__init__()` before you use the
  object. Before this call, an operation on the object raises `AttributeError` or `TypeError`.
- `json.dump` and `json.load` do not call the `write` or `read` method of a subclass of `io.StringIO` or `io.BytesIO`.
  They use the data of the stream directly.
- `from_bytes` in a subclass of `int` gives an `int`, not an object of the subclass. This also applies to
  `super().from_bytes()` in a class method.
- A script cannot add a property to a class that has a subclass: `AttributeError`.
- Without `extended-methods`, `return` outside a function gives no `SyntaxError`. MicroPython ignores the value.
- `str.upper` and `str.lower` change ASCII letters only.
- In the `else` block of `async for`, a `break` or a `continue` of the loop around it gives `SyntaxError`.
- At [a prompt](../how-to/offer-a-prompt.md), the name `_` does not get the last value. A statement must start on the
  first line of its text.
- Private names such as `self.__x` are not renamed.
- With `float`, a number has single precision: `16777217.0` is `16777216.0`.

With `extended-methods`, these results also differ from CPython:

- `str.splitlines` ends a line only at `\n`, `\r` and `\r\n`.
- `count` of an empty string inside a range that is not valid gives 1. `bytes.count` does not accept an integer, and it
  counts characters, not bytes, for an empty argument.
- `str.encode` and `bytes.decode` know only UTF-8 and ASCII. They take no keyword argument, and `errors` has no effect.
- `str(data, encoding='utf-8')` and `bytes(text, encoding='utf-8')` raise `NotImplementedError`. Give the encoding as
  the second argument.
- The `__dict__` of an instance is a read-only copy.
- A built-in type, such as `list`, has no `__dict__`: `AttributeError`. A class of the script, an instance and a module
  have it.
- If `a` has no `__add__`, `a + b` calls the `__radd__` of `b` also when both objects have the same type. CPython raises
  `TypeError`.
- For a property in a class with `__setattr__`, an assignment runs the setter and does not call `__setattr__`.
  `super().__setattr__` for a property stores the value in the instance and hides the property.
- A script cannot add `__setattr__` or `__delattr__` to a class that has a subclass: `AttributeError`.
- `dict | other` also accepts a list of pairs, and it does not call the `__ror__` of `other`.
- A closed `io.StringIO` accepts `seek`.

With `files`, these results also differ from CPython:

- `write` gives the number of bytes, not of characters.
- `open` takes only a path, `mode` and `encoding`. There is no `buffering`, `errors` or `newline`. A file in text mode
  keeps `\r\n`.
- `encoding` can only be `'utf-8'`, `'UTF-8'` or `None`. Another text, also `'utf8'`, raises `ValueError`. A file in
  binary mode also accepts it.
- In text mode, `readline(size)` counts bytes, not characters. `seek` counts bytes too. If a result starts or ends inside
  a character, or if the file is not UTF-8, the read raises `UnicodeError`. MicroPython does not find each error: it
  accepts surrogates and overlong forms.
- `read(n)` and `readline(n)` first allocate `n` bytes. A large `n` raises `MemoryError`, also for a short file.
- A file in binary mode accepts a `str` in `write`, and a file in text mode accepts `bytes`.
- A read or a write of one byte or more raises `OSError` with the number 9 if the mode does not permit it, if the file is
  closed, or if the file is of an earlier call of `Interpreter::run`. CPython raises `ValueError` or
  `io.UnsupportedOperation`.
- `print(..., file=f)` raises `TypeError`. Use `f.write`.
- On a 32-bit target, `seek` and `tell` work for positions below 2 GB. After this position, they raise `OSError` with the
  number 27. A larger argument of `seek` raises `OverflowError`. Without `big-integers`, the limit is 1 GB, and the
  exception is `OverflowError`.
- A file that the script does not close stays open until `Interpreter::run` returns. The collector does not close it.
- A file has the methods `read`, `readinto`, `readline`, `readlines`, `write`, `seek`, `tell`, `flush` and `close`, and
  it works with `for` and `with`. It has no attribute such as `name` or `closed`, and no `writelines` or `truncate`.
- `os` has `listdir`, `ilistdir`, `stat`, `mkdir`, `remove`, `rmdir` and `rename` for files. There is no `os.path`,
  `chdir`, `getcwd`, `makedirs`, `scandir`, `replace`, `sep` or `statvfs`. These functions take only paths: no keyword
  argument, and no `mode` for `mkdir`.
- `os.ilistdir` does not exist in CPython. As in MicroPython, it gives `(name, type, 0)` for each entry. The type is
  `0x4000` for a directory and `0x8000` for a file.
- `os.listdir` gives each name as `str`, also for a path in `bytes`. `os.listdir(None)` raises `TypeError`. The program
  selects the order of the names.
- `os.stat` gives a plain tuple of 10 items, with no names such as `st_size`. The first item has only the type, with no
  permissions. The items 2 to 6 are 0. The last three items are all the time of the last change, as an integer.
- The time is 0 if the program does not know it, or if it does not fit: a 32-bit target needs `big-integers`. A size
  that does not fit raises `OverflowError`.
- The program decides what `os.rename` does when the new path exists.

With `socket`, these results also differ from CPython:

- `socket.socket` is a function, not a class: no subclass, no `isinstance`, and no keyword argument. The family and the
  protocol have no effect. An address is `(host, port)` only, with a port as an integer, also for IPv6.
- `socket.getaddrinfo` does not resolve a name. It gives one entry with the same host and port.
- A socket has `connect`, `bind`, `listen`, `accept`, `send`, `sendall`, `sendto`, `recv`, `recv_into`, `recvfrom`,
  `settimeout`, `setblocking`, `setsockopt`, `makefile`, `close`, `read`, `readinto`, `readline` and `write`. It works
  with `with`, but not with `for`. There is no `gettimeout`, `shutdown` or `fileno`. `send`, `sendto`, `recv` and
  `recvfrom` take no flags. `setsockopt` accepts `SO_REUSEADDR` only, which has no effect.
- `read`, `readinto`, `readline` and `write` of a socket behave as in MicroPython: `read()` reads to the end of the
  connection, `read(n)` waits for `n` bytes, and `write` sends all of the data. Without blocking, they give the part that
  is ready, or `None`. `makefile` gives the socket itself, so `close` of its result closes the socket.
- A timeout raises `OSError` with the number 110 (`ETIMEDOUT`). There is no `socket.timeout`, `socket.error` or
  `TimeoutError`. The time is for one operation of the program, not for a complete `read` or `sendall`. After a timeout
  in such a method, the data that it already received is lost. A host without a clock has no timeout.
- A socket that the script does not close stays open until the program closes it, after `Interpreter::run`.
- A method of a socket that waits stops all tasks of `asyncio`. In a task, use
  [the streams](#the-streams-of-asyncio).

## Objects of the program

Your program can give a script [objects with methods](../how-to/give-objects-to-scripts.md). A script reads their
methods and constants, and it can use them with `with` and `for` if their class has `__enter__` and `__exit__`, or
`__next__`. With `extended-language`, `async with` calls `__aenter__` and `__aexit__`, and `async for` calls
`__aiter__` and `__anext__`. `yield from` also calls the methods `close`, `throw` and `send` of an object. A script thus
calls `close` without a line that says so. These objects differ from an object of a Python class:

- A script cannot change an attribute (`AttributeError`), and it cannot make an object or a subclass (`TypeError`).
- There is no `len()`, index, call, arithmetic or order comparison. Two objects are equal only if they are the same
  object.
- `type(x)` gives the same type for each class of the program, so `isinstance` cannot test the class. The name of the
  type is `object`. `str(x)` gives `<name>`, with the name of the class.

## Special methods

MicroPython calls these methods of a class: `__str__`, `__repr__`, `__len__`, `__bool__`, `__hash__`, `__eq__`,
`__ne__`, `__lt__`, `__le__`, `__gt__`, `__ge__`, `__add__`, `__sub__`, `__iadd__`, `__isub__`, `__int__`,
`__float__`, `__contains__`, `__getitem__`, `__setitem__`, `__delitem__`, `__iter__`, `__next__`, `__reversed__`,
`__call__`, `__enter__`, `__exit__`, `__getattr__` and `__new__`.

With `extended-methods`, it also calls: the other arithmetic and bit operators (`__mul__`, `__truediv__`, `__and__`,
...), their reflected and in-place forms (`__radd__`, `__imul__`), `__neg__`, `__pos__`, `__invert__`, `__abs__`,
`__divmod__`, `__setattr__` and `__delattr__`. Without the feature, it does not call them, and there is no
`object.__new__`.

It does **not** call, in each configuration: `__index__`, `__format__`, `__del__`, `__init_subclass__`, `__rdivmod__`,
`__missing__`, `__getattribute__`, `__bytes__`, `__round__`, `__set_name__`, `__class_getitem__` or the descriptor
methods (`__get__`, `__set__`).

## Built-in names

Missing in each configuration: `aiter`, `anext`, `ascii`, `breakpoint`, `compile`, `complex`, `dir`, `exit`,
`format`, `frozenset`, `help`, `quit`, `vars`, `RecursionError`,
`UnboundLocalError`, `ModuleNotFoundError`, `SystemError`, `ReferenceError`, `BufferError`, `FloatingPointError`,
`TabError`, `IOError`, `EnvironmentError`, `ExceptionGroup`, `BaseExceptionGroup`, `PythonFinalizationError`, the
subclasses of `UnicodeError`, the subclasses of `OSError` such as `FileNotFoundError`, and the warnings.

Missing without a feature:

| Names | Feature |
| --- | --- |
| `float` | `float` |
| `input` | `input` |
| `bytearray`, `slice`, `StopAsyncIteration` | `extended-language` |
| `memoryview` | `array` |
| `open` | `files`. With `json` and without `files`, it exists but always raises `OSError` |
| `delattr`, `NotImplemented` | `extended-methods` |

`extended-methods` also adds `object.__init__`, `object.__new__`, `object.__setattr__`, `object.__delattr__`,
`__class__`, `__dict__` (not for a built-in type), `__bases__`, `__name__` of a class, `dict | dict` and the keyword
argument of `enumerate`.

`pow` takes two arguments only.

## Methods of the built-in types

| Type | Methods that are missing |
| --- | --- |
| `str` | `capitalize`, `casefold`, `center`, `expandtabs`, `format_map`, `ljust`, `maketrans`, `removeprefix`, `removesuffix`, `rjust`, `swapcase`, `title`, `translate`, `zfill`, and the tests other than `isalpha`, `isdigit`, `islower`, `isspace`, `isupper`. Without `extended-methods` also `count`, `encode`, `partition`, `rpartition` and `splitlines` |
| `bytes` | `hex` and `fromhex` (they exist with `binascii` and `extended-methods` together), and the methods of the `str` list. Without `extended-methods` also `decode`: use `str(data, 'utf-8')` and `bytes(text, 'utf-8')` |
| `bytearray` | The same as `bytes`, but `binascii` alone adds `hex` and `fromhex`. Of the methods that change the data, only `append` and `extend` exist |
| `int` | All except `from_bytes` and `to_bytes` |
| `float` | All |
| `dict` | `fromkeys` |
| `range` | `count`, `index`, `start`, `stop`, `step` |

`list`, `tuple` and `set` have all the methods of CPython.

## Modules

A script can import your [modules in Rust](../how-to/write-a-module.md), also those that your program gives
[at their import](../how-to/load-modules-on-demand.md) with the feature `dynamic-modules`, your modules
[as bytecode](../how-to/run-bytecode.md) with the feature `bytecode`, your
[files](../how-to/import-files.md) with the feature `import`, `builtins`, and these:

| Module | Feature | Content |
| --- | --- | --- |
| `array` | `array` | `array`. The feature also adds the built-in name `memoryview` |
| `asyncio` | `asyncio` | `run`, `create_task`, `current_task`, `sleep`, `sleep_ms`, `gather`, `wait_for`, `wait_for_ms`, `Event`, `Lock`, `CancelledError`, `TimeoutError`. With `socket` also `open_connection`, `start_server`, `Stream`, `StreamReader`, `StreamWriter` |
| `binascii` | `binascii` | `a2b_base64`, `b2a_base64`, `crc32`, `hexlify`, `unhexlify` |
| `collections` | `collections` | `deque`, `namedtuple`, `OrderedDict` |
| `hashlib` | `hashlib` | `sha256` |
| `heapq` | `heapq` | `heapify`, `heappop`, `heappush` |
| `json` | `json` | `dump`, `dumps`, `load`, `loads` |
| `io` | `json` or `files` | `BytesIO`, `StringIO`, `open` |
| `math` | `math` | `acos`, `asin`, `atan`, `atan2`, `ceil`, `copysign`, `cos`, `degrees`, `e`, `exp`, `fabs`, `floor`, `fmod`, `frexp`, `isfinite`, `isinf`, `isnan`, `ldexp`, `log`, `modf`, `pi`, `pow`, `radians`, `sin`, `sqrt`, `tan`, `trunc` |
| `os` | `files`, `random` or `environment` | `listdir`, `ilistdir`, `stat`, `mkdir`, `remove`, `rmdir`, `rename` (`files`), `urandom` (`random`), `getenv` (`environment`) |
| `re` | `re` | `compile`, `match`, `search`, `sub`. A pattern has `match`, `search`, `split` and `sub`. A match has `group`, `groups`, `span`, `start` and `end` |
| `random` | `random` | `choice`, `getrandbits`, `randint`, `randrange`, `seed`. With `float` also `random` and `uniform` |
| `time` | `time` | `sleep`, `sleep_ms`, `sleep_us`, `ticks_ms`, `ticks_us`, `ticks_cpu`, `ticks_add`, `ticks_diff`. With `big-integers` also `time` and `time_ns` |
| `socket` | `socket` | `socket`, `getaddrinfo`, `AF_INET`, `AF_INET6`, `SOCK_STREAM`, `SOCK_DGRAM`, `SOL_SOCKET`, `SO_REUSEADDR` |
| `struct` | `struct` | `calcsize`, `pack`, `pack_into`, `unpack`, `unpack_from` |
| `sys` | `sys` | `argv`, `byteorder`, `exit`, `implementation`, `path`, `print_exception`, `version`, `version_info`. There is no `stdin`, `stdout`, `stderr`, `modules` or `platform` |

No other module of CPython or MicroPython exists. There is no `gc`, and no module for
hardware such as `machine`. A script cannot use a package with compiled extensions, such as
NumPy.

### The module `asyncio`

The module is a short form of the `asyncio` of MicroPython, in one Python file of the crate. See
[how to run several tasks](../how-to/run-several-tasks.md). It needs a `Host::monotonic` that moves.

It differs from CPython:

- A task has only `cancel` and `done`. There is no `result`, `exception`, `add_done_callback` or name. `await` the task to
  get its result.
- An `Event` has `set`, `clear`, `is_set` and `wait`. A `Lock` has `acquire`, `release`, `locked` and `async with`.
- There is no `Queue`, `Semaphore`, `TaskGroup`, `timeout`, `to_thread` or event loop object.
- `TimeoutError` is `asyncio.TimeoutError`. There is no built-in `TimeoutError`.
- `run` raises `RuntimeError` if all tasks wait for each other or for an event that no task can set. `await` of a task
  that waits for the current task raises it too.
- When `run` ends, the tasks that did not end stop. Their `finally` blocks do not run. CPython cancels them.
- An `Event` or a `Lock` keeps the tasks of an earlier `run` that wait for it. Make them in the coroutine of `run`.
- A task cannot cancel itself: `RuntimeError`.
- If no task awaits a task before the turn after its exception, the module prints `Task exception wasn't retrieved:` and
  the exception on the output of the script. It prints them also if a task awaits it after that, and for an exception that
  comes after `gather` raised its first one.
- A cancelled `gather` cancels its tasks, and does not wait for their clean-up.
- If two tasks of a `gather` fail in the same turn, it raises the exception of the first one in the order of the
  arguments.
- The time of `sleep` starts at the call, not at the `await`.
- `wait_for` with a time of 0 or less starts the coroutine, and gives its value if it ends with no wait. CPython does not
  start it.
- `Lock.locked` gives `True` between `release` and the turn of the task that gets the lock.
- `sleep_ms` and `wait_for_ms` are additions of MicroPython. Without `float`, give `sleep` an integer.
- A traceback gives line 1 for each line of `asyncio.py`: the bytecode has no line numbers.

It also differs from the `asyncio` of MicroPython:

- `create_task` outside `run` raises `RuntimeError`, as in CPython. Each `run` starts with no task.
- There is no `ThreadSafeFlag`, `Loop` or `run_until_complete`.
- `gather` accepts a task that another task awaits.

#### The streams of `asyncio`

With the features `asyncio` and `socket`, the module has streams for TCP connections: see
[how to use network connections in tasks](../how-to/use-connections-in-tasks.md). They differ from CPython:

- `StreamReader` and `StreamWriter` are the same class, `Stream`. `open_connection` and a server give the same object
  as reader and as writer. `Stream(socket)` makes the stream of a socket, and makes this socket non-blocking.
- `close` of a stream does nothing. `await wait_closed()` closes the socket, as in MicroPython. Data that `drain` did not
  send is lost. A stream has no `async with` and no `is_closing`.
- `get_extra_info` knows `'peername'` only, and only on a stream of a server. Another name raises `KeyError`, and there
  is no default argument.
- `readexactly` raises `EOFError` at the end, not `IncompleteReadError`. With a negative size, it reads to the end. There
  is no `readuntil`.
- `write` tries to send at once, so it can raise `OSError`. In CPython, `drain` raises it.
- Two tasks can read from one stream. Each byte goes to one of them. CPython raises `RuntimeError`.
- Give `readinto` a `bytearray`. After a cancelled read, an array of larger items can get one byte in each item.
- `open_connection` takes a host and a port. There is no `ssl` or another keyword argument.
- `start_server` takes `callback`, `host`, `port` and `backlog`. The callback must be an `async def` function: the first
  connection of another function ends the server with a `TypeError`. The result has `close`, `wait_closed` and
  `async with` only: there is no `sockets` or `serve_forever`.
- `wait_closed` of a server does not wait for the tasks of its connections. They stop when `run` ends.
- If the heap is full when a server accepts a connection, the server closes this connection and continues.
- A cancel of `wait_closed` of a server closes the server, also in `wait_for`. A later `wait_closed` then raises
  `CancelledError`, as in MicroPython.
- A task that waits for a socket tries again after 1, 2, 4, 8 and then each 16 ms.
- After a `MemoryError` in a method of a stream, data can be lost, or `drain` can send data a second time. Close the
  stream.
- There are no datagrams: use a socket with `setblocking(False)`.

Without `socket`, these names raise `AttributeError`, and `from asyncio import` raises `ImportError`. With `socket`,
`from asyncio import` of a name that does not exist raises `AttributeError`, not `ImportError`.

They also differ from the streams of MicroPython:

- A read that a cancel ends keeps the data that it received. The next read gets this data.
- `open_connection` does not call `getaddrinfo`. `awrite`, `awritestr` and `aclose` exist, but `awrite` has no offset or
  size.

The modules `random` and `os` differ from CPython:

- The first number that a script takes from `random` gets the seed from `Host::random`, once for each interpreter.
  If the host has no random numbers, `OSError` is raised, and `random.seed(1)` works without the host.
- `random` is not for cryptography. It has 32 bits of seed. Use `os.urandom` for a secret, if `Host::random` is
  secure.
- `seed` takes an integer or nothing, not a text. `getrandbits` gives at most 32 bits.
- Each number that `randrange` and `randint` get, and the length of the sequence of `choice`, is from
  -2147483647 to 2147483647. A larger one raises `OverflowError`.
- `os.getenv` takes no keyword argument. There is no `os.environ`.

The module `struct` differs from CPython:

- The letters are `x`, `s`, `b`, `B`, `h`, `H`, `i`, `I`, `l`, `L`, `q`, `Q`, and with `float` also `e`, `f` and `d`.
  The first character can be `@`, `<`, `>` or `!`. `=` works only for `x` and `s`. A format has no spaces.
- An error raises `ValueError` or `TypeError`. There is no `struct.error`, `struct.Struct` or `iter_unpack`.
- `pack` and `pack_into` do not check the number of values or their range. For a missing value, `pack` writes 0.
  `pack_into` writes nothing after its last value, also not the zeros of an `x` at the end. A value that is too many is
  ignored. An integer that is too large loses its high bits.
- A `float` that is too large for `e` or `f` becomes infinity. On a target whose C compiler has no 16-bit `float`, such as
  WebAssembly, `e` can give a wrong number: for a value that is too large, that rounds up to a power of 2, or that
  is smaller than 2^-14 ([issue 74](https://github.com/AlixANNERAUD/micropython_rust/issues/74)).
- `unpack` also accepts a buffer that is longer than the format.
- A number must not be an instance of a class, also not of a subclass of `int` or `float`: `TypeError`. This also
  applies to the offset.
- A format whose bytes do not fit in the heap raises `ValueError`.
- `pack_into` needs a `bytearray` (feature `extended-language`), or an `array` or a `memoryview` (feature `array`).

`bytearray`, `array` and `memoryview` differ from CPython:

- The type codes are `b`, `B`, `h`, `H`, `i`, `I`, `l`, `L`, `q`, `Q`, `f` and `d`. An array with `q` or `Q` needs
  `big-integers`, and one with `f` or `d` needs `float`. Without the feature, it raises `ValueError`.
- An item that is too large loses its high bits, with no `OverflowError`.
- An item must not be an instance of a class, also not of a subclass of `int` or `float`: `TypeError`.
- An array has `append`, `extend`, `+`, `+=`, comparisons, `len`, an index and iteration. There is no `del`, `insert`,
  `pop`, `tolist`, `typecode` or `itemsize`, and `in` does not search for a number.
- A comparison reads the bytes, so it can be wrong. `<`, `<=`, `>` and `>=` are correct only if both sides have items of
  one byte that are not negative: `array.array('H', [256]) < array.array('H', [1])` is `True`. They raise
  `NotImplementedError` if both sides have signed items.
- `==` accepts type codes that differ only in sign, so `array.array('b', [-1]) == array.array('B', [255])` is `True`.
  Each other comparison of different type codes, and each comparison with `f` or `d`, raises `NotImplementedError`.
- Slices need `extended-language`, and they have no step. A slice assignment also needs the feature `array`. It takes
  a `bytearray`, an `array` or a `memoryview` with items of the same size, or `bytes` for items of one byte. If the
  value is a view of the array that changes, the result can differ from CPython.
- `format` of a `bytearray` raises `TypeError`. The method exists because `bytes` and `bytearray` share their methods.
- A `memoryview` has an index, slices, `len`, iteration and, with `binascii`, `hex`. There is no `cast`, `tolist`,
  `format` or `itemsize`. It also takes a `str`.
- A view does not prevent the growth of its array, and there is no `BufferError`. After the growth, the view can keep
  the old items: a change of the one then does not show in the other. A view also keeps its length when a slice
  assignment makes the array shorter.
- A second call of `__init__` of `memoryview` for one instance of a subclass raises `TypeError`.

The module `binascii` differs from CPython:

- An error raises `ValueError` or `TypeError`. There is no `binascii.Error`.
- `a2b_base64` takes no keyword argument.
- `hexlify` uses only the first byte of the separator, so use one ASCII character. An empty separator writes a byte
  of value 0. There is no number of bytes for each group.
- `unhexlify` accepts spaces between the pairs of digits.

The module `hashlib` differs from CPython:

- `sha256` is the only algorithm. There is no `new`, `md5` or `sha1`.
- A hash object has `update` and `digest`. There is no `hexdigest`: use
  `str(binascii.hexlify(h.digest()), 'utf-8')` (feature `binascii`).
- `digest` ends the hash. A second `digest`, or an `update` after it, raises `ValueError`.
- `sha256` and `update` also take a `str`. They use its UTF-8 bytes.

The module `heapq` differs from CPython:

- There is no `heapreplace`, `heappushpop`, `merge`, `nlargest` or `nsmallest`.
- A heap must be a `list`, not an instance of a subclass: `TypeError`.
- If `__lt__` changes the length of the list, `RuntimeError` is raised.

The module `re` differs from CPython:

- A pattern can have `.`, `^`, `$`, `|`, `?`, `*`, `+`, `??`, `*?`, `+?`, a class such as `[^a-z_]`, `(...)`, `(?:...)`,
  and `\d`, `\D`, `\s`, `\S`, `\w` and `\W`. These six know ASCII only.
- **Some patterns have another meaning, with no error.** `{` is an ordinary character: `a{3}` finds the text `a{3}`. A `\`
  before another character gives this character: `r'\b'` finds a `b`, `r'\n'` finds an `n`, and `r'(a)\1'` finds `a1`.
  For the end of a line, write `'\n'` with no `r`. A `]` ends a class also at its start: write `[\]a]`.
- In the new text of `sub`, only `\1`, `\g<1>` and `\\` have a meaning. A `\` before another character gives this
  character: `r'\n'` gives an `n`.
- `(?P<name>...)`, `(?=...)` and other groups that start with `(?` raise `ValueError`. So does a part that is too long: a
  repeat or a choice jumps at most 127 bytes of code, and each letter needs 2 bytes. A pattern has at most 63
  groups, and a class at most 127 parts.
- There is no `findall`, `finditer`, `fullmatch`, `escape` or `error`, no flag such as `IGNORECASE`, and no `split`
  function: use `re.compile(pattern).split(text)`. Each function ignores the flags.
- A class such as `[z-a]` or `[\d-z]` raises no error. `str` and `bytes` can be mixed. A negative `count` or `maxsplit`
  sets no limit.
- `.` also finds the end of a line, and `$` finds only the end of the text.
- `group` needs a number: write `m.group(0)`. `groups` takes no default value.
- `split` and `sub` stop at the first match that is empty. `split` with a group in the pattern raises
  `NotImplementedError`.
- The search uses bytes. `.` and a class find one byte, so do not use a class with characters that are not ASCII. For a
  repeat of such a character, use a group: `(?:é)+`, not `é+`. A result that contains a part of a character raises
  `UnicodeError`.
- The numbers of `span`, `start` and `end` count characters. The positions that `match` and `search` of a pattern take
  count bytes. An end before the start counts as the start.
- A pattern, and the new text of `sub`, end at the first character of value 0.
- Each turn of a repeat uses the stack. With the default stack limit of a Cortex-M4F, 8 KB, `.*` finds at most about 150
  characters, and `(a|b)*` about 35. A longer text raises `RuntimeError`. So does a repeat of a part that can be empty,
  such as `(a?)*`, also for a short text.
- Some patterns are very slow for some texts, for example `(a|a)*b`. `Host::poll` runs during a search, so it can
  [stop the script](../how-to/stop-a-script.md).

The module `collections` differs from CPython:

- `namedtuple` takes a list, a tuple, or names with spaces between them, not commas. It does not check the names.
  It takes no keyword argument. A named tuple has no `count`, `index`, `_fields`, `_make`, `_replace` or `_asdict`.
- `deque` takes `deque(iterable, maxlen)`, both as positional arguments, and `maxlen` is necessary. A deque allocates
  all its places at the start: one that does not fit raises `MemoryError`. With a third argument of `1`, `append` to a
  full deque raises `IndexError`.
- A `deque` has `append`, `appendleft`, `extend`, `pop`, `popleft`, `len`, an index and iteration. There is no
  `clear`, `copy`, `count`, `extendleft`, `index`, `insert`, `remove`, `reverse`, `rotate`, `maxlen`, slice, `del` or
  comparison. `print` shows `<deque>`.
- `d.extend(d)` raises `RuntimeError`.
- `OrderedDict` has no `move_to_end` or `fromkeys`, and `popitem` takes no argument: it removes the last item.
  `reversed` does not work on it. An `OrderedDict` is not equal to a `dict`, and it accepts a key that has no hash.
- `json.dumps` of a named tuple or of a deque gives text that is not JSON.

Threads and native code emitters are not available. `import` does not load `.mpy` files, but your program can give a
module [as bytecode](../how-to/run-bytecode.md) with the feature `bytecode`.

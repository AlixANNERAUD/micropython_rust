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

- A dictionary does **not** keep the order of insertion.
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
- A class or a function has no `__name__` and no `__doc__`. An exception has no `__traceback__` and no `__cause__`.
  To write a traceback in a script, use `sys.print_exception` (feature `sys`).
- `str.upper` and `str.lower` change ASCII letters only.
- Private names such as `self.__x` are not renamed.
- With `float`, a number has single precision: `16777217.0` is `16777216.0`.

## Special methods

MicroPython calls these methods of a class: `__str__`, `__repr__`, `__len__`, `__bool__`, `__hash__`, `__eq__`,
`__ne__`, `__lt__`, `__le__`, `__gt__`, `__ge__`, `__add__`, `__sub__`, `__iadd__`, `__isub__`, `__int__`,
`__float__`, `__contains__`, `__getitem__`, `__setitem__`, `__delitem__`, `__iter__`, `__next__`, `__reversed__`,
`__call__`, `__enter__`, `__exit__`, `__getattr__` and `__new__`. There is no `object.__new__`.

It does **not** call, among others: the other arithmetic operators (`__mul__`, `__truediv__`, `__and__`, ...), the
reflected methods (`__radd__`), the unary methods (`__neg__`, `__abs__`), `__index__`, `__format__`, `__setattr__`,
`__delattr__`, `__del__`, `__init_subclass__`, `__missing__`, `__getattribute__`, `__bytes__`, `__round__`,
`__set_name__`, `__class_getitem__` or the descriptor methods (`__get__`).

## Built-in names

Missing in each configuration: `aiter`, `anext`, `ascii`, `breakpoint`, `compile`, `complex`, `delattr`, `dir`,
`exit`, `format`, `frozenset`, `help`, `memoryview`, `quit`, `vars`, `NotImplemented`, `RecursionError`,
`UnboundLocalError`, `ModuleNotFoundError`, `SystemError`, `ReferenceError`, `BufferError`, `FloatingPointError`,
`TabError`, `IOError`, `ExceptionGroup`, the subclasses of `UnicodeError`, the subclasses of `OSError` such as
`FileNotFoundError`, and the warnings.

Missing without a feature:

| Names | Feature |
| --- | --- |
| `float` | `float` |
| `input` | `input` |
| `bytearray`, `slice`, `StopAsyncIteration` | `extended-language` |
| `open` | `json`. It always raises `OSError`: a script cannot open files |

`pow` takes two arguments only.

## Methods of the built-in types

| Type | Methods that are missing |
| --- | --- |
| `str` | `capitalize`, `casefold`, `center`, `count`, `encode`, `expandtabs`, `format_map`, `ljust`, `maketrans`, `partition`, `removeprefix`, `removesuffix`, `rjust`, `rpartition`, `splitlines`, `swapcase`, `title`, `translate`, `zfill`, and the tests other than `isalpha`, `isdigit`, `islower`, `isspace`, `isupper` |
| `bytes` | `decode`, `hex`, `fromhex`, and the methods of the `str` list. Use `str(data, 'utf-8')` and `bytes(text, 'utf-8')` |
| `bytearray` | The same as `bytes`. Of the methods that change the data, only `append` and `extend` exist |
| `int` | All except `from_bytes` and `to_bytes` |
| `float` | All |
| `dict` | `fromkeys` |
| `range` | `count`, `index`, `start`, `stop`, `step` |

`list`, `tuple` and `set` have all the methods of CPython.

## Modules

A script can import your [modules in Rust](../how-to/write-a-module.md), your
[files](../how-to/import-files.md) with the feature `import`, `builtins`, and these:

| Module | Feature | Content |
| --- | --- | --- |
| `json` | `json` | `dump`, `dumps`, `load`, `loads` |
| `io` | `json` | `BytesIO`, `StringIO`, `open` (always raises `OSError`) |
| `math` | `math` | `acos`, `asin`, `atan`, `atan2`, `ceil`, `copysign`, `cos`, `degrees`, `e`, `exp`, `fabs`, `floor`, `fmod`, `frexp`, `isfinite`, `isinf`, `isnan`, `ldexp`, `log`, `modf`, `pi`, `pow`, `radians`, `sin`, `sqrt`, `tan`, `trunc` |
| `time` | `time` | `sleep`, `sleep_ms`, `sleep_us`, `ticks_ms`, `ticks_us`, `ticks_cpu`, `ticks_add`, `ticks_diff`. With `big-integers` also `time` and `time_ns` |
| `sys` | `sys` | `argv`, `byteorder`, `exit`, `implementation`, `path`, `print_exception`, `version`, `version_info`. There is no `stdin`, `stdout`, `stderr`, `modules` or `platform` |

No other module of CPython or MicroPython exists. There is no `asyncio`, `os`, `re`, `random`, `collections`,
`struct`, `array` or `gc`, and no module for hardware such as `machine`. Packages with compiled extensions, such as
NumPy, cannot be used.

Threads, native code emitters and `.mpy` files are not available.

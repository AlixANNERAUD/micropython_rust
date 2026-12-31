//! The methods of the feature `extended-methods`. Each script of `run` also works in Python 3.

use micropython::ExceptionKind;

use crate::common::*;

fn run(source: &str) {
    with(&mut TestHost::default(), |python| {
        python.execute(source).unwrap();
    });
}

#[test]
fn methods_of_text() {
    run(r"
assert ('abcabc'.count('b'), 'aaaa'.count('aa'), 'abc'.count('')) == (2, 2, 4)
assert ('héhé'.count('é'), 'abcabc'.count('a', 1, 4), b'abcabc'.count(b'bc')) == (2, 1, 2)
assert 'a\nb\r\nc\rd'.splitlines() == ['a', 'b', 'c', 'd']
assert 'a\n\nb\n'.splitlines(True) == ['a\n', '\n', 'b\n']
assert (b'a\nb'.splitlines(), ''.splitlines()) == ([b'a', b'b'], [])
assert 'a=b=c'.partition('=') == ('a', '=', 'b=c')
assert 'a=b=c'.rpartition('=') == ('a=b', '=', 'c')
assert 'abc'.partition('-') == ('abc', '', '')
assert 'abc'.rpartition('-') == ('', '', 'abc')
assert b'a-b'.partition(b'-') == (b'a', b'-', b'b')
");
}

#[test]
fn encode_and_decode() {
    run(r"
assert 'é'.encode() == 'é'.encode('utf-8') == b'\xc3\xa9'
assert b'\xc3\xa9'.decode() == b'\xc3\xa9'.decode('utf-8') == 'é'
try:
    b'\xff'.decode()
except UnicodeError:
    pass
else:
    raise AssertionError('not refused')
");
}

/// Empty values, and arguments that the methods refuse.
#[test]
fn limits_of_the_methods_of_text() {
    run(r"
assert (''.count(''), ''.partition('a'), ''.encode(), b''.decode()) == (1, ('', '', ''), b'', '')
def refused(error, call):
    try:
        call()
    except error:
        return
    raise AssertionError('not refused')
refused(TypeError, lambda: 'a'.count(1))
refused(TypeError, lambda: 'a'.partition(b'a'))
refused(TypeError, lambda: b'a'.count('a'))
refused(TypeError, lambda: 'a'.encode(5))
refused(ValueError, lambda: 'a'.partition(''))
refused(ValueError, lambda: 'a'.rpartition(''))
");
}

#[test]
fn objects_and_classes() {
    run(r"
class Base:
    def __init__(self): super().__init__()
class Point(Base):
    def __init__(self):
        super().__init__()
        self.x = 1
point = Point()
assert (point.__class__, Point.__name__, point.__dict__) == (Point, 'Point', {'x': 1})
empty = object.__new__(Point)
assert empty.__class__ is Point and not hasattr(empty, 'x')
assert {1: 2} | {3: 4} == {1: 2, 3: 4}
");
}

/// `from name import *` reads the `__dict__` of the module, which a script can change.
#[test]
fn import_of_all_names_of_a_changed_module() {
    with(&mut TestHost::default(), |python| {
        python.execute("import empty").unwrap();
        for dictionary in ["5", "[1, 2, 3]", "'text'", "None"] {
            let source = format!("empty.__dict__ = {dictionary}\nfrom empty import *");
            let error = python.execute(&source).unwrap_err();
            assert!(error.is(ExceptionKind::TypeError), "{source}: {error}");
        }
        python
            .execute("empty.__dict__ = {'one': 1}\nfrom empty import *\nassert one == 1")
            .unwrap();
    });
}

#[cfg(feature = "json")]
#[test]
fn seek_on_a_closed_stream() {
    run(r"
import io
for stream in io.StringIO('abc'), io.BytesIO(b'abc'):
    stream.close()
    try:
        stream.seek(0, 2)
    except ValueError:
        pass
");
}

#[test]
fn unary_operators() {
    run(r"
class Number:
    def __neg__(self): return 'neg'
    def __pos__(self): return 'pos'
    def __invert__(self): return 'invert'
    def __abs__(self): return 'abs'
n = Number()
assert (-n, +n, ~n, abs(n)) == ('neg', 'pos', 'invert', 'abs')
");
}

#[test]
fn binary_operators() {
    run(r"
class Left:
    def __add__(self, other): return 'add'
    def __sub__(self, other): return 'sub'
    def __mul__(self, other): return 'mul'
    def __matmul__(self, other): return 'matmul'
    def __truediv__(self, other): return 'truediv'
    def __floordiv__(self, other): return 'floordiv'
    def __mod__(self, other): return 'mod'
    def __divmod__(self, other): return 'divmod'
    def __pow__(self, other): return 'pow'
    def __and__(self, other): return 'and'
    def __or__(self, other): return 'or'
    def __xor__(self, other): return 'xor'
    def __lshift__(self, other): return 'lshift'
    def __rshift__(self, other): return 'rshift'
x = Left()
assert (x + 1, x - 1, x * 1, x @ 1) == ('add', 'sub', 'mul', 'matmul')
assert (x / 1, x // 1) == ('truediv', 'floordiv')
assert (x % 1, divmod(x, 1), x ** 1) == ('mod', 'divmod', 'pow')
assert (x & 1, x | 1, x ^ 1, x << 1, x >> 1) == ('and', 'or', 'xor', 'lshift', 'rshift')
");
}

#[test]
fn reflected_operators() {
    run(r"
class Right:
    def __radd__(self, other): return 'radd'
    def __rsub__(self, other): return 'rsub'
    def __rmul__(self, other): return 'rmul'
    def __rmatmul__(self, other): return 'rmatmul'
    def __rtruediv__(self, other): return 'rtruediv'
    def __rfloordiv__(self, other): return 'rfloordiv'
    def __rmod__(self, other): return 'rmod'
    def __rpow__(self, other): return 'rpow'
    def __rand__(self, other): return 'rand'
    def __ror__(self, other): return 'ror'
    def __rxor__(self, other): return 'rxor'
    def __rlshift__(self, other): return 'rlshift'
    def __rrshift__(self, other): return 'rrshift'
y = Right()
assert (1 + y, 1 - y, 1 * y, 1 @ y) == ('radd', 'rsub', 'rmul', 'rmatmul')
assert (1 / y, 1 // y, 1 % y, 1 ** y) == ('rtruediv', 'rfloordiv', 'rmod', 'rpow')
assert (1 & y, 1 | y, 1 ^ y, 1 << y, 1 >> y) == ('rand', 'ror', 'rxor', 'rlshift', 'rrshift')
");
}

#[test]
fn refused_operands() {
    run(r"
class Refuses:
    def __add__(self, other): return NotImplemented
    def __eq__(self, other): return NotImplemented
class Accepts:
    def __radd__(self, other): return 'radd'
assert Refuses() + Accepts() == 'radd'
assert Refuses() != Accepts()
for other in 1, Refuses():
    try:
        Refuses() + other
    except TypeError:
        pass
    else:
        raise AssertionError('not refused')
class Reflected:
    def __radd__(self, other): return NotImplemented
try:
    1 + Reflected()
except TypeError:
    pass
else:
    raise AssertionError('not refused')
class InPlace:
    def __iadd__(self, other): return NotImplemented
    def __add__(self, other): return 'add'
x = InPlace()
x += 1
assert x == 'add'
");
}

#[test]
fn operators_in_place() {
    run(r"
class Log:
    def __init__(self): self.log = []
    def put(self, name):
        self.log.append(name)
        return self
    def __iadd__(self, other): return self.put('iadd')
    def __isub__(self, other): return self.put('isub')
    def __imul__(self, other): return self.put('imul')
    def __imatmul__(self, other): return self.put('imatmul')
    def __itruediv__(self, other): return self.put('itruediv')
    def __ifloordiv__(self, other): return self.put('ifloordiv')
    def __imod__(self, other): return self.put('imod')
    def __ipow__(self, other): return self.put('ipow')
    def __iand__(self, other): return self.put('iand')
    def __ior__(self, other): return self.put('ior')
    def __ixor__(self, other): return self.put('ixor')
    def __ilshift__(self, other): return self.put('ilshift')
    def __irshift__(self, other): return self.put('irshift')
x = Log()
x += 1; x -= 1; x *= 1; x @= 1; x /= 1; x //= 1; x %= 1; x **= 1
x &= 1; x |= 1; x ^= 1; x <<= 1; x >>= 1
assert x.log == ['iadd', 'isub', 'imul', 'imatmul', 'itruediv', 'ifloordiv', 'imod', 'ipow',
                 'iand', 'ior', 'ixor', 'ilshift', 'irshift']
class Plain:
    def __mul__(self, other): return 'mul'
p = Plain()
p *= 1
assert p == 'mul'
");
}

#[test]
fn attribute_hooks() {
    run(r"
log = []
class Record:
    def __setattr__(self, name, value):
        log.append(name)
        super().__setattr__(name, value * 2)
    def __delattr__(self, name):
        log.append('del ' + name)
        object.__delattr__(self, name)
record = Record()
record.a = 1
setattr(record, 'b', 2)
assert (record.a, record.b) == (2, 4)
del record.a
delattr(record, 'b')
assert not hasattr(record, 'a') and not hasattr(record, 'b')
assert log == ['a', 'b', 'del a', 'del b']
class OnlyDelete:
    def __delattr__(self, name): raise AttributeError(name)
kept = OnlyDelete()
kept.a = 1
assert kept.a == 1
class Child(Record): pass
child = Child()
child.c = 3
assert child.c == 6
");
}

/// A recursion through each special method of the feature. In the last source, MicroPython gives
/// the object to a built-in function, so the whole cycle is in C. It does this for the unary methods
/// only.
#[test]
fn recursion() {
    // Each method applies its own operator again.
    let mut sources = Vec::new();
    for (name, operator) in [
        ("add", "+"),
        ("sub", "-"),
        ("mul", "*"),
        ("matmul", "@"),
        ("truediv", "/"),
        ("floordiv", "//"),
        ("mod", "%"),
        ("pow", "**"),
        ("and", "&"),
        ("or", "|"),
        ("xor", "^"),
        ("lshift", "<<"),
        ("rshift", ">>"),
    ] {
        sources.push(format!(
            "class C:\n  def __{name}__(self, other): return self {operator} other\nC() {operator} 1"
        ));
        sources.push(format!(
            "class C:\n  def __r{name}__(self, other): return other {operator} self\n1 {operator} C()"
        ));
        sources.push(format!(
            "class C:\n  def __i{name}__(self, other): self {operator}= other\nx = C()\nx {operator}= 1"
        ));
    }
    for (name, expression) in [
        ("neg", "-self"),
        ("pos", "+self"),
        ("invert", "~self"),
        ("abs", "abs(self)"),
    ] {
        let call = expression.replace("self", "C()");
        sources.push(format!(
            "class C:\n  def __{name}__(self): return {expression}\n{call}"
        ));
    }
    sources.extend(
        [
            "class C:\n  def __divmod__(self, other): return divmod(self, other)\ndivmod(C(), 1)",
            "class C:\n  def __setattr__(self, name, value): self.a = value\nC().a = 1",
            "class C:\n  def __delattr__(self, name): del self.a\ndel C().a",
            "class C: __neg__ = abs; __abs__ = abs\n-C()",
        ]
        .map(String::from),
    );
    with(&mut TestHost::default(), |python| {
        for source in &sources {
            let error = python.execute(source).unwrap_err();
            assert!(error.is(ExceptionKind::RuntimeError), "{source}: {error}");
        }
        python.execute("1 + 1").unwrap();
    });
}

/// The dictionary of a built-in module is constant. A copy is an ordinary dictionary.
#[test]
fn copy_of_a_constant_dictionary() {
    let mut host = TestHost::default();
    with(&mut host, |python| {
        let script = "
import builtins
names = builtins.__dict__.copy()
count = len(names)
for i in range(20): names['new', i] = i
names.update(other=1)
length = names.pop('len')
print(length is len, 'len' in names, names['new', 19], names['sum'] is sum, len(names) - count)
builtins.__dict__.copy().clear()
";
        python.execute(script).unwrap();
    });
    assert_eq!(host.text(), "True False 19 True 20\n");
}

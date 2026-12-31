//! The modules `struct`, `collections`, `array`, `binascii`, `hashlib` and `heapq`, and the faults of
//! `bytearray`.

use crate::common::*;

/// Run a script with a new interpreter. The result is its output. The error is the line of the
/// type and the message.
fn run(script: &str) -> Result<String, String> {
    let mut host = TestHost::default();
    with(&mut host, |python| {
        python.execute(script).map_err(|error| error.to_string())
    })?;
    Ok(host.text().to_owned())
}

/// Each of these calls raises an exception of this type.
fn raises(start: &str, exception: &str, calls: &[&str]) {
    for call in calls {
        let error = run(&format!("{start}\n{call}")).expect_err(call);
        assert!(error.starts_with(exception), "{call}: {error}");
    }
}

#[cfg(feature = "struct")]
mod structure {
    use super::*;

    const START: &str = "import struct";

    #[test]
    fn pack_and_unpack() {
        let output = run(r"
import struct
for order in '<>!':
    data = struct.pack(order + 'IhB', 1, -2, 3)
    print(data, struct.unpack(order + 'IhB', data), struct.calcsize(order + 'IhB'))
data = struct.pack('<2sx2B', b'abc', 4, 5)
print(data, struct.unpack_from('<2s', data), struct.unpack_from('<B', data, -2))
print(struct.calcsize('bi'), struct.calcsize('<bi'), struct.calcsize(''))
")
        .unwrap();
        assert_eq!(
            output,
            "b'\\x01\\x00\\x00\\x00\\xfe\\xff\\x03' (1, -2, 3) 7\n\
             b'\\x00\\x00\\x00\\x01\\xff\\xfe\\x03' (1, -2, 3) 7\n\
             b'\\x00\\x00\\x00\\x01\\xff\\xfe\\x03' (1, -2, 3) 7\n\
             b'ab\\x00\\x04\\x05' (b'ab',) (4,)\n\
             8 5 0\n"
        );
    }

    #[test]
    fn integer_letters() {
        let output = run(r"
import struct
for letter, value in zip('bBhHiIlLqQ', (-128, 255, -32768, 65535, -5, 7, -9, 11, -13, 15)):
    data = struct.pack('<' + letter, value)
    print(len(data), struct.unpack('<' + letter, data)[0] == value, end=';')
")
        .unwrap();
        assert_eq!(
            output,
            "1 True;1 True;2 True;2 True;4 True;4 True;4 True;4 True;8 True;8 True;"
        );
    }

    #[cfg(feature = "float")]
    #[test]
    fn float_letters() {
        let output = run(r"
import struct
for letter in 'efd':
    data = struct.pack('<' + letter, 1.5)
    print(data, struct.unpack('<' + letter, data))
")
        .unwrap();
        assert_eq!(
            output,
            "b'\\x00>' (1.5,)\n\
             b'\\x00\\x00\\xc0?' (1.5,)\n\
             b'\\x00\\x00\\x00\\x00\\x00\\x00\\xf8?' (1.5,)\n"
        );
    }

    #[cfg(not(feature = "float"))]
    #[test]
    fn no_float_letters() {
        raises(
            START,
            "ValueError",
            &[
                "struct.calcsize('e')",
                "struct.pack('<f', 1)",
                "struct.unpack('>d', b'12345678')",
            ],
        );
    }

    /// `O` and `S` make a pointer from a number. `P` gives an address.
    #[test]
    fn no_pointer_letters() {
        raises(
            START,
            "ValueError",
            &[
                "struct.unpack('O', bytes(16))",
                "struct.unpack('S', bytes(16))",
                "struct.unpack('<P', bytes(16))",
                "struct.pack('O', 1)",
                "struct.calcsize('P')",
            ],
        );
    }

    /// Sizes and numbers of items that do not fit in the heap. Some of the sums are a small number in
    /// 32 or 64 bits.
    #[test]
    fn large_counts() {
        let wrap_32 = "1073741823x".repeat(4) + "8x";
        let wrap_64 = "4611686018427387903x".repeat(4) + "8x";
        let items_32 = "1073741823B".repeat(4) + "8B";
        let formats = [
            "2000000000s",
            "1000000000B",
            "99999999999999999999999999x",
            "0000000000000000000000000000002000000000x",
            "200000x200000x",
            "300000s",
            "100000i",
            &wrap_32,
            &wrap_64,
            &items_32,
        ];
        for format in formats {
            for call in [
                "struct.calcsize(f)",
                "struct.pack(f)",
                "struct.unpack(f, b'1234')",
                "struct.unpack_from(f, b'1234', 1)",
            ] {
                let script = format!("import struct\nf = '{format}'\n{call}");
                let error = run(&script).expect_err(&script);
                assert!(error.starts_with("ValueError"), "{script}: {error}");
            }
        }
        // The largest sizes that fit are not refused.
        assert_eq!(
            run("import struct\nprint(struct.calcsize('100000x'), len(struct.pack('4000B')))")
                .unwrap(),
            "100000 4000\n"
        );
    }

    #[test]
    fn outside_the_buffer() {
        raises(
            START,
            "ValueError",
            &[
                "struct.unpack('<I', b'123')",
                "struct.unpack_from('<I', b'1234', 1)",
                "struct.unpack_from('<I', b'1234', -5)",
                "struct.unpack_from('B', b'1234', 4)",
                "struct.unpack_from('', b'1234', 5)",
                "struct.unpack_from('B', b'1234', 536870912)",
                "struct.unpack_from('B', b'1234', -536870912)",
            ],
        );
        #[cfg(feature = "big-integers")]
        raises(
            START,
            "ValueError",
            &[
                "struct.unpack_from('B', b'1234', 2147483647)",
                "struct.unpack_from('B', b'1234', -2147483647)",
            ],
        );
        #[cfg(feature = "big-integers")]
        raises(
            START,
            "Overflow",
            &["struct.unpack_from('B', b'1234', 1 << 80)"],
        );
    }

    #[cfg(feature = "extended-language")]
    #[test]
    fn pack_into() {
        let output = run(r"
import struct
b = bytearray(b'abcdefgh')
struct.pack_into('<H', b, 1, 0x3031)
struct.pack_into('<xB', b, -2, 65)
print(b)
struct.pack_into('4s', b, 1, b)
print(b)
")
        .unwrap();
        assert_eq!(
            output,
            "bytearray(b'a10def\\x00A')\nbytearray(b'aa10df\\x00A')\n"
        );
        raises(
            "import struct\nb = bytearray(4)",
            "ValueError",
            &[
                "struct.pack_into('<I', b, 1, 1)",
                "struct.pack_into('<I', b, -5, 1)",
                "struct.pack_into('B', b, 4, 1)",
                "struct.pack_into('B', b, 536870912, 1)",
                "struct.pack_into('B', b, -536870912, 1)",
                "struct.pack_into('2000000000x', b, 0)",
                "struct.pack_into('1073741823x1073741823x1073741823x1073741823x8x', b, 0)",
            ],
        );
        raises(
            START,
            "TypeError",
            &["struct.pack_into('B', b'1234', 0, 1)"],
        );
    }

    /// A method of the script could move the buffer while `struct` holds its address.
    #[cfg(feature = "extended-language")]
    #[test]
    fn no_method_of_the_script() {
        let start = "
import struct
b = bytearray(4)
class Number:
    def __int__(self):
        b.extend(bytes(1000))
        return 1
    __float__ = __int__
class Integer(int):
    pass
";
        raises(
            start,
            "TypeError",
            &[
                "struct.pack_into('B', b, 0, Number())",
                "struct.pack_into('B', b, Number(), 1)",
                "struct.unpack_from('B', b, Number())",
                "struct.pack('B', Number())",
                "struct.pack('B', Integer(1))",
            ],
        );
        #[cfg(feature = "float")]
        raises(start, "TypeError", &["struct.pack('<f', Number())"]);
        let output = run(&format!(
            "{start}try:\n    struct.pack_into('2B', b, 0, 7, Number())\nexcept TypeError:\n    print(len(b))"
        ))
        .unwrap();
        assert_eq!(output, "4\n");
    }

    /// `pack` of MicroPython fills with zeros and ignores values that are too many.
    #[test]
    fn number_of_values() {
        assert_eq!(
            run("import struct\nprint(struct.pack('<2B', 1), struct.pack('<B', 1, 2))").unwrap(),
            "b'\\x01\\x00' b'\\x01'\n"
        );
    }
}

#[cfg(feature = "collections")]
mod collection {
    use super::*;

    const START: &str = "from collections import deque, namedtuple, OrderedDict";

    #[test]
    fn named_tuple() {
        let output = run(r"
from collections import namedtuple
print(namedtuple('P', 'x y')(1, 2).y)
P = namedtuple('P', ('x', 'y'))
p = P(1, y=2)
a, b = p
print(p, p.x, p[1], len(p), p == (1, 2), hash(p) == hash((1, 2)), a + b, list(p))
")
        .unwrap();
        assert_eq!(output, "2\nP(x=1, y=2) 1 2 2 True True 3 [1, 2]\n");
        raises(
            "from collections import namedtuple\nP = namedtuple('P', 'x y')",
            "TypeError",
            &[
                "P(1)",
                "P(1, 2, 3)",
                "P(1, z=2)",
                "P(1, x=2)",
                "namedtuple('P', 1)",
                "namedtuple('P', (1,))",
            ],
        );
        raises(START, "AttributeError", &["namedtuple('P', 'x')(1).x = 2"]);
    }

    #[test]
    fn double_ended_queue() {
        let output = run(r"
from collections import deque
d = deque((), 2)
for i in (1, 2, 3):
    d.append(i)
print(len(d), list(d), d[0], d[-1], 3 in d, 1 in d, bool(d))
d.appendleft(0)
print(list(d))
d[1] = 9
print(d.pop(), d.popleft(), len(d), bool(d), list(d))
e = deque(range(5), 3)
e.extend('ab')
print([x for x in e], sum(deque((1, 2), 2)), max(deque((1, 2), 2)))
class Queue(deque):
    pass
q = Queue((1,), 2)
q.append(2)
print(list(q), len(q))
nothing = deque((), 0)
nothing.append(1)
nothing.appendleft(1)
print(len(nothing), list(nothing))
")
        .unwrap();
        assert_eq!(
            output,
            "2 [2, 3] 2 3 True False True\n\
             [0, 2]\n\
             9 0 0 False []\n\
             [4, 'a', 'b'] 3 2\n\
             [1, 2] 2\n\
             0 []\n"
        );
        raises(
            START,
            "IndexError",
            &[
                "deque((), 1).pop()",
                "deque((), 1).popleft()",
                "deque((1,), 1)[1]",
                "deque((1,), 1)[-2]",
                "deque((1,), 1, 1).append(2)",
                "deque((1,), 1, 1).appendleft(2)",
            ],
        );
        raises(START, "ValueError", &["deque((), -1)"]);
        raises(
            START,
            "TypeError",
            &["deque()", "deque(())", "deque.append(1, 2)"],
        );
    }

    /// The number of places in bytes does not fit in 32 or 64 bits.
    #[test]
    fn large_maximum_length() {
        raises(
            START,
            "MemoryError",
            &[
                "deque((), 536870911)",
                "deque((), 1073741823)",
                "deque((1,), 100000).append(1)",
            ],
        );
        #[cfg(feature = "big-integers")]
        {
            raises(START, "MemoryError", &["deque((), 2147483647)"]);
            // These do not fit in a word of 32 bits.
            let exception = match usize::BITS {
                32 => "OverflowError",
                _ => "MemoryError",
            };
            raises(
                START,
                exception,
                &[
                    "deque((), 4294967295)",
                    "deque((), 2305843009213693951)",
                    "deque((), 4611686018427387903)",
                    "deque((), 9223372036854775807)",
                ],
            );
        }
    }

    /// The iterator of MicroPython reads places that the deque emptied, and `extend` of a deque with
    /// itself never ends.
    #[test]
    fn change_during_a_loop() {
        raises(
            "from collections import deque\nd = deque((1, 2, 3), 5)\nfull = deque((1, 2), 2)",
            "RuntimeError",
            &[
                "for x in d: d.popleft()",
                "for x in d: d.pop()",
                "for x in d: d.append(x)",
                "for x in d: d.appendleft(x)",
                "for x in full: full.append(x)",
                "d.extend(d)",
                "full.extend(full)",
                "d.extend(iter(d))",
                "any(map(d.append, d))",
                "any(map(full.append, full))",
                "i = iter(d)\nd.popleft()\nnext(i)",
                "i = iter(d)\nd.pop()\nd.pop()\nd.pop()\nnext(i)",
            ],
        );
    }

    #[test]
    fn index_that_changes_the_deque() {
        let script = "
from collections import deque
d = deque((1, 2, 3), 3)
class Index:
    def __int__(self):
        while d:
            d.pop()
        return 2
for attempt in range(2):
    d.extend((1, 2, 3))
    try:
        print(d[Index()])
    except (TypeError, IndexError):
        print('refused', len(d))
";
        assert_eq!(run(script).unwrap(), "refused 0\nrefused 0\n");
    }

    #[test]
    fn ordered_dictionary() {
        let output = run(r"
from collections import OrderedDict
d = OrderedDict()
for i, key in enumerate('qwertyuiop'):
    d[key] = i
del d['w']
d['w'] = 10
print(''.join(d), list(d.values())[9], d.popitem(), d.pop('q'), ''.join(d.keys()))
e = OrderedDict([('b', 1), ('a', 2)])
same, other = OrderedDict([('b', 1), ('a', 2)]), OrderedDict([('a', 2), ('b', 1)])
# CPython gives `True` for a `dict` with the same items.
print(e, e == same, e == other, e == {'a': 2, 'b': 1}, isinstance(e, dict))
c = e.copy()
c['c'] = 3
e.clear()
e['z'] = 1
print(c, e, len(c))
")
        .unwrap();
        assert_eq!(
            output,
            "qertyuiopw 10 ('w', 10) 0 ertyuiop\n\
             OrderedDict({'b': 1, 'a': 2}) True False False True\n\
             OrderedDict({'b': 1, 'a': 2, 'c': 3}) OrderedDict({'z': 1}) 3\n"
        );
        raises(
            START,
            "KeyError",
            &["OrderedDict().popitem()", "OrderedDict()['a']"],
        );
    }

    /// `mp_map_lookup` of MicroPython counts the new places before it has them. After a
    /// `MemoryError`, the next items would go after the end of the table.
    #[test]
    fn ordered_dictionary_in_a_full_heap() {
        let script = "
from collections import OrderedDict
d = OrderedDict()
# Each name and each object exists before the heap is full: a new one needs memory.
keys = (-1, -2, -3, -4, -5)
n = key = count = 0
try:
    while True:
        d[n] = None
        n += 1
except MemoryError:
    pass
for key in keys:
    try:
        d[key] = None
        print('added')
    except MemoryError:
        print('full')
# A generator needs memory, and this loop does not.
for key in d:
    count += 1
print(len(d) == n, count == n, n > 1000)
";
        assert_eq!(
            run(script).unwrap(),
            "full\nfull\nfull\nfull\nfull\nTrue True True\n"
        );
    }

    /// Before `super().__init__()`, a function is in the place of the built-in object.
    #[test]
    fn not_initialised() {
        let start = "
from collections import deque, OrderedDict
class Queue(deque):
    def __init__(self, use):
        use(self)
class Table(OrderedDict):
    def __init__(self, use):
        use(self)
";
        for use_of_self in [
            "Queue(lambda q: q.append(1))",
            "Queue(lambda q: q.pop())",
            "Queue(lambda q: q.extend((1,)))",
            "Queue(lambda q: len(q))",
            "Queue(lambda q: list(q))",
            "Queue(lambda q: q[0])",
            "Queue(lambda q: 1 in q)",
            "Table(lambda t: t.update({}))",
            "Table(lambda t: t.popitem())",
            "Table(lambda t: list(t))",
            "Table(lambda t: t['a'])",
            "Table(lambda t: len(t))",
        ] {
            let script = format!("{start}{use_of_self}");
            let error = run(&script).expect_err(&script);
            assert!(
                error.starts_with("TypeError") || error.starts_with("AttributeError"),
                "{use_of_self}: {error}"
            );
        }
    }
}

/// MicroPython writes outside an array in these scripts.
#[cfg(feature = "extended-language")]
mod byte_array {
    use super::*;

    /// `__int__` and `__float__` of an item would run while MicroPython holds the place of the item.
    #[test]
    fn item_that_changes_the_array() {
        raises(
            r"
a = bytearray(b'12345678')
class Item:
    def __int__(self):
        for i in range(9):
            a.append(i)
        return 65
items = []
class Next:
    def __int__(self):
        if len(items) < 600:
            items.append(Next())
        return 65
def construct():
    items.append(Next())
    bytearray(items)",
            "TypeError",
            &[
                "a.append(Item())",
                "a.extend([Item()])",
                "a[0] = Item()",
                "bytearray([Item()])",
                "construct()",
            ],
        );
    }

    /// The other items of `extend` can add items too: they are not instances.
    #[test]
    fn grows_during_extend() {
        let output = run(r"
a = bytearray(b'ab')
def items():
    yield 99
    a.extend(b'0123456789')
    yield 100
a.extend(items())
a.extend(a)
a += a
print(len(a), a[:14])
")
        .unwrap();
        assert_eq!(output, "56 bytearray(b'abc0123456789d')\n");
    }
    /// `__eq__` removes the key that MicroPython removes, so `len` becomes smaller than the number of keys.
    #[test]
    fn length_that_is_too_small() {
        raises(
            r"
class Key:
    armed = False
    def __init__(self, other):
        self.other = other
    def __hash__(self):
        return 1
    def __eq__(self, x):
        if Key.armed and type(x) is Key:
            Key.armed = False
            del d[x.other]
        return True
d = {i: 33 for i in range(100, 1100)}
while len(d) >= 100:
    stored = Key(None)
    d[stored] = 0
    Key.armed = True
    try:
        del d[Key(stored)]
    except KeyError:
        pass
assert len(list(d)) == 1000",
            "ValueError",
            &["bytearray(d)"],
        );
    }

    /// The iterator of a range near the largest integer wraps. On a 32-bit target, a length of 2^30
    /// is not a small integer.
    #[cfg(feature = "big-integers")]
    #[test]
    fn length_of_a_large_range() {
        let top = isize::MAX;
        let wraps = format!("bytearray(range({top} - 9, {top}, 100))");
        raises("", "ValueError", &[&wraps]);
        // This heap is larger than the address that MicroPython takes as the length.
        let _lock = lock();
        let mut memory = heap(1024 * 1024);
        let mut interpreter = micropython::Interpreter::new(&mut memory, LIMITS).unwrap();
        interpreter.run(&mut TestHost::default(), |python| {
            let result = python.execute("bytearray(range(1 << 30))");
            assert!(result.unwrap_err().to_string().starts_with("MemoryError"));
        });
    }

    /// `__str__` can move the text that `format` reads.
    #[test]
    fn format() {
        raises("", "TypeError", &["bytearray(b'{}').format(1)"]);
    }

    /// No collection frees the old items while a function in C runs, so they must not move often.
    #[cfg(target_family = "wasm")]
    #[test]
    fn many_items_in_a_small_heap() {
        let output = run("print(len(bytearray(len(str(i)) for i in range(4000))))").unwrap();
        assert_eq!(output, "4000\n");
    }

    /// These operations copy 0 bytes.
    #[test]
    fn empty() {
        let output = run(r"
a = bytearray(bytearray())
a.extend(bytearray())
print(a, a + bytearray(), a[0:])
")
        .unwrap();
        assert_eq!(output, "bytearray(b'') bytearray(b'') bytearray(b'')\n");
    }

    /// `readinto` gets the buffer before the script gives the number of bytes. MicroPython then writes
    /// in the objects that take the place of the old items.
    #[cfg(feature = "files")]
    #[test]
    fn grows_during_read_into() {
        let mut host = TestHost::default();
        host.files
            .insert("data".into(), "0123456789012345678901234567890123456789");
        with(&mut host, |python| {
            let script = r"
b = bytearray(b'.' * 640)
# These objects are after the items, so they move when the array grows.
question = b'?' * 640
more = bytes(700)
keep = [None] * 100
class Count:
    def __int__(self):
        b.extend(more)
        for i in range(100):
            keep[i] = bytearray(question)
        return 40
with open('data', 'rb') as f:
    f.readinto(b, Count())
print(len(b), all(bytes(k) == b'?' * 640 for k in keep))
";
            python.execute(script).map_err(|error| error.to_string())
        })
        .unwrap();
        assert_eq!(host.text(), "1340 True\n");
    }
}

#[cfg(feature = "array")]
mod array {
    use super::*;

    const START: &str = r"
import array
a = array.array('i', [1, 2, 3, 4])
v = memoryview(a)";

    #[test]
    fn arrays() {
        let output = run(r"
import array
a = array.array('h', [1, -2])
a.append(3)
a.extend((4, 5))
a.extend(b'\x06\x00')
a += array.array('h', [7])
print(a)
print(len(a), a[0], a[-1], list(a + array.array('h')), a == array.array('h', a))
for code in 'bBhHiIlL':
    print(array.array(code, [1])[0], end='')
print()
print(array.array('H', b'\x01\x00\x02\x00'), array.array('B', range(3)), array.array('B'))
")
        .unwrap();
        assert_eq!(
            output,
            "array('h', [1, -2, 3, 4, 5, 6, 7])\n\
             7 1 7 [1, -2, 3, 4, 5, 6, 7] True\n\
             11111111\n\
             array('H', [1, 2]) array('B', [0, 1, 2]) array('B')\n"
        );
    }

    #[test]
    fn views() {
        let output = run(r"
import array
a = array.array('h', [1, 2, 3])
v = memoryview(a)
v[0] = -1
a[2] = 9
print(list(v), len(v), a[0], bytes(memoryview(b'xyz')), memoryview(v)[-1])
")
        .unwrap();
        assert_eq!(output, "[-1, 2, 9] 3 -1 b'xyz' 9\n");
        raises("v = memoryview(b'xyz')", "TypeError", &["v[0] = 1"]);
    }

    /// With these type codes, an array makes a pointer from a number, gives an address or keeps no value.
    #[test]
    fn refused_type_codes() {
        raises(
            "import array",
            "ValueError",
            &[
                "array.array('O')",
                "array.array('O', [1])",
                "array.array('P', b'12345678')",
                "array.array('S', bytes(16))",
                "array.array('x')",
                "array.array('')",
                #[cfg(not(feature = "big-integers"))]
                "array.array('q', [1])",
                #[cfg(not(feature = "float"))]
                "array.array('d', bytes(8))",
            ],
        );
    }

    /// A view keeps the items that the array had before it grew.
    #[test]
    fn view_of_an_array_that_grows() {
        let output = run(r"
import array
a = array.array('i', [7] * 16)
views = [memoryview(a)]
a.extend(range(100))
views.append(memoryview(a))
for i in range(1000):
    a.append(i)
views.append(memoryview(a))
a.extend(memoryview(a))
keep = [[i] * 4 for i in range(500)]
for v in views:
    for i in range(16):
        v[i] = -1
print(all(x == [x[0]] * 4 for x in keep), [sum(v) for v in views], len(a))
")
        .unwrap();
        assert_eq!(output, "True [-16, 4934, 504434] 2232\n");
    }

    #[test]
    fn item_that_changes_the_array() {
        let start = r"
import array
a = array.array('i', [1, 2, 3, 4])
v = memoryview(a)
class Item:
    def __int__(self):
        a.extend(range(9))
        return 65
    __float__ = __int__";
        raises(
            start,
            "TypeError",
            &[
                "a.append(Item())",
                "a.extend([Item()])",
                "a[0] = Item()",
                "v[0] = Item()",
                "array.array('i', [Item()])",
                #[cfg(feature = "float")]
                "array.array('f', [Item()])",
                "array.array.append(v, 1)",
            ],
        );
    }

    /// The length of the range does not fit in the size of the items.
    #[test]
    fn large_length() {
        #[cfg(feature = "big-integers")]
        let shift = usize::BITS - 3;
        #[cfg(feature = "big-integers")]
        let call = format!("array.array('q', range((1 << {shift}) + 4))");
        raises(
            START,
            "MemoryError",
            &[
                #[cfg(feature = "big-integers")]
                &call,
                "array.array('B', range(1 << 29))",
            ],
        );
    }

    /// A view of a part of an array, from an instance of a subclass of `memoryview`.
    #[cfg(feature = "extended-language")]
    #[test]
    fn view_of_a_subclass() {
        let output = run(r"
import array
class View(memoryview):
    pass
def make():
    return memoryview(View(memoryview(array.array('i', range(64)))[32:]))
v = make()
for i in range(3000):
    x = [i] * 32
print(len(v), sum(v))
")
        .unwrap();
        assert_eq!(output, "32 1520\n");
        // A function in C can use the items of the first view during the second call.
        raises(
            r"
class View(memoryview):
    def __init__(self, x):
        super().__init__(x)
v = View(b'xyz')
assert v[0] == 120",
            "TypeError",
            &["v.__init__(b'x')"],
        );
    }

    #[cfg(feature = "extended-language")]
    #[test]
    fn slices() {
        let output = run(r"
import array
a = array.array('h', range(6))
v = memoryview(a)
part = v[1:-1]
part[0] = 10
part[1:3] = array.array('h', [20, 30])
print(a[1:4], list(part), list(memoryview(part)[1:]), len(v[9:]), len(v[-100:2]))
a[1:3] = a[0:0]
a[0:0] = a
print(a)
a[1:2] = memoryview(a)[0:3]
print(a)
b = bytearray(b'abc')
b[1:1] = b
print(b)
")
        .unwrap();
        assert_eq!(
            output,
            "array('h', [10, 20, 30]) [10, 20, 30, 4] [20, 30, 4] 0 2\n\
             array('h', [0, 30, 4, 5, 0, 30, 4, 5])\n\
             array('h', [0, 0, 30, 4, 4, 5, 0, 30, 4, 5])\n\
             bytearray(b'aabcbc')\n"
        );
        raises(
            START,
            "ValueError",
            &["v[0:2] = a", "a[0:1] = array.array('h', [1])"],
        );
        raises("v = memoryview(b'xyz')", "TypeError", &["v[0:1] = b'a'"]);
    }

    /// `__int__` of a limit of a slice makes the array shorter than the other limit.
    #[cfg(feature = "extended-language")]
    #[test]
    fn slice_limit_that_shrinks_the_array() {
        let output = run(r"
import array
class Limit:
    def __int__(self):
        a[0:] = b''
        return 16
for start in (8, Limit()):
    for value in (b'xy', b''):
        a = array.array('B', range(16))
        a[start:Limit()] = value
        print(bytes(a), end=';')
")
        .unwrap();
        assert_eq!(output, "b'xy';b'';b'xy';b'';");
    }

    /// On a 32-bit target, MicroPython keeps the start of a view in 24 bits.
    #[cfg(all(feature = "extended-language", target_pointer_width = "32"))]
    #[test]
    fn large_view() {
        use micropython::Interpreter;

        let _lock = lock();
        let mut memory = heap(40 * 1024 * 1024);
        let mut interpreter = Interpreter::new(&mut memory, LIMITS).unwrap();
        let mut host = TestHost::default();
        interpreter.run(&mut host, |python| {
            python.execute("a = bytearray(1 << 24)").unwrap();
            for script in ["a[1:]", "memoryview(a)[1:]", "a[0:1] = b''"] {
                let error = python.execute(script).expect_err(script).to_string();
                assert!(error.starts_with("OverflowError"), "{script}: {error}");
            }
            // The number of free items wraps. The array must not become shorter when it grows.
            let script = r"
a = None
b = bytearray((1 << 24) - 5)
b.append(0)
v = memoryview(b)
b[0:] = b''
for i in range(4):
    b.append(1)
keep = [bytearray(b'?' * 16) for i in range(500)]
assert all(v[i] != 63 for i in range(20000))";
            python.execute(script).unwrap();
        });
    }

    #[cfg(feature = "struct")]
    #[test]
    fn pack_into_an_array() {
        let output = run(r"
import array, struct
a = array.array('H', [0, 0, 0])
struct.pack_into('<HH', a, 2, 1, 2)
struct.pack_into('<H', memoryview(a), -2, 3)
print(a, struct.unpack_from('<H', memoryview(a), 2))
")
        .unwrap();
        assert_eq!(output, "array('H', [0, 1, 3]) (1,)\n");
        raises(
            &format!("{START}\nimport struct"),
            "ValueError",
            &[
                "struct.pack_into('i', v, 16, 1)",
                "struct.pack_into('i', a, -20, 1)",
                "struct.unpack_from('q', v, 12)",
            ],
        );
    }

    /// `readinto` gets the buffer before the script gives the number of bytes.
    #[cfg(feature = "files")]
    #[test]
    fn read_into_a_view() {
        let mut host = TestHost::default();
        host.files.insert("data".into(), "0123456789");
        with(&mut host, |python| {
            let script = r"
import array
a = array.array('B', b'........')
# This object is after the items, so they move when the array grows.
keep = [array.array('B', b'........')]
more, loops = bytes(100), range(200)
class Count:
    def __int__(self):
        a.extend(more)
        for i in loops:
            keep.append(array.array('B', b'........'))
        return 2
with open('data', 'rb') as f:
    f.readinto(memoryview(a))
    f.readinto(a, Count())
print(bytes(memoryview(a))[:8], len(a), all(bytes(k) == b'........' for k in keep))
";
            python.execute(script).map_err(|error| error.to_string())
        })
        .unwrap();
        assert_eq!(host.text(), "b'01234567' 108 True\n");
    }
}

#[cfg(feature = "binascii")]
mod binascii {
    use super::*;

    #[test]
    fn functions() {
        let output = run(r"
from binascii import *
data = b'\x00\x01\xfe\xff?'
print(hexlify(data), hexlify(data, ':'), unhexlify('00 01feFF3f') == data)
print(b2a_base64(data), b2a_base64(b'', newline=False), a2b_base64('AAH+/z8=\n') == data)
print(crc32(b''), crc32(b'123456789'), crc32(b'6789', crc32(b'12345')))
")
        .unwrap();
        assert_eq!(
            output,
            "b'0001feff3f' b'00:01:fe:ff:3f' True\n\
             b'AAH+/z8=\\n' b'' True\n\
             0 3421780262 3421780262\n"
        );
        raises(
            "from binascii import *",
            "ValueError",
            &["unhexlify('a')", "unhexlify('0g')", "a2b_base64('a')"],
        );
        raises(
            "from binascii import *",
            "TypeError",
            &["hexlify(1)", "crc32([1])", "a2b_base64(None)"],
        );
    }

    /// `crc32` gets the buffer before `__int__` moves it.
    #[cfg(feature = "extended-language")]
    #[test]
    fn crc_of_a_buffer_that_moves() {
        let output = run(r"
import binascii
data = bytearray(b'123456789')
keep = [bytearray(1)]
class Start:
    def __int__(self):
        data.extend(bytes(100))
        for i in range(200):
            keep.append(bytearray(b'?' * 9))
        return 0
print(binascii.crc32(data, Start()), len(data))
")
        .unwrap();
        assert_eq!(output, "3421780262 109\n");
    }

    /// The methods that the feature adds.
    #[cfg(feature = "extended-language")]
    #[test]
    fn hex_methods() {
        let output = run(r"
class Bytes(bytearray):
    pass
b = Bytes.fromhex('6162')
b.append(99)
print(b, b.hex(), bytearray.fromhex('00').hex())
")
        .unwrap();
        assert_eq!(output, "bytearray(b'abc') 616263 00\n");
    }
}

#[cfg(feature = "hashlib")]
mod hash {
    use super::*;

    /// The examples of FIPS 180-2, and lengths around the size of a block, compared with CPython.
    #[test]
    fn sha256() {
        let output = run(r"
from hashlib import sha256
def show(data):
    print(''.join(['{:02x}'.format(byte) for byte in data]))
show(sha256(b'').digest())
show(sha256(b'abc').digest())
h = sha256(b'abcdbcdecdefdefgefgh')
h.update(b'fghighijhijkijkljklmklmnlmnomnopnopq')
show(h.digest())
show(sha256(b''.join([sha256(b'a' * n).digest() for n in range(130)])).digest())
h = sha256('é')
h.update('à')
print(h.digest() == sha256(b'\xc3\xa9\xc3\xa0').digest())
")
        .unwrap();
        assert_eq!(
            output,
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855\n\
             ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad\n\
             248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1\n\
             39a48225ae6069c68f7c9f867bf47f4a2e188c3903dd919926b8259a73ecada5\n\
             True\n"
        );
    }

    #[test]
    fn errors() {
        let start =
            "from hashlib import sha256\nh = sha256()\nh.digest()\nclass Hash(sha256): pass";
        raises(start, "ValueError", &["h.digest()", "h.update(b'')"]);
        raises(
            start,
            "TypeError",
            &[
                "sha256(1)",
                "sha256().update(None)",
                "sha256(b'', b'')",
                "sha256.update(b'', b'')",
                "sha256.digest([])",
                "Hash.digest(b'')",
            ],
        );
        raises(start, "AttributeError", &["h.hexdigest()"]);
        raises(
            "import hashlib",
            "AttributeError",
            &["hashlib.md5()", "hashlib.sha1()"],
        );
    }
}

#[cfg(feature = "heapq")]
mod heap {
    use super::*;

    #[test]
    fn sorts() {
        let output = run(r"
from heapq import *
items = [(i * 37) % 101 for i in range(101)]
heap = []
for item in items:
    heappush(heap, item)
print([heappop(heap) for i in items] == list(range(101)), heap)
heapify(items)
print([heappop(items) for i in range(101)] == list(range(101)), items)
tasks = [(2, 'b'), (1, 'c'), (1, 'a')]
heapify(tasks)
print(heappop(tasks), heappop(tasks), tasks)
")
        .unwrap();
        assert_eq!(output, "True []\nTrue []\n(1, 'a') (1, 'c') [(2, 'b')]\n");
    }

    #[test]
    fn errors() {
        let start = "from heapq import *";
        raises(start, "IndexError", &["heappop([])"]);
        raises(
            start,
            "TypeError",
            &[
                "heappop(())",
                "heapify('ab')",
                "heappush([1], 'a')",
                "class Heap(list): pass\nheappush(Heap(), 1)",
            ],
        );
    }

    /// As in CPython, the list keeps each item when a comparison raises an exception.
    #[test]
    fn a_comparison_that_raises() {
        let output = run(r"
from heapq import *
class Item:
    def __init__(self, value):
        self.value = value
    def __lt__(self, other):
        global left
        left -= 1
        if left < 0:
            raise ValueError
        return self.value < other.value
for start in range(12):
    for call in (heapify, heappop, lambda heap: heappush(heap, Item(0))):
        heap = [Item(value) for value in (1, 2, 3, 4, 5, 6, 7)]
        if call == heapify:
            heap.sort(key=lambda item: -item.value)
        left = start
        try:
            call(heap)
            continue
        except ValueError:
            pass
        values = sorted([item.value for item in heap])
        if values not in (list(range(1, 8)), list(range(2, 8)), list(range(8))):
            print(start, call, values)
queue = [(1, {1: 1}), (5, 'b'), (7, 'c')]
try:
    heappush(queue, (1, {2: 2}))
except TypeError:
    print(queue)
")
        .unwrap();
        assert_eq!(output, "[(1, {1: 1}), (1, {2: 2}), (7, 'c'), (5, 'b')]\n");
    }

    /// The result of `__lt__` can be any object.
    #[test]
    fn a_comparison_that_gives_no_bool() {
        let output = run(r"
from heapq import *
class Item:
    def __init__(self, value):
        self.value = value
    def __lt__(self, other):
        return results[self.value < other.value]
for results in ((0, 1), (None, 'yes'), ([], [0])):
    heap = [Item(value) for value in (4, 1, 3, 5, 9, 6, 7, 8, 0, 2)]
    heapify(heap)
    print([heappop(heap).value for i in range(10)])
")
        .unwrap();
        assert_eq!(output, "[0, 1, 2, 3, 4, 5, 6, 7, 8, 9]\n".repeat(3));
    }

    /// The comparison makes the list shorter or longer. MicroPython has no check for it.
    #[test]
    fn a_comparison_that_changes_the_list() {
        let start = r"
from heapq import *
class Item:
    def __lt__(self, other):
        change()
        return True
heap = [Item() for i in range(200)]
keep = []
def clear():
    heap.clear()
    keep.append([1] * 50)
def grow():
    heap.append(1)
";
        for change in ["clear", "grow"] {
            for call in ["heapify(heap)", "heappop(heap)", "heappush(heap, Item())"] {
                let script = format!("{start}\nchange = {change}\n{call}");
                let error = run(&script).expect_err(call);
                assert!(
                    error.starts_with("RuntimeError"),
                    "{change} {call}: {error}"
                );
            }
        }
        // With the same length, each place has an item.
        let output = run(&format!(
            "{start}\ndef change():\n    heap.append(heap.pop())\nheapify(heap)\n\
             print(len(heap), all([isinstance(item, Item) for item in heap]))"
        ))
        .unwrap();
        assert_eq!(output, "200 True\n");
    }
}

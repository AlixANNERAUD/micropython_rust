import struct
from collections import OrderedDict, deque, namedtuple

b = bytearray(32)
struct.pack_into("<IhB2sx", b, 1, 1, -2, 3, b)
print(
    struct.unpack_from("@bHiq", b, -20),
    struct.calcsize("!3s4x"),
    struct.pack(">efd", 1, 2, 3),
)
P = namedtuple("P", "x y")
p = P(1, y=2)
print(p, p.x, p == (1, 2), hash(p))
d = deque(range(5), 4, 1 - 1)
d.appendleft(p)
d[1] = d.pop()
d.popleft()
try:
    for item in d:
        d.append(item)
except RuntimeError as error:
    print(error, list(d), len(d))
try:
    d.extend(d)
except RuntimeError:
    pass
o = OrderedDict([(1, 2), (p, d)])
o["a"] = o.copy()
del o[1]
print(o.popitem(), o == o, list(o), len(d), p in d)

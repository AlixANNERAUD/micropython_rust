import array, binascii, struct

a = array.array("h", [1, -2])
v = memoryview(a)


class View(memoryview):
    pass


class Item:
    def __int__(self):
        a.extend(v)
        return 1


for item in (3, Item(), Item):
    try:
        a.append(item)
        a[0] = item
        a[item:item] = a
    except (TypeError, OverflowError) as error:
        print(error)
a.extend(range(20))
a.extend(a)
w = memoryview(View(memoryview(a)[4:]))
a += w
a[1:3] = v[0:1]
a[0:0] = a
w[1:3] = w[0:2]
struct.pack_into("<HH", w, -4, 5, 6)
b = bytearray(binascii.hexlify(w, ":"))
b[2:2] = memoryview(b)[1:]
b.extend(memoryview(b))
print(a, list(w), v[-1], sum(v), b)
data = binascii.b2a_base64(a, newline=False)
print(binascii.a2b_base64(data), binascii.unhexlify("0a0B"), binascii.crc32(w, Item()))
for code in "bBhHiIlLqQfdOPSx":
    try:
        print(array.array(code, b"\x01\x02\x03\x04\x05\x06\x07\x08")[0])
    except ValueError:
        pass

"""Makes objects in the body, in a function and in a generator."""


def numbers(count):
    for number in range(count):
        yield [str(number)] * 2


table = {}
for number in range(200):
    table[str(number)] = (number, [number] * 3)
total = sum([int(a) + int(b) for a, b in numbers(200)])
assert all(table[str(n)] == (n, [n, n, n]) for n in range(200))

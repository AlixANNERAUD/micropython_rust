def add(a, b=2):
    return a + b


def nested(depth):
    return host.call(nested, depth - 1) if depth else host.number


print(host.call(add, 1), host.call(add, 1, 3), nested(5), host.ratio, host.name)
result = host.call(host.call, sorted, [3, 1, 2])
try:
    host.call()
except TypeError as error:
    print(error)

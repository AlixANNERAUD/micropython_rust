"""A module of a usual size. The tests also load it as text, to compare the heap."""

LIMIT = 30
NAMES = ("one", "two", ("three", b"\x00four"))
MESSAGES = {
    "start": "the counter starts",
    "limit": "the counter is at its limit",
    "end": "the counter stops",
}


def add(a, b):
    return a + b


def message(name, *arguments, separator=", "):
    text = MESSAGES.get(name)
    if text is None:
        raise KeyError(name)
    return separator.join([text] + [str(argument) for argument in arguments])


def make_scale(factor):
    def scale(value):
        return value * factor

    return scale


class Counter:
    def __init__(self, limit=LIMIT):
        self.limit = limit
        self.count = 0

    def next(self):
        if self.count >= self.limit:
            raise ValueError(message("limit", self.limit))
        self.count += 1
        return self.count

    def rest(self):
        while self.count < self.limit:
            yield self.next()

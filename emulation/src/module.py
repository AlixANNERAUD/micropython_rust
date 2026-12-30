"""A module of a usual size: constants, functions and two classes."""

LIMIT = 30
UNITS = ("celsius", "fahrenheit")


def clamp(value, low, high):
    if value < low:
        return low
    if value > high:
        return high
    return value


def mean(values):
    if not values:
        raise ValueError("no values")
    total = 0
    for value in values:
        total += value
    return total // len(values)


def fahrenheit(celsius):
    return celsius * 9 // 5 + 32


class Window:
    def __init__(self, size):
        self.size = size
        self.values = []

    def add(self, value):
        self.values.append(value)
        if len(self.values) > self.size:
            self.values.pop(0)

    def mean(self):
        return mean(self.values)

    def highest(self):
        return max(self.values)


class Alarm(Window):
    def __init__(self, size, limit):
        super().__init__(size)
        self.limit = limit
        self.count = 0

    def add(self, value):
        super().add(clamp(value, -40, 125))
        if value > self.limit:
            self.count += 1


def report(readings):
    alarm = Alarm(3, LIMIT)
    for reading in readings:
        alarm.add(reading)
    return {
        "mean": alarm.mean(),
        "highest": alarm.highest(),
        "fahrenheit": fahrenheit(alarm.highest()),
        "alarms": alarm.count,
    }

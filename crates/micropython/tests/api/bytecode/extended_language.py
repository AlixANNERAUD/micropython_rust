async def double(value):
    return value * 2


async def main():
    if (result := await double(2)) > 3:
        return f"the result {result!r}"


try:
    main().send(None)
except StopIteration as stop:
    TEXT = stop.value

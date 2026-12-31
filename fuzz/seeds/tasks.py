import asyncio


async def step(lock, event, i):
    async with lock:
        await asyncio.sleep_ms(i)
    event.set()
    return i


async def main():
    lock = asyncio.Lock()
    event = asyncio.Event()
    server = asyncio.create_task(event.wait())
    print(await asyncio.gather(step(lock, event, 2), step(lock, event, 1), server))
    waiter = asyncio.create_task(
        asyncio.gather(step(lock, event, 9), return_exceptions=True)
    )
    await asyncio.sleep(0)
    asyncio.current_task().data = waiter.data
    waiter.cancel()
    try:
        await asyncio.wait_for_ms(step(lock, event, 50), 5)
    except asyncio.TimeoutError:
        pass
    try:
        await asyncio.wait_for(waiter, 1)
    except asyncio.CancelledError:
        pass
    asyncio.create_task(step(None, event, 0))
    await asyncio.sleep_ms(1)


asyncio.run(main())

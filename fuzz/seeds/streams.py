import asyncio
import socket


async def serve(reader, writer):
    print(writer.get_extra_info("peername"), await reader.read(8))
    writer.write(b"response")
    await writer.drain()
    writer.close()
    await writer.wait_closed()


async def main():
    reader, writer = await asyncio.open_connection("example.com", 80)
    writer.write(b"request\n")
    await writer.drain()
    buffer = bytearray(4)
    try:
        print(await reader.readline(), await reader.readexactly(4))
        print(await reader.readinto(buffer), await reader.read())
    except (OSError, EOFError) as error:
        print(repr(error))
    async with await asyncio.start_server(serve, "", 8000):
        task = asyncio.create_task(asyncio.StreamReader(socket.socket()).readline())
        await asyncio.sleep_ms(2)
        task.cancel()
    try:
        await asyncio.wait_for_ms(reader.read(4), 1)
    except asyncio.TimeoutError:
        pass
    await writer.wait_closed()


asyncio.run(main())

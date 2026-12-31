# MicroPython asyncio streams
# MIT license; Copyright (c) 2019-2020 Damien P. George
#
# Changed for this crate: there is no `select`, so a stream tries an operation of a socket that does
# not block. While the socket is not ready, the task sleeps. A stream keeps the received data that no
# call got, so a cancel loses no data.

import socket
from asyncio import create_task, sleep_ms


# Call `function` until it gives a value that is not `None`. `EAGAIN` is as `None`. The other tasks
# get a turn before each call. The time between two calls grows from 1 to 16 milliseconds.
async def _wait(function, *arguments):
    delay = 0
    while True:
        await sleep_ms(delay)
        try:
            result = function(*arguments)
            if result is not None:
                return result
        except OSError as error:
            if error.errno != 11:  # EAGAIN
                raise
        delay = min(delay * 2 or 1, 16)


class Stream:
    def __init__(self, s, e={}):  # noqa: B006, nothing changes the default
        s.setblocking(False)
        self.s = s
        self.e = e
        # The received data that no call got yet.
        self.data = b""
        # The data of `write` that the socket did not take yet.
        self.out = b""

    def get_extra_info(self, name):
        return self.e[name]

    def close(self):
        pass

    async def wait_closed(self):
        self.s.close()
        await sleep_ms(0)

    # Give the next `size` bytes (-1: no limit) when `least` bytes are there (-1: at the end), or
    # with `line` up to a newline. At the end of the stream, give what is there.
    async def _read(self, size, least, line=False):
        await sleep_ms(0)
        while True:
            end = line and self.data.find(b"\n") + 1
            if end or 0 <= least <= len(self.data):
                break
            if line:
                part = await _wait(self.s.readline)
            else:
                part = await _wait(self.s.read, max(size - len(self.data), -1))
            if not part:
                break
            self.data += part
        end = end or (len(self.data) if size < 0 else size)
        # A slice copies, so give all of the data without one: it can be large. Both slices exist before
        # the assignment, so a `MemoryError` loses no data.
        if end < len(self.data):
            result, self.data = self.data[:end], self.data[end:]
        else:
            result, self.data = self.data, b""
        return result

    def read(self, size=-1):
        return self._read(size, min(size, 1))

    def readline(self):
        return self._read(-1, -1, True)

    async def readexactly(self, size):
        result = await self._read(size, size)
        if len(result) < size:
            raise EOFError
        return result

    async def readinto(self, buffer):
        if not self.data:
            return await _wait(self.s.readinto, buffer)
        # Without the feature `array`, a `bytearray` has no assignment to a slice.
        result = await self.read(len(buffer))
        for index, byte in enumerate(result):
            buffer[index] = byte
        return len(result)

    def write(self, data):
        self.out += data
        self._send()

    # The number of bytes that stay, or `None` if the socket takes none.
    def _send(self):
        count = self.s.write(self.out)
        if count is not None:
            self.out = self.out[count:]
            return len(self.out)

    async def drain(self):
        while await _wait(self._send):
            pass

    # The next three names are for libraries of MicroPython.
    async def awrite(self, data):
        self.write(data)
        await self.drain()

    awritestr = awrite
    aclose = wait_closed


# One class reads and writes, to save flash.
StreamReader = StreamWriter = Stream


async def open_connection(host, port):
    s = socket.socket()
    try:
        stream = Stream(s)
        try:
            s.connect((host, port))
        except OSError as error:
            if error.errno != 115:  # EINPROGRESS
                raise
        # Without data, `send` says if the connection is there.
        await _wait(s.send, b"")
        return stream, stream
    except BaseException:
        s.close()
        raise


class Server:
    def __init__(self, s, task):
        self.s = s
        self.task = task

    # The task of the server then gets `EBADF`, and ends.
    def close(self):
        self.s.close()

    async def wait_closed(self):
        await self.task

    async def __aenter__(self):
        return self

    async def __aexit__(self, kind, error, traceback):
        self.close()
        await self.wait_closed()


async def _serve(s, callback):
    try:
        while True:
            connection = None
            try:
                connection, address = await _wait(s.accept)
                stream = Stream(connection, {"peername": address})
                create_task(callback(stream, stream))
            except (OSError, MemoryError) as error:
                # A full heap loses one connection, not the server.
                if connection:
                    connection.close()
                elif isinstance(error, OSError) and error.errno == 9:  # EBADF
                    return
                await sleep_ms(16)
    finally:
        s.close()


async def start_server(callback, host, port, backlog=5):
    s = socket.socket()
    try:
        s.setblocking(False)
        s.bind((host, port))
        s.listen(backlog)
        server = Server(s, create_task(_serve(s, callback)))
        # The task starts now. A cancel then ends it in its `try`.
        await sleep_ms(0)
    except BaseException:
        s.close()
        raise
    return server

//! The streams of the module `asyncio`, with a network in memory.

use micropython::*;

use crate::common::{LIMITS, heap, lock};
use crate::sockets::{Network, execute, output, run};

/// The errors of the scripts of this file.
const BAD_NUMBER: i32 = 9;
const REFUSED: i32 = 111;

/// The functions that the scripts of this file use.
const PRELUDE: &str = "
import asyncio
async def raised(awaitable):
    try:
        await awaitable
    except OSError as error:
        return error.errno
    except asyncio.TimeoutError:
        return 'timeout'
    except Exception as error:
        return repr(error).split('(')[0]
def expire(awaitable):
    return raised(asyncio.wait_for_ms(awaitable, 50))
async def turns(count):
    for i in range(count):
        await asyncio.sleep_ms(0)
async def cancel(task):
    task.cancel()
    try:
        return await task
    except asyncio.CancelledError:
        pass
";

/// Run a script after `PRELUDE`, and give its output.
fn check(network: &mut Network, script: &str) -> String {
    output(network, &format!("{PRELUDE}{script}"))
}

/// A network whose sockets receive what they send, and whose listening sockets wait.
fn echo() -> Network {
    Network {
        echo: true,
        accepts: 0,
        ..Network::default()
    }
}

#[test]
fn client() {
    let script = "
async def main():
    reader, writer = await asyncio.open_connection('example.com', 80)
    assert reader is writer
    writer.write(b'GET ')
    writer.write(bytearray(b'/'))
    await writer.drain()
    await writer.drain()
    print(await reader.readline())
    print(await reader.read(0), await reader.read(2))
    print(await reader.readexactly(4), await reader.readexactly(0))
    buffer = bytearray(3)
    print(await reader.readinto(buffer), buffer)
    print(await reader.readline())
    print(await reader.read(), await reader.read(), await reader.read(5), await reader.readline())
    print(await reader.readinto(buffer), await raised(reader.readexactly(1)))
    print(await reader.read(-5))
    try:
        writer.get_extra_info('peername')
    except KeyError:
        print('KeyError')
    writer.close()
    await writer.wait_closed()
asyncio.run(main())
";
    let data = b"HTTP/1.0 200 OK\r\nabcdefghij\nrest";
    let expected = "b'HTTP/1.0 200 OK\\r\\n'\nb'' b'ab'\nb'cdef' b''\n3 bytearray(b'ghi')\n\
                    b'j\\n'\nb'rest' b'' b'' b''\n0 EOFError\nb''\nKeyError\n";
    // All at once, and in parts with a wait before each.
    for (block, not_ready) in [(usize::MAX, ""), (3, "receive"), (1, "send")] {
        let mut network = Network::receiving(data);
        network.block = block;
        network.not_ready = (not_ready, 1);
        // `read(n)` gives at most `n` bytes when some are there, so a part can be shorter.
        let text = check(&mut network, script);
        if block == 3 {
            assert!(text.contains("b'ab'"), "{text}");
        } else {
            assert_eq!(text, expected, "{block} {not_ready}");
        }
        assert_eq!(network.sent, b"GET /");
        assert!(network.open.is_empty());
    }
}

/// Without a newline or a limit, an operation collects the parts.
#[test]
fn parts() {
    let script = "
async def main():
    reader, writer = await asyncio.open_connection('a', 1)
    print(await reader.readline())
    print(await reader.readexactly(8))
    buffer = bytearray(8)
    count = await reader.readinto(buffer)
    print(count, buffer[:count])
    data = await reader.read(100)
    print(0 < len(data) < 100)
    print(data + await reader.read())
    writer.write(b'abcdefgh')
    writer.write(b'ij')
    await writer.drain()
    await writer.wait_closed()
asyncio.run(main())
";
    let mut network = Network::receiving(b"first line\n12345678ABCDEFGH the rest");
    network.block = 3;
    network.not_ready = ("receive", 1);
    assert_eq!(
        check(&mut network, script),
        "b'first line\\n'\nb'12345678'\n3 bytearray(b'ABC')\nTrue\nb'DEFGH the rest'\n"
    );
    assert_eq!(network.sent, b"abcdefghij");
    let mut network = Network::receiving(b"first line\n12345678ABCDEFGH the rest");
    network.block = 3;
    check(&mut network, script);
    assert_eq!(network.sent, b"abcdefghij");
}

/// `connect` can end later. `send` without data then says when the connection is there.
#[test]
fn connection_in_progress() {
    let script = "
async def main():
    reader, writer = await asyncio.open_connection('a', 1)
    await writer.wait_closed()
asyncio.run(main())
";
    let mut network = Network::waiting("connect", 1);
    check(&mut network, script);
    assert_eq!(network.operations(), ["open", "connect", "send", "close"]);

    let mut network = Network::waiting("send", 3);
    check(&mut network, script);
    assert_eq!(
        network.operations(),
        ["open", "connect", "send", "send", "send", "send", "close"]
    );
    assert!(network.sent.is_empty());
}

#[test]
fn connection_errors() {
    let script = "
async def main():
    print(await raised(asyncio.open_connection('a', 1)))
    print(await raised(asyncio.open_connection('a', 'b')))
    print(await raised(asyncio.open_connection(1, 1)))
asyncio.run(main())
";
    for operation in ["connect", "send"] {
        let mut network = Network {
            failure: Some((operation, ErrorNumber(REFUSED))),
            ..Network::default()
        };
        let text = check(&mut network, script);
        assert_eq!(text, "111\nTypeError\nTypeError\n", "{operation}");
        assert!(network.open.is_empty());
    }
}

#[test]
fn errors_of_the_connection() {
    let script = "
async def main():
    reader, writer = asyncio.Stream(socket.socket()), asyncio.Stream(socket.socket())
    print(await raised(reader.read()), await raised(reader.readline()))
    print(await raised(reader.readexactly(2)), await raised(reader.readinto(bytearray(2))))
    for data in (b'a', 5, None):
        try:
            writer.write(data)
        except OSError as error:
            print(error.errno)
        except TypeError:
            print('TypeError')
    print(await raised(writer.drain()))
asyncio.run(main())
";
    let mut network = Network {
        failure: Some(("receive", ErrorNumber(104))),
        ..Network::default()
    };
    let text = check(&mut network, script);
    assert_eq!(text, "104 104\n104 104\nTypeError\nTypeError\nNone\n");
    let mut network = Network {
        failure: Some(("send", ErrorNumber(32))),
        ..Network::default()
    };
    let text = check(&mut network, script);
    // The data stays, so `drain` gives the error again.
    assert!(text.ends_with("32\nTypeError\nTypeError\n32\n"), "{text}");
}

/// The sleep between two attempts grows from 1 to 16 milliseconds, and starts again at each
/// operation. A clock that does not move does not stop the wait.
#[test]
fn delays() {
    let mut network = Network::receiving(b"abcdefgh");
    network.not_ready = ("receive", 7);
    network.tick = 0;
    let script = "
async def main():
    stream = asyncio.Stream(socket.socket())
    print(await stream.read(4))
    print(await stream.read(4))
asyncio.run(main())
";
    assert_eq!(check(&mut network, script), "b'abcd'\nb'efgh'\n");
    // A call of `sleep` has at most 10 milliseconds.
    let delays = [
        1000, 2000, 4000, 8000, 10000, 6000, 10000, 6000, 10000, 6000,
    ];
    assert_eq!(network.slept, [delays, delays].concat());
}

/// Each operation gives the other tasks at least one turn, also with a socket that is always ready.
#[test]
fn other_tasks_run() {
    let mut network = Network::receiving(b"line\nline\nabcd");
    let script = "
count = 0
async def counter():
    global count
    while True:
        count += 1
        await asyncio.sleep_ms(0)
async def turn(awaitable):
    before = count
    await awaitable
    assert count > before
async def main():
    task = asyncio.create_task(counter())
    reader, writer = await asyncio.open_connection('a', 1)
    assert count > 0
    stream = asyncio.Stream(socket.socket())
    await turn(stream.readline())
    stream.data = b'ab\\ncd'
    await turn(stream.readline())
    await turn(stream.read(1))
    await turn(stream.readexactly(1))
    await turn(stream.readinto(bytearray(1)))
    await turn(stream.read(0))
    await turn(writer.drain())
    writer.write(b'a')
    await turn(writer.drain())
    await turn(writer.wait_closed())
    print('done')
asyncio.run(main())
";
    assert_eq!(check(&mut network, script), "done\n");
}

/// Each operation that waits can end by a cancel or by `wait_for`, and the stream stays usable.
#[test]
fn cancel_and_wait_for() {
    let script = "
async def main():
    stream = asyncio.Stream(socket.socket())
    for operation in (stream.read(), stream.read(4), stream.readline(), stream.readexactly(4),
                      stream.readinto(bytearray(4))):
        print(await expire(operation))
    stream.write(b'ab\\n')
    print(await stream.readline())
    server = await asyncio.start_server(print, '', 80)
    print(await expire(server.wait_closed()))
    try:
        await server.wait_closed()
    except asyncio.CancelledError:
        print('cancelled')
asyncio.run(main())
";
    let mut network = echo();
    let text = check(&mut network, script);
    assert_eq!(
        text,
        "timeout\ntimeout\ntimeout\ntimeout\ntimeout\nb'ab\\n'\ntimeout\ncancelled\n"
    );
    // The cancel closed the listening socket. The stream has no `close`.
    assert_eq!(network.open.len(), 1);

    // No socket stays open after a cancelled connection.
    let script = "
async def main():
    print(await expire(asyncio.open_connection('a', 1)))
    writer = asyncio.StreamWriter(socket.socket())
    writer.write(b'a')
    print(await expire(writer.drain()))
    await writer.wait_closed()
asyncio.run(main())
";
    let mut network = Network::waiting("send", usize::MAX);
    assert_eq!(check(&mut network, script), "timeout\ntimeout\n");
    assert!(network.open.is_empty());
}

/// A cancel at each turn of a connection and of the start of a server.
#[test]
fn cancel_at_each_turn() {
    let script = "
async def main():
    for count in range(12):
        for delay in (0, 1, 3, 20):
            task = asyncio.create_task(asyncio.open_connection('a', 1))
            await turns(count)
            await asyncio.sleep_ms(delay)
            result = await cancel(task)
            if result:
                await result[0].wait_closed()
        task = asyncio.create_task(asyncio.start_server(print, '', 80))
        await turns(count)
        server = await cancel(task)
        if server:
            server.close()
            await server.wait_closed()
        # A cancel of the task that waits for the server, at once.
        server = await asyncio.start_server(print, '', 80)
        task = asyncio.create_task(server.wait_closed())
        await turns(count)
        await cancel(task)
        server.close()
        await cancel(asyncio.create_task(server.wait_closed()))
asyncio.run(main())
";
    let mut network = Network::waiting("send", 3);
    network.accepts = 0;
    check(&mut network, script);
    assert!(network.open.is_empty(), "{:?}", network.open);
}

/// A cancelled read keeps the data that it received.
#[test]
fn cancel_loses_no_data() {
    let script = "
async def main():
    stream = asyncio.Stream(socket.socket())
    buffer = bytearray(100)
    for count in range(10):
        for operation in (stream.read, stream.readline, lambda: stream.readexactly(4),
                          lambda: stream.read(100)):
            stream.write(b'ab')
            task = asyncio.create_task(operation())
            await turns(count)
            data = await cancel(task) or b''
            stream.write(b'cd\\n')
            while len(data) < 5:
                data += await asyncio.wait_for_ms(stream.read(100), 100)
            assert data == b'abcd\\n', (count, data)
    # `readinto` gives the data that a cancelled read received.
    stream.write(b'left')
    assert await expire(stream.read()) == 'timeout'
    length = await stream.readinto(buffer)
    print(buffer[:length])
asyncio.run(main())
";
    let mut network = echo();
    // The time limit must end after the first attempt to read.
    network.tick = 1;
    assert_eq!(check(&mut network, script), "bytearray(b'left')\n");
}

/// A full heap in a read keeps the data that the stream has.
#[test]
fn full_heap() {
    let script = "
async def main():
    stream = asyncio.Stream(socket.socket())
    stream.data = b'a' * 24000
    filler = bytearray(10000)
    print(await raised(stream.read(12000)))
    del filler
    print(len(await stream.read(30000)))
asyncio.run(main())
";
    assert_eq!(
        check(&mut Network::default(), script),
        "MemoryError\n24000\n"
    );
}

/// Two tasks can use one stream.
#[test]
fn two_tasks() {
    let script = "
lines = []
async def read(stream):
    while len(lines) < 20:
        lines.append(await stream.readline())
async def write(stream):
    for i in range(20):
        stream.write(b'line %d\\n' % i)
        await stream.drain()
async def main():
    stream = asyncio.Stream(socket.socket())
    reader = asyncio.create_task(read(stream))
    await write(stream)
    await reader
    assert lines == [b'line %d\\n' % i for i in range(20)]
    # Two readers: each byte comes once.
    lines.clear()
    readers = [asyncio.create_task(read(stream)) for i in range(2)]
    await write(stream)
    while len(lines) < 20:
        await asyncio.sleep_ms(1)
    assert len(b''.join(lines)) == 150
    for reader in readers:
        await cancel(reader)
    print('done')
asyncio.run(main())
";
    for (block, not_ready) in [(usize::MAX, ("", 0)), (3, ("receive", 1))] {
        let mut network = echo();
        network.block = block;
        network.not_ready = not_ready;
        assert_eq!(check(&mut network, script), "done\n");
    }
}

/// The sockets of the streams belong to one `run`.
#[test]
fn second_run() {
    let first = "
async def main():
    global stream, server
    stream, _ = await asyncio.open_connection('a', 1)
    server = await asyncio.start_server(print, '', 80)
asyncio.run(main())
";
    let second = "
async def main():
    print(await raised(stream.read()), await raised(stream.readline()))
    print(await raised(stream.readexactly(1)), await raised(stream.readinto(bytearray(1))))
    try:
        stream.write(b'a')
    except OSError as error:
        print(error.errno)
    print(await raised(stream.drain()), await raised(stream.wait_closed()))
    try:
        server.close()
    except OSError as error:
        print(error.errno)
asyncio.run(main())
";
    let _lock = lock();
    let mut heap = heap(64 * 1024);
    let mut interpreter = Interpreter::new(&mut heap, LIMITS).unwrap();
    let mut network = echo();
    let script = format!("import socket\n{PRELUDE}{first}");
    interpreter
        .run(&mut network, |python| execute(python, &script))
        .unwrap();
    let calls = network.calls.len();
    interpreter
        .run(&mut network, |python| execute(python, second))
        .unwrap();
    let text = String::from_utf8(network.output).unwrap();
    let expected = format!("{0} {0}\n{0} {0}\n{0}\n{0} {0}\n{0}\n", BAD_NUMBER);
    assert_eq!(text, expected);
    // No operation reached the host.
    assert_eq!(network.calls.len(), calls);
}

/// All tasks wait for sockets.
const WAITING: &str = "
async def main():
    server = await asyncio.start_server(print, '', 80)
    reader, writer = await asyncio.open_connection('a', 1)
    try:
        await reader.readline()
    finally:
        print('finally')
asyncio.run(main())
";

#[test]
fn stop_and_interrupt() {
    for control in [Control::Stop, Control::Interrupt] {
        let mut network = echo();
        network.not_ready = ("receive", usize::MAX);
        network.control = control;
        let error = run(&mut network, &format!("{PRELUDE}{WAITING}")).unwrap_err();
        let text = String::from_utf8(network.output).unwrap();
        if control == Control::Stop {
            assert_eq!(text, "");
        } else {
            assert_eq!(text, "finally\n");
            assert!(error.contains("KeyboardInterrupt"), "{error}");
        }
    }
    // The next `run` starts with no task.
    let mut network = Network::receiving(b"line\n");
    network.accepts = 0;
    let text = check(&mut network, WAITING);
    assert_eq!(text, "finally\n");
}

/// A script can change the module and its objects: it gets exceptions only.
#[test]
fn changed_objects() {
    let script = "
import _asyncio_streams
async def main():
    for wrong in (None, 5, object()):
        try:
            asyncio.Stream(wrong)
        except AttributeError:
            print('refused')
    stream = asyncio.Stream(socket.socket())
    stream.data = 5
    print(await raised(stream.readline()), await raised(stream.read(1)))
    stream.out = None
    print(await raised(stream.drain()))
    class Socket:
        def setblocking(self, flag):
            pass
        def read(self, size):
            return 5
        def write(self, data):
            return 'a'
        def readline(self):
            return 5
    stream = asyncio.Stream(Socket())
    print(await raised(stream.read()), await raised(stream.readline()), await raised(stream.drain()))
    _asyncio_streams.sleep_ms = None
    print(await raised(stream.read()))
asyncio.run(main())
";
    let mut network = Network::default();
    let text = check(&mut network, script);
    assert_eq!(
        text,
        "refused\nrefused\nrefused\nAttributeError TypeError\nTypeError\n\
         TypeError TypeError TypeError\nTypeError\n"
    );
}

#[test]
fn server() {
    let script = "
async def serve(reader, writer):
    assert reader is writer
    line = await reader.readline()
    print(writer.get_extra_info('peername'), line)
    if line == b'fail\\n':
        raise ValueError('callback')
    writer.write(b'ok')
    await writer.drain()
    writer.close()
    await writer.wait_closed()
async def main():
    server = await asyncio.start_server(serve, '', 80)
    await asyncio.sleep_ms(50)
    server.close()
    server.close()
    await server.wait_closed()
    await server.wait_closed()
    print('closed')
    async with await asyncio.start_server(serve, 'a', 81, backlog=1) as server:
        await asyncio.sleep_ms(5)
    print('out')
asyncio.run(main())
";
    let mut network = Network::receiving(b"fail\nfine\n");
    network.accepts = 2;
    network.tick = 1;
    let text = check(&mut network, script);
    assert_eq!(
        text,
        "('192.0.2.1', 5000) b'fail\\n'\n\
         Task exception wasn't retrieved: ValueError('callback',)\n\
         ('192.0.2.1', 5000) b'fine\\n'\nclosed\nout\n"
    );
    assert_eq!(network.sent, b"ok");
    // The connection of the callback that failed stays open.
    assert_eq!(network.open.len(), 1);
    let calls = |name: &str| {
        let calls = network.calls.iter();
        calls
            .filter(|call| call.starts_with(name))
            .cloned()
            .collect::<Vec<_>>()
    };
    assert_eq!(
        calls("bind"),
        ["bind 4294967295  80", "bind 4294967292 a 81"]
    );
    assert_eq!(
        calls("listen"),
        ["listen 4294967295 5", "listen 4294967292 1"]
    );
}

/// A full heap while the server accepts a connection loses this connection, not the server.
#[test]
fn server_with_a_full_heap() {
    let script = "
import _asyncio_streams
create_task = _asyncio_streams.create_task
def full(coroutine):
    _asyncio_streams.create_task = create_task
    raise MemoryError
async def serve(reader, writer):
    await writer.awrite(b'one')
    await writer.awritestr('two')
    await writer.aclose()
async def main():
    server = await asyncio.start_server(serve, '', 80)
    _asyncio_streams.create_task = full
    await asyncio.sleep_ms(100)
    server.close()
    await server.wait_closed()
asyncio.run(main())
";
    let mut network = Network {
        accepts: 2,
        tick: 1,
        ..Network::default()
    };
    assert_eq!(check(&mut network, script), "");
    assert_eq!(network.sent, b"onetwo");
    assert!(network.open.is_empty());
}

#[test]
fn server_errors() {
    let script = "
async def main():
    print(await raised(asyncio.start_server(print, '', 80)))
asyncio.run(main())
";
    for operation in ["bind", "listen"] {
        let mut network = Network {
            failure: Some((operation, ErrorNumber(98))),
            ..Network::default()
        };
        assert_eq!(check(&mut network, script), "98\n");
        assert!(network.open.is_empty());
    }
    let script = "
async def main():
    server = await asyncio.start_server(print, '', 80)
    await asyncio.sleep_ms(100)
    server.close()
    print(await server.wait_closed())
asyncio.run(main())
";
    // Another error of `accept`: the server waits, and tries again.
    let mut network = Network {
        failure: Some(("accept", ErrorNumber(103))),
        tick: 1,
        ..Network::default()
    };
    assert_eq!(check(&mut network, script), "None\n");
    let operations = network.operations();
    let count = operations.iter().filter(|name| **name == "accept").count();
    assert!((6..=8).contains(&count), "{count}");
    assert!(network.open.is_empty());
    // `EBADF` ends the server.
    let mut network = Network {
        failure: Some(("accept", ErrorNumber(BAD_NUMBER))),
        ..Network::default()
    };
    assert_eq!(check(&mut network, script), "None\n");
    assert_eq!(
        network.operations(),
        ["open", "bind", "listen", "accept", "close"]
    );
}

#[test]
fn names() {
    let script = "
from asyncio import open_connection, start_server, Stream, StreamReader, StreamWriter
assert Stream is StreamReader is StreamWriter
assert asyncio.open_connection is open_connection
assert asyncio.start_server is start_server
assert not hasattr(asyncio, 'nothing')
from asyncio import *
print('done')
";
    assert_eq!(check(&mut Network::default(), script), "done\n");
}

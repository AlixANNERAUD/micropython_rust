# How to use network connections in tasks

With the features `asyncio` and `socket`, a task uses a connection while the other tasks run. The module `asyncio` then
has `open_connection`, `start_server` and streams, as the `asyncio` of MicroPython. First read [how to run several
tasks](run-several-tasks.md) and [how to give a script network access](give-network-access.md).

## 1. Turn on the features

```sh
cargo add micropython --features asyncio,socket
```

## 2. Give a network that does not wait

A stream uses its socket without blocking. Each function of your `Sockets` must give `ErrorNumber::NOT_READY` at once,
and must not wait first. A function that waits stops all tasks for this time. This is also true for `close`: while it
gives `NOT_READY`, the interpreter calls it again, and no task runs.

`send` also has an empty `data`: this call asks if the connection is there.

This program permits one address. It makes the listener before the script starts, so that the port is free and known. It
uses `std::net`:

```rust
use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::mem::MaybeUninit;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::time::{Duration, Instant};

use micropython::{ErrorNumber, Host, Interpreter, Limits, SocketKind, SocketNumber, Sockets};

enum Socket {
    New,
    Listener(TcpListener),
    Stream(TcpStream),
}

struct Network {
    /// The listener for the only address that a script can use.
    listener: TcpListener,
    sockets: HashMap<u32, Socket>,
    opened: u32,
    started: Instant,
    output: Vec<u8>,
}

impl Host for Network {
    fn write(&mut self, text: &[u8]) {
        self.output.extend_from_slice(text);
    }

    fn sockets(&mut self) -> Option<&mut dyn Sockets> {
        Some(self)
    }

    // The tasks need a clock that moves, and a sleep that saves power.
    fn monotonic(&mut self) -> u64 {
        self.started.elapsed().as_micros() as u64
    }

    fn sleep(&mut self, microseconds: u32) {
        std::thread::sleep(Duration::from_micros(microseconds.into()));
    }
}

/// The number of an error. On Linux, it is the number that a script expects.
fn number(error: io::Error) -> ErrorNumber {
    match error.kind() {
        io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted => ErrorNumber::NOT_READY,
        _ => error.raw_os_error().map_or(ErrorNumber::INPUT_OUTPUT, ErrorNumber),
    }
}

impl Network {
    fn check(&self, host: &str, port: u16) -> Result<(), ErrorNumber> {
        let address = self.listener.local_addr().map_err(number)?;
        // 13 is `EACCES`.
        (host == "127.0.0.1" && port == address.port()).then_some(()).ok_or(ErrorNumber(13))
    }

    fn add(&mut self, socket: Socket) -> SocketNumber {
        self.opened += 1;
        self.sockets.insert(self.opened, socket);
        SocketNumber(self.opened)
    }

    fn stream(&mut self, socket: SocketNumber) -> Result<&mut TcpStream, ErrorNumber> {
        match self.sockets.get_mut(&socket.0) {
            Some(Socket::Stream(stream)) => Ok(stream),
            // 107 is `ENOTCONN`.
            _ => Err(ErrorNumber(107)),
        }
    }
}

impl Sockets for Network {
    fn open(&mut self, kind: SocketKind) -> Result<SocketNumber, ErrorNumber> {
        if kind != SocketKind::Stream {
            return Err(ErrorNumber::NOT_SUPPORTED);
        }
        Ok(self.add(Socket::New))
    }

    fn connect(&mut self, socket: SocketNumber, host: &str, port: u16) -> Result<(), ErrorNumber> {
        self.check(host, port)?;
        // `std` cannot start a connection without a wait. On the same machine, the wait is short.
        let stream = TcpStream::connect((host, port)).map_err(number)?;
        stream.set_nonblocking(true).map_err(number)?;
        self.sockets.insert(socket.0, Socket::Stream(stream));
        Ok(())
    }

    fn send(&mut self, socket: SocketNumber, data: &[u8]) -> Result<usize, ErrorNumber> {
        self.stream(socket)?.write(data).map_err(number)
    }

    fn receive(&mut self, socket: SocketNumber, buffer: &mut [u8]) -> Result<usize, ErrorNumber> {
        self.stream(socket)?.read(buffer).map_err(number)
    }

    fn close(&mut self, socket: SocketNumber) -> Result<(), ErrorNumber> {
        self.sockets.remove(&socket.0);
        Ok(())
    }

    fn bind(&mut self, _: SocketNumber, host: &str, port: u16) -> Result<(), ErrorNumber> {
        self.check(host, port)
    }

    fn listen(&mut self, socket: SocketNumber, _: u32) -> Result<(), ErrorNumber> {
        let listener = self.listener.try_clone().map_err(number)?;
        listener.set_nonblocking(true).map_err(number)?;
        self.sockets.insert(socket.0, Socket::Listener(listener));
        Ok(())
    }

    fn accept(&mut self, socket: SocketNumber) -> Result<(SocketNumber, SocketAddr), ErrorNumber> {
        let Some(Socket::Listener(listener)) = self.sockets.get(&socket.0) else {
            // 22 is `EINVAL`.
            return Err(ErrorNumber(22));
        };
        let (stream, address) = listener.accept().map_err(number)?;
        stream.set_nonblocking(true).map_err(number)?;
        Ok((self.add(Socket::Stream(stream)), address))
    }
}

/// A server and a client in one script. The server reads the complete request: a close with data that
/// nobody read can reset the connection.
const SCRIPT: &str = "
import asyncio

async def answer(reader, writer):
    while await reader.readline() not in (b'\\r\\n', b''):
        pass
    writer.write(b'HTTP/1.0 200 OK\\r\\n\\r\\nhello')
    await writer.drain()
    writer.close()
    await writer.wait_closed()

async def get(port):
    reader, writer = await asyncio.open_connection('127.0.0.1', port)
    writer.write(b'GET / HTTP/1.0\\r\\n\\r\\n')
    await writer.drain()
    print(await reader.readline())
    print(await reader.read())
    writer.close()
    await writer.wait_closed()

async def main():
    async with await asyncio.start_server(answer, '127.0.0.1', PORT):
        await asyncio.wait_for(get(PORT), 5)

asyncio.run(main())
";

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let script = SCRIPT.replace("PORT", &listener.local_addr()?.port().to_string());
    let mut host = Network {
        listener,
        sockets: HashMap::new(),
        opened: 0,
        started: Instant::now(),
        output: Vec::new(),
    };
    let mut heap = [MaybeUninit::uninit(); 64 * 1024];
    // Coroutines that call other coroutines use more stack. A build with `AddressSanitizer` needs more
    // than the default for this script.
    let limits = Limits {
        stack: 256 * 1024,
        ..Limits::default()
    };
    let mut interpreter = Interpreter::new(&mut heap, limits)?;
    interpreter.run(&mut host, |python| {
        assert!(python.execute(&script).is_ok());
    });
    // The script can leave sockets open. Close them.
    host.sockets.clear();
    assert_eq!(host.output, b"b'HTTP/1.0 200 OK\\r\\n'\nb'\\r\\nhello'\n");
    Ok(())
}
```

## 3. Use the streams

- `await asyncio.open_connection(host, port)` gives `(reader, writer)`. Both are the same stream.
- `await asyncio.start_server(callback, host, port)` runs `callback(reader, writer)` as a task for each connection. Its
  result has `close`, `wait_closed` and `async with`.
- `await reader.read(n)`, `readline`, `readexactly` and `readinto` wait for data.
- `writer.write(data)` sends what the socket takes at once. `await writer.drain()` sends the rest.
- `writer.close()` then `await writer.wait_closed()` closes the connection. Data that `drain` did not send is lost.

A task that waits for a socket tries again after 1 ms, then after a longer time, at most 16 ms. It thus sees new data up
to 16 ms late. Use `asyncio.wait_for` for a time limit.

For all differences from CPython, see [the language page](../reference/language.md#the-streams-of-asyncio).

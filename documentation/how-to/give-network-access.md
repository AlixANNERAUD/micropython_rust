# How to give a script network access

A script can send and receive data with the module `socket`. Your program owns the network stack: it decides which
connections a script can make. The crate has no network code and depends on no network library.

Two rules apply to each script:

- A script must close its sockets. Use `with socket.socket() as connection:`.
- A socket belongs to one call of `Interpreter::run`. In the next call, a script cannot use it: each operation raises
  `OSError`.

## 1. Turn on the feature

```sh
cargo add micropython --features socket
```

## 2. Give the network to the interpreter

Implement the trait `Sockets`, and give it in `Host::sockets`. `open` gives a number for a new socket. The other
functions receive this number. A TCP client needs `open`, `connect`, `send`, `receive` and `close`. The other functions
of the trait have a default, which raises `OSError`: see [servers and UDP](#servers-and-udp).

This program permits one address, a server on the same machine that answers one request. It uses `std::net`:

```rust
use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::mem::MaybeUninit;
use std::net::{TcpListener, TcpStream};
use std::time::{Duration, Instant};

use micropython::{ErrorNumber, Host, Interpreter, Limits, SocketKind, SocketNumber, Sockets};

struct Network {
    /// The only port of `127.0.0.1` that a script can connect to.
    port: u16,
    /// `None`: the socket is not connected yet.
    sockets: HashMap<u32, Option<TcpStream>>,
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

    // The timeout of a socket needs a clock.
    fn monotonic(&mut self) -> u64 {
        self.started.elapsed().as_micros() as u64
    }
}

/// The number of an error. On Linux, it is the number that a script expects.
fn number(error: io::Error) -> ErrorNumber {
    match error.kind() {
        // The end of the short time below, or a signal. The interpreter calls `poll`, then the function
        // again. `TimedOut` is not here: it is the error of a host that does not answer.
        io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted => ErrorNumber::NOT_READY,
        _ => error.raw_os_error().map_or(ErrorNumber::INPUT_OUTPUT, ErrorNumber),
    }
}

impl Network {
    fn stream(&mut self, socket: SocketNumber) -> Result<&mut TcpStream, ErrorNumber> {
        let stream = self.sockets.get_mut(&socket.0).and_then(Option::as_mut);
        // 107 is `ENOTCONN`.
        stream.ok_or(ErrorNumber(107))
    }
}

impl Sockets for Network {
    fn open(&mut self, kind: SocketKind) -> Result<SocketNumber, ErrorNumber> {
        if kind != SocketKind::Stream {
            return Err(ErrorNumber::NOT_SUPPORTED);
        }
        self.opened += 1;
        self.sockets.insert(self.opened, None);
        Ok(SocketNumber(self.opened))
    }

    fn connect(&mut self, socket: SocketNumber, host: &str, port: u16) -> Result<(), ErrorNumber> {
        // A script chooses the host and the port. 13 is `EACCES`.
        if host != "127.0.0.1" || port != self.port {
            return Err(ErrorNumber(13));
        }
        let stream = TcpStream::connect((host, port)).map_err(number)?;
        // Wait for a short time only, so that the interpreter can call `poll`.
        let short = Some(Duration::from_millis(10));
        stream.set_read_timeout(short).map_err(number)?;
        stream.set_write_timeout(short).map_err(number)?;
        self.sockets.insert(socket.0, Some(stream));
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
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // The server.
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    let server = std::thread::spawn(move || -> io::Result<()> {
        let (mut stream, _) = listener.accept()?;
        let mut request = [0; 18];
        stream.read_exact(&mut request)?;
        stream.write_all(b"HTTP/1.0 200 OK\r\n\r\nhello")
    });

    let mut heap = [MaybeUninit::uninit(); 64 * 1024];
    let mut interpreter = Interpreter::new(&mut heap, Limits::default())?;
    let mut host = Network {
        port,
        sockets: HashMap::new(),
        opened: 0,
        started: Instant::now(),
        output: Vec::new(),
    };
    let script = format!(
        "import socket
with socket.socket() as connection:
    connection.settimeout(5)
    connection.connect(('127.0.0.1', {port}))
    connection.sendall(b'GET / HTTP/1.0\\r\\n\\r\\n')
    print(connection.readline())
    print(connection.read())"
    );
    interpreter.run(&mut host, |python| {
        assert!(python.execute(&script).is_ok());
    });
    // The script can leave sockets open. Close them.
    host.sockets.clear();
    server.join().expect("the server does not panic")?;
    assert_eq!(host.output, b"b'HTTP/1.0 200 OK\\r\\n'\nb'\\r\\nhello'\n");
    Ok(())
}
```

## 3. Check the addresses

A script chooses each host and each port. The host is the text of the script: the interpreter does not resolve it and
does not check it. If you do not trust the script, permit only the addresses that it needs. Check the address again after
your program resolves a name: a name can give an address of your own machine or of your local network.

The crate has no TLS, and there is no module `ssl`. Your program can make an encrypted connection in `connect`, for
example for port 443.

## Servers and UDP

To let a script accept connections or use UDP, also implement these functions:

| Script | Function |
| --- | --- |
| `bind(address)` | `bind`. An empty host means all addresses of the machine |
| `listen(backlog)` | `listen`. Without an argument, `backlog` is 128 |
| `accept()` | `accept`. Give a new number and the address of the other side |
| `sendto(data, address)` | `send_to`. Send `data` as one datagram |
| `recvfrom(size)` | `receive_from`. Give one datagram and the address of its sender |

`open` receives `SocketKind::Datagram` for `socket.SOCK_DGRAM`. Such a socket also uses `connect`, `send` and `receive`.
`receive` then gives one datagram without its sender. Many scripts, for example a client for the time of the network,
call `sendto` and then `recv`, with no `bind`. Your `send_to` must thus give a free port to a socket that has none.

A script that listens makes your machine reachable. Check the host and the port of `bind`, as for `connect`.

`std::net::TcpListener::bind` also listens. A program that uses it can keep the address in `bind`, and make the
listener in `listen`. Call `set_nonblocking(true)`, so that `accept` gives `NOT_READY` while there is no connection.

## If an operation would wait

Give `ErrorNumber::NOT_READY`. The interpreter then calls `Host::poll`, and calls the function again with the same
arguments. A script that waits for data thus does not prevent [a stop](stop-a-script.md).

The program above waits for 10 ms in `receive` and in `send`. A program for
[the streams of `asyncio`](use-connections-in-tasks.md) must not wait: give `NOT_READY` at once, or all tasks stop for
this time.

`std` has no `connect` that does not block. In the program above, a stop or a timeout thus waits for the end of
`connect`. A network stack that can start a connection gives `NOT_READY` until the connection is there.

The interpreter does not repeat a call after an interrupt, a stop or the timeout of the script, or for a socket that does
not block. The next call can then have other arguments. After such a `connect`, the connection continues: `send` and
`receive` must give `NOT_READY` until it is there, and its error if it fails. A `send` with empty data asks if the
connection is there. An interrupt and a timeout have no such
effect on `close`.

## Close what stays open

A script can leave sockets open, also after an exception. No collection of garbage closes a socket. When
`Interpreter::run` returns, close all sockets that are still open.

## Result

- `socket.socket`, `socket.getaddrinfo`, `connect`, `bind`, `listen`, `accept`, `send`, `sendall`, `sendto`, `recv`,
  `recv_into`, `recvfrom`, `settimeout`, `setblocking`, `makefile`, `close` and `with` work.
- A socket is also a stream: `read`, `readinto`, `readline` and `write` work.
- An error of your functions raises `OSError` with its number.
- See [the differences from CPython](../reference/language.md#behaviour-that-differs).

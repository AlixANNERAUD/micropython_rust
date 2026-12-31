//! The module `socket` of a script, with a network in memory.

use std::net::SocketAddr;

use micropython::*;

use crate::common::{LIMITS, heap, lock};

/// `ETIMEDOUT` and `EINPROGRESS`.
const TIMED_OUT: i32 = 110;
const IN_PROGRESS: i32 = 115;

pub(crate) struct Network {
    pub(crate) output: Vec<u8>,
    /// Each call: the operation, the number of the socket and the other arguments.
    pub(crate) calls: Vec<String>,
    /// The number of sockets that `open` made. Each one gets another number.
    pub(crate) opened: u32,
    pub(crate) open: Vec<SocketNumber>,
    /// The bytes that `receive` gives, then 0.
    pub(crate) incoming: Vec<u8>,
    pub(crate) sent: Vec<u8>,
    /// `send` and `receive` move at most this number of bytes.
    pub(crate) block: usize,
    /// The operation that gives `NOT_READY`, and how many times each call gives it first.
    pub(crate) not_ready: (&'static str, usize),
    pub(crate) waited: usize,
    /// The operation that fails, and its error.
    pub(crate) failure: Option<(&'static str, ErrorNumber)>,
    /// `send` and `receive` give this number of bytes.
    pub(crate) count: Option<usize>,
    /// What `poll` gives while a call waits.
    pub(crate) control: Control,
    /// The microseconds that each call of `poll` adds to the clock.
    pub(crate) tick: u64,
    pub(crate) clock: u64,
    /// The address that `accept` and `receive_from` give.
    pub(crate) peer: SocketAddr,
    /// `send` adds its data to `incoming`, and `receive` waits while there is none.
    pub(crate) echo: bool,
    /// The number of connections that `accept` gives. It then waits.
    pub(crate) accepts: usize,
    /// The argument of each call of `sleep`.
    pub(crate) slept: Vec<u32>,
}

impl Default for Network {
    fn default() -> Self {
        Self {
            output: Vec::new(),
            calls: Vec::new(),
            opened: 0,
            open: Vec::new(),
            incoming: Vec::new(),
            sent: Vec::new(),
            block: usize::MAX,
            not_ready: ("", 0),
            waited: 0,
            failure: None,
            count: None,
            control: Control::Continue,
            tick: 1000,
            clock: 0,
            peer: SocketAddr::from(([192, 0, 2, 1], 5000)),
            echo: false,
            accepts: usize::MAX,
            slept: Vec::new(),
        }
    }
}

impl Network {
    pub(crate) fn receiving(data: &[u8]) -> Self {
        Self {
            incoming: data.to_vec(),
            ..Self::default()
        }
    }

    pub(crate) fn waiting(operation: &'static str, count: usize) -> Self {
        Self {
            not_ready: (operation, count),
            ..Self::default()
        }
    }

    fn call(
        &mut self,
        operation: &'static str,
        socket: SocketNumber,
        arguments: &str,
    ) -> Result<(), ErrorNumber> {
        assert!(
            self.open.contains(&socket),
            "{operation} of a closed socket"
        );
        self.calls
            .push(format!("{operation} {}{arguments}", socket.0));
        if self.not_ready.0 == operation && self.waited < self.not_ready.1 {
            self.waited += 1;
            return Err(ErrorNumber::NOT_READY);
        }
        self.waited = 0;
        match self.failure {
            Some((failing, error)) if failing == operation => Err(error),
            _ => Ok(()),
        }
    }

    /// The operations of the calls, without their arguments.
    pub(crate) fn operations(&self) -> Vec<&str> {
        let calls = self.calls.iter();
        calls.filter_map(|call| call.split(' ').next()).collect()
    }
}

impl Host for Network {
    fn write(&mut self, text: &[u8]) {
        self.output.extend_from_slice(text);
    }
    fn sockets(&mut self) -> Option<&mut dyn Sockets> {
        Some(self)
    }
    fn monotonic(&mut self) -> u64 {
        self.clock
    }
    fn sleep(&mut self, microseconds: u32) {
        self.slept.push(microseconds);
        if self.tick != 0 {
            self.clock += u64::from(microseconds);
        }
    }
    fn poll(&mut self) -> Control {
        self.clock += self.tick;
        if self.waited == 0 {
            return Control::Continue;
        }
        if self.control == Control::Interrupt {
            // Only once: the script then continues.
            self.not_ready = ("", 0);
            self.waited = 0;
        }
        self.control
    }
}

impl Sockets for Network {
    fn open(&mut self, kind: SocketKind) -> Result<SocketNumber, ErrorNumber> {
        let socket = SocketNumber(u32::MAX - self.opened);
        self.open.push(socket);
        let result = self.call("open", socket, &format!(" {kind:?}"));
        if result.is_err() {
            self.open.pop();
        } else {
            self.opened += 1;
        }
        result.map(|()| socket)
    }
    fn connect(&mut self, socket: SocketNumber, host: &str, port: u16) -> Result<(), ErrorNumber> {
        self.call("connect", socket, &format!(" {host} {port}"))
    }
    fn send(&mut self, socket: SocketNumber, data: &[u8]) -> Result<usize, ErrorNumber> {
        self.call("send", socket, "")?;
        let count = data.len().min(self.block);
        self.sent.extend_from_slice(&data[..count]);
        if self.echo {
            self.incoming.extend_from_slice(&data[..count]);
        }
        Ok(self.count.unwrap_or(count))
    }
    fn receive(&mut self, socket: SocketNumber, buffer: &mut [u8]) -> Result<usize, ErrorNumber> {
        self.call("receive", socket, "")?;
        if self.echo && self.incoming.is_empty() && !buffer.is_empty() {
            return Err(ErrorNumber::NOT_READY);
        }
        let count = buffer.len().min(self.block).min(self.incoming.len());
        buffer[..count].copy_from_slice(&self.incoming[..count]);
        self.incoming.drain(..count);
        Ok(self.count.unwrap_or(count))
    }
    fn close(&mut self, socket: SocketNumber) -> Result<(), ErrorNumber> {
        let result = self.call("close", socket, "");
        if result != Err(ErrorNumber::NOT_READY) {
            self.open.retain(|open| *open != socket);
        }
        result
    }
    fn bind(&mut self, socket: SocketNumber, host: &str, port: u16) -> Result<(), ErrorNumber> {
        self.call("bind", socket, &format!(" {host} {port}"))
    }
    fn listen(&mut self, socket: SocketNumber, backlog: u32) -> Result<(), ErrorNumber> {
        self.call("listen", socket, &format!(" {backlog}"))
    }
    fn accept(&mut self, socket: SocketNumber) -> Result<(SocketNumber, SocketAddr), ErrorNumber> {
        self.call("accept", socket, "")?;
        self.accepts = self.accepts.checked_sub(1).ok_or(ErrorNumber::NOT_READY)?;
        let new = SocketNumber(u32::MAX - self.opened);
        self.opened += 1;
        self.open.push(new);
        Ok((new, self.peer))
    }
    fn send_to(
        &mut self,
        socket: SocketNumber,
        data: &[u8],
        host: &str,
        port: u16,
    ) -> Result<usize, ErrorNumber> {
        self.call("send_to", socket, &format!(" {host} {port}"))?;
        self.sent.extend_from_slice(data);
        Ok(self.count.unwrap_or(data.len()))
    }
    fn receive_from(
        &mut self,
        socket: SocketNumber,
        buffer: &mut [u8],
    ) -> Result<(usize, SocketAddr), ErrorNumber> {
        self.call("receive_from", socket, "")?;
        let count = buffer.len().min(self.block).min(self.incoming.len());
        buffer[..count].copy_from_slice(&self.incoming[..count]);
        self.incoming.drain(..count);
        Ok((self.count.unwrap_or(count), self.peer))
    }
}

pub(crate) fn execute(python: Python<'_>, script: &str) -> Result<(), String> {
    python.execute(script).map_err(|error| error.to_string())
}

/// Run a script after `import socket`, with a new interpreter.
pub(crate) fn run(network: &mut impl Host, script: &str) -> Result<(), String> {
    let _lock = lock();
    let mut heap = heap(64 * 1024);
    let mut interpreter = Interpreter::new(&mut heap, LIMITS).unwrap();
    let script = format!("import socket\n{script}");
    interpreter.run(network, |python| execute(python, &script))
}

pub(crate) fn output(network: &mut Network, script: &str) -> String {
    if let Err(error) = run(network, script) {
        panic!("{error}\n{}", String::from_utf8_lossy(&network.output));
    }
    String::from_utf8(network.output.clone()).unwrap()
}

/// Define `error`, which calls a function and gives the number of its `OSError`, or the name of
/// another exception.
pub(crate) const ERROR: &str = "
def error(function, *arguments):
    try:
        function(*arguments)
    except OSError as exception:
        return exception.errno
    except Exception as exception:
        return repr(exception).split('(')[0]
";

/// Connect the socket `s`.
pub(crate) const CONNECTED: &str = "
s = socket.socket()
s.connect(('example.com', 80))
";

pub(crate) fn connected(script: &str) -> String {
    format!("{ERROR}{CONNECTED}{script}")
}

#[test]
fn client() {
    let mut network = Network::receiving(b"HTTP/1.0 200 OK\r\n");
    network.block = 4;
    let script = "
s = socket.socket(socket.AF_INET6, socket.SOCK_STREAM, 0)
s.connect(['example.com', 80])
print(s.send(b'GET /'), s.sendall(' HTTP/1.0\\r\\n'), s.send(b''))
print(s.recv(100), s.recv(0), s.recv(2))
s.close()
s.close()
socket.socket(socket.AF_INET, socket.SOCK_DGRAM).close()
";
    assert_eq!(
        output(&mut network, script),
        "4 None 0\nb'HTTP' b'' b'/1'\n"
    );
    assert_eq!(network.sent, b"GET  HTTP/1.0\r\n");
    assert_eq!(network.calls[0], "open 4294967295 Stream");
    assert_eq!(network.calls[1], "connect 4294967295 example.com 80");
    assert!(network.open.is_empty());
    assert_eq!(network.operations().last(), Some(&"close"));
}

/// A program that gives no network.
#[test]
fn host_without_a_network() {
    struct Alone(Vec<u8>);
    impl Host for Alone {
        fn write(&mut self, text: &[u8]) {
            self.0.extend_from_slice(text);
        }
    }
    let mut host = Alone(Vec::new());
    run(&mut host, &format!("{ERROR}print(error(socket.socket))")).unwrap();
    assert_eq!(host.0, b"95\n");
}

/// The methods of a stream, as in common scripts of MicroPython.
#[test]
fn stream() {
    let mut network = Network::receiving(b"first\nsecond\nrest of the data");
    network.block = 3;
    let script = "
with socket.socket() as s:
    s.connect(('example.com', 80))
    f = s.makefile('rwb', 0)
    print(f is s, f.write(b'request'), f.write(b'abc', 2))
    print(f.readline(), f.readline(-1), f.readline(None), f.read(2))
    print(f.read(3), f.readline(2), s.read(), s.read(), s.read(None))
";
    assert_eq!(
        output(&mut network, script),
        "True 7 2\nb'first\\n' b'second\\n' b'rest of the data' b''\nb'' b'' b'' b'' b''\n"
    );
    assert_eq!(network.sent, b"requestab");
    assert!(network.open.is_empty());
}

/// The interpreter calls `poll`, then the function again with the same arguments.
#[test]
fn operations_that_are_not_ready() {
    for operation in ["open", "connect", "send", "receive", "close"] {
        let mut network = Network::receiving(b"data");
        network.not_ready = (operation, 3);
        let script = "
s = socket.socket()
s.connect(('a', 1))
print(s.send(b'request'), s.recv(4))
s.close()
";
        assert_eq!(output(&mut network, script), "7 b'data'\n", "{operation}");
        let calls: Vec<_> = network
            .calls
            .iter()
            .filter(|call| call.starts_with(operation))
            .collect();
        assert_eq!(calls.len(), 4, "{operation}");
        assert!(calls.windows(2).all(|pair| pair[0] == pair[1]));
    }
}

#[test]
fn timeout() {
    for operation in ["connect", "send", "receive"] {
        let mut network = Network::waiting(operation, usize::MAX);
        let script = "
s = socket.socket()
s.settimeout(1)
print(error(s.connect, ('a', 1)), error(s.send, b'a'), error(s.recv, 1))
";
        let text = output(&mut network, &format!("{ERROR}{script}"));
        assert!(text.contains(&TIMED_OUT.to_string()), "{operation}: {text}");
        // One second is 1000 calls of `poll`, and each operation has its own time.
        assert!(
            (1_000_000..1_100_000).contains(&network.clock),
            "{}",
            network.clock
        );
    }
    // The stream methods raise the error too.
    for (operation, method) in [("send", "s.write, b'a'"), ("receive", "s.readline")] {
        let mut network = Network::waiting(operation, usize::MAX);
        let script = format!("s.settimeout(1)\nprint(error({method}))");
        assert_eq!(output(&mut network, &connected(&script)), "110\n");
    }
    // A host without a clock gives no timeout.
    let mut network = Network::waiting("receive", 5000);
    network.tick = 0;
    let script = "s.settimeout(1)\nprint(s.recv(1))";
    assert_eq!(output(&mut network, &connected(script)), "b''\n");
    // Without a timeout, the script waits.
    let mut network = Network::waiting("receive", 5000);
    let script = "s.settimeout(1)\ns.settimeout(None)\nprint(s.recv(1))";
    assert_eq!(output(&mut network, &connected(script)), "b''\n");
}

/// Without blocking, an operation that is not ready gives `EAGAIN`, `EINPROGRESS` or `None`.
#[test]
fn without_blocking() {
    for blocking in ["s.settimeout(0)", "s.setblocking(False)"] {
        for operation in ["connect", "send", "receive"] {
            let mut network = Network::waiting(operation, 1);
            let script = format!(
                "s = socket.socket()\n{blocking}\n\
                 print(error(s.connect, ('a', 1)), error(s.send, b'a'), error(s.recv, 1))"
            );
            let text = output(&mut network, &format!("{ERROR}{script}"));
            let expected = match operation {
                "connect" => format!("{IN_PROGRESS} None None\n"),
                "send" => "None 11 None\n".to_owned(),
                _ => "None None 11\n".to_owned(),
            };
            assert_eq!(text, expected);
        }
        let mut network = Network::waiting("send", 1);
        let script = format!("{blocking}\nprint(error(s.sendall, b'a'))");
        assert_eq!(output(&mut network, &connected(&script)), "11\n");
    }
    let mut network = Network::waiting("receive", 1);
    let script = "
s.setblocking(False)
print(s.read(), s.read(4), s.readline(), s.write(b'a'))
s.setblocking(True)
print(s.recv(1))
";
    // Each call gives `NOT_READY` once, then its result.
    let text = output(&mut network, &connected(script));
    // `read` gives `None`, `read(4)` the end of the data, `readline` gives `None`.
    assert_eq!(text, "None b'' None 1\nb''\n");
}

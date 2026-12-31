//! The module `socket` against scripts that try to misuse it, and against a host that waits or gives
//! wrong results.

use micropython::*;

use crate::common::{LIMITS, heap, lock};
use crate::sockets::{CONNECTED, ERROR, Network, connected, execute, output, run};

#[test]
fn sizes() {
    let mut network = Network::default();
    let script = "
print(error(s.recv, -1), error(s.recv, 100000000), error(s.recv, None), error(s.recv, 'a'))
print(error(s.send, 5), error(s.send, [1]), error(s.sendall, None), error(s.write, 1))
";
    assert_eq!(
        output(&mut network, &connected(script)),
        "ValueError MemoryError TypeError TypeError\nTypeError TypeError TypeError TypeError\n"
    );
    // No operation reached the host.
    assert_eq!(network.operations(), ["open", "connect"]);
}

/// A result of the host that is not possible.
#[test]
fn wrong_results() {
    let script = "
print(error(s.recv, 4), error(s.send, b'abcd'), error(s.sendall, b'abcd'))
print(error(s.read, 4), error(s.readline), error(s.write, b'abcd'))
";
    for count in [5, usize::MAX, u32::MAX as usize] {
        let mut network = Network::receiving(b"abcdefgh");
        network.count = Some(count);
        assert_eq!(output(&mut network, &connected(script)), "5 5 5\n5 5 5\n");
    }
    // `send` that moves nothing would repeat forever.
    let mut network = Network {
        count: Some(0),
        ..Network::default()
    };
    let script = "print(error(s.send, b'a'), error(s.sendall, b'a'), error(s.write, b'a'))";
    assert_eq!(output(&mut network, &connected(script)), "5 5 5\n");
}

#[test]
fn address() {
    let mut network = Network::default();
    let script = "
s = socket.socket()
def connect(address):
    return error(s.connect, address)
print(connect(None), connect('a:1'), connect(('a',)), connect(('a', 1, 2)), connect({'a': 1}))
print(connect((1, 1)), connect(('a', '1')), connect(('a', None)))
print(connect(('a', -1)), connect(('a', 65536)), connect(('a', 1 << 29)))
print(connect((b'\\xff', 1)), connect(('\\ud800', 1)))
class Pair(tuple):
    pass
class Sequence:
    def __len__(self):
        return 2
    def __getitem__(self, index):
        return ('a', 1)[index]
    def __iter__(self):
        return iter(('a', 1))
print(connect(Pair(('a', 1))), connect(Sequence()))
connect(('', 0))
connect((b'b', 65535))
";
    assert_eq!(
        output(&mut network, &format!("{ERROR}{script}")),
        "TypeError TypeError ValueError ValueError TypeError\n\
         TypeError TypeError TypeError\n\
         OverflowError OverflowError OverflowError\n\
         22 22\n\
         TypeError TypeError\n"
    );
    assert_eq!(
        network.calls[1..],
        ["connect 4294967295  0", "connect 4294967295 b 65535"]
    );
}

/// The conversion of the port runs a script, which changes the list and closes the socket.
#[cfg(feature = "extended-methods")]
#[test]
fn port_that_runs_a_script() {
    let mut network = Network::default();
    let script = "
s = socket.socket()
address = [''.join(['host', 'name']), None]
class Port:
    def __int__(self):
        address.clear()
        # Enough to cause a collection of the small heap.
        for i in range(2000):
            x = 'other' + str(i)
        return 80
address[1] = Port()
s.connect(address)
class Close:
    def __int__(self):
        s.close()
        return 80
print(error(s.connect, ('a', Close())))
";
    let text = output(&mut network, &format!("{ERROR}{script}"));
    assert_eq!(text, "9\n");
    assert_eq!(network.calls[1], "connect 4294967295 hostname 80");
    assert_eq!(network.operations(), ["open", "connect", "close"]);
}

/// The script of the next tests. It does each operation, and `finally` closes the socket.
const EACH_OPERATION: &str = "
s = None
try:
    s = socket.socket()
    s.connect(('a', 1))
    s.send(b'request')
    s.recv(1)
    s.read(1)
    s.close()
finally:
    print('finally')
";

#[test]
fn stop_while_an_operation_waits() {
    for operation in ["open", "connect", "send", "receive", "close"] {
        let mut network = Network::waiting(operation, usize::MAX);
        network.control = Control::Stop;
        let error = run(&mut network, EACH_OPERATION).unwrap_err();
        assert_eq!(error, Error::Abort.to_string(), "{operation}");
        // A stop does not run `finally`, and the interpreter does not repeat the call.
        let last = network.operations();
        assert_eq!(last.last(), Some(&operation));
        assert_eq!(last.iter().filter(|name| **name == operation).count(), 1);
        assert!(network.output.is_empty());
    }
}

/// A network that is always ready, and a `poll` that stops the script after 10 bytes.
struct AlwaysReady(Network);

impl Host for AlwaysReady {
    fn write(&mut self, text: &[u8]) {
        self.0.write(text);
    }
    fn sockets(&mut self) -> Option<&mut dyn Sockets> {
        self.0.sockets()
    }
    fn poll(&mut self) -> Control {
        if self.0.sent.len() < 10 {
            Control::Continue
        } else {
            Control::Stop
        }
    }
}

#[test]
fn stop_while_no_operation_waits() {
    let mut host = AlwaysReady(Network::default());
    host.0.block = 1;
    let error = run(&mut host, &connected("s.sendall(b'a' * 1000)")).unwrap_err();
    assert_eq!(error, Error::Abort.to_string());
    assert_eq!(host.0.sent.len(), 10);
}

#[test]
fn interrupt_while_an_operation_waits() {
    for operation in ["open", "connect", "send", "receive", "close"] {
        let mut network = Network::waiting(operation, 3);
        network.control = Control::Interrupt;
        let error = run(&mut network, EACH_OPERATION).unwrap_err();
        assert!(error.starts_with("KeyboardInterrupt"), "{error}");
        assert_eq!(network.output, b"finally\n", "{operation}");
        let calls = network.operations();
        let count = calls.iter().filter(|name| **name == operation).count();
        // Only `close` is repeated: the interrupt waits for it.
        assert_eq!(count, if operation == "close" { 2 } else { 1 });
    }
}

#[test]
fn wrong_timeout() {
    let mut network = Network::default();
    let script = "
print(error(s.settimeout, -1), error(s.settimeout, 'a'), error(s.settimeout, 1000000000))
";
    assert_eq!(
        output(&mut network, &connected(script)),
        "ValueError TypeError ValueError\n"
    );
}

#[test]
fn closed_socket() {
    let mut network = Network::default();
    let script = "
s.close()
s.close()
print(error(s.connect, ('a', 1)), error(s.send, b'a'), error(s.sendall, b'a'), error(s.recv, 1))
print(error(s.read), error(s.read, 1), error(s.readline), error(s.write, b'a'))
s.settimeout(1)
s.setblocking(False)
print(error(s.recv, 1))
with s:
    pass
";
    assert_eq!(
        output(&mut network, &connected(script)),
        "9 9 9 9\n9 9 9 9\n9\n"
    );
    assert_eq!(network.operations(), ["open", "connect", "close"]);
}

/// A socket belongs to one call of `run`. After it, the host can give its number to another one.
#[test]
fn socket_of_an_earlier_run() {
    let _lock = lock();
    let mut heap = heap(64 * 1024);
    let mut interpreter = Interpreter::new(&mut heap, LIMITS).unwrap();
    let mut first = Network::default();
    let script = format!("import socket\n{ERROR}{CONNECTED}");
    interpreter
        .run(&mut first, |python| execute(python, &script))
        .unwrap();
    let mut second = Network::default();
    let script = "
new = socket.socket()
print(error(s.connect, ('a', 1)), error(s.send, b'a'), error(s.recv, 1), error(s.read))
print(error(s.readline), error(s.write, b'a'), error(s.close))
new.close()
";
    for network in [&mut second, &mut first] {
        interpreter
            .run(network, |python| execute(python, script))
            .unwrap();
        assert_eq!(network.output, b"9 9 9 9\n9 9 9\n");
    }
    assert_eq!(second.operations(), ["open", "close"]);
}

/// The object comes before the socket of the host, so a full heap loses no socket.
#[test]
fn full_heap() {
    let mut network = Network::default();
    let script = "
sockets = [None] * 4000
count = 0
try:
    while True:
        sockets[count] = socket.socket()
        count += 1
except MemoryError:
    sockets = None
    print(count)
";
    let count: u32 = output(&mut network, script).trim().parse().unwrap();
    assert_eq!(network.opened, count);
}

/// The type of a socket gives no way to call a method with another object.
#[test]
fn type_of_a_socket() {
    let mut network = Network::default();
    let script = "
kind = type(s)
def subclass():
    class Socket(kind):
        pass
print(error(subclass), error(kind), error(kind.recv, 1, 1), error(kind.read, 1))
print(error(kind.close, b''), error(kind.__exit__, 1, 2, 3, 4), error(kind.settimeout, [], 1))
print(error(kind.connect, socket, ('a', 1)), error(kind.makefile, 1), hasattr(kind, '__dict__'))
class Other:
    recv = kind.recv
    write = kind.write
print(error(Other().recv, 1), error(Other().write, b'a'), error(kind.recv, s, 0))
";
    assert_eq!(
        output(&mut network, &connected(script)),
        "TypeError TypeError TypeError TypeError\n\
         TypeError TypeError TypeError\n\
         TypeError TypeError False\n\
         TypeError TypeError None\n"
    );
}

#[cfg(feature = "json")]
#[test]
fn json_on_a_socket() {
    let mut network = Network::receiving(b"{\"a\": [1, 2]}");
    let script = "
import json
json.dump([3, 4], s)
print(json.load(s))
";
    assert_eq!(output(&mut network, &connected(script)), "{'a': [1, 2]}\n");
    assert_eq!(network.sent, b"[3, 4]");
}

#[test]
fn host_without_a_network() {
    struct Alone(Vec<u8>);
    impl Host for Alone {
        fn write(&mut self, text: &[u8]) {
            self.0.extend_from_slice(text);
        }
    }
    let _lock = lock();
    let mut heap = heap(64 * 1024);
    let mut interpreter = Interpreter::new(&mut heap, LIMITS).unwrap();
    let mut host = Alone(Vec::new());
    let script = format!("import socket\n{ERROR}print(error(socket.socket))");
    interpreter
        .run(&mut host, |python| execute(python, &script))
        .unwrap();
    assert_eq!(host.0, b"95\n");
}

/// `recv_into` and `readinto` write into a buffer of the script.
#[cfg(feature = "extended-language")]
#[test]
fn buffers() {
    let mut network = Network::receiving(b"0123456789abcdef");
    let script = "
buffer = bytearray(4)
print(s.recv_into(buffer), buffer)
print(s.recv_into(buffer, 0), buffer)
print(s.recv_into(buffer, 2), buffer)
print(s.readinto(buffer, 3), buffer)
print(error(s.recv_into, buffer, 5), error(s.recv_into, buffer, -1))
print(error(s.recv_into, b'1234'), error(s.recv_into, 'text'), error(s.recv_into, 4))
print(s.recv_into(bytearray()), s.send(bytearray()), s.send(bytearray(b'xy')))
# The limit can run a script, so the socket reads the buffer after it.
class Limit:
    def __init__(self, size):
        self.size = size
    def __int__(self):
        buffer.extend(bytes(2000))
        return self.size
buffer = bytearray(1)
print(error(s.recv_into, buffer, Limit(3000)), s.recv_into(buffer, Limit(2)), bytes(buffer[:2]))
";
    let mut connected = connected(script);
    if !cfg!(feature = "extended-methods") {
        // Only this feature gives a class the conversion to a number.
        connected.truncate(connected.find("# The limit").unwrap());
    }
    let mut expected = "4 bytearray(b'0123')\n\
         4 bytearray(b'4567')\n\
         2 bytearray(b'8967')\n\
         3 bytearray(b'abc7')\n\
         ValueError ValueError\n\
         TypeError TypeError TypeError\n\
         0 0 2\n"
        .to_owned();
    if cfg!(feature = "extended-methods") {
        expected.push_str("ValueError 2 b'de'\n");
    }
    assert_eq!(output(&mut network, &connected), expected);
}

/// Gives a part of the data, then `NOT_READY`.
#[test]
fn part_of_the_data_without_blocking() {
    struct Part {
        network: Network,
        ready: bool,
    }
    impl Host for Part {
        fn write(&mut self, text: &[u8]) {
            self.network.write(text);
        }
        fn sockets(&mut self) -> Option<&mut dyn Sockets> {
            Some(self)
        }
    }
    impl Part {
        /// Each second call of `send` and `receive` is not ready.
        fn turn(&mut self) -> Result<(), ErrorNumber> {
            self.ready = !self.ready;
            self.ready.then_some(()).ok_or(ErrorNumber::NOT_READY)
        }
    }
    impl Sockets for Part {
        fn open(&mut self, kind: SocketKind) -> Result<SocketNumber, ErrorNumber> {
            self.network.open(kind)
        }
        fn connect(&mut self, _: SocketNumber, _: &str, _: u16) -> Result<(), ErrorNumber> {
            Ok(())
        }
        fn send(&mut self, socket: SocketNumber, data: &[u8]) -> Result<usize, ErrorNumber> {
            self.turn()?;
            self.network.send(socket, data)
        }
        fn receive(
            &mut self,
            socket: SocketNumber,
            buffer: &mut [u8],
        ) -> Result<usize, ErrorNumber> {
            self.turn()?;
            self.network.receive(socket, buffer)
        }
        fn close(&mut self, socket: SocketNumber) -> Result<(), ErrorNumber> {
            self.network.close(socket)
        }
    }
    let mut host = Part {
        network: Network::receiving(b"abcdefgh"),
        ready: false,
    };
    host.network.block = 2;
    let script = "
import socket
s = socket.socket()
s.settimeout(0)
print(s.read(), s.read(5), s.readline(), s.write(b'123456'))
";
    let _lock = lock();
    let mut heap = heap(64 * 1024);
    let mut interpreter = Interpreter::new(&mut heap, LIMITS).unwrap();
    let result = interpreter.run(&mut host, |python| execute(python, script));
    assert_eq!(
        result,
        Ok(()),
        "{}",
        String::from_utf8_lossy(&host.network.output)
    );
    assert_eq!(host.network.output, b"b'ab' b'cd' b'e' 2\n");
}

#[test]
fn errors_of_the_host() {
    for operation in ["connect", "send", "receive", "close"] {
        let mut network = Network {
            failure: Some((operation, ErrorNumber(111))),
            ..Network::default()
        };
        let script = "
s = socket.socket()
print(error(s.connect, ('a', 1)), error(s.send, b'a'), error(s.recv, 1), error(s.close))
print(error(s.send, b'a'))
";
        let text = output(&mut network, &format!("{ERROR}{script}"));
        assert_eq!(text.matches("111").count(), 1, "{operation}: {text}");
        // `close` closes the socket also after an error.
        assert!(text.ends_with("\n9\n"), "{operation}: {text}");
    }
    let mut network = Network {
        failure: Some(("open", ErrorNumber(24))),
        ..Network::default()
    };
    let script = "print(error(socket.socket))";
    assert_eq!(output(&mut network, &format!("{ERROR}{script}")), "24\n");
}

#[cfg(feature = "float")]
#[test]
fn timeout_with_a_fraction() {
    for (value, microseconds) in [("0.5", 500_000), ("1e-9", 1)] {
        let mut network = Network::waiting("receive", usize::MAX);
        network.tick = 1;
        let script = format!("s.settimeout({value})\nprint(error(s.recv, 1))");
        assert_eq!(output(&mut network, &connected(&script)), "110\n");
        assert!((microseconds..microseconds + 20).contains(&network.clock));
    }
    let script = "print(error(s.settimeout, float('nan')), error(s.settimeout, float('inf')))";
    assert_eq!(
        output(&mut Network::default(), &connected(script)),
        "ValueError ValueError\n"
    );
}

#[test]
fn kinds() {
    let mut network = Network::default();
    let script = "
s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
print(error(socket.socket, 1), error(socket.socket, 2, 3), error(socket.socket, 'a'))
print(socket.AF_INET, socket.AF_INET6, socket.SOCK_STREAM, socket.SOCK_DGRAM)
print(socket.SOL_SOCKET, socket.SO_REUSEADDR)
print(s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1))
print(error(s.setsockopt, 6, 2, 1), error(s.setsockopt, 1, 3, 1))
s.close()
";
    assert_eq!(
        output(&mut network, &format!("{ERROR}{script}")),
        "95 95 TypeError\n2 10 1 2\n1 2\nNone\n95 95\n"
    );
    assert_eq!(network.calls[0], "open 4294967295 Datagram");
}

#[test]
fn address_information() {
    let mut network = Network::default();
    let script = "
print(socket.getaddrinfo('example.com', 80))
print(socket.getaddrinfo('a', 1, 0, socket.SOCK_DGRAM))
information = socket.getaddrinfo('b', 2, 0, socket.SOCK_STREAM)[0]
s = socket.socket(information[0], information[1], information[2])
s.connect(information[-1])
";
    assert_eq!(
        output(&mut network, script),
        "[(2, 1, 0, '', ('example.com', 80))]\n[(2, 2, 0, '', ('a', 1))]\n"
    );
    assert_eq!(network.calls[1], "connect 4294967295 b 2");
}

#[test]
fn stream_reads_a_size() {
    let mut network = Network::receiving(b"0123456789");
    network.block = 3;
    let script = "
s = socket.socket()
print(s.read(5), s.readline(2), s.read(-1))
";
    assert_eq!(output(&mut network, script), "b'01234' b'56' b'789'\n");
}

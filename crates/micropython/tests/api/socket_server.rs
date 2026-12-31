//! The server and UDP operations of the module `socket`.

use std::net::{IpAddr, SocketAddr};

use micropython::*;

use crate::common::{LIMITS, heap, lock};
use crate::sockets::{ERROR, Network, execute, output, run};

/// The operations that only a server or UDP uses.
const OPERATIONS: [&str; 5] = ["bind", "listen", "accept", "send_to", "receive_from"];

/// A script that does each of them.
const EACH_OPERATION: &str = "
try:
    s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    s.bind(('', 1))
    s.listen()
    s.accept()
    s.sendto(b'request', ('a', 1))
    s.recvfrom(4)
finally:
    print('finally')
";

/// Define `error` and a socket `s`.
fn script(script: &str) -> String {
    format!("{ERROR}s = socket.socket()\n{script}")
}

#[test]
fn server() {
    let mut network = Network::receiving(b"hello");
    let script = "
with socket.socket() as s:
    s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    s.bind(('', 8000))
    s.listen()
    connection, address = s.accept()
    with connection:
        print(address, connection.recv(100))
        connection.sendall(b'world')
    s.listen(3)
    s.listen(-1)
";
    assert_eq!(
        output(&mut network, script),
        "('192.0.2.1', 5000) b'hello'\n"
    );
    let (listener, connection) = (u32::MAX, u32::MAX - 1);
    assert_eq!(
        network.calls,
        [
            format!("open {listener} Stream"),
            format!("bind {listener}  8000"),
            format!("listen {listener} 128"),
            format!("accept {listener}"),
            format!("receive {connection}"),
            format!("send {connection}"),
            format!("close {connection}"),
            format!("listen {listener} 3"),
            format!("listen {listener} 0"),
            format!("close {listener}"),
        ]
    );
    assert_eq!(network.sent, b"world");
}

#[test]
fn datagrams() {
    let mut network = Network::receiving(b"answer");
    network.block = 4;
    let script = "
s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
s.bind(['0.0.0.0', 53])
print(s.sendto(b'question', ('example.com', 53)), s.sendto(b'', ('a', 1)))
print(s.recvfrom(3))
print(s.recvfrom(100))
print(s.recvfrom(0))
";
    assert_eq!(
        output(&mut network, script),
        "8 0\n\
         (b'ans', ('192.0.2.1', 5000))\n\
         (b'wer', ('192.0.2.1', 5000))\n\
         (b'', ('192.0.2.1', 5000))\n"
    );
    assert_eq!(network.sent, b"question");
    assert_eq!(network.calls[2], "send_to 4294967295 example.com 53");
}

/// The host of an address that the interpreter makes is a `str` as each other one.
#[test]
fn addresses() {
    for peer in [
        "192.0.2.255:65535",
        "[ffff:ffff:ffff:ffff:ffff:ffff:ffff:ffff]:0",
        "[::ffff:255.255.255.255]:1",
        "[2001:db8::1]:80",
    ] {
        let peer: SocketAddr = peer.parse().unwrap();
        let mut network = Network {
            peer,
            ..Network::default()
        };
        let (ip, port) = (peer.ip().to_string(), peer.port());
        let script = format!(
            "connection, address = s.accept()
datagram = socket.socket(socket.AF_INET6, socket.SOCK_DGRAM)
host, port = datagram.recvfrom(4)[1]
# A new collection of the heap keeps the text.
for i in range(500):
    x = 'other' + str(i)
print(address, (host, port) == address, {{'{ip}': 1}}.get(host), len(host))
s.connect(address)"
        );
        assert_eq!(
            output(&mut network, &self::script(&script)),
            format!("('{ip}', {port}) True 1 {}\n", ip.len())
        );
        assert_eq!(
            network.calls.last(),
            Some(&format!("connect 4294967295 {ip} {port}"))
        );
    }
}

#[test]
fn wrong_arguments() {
    let mut network = Network::default();
    let script = "
print(error(s.bind, ('a', -1)), error(s.bind, 'a'), error(s.listen, 'a'), error(s.accept, 1))
print(error(s.sendto, 1, ('a', 1)), error(s.sendto, b'a', None), error(s.sendto, b'a', ('a', 65536)))
print(error(s.sendto, b'a', 0, ('a', 1)), error(s.recvfrom, -1), error(s.recvfrom, 100000000))
";
    assert_eq!(
        output(&mut network, &self::script(script)),
        "OverflowError TypeError TypeError TypeError\n\
         TypeError TypeError OverflowError\n\
         TypeError ValueError MemoryError\n"
    );
    assert_eq!(network.operations(), ["open"]);
}

/// The conversion of the port runs a script, which changes the data and closes the socket.
#[cfg(all(feature = "extended-methods", feature = "extended-language"))]
#[test]
fn address_that_runs_a_script() {
    let mut network = Network::default();
    let script = "
data = bytearray(b'x')
class Grow:
    def __int__(self):
        data.extend(b'y' * 3000)
        return 1
print(s.sendto(data, ('a', Grow())))
class Close:
    def __int__(self):
        s.close()
        return 1
print(error(s.sendto, data, ('a', Close())), error(s.bind, ('a', Close())))
";
    assert_eq!(output(&mut network, &self::script(script)), "3001\n9 9\n");
    assert_eq!(network.sent.len(), 3001);
    assert_eq!(network.operations(), ["open", "send_to", "close"]);
}

/// The text of an address is that of Rust, which follows RFC 5952 as CPython does.
#[test]
fn text_of_an_address() {
    let _lock = lock();
    let mut heap = heap(64 * 1024);
    let mut interpreter = Interpreter::new(&mut heap, LIMITS).unwrap();
    let mut network = Network::default();
    interpreter
        .run(&mut network, |python| execute(python, "import socket"))
        .unwrap();
    let mut seed = 1_u64;
    for case in 0..3000 {
        // A pseudo-random address with many groups of zeros.
        let mut groups = [0_u16; 8];
        for group in &mut groups {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            *group = [0, 0, 1, 0xffff, (seed >> 16) as u16][(seed >> 61) as usize % 5];
        }
        if case % 3 == 0 {
            groups[..6].copy_from_slice(&[0, 0, 0, 0, 0, 0xffff]);
        }
        let ip = if case % 5 == 0 {
            IpAddr::from([groups[6] as u8, (groups[7] >> 8) as u8, 0, 255])
        } else {
            IpAddr::from(groups)
        };
        network.peer = SocketAddr::new(ip, 1);
        let script = format!("host = socket.socket().accept()[1][0]\nassert host == '{ip}', host");
        let result = interpreter.run(&mut network, |python| execute(python, &script));
        assert_eq!(result, Ok(()), "{ip}");
    }
}

/// A result of the host that is not possible.
#[test]
fn wrong_results() {
    let mut network = Network {
        count: Some(5),
        ..Network::default()
    };
    let script = "print(error(s.sendto, b'abcd', ('a', 1)), error(s.recvfrom, 4))";
    assert_eq!(output(&mut network, &self::script(script)), "5 5\n");
}

#[test]
fn closed_socket() {
    let mut network = Network::default();
    let script = "
s.close()
print(error(s.bind, ('a', 1)), error(s.listen), error(s.accept))
print(error(s.sendto, b'a', ('a', 1)), error(s.recvfrom, 1))
";
    assert_eq!(output(&mut network, &self::script(script)), "9 9 9\n9 9\n");
    assert_eq!(network.operations(), ["open", "close"]);
}

#[test]
fn errors_of_the_host() {
    for operation in OPERATIONS {
        let mut network = Network {
            failure: Some((operation, ErrorNumber(98))),
            ..Network::default()
        };
        let error = run(&mut network, EACH_OPERATION).unwrap_err();
        assert!(error.starts_with("OSError: 98"), "{operation}: {error}");
        assert_eq!(network.operations().last(), Some(&operation));
    }
}

#[test]
fn operations_that_are_not_ready() {
    for operation in OPERATIONS {
        let mut network = Network::waiting(operation, 3);
        assert_eq!(output(&mut network, EACH_OPERATION), "finally\n");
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
fn timeout_and_without_blocking() {
    for (operation, method) in OPERATIONS.into_iter().zip([
        "s.bind, ('', 1)",
        "s.listen",
        "s.accept",
        "s.sendto, b'a', ('a', 1)",
        "s.recvfrom, 1",
    ]) {
        for (mode, number) in [("s.settimeout(1)", 110), ("s.setblocking(False)", 11)] {
            let mut network = Network::waiting(operation, usize::MAX);
            let script = format!("{mode}\nprint(error({method}))");
            assert_eq!(
                output(&mut network, &self::script(&script)),
                format!("{number}\n"),
                "{operation}"
            );
        }
    }
}

#[test]
fn stop_and_interrupt_while_an_operation_waits() {
    for operation in OPERATIONS {
        for control in [Control::Stop, Control::Interrupt] {
            let mut network = Network::waiting(operation, usize::MAX);
            network.control = control;
            let error = run(&mut network, EACH_OPERATION).unwrap_err();
            if control == Control::Stop {
                assert_eq!(error, Error::Abort.to_string(), "{operation}");
                assert!(network.output.is_empty());
            } else {
                assert!(error.starts_with("KeyboardInterrupt"), "{error}");
                assert_eq!(network.output, b"finally\n", "{operation}");
            }
            let calls = network.operations();
            assert_eq!(calls.last(), Some(&operation));
            assert_eq!(calls.iter().filter(|name| **name == operation).count(), 1);
        }
    }
}

/// The objects come before the connection, so a full heap loses no socket.
#[test]
fn full_heap() {
    let mut network = Network::default();
    let script = "
connections = [None] * 4000
count = 0
try:
    while True:
        connections[count] = s.accept()[0]
        count += 1
except MemoryError:
    connections = None
    print(count)
";
    let count: u32 = output(&mut network, &self::script(script))
        .trim()
        .parse()
        .unwrap();
    assert_eq!(network.opened, count + 1);
}

/// A host that has only the functions of a client.
#[test]
fn host_without_a_server() {
    struct Client(Vec<u8>);
    impl Host for Client {
        fn write(&mut self, text: &[u8]) {
            self.0.extend_from_slice(text);
        }
        fn sockets(&mut self) -> Option<&mut dyn Sockets> {
            Some(self)
        }
    }
    impl Sockets for Client {
        fn open(&mut self, _: SocketKind) -> Result<SocketNumber, ErrorNumber> {
            Ok(SocketNumber(1))
        }
        fn connect(&mut self, _: SocketNumber, _: &str, _: u16) -> Result<(), ErrorNumber> {
            Ok(())
        }
        fn send(&mut self, _: SocketNumber, data: &[u8]) -> Result<usize, ErrorNumber> {
            Ok(data.len())
        }
        fn receive(&mut self, _: SocketNumber, _: &mut [u8]) -> Result<usize, ErrorNumber> {
            Ok(0)
        }
        fn close(&mut self, _: SocketNumber) -> Result<(), ErrorNumber> {
            Ok(())
        }
    }
    let _lock = lock();
    let mut heap = heap(64 * 1024);
    let mut interpreter = Interpreter::new(&mut heap, LIMITS).unwrap();
    let mut host = Client(Vec::new());
    let script = format!(
        "import socket\n{}",
        script(
            "print(error(s.bind, ('', 1)), error(s.listen), error(s.accept))
print(error(s.sendto, b'a', ('a', 1)), error(s.recvfrom, 1))"
        )
    );
    interpreter
        .run(&mut host, |python| execute(python, &script))
        .unwrap();
    assert_eq!(host.0, b"95 95 95\n95 95\n");
}

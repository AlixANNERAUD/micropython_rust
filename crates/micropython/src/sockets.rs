//! The network that the program gives to its scripts.

use core::ffi::c_void;
use core::net::{IpAddr, SocketAddr};

use micropython_sys as sys;

use crate::host::{ErrorNumber, host};
use crate::object::slice;

/// The network of a [`Host`](crate::Host), which gives it in [`Host::sockets`](crate::Host::sockets).
/// With the feature `socket`, a script uses it with the module `socket`.
///
/// **Waiting.** A function that would wait gives [`ErrorNumber::NOT_READY`]. The interpreter then
/// calls [`Host::poll`](crate::Host::poll), and calls the function again with the same arguments. To
/// save power, a function can first wait for a short time. The streams of `asyncio` need an answer at
/// once: each such wait stops all tasks.
///
/// The interpreter does not repeat the call after [`Control::Interrupt`](crate::Control::Interrupt),
/// after [`Control::Stop`](crate::Control::Stop), after the timeout of the script, or for a socket that
/// does not block. The next call can then have other arguments: do not give it the result of the
/// operation that waited. An interrupt and a timeout have no such effect on
/// [`close`](Sockets::close): the interpreter repeats this call.
///
/// **A connection that is not complete.** A [`connect`](Sockets::connect) that the interpreter does not
/// repeat continues. [`send`](Sockets::send) and [`receive`](Sockets::receive) then give
/// [`ErrorNumber::NOT_READY`] until the connection is there, and its error if it fails.
///
/// **Datagrams.** A socket of the kind [`SocketKind::Datagram`] also receives [`connect`](Sockets::connect),
/// [`send`](Sockets::send) and [`receive`](Sockets::receive). `receive` then gives one datagram without
/// its sender. A script can call [`send_to`](Sockets::send_to) before [`bind`](Sockets::bind): give the
/// socket a free port of your machine.
///
/// **Errors.** An error raises `OSError` with its number.
///
/// **Hosts and ports.** The host is the text of the script: a name, an address, or any other text.
/// The interpreter does not check it, and your program resolves it. A script chooses the host and the
/// port. If you do not trust the script, check both. A host that is not UTF-8 raises `OSError` and does
/// not reach your program.
///
/// **Closing.** A socket belongs to one call of [`Interpreter::run`](crate::Interpreter::run). When
/// this function returns, close all sockets that are still open: a script can stop without `close`, and
/// no later script can use these numbers.
pub trait Sockets {
    /// Make a socket. Give a number for it, which the other functions receive.
    fn open(&mut self, kind: SocketKind) -> Result<SocketNumber, ErrorNumber>;

    /// Connect the socket to a port of a host.
    fn connect(&mut self, socket: SocketNumber, host: &str, port: u16) -> Result<(), ErrorNumber>;

    /// Send the start of `data`, and give the number of bytes that you sent. If it is less than the
    /// length of `data`, a script can send the other bytes with a second call. 0 for data raises
    /// `OSError`.
    ///
    /// Empty `data` asks if the connection is there: give 0 if it is,
    /// [`ErrorNumber::NOT_READY`] while it is not, and its error if it failed. `open_connection` of
    /// `asyncio` waits with this call.
    fn send(&mut self, socket: SocketNumber, data: &[u8]) -> Result<usize, ErrorNumber>;

    /// Receive the next bytes. The result is their number, and 0 if the other side closed the
    /// connection or sent an empty datagram. A number that is larger than the length of `buffer` raises `OSError`.
    ///
    /// `readline` of a script asks for one byte in each call. If a call is slow, keep a block of the
    /// data in memory.
    fn receive(&mut self, socket: SocketNumber, buffer: &mut [u8]) -> Result<usize, ErrorNumber>;

    /// Close the socket. After this call, [`open`](Sockets::open) can give its number again.
    ///
    /// A script expects that the data of an earlier [`send`](Sockets::send) still arrives. If your
    /// network stack drops this data when it closes a socket, give
    /// [`ErrorNumber::NOT_READY`] until all of it is sent.
    fn close(&mut self, socket: SocketNumber) -> Result<(), ErrorNumber>;

    /// Give the socket a port of your machine, for [`listen`](Sockets::listen) or
    /// [`receive_from`](Sockets::receive_from). An empty host means all addresses of the machine.
    /// You do not receive the family of the socket, `AF_INET` or `AF_INET6`: for an empty host, select it.
    ///
    /// The default of this function and of the functions below gives
    /// [`ErrorNumber::NOT_SUPPORTED`]: a program that needs only clients does not implement them.
    fn bind(&mut self, socket: SocketNumber, host: &str, port: u16) -> Result<(), ErrorNumber> {
        let _ = (socket, host, port);
        Err(ErrorNumber::NOT_SUPPORTED)
    }

    /// Wait for connections. `backlog` is the number of connections that can wait for
    /// [`accept`](Sockets::accept).
    fn listen(&mut self, socket: SocketNumber, backlog: u32) -> Result<(), ErrorNumber> {
        let _ = (socket, backlog);
        Err(ErrorNumber::NOT_SUPPORTED)
    }

    /// Accept a connection. Give a number for its socket and the address of the other side. The
    /// script has this socket, or your function did not accept the connection. It does not see the
    /// scope of an IPv6 address.
    fn accept(&mut self, socket: SocketNumber) -> Result<(SocketNumber, SocketAddr), ErrorNumber> {
        let _ = socket;
        Err(ErrorNumber::NOT_SUPPORTED)
    }

    /// Send `data` as one datagram to a port of a host, and give the number of bytes that you sent.
    fn send_to(
        &mut self,
        socket: SocketNumber,
        data: &[u8],
        host: &str,
        port: u16,
    ) -> Result<usize, ErrorNumber> {
        let _ = (socket, data, host, port);
        Err(ErrorNumber::NOT_SUPPORTED)
    }

    /// Receive the next datagram. Give the number of its bytes and the address of its sender. If the
    /// datagram is longer than `buffer`, its other bytes are lost.
    fn receive_from(
        &mut self,
        socket: SocketNumber,
        buffer: &mut [u8],
    ) -> Result<(usize, SocketAddr), ErrorNumber> {
        let _ = (socket, buffer);
        Err(ErrorNumber::NOT_SUPPORTED)
    }
}

/// The number of an open socket. The program selects it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SocketNumber(pub u32);

/// The kind of a socket.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum SocketKind {
    /// A stream of bytes, as of TCP.
    Stream,
    /// Datagrams, as of UDP.
    Datagram,
}

pub(crate) extern "C" fn socket(pointer: *mut c_void, request: *mut sys::SocketRequest) -> i32 {
    // SAFETY: The C code gives the pointer of `run`, and a request that nothing else uses during the
    // call.
    let (host, request) = unsafe { (host(pointer), &mut *request) };
    // Without the feature, only a program that turns it on for `micropython-sys` alone can call this
    // function. It is then empty, to save flash.
    cfg!(feature = "socket")
        .then(move || host.sockets())
        .flatten()
        .ok_or(ErrorNumber::NOT_SUPPORTED)
        // SAFETY: The C code gives the request of this operation.
        .and_then(|sockets| unsafe { operate(sockets, request) })
        .unwrap_or_else(ErrorNumber::negative)
}

/// # Safety
///
/// The members of `request` that its operation uses are valid: the host and the data refer to their
/// lengths, stay valid during the call, and nothing else uses the data.
unsafe fn operate(
    sockets: &mut dyn Sockets,
    request: &mut sys::SocketRequest,
) -> Result<i32, ErrorNumber> {
    let socket = SocketNumber(request.socket);
    // The C code refuses a number that is larger than the data.
    let count = |count| i32::try_from(count).map_err(|_| ErrorNumber::INPUT_OUTPUT);
    // The C code refuses a larger number.
    let port = request.value as u16;
    match request.operation {
        sys::SOCKET_OPEN => {
            let kind = match request.value {
                sys::SOCKET_STREAM => SocketKind::Stream,
                _ => SocketKind::Datagram,
            };
            request.socket = sockets.open(kind)?.0;
        }
        sys::SOCKET_CONNECT => {
            // SAFETY: By the condition above.
            let host = unsafe { text(request.host, request.host_length) }?;
            sockets.connect(socket, host, port)?;
        }
        sys::SOCKET_BIND => {
            // SAFETY: By the condition above.
            let host = unsafe { text(request.host, request.host_length) }?;
            sockets.bind(socket, host, port)?;
        }
        sys::SOCKET_LISTEN => sockets.listen(socket, request.value)?,
        sys::SOCKET_ACCEPT => {
            let (new, peer) = sockets.accept(socket)?;
            write_peer(request, peer);
            request.socket = new.0;
        }
        sys::SOCKET_SEND => {
            // SAFETY: By the condition above.
            let data = unsafe { slice(request.data, request.length) };
            return count(sockets.send(socket, data)?);
        }
        sys::SOCKET_SEND_TO => {
            // SAFETY: By the condition above.
            let host = unsafe { text(request.host, request.host_length) }?;
            // SAFETY: By the condition above.
            let data = unsafe { slice(request.data, request.length) };
            return count(sockets.send_to(socket, data, host, port)?);
        }
        sys::SOCKET_RECEIVE => {
            // SAFETY: By the condition above.
            let buffer = unsafe { buffer(request) };
            return count(sockets.receive(socket, buffer)?);
        }
        sys::SOCKET_RECEIVE_FROM => {
            // SAFETY: By the condition above.
            let buffer = unsafe { buffer(request) };
            let (length, peer) = sockets.receive_from(socket, buffer)?;
            write_peer(request, peer);
            return count(length);
        }
        // `sys::SOCKET_CLOSE`.
        _ => sockets.close(socket)?,
    }
    Ok(0)
}

/// The data of `request`, as a buffer that the program fills.
///
/// # Safety
///
/// `request.data` refers to `request.length` bytes that stay valid during `'call`, and nothing else
/// uses them.
unsafe fn buffer<'call>(request: &sys::SocketRequest) -> &'call mut [u8] {
    // An empty buffer of a script can have no address.
    if request.length == 0 {
        &mut []
    } else {
        // SAFETY: By the condition above.
        unsafe { core::slice::from_raw_parts_mut(request.data, request.length) }
    }
}

/// Write the address of the other side. The C code makes its text, which costs less flash.
fn write_peer(request: &mut sys::SocketRequest, peer: SocketAddr) {
    let [start @ .., _, _, _, _, _, _, _, _, _, _, _, _] = &mut request.peer;
    request.peer_length = match peer.ip() {
        IpAddr::V4(address) => {
            *start = address.octets();
            4
        }
        IpAddr::V6(address) => {
            request.peer = address.octets();
            16
        }
    };
    request.peer_port = peer.port();
}

/// The host of a script. It can give a text that is not UTF-8.
///
/// # Safety
///
/// `data` refers to `length` bytes that stay valid and do not change during `'call`.
unsafe fn text<'call>(data: *const u8, length: usize) -> Result<&'call str, ErrorNumber> {
    // SAFETY: By the condition above.
    let bytes = unsafe { slice(data, length) };
    // 22 is `EINVAL`.
    core::str::from_utf8(bytes).map_err(|_| ErrorNumber(22))
}

import socket

information = socket.getaddrinfo("example.com", 80, 0, socket.SOCK_STREAM)[0]
s = socket.socket(information[0], information[1], information[2])
s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
s.settimeout(0.5)
s.connect(information[-1])
with s.makefile("rwb", 0) as f:
    f.write(b"GET / HTTP/1.0\r\n\r\n")
    print(f.readline(), f.read(4))
    s.setblocking(False)
    try:
        s.sendall(memoryview(b"request"))
        buffer = bytearray(8)
        print(
            s.send(buffer), s.recv(4), s.recv_into(buffer), s.readinto(buffer), s.read()
        )
    except OSError as error:
        print(error.errno)

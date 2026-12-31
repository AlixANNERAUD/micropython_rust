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

try:
    server = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    server.bind(("", 8000))
    server.listen(2)
    connection, address = server.accept()
    connection.connect(address)
    print(address, server.sendto(b"request", address), server.recvfrom(8))
except OSError as error:
    print(error.errno)

// The module `socket` of a script, with the feature `socket`.
#include "state.h"
#include "py/mperrno.h"
#include "py/objstr.h"
#include "py/runtime.h"
#include "py/stream.h"

#if MICROPYTHON_FEATURE_SOCKET

// The numbers of Linux, as for the errors.
#define AF_INET (2)
#define AF_INET6 (10)
#define SOL_SOCKET (1)
#define SO_REUSEADDR (2)
// The timeout of a socket that waits without end.
#define NO_TIMEOUT (UINT64_MAX)

typedef struct {
    mp_obj_base_t base;
    // The number of the socket of the host.
    uint32_t number;
    // The call of `micropython_enter` during which the socket was opened. See `files.c`.
    uint32_t run;
    bool open;
    // The microseconds for one operation of the host, 0 for no wait, or NO_TIMEOUT.
    uint64_t timeout;
} socket_object_t;

// The type has no `make_new`, so a script cannot make a subclass of it. A subclass could call a method
// before the socket exists.
static const mp_obj_type_t socket_type;

static int32_t check(int32_t result) {
    if (result < 0) {
        mp_raise_OSError(micropython_error_number(result));
    }
    return result;
}

// A socket object without a socket of the host. Its caller sets the number and `open`.
static socket_object_t *new_socket(void) {
    socket_object_t *self = mp_obj_malloc(socket_object_t, &socket_type);
    self->run = micropython_state.run;
    self->open = false;
    self->timeout = NO_TIMEOUT;
    return self;
}

// Do an operation of an open socket, and wait as the socket permits. The result is that of the host, or a
// negative error number. No script runs here, so the addresses in the request stay valid.
static int32_t operate(const socket_object_t *self, micropython_socket_request_t *request) {
    if (!self->open || self->run != micropython_state.run) {
        return -MP_EBADF;
    }
    request->socket = self->number;
    uint64_t start = HOST(monotonic);
    int32_t result;
    while ((result = HOST(socket, request)) == -MP_EAGAIN && self->timeout != 0) {
        micropython_wait_in_script(result);
        // A host without a clock has no timeout.
        if (HOST(monotonic) - start >= self->timeout) {
            return -MP_ETIMEDOUT;
        }
    }
    micropython_poll();
    return result;
}

// Send or receive at most `size` bytes. The result is their number, or a negative error number.
static int32_t transfer_request(const socket_object_t *self, micropython_socket_request_t *request, const void *data, size_t size) {
    request->data = (uint8_t *)data;
    // The result of the host has 32 bits.
    request->length = MIN(size, INT32_MAX);
    int32_t result = operate(self, request);
    // The host cannot move more than the data. A `send` that moves nothing would repeat forever.
    if (result >= 0 && ((size_t)result > request->length
        || (request->operation == MICROPYTHON_SOCKET_SEND && result == 0 && size != 0))) {
        return -MP_EIO;
    }
    return result;
}

static int32_t transfer(const socket_object_t *self, int32_t operation, const void *data, size_t size) {
    micropython_socket_request_t request = { .operation = operation };
    return transfer_request(self, &request, data, size);
}

// The longest text of an address has 39 bytes, and a zero ends it.
#define ADDRESS_ROOM (40)

// A tuple `(host, port)` that `set_address` fills. All its parts exist before the host call, so a full
// heap then loses no connection.
static mp_obj_tuple_t *new_address(void) {
    mp_obj_str_t *host = mp_obj_malloc(mp_obj_str_t, &mp_type_str);
    // The heap clears each new block.
    host->data = m_new(byte, ADDRESS_ROOM);
    mp_obj_t items[] = { MP_OBJ_FROM_PTR(host), MP_OBJ_NEW_SMALL_INT(0) };
    return MP_OBJ_TO_PTR(mp_obj_new_tuple(2, items));
}

// Write the address of the other side as `core::net` of Rust does (RFC 5952).
static void set_address(mp_obj_tuple_t *tuple, const micropython_socket_request_t *request) {
    mp_obj_str_t *host = MP_OBJ_TO_PTR(tuple->items[0]);
    vstr_t text;
    vstr_init_fixed_buf(&text, ADDRESS_ROOM, (char *)host->data);
    const uint8_t *peer = request->peer;
    bool ends_as_ipv4 = request->peer_length == 4;
    if (!ends_as_ipv4) {
        // The first of the longest runs of two or more groups of zeros becomes `::`.
        int start = 8, length = 1;
        for (int i = 0, run = 0; i < 8; i++) {
            run = peer[2 * i] | peer[2 * i + 1] ? 0 : run + 1;
            if (run > length) {
                length = run;
                start = i - run + 1;
            }
        }
        // An address of IPv4 in IPv6 ends as IPv4.
        ends_as_ipv4 = start == 0 && length == 5 && (peer[10] & peer[11]) == 0xff;
        for (int i = 0; i < (ends_as_ipv4 ? 6 : 8); i++) {
            if (i == start) {
                vstr_add_str(&text, "::");
                i += length - 1;
            } else {
                vstr_printf(&text, "%s%x", i != 0 && i != start + length ? ":" : "", peer[2 * i] << 8 | peer[2 * i + 1]);
            }
        }
        if (ends_as_ipv4) {
            vstr_add_char(&text, ':');
            peer += 12;
        }
    }
    if (ends_as_ipv4) {
        vstr_printf(&text, "%u.%u.%u.%u", peer[0], peer[1], peer[2], peer[3]);
    }
    host->len = text.len;
    host->hash = qstr_compute_hash(host->data, text.len);
    tuple->items[1] = MP_OBJ_NEW_SMALL_INT(request->peer_port);
}

// Read `(host, port)`. This can run a script, so call it before the socket is used.
static void read_address(mp_obj_t address, micropython_socket_request_t *request) {
    mp_obj_t *items;
    mp_obj_get_array_fixed_n(address, 2, &items);
    // The conversion of the port can run a script, which can change a list.
    mp_obj_t host = items[0];
    mp_int_t port = mp_obj_get_int(items[1]);
    if (port < 0 || port > UINT16_MAX) {
        mp_raise_msg(&mp_type_OverflowError, MP_ERROR_TEXT("port must be 0-65535"));
    }
    request->value = port;
    request->host = mp_obj_str_get_data(host, &request->host_length);
}

static int32_t address_operation(mp_obj_t self_in, mp_obj_t address, int32_t operation) {
    micropython_socket_request_t request = { .operation = operation };
    read_address(address, &request);
    return operate(MP_OBJ_TO_PTR(self_in), &request);
}

static mp_obj_t socket_connect(mp_obj_t self_in, mp_obj_t address) {
    int32_t result = address_operation(self_in, address, MICROPYTHON_SOCKET_CONNECT);
    // As CPython for a socket that does not block.
    check(result == -MP_EAGAIN ? -MP_EINPROGRESS : result);
    return mp_const_none;
}
static MP_DEFINE_CONST_FUN_OBJ_2(connect_object, socket_connect);

static mp_obj_t socket_bind(mp_obj_t self_in, mp_obj_t address) {
    check(address_operation(self_in, address, MICROPYTHON_SOCKET_BIND));
    return mp_const_none;
}
static MP_DEFINE_CONST_FUN_OBJ_2(bind_object, socket_bind);

// `listen(backlog=128)`.
static mp_obj_t socket_listen(size_t count, const mp_obj_t *arguments) {
    mp_int_t backlog = count > 1 ? mp_obj_get_int(arguments[1]) : 128;
    micropython_socket_request_t request = {
        .operation = MICROPYTHON_SOCKET_LISTEN,
        .value = MIN(MAX(backlog, 0), INT32_MAX),
    };
    check(operate(MP_OBJ_TO_PTR(arguments[0]), &request));
    return mp_const_none;
}
static MP_DEFINE_CONST_FUN_OBJ_VAR_BETWEEN(listen_object, 1, 2, socket_listen);

static mp_obj_t socket_accept(mp_obj_t self_in) {
    micropython_socket_request_t request = { .operation = MICROPYTHON_SOCKET_ACCEPT };
    // Allocate everything first: a full heap then loses no connection.
    socket_object_t *connection = new_socket();
    mp_obj_tuple_t *address = new_address();
    mp_obj_t items[] = { MP_OBJ_FROM_PTR(connection), MP_OBJ_FROM_PTR(address) };
    mp_obj_t result = mp_obj_new_tuple(2, items);
    check(operate(MP_OBJ_TO_PTR(self_in), &request));
    connection->number = request.socket;
    connection->open = true;
    set_address(address, &request);
    return result;
}
static MP_DEFINE_CONST_FUN_OBJ_1(accept_object, socket_accept);

static mp_obj_t socket_send(mp_obj_t self_in, mp_obj_t data) {
    mp_buffer_info_t buffer;
    mp_get_buffer_raise(data, &buffer, MP_BUFFER_READ);
    int32_t count = check(transfer(MP_OBJ_TO_PTR(self_in), MICROPYTHON_SOCKET_SEND, buffer.buf, buffer.len));
    return MP_OBJ_NEW_SMALL_INT(count);
}
static MP_DEFINE_CONST_FUN_OBJ_2(send_object, socket_send);

static mp_obj_t socket_send_all(mp_obj_t self_in, mp_obj_t data) {
    mp_buffer_info_t buffer;
    mp_get_buffer_raise(data, &buffer, MP_BUFFER_READ);
    size_t done = 0;
    do {
        done += check(transfer(MP_OBJ_TO_PTR(self_in), MICROPYTHON_SOCKET_SEND, (const uint8_t *)buffer.buf + done, buffer.len - done));
    } while (done < buffer.len);
    return mp_const_none;
}
static MP_DEFINE_CONST_FUN_OBJ_2(send_all_object, socket_send_all);

static mp_obj_t socket_send_to(mp_obj_t self_in, mp_obj_t data, mp_obj_t address) {
    micropython_socket_request_t request = { .operation = MICROPYTHON_SOCKET_SEND_TO };
    // The address can run a script, so read the data after it.
    read_address(address, &request);
    mp_buffer_info_t buffer;
    mp_get_buffer_raise(data, &buffer, MP_BUFFER_READ);
    int32_t count = check(transfer_request(MP_OBJ_TO_PTR(self_in), &request, buffer.buf, buffer.len));
    return MP_OBJ_NEW_SMALL_INT(count);
}
static MP_DEFINE_CONST_FUN_OBJ_3(send_to_object, socket_send_to);

// A buffer for `recv(size)` and `recvfrom(size)`.
static void new_bytes(vstr_t *bytes, mp_obj_t size_in) {
    mp_int_t size = mp_obj_get_int(size_in);
    if (size < 0) {
        mp_raise_ValueError(NULL);
    }
    // The heap clears each new block.
    vstr_init_len(bytes, size);
}

static mp_obj_t socket_receive(mp_obj_t self_in, mp_obj_t size_in) {
    vstr_t bytes;
    new_bytes(&bytes, size_in);
    bytes.len = check(transfer(MP_OBJ_TO_PTR(self_in), MICROPYTHON_SOCKET_RECEIVE, bytes.buf, bytes.len));
    return mp_obj_new_bytes_from_vstr(&bytes);
}
static MP_DEFINE_CONST_FUN_OBJ_2(receive_object, socket_receive);

static mp_obj_t socket_receive_from(mp_obj_t self_in, mp_obj_t size_in) {
    micropython_socket_request_t request = { .operation = MICROPYTHON_SOCKET_RECEIVE_FROM };
    vstr_t bytes;
    new_bytes(&bytes, size_in);
    mp_obj_tuple_t *address = new_address();
    mp_obj_t items[] = { mp_const_empty_bytes, MP_OBJ_FROM_PTR(address) };
    mp_obj_tuple_t *result = MP_OBJ_TO_PTR(mp_obj_new_tuple(2, items));
    bytes.len = check(transfer_request(MP_OBJ_TO_PTR(self_in), &request, bytes.buf, bytes.len));
    set_address(address, &request);
    result->items[0] = mp_obj_new_bytes_from_vstr(&bytes);
    return MP_OBJ_FROM_PTR(result);
}
static MP_DEFINE_CONST_FUN_OBJ_2(receive_from_object, socket_receive_from);

// `recv_into(buffer, size=0)`.
static mp_obj_t socket_receive_into(size_t count, const mp_obj_t *arguments) {
    // The conversion of the size can run a script, so read the buffer after it.
    mp_int_t size = count > 2 ? mp_obj_get_int(arguments[2]) : 0;
    mp_buffer_info_t buffer;
    mp_get_buffer_raise(arguments[1], &buffer, MP_BUFFER_WRITE);
    if (size < 0 || (size_t)size > buffer.len) {
        mp_raise_ValueError(NULL);
    }
    int32_t length = check(transfer(MP_OBJ_TO_PTR(arguments[0]), MICROPYTHON_SOCKET_RECEIVE, buffer.buf, size ? (size_t)size : buffer.len));
    return MP_OBJ_NEW_SMALL_INT(length);
}
static MP_DEFINE_CONST_FUN_OBJ_VAR_BETWEEN(receive_into_object, 2, 3, socket_receive_into);

static mp_obj_t socket_set_timeout(mp_obj_t self_in, mp_obj_t seconds) {
    socket_object_t *self = MP_OBJ_TO_PTR(self_in);
    uint64_t timeout = NO_TIMEOUT;
    if (seconds != mp_const_none) {
        // About 30 years, as `time.sleep`. This is false for a value that is not a number.
        #if MICROPY_PY_BUILTINS_FLOAT
        mp_float_t value = mp_obj_get_float(seconds);
        bool valid = value >= 0 && value < MICROPY_FLOAT_CONST(1e9);
        #else
        mp_int_t value = mp_obj_get_int(seconds);
        bool valid = value >= 0 && value < 1000000000;
        #endif
        if (!valid) {
            mp_raise_ValueError(MP_ERROR_TEXT("invalid timeout"));
        }
        #if MICROPY_PY_BUILTINS_FLOAT
        timeout = (uint64_t)(value * MICROPY_FLOAT_CONST(1e6));
        // A short time is not the same as no wait.
        timeout += value > 0 && timeout == 0;
        #else
        timeout = (uint64_t)value * 1000000;
        #endif
    }
    self->timeout = timeout;
    return mp_const_none;
}
static MP_DEFINE_CONST_FUN_OBJ_2(set_timeout_object, socket_set_timeout);

static mp_obj_t socket_set_blocking(mp_obj_t self_in, mp_obj_t flag) {
    socket_object_t *self = MP_OBJ_TO_PTR(self_in);
    self->timeout = mp_obj_is_true(flag) ? NO_TIMEOUT : 0;
    return mp_const_none;
}
static MP_DEFINE_CONST_FUN_OBJ_2(set_blocking_object, socket_set_blocking);

// Many scripts set `SO_REUSEADDR`. The program decides this, so it has no effect.
static mp_obj_t socket_set_option(size_t count, const mp_obj_t *arguments) {
    (void)count;
    if (mp_obj_get_int(arguments[1]) != SOL_SOCKET || mp_obj_get_int(arguments[2]) != SO_REUSEADDR) {
        mp_raise_OSError(MP_EOPNOTSUPP);
    }
    return mp_const_none;
}
static MP_DEFINE_CONST_FUN_OBJ_VAR_BETWEEN(set_option_object, 4, 4, socket_set_option);

// `makefile(mode, buffering)` gives the socket, which is a stream, as in MicroPython.
static mp_obj_t socket_make_file(size_t count, const mp_obj_t *arguments) {
    (void)count;
    return arguments[0];
}
static MP_DEFINE_CONST_FUN_OBJ_VAR_BETWEEN(make_file_object, 1, 3, socket_make_file);

static mp_uint_t stream_result(int32_t result, int *error) {
    if (result < 0) {
        *error = micropython_error_number(result);
        return MP_STREAM_ERROR;
    }
    return result;
}

static mp_uint_t socket_read(mp_obj_t object, void *buffer, mp_uint_t size, int *error) {
    return stream_result(transfer(MP_OBJ_TO_PTR(object), MICROPYTHON_SOCKET_RECEIVE, buffer, size), error);
}

static mp_uint_t socket_write(mp_obj_t object, const void *data, mp_uint_t size, int *error) {
    return stream_result(transfer(MP_OBJ_TO_PTR(object), MICROPYTHON_SOCKET_SEND, data, size), error);
}

static mp_uint_t socket_control(mp_obj_t object, mp_uint_t control, uintptr_t argument, int *error) {
    (void)argument;
    socket_object_t *self = MP_OBJ_TO_PTR(object);
    if (control != MP_STREAM_CLOSE) {
        return stream_result(-MP_EINVAL, error);
    }
    // A second `close` is not an error.
    if (!self->open) {
        return 0;
    }
    if (self->run != micropython_state.run) {
        return stream_result(-MP_EBADF, error);
    }
    micropython_socket_request_t request = { .operation = MICROPYTHON_SOCKET_CLOSE, .socket = self->number };
    // As for a file, an interrupt waits until the host closed the socket. The timeout does not count.
    int32_t result;
    bool waited = false;
    while (micropython_wait_for_host(result = HOST(socket, &request))) {
        waited = true;
    }
    self->open = false;
    if (waited) {
        micropython_raise_interrupt();
    }
    return stream_result(result, error);
}

static const mp_rom_map_elem_t socket_names_table[] = {
    { MP_ROM_QSTR(MP_QSTR_connect), MP_ROM_PTR(&connect_object) },
    { MP_ROM_QSTR(MP_QSTR_bind), MP_ROM_PTR(&bind_object) },
    { MP_ROM_QSTR(MP_QSTR_listen), MP_ROM_PTR(&listen_object) },
    { MP_ROM_QSTR(MP_QSTR_accept), MP_ROM_PTR(&accept_object) },
    { MP_ROM_QSTR(MP_QSTR_send), MP_ROM_PTR(&send_object) },
    { MP_ROM_QSTR(MP_QSTR_sendall), MP_ROM_PTR(&send_all_object) },
    { MP_ROM_QSTR(MP_QSTR_recv), MP_ROM_PTR(&receive_object) },
    { MP_ROM_QSTR(MP_QSTR_recv_into), MP_ROM_PTR(&receive_into_object) },
    { MP_ROM_QSTR(MP_QSTR_sendto), MP_ROM_PTR(&send_to_object) },
    { MP_ROM_QSTR(MP_QSTR_recvfrom), MP_ROM_PTR(&receive_from_object) },
    { MP_ROM_QSTR(MP_QSTR_settimeout), MP_ROM_PTR(&set_timeout_object) },
    { MP_ROM_QSTR(MP_QSTR_setblocking), MP_ROM_PTR(&set_blocking_object) },
    { MP_ROM_QSTR(MP_QSTR_setsockopt), MP_ROM_PTR(&set_option_object) },
    { MP_ROM_QSTR(MP_QSTR_makefile), MP_ROM_PTR(&make_file_object) },
    { MP_ROM_QSTR(MP_QSTR_read), MP_ROM_PTR(&micropython_read_object) },
    { MP_ROM_QSTR(MP_QSTR_readinto), MP_ROM_PTR(&mp_stream_readinto_obj) },
    { MP_ROM_QSTR(MP_QSTR_readline), MP_ROM_PTR(&micropython_read_line_object) },
    { MP_ROM_QSTR(MP_QSTR_write), MP_ROM_PTR(&mp_stream_write_obj) },
    { MP_ROM_QSTR(MP_QSTR_close), MP_ROM_PTR(&mp_stream_close_obj) },
    { MP_ROM_QSTR(MP_QSTR___enter__), MP_ROM_PTR(&mp_identity_obj) },
    { MP_ROM_QSTR(MP_QSTR___exit__), MP_ROM_PTR(&mp_stream___exit___obj) },
};
static MP_DEFINE_CONST_DICT(socket_names, socket_names_table);

static const mp_stream_p_t socket_protocol = {
    .read = socket_read,
    .write = socket_write,
    .ioctl = socket_control,
};

static MP_DEFINE_CONST_OBJ_TYPE(
    socket_type, MP_QSTR_socket, MP_TYPE_FLAG_NONE,
    protocol, &socket_protocol,
    locals_dict, &socket_names
    );

// `socket(family=AF_INET, type=SOCK_STREAM, protocol=0)`. The program sees the address, so the
// family and the protocol have no effect.
static mp_obj_t module_socket(size_t count, const mp_obj_t *arguments) {
    mp_int_t family = count > 0 ? mp_obj_get_int(arguments[0]) : AF_INET;
    mp_int_t kind = count > 1 ? mp_obj_get_int(arguments[1]) : MICROPYTHON_SOCKET_STREAM;
    if ((family != AF_INET && family != AF_INET6)
        || (kind != MICROPYTHON_SOCKET_STREAM && kind != MICROPYTHON_SOCKET_DATAGRAM)) {
        mp_raise_OSError(MP_EOPNOTSUPP);
    }
    // Allocate the object first: a full heap then loses no socket.
    socket_object_t *self = new_socket();
    micropython_socket_request_t request = { .operation = MICROPYTHON_SOCKET_OPEN, .value = kind };
    int32_t result;
    do {
        result = HOST(socket, &request);
    } while (micropython_wait_in_script(result));
    check(result);
    self->number = request.socket;
    self->open = true;
    return MP_OBJ_FROM_PTR(self);
}
static MP_DEFINE_CONST_FUN_OBJ_VAR_BETWEEN(socket_object, 0, 3, module_socket);

// `getaddrinfo(host, port, family=0, type=0, ...)` does not resolve a name: the program does it in
// `connect`. It exists because common scripts call it.
static mp_obj_t module_address_information(size_t count, const mp_obj_t *arguments) {
    bool any_kind = count <= 3 || arguments[3] == MP_OBJ_NEW_SMALL_INT(0);
    mp_obj_t items[] = {
        MP_OBJ_NEW_SMALL_INT(AF_INET),
        any_kind ? MP_OBJ_NEW_SMALL_INT(MICROPYTHON_SOCKET_STREAM) : arguments[3],
        MP_OBJ_NEW_SMALL_INT(0),
        MP_OBJ_NEW_QSTR(MP_QSTR_),
        mp_obj_new_tuple(2, arguments),
    };
    mp_obj_t entry = mp_obj_new_tuple(MP_ARRAY_SIZE(items), items);
    return mp_obj_new_list(1, &entry);
}
static MP_DEFINE_CONST_FUN_OBJ_VAR_BETWEEN(address_information_object, 2, 6, module_address_information);

static const mp_rom_map_elem_t socket_globals_table[] = {
    { MP_ROM_QSTR(MP_QSTR___name__), MP_ROM_QSTR(MP_QSTR_socket) },
    { MP_ROM_QSTR(MP_QSTR_socket), MP_ROM_PTR(&socket_object) },
    { MP_ROM_QSTR(MP_QSTR_getaddrinfo), MP_ROM_PTR(&address_information_object) },
    { MP_ROM_QSTR(MP_QSTR_AF_INET), MP_ROM_INT(AF_INET) },
    { MP_ROM_QSTR(MP_QSTR_AF_INET6), MP_ROM_INT(AF_INET6) },
    { MP_ROM_QSTR(MP_QSTR_SOCK_STREAM), MP_ROM_INT(MICROPYTHON_SOCKET_STREAM) },
    { MP_ROM_QSTR(MP_QSTR_SOCK_DGRAM), MP_ROM_INT(MICROPYTHON_SOCKET_DATAGRAM) },
    { MP_ROM_QSTR(MP_QSTR_SOL_SOCKET), MP_ROM_INT(SOL_SOCKET) },
    { MP_ROM_QSTR(MP_QSTR_SO_REUSEADDR), MP_ROM_INT(SO_REUSEADDR) },
};
static MP_DEFINE_CONST_DICT(socket_globals, socket_globals_table);

const mp_obj_module_t micropython_module_socket = {
    .base = { &mp_type_module },
    .globals = (mp_obj_dict_t *)&socket_globals,
};

MP_REGISTER_EXTENSIBLE_MODULE(MP_QSTR_socket, micropython_module_socket);

#endif

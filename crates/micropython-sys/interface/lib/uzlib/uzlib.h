// `modbinascii.c` includes `lib/uzlib/uzlib.h` for `crc32`, and `interface/` is before `micropython/`
// on the include path. This file takes the place of that library, which has another license.
#ifndef MICROPYTHON_INTERFACE_UZLIB_H
#define MICROPYTHON_INTERFACE_UZLIB_H

#include <stdint.h>

// CRC-32 with the reflected polynomial 0xedb88320. The caller inverts the value before and after.
static inline uint32_t uzlib_crc32(const void *data, unsigned int length, uint32_t crc) {
    const uint8_t *next = data;
    while (length--) {
        crc ^= *next++;
        for (int bit = 0; bit < 8; bit++) {
            crc = (crc >> 1) ^ (0xedb88320 & -(crc & 1));
        }
    }
    return crc;
}

#endif

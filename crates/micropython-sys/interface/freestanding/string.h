// The functions of the C library that MicroPython needs. `compiler_builtins` of Rust supplies the
// first five. The other three are here, so that they cannot collide with a C library that the
// program links.
#pragma once
#include <stddef.h>
void *memcpy(void *restrict destination, const void *restrict source, size_t length);
void *memmove(void *destination, const void *source, size_t length);
void *memset(void *destination, int value, size_t length);
int memcmp(const void *left, const void *right, size_t length);
size_t strlen(const char *text);

static inline int strncmp(const char *left, const char *right, size_t length) {
    for (; length > 0; length--, left++, right++) {
        unsigned char a = (unsigned char)*left, b = (unsigned char)*right;
        if (a != b || a == '\0') {
            return a - b;
        }
    }
    return 0;
}

static inline int strcmp(const char *left, const char *right) {
    return strncmp(left, right, (size_t)-1);
}

static inline char *strchr(const char *text, int character) {
    do {
        if (*text == (char)character) {
            return (char *)text;
        }
    } while (*text++ != '\0');
    return NULL;
}

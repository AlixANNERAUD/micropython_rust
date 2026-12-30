#pragma once
#if defined(__wasm__)
// Clang replaces the two functions. `webassembly.c` has the functions that it calls.
typedef void *jmp_buf[4];
__attribute__((returns_twice)) int setjmp(jmp_buf buffer);
__attribute__((noreturn)) void longjmp(jmp_buf buffer, int value);
#else
// For Xtensa with register windows. `xtensa.S` defines the functions.
typedef void *jmp_buf[9];
__attribute__((returns_twice)) int micropython_set_jump(jmp_buf buffer);
__attribute__((noreturn)) void micropython_long_jump(jmp_buf buffer, int value);
#define setjmp micropython_set_jump
#define longjmp micropython_long_jump
#endif

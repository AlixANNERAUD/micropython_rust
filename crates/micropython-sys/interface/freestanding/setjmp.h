// For Xtensa with register windows. `xtensa.S` defines the functions.
#pragma once
typedef void *jmp_buf[9];
__attribute__((returns_twice)) int micropython_set_jump(jmp_buf buffer);
__attribute__((noreturn)) void micropython_long_jump(jmp_buf buffer, int value);
#define setjmp micropython_set_jump
#define longjmp micropython_long_jump

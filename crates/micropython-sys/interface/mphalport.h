// Functions that the modules of MicroPython expect from a port.
#include "py/obj.h"

// The function that `input()` calls to read a line.
int micropython_read_line(vstr_t *line, const char *prompt);
#define mp_hal_readline micropython_read_line

void mp_time_sleep(mp_obj_t seconds);
mp_obj_t mp_time_time_get(void);

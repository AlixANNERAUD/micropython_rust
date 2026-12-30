// Functions that the modules of MicroPython expect from a port.
#include "py/obj.h"

struct _vstr_t;
int micropython_read_line(struct _vstr_t *line, const char *prompt);
#define mp_hal_readline micropython_read_line

void mp_time_sleep(mp_obj_t seconds);
mp_obj_t mp_time_time_get(void);

#define CHAR_CTRL_C (3)
#define CHAR_CTRL_D (4)

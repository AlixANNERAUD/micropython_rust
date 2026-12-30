// The module `random`: `extmod/modrandom.c` of MicroPython. The first use of a generator in each
// interpreter takes the seed from the host. This file includes the file of MicroPython, to reach its
// static variables, and changes it with macros.
#include "state.h"
#include "py/runtime.h"

#if MICROPY_PY_RANDOM

// `random.seed()` without an argument also takes a seed from the host.
static uint32_t micropython_random_seed(void);
#define MICROPY_PY_RANDOM_SEED_INIT_FUNC (micropython_random_seed())

// `modrandom.c` defines `yasmarang(void)` and calls `yasmarang()`. With this macro, the definition
// gets the name `micropython_yasmarang_void`, and each call goes to `micropython_yasmarang_`.
static uint32_t micropython_yasmarang_(void);
#define yasmarang(...) micropython_yasmarang_##__VA_ARGS__()

// UPSTREAM(random-range): `modrandom.c` gives a range to the generator as 32 bits. A range of 2^32
// numbers is then 0, and the generator loops forever in C, where `poll` cannot stop it. Each number
// that a script gives is thus from -INT32_MAX to INT32_MAX. Remove this function when MicroPython
// checks the range.
static mp_int_t micropython_random_integer(mp_obj_t object) {
    mp_int_t value = mp_obj_get_int(object);
    if ((uint64_t)((int64_t)value + INT32_MAX) > 2 * (uint64_t)INT32_MAX) {
        mp_raise_msg(&mp_type_OverflowError, MP_ERROR_TEXT("number out of range"));
    }
    return value;
}
#define mp_obj_get_int(object) micropython_random_integer(object)

#include "extmod/modrandom.c"

// The state of the generator is static, so it stays after an interpreter stops. `yasmarang_n` is not
// 0 after a seed or after a number: 0 means that there is no seed.
void micropython_random_reset(void) {
    yasmarang_n = 0;
}

static uint32_t micropython_random_seed(void) {
    uint32_t seed = 0;
    micropython_random((uint8_t *)&seed, sizeof(seed));
    return seed;
}

static uint32_t micropython_yasmarang_(void) {
    if (yasmarang_n == 0) {
        mod_random_seed(0, NULL);
    }
    return micropython_yasmarang_void();
}

#endif

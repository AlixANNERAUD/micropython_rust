// The module `os`. It exists if a feature gives it a function, and each function exists with its
// feature.
#include "state.h"
#include "py/objstr.h"
#include "py/runtime.h"

#if MICROPYTHON_FEATURE_RANDOM

#if MICROPYTHON_FEATURE_RANDOM

static mp_obj_t os_urandom(mp_obj_t size_in) {
    mp_int_t size = mp_obj_get_int(size_in);
    if (size < 0) {
        mp_raise_ValueError(NULL);
    }
    // The heap clears each new block.
    vstr_t bytes;
    vstr_init_len(&bytes, size);
    micropython_random((uint8_t *)bytes.buf, size);
    return mp_obj_new_bytes_from_vstr(&bytes);
}
static MP_DEFINE_CONST_FUN_OBJ_1(os_urandom_obj, os_urandom);

#endif

static const mp_rom_map_elem_t os_globals_table[] = {
    { MP_ROM_QSTR(MP_QSTR___name__), MP_ROM_QSTR(MP_QSTR_os) },
    #if MICROPYTHON_FEATURE_RANDOM
    { MP_ROM_QSTR(MP_QSTR_urandom), MP_ROM_PTR(&os_urandom_obj) },
    #endif
};
static MP_DEFINE_CONST_DICT(os_globals, os_globals_table);

const mp_obj_module_t micropython_module_os = {
    .base = { &mp_type_module },
    .globals = (mp_obj_dict_t *)&os_globals,
};

MP_REGISTER_EXTENSIBLE_MODULE(MP_QSTR_os, micropython_module_os);

#endif

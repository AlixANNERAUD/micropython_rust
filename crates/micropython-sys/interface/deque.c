// `collections.deque`: `py/objdeque.c` of MicroPython, with another iterator and a limit for the
// maximum length. The build script does not compile `py/objdeque.c` by itself.
#include "py/runtime.h"

#if MICROPY_PY_COLLECTIONS_DEQUE

// UPSTREAM(deque-length): `deque` allocates `4 * (maxlen + 1)` bytes, or 8 with 64-bit pointers,
// with no check of the product. It then writes after the end of a small table. A deque that does
// not fit in the heap raises `MemoryError` here. Remove this function when `deque_make_new` checks.
static mp_int_t micropython_deque_length(mp_obj_t object) {
    mp_int_t length = mp_obj_get_int(object);
    size_t heap = MP_STATE_MEM(area).gc_pool_end - MP_STATE_MEM(area).gc_pool_start;
    if (length > 0 && (size_t)length > heap / sizeof(mp_obj_t)) {
        m_malloc_fail(SIZE_MAX);
    }
    return length;
}
#define mp_obj_get_int(object) micropython_deque_length(object)
// The type at the end of this file replaces the one of MicroPython, which has no iterator here.
#define mp_type_deque micropython_unused_deque_type
#include "py/objdeque.c"
#undef mp_type_deque

// UPSTREAM(deque-iteration): the iterator of MicroPython goes on until it reaches the end of the
// deque, and `append` moves this end. `d.extend(d)` is then a loop in C that nothing can stop.
// As in CPython, this iterator raises `RuntimeError` when the deque changes. Remove it, and set
// `MICROPY_PY_COLLECTIONS_DEQUE_ITER`, when the loop of MicroPython ends.
typedef struct {
    mp_obj_base_t base;
    const mp_obj_deque_t *deque;
    // The two ends at the start of the loop. Each place between them has an item.
    size_t first;
    size_t end;
    size_t next;
} iterator_t;

static mp_obj_t iterator_next(mp_obj_t self_in) {
    iterator_t *self = MP_OBJ_TO_PTR(self_in);
    const mp_obj_deque_t *deque = self->deque;
    if (deque->i_get != self->first || deque->i_put != self->end) {
        mp_raise_msg(&mp_type_RuntimeError, MP_ERROR_TEXT("deque changed during iteration"));
    }
    if (self->next == self->end) {
        return MP_OBJ_STOP_ITERATION;
    }
    mp_obj_t item = deque->items[self->next];
    if (++self->next == deque->alloc) {
        self->next = 0;
    }
    return item;
}

static MP_DEFINE_CONST_OBJ_TYPE(
    iterator_type, MP_QSTR_iterator, MP_TYPE_FLAG_ITER_IS_ITERNEXT, iter, iterator_next);

// The iterator does not fit in `buffer`.
static mp_obj_t iterator_new(mp_obj_t self_in, mp_obj_iter_buf_t *buffer) {
    (void)buffer;
    const mp_obj_deque_t *deque = MP_OBJ_TO_PTR(self_in);
    iterator_t *iterator = mp_obj_malloc(iterator_t, &iterator_type);
    iterator->deque = deque;
    iterator->first = deque->i_get;
    iterator->end = deque->i_put;
    iterator->next = deque->i_get;
    return MP_OBJ_FROM_PTR(iterator);
}

MP_DEFINE_CONST_OBJ_TYPE(
    mp_type_deque,
    MP_QSTR_deque,
    MP_TYPE_FLAG_ITER_IS_GETITER,
    make_new, deque_make_new,
    unary_op, deque_unary_op,
    subscr, deque_subscr,
    iter, iterator_new,
    locals_dict, &deque_locals_dict
    );

#endif

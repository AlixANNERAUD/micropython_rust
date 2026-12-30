// The functions that the crate compiles from `lib/libm` of MicroPython, and the constants of the
// C standard.
#pragma once

// Each global name of `lib/libm` gets a prefix, so that a program can also link a C math library.
#define acosf micropython_acosf
#define acoshf micropython_acoshf
#define asinf micropython_asinf
#define asinhf micropython_asinhf
#define atan2f micropython_atan2f
#define atanf micropython_atanf
#define atanhf micropython_atanhf
#define ceilf micropython_ceilf
#define cosf micropython_cosf
#define coshf micropython_coshf
#define erfcf micropython_erfcf
#define erff micropython_erff
#define expf micropython_expf
#define expm1f micropython_expm1f
#define __expo2f micropython___expo2f
#define floorf micropython_floorf
#define fmodf micropython_fmodf
#define __fpclassifyf micropython___fpclassifyf
#define frexpf micropython_frexpf
#define __ieee754_lgammaf_r micropython___ieee754_lgammaf_r
#define __ieee754_rem_pio2f micropython___ieee754_rem_pio2f
#define __kernel_cosf micropython___kernel_cosf
#define __kernel_rem_pio2f micropython___kernel_rem_pio2f
#define __kernel_sinf micropython___kernel_sinf
#define __kernel_tanf micropython___kernel_tanf
#define ldexpf micropython_ldexpf
#define lgammaf micropython_lgammaf
#define log10f micropython_log10f
#define log1pf micropython_log1pf
#define logf micropython_logf
#define modff micropython_modff
#define nearbyintf micropython_nearbyintf
#define powf micropython_powf
#define roundf micropython_roundf
#define scalbnf micropython_scalbnf
#define __signbitf micropython___signbitf
#define sinf micropython_sinf
#define sinhf micropython_sinhf
#define sqrtf micropython_sqrtf
#define tanf micropython_tanf
#define tanhf micropython_tanhf
#define tgammaf micropython_tgammaf
#define truncf micropython_truncf

// `lib/libm` uses these names. A C library usually declares them.
typedef __INT32_TYPE__ __int32_t;
typedef __UINT32_TYPE__ __uint32_t;
typedef __UINT8_TYPE__ __uint8_t;

#define NAN (__builtin_nanf(""))
#define INFINITY (__builtin_inff())
#define HUGE_VAL (__builtin_huge_val())
#define FP_NAN 0
#define FP_INFINITE 1
#define FP_ZERO 2
#define FP_SUBNORMAL 3
#define FP_NORMAL 4
#define fpclassify(x) (__builtin_fpclassify(FP_NAN, FP_INFINITE, FP_NORMAL, FP_SUBNORMAL, FP_ZERO, (x)))
#define isfinite(x) (__builtin_isfinite(x))
#define isinf(x) (__builtin_isinf(x))
#define isnan(x) (__builtin_isnan(x))
#define isnormal(x) (__builtin_isnormal(x))
#define signbit(x) (__builtin_signbit(x))
#define fabsf(x) (__builtin_fabsf(x))
#define nanf(text) (__builtin_nanf(text))
// Not a call: `compiler_builtins` of Rust 1.85 has no `copysignf` for each target.
#define copysignf(x, y) (__builtin_copysignf((x), (y)))
float acosf(float), acoshf(float), asinf(float), asinhf(float), atan2f(float, float), atanf(float);
float atanhf(float), ceilf(float), cosf(float), coshf(float), erfcf(float), erff(float);
float expf(float), expm1f(float), floorf(float), fmodf(float, float), frexpf(float, int *);
float ldexpf(float, int), lgammaf(float), log10f(float), log1pf(float), logf(float);
float modff(float, float *), nearbyintf(float), powf(float, float), roundf(float), scalbnf(float, int);
float sinf(float), sinhf(float), sqrtf(float), tanf(float), tanhf(float), tgammaf(float), truncf(float);

#pragma once
#include <stddef.h>
/* The freestanding target has no libc heap. Only static contexts are valid. */
#define malloc(size) (__builtin_trap(), (void *)0)
#define calloc(count, size) (__builtin_trap(), (void *)0)
#define free(pointer) __builtin_trap()
/* zstd-sys compiles encoder objects too. These are discarded at link time. */
#define abs(x) __builtin_abs(x)
#define qsort(...) __builtin_trap()

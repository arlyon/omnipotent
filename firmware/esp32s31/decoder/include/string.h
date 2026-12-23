#pragma once
/* LLVM lowers these to instructions or the target's compiler-builtins. */
#define memcpy __builtin_memcpy
#define memmove __builtin_memmove
#define memset __builtin_memset
#define memcmp __builtin_memcmp

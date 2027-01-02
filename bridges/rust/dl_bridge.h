#pragma once
#include <stdint.h>
uintptr_t lilith_dl_open(const char *exe, uint64_t exe_len);
int32_t lilith_dl_send(uintptr_t handle, const char *line, uint64_t line_len);
uint64_t lilith_dl_read(uintptr_t handle, char *out, uint64_t cap);
void lilith_dl_close(uintptr_t handle);
uintptr_t lilith_fs_open(const char *exe, uint64_t exe_len);
int32_t lilith_fs_send(uintptr_t handle, const char *line, uint64_t line_len);
uint64_t lilith_fs_read(uintptr_t handle, char *out, uint64_t cap);
void lilith_fs_close(uintptr_t handle);
uint64_t lilith_fs_exe_dir(char *out, uint64_t cap);

#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <stdint.h>
#include <stdlib.h>
#include <stdio.h>
#include <string.h>
#include "dl_bridge.h"

typedef struct {
    HANDLE process, thread, input, output;
    char pending[65536];
    DWORD used;
} DlPipe;

uintptr_t lilith_dl_open(const char *exe, uint64_t exe_len) {
    SECURITY_ATTRIBUTES sa = { sizeof(sa), NULL, TRUE };
    HANDLE child_in_r = NULL, parent_in_w = NULL, parent_out_r = NULL, child_out_w = NULL;
    if (!CreatePipe(&child_in_r, &parent_in_w, &sa, 0) ||
        !CreatePipe(&parent_out_r, &child_out_w, &sa, 0)) return 0;
    SetHandleInformation(parent_in_w, HANDLE_FLAG_INHERIT, 0);
    SetHandleInformation(parent_out_r, HANDLE_FLAG_INHERIT, 0);
    STARTUPINFOA si; PROCESS_INFORMATION pi;
    ZeroMemory(&si, sizeof(si)); ZeroMemory(&pi, sizeof(pi));
    si.cb = sizeof(si); si.dwFlags = STARTF_USESTDHANDLES;
    si.hStdInput = child_in_r; si.hStdOutput = child_out_w; si.hStdError = child_out_w;
    char cmd[32768];
    if (exe_len + 3 > sizeof(cmd)) return 0;
    cmd[0] = '"'; memcpy(cmd + 1, exe, (size_t)exe_len); cmd[exe_len + 1] = '"'; cmd[exe_len + 2] = 0;
    BOOL ok = CreateProcessA(NULL, cmd, NULL, NULL, TRUE, CREATE_NO_WINDOW, NULL, NULL, &si, &pi);
    CloseHandle(child_in_r); CloseHandle(child_out_w);
    if (!ok) { CloseHandle(parent_in_w); CloseHandle(parent_out_r); return 0; }
    DlPipe *p = (DlPipe *)calloc(1, sizeof(DlPipe));
    if (!p) { TerminateProcess(pi.hProcess, 1); return 0; }
    p->process = pi.hProcess; p->thread = pi.hThread; p->input = parent_in_w; p->output = parent_out_r;
    return (uintptr_t)p;
}

int32_t lilith_dl_send(uintptr_t handle, const char *line, uint64_t line_len) {
    DlPipe *p = (DlPipe *)handle; if (!p || !line) return 0;
    DWORD n = (DWORD)line_len, wrote = 0;
    if (!WriteFile(p->input, line, n, &wrote, NULL) || wrote != n) return 0;
    return WriteFile(p->input, "\n", 1, &wrote, NULL) && wrote == 1;
}

static uint64_t take_line(DlPipe *p, char *out, uint64_t cap) {
    for (DWORD i = 0; i < p->used; ++i) if (p->pending[i] == '\n') {
        DWORD len = i < cap - 1 ? i : (DWORD)cap - 1;
        memcpy(out, p->pending, len); out[len] = 0;
        memmove(p->pending, p->pending + i + 1, p->used - i - 1);
        p->used -= i + 1;
        return len;
    }
    return 0;
}

uint64_t lilith_dl_read(uintptr_t handle, char *out, uint64_t cap) {
    DlPipe *p = (DlPipe *)handle; if (!p || !out || cap < 2) return 0;
    // Drain already-buffered complete lines before reading more from the child.
    // Otherwise a burst of progress events can fill `pending` with unread lines.
    uint64_t line = take_line(p, out, cap);
    if (line > 0) return line;
    DWORD avail = 0;
    if (!PeekNamedPipe(p->output, NULL, 0, NULL, &avail, NULL) || avail == 0) return 0;
    if (p->used + 1 >= sizeof(p->pending)) return 0;
    DWORD room = (DWORD)(sizeof(p->pending) - p->used - 1);
    DWORD take = avail > 4096 ? 4096 : avail;
    if (take > room) take = room;
    DWORD got = 0;
    if (!ReadFile(p->output, p->pending + p->used, take, &got, NULL) || got == 0) return 0;
    p->used += got;
    return take_line(p, out, cap);
}

void lilith_dl_close(uintptr_t handle) {
    DlPipe *p = (DlPipe *)handle; if (!p) return;
    const char *bye = "{\"v\":1,\"id\":0,\"cmd\":\"quit\"}";
    lilith_dl_send(handle, bye, strlen(bye));
    CloseHandle(p->input); CloseHandle(p->output);
    WaitForSingleObject(p->process, 1000);
    if (WaitForSingleObject(p->process, 0) == WAIT_TIMEOUT) TerminateProcess(p->process, 0);
    CloseHandle(p->process); CloseHandle(p->thread); free(p);
}

uintptr_t lilith_fs_open(const char *exe, uint64_t exe_len) { return lilith_dl_open(exe, exe_len); }
int32_t lilith_fs_send(uintptr_t handle, const char *line, uint64_t line_len) { return lilith_dl_send(handle, line, line_len); }
uint64_t lilith_fs_read(uintptr_t handle, char *out, uint64_t cap) { return lilith_dl_read(handle, out, cap); }
void lilith_fs_close(uintptr_t handle) { lilith_dl_close(handle); }

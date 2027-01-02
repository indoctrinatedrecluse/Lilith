#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include "dl_bridge.h"

#define DL_INITIAL_CAP (64u * 1024u)
#define DL_MAX_PENDING (32u * 1024u * 1024u)
#define DL_READ_CHUNK  (16u * 1024u)

typedef struct {
    HANDLE process;
    HANDLE thread;
    HANDLE input;
    HANDLE output;
    HANDLE err_output;
    char  *pending;
    size_t used;
    size_t cap;
    int    discarding_long_line;
} DlPipe;

static void close_handle_safe(HANDLE *h) {
    if (h && *h) {
        CloseHandle(*h);
        *h = NULL;
    }
}

static void drain_stderr(DlPipe *p) {
    if (!p || !p->err_output) return;
    char scratch[4096];
    for (;;) {
        DWORD avail = 0;
        if (!PeekNamedPipe(p->err_output, NULL, 0, NULL, &avail, NULL) || avail == 0) break;
        DWORD take = avail > sizeof(scratch) ? (DWORD)sizeof(scratch) : avail;
        DWORD got = 0;
        if (!ReadFile(p->err_output, scratch, take, &got, NULL) || got == 0) break;
    }
}

static int ensure_pending_room(DlPipe *p, size_t need) {
    if (p->used + need + 1 <= p->cap) return 1;
    size_t next = p->cap ? p->cap : DL_INITIAL_CAP;
    while (next < p->used + need + 1) {
        if (next >= DL_MAX_PENDING) return 0;
        if (next > DL_MAX_PENDING / 2) next = DL_MAX_PENDING;
        else next *= 2;
    }
    char *grown = (char *)realloc(p->pending, next);
    if (!grown) return 0;
    p->pending = grown;
    p->cap = next;
    return 1;
}

static int write_all_pipe(HANDLE h, const char *data, size_t len) {
    size_t off = 0;
    while (off < len) {
        DWORD chunk = (len - off) > (size_t)0x40000000u ? (DWORD)0x40000000u : (DWORD)(len - off);
        DWORD wrote = 0;
        if (!WriteFile(h, data + off, chunk, &wrote, NULL) || wrote == 0) return 0;
        off += (size_t)wrote;
    }
    return 1;
}

static wchar_t *utf8_to_wide_quoted(const char *src, size_t src_len) {
    if (!src || src_len == 0 || src_len > 32760) return NULL;
    int wlen = MultiByteToWideChar(CP_UTF8, 0, src, (int)src_len, NULL, 0);
    if (wlen <= 0 || wlen > 32760) return NULL;
    wchar_t *out = (wchar_t *)calloc((size_t)wlen + 3, sizeof(wchar_t));
    if (!out) return NULL;
    out[0] = L'"';
    int copied = MultiByteToWideChar(CP_UTF8, 0, src, (int)src_len, out + 1, wlen);
    if (copied != wlen) {
        free(out);
        return NULL;
    }
    out[wlen + 1] = L'"';
    out[wlen + 2] = L'\0';
    return out;
}

uintptr_t lilith_dl_open(const char *exe, uint64_t exe_len) {
    if (!exe || exe_len == 0) return 0;
    wchar_t *cmd = utf8_to_wide_quoted(exe, (size_t)exe_len);
    if (!cmd) return 0;

    SECURITY_ATTRIBUTES sa = { sizeof(sa), NULL, TRUE };
    HANDLE child_in_r = NULL, parent_in_w = NULL;
    HANDLE parent_out_r = NULL, child_out_w = NULL;
    HANDLE parent_err_r = NULL, child_err_w = NULL;

    if (!CreatePipe(&child_in_r, &parent_in_w, &sa, 0) ||
        !CreatePipe(&parent_out_r, &child_out_w, &sa, 0) ||
        !CreatePipe(&parent_err_r, &child_err_w, &sa, 0)) {
        close_handle_safe(&child_in_r); close_handle_safe(&parent_in_w);
        close_handle_safe(&parent_out_r); close_handle_safe(&child_out_w);
        close_handle_safe(&parent_err_r); close_handle_safe(&child_err_w);
        free(cmd);
        return 0;
    }

    SetHandleInformation(parent_in_w, HANDLE_FLAG_INHERIT, 0);
    SetHandleInformation(parent_out_r, HANDLE_FLAG_INHERIT, 0);
    SetHandleInformation(parent_err_r, HANDLE_FLAG_INHERIT, 0);

    STARTUPINFOW si;
    PROCESS_INFORMATION pi;
    ZeroMemory(&si, sizeof(si));
    ZeroMemory(&pi, sizeof(pi));
    si.cb = sizeof(si);
    si.dwFlags = STARTF_USESTDHANDLES;
    si.hStdInput = child_in_r;
    si.hStdOutput = child_out_w;
    si.hStdError = child_err_w;

    BOOL ok = CreateProcessW(NULL, cmd, NULL, NULL, TRUE, CREATE_NO_WINDOW, NULL, NULL, &si, &pi);
    free(cmd);
    close_handle_safe(&child_in_r);
    close_handle_safe(&child_out_w);
    close_handle_safe(&child_err_w);

    if (!ok) {
        close_handle_safe(&parent_in_w);
        close_handle_safe(&parent_out_r);
        close_handle_safe(&parent_err_r);
        return 0;
    }

    DlPipe *p = (DlPipe *)calloc(1, sizeof(DlPipe));
    char *buf = (char *)malloc(DL_INITIAL_CAP);
    if (!p || !buf) {
        free(buf);
        free(p);
        TerminateProcess(pi.hProcess, 1);
        close_handle_safe(&pi.hProcess);
        close_handle_safe(&pi.hThread);
        close_handle_safe(&parent_in_w);
        close_handle_safe(&parent_out_r);
        close_handle_safe(&parent_err_r);
        return 0;
    }

    p->process = pi.hProcess;
    p->thread = pi.hThread;
    p->input = parent_in_w;
    p->output = parent_out_r;
    p->err_output = parent_err_r;
    p->pending = buf;
    p->cap = DL_INITIAL_CAP;
    p->used = 0;
    p->discarding_long_line = 0;
    return (uintptr_t)p;
}

int32_t lilith_dl_send(uintptr_t handle, const char *line, uint64_t line_len) {
    DlPipe *p = (DlPipe *)handle;
    if (!p || !p->input || !line) return 0;
    drain_stderr(p);
    if (line_len > 0 && !write_all_pipe(p->input, line, (size_t)line_len)) return 0;
    return write_all_pipe(p->input, "\n", 1);
}

static uint64_t take_line(DlPipe *p, char *out, uint64_t cap) {
    for (size_t i = 0; i < p->used; ++i) {
        if (p->pending[i] == '\n') {
            size_t line_len = i;
            if (line_len > 0 && p->pending[line_len - 1] == '\r') {
                line_len -= 1;
            }
            size_t copy_len = line_len < (size_t)(cap - 1) ? line_len : (size_t)(cap - 1);
            memcpy(out, p->pending, copy_len);
            out[copy_len] = '\0';
            size_t remain = p->used - (i + 1);
            if (remain > 0) {
                memmove(p->pending, p->pending + i + 1, remain);
            }
            p->used = remain;
            return (uint64_t)copy_len;
        }
    }
    return 0;
}

uint64_t lilith_dl_read(uintptr_t handle, char *out, uint64_t cap) {
    DlPipe *p = (DlPipe *)handle;
    if (!p || !p->output || !out || cap < 2) return 0;
    drain_stderr(p);

    // Always drain buffered complete lines before reading more from the pipe.
    if (!p->discarding_long_line) {
        uint64_t ready = take_line(p, out, cap);
        if (ready > 0) return ready;
    }

    for (int rounds = 0; rounds < 8; ++rounds) {
        DWORD avail = 0;
        if (!PeekNamedPipe(p->output, NULL, 0, NULL, &avail, NULL) || avail == 0) return 0;

        if (p->discarding_long_line) {
            char scratch[4096];
            DWORD take = avail > sizeof(scratch) ? (DWORD)sizeof(scratch) : avail;
            DWORD got = 0;
            if (!ReadFile(p->output, scratch, take, &got, NULL) || got == 0) return 0;
            for (DWORD i = 0; i < got; ++i) {
                if (scratch[i] == '\n') {
                    p->discarding_long_line = 0;
                    size_t rest = (size_t)(got - (i + 1));
                    if (rest > 0 && ensure_pending_room(p, rest)) {
                        memcpy(p->pending, scratch + i + 1, rest);
                        p->used = rest;
                    }
                    break;
                }
            }
            if (p->discarding_long_line) continue;
            uint64_t ready = take_line(p, out, cap);
            if (ready > 0) return ready;
            continue;
        }

        size_t take = avail > DL_READ_CHUNK ? DL_READ_CHUNK : (size_t)avail;
        if (!ensure_pending_room(p, take)) {
            // Hard ceiling reached (>32 MiB single JSON line): discard until newline
            // rather than wedging the pipe permanently.
            p->used = 0;
            p->discarding_long_line = 1;
            continue;
        }
        DWORD got = 0;
        if (!ReadFile(p->output, p->pending + p->used, (DWORD)take, &got, NULL) || got == 0) return 0;
        p->used += (size_t)got;

        uint64_t ready = take_line(p, out, cap);
        if (ready > 0) return ready;
    }
    return 0;
}

void lilith_dl_close(uintptr_t handle) {
    DlPipe *p = (DlPipe *)handle;
    if (!p) return;
    if (p->input) {
        const char *bye = "{\"v\":1,\"id\":0,\"cmd\":\"quit\"}";
        write_all_pipe(p->input, bye, strlen(bye));
        write_all_pipe(p->input, "\n", 1);
        // Close stdin so the child sees EOF and flushes cleanly even if quit wasn't read yet.
        close_handle_safe(&p->input);
    }
    if (p->process) {
        DWORD wait_rc = WaitForSingleObject(p->process, 2000);
        if (wait_rc == WAIT_TIMEOUT) {
            TerminateProcess(p->process, 0);
            WaitForSingleObject(p->process, 500);
        }
    }
    drain_stderr(p);
    close_handle_safe(&p->output);
    close_handle_safe(&p->err_output);
    close_handle_safe(&p->process);
    close_handle_safe(&p->thread);
    free(p->pending);
    free(p);
}

uint64_t lilith_fs_exe_dir(char *out, uint64_t cap) {
    if (!out || cap < 2) return 0;
    wchar_t wpath[MAX_PATH * 4];
    DWORD wn = GetModuleFileNameW(NULL, wpath, (DWORD)(sizeof(wpath) / sizeof(wpath[0])));
    if (wn == 0 || wn >= (DWORD)(sizeof(wpath) / sizeof(wpath[0]))) return 0;
    wchar_t *slash = NULL;
    for (DWORD i = 0; i < wn; ++i) {
        if (wpath[i] == L'\\' || wpath[i] == L'/') slash = &wpath[i];
    }
    if (!slash) return 0;
    int dir_wlen = (int)(slash - wpath);
    if (dir_wlen <= 0) return 0;
    int need = WideCharToMultiByte(CP_UTF8, 0, wpath, dir_wlen, NULL, 0, NULL, NULL);
    if (need <= 0 || (uint64_t)need >= cap) return 0;
    int got = WideCharToMultiByte(CP_UTF8, 0, wpath, dir_wlen, out, (int)cap - 1, NULL, NULL);
    if (got <= 0) return 0;
    out[got] = '\0';
    return (uint64_t)got;
}

uintptr_t lilith_fs_open(const char *exe, uint64_t exe_len) { return lilith_dl_open(exe, exe_len); }
int32_t lilith_fs_send(uintptr_t handle, const char *line, uint64_t line_len) { return lilith_dl_send(handle, line, line_len); }
uint64_t lilith_fs_read(uintptr_t handle, char *out, uint64_t cap) { return lilith_dl_read(handle, out, cap); }
void lilith_fs_close(uintptr_t handle) { lilith_dl_close(handle); }

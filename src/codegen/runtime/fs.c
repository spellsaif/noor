#ifdef _WIN32
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
#include <direct.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
int noor_fs_exists(const char *path) {
    DWORD attr = GetFileAttributesA(path);
    return attr != INVALID_FILE_ATTRIBUTES ? 1 : 0;
}
int noor_fs_is_file(const char *path) {
    DWORD attr = GetFileAttributesA(path);
    return (attr != INVALID_FILE_ATTRIBUTES && !(attr & FILE_ATTRIBUTE_DIRECTORY)) ? 1 : 0;
}
int noor_fs_is_dir(const char *path) {
    DWORD attr = GetFileAttributesA(path);
    return (attr != INVALID_FILE_ATTRIBUTES && (attr & FILE_ATTRIBUTE_DIRECTORY)) ? 1 : 0;
}
int noor_fs_mkdir(const char *path) {
    return _mkdir(path);
}
int noor_fs_remove_file(const char *path) {
    return remove(path);
}
int noor_fs_remove_dir(const char *path) {
    return _rmdir(path);
}
int noor_fs_rename(const char *src, const char *dst) {
    if (!src || !dst) return -1;
    return MoveFileExA(src, dst, MOVEFILE_REPLACE_EXISTING) ? 0 : -1;
}
long long noor_fs_file_size(const char *path) {
    WIN32_FILE_ATTRIBUTE_DATA fad;
    if (!path || !GetFileAttributesExA(path, GetFileExInfoStandard, &fad)) return -1LL;
    if (fad.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY) return -1LL;
    return ((long long)fad.nFileSizeHigh << 32) | (long long)fad.nFileSizeLow;
}
long long noor_fs_modified_ms(const char *path) {
    WIN32_FILE_ATTRIBUTE_DATA fad;
    if (!path || !GetFileAttributesExA(path, GetFileExInfoStandard, &fad)) return -1LL;
    ULARGE_INTEGER ui;
    ui.LowPart = fad.ftLastWriteTime.dwLowDateTime;
    ui.HighPart = fad.ftLastWriteTime.dwHighDateTime;
    const unsigned long long EPOCH_DIFF = 116444736000000000ULL;
    if (ui.QuadPart < EPOCH_DIFF) return 0LL;
    return (long long)((ui.QuadPart - EPOCH_DIFF) / 10000ULL);
}
typedef struct __NoorWinDir {
    HANDLE handle;
    WIN32_FIND_DATAA data;
    int first_pending;
} __NoorWinDir;
void *noor_fs_dir_open(const char *path) {
    if (!path) return (void *)0;
    size_t n = strlen(path);
    char *pat = (char *)malloc(n + 4);
    if (!pat) return (void *)0;
    memcpy(pat, path, n);
    if (n > 0 && pat[n - 1] != '\\' && pat[n - 1] != '/') pat[n++] = '\\';
    pat[n++] = '*';
    pat[n] = '\0';
    __NoorWinDir *d = (__NoorWinDir *)malloc(sizeof(__NoorWinDir));
    if (!d) { free(pat); return (void *)0; }
    d->handle = FindFirstFileA(pat, &d->data);
    free(pat);
    if (d->handle == INVALID_HANDLE_VALUE) { free(d); return (void *)0; }
    d->first_pending = 1;
    return (void *)d;
}
void *noor_fs_dir_next(void *handle) {
    if (!handle) return (void *)0;
    __NoorWinDir *d = (__NoorWinDir *)handle;
    while (1) {
        if (d->first_pending) {
            d->first_pending = 0;
        } else {
            if (!FindNextFileA(d->handle, &d->data)) return (void *)0;
        }
        const char *name = d->data.cFileName;
        if (name[0] == '.' && (name[1] == '\0' || (name[1] == '.' && name[2] == '\0'))) {
            continue;
        }
        return (void *)name;
    }
}
void noor_fs_dir_close(void *handle) {
    if (!handle) return;
    __NoorWinDir *d = (__NoorWinDir *)handle;
    FindClose(d->handle);
    free(d);
}
#else
#include <sys/stat.h>
#include <dirent.h>
#include <unistd.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
int noor_fs_exists(const char *path) {
    struct stat st;
    return stat(path, &st) == 0 ? 1 : 0;
}
int noor_fs_is_file(const char *path) {
    struct stat st;
    return (stat(path, &st) == 0 && S_ISREG(st.st_mode)) ? 1 : 0;
}
int noor_fs_is_dir(const char *path) {
    struct stat st;
    return (stat(path, &st) == 0 && S_ISDIR(st.st_mode)) ? 1 : 0;
}
int noor_fs_mkdir(const char *path) {
    return mkdir(path, 0755);
}
int noor_fs_remove_file(const char *path) {
    return remove(path);
}
int noor_fs_remove_dir(const char *path) {
    return rmdir(path);
}
int noor_fs_rename(const char *src, const char *dst) {
    if (!src || !dst) return -1;
    return rename(src, dst) == 0 ? 0 : -1;
}
long long noor_fs_file_size(const char *path) {
    struct stat st;
    if (!path || stat(path, &st) != 0 || !S_ISREG(st.st_mode)) return -1LL;
    return (long long)st.st_size;
}
long long noor_fs_modified_ms(const char *path) {
    struct stat st;
    if (!path || stat(path, &st) != 0) return -1LL;
#if defined(__APPLE__)
    return (long long)st.st_mtimespec.tv_sec * 1000LL + (long long)(st.st_mtimespec.tv_nsec / 1000000L);
#elif defined(_POSIX_C_SOURCE) && _POSIX_C_SOURCE >= 200809L
    return (long long)st.st_mtim.tv_sec * 1000LL + (long long)(st.st_mtim.tv_nsec / 1000000L);
#else
    return (long long)st.st_mtime * 1000LL;
#endif
}
void *noor_fs_dir_open(const char *path) {
    if (!path) return (void *)0;
    return (void *)opendir(path);
}
void *noor_fs_dir_next(void *handle) {
    if (!handle) return (void *)0;
    DIR *d = (DIR *)handle;
    struct dirent *ent;
    while ((ent = readdir(d)) != 0) {
        const char *name = ent->d_name;
        if (name[0] == '.' && (name[1] == '\0' || (name[1] == '.' && name[2] == '\0'))) {
            continue;
        }
        return (void *)name;
    }
    return (void *)0;
}
void noor_fs_dir_close(void *handle) {
    if (!handle) return;
    closedir((DIR *)handle);
}
#endif
int noor_fs_copy_file(const char *src, const char *dst) {
    if (!src || !dst || !noor_fs_is_file(src)) return -1;
    FILE *in_f = fopen(src, "rb");
    if (!in_f) return -1;
    FILE *out_f = fopen(dst, "wb");
    if (!out_f) { fclose(in_f); return -1; }
    char buf[16384];
    size_t n;
    int err = 0;
    while ((n = fread(buf, 1, sizeof(buf), in_f)) > 0) {
        if (fwrite(buf, 1, n, out_f) != n) { err = 1; break; }
    }
    if (ferror(in_f)) err = 1;
    if (fclose(out_f) != 0) err = 1;
    fclose(in_f);
    return err ? -1 : 0;
}

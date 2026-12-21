void noor_io_print_cstr(const char *s) {
    fputs(s, stdout);
}
void noor_io_eprint_cstr(const char *s) {
    fputs(s, stderr);
}
void noor_io_flush_stdout(void) {
    fflush(stdout);
}
void noor_io_flush_stderr(void) {
    fflush(stderr);
}
void *noor_io_read_line_ptr(void) {
    size_t cap = 64;
    size_t len = 0;
    char *buf = (char *)malloc(cap);
    if (!buf) return (void *)0;
    int ch;
    while ((ch = fgetc(stdin)) != EOF) {
        if (ch == '\n') break;
        if (len + 1 >= cap) {
            size_t next_cap = cap * 2;
            char *next = (char *)realloc(buf, next_cap);
            if (!next) { free(buf); return (void *)0; }
            buf = next;
            cap = next_cap;
        }
        buf[len++] = (char)ch;
    }
    if (ch == EOF && len == 0) {
        free(buf);
        return (void *)0;
    }
    if (len > 0 && buf[len - 1] == '\r') {
        len--;
    }
    buf[len] = '\0';
    return (void *)buf;
}
void *noor_io_read_all_ptr(void) {
    size_t cap = 4096;
    size_t len = 0;
    char *buf = (char *)malloc(cap);
    if (!buf) return (void *)0;
    for (;;) {
        if (len + 4096 + 1 > cap) {
            size_t next_cap = cap * 2;
            while (next_cap < len + 4096 + 1) next_cap *= 2;
            char *next = (char *)realloc(buf, next_cap);
            if (!next) { free(buf); return (void *)0; }
            buf = next;
            cap = next_cap;
        }
        size_t n = fread(buf + len, 1, 4096, stdin);
        len += n;
        if (n < 4096) {
            if (ferror(stdin)) {
                free(buf);
                return (void *)0;
            }
            break;
        }
    }
    buf[len] = '\0';
    return (void *)buf;
}
void noor_io_free_ptr(void *p) {
    free(p);
}

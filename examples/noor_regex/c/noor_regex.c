#include "noor_regex.h"

int noor_glob_match(const char *pat, const char *txt) {
    while (*pat && *txt) {
        if (*pat == '*') {
            pat++;
            if (!*pat) return 1;
            while (*txt) {
                if (noor_glob_match(pat, txt)) return 1;
                txt++;
            }
            return 0;
        }
        if (*pat == '?' || *pat == *txt) {
            pat++;
            txt++;
        } else {
            return 0;
        }
    }
    while (*pat == '*') pat++;
    return (*pat == '\0' && *txt == '\0');
}

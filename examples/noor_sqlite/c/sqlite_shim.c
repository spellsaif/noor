#include "sqlite_shim.h"

#define MAX_ROWS 128

static struct {
    int in_use;
    long long keys[MAX_ROWS];
    long long vals[MAX_ROWS];
    int count;
} g_db[4];

long long noor_sql_open_mem(void) {
    for (int i = 0; i < 4; i++) {
        if (!g_db[i].in_use) {
            g_db[i].in_use = 1;
            g_db[i].count = 0;
            return (long long)i;
        }
    }
    return -1;
}

long long noor_sql_put(long long db_id, long long key, long long val) {
    if (db_id < 0 || db_id >= 4 || !g_db[db_id].in_use) return -1;
    for (int i = 0; i < g_db[db_id].count; i++) {
        if (g_db[db_id].keys[i] == key) {
            g_db[db_id].vals[i] = val;
            return 0;
        }
    }
    if (g_db[db_id].count >= MAX_ROWS) return -2;
    int idx = g_db[db_id].count++;
    g_db[db_id].keys[idx] = key;
    g_db[db_id].vals[idx] = val;
    return 0;
}

long long noor_sql_get(long long db_id, long long key) {
    if (db_id < 0 || db_id >= 4 || !g_db[db_id].in_use) return -1;
    for (int i = 0; i < g_db[db_id].count; i++) {
        if (g_db[db_id].keys[i] == key) {
            return g_db[db_id].vals[i];
        }
    }
    return -1;
}

long long noor_sql_count(long long db_id) {
    if (db_id < 0 || db_id >= 4 || !g_db[db_id].in_use) return -1;
    return (long long)g_db[db_id].count;
}

long long noor_sql_close(long long db_id) {
    if (db_id < 0 || db_id >= 4 || !g_db[db_id].in_use) return -1;
    g_db[db_id].in_use = 0;
    g_db[db_id].count = 0;
    return 0;
}

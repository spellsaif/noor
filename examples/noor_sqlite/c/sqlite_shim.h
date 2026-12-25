#ifndef NOOR_SQLITE_SHIM_H
#define NOOR_SQLITE_SHIM_H

long long noor_sql_open_mem(void);
long long noor_sql_put(long long db_id, long long key, long long val);
long long noor_sql_get(long long db_id, long long key);
long long noor_sql_count(long long db_id);
long long noor_sql_close(long long db_id);

#endif

// fdtest: what its parts share.
#pragma once
extern int failures; // of the checks so far
void check(int ok, const char *what);
int failed(void);
void senders(void);
void files(const char *dir);
void sockets_in(const char *dir);
void writable_place(const char *dir);
void read_only_place(const char *dir);
void record_locks(void);
void waits(void);
void unterwegs(void);
void made_files(void);
void times(const char *dir);
void watched(const char *dir);
void passed_on(const char *dir);
void times_kept(const char *dir, int look);
void late(const char *dir);
void kept_names(const char *dir, int pressure);

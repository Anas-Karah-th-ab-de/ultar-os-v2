/* rechtetest: what its two files share (rechtetest.c, rechtetest-zeiger.c) */
#include <sys/types.h>

/* failed checks so far */
extern int fails;
void say(const char *fmt, ...);
/* one line: the check held or not */
void check(const char *name, int ok);
/* the call must have failed with exactly this error */
void denied(const char *name, long r, int want);
/* run fn as the given user without any right; its failed checks count here */
void as(uid_t uid, gid_t gid, gid_t extra, int (*fn)(void));
/* the entry itself (a link is not followed) has this type and mode, owner and group */
int mode_is(const char *path, mode_t mode, uid_t uid, gid_t gid);
int put_file(const char *path, const char *text, mode_t mode);
int file_is(const char *path, const char *text);

/* symbolic links that an app keeps on the disk, below `dir` on a writable ext4 (rechtetest-zeiger.c) */
void links_of_apps(const char *dir);

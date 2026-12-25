// SPDX-License-Identifier: GPL-3.0-or-later
//
// The sounds, dictionaries and voices of eSpeak NG inside the program itself (tools/sprachausgabe/baue-espeak.sh): linked
// with `--wrap`, these functions take the place of the few calls the unmodified sources read files with. Only the names of
// the table exist, read-only; nothing on the disk is opened. So the program speaks in a cell that has no file at all
// (system/core/ultar-speech). What the C library would look for on the disk or ask the kernel at its start, and does without
// when there is no answer, is answered here too: a call the cell refuses would stand in the kernel's log at every line.
#include <dirent.h>
#include <errno.h>
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <time.h>

struct part {
	const char *name; // the whole path
	const unsigned char *begin, *end; // both NULL: a folder
};
extern const struct part parts[]; // ends with an empty name

static const struct part *find(const char *name)
{
	for (const struct part *p = parts; p->name; p++)
		if (name && strcmp(p->name, name) == 0)
			return p;
	errno = ENOENT;
	return NULL;
}

int __wrap_stat(const char *name, struct stat *st)
{
	const struct part *p = find(name);
	if (!p)
		return -1;
	memset(st, 0, sizeof(*st));
	st->st_mode = p->begin ? S_IFREG | 0444 : S_IFDIR | 0555;
	st->st_size = p->end - p->begin;
	return 0;
}

FILE *__wrap_fopen(const char *name, const char *mode)
{
	const struct part *p = find(name);
	if (!p)
		return NULL;
	if (!p->begin || mode[0] != 'r' || strchr(mode, '+')) {
		errno = p->begin ? EROFS : EISDIR;
		return NULL;
	}
	// (opened for reading only: the bytes are never written)
	return fmemopen((void *)p->begin, p->end - p->begin, "r");
}

// no locale files: the plain locale stays, the texts are read as UTF-8 by eSpeak NG itself
char *__wrap_setlocale(int category, const char *name)
{
	(void)category;
	return name ? NULL : "C";
}

// only the start of its noise: always the same one, so the same text always sounds the same. (A kernel without a clock page
// for programs, as the Ultar kernel, would be asked for the time with a call the cell refuses.)
time_t __wrap_time(time_t *t)
{
	if (t)
		*t = 0;
	return 0;
}

// where the program lies: only asked for libraries, there are none
const char *__wrap__dl_get_origin(void)
{
	return (const char *)-1;
}

// the size of the stack for new threads: the program starts none
int __wrap___getrlimit(int resource, void *limit)
{
	(void)resource;
	(void)limit;
	errno = ENOSYS;
	return -1;
}

int __wrap___getrlimit64(int resource, void *limit)
{
	return __wrap___getrlimit(resource, limit);
}

struct folder {
	const char *name;
	const struct part *next;
	struct dirent entry;
};

DIR *__wrap_opendir(const char *name)
{
	const struct part *p = find(name);
	if (!p || p->begin) {
		errno = p ? ENOTDIR : ENOENT;
		return NULL;
	}
	struct folder *f = calloc(1, sizeof(*f));
	if (f) {
		f->name = p->name;
		f->next = parts;
	}
	return (DIR *)f;
}

struct dirent *__wrap_readdir(DIR *dir)
{
	struct folder *f = (struct folder *)dir;
	size_t length = strlen(f->name);
	while (f->next->name) {
		const char *name = (f->next++)->name;
		if (strncmp(name, f->name, length) != 0 || name[length] != '/')
			continue;
		name += length + 1;
		if (strchr(name, '/') || strlen(name) >= sizeof(f->entry.d_name))
			continue;
		strcpy(f->entry.d_name, name);
		return &f->entry;
	}
	return NULL;
}

int __wrap_closedir(DIR *dir)
{
	free(dir);
	return 0;
}

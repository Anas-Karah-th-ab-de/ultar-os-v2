/* tvkey: a virtual remote control (uinput) for testing the TV box from the PC: tvkey up down ok back ... */
#include <fcntl.h>
#include <linux/uinput.h>
#include <stdio.h>
#include <string.h>
#include <sys/ioctl.h>
#include <unistd.h>
#include <stdlib.h>
static int code(const char *k) {
  struct { const char *n; int c; } t[] = {{"up",KEY_UP},{"down",KEY_DOWN},{"left",KEY_LEFT},{"right",KEY_RIGHT},
    {"ok",KEY_ENTER},{"enter",KEY_ENTER},{"select",KEY_SELECT},{"back",KEY_BACK},{"esc",KEY_ESC},{"home",KEY_HOMEPAGE},
    {"menu",KEY_MENU},{"vol+",KEY_VOLUMEUP},{"vol-",KEY_VOLUMEDOWN},{"mute",KEY_MUTE},{"space",KEY_SPACE},
    {"bksp",KEY_BACKSPACE},{"tab",KEY_TAB},{0,0}};
  for (int i = 0; t[i].n; i++) if (!strcmp(t[i].n, k)) return t[i].c;
  return atoi(k);
}
static void emit(int fd, int type, int c, int v) {
  struct input_event e; memset(&e, 0, sizeof e); e.type = type; e.code = c; e.value = v;
  if (write(fd, &e, sizeof e) != sizeof e) perror("write");
}
int main(int argc, char **argv) {
  int fd = open("/dev/uinput", O_WRONLY | O_NONBLOCK);
  if (fd < 0) { perror("/dev/uinput"); return 1; }
  ioctl(fd, UI_SET_EVBIT, EV_KEY);
  for (int k = 1; k < 256; k++) ioctl(fd, UI_SET_KEYBIT, k);
  struct uinput_user_dev u; memset(&u, 0, sizeof u);
  strcpy(u.name, "ultar-tv-remote"); u.id.bustype = BUS_VIRTUAL; u.id.vendor = 0x1209; u.id.product = 0x0002;
  if (write(fd, &u, sizeof u) != sizeof u || ioctl(fd, UI_DEV_CREATE) < 0) { perror("create"); return 1; }
  int wait = getenv("TVKEY_WAIT") ? atoi(getenv("TVKEY_WAIT")) : 2;
  sleep(wait); /* the seat and the compositor take the new device */
  for (int i = 1; i < argc; i++) {
    int c = code(argv[i]);
    if (c <= 0) { fprintf(stderr, "unknown key %s\n", argv[i]); continue; }
    emit(fd, EV_KEY, c, 1); emit(fd, EV_SYN, SYN_REPORT, 0); usleep(80000);
    emit(fd, EV_KEY, c, 0); emit(fd, EV_SYN, SYN_REPORT, 0); usleep(300000);
  }
  usleep(300000);
  ioctl(fd, UI_DEV_DESTROY); close(fd);
  return 0;
}

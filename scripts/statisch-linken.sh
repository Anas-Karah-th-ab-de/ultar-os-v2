#!/bin/sh
# The linker of the Linux targets (.cargo/config.toml): the C compiler, ULTAR_LINK_CC (default cc).
#
# In a static program (-static-pie / -static) rustc ends its list of static libraries with -Wl,-Bdynamic and may
# name a native library only after it ??? the cc crate's -lstdc++ of OpenH264 once ring had joined the graph of
# ultar-web. ld then took libstdc++.so: the program carried NEEDED libstdc++.so.6 and TLS relocations against errno,
# and glibc's start crashed before main (VMware image, apps on the Ultar kernel: signal 11). A static program has
# no dynamic library, so here -Wl,-Bdynamic is dropped and every -l is linked from its archive; the C library and
# libgcc are named once more at the end for what such a late archive needs (libstdc++ calls fputc, the unwinder ???).
# Other links pass through unchanged.
real=${ULTAR_LINK_CC:-cc}
static=
for a; do
  case $a in -static-pie | -static) static=1 ;; esac
done
[ -n "$static" ] || exec $real "$@"
dropped=
for a; do
  shift
  case $a in
    -Wl,-Bdynamic) dropped=1 ;;
    @*) # an argument file (very long command lines): the same, line by line
      f=$(mktemp) || exit 1
      grep -vx -e '-Wl,-Bdynamic' -e '"-Wl,-Bdynamic"' "${a#@}" >"$f"
      set -- "$@" "@$f" ;;
    *) set -- "$@" "$a" ;;
  esac
done
[ -z "$dropped" ] || set -- "$@" -Wl,--start-group -lm -lc -lgcc_eh -lgcc -Wl,--end-group
exec $real "$@"

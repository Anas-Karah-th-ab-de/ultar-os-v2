#!/usr/bin/env python3
"""The time zones for the clocks (src/zones.txt), taken from the zone files of this computer (IANA tz, public domain):

    python3 system/core/ultar-i18n/zones.py >system/core/ultar-i18n/src/zones.txt

One line for each rule in force now, as the zone files end with it (POSIX `TZ`), and the names of the zones it is for."""
import collections
import pathlib
import zoneinfo

ROOT = pathlib.Path("/usr/share/zoneinfo")
rules = collections.defaultdict(list)
for name in sorted(zoneinfo.available_timezones() - {"Factory", "localtime"}):
    rules[(ROOT / name).read_bytes().rsplit(b"\n", 2)[-2].decode()].append(name)
print("#", (ROOT / "tzdata.zi").open().readline().lstrip("# ").strip())
for rule, names in sorted(rules.items(), key=lambda r: r[1]):
    print(rule, *names)

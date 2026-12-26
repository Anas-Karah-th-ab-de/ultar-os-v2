"""How short of processors the host of a test machine is.

A processor of the machine that its host does not run stands still. The guest cannot tell, and every time measured in it grows by
that: on a computer with many jobs a gate then says of the kernel what is true of its host. Linux counts for each thread how long
it waited in the queues for a processor (/proc/<pid>/task/<thread>/schedstat), so a gate can take that out of its measure. On a
host with processors to spare nothing changes: there these times are next to nothing.

    host = Host(qemu.pid)                 the process of the machine
    before = host.times() … host.held(before)     ms its threads waited since then, one after the other: a delay along a way that
                                          goes through some of them is not the kernel's up to that much
    host.share(before)                    the part of the time in which they wanted a processor that they waited for one, 0 to 0.9
    host.watch() … host.longest           ms: the longest wait of one thread, looked at every 5 ms
    host.allows(limit, before)            what a share of the machine's own time may come to on this host: limit / (1 - share)"""
import os
import threading
import time


class Host:
    def __init__(self, pid):
        self.folder, self.longest, self.over = f"/proc/{pid}/task", 0.0, False

    def times(self):
        """{thread: (ms it had a processor, ms it waited for one)}; nothing where the host does not count"""
        all_of_them = {}
        try:
            for thread in os.listdir(self.folder):
                try:
                    with open(f"{self.folder}/{thread}/schedstat") as f:
                        ran, waited = f.read().split()[:2]
                    all_of_them[thread] = (int(ran) / 1e6, int(waited) / 1e6)
                except (OSError, ValueError):  # (a thread that just ended)
                    continue
        except OSError:
            pass
        return all_of_them

    def since(self, before):
        """ms had and ms waited since `before`, of each thread"""
        now = self.times()
        return [(ran - before.get(t, (0, 0))[0], waited - before.get(t, (0, 0))[1]) for t, (ran, waited) in now.items()]

    def held(self, before):
        return sum(waited for _, waited in self.since(before))

    def share(self, before):
        parts = self.since(before)
        ran, waited = sum(p[0] for p in parts), sum(p[1] for p in parts)
        return min(waited / (ran + waited), 0.9) if ran + waited > 0 else 0.0

    def allows(self, limit, before):
        return limit / (1 - self.share(before))

    def watch(self):
        def look():
            before = self.times()
            while not self.over and before:
                time.sleep(0.005)
                now = self.times()
                longest = max((w - before[t][1] for t, (_, w) in now.items() if t in before), default=0)
                self.longest, before = max(self.longest, longest), now
        threading.Thread(target=look, daemon=True).start()

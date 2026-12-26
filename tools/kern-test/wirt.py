"""How short of processors the host of a test machine is.

A processor of the machine that its host does not run stands still. The guest cannot tell, and every time measured in it grows by
that: on a computer with many jobs a gate then says of the kernel what is true of its host. Linux counts for each thread how long
it waited in the queues for a processor (/proc/<pid>/task/<thread>/schedstat), so a gate can take that out of its measure. On a
host with processors to spare nothing changes: there these times are next to nothing.

    host = Host(qemu.pid)                 the process of the machine
    before = host.times() … host.wait(before)     ms: how long a thread of it waited for a processor each time since then, on average.
                                          Whatever goes through some of them, one after the other, takes that much longer for each
    host.watch() … host.longest           ms: the longest wait of one thread, looked at every 5 ms
    host.share(before)                    the part of the time in which they wanted a processor that they waited for one, 0 to 0.9
    host.allows(limit, before)            what a share of the machine's own time may come to on this host: limit / (1 - share)"""
import os
import threading
import time


class Host:
    def __init__(self, pid):
        self.folder, self.longest, self.over = f"/proc/{pid}/task", 0.0, False

    def times(self):
        """{thread: (ms it had a processor, ms it waited for one, how often it got one)}; nothing where the host does not count"""
        all_of_them = {}
        try:
            for thread in os.listdir(self.folder):
                try:
                    with open(f"{self.folder}/{thread}/schedstat") as f:
                        ran, waited, often = map(int, f.read().split()[:3])
                    all_of_them[thread] = (ran / 1e6, waited / 1e6, often)
                except (OSError, ValueError):  # (a thread that just ended)
                    continue
        except OSError:
            pass
        return all_of_them

    def since(self, before):
        """ms had, ms waited and how often one was got since `before`, all threads together"""
        return [sum(now[k] - before.get(t, (0, 0, 0))[k] for t, now in self.times().items()) for k in range(3)]

    def wait(self, before):
        _, waited, often = self.since(before)
        return waited / often if often > 0 else 0.0

    def share(self, before):
        ran, waited, _ = self.since(before)
        return min(waited / (ran + waited), 0.9) if ran + waited > 0 else 0.0

    def allows(self, limit, before):
        return limit / (1 - self.share(before))

    def watch(self):
        def look():
            before = self.times()
            while not self.over and before:
                time.sleep(0.005)
                now = self.times()
                longest = max((new[1] - before[t][1] for t, new in now.items() if t in before), default=0)
                self.longest, before = max(self.longest, longest), now
        threading.Thread(target=look, daemon=True).start()

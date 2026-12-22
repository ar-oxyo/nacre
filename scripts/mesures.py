#!/usr/bin/env python3
"""Mesure un Nacre en cours d'exécution : mémoire, processeur et réveils. Usage : mesures.py [secondes] [pid]"""
import os
import re
import subprocess
import sys
import time

seconds = int(sys.argv[1]) if len(sys.argv) > 1 else 60
pid = int(sys.argv[2]) if len(sys.argv) > 2 else int(subprocess.check_output(["pgrep", "-nx", "nacre"]))


def cpu():
    f = open(f"/proc/{pid}/stat").read().rsplit(")", 1)[1].split()
    return (int(f[11]) + int(f[12])) / os.sysconf("SC_CLK_TCK")


def runtime():
    """Temps processeur en ns, bien plus fin que les tics de /proc/pid/stat."""
    return sum(int(open(f"/proc/{pid}/task/{t}/schedstat").read().split()[0]) for t in os.listdir(f"/proc/{pid}/task"))


def wakeups():
    return sum(int(re.search(r"^voluntary_ctxt_switches:\s+(\d+)", open(f"/proc/{pid}/task/{t}/status").read(), re.M)[1]) for t in os.listdir(f"/proc/{pid}/task"))


def memory():
    roll = open(f"/proc/{pid}/smaps_rollup").read()
    get = lambda k: int(re.search(rf"^{k}:\s+(\d+)", roll, re.M)[1]) / 1024
    return {k: get(k) for k in ("Rss", "Pss", "Private_Dirty")}


r0, w0, t0 = runtime(), wakeups(), time.monotonic()
time.sleep(seconds)
elapsed = time.monotonic() - t0
used = (runtime() - r0) / 1e9
print(f"durée            {elapsed:.0f} s")
print(f"processeur       {100 * used / elapsed:.4f} % d'un cœur ({used * 1000:.1f} ms)")
print(f"réveils          {(wakeups() - w0) / elapsed:.2f} par seconde")
print(f"processeur total {cpu():.2f} s depuis le lancement")
for k, v in memory().items():
    print(f"{k:<16} {v:.1f} Mo")
print(f"fils             {len(os.listdir(f'/proc/{pid}/task'))}")

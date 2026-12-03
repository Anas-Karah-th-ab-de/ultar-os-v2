#!/usr/bin/env python3
"""IMAGE("https://…") in a sheet fetches nothing in the distributor build (IBIS_DIST_OFFLINE): the cell does not
hold a picture, and the program made no network connection (checked with strace when it is there; without
strace the cell must say #BLOCKED!).
Usage: image-gesperrt.py <work dir>   (the unpacked package is <work dir>/app)"""
import json, os, shutil, subprocess, sys, glob

W = sys.argv[1]
d = os.path.join(W, "imgtest")
shutil.rmtree(d, ignore_errors=True)
os.makedirs(d)
src = sorted(glob.glob(os.path.join(W, "src/test/**/*.xlsx"), recursive=True))[0]
shutil.copy(src, os.path.join(d, "a.xlsx"))
lib = os.path.join(W, "app/assets/runtime/lib")
cmd = [os.path.join(lib, "ld-linux-x86-64.so.2"), "--library-path", lib,
       os.path.join(W, "app/assets/libexec/ibisOffice"), "--mcp", "--allow-dir", d]
trace = os.path.join(d, "net.trace")
if shutil.which("strace"):
    cmd = ["strace", "-f", "-qq", "-e", "trace=connect,sendto", "-o", trace] + cmd
p = subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True,
                     env={"HOME": d, "PATH": "/usr/bin:/bin"})
n = 0

def call(tool, args):
    global n
    n += 1
    p.stdin.write(json.dumps({"jsonrpc": "2.0", "id": n, "method": "tools/call",
                              "params": {"name": tool, "arguments": args}}) + "\n")
    p.stdin.flush()
    answer = json.loads(p.stdout.readline())
    return answer.get("result", {}).get("structuredContent", answer)

doc = call("app_open_document", {"path": os.path.join(d, "a.xlsx")})["document_id"]
sheets = call("xlsx_list_sheets", {"document_id": doc})
print("sheets:", str(sheets)[:200])
first = sheets["sheets"][0]
sheet = first["name"] if isinstance(first, dict) else first
print("set:", str(call("xlsx_set_cells", {"document_id": doc, "sheet": sheet, "range": "AZ1",
                                           "values": '=IMAGE("https://example.com/ultar-test.png")'}))[:300])
cell = str(call("xlsx_get_cells", {"document_id": doc, "sheet": sheet, "range": "AZ1"}))
print("cell:", cell[:400])
p.stdin.close()
p.wait(timeout=30)
net = ""
if os.path.exists(trace):
    net = "".join(l for l in open(trace, errors="replace") if "AF_INET" in l)
    print("network calls:", net.strip() or "none")
traced = os.path.exists(trace)
# With the trace the proof is "no connection was made"; without it only the cell's own answer is left.
ok = (not net) if traced else "#BLOCKED!" in cell
print("IMAGE blocked:", ok)
sys.exit(0 if ok else 1)

import subprocess
f="apps/ultar-editor/src/doc.rs"; s=open(f).read()
a="            self.buffer.dirty = false;\n            self.stamp = Stamp::of_file(kept.file());\n"
assert a in s
open(f,"w").write(s.replace(a,"            self.buffer.dirty = false;\n",1))
r=subprocess.run("cargo test -p ultar-launcher --test handover_apps the_editor",shell=True,capture_output=True,text=True)
print("ROT" if "FAILED" in r.stdout else "GRUEN(!)",[l for l in r.stdout.splitlines() if "panicked" in l or l.startswith("test ")]); open(f,"w").write(s)

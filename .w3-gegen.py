import subprocess
M=[
("Faden: sofort speichern","platform/ultar-pick/src/apart.rs","let apart = kept.bus.is_some()","let apart = false && kept.bus.is_some()","-p ultar-pick --test saves a_slow"),
("verlorene Antwort","platform/ultar-pick/src/lib.rs","if replaced(&self.file, &copy) {","if false && replaced(&self.file, &copy) {","-p ultar-pick --test saves a_lost"),
("Getipptes gilt als gespeichert","apps/ultar-editor/src/doc.rs","if revision == self.revision {","if revision <= self.revision {","-p ultar-editor --test slow_save what_is"),
("Schliessen wartet nicht","apps/ultar-editor/src/app.rs","self.ask.is_none() && !self.flow.saves.covers(self.doc.revision(), Then::Close)","self.ask.is_none()","-p ultar-editor --test slow_save closing"),
("Stempel nach eigenem Speichern","apps/ultar-editor/src/doc.rs","            self.stamp = Stamp::of_file(kept.file());\n            self.buffer.dirty = false;","            self.buffer.dirty = false;","-p ultar-launcher --test handover_apps the_editor"),
("gemeinsame Formel","apps/ultar-office/src/xlsx/sheet_in.rs","        self.share((r, c));\n","","-p ultar-office --test xlsx_fixtures a_formula_excel"),
("Original nicht behalten","apps/ultar-sheet/src/saving.rs","let kept = if loses {","let kept = if loses && false {","-p ultar-sheet --test lossy the_first"),
("uebergebene Datei ueberschrieben","apps/ultar-sheet/src/saving.rs","|| (self.is_kept() && !self.lossy.is_empty())","","-p ultar-sheet --test lossy a_file_that"),
("RAR-Pause","apps/ultar-files/src/fs/rar.rs","if self.stopped || self.heard.elapsed() > SILENCE {","if true {","-p ultar-files --lib rar::"),
("PDF gleiche Laenge","apps/ultar-pdf/src/edit.rs","        self.last += 1;\n        self.now = self.last;","        self.last += 1;\n        self.now = self.before.len() as u64;","-p ultar-pdf --test leave another_note"),
("PDF oeffnen ohne Frage","apps/ultar-pdf/src/app_open.rs","        self.leave_doc(Leaving::Open)","        self.go(Leaving::Open)","-p ultar-pdf --test leave opening"),
("Doc gibt vor der Auswahl auf","apps/ultar-doc/src/dialogs.rs","if then == Then::Open {\n","if then == Then::Open {\n                    self.doc.dirty = false;\n","-p ultar-doc --test slow_save changes"),
("SVG oeffnet Dateien","apps/ultar-images/src/svg.rs","resolve_string: Box::new(|_, _| None)","resolve_string: usvg::ImageHrefResolver::default_string_resolver()","-p ultar-images --lib nothing_outside"),
("Im Ordner zeigen","apps/ultar-files/src/update_pages.rs","overview::reveal(s, &loc, false)","{ let _ = &loc; Vec::new() }","-p ultar-files --test explorer files_start"),
]
for name,f,a,b,t in M:
    s=open(f).read()
    if s.count(a)<1: print("FEHLT",name,flush=True); continue
    open(f,"w").write(s.replace(a,b,1))
    try:
        r=subprocess.run("timeout 900 cargo test "+t,shell=True,capture_output=True,text=True)
        o=r.stdout+r.stderr
        k="uebersetzt nicht" if "could not compile" in o else ("ROT" if "FAILED" in o else "GRUEN(!)")
        print(k,"|",name,"|",[l for l in o.splitlines() if l.startswith("test ")][:2],flush=True)
        if k=="uebersetzt nicht": print("\n".join(l for l in o.splitlines() if l.startswith("error"))[:300],flush=True)
    finally: open(f,"w").write(s)

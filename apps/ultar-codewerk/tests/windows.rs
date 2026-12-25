//! W5 with a Windows program built here byte by byte (PE32+, an import table, a dialog, a menu,
//! a string table and a version block): what `win_inspect` reads, the rebuild order, its build
//! plan applied by the kit, the comparison, and that no cut-off or changed program makes the
//! reader fail other than with „not a Windows program“.

use serde_json::Value;
use ultar_codewerk::agent::act;
use ultar_codewerk::pe;
use ultar_codewerk::place::Place;

fn w(s: &str) -> Vec<u8> {
    s.encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect()
}
fn u16s(v: &mut Vec<u8>, xs: &[u16]) {
    xs.iter().for_each(|x| v.extend(x.to_le_bytes()));
}
fn u32s(v: &mut Vec<u8>, xs: &[u32]) {
    xs.iter().for_each(|x| v.extend(x.to_le_bytes()));
}
fn pad(v: &mut Vec<u8>, to: usize) {
    while !v.len().is_multiple_of(to) {
        v.push(0);
    }
}

/// A dialog (classic template): labels with edits, a check box, two radios, a button.
fn dialog() -> Vec<u8> {
    let items: [(u32, u16, &str, i16, u16); 8] = [
        (0, 0x82, "Name:", 10, 0xffff),
        (0, 0x81, "", 9, 101),
        (0, 0x82, "Preis:", 30, 0xffff),
        (0x2000, 0x81, "", 29, 102),
        (3, 0x80, "&Aktiv", 50, 103),
        (9, 0x80, "Bar", 70, 104),
        (9, 0x80, "Karte", 80, 105),
        (1, 0x80, "OK", 100, 1),
    ];
    let mut d = Vec::new();
    u32s(&mut d, &[0x40 | 0x10c8_0000, 0]);
    u16s(&mut d, &[items.len() as u16, 0, 0, 200, 120, 0, 0]);
    d.extend(w("Artikel"));
    u16s(&mut d, &[8]);
    d.extend(w("MS Shell Dlg"));
    for (style, class, text, y, id) in items {
        pad(&mut d, 4);
        u32s(&mut d, &[0x5000_0000 | style, 0]);
        let x = if class == 0x82 || class == 0x80 {
            7
        } else {
            50
        };
        u16s(&mut d, &[x, y as u16, 40, 12, id, 0xffff, class]);
        d.extend(w(text));
        u16s(&mut d, &[0]);
    }
    d
}

fn menu() -> Vec<u8> {
    let mut m = Vec::new();
    u16s(&mut m, &[0, 0]);
    let item = |m: &mut Vec<u8>, flags: u16, id: Option<u16>, text: &str| {
        u16s(m, &[flags]);
        if let Some(id) = id {
            u16s(m, &[id]);
        }
        m.extend(w(text));
    };
    item(&mut m, 0x10, None, "&Datei");
    item(&mut m, 0, Some(200), "&Speichern\tCtrl+S");
    item(&mut m, 0x80, Some(201), "&Export CSV");
    item(&mut m, 0x90, None, "&Hilfe");
    item(&mut m, 0x80, Some(300), "Info");
    m
}

fn strings() -> Vec<u8> {
    let mut s = Vec::new();
    u16s(&mut s, &[5]);
    u16s(&mut s, &"Hallo".encode_utf16().collect::<Vec<_>>());
    u16s(&mut s, &[0; 15]);
    s
}

/// A version block node: length, value length, kind, key, value, children.
fn node(key: &str, value: &[u8], text: bool, children: &[Vec<u8>]) -> Vec<u8> {
    let mut body = Vec::new();
    u16s(
        &mut body,
        &[
            0,
            (if text { value.len() / 2 } else { value.len() }) as u16,
            u16::from(text),
        ],
    );
    body.extend(w(key));
    pad(&mut body, 4);
    body.extend(value);
    pad(&mut body, 4);
    for c in children {
        body.extend(c);
        pad(&mut body, 4);
    }
    let len = body.len() as u16;
    body[..2].copy_from_slice(&len.to_le_bytes());
    body
}

fn version() -> Vec<u8> {
    let s = |k: &str, v: &str| node(k, &w(v), true, &[]);
    let table = node(
        "040704b0",
        &[],
        true,
        &[
            s("ProductName", "Kasse Pro"),
            s("CompanyName", "Beispiel GmbH"),
        ],
    );
    let info = node("StringFileInfo", &[], true, &[table]);
    node("VS_VERSION_INFO", &[0u8; 52], false, &[info])
}

/// The resource section at `rva`: type → id → language → data.
fn resources(rva: u32, leaves: &[(u32, u32, Vec<u8>)]) -> Vec<u8> {
    let n = leaves.len();
    let dir = |count: usize| {
        let mut d = vec![0u8; 12];
        u16s(&mut d, &[0, count as u16]);
        d
    };
    // layout: root, then per leaf: id dir, lang dir, data entry; then the data
    let (root, per) = (16 + n * 8, 16 + 8 + 16 + 8 + 16);
    let data_at = root + n * per;
    let mut out = dir(n);
    for (i, (kind, _, _)) in leaves.iter().enumerate() {
        u32s(&mut out, &[*kind, 0x8000_0000 | (root + i * per) as u32]);
    }
    let mut data = Vec::new();
    for (i, (_, id, bytes)) in leaves.iter().enumerate() {
        let at = root + i * per;
        out.extend(dir(1));
        u32s(&mut out, &[*id, 0x8000_0000 | (at + 24) as u32]);
        out.extend(dir(1));
        u32s(&mut out, &[0x407, (at + 48) as u32]);
        u32s(
            &mut out,
            &[
                rva + (data_at + data.len()) as u32,
                bytes.len() as u32,
                0,
                0,
            ],
        );
        data.extend(bytes);
        pad(&mut data, 8);
    }
    out.extend(data);
    out
}

fn imports(rva: u32) -> Vec<u8> {
    let mut s = vec![0u8; 0x200];
    let put32 =
        |s: &mut Vec<u8>, at: usize, v: u32| s[at..at + 4].copy_from_slice(&v.to_le_bytes());
    put32(&mut s, 0, rva + 0x40);
    put32(&mut s, 12, rva + 0x80);
    put32(&mut s, 16, rva + 0x40);
    s[0x40..0x48].copy_from_slice(&u64::from(rva + 0x100).to_le_bytes());
    s[0x48..0x50].copy_from_slice(&u64::from(rva + 0x120).to_le_bytes());
    s[0x80..0x8b].copy_from_slice(b"WS2_32.dll\0");
    s[0x102..0x10a].copy_from_slice(b"connect\0");
    s[0x122..0x12e].copy_from_slice(b"CreateFileW\0");
    s
}

/// The whole program.
pub fn program() -> Vec<u8> {
    let rsrc = resources(
        0x2000,
        &[
            (4, 1, menu()),
            (5, 100, dialog()),
            (6, 1, strings()),
            (16, 1, version()),
        ],
    );
    let mut f = vec![0u8; 0x400];
    f[..2].copy_from_slice(b"MZ");
    f[0x3c..0x40].copy_from_slice(&0x40u32.to_le_bytes());
    f[0x40..0x44].copy_from_slice(b"PE\0\0");
    let mut h = Vec::new();
    u16s(&mut h, &[0x8664, 2]);
    u32s(&mut h, &[0, 0, 0]);
    u16s(&mut h, &[240, 0x22]);
    let mut opt = vec![0u8; 240];
    opt[..2].copy_from_slice(&0x20bu16.to_le_bytes());
    opt[68..70].copy_from_slice(&2u16.to_le_bytes());
    opt[108..112].copy_from_slice(&16u32.to_le_bytes());
    opt[120..128].copy_from_slice(&[0x00, 0x10, 0, 0, 0x00, 0x02, 0, 0]);
    opt[128..132].copy_from_slice(&0x2000u32.to_le_bytes());
    opt[132..136].copy_from_slice(&(rsrc.len() as u32).to_le_bytes());
    h.extend(opt);
    for (name, va, raw, size) in [
        (*b".idata\0\0", 0x1000u32, 0x400u32, 0x200u32),
        (*b".rsrc\0\0\0", 0x2000, 0x600, rsrc.len() as u32),
    ] {
        h.extend(name);
        u32s(&mut h, &[size, va, size, raw, 0, 0, 0, 0x4000_0040]);
    }
    f[0x44..0x44 + h.len()].copy_from_slice(&h);
    f.extend(imports(0x1000));
    f.extend(rsrc);
    f
}

#[test]
fn the_reader_finds_screens_menus_strings_version_and_imports() {
    let p = pe::read(&program()).unwrap();
    assert_eq!(
        (p.machine.as_str(), p.subsystem.as_str(), p.wide, p.dotnet),
        ("x64", "gui", true, false)
    );
    assert_eq!(p.imports[0].library, "WS2_32.dll");
    assert_eq!(p.imports[0].functions, ["connect", "CreateFileW"]);
    let d = &p.dialogs[0];
    assert_eq!(
        (d.id, d.title.as_str(), d.controls.len()),
        (100, "Artikel", 8)
    );
    let kinds: Vec<&str> = d.controls.iter().map(|c| c.kind.as_str()).collect();
    assert_eq!(
        kinds,
        ["text", "edit", "text", "number", "checkbox", "radio", "radio", "button"]
    );
    let items: Vec<(&str, u32)> = p.menus[0]
        .items
        .iter()
        .map(|(s, i)| (s.as_str(), *i))
        .collect();
    assert_eq!(
        items,
        [
            ("Datei", 0),
            ("Datei > Speichern", 200),
            ("Datei > Export CSV", 201),
            ("Hilfe", 0),
            ("Hilfe > Info", 300)
        ]
    );
    assert_eq!(p.strings, [(0, "Hallo".to_owned())]);
    assert!(
        p.version
            .contains(&("ProductName".to_owned(), "Kasse Pro".to_owned())),
        "{:?}",
        p.version
    );
    assert!(p.packed.is_empty());
}

#[test]
fn a_cut_or_changed_program_never_breaks_the_reader() {
    let whole = program();
    for n in 0..whole.len() {
        let _ = pe::read(&whole[..n]);
    }
    let mut seed = 7u32;
    for _ in 0..3000 {
        let mut bad = whole.clone();
        for _ in 0..4 {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            let at = (seed as usize >> 8) % bad.len();
            bad[at] = (seed >> 3) as u8;
        }
        let _ = pe::read(&bad);
    }
    assert!(pe::read(b"MZ").is_none() && pe::read(b"not a program").is_none());
}

fn args(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

/// A workshop in `tmp` with `kasse.exe` in the documents and its rebuild order made.
fn kasse_order(tmp: &std::path::Path) -> (Place, std::path::PathBuf) {
    let docs = tmp.join("areas/documents");
    std::fs::create_dir_all(&docs).unwrap();
    std::fs::write(docs.join("kasse.exe"), program()).unwrap();
    let place = Place {
        areas: tmp.join("areas"),
        data: tmp.join("data"),
        rust: tmp.join("none"),
        cell: tmp.join("none"),
    };
    let file = ("file", "files://documents/kasse.exe");
    let (ok, text) = act(&place, "win_inspect", &args(&[file]));
    assert!(
        ok && text.contains("network (sockets)") && text.contains("Datei > Export CSV"),
        "{text}"
    );
    let (ok, text) = act(&place, "rebuild_start", &args(&[file, ("name", "Kasse")]));
    assert!(
        ok && text.contains("order files://documents/Werkstatt/kasse"),
        "{text}"
    );
    (place, docs)
}

const ORDER: &str = "files://documents/Werkstatt/kasse";

#[test]
fn an_order_is_made_and_its_plan_fits_the_kit() {
    let tmp = tempfile::tempdir().unwrap();
    let (_place, docs) = kasse_order(tmp.path());
    let order = docs.join("Werkstatt/kasse");
    for f in [
        "karte.json",
        "beschreibung.md",
        "bauplan.json",
        "tests.md",
        "stand.json",
    ] {
        assert!(order.join(f).is_file(), "{f}");
    }
    // the plan's steps apply to a kit app as they are
    let steps = std::fs::read_to_string(order.join("bauplan.json")).unwrap();
    let parsed: Value = serde_json::from_str(&steps).unwrap();
    let fields = &parsed[0]["fields"];
    let names: Vec<&str> = fields
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Name", "Preis", "Aktiv", "Choice 4"]);
    assert_eq!(fields[3]["choices"], serde_json::json!(["Bar", "Karte"]));
    let tr = ultar_i18n::Translator::new(ultar_i18n::Lang::En);
    let plan = ultar_appkit::templates::make("tasks", "Kasse", &tr).unwrap();
    let changed = ultar_appkit::change::change(&plan, ultar_appkit::change::read(&steps).unwrap());
    assert!(changed.is_ok(), "{changed:?}");
}

#[test]
fn notes_and_comparisons_are_kept_with_the_order() {
    let tmp = tempfile::tempdir().unwrap();
    let (place, docs) = kasse_order(tmp.path());
    let note = [
        ("order", ORDER),
        ("part", "beschreibung"),
        ("text", "Export CSV: Semikolon, Preis mit Komma"),
    ];
    assert!(act(&place, "rebuild_note", &args(&note)).0);
    std::fs::write(docs.join("a.csv"), "Artikel;Preis\nMilch;1,50\n").unwrap();
    std::fs::write(docs.join("b.csv"), "Artikel;Preis\nMilch;1.5\n").unwrap();
    std::fs::write(docs.join("c.csv"), "Artikel;Preis\nMilch;1.6\n").unwrap();
    let cmp = |b: &str| {
        let pairs = [
            ("order", ORDER),
            ("original", "files://documents/a.csv"),
            ("rebuild", b),
        ];
        act(&place, "rebuild_compare", &args(&pairs))
    };
    assert!(cmp("files://documents/b.csv").0);
    let (ok, text) = cmp("files://documents/c.csv");
    assert!(!ok && text.contains("Preis"), "{text}");
    let order = docs.join("Werkstatt/kasse");
    let stand: Value =
        serde_json::from_slice(&std::fs::read(order.join("stand.json")).unwrap()).unwrap();
    assert_eq!(
        (stand["compared"].as_u64(), stand["equal"].as_u64()),
        (Some(2), Some(1))
    );
    let tests = std::fs::read_to_string(order.join("tests.md")).unwrap();
    assert!(tests.contains("EQUAL") && tests.contains("DIFFERENT"));
}

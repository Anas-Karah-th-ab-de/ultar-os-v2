//! The QR codes on the boards *MeshPairQR* and *CompactMeshPairQR* (OFFEN-PLAN 6.13 a) are real
//! codes: drawn as they are on the board, the camera's reader reads the pairing link of a
//! device id and the six digits shown beside them. Counter-check: the sample pattern the
//! drafts had (no code) reads as nothing.

use ultar_bus::messages::mesh::PairJoin;

fn repo() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The dark modules of the board's QR picture (`<svg data-illus="qr" viewBox="0 0 n n">`).
fn modules(board: &str) -> (usize, Vec<(usize, usize)>) {
    let html =
        std::fs::read_to_string(repo().join(format!("design/boards/project/{board}.dc.html")))
            .unwrap();
    let start = html
        .find("data-illus=\"qr\"")
        .expect("a QR picture on the board");
    let svg = &html[start..html[start..].find("</svg>").unwrap() + start];
    let view = svg.split("viewBox=\"0 0 ").nth(1).unwrap();
    let n: usize = view.split(' ').next().unwrap().parse().unwrap();
    let mut dark = Vec::new();
    for rect in svg.split("<rect x=\"").skip(1) {
        let x: usize = rect.split('"').next().unwrap().parse().unwrap();
        let y: usize = rect
            .split("y=\"")
            .nth(1)
            .unwrap()
            .split('"')
            .next()
            .unwrap()
            .parse()
            .unwrap();
        dark.push((x, y));
    }
    (n, dark)
}

/// Reads `dark` modules of an `n` × `n` code with a quiet zone of four, eight pixels a module.
fn read(n: usize, dark: &[(usize, usize)]) -> Option<String> {
    const PX: usize = 8;
    let edge = (n + 8) * PX;
    let mut image = rqrr::PreparedImage::prepare_from_greyscale(edge, edge, |x, y| {
        let (mx, my) = ((x / PX).wrapping_sub(4), (y / PX).wrapping_sub(4));
        if dark.contains(&(mx, my)) {
            0
        } else {
            255
        }
    });
    image
        .detect_grids()
        .into_iter()
        .find_map(|g| g.decode().ok().map(|(_, text)| text))
}

#[test]
fn the_boards_show_a_readable_pairing_code() {
    for board in ["MeshPairQR", "CompactMeshPairQR"] {
        let (n, dark) = modules(board);
        let text = read(n, &dark).unwrap_or_else(|| panic!("{board}: no readable code"));
        let join = PairJoin::from_link(&text).unwrap_or_else(|| panic!("{board}: {text}"));
        assert_eq!(join.code, "482913", "{board}: the digits beside the code");
        let html =
            std::fs::read_to_string(repo().join(format!("design/boards/project/{board}.dc.html")))
                .unwrap();
        assert!(html.contains("482 913"), "{board} shows the same digits");
    }
}

#[test]
fn counter_check_the_drafts_sample_pattern_is_no_code() {
    // the pattern the drafts drew: finder squares and a formula, no data
    let n = 21;
    let finders = [(0, 0), (n - 7, 0), (0, n - 7)];
    let mut dark = Vec::new();
    for y in 0..n {
        for x in 0..n {
            let finder = finders
                .iter()
                .find(|(x0, y0)| (*x0..x0 + 7).contains(&x) && (*y0..y0 + 7).contains(&y));
            let on = match finder {
                Some((x0, y0)) => {
                    let (fx, fy) = (x - x0, y - y0);
                    fx == 0
                        || fx == 6
                        || fy == 0
                        || fy == 6
                        || ((2..=4).contains(&fx) && (2..=4).contains(&fy))
                }
                None => (x * 7 + y * 13 + x * y) % 5 < 2,
            };
            if on {
                dark.push((x, y));
            }
        }
    }
    assert_eq!(read(n, &dark), None);
}

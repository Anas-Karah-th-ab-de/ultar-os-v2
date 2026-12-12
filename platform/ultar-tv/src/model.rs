//! The home screen without drawing: which tiles it shows, in which order, and where the focus
//! goes on the grid when the remote control's D-pad is pressed.

use ultar_ui::icon::IconId;

/// One tile: an app the launcher starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tile {
    /// The launcher's id (`browser`, `files`, or the full id of an app from elsewhere).
    pub app: String,
    /// Its picture.
    pub icon: IconId,
    /// Shown name: the catalog key of a system app, `None` for another app (its id is shown).
    pub known: bool,
}

/// The id of the tile that pairs the box with another device of the person. It is no app:
/// a launcher id holds no colon.
pub const PAIR_TILE: &str = "tv:pair";

/// The YouTube tile: the browser on YouTube's television page (made for the remote control's
/// D-pad). No app of its own: a launcher id holds no colon.
pub const YOUTUBE_TILE: &str = "tv:youtube";

/// The page the YouTube tile opens in the browser.
pub const YOUTUBE_URI: &str = "https://www.youtube.com/tv";

impl Tile {
    /// The catalog key of the tile's name (`tv.app.<id>`).
    pub fn name_key(&self) -> String {
        if self.pairs() {
            return "tv.pair.tile".to_owned();
        }
        if self.app == YOUTUBE_TILE {
            return "tv.app.youtube".to_owned();
        }
        format!("tv.app.{}", self.app)
    }

    /// The app and page this tile starts: YouTube is the browser on [`YOUTUBE_URI`].
    pub fn target(&self) -> (&str, Option<&str>) {
        if self.app == YOUTUBE_TILE {
            ("browser", Some(YOUTUBE_URI))
        } else {
            (&self.app, None)
        }
    }

    /// The tile that pairs the box with another device ([`PAIR_TILE`]).
    pub fn pairs(&self) -> bool {
        self.app == PAIR_TILE
    }
}

/// `tiles` with the pairing tile after the system apps, when the device mesh runs here (`mesh`).
pub fn with_pairing(mut tiles: Vec<Tile>, mesh: bool) -> Vec<Tile> {
    if mesh {
        let at = tiles.iter().take_while(|t| t.known).count();
        tiles.insert(
            at,
            Tile {
                app: PAIR_TILE.to_owned(),
                icon: IconId::Qr,
                known: true,
            },
        );
    }
    tiles
}

/// The system apps of the TV edition, in the order of the home screen: watching and browsing
/// first, then the rest.
pub fn known_tiles() -> Vec<Tile> {
    [
        ("browser", IconId::Browser),
        ("media", IconId::Media),
        ("images", IconId::KindImage),
        ("files", IconId::Folder),
        ("store", IconId::Bag),
        ("settings", IconId::Gear),
        ("terminal", IconId::Terminal),
    ]
    .into_iter()
    .map(|(app, icon)| Tile {
        app: app.to_owned(),
        icon,
        known: true,
    })
    .collect()
}

/// The tiles for the apps the launcher lists: the known ones in their order, then every other
/// app sorted by id. A tile only for what is installed (no tile that opens nothing).
pub fn tiles_for(listed: &[String]) -> Vec<Tile> {
    let short = |id: &str| -> String {
        id.strip_prefix("org.ultar.")
            .filter(|rest| !rest.contains('.'))
            .unwrap_or(id)
            .to_owned()
    };
    let ids: Vec<String> = listed.iter().map(|id| short(id)).collect();
    let mut tiles: Vec<Tile> = known_tiles()
        .into_iter()
        .filter(|t| ids.contains(&t.app))
        .collect();
    // watching first: YouTube (in the browser) before every app, where the browser is there
    if ids.iter().any(|id| id == "browser") {
        tiles.insert(
            0,
            Tile {
                app: YOUTUBE_TILE.to_owned(),
                icon: IconId::Video,
                known: true,
            },
        );
    }
    let mut others: Vec<&String> = ids
        .iter()
        .filter(|id| !tiles.iter().any(|t| &t.app == *id))
        .collect();
    others.sort();
    others.dedup();
    tiles.extend(others.into_iter().map(|id| Tile {
        app: id.clone(),
        icon: IconId::Apps,
        known: false,
    }));
    tiles
}

/// A key of the D-pad, as pressed (physical directions: right is right on the screen).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dir {
    /// Up.
    Up,
    /// Down.
    Down,
    /// Left on the remote (towards the end in Arabic).
    Left, // physical
    /// Right on the remote.
    Right, // physical
}

/// The home screen: its tiles on a grid of `columns` and the focused one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Home {
    /// The tiles, in reading order.
    pub tiles: Vec<Tile>,
    /// Tiles per row.
    pub columns: usize,
    /// The focused tile.
    pub focus: usize,
}

impl Home {
    /// A home screen of `tiles` with `columns` per row (at least 1), the first tile focused.
    pub fn new(tiles: Vec<Tile>, columns: usize) -> Home {
        Home {
            tiles,
            columns: columns.max(1),
            focus: 0,
        }
    }

    /// Takes a new list of tiles; the focus stays on the same app where it is still there.
    pub fn set_tiles(&mut self, tiles: Vec<Tile>) {
        let app = self.focused().map(|t| t.app.clone());
        self.tiles = tiles;
        self.focus = app
            .and_then(|a| self.tiles.iter().position(|t| t.app == a))
            .unwrap_or(0);
    }

    /// The focused tile.
    pub fn focused(&self) -> Option<&Tile> {
        self.tiles.get(self.focus)
    }

    /// Moves the focus one step on the grid; `rtl`: the grid reads from the right (Arabic), so
    /// "right" goes back towards the start of the row. False when it cannot move (an edge).
    pub fn step(&mut self, dir: Dir, rtl: bool) -> bool {
        let n = self.tiles.len();
        if n == 0 {
            return false;
        }
        let cols = self.columns;
        let (row, col) = (self.focus / cols, self.focus % cols);
        let last_row = (n - 1) / cols;
        let towards_end = match dir {
            Dir::Left => Some(rtl),   // physical
            Dir::Right => Some(!rtl), // physical
            Dir::Up | Dir::Down => None,
        };
        let next = match (dir, towards_end) {
            (_, Some(true)) if col + 1 < cols && self.focus + 1 < n => self.focus + 1,
            (_, Some(false)) if col > 0 => self.focus - 1,
            (Dir::Up, None) if row > 0 => self.focus - cols,
            // the row below may be shorter: its last tile
            (Dir::Down, None) if row < last_row => (self.focus + cols).min(n - 1),
            _ => return false,
        };
        self.focus = next;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home(n: usize, cols: usize) -> Home {
        let listed: Vec<String> = (0..n).map(|i| format!("app{i:02}")).collect();
        Home::new(tiles_for(&listed), cols)
    }

    #[test]
    fn youtube_comes_first_and_opens_the_browser_where_the_browser_is_installed() {
        let tiles = tiles_for(&["org.ultar.files".to_owned(), "org.ultar.browser".to_owned()]);
        let apps: Vec<&str> = tiles.iter().map(|t| t.app.as_str()).collect();
        assert_eq!(apps, [YOUTUBE_TILE, "browser", "files"]);
        assert_eq!(tiles[0].target(), ("browser", Some(YOUTUBE_URI)));
        assert_eq!(tiles[0].name_key(), "tv.app.youtube");
        assert_eq!(tiles[1].target(), ("browser", None));
        assert!(!tiles_for(&["org.ultar.files".to_owned()])
            .iter()
            .any(|t| t.app == YOUTUBE_TILE));
    }

    #[test]
    fn the_pairing_tile_stands_after_the_system_apps_only_where_the_mesh_runs() {
        let listed = ["settings", "browser", "x.game"].map(String::from);
        let without = with_pairing(tiles_for(&listed), false);
        assert!(without.iter().all(|t| !t.pairs()));
        let with = with_pairing(tiles_for(&listed), true);
        let apps: Vec<&str> = with.iter().map(|t| t.app.as_str()).collect();
        assert_eq!(
            apps,
            [YOUTUBE_TILE, "browser", "settings", PAIR_TILE, "x.game"]
        );
        assert_eq!(with[3].name_key(), "tv.pair.tile");
        assert_eq!(with[1].name_key(), "tv.app.browser");
        // the focus stays on its app when the tile comes
        let mut home = Home::new(without, 4);
        home.focus = 3;
        home.set_tiles(with);
        assert_eq!(home.focused().map(|t| t.app.as_str()), Some("x.game"));
    }

    #[test]
    fn the_d_pad_moves_on_the_grid_and_stops_at_its_edges() {
        // 0 1 2 3
        // 4 5 6 7
        // 8 9
        let mut h = home(10, 4);
        assert!(!h.step(Dir::Up, false) && !h.step(Dir::Left, false));
        assert!(h.step(Dir::Right, false));
        assert_eq!(h.focus, 1);
        assert!(h.step(Dir::Down, false) && h.step(Dir::Down, false));
        assert_eq!(h.focus, 9);
        assert!(!h.step(Dir::Right, false), "nothing after the last tile");
        h.focus = 7;
        assert!(h.step(Dir::Down, false));
        assert_eq!(h.focus, 9, "the shorter row: its last tile");
        assert!(h.step(Dir::Up, false));
        assert_eq!(h.focus, 5);
        h.focus = 3;
        assert!(!h.step(Dir::Right, false), "the end of a row does not wrap");
    }

    #[test]
    fn right_to_left_the_row_starts_on_the_right() {
        let mut h = home(8, 4);
        assert!(!h.step(Dir::Right, true), "the first tile is the rightmost");
        assert!(h.step(Dir::Left, true));
        assert_eq!(h.focus, 1);
        assert!(h.step(Dir::Right, true));
        assert_eq!(h.focus, 0);
    }

    #[test]
    fn known_apps_come_first_in_their_order_and_only_when_installed() {
        let listed = [
            "zeta.app",
            "org.ultar.settings",
            "browser",
            "media",
            "aa.app",
        ]
        .map(String::from);
        let apps: Vec<String> = tiles_for(&listed).into_iter().map(|t| t.app).collect();
        assert_eq!(
            apps,
            [
                YOUTUBE_TILE,
                "browser",
                "media",
                "settings",
                "aa.app",
                "zeta.app"
            ]
        );
        assert!(tiles_for(&[]).is_empty());
    }

    #[test]
    fn new_tiles_keep_the_focus_on_the_same_app() {
        let mut h = Home::new(tiles_for(&["browser".into(), "files".into()]), 4);
        h.focus = 2;
        h.set_tiles(tiles_for(&[
            "media".into(),
            "browser".into(),
            "files".into(),
        ]));
        assert_eq!(h.focused().map(|t| t.app.as_str()), Some("files"));
        h.set_tiles(tiles_for(&["media".into()]));
        assert_eq!(h.focus, 0);
        let mut empty = Home::new(Vec::new(), 0);
        assert_eq!(empty.columns, 1);
        assert!(!empty.step(Dir::Down, false));
    }
}

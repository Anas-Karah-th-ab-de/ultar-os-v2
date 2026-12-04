//! When the origin tag of a fullscreen window shows (`crate::origin_tag`): for a moment
//! after the window got the focus; the loop wakes when it is due to go.

use super::{State, SurfaceKey};
use ultar_surface::proto::WindowState;

impl State {
    /// The window `key` got the focus: a fullscreen one shows its tag for a moment.
    pub(super) fn flash_tag(&mut self, key: Option<SurfaceKey>) {
        let now = self.now;
        let Some(i) = key.and_then(|k| self.window_index(k)) else {
            return;
        };
        let w = &mut self.windows[i];
        if w.state != WindowState::Fullscreen {
            return;
        }
        w.title.tag_until = now + crate::origin_tag::FLASH_MS;
        let area = crate::origin_tag::area(w);
        self.damage_logical(area);
    }

    /// Takes the tags whose moment is over off the screen.
    pub fn tick_tags(&mut self) {
        let now = self.now;
        let mut gone = Vec::new();
        for w in &mut self.windows {
            if w.title.tag_until != 0 && w.title.tag_until <= now {
                w.title.tag_until = 0;
                gone.push(crate::origin_tag::area(w));
            }
        }
        for area in gone {
            self.damage_logical(area);
        }
    }

    /// When the next tag is due to go.
    pub(super) fn tags_deadline(&self) -> Option<u64> {
        self.windows
            .iter()
            .map(|w| w.title.tag_until)
            .filter(|&t| t != 0)
            .min()
    }
}

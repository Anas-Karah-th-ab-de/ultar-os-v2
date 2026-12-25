//! `wp_viewporter`: a surface shows a part of its buffer (`set_source`) at a size of its own
//! (`set_destination`). Wine's Wayland driver does not start without it (OFFEN-PLAN 2.19).

use crate::pixels::{self, Image};
use crate::state::{refuse, Content, State, Surf, NO_MEMORY};
use std::borrow::Cow;
use ultar_surface::proto::Rect;
use wayland_protocols::wp::viewporter::server::{
    wp_viewport, wp_viewport::WpViewport, wp_viewporter, wp_viewporter::WpViewporter,
};
use wayland_server::backend::ClientId;
use wayland_server::protocol::wl_surface::WlSurface;
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource};

/// Largest side of a shown surface (as a buffer's).
const MAX_SIDE: i32 = 8192;

/// What of its content a surface shows, and how large.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct View {
    /// The part of the buffer: x, y, width, height in the surface's coordinates.
    pub source: Option<[f64; 4]>,
    /// The size on screen in the surface's coordinates.
    pub destination: Option<(u32, u32)>,
}

impl View {
    /// `content` as it is shown: buffer pixels at the content's scale.
    pub fn of<'c>(&self, content: &'c Content) -> Cow<'c, Image> {
        if *self == Self::default() {
            return Cow::Borrowed(&content.image);
        }
        let b = content.scale.max(1);
        let px = |v: f64| (v * f64::from(b)).round();
        let part = self.source.map(|[x, y, w, h]| {
            let part = Rect::new(px(x) as i32, px(y) as i32, px(w) as u32, px(h) as u32);
            pixels::crop(&content.image, part)
        });
        let part = part.map_or(Cow::Borrowed(&content.image), Cow::Owned);
        match self.destination {
            Some((w, h)) => Cow::Owned(pixels::scale(&part, w * b as u32, h * b as u32)),
            None => part,
        }
    }
}

impl GlobalDispatch<WpViewporter, ()> for State {
    fn bind(
        _: &mut State,
        _: &DisplayHandle,
        _: &Client,
        resource: New<WpViewporter>,
        _: &(),
        data_init: &mut DataInit<'_, State>,
    ) {
        data_init.init(resource, ());
    }
}

impl Dispatch<WpViewporter, ()> for State {
    fn request(
        state: &mut State,
        _: &Client,
        viewporter: &WpViewporter,
        request: wp_viewporter::Request,
        _: &(),
        _: &DisplayHandle,
        data_init: &mut DataInit<'_, State>,
    ) {
        let wp_viewporter::Request::GetViewport { id, surface } = request else {
            return;
        };
        let Some(s) = state.objects.surfaces.get_mut(&surface.id()) else {
            // the surface is gone already: an object that does nothing
            data_init.init(id, surface);
            return;
        };
        if std::mem::replace(&mut s.has_viewport, true) {
            let error = wp_viewporter::Error::ViewportExists;
            viewporter.post_error(error, "the surface has a viewport");
        }
        data_init.init(id, surface);
    }
}

fn next_view(s: &mut Surf) -> &mut View {
    s.pending.view.get_or_insert(s.view)
}

impl Dispatch<WpViewport, WlSurface> for State {
    fn request(
        state: &mut State,
        client: &Client,
        viewport: &WpViewport,
        request: wp_viewport::Request,
        surface: &WlSurface,
        _: &DisplayHandle,
        _: &mut DataInit<'_, State>,
    ) {
        if let wp_viewport::Request::Destroy = request {
            return;
        }
        let Some(s) = state.objects.surfaces.get_mut(&surface.id()) else {
            viewport.post_error(wp_viewport::Error::NoSurface, "the surface is gone");
            return;
        };
        let bad = |what| viewport.post_error(wp_viewport::Error::BadValue, what);
        match request {
            wp_viewport::Request::SetSource {
                x,
                y,
                width,
                height,
            } => {
                let part = [x, y, width, height];
                if part == [-1.0; 4] {
                    next_view(s).source = None;
                } else if x < 0.0 || y < 0.0 || width <= 0.0 || height <= 0.0 {
                    bad("a source that is no part of a buffer");
                } else {
                    next_view(s).source = Some(part);
                }
            }
            wp_viewport::Request::SetDestination { width, height } => {
                if (width, height) == (-1, -1) {
                    next_view(s).destination = None;
                } else if width <= 0 || height <= 0 {
                    bad("a destination without a size");
                } else if width > MAX_SIDE || height > MAX_SIDE {
                    refuse(&state.dh, client, NO_MEMORY, "the destination is too large");
                } else {
                    next_view(s).destination = Some((width as u32, height as u32));
                }
            }
            _ => {}
        }
    }

    fn destroyed(state: &mut State, _: ClientId, _: &WpViewport, surface: &WlSurface) {
        if let Some(s) = state.objects.surfaces.get_mut(&surface.id()) {
            s.has_viewport = false;
            *next_view(s) = View::default();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_is_shown_at_its_own_size() {
        let mut content = Content {
            image: Image {
                width: 4,
                height: 2,
                data: vec![1, 2, 3, 4, 5, 6, 7, 8],
            },
            scale: 1,
            translucent: false,
        };
        assert_eq!(View::default().of(&content).data, content.image.data);
        let view = View {
            source: Some([1.0, 0.0, 2.0, 1.0]),
            destination: Some((4, 1)),
        };
        assert_eq!(view.of(&content).data, [2, 2, 3, 3]);
        let source = Some([3.0, 1.0, 9.0, 9.0]);
        let beyond = View {
            source,
            destination: None,
        };
        assert_eq!(beyond.of(&content).data, [8], "never outside the buffer");
        content.scale = 2;
        let half = View {
            source: None,
            destination: Some((1, 1)),
        };
        let half = half.of(&content).into_owned();
        assert_eq!((half.width, half.height), (2, 2));
    }
}

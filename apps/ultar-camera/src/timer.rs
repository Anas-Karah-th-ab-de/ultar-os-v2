//! The self-timer: the photo is taken some seconds after the button was pressed, with the seconds
//! left large over the picture, so that they are read from where the person stands.

use std::time::{Duration, Instant};
use ultar_ui::canvas::Canvas;
use ultar_ui::geom::Rect;
use ultar_ui::icon::IconCache;
use ultar_ui::paint::{PaintEnv, Painter, Resources, TextSpec};
use ultar_ui::text::{TextAlign, TextEngine, Weight};
use ultar_ui::tokens::{ColorRole, Radius, TypeSize};

/// How long the photo waits.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Timer {
    /// It is taken at once.
    #[default]
    Off,
    /// 3 seconds: hands away from the device.
    Three,
    /// 10 seconds: time to walk into the picture.
    Ten,
}

impl Timer {
    /// The choices in the order they are offered.
    pub const ALL: [Timer; 3] = [Timer::Off, Timer::Three, Timer::Ten];

    /// The seconds to wait.
    pub const fn seconds(self) -> u64 {
        match self {
            Timer::Off => 0,
            Timer::Three => 3,
            Timer::Ten => 10,
        }
    }
}

/// The full seconds until `due`, as they are counted aloud: 3, 2, 1 – and 0 when it is time.
pub fn seconds_to(due: Instant, now: Instant) -> u64 {
    let rest = due.saturating_duration_since(now);
    rest.as_secs() + u64::from(rest.subsec_nanos() > 0)
}

/// When the photo of `timer`, asked for at `now`, is taken.
pub fn due(timer: Timer, now: Instant) -> Instant {
    now + Duration::from_secs(timer.seconds())
}

/// Draws the seconds left into the picture (made at the first countdown: it loads the fonts).
pub struct Figures {
    resources: Resources,
}

/// The plate behind the figure, as a share of the picture's shorter side.
const PLATE: f32 = 0.4;
/// The figure, as a share of the plate.
const FIGURE: f32 = 0.7;
/// The picture shines through the plate.
const PLATE_OPACITY: f32 = 0.8;

impl Figures {
    /// `None` when the fonts cannot be loaded (the line below the picture still counts).
    pub fn load() -> Option<Figures> {
        let resources = Resources {
            text: TextEngine::new().ok()?,
            icons: IconCache::new().ok()?,
        };
        Some(Figures { resources })
    }

    /// `seconds` in the middle of `canvas`, on a round plate.
    pub fn draw(&mut self, canvas: &mut Canvas, env: PaintEnv, seconds: u64) {
        let (w, h) = (canvas.width() as f32, canvas.height() as f32);
        let plate = w.min(h) * PLATE;
        // the largest type of the design at the scale that fills the plate
        let mut env = env;
        env.text_scale = 1.0;
        env.scale = plate * FIGURE / TypeSize::S28.points();
        if env.scale <= 0.0 {
            return;
        }
        let points = |v: f32| v / env.scale;
        let side = points(plate);
        let (x, y) = ((points(w) - side) / 2.0, (points(h) - side) / 2.0);
        let rect = Rect::new(x, y, side, side);
        let mut p = Painter::new(canvas, &mut self.resources, env);
        let ground = p.color(ColorRole::Raised);
        let full = p.set_opacity(PLATE_OPACITY);
        p.fill(rect, Some(Radius::Round), ground);
        p.set_opacity(full);
        let spec = TextSpec::title(TypeSize::S28).weight(Weight::Semibold);
        let text = p.layout(&seconds.to_string(), spec, None);
        let ink = p.color(ColorRole::Text);
        p.text(&text, rect, TextAlign::Center, ink);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use ultar_ui::tokens::ThemeKind;
    use ultar_ui::Lang;

    #[test]
    fn the_seconds_are_counted_down_to_nothing() {
        let start = Instant::now();
        let end = due(Timer::Three, start);
        let at = |ms| seconds_to(end, start + Duration::from_millis(ms));
        let counted = [at(0), at(1), at(1000), at(2001), at(2999)];
        assert_eq!(counted, [3, 3, 2, 1, 1]);
        assert_eq!([at(3000), at(9000)], [0, 0]);
        assert_eq!(due(Timer::Off, start), start);
    }

    #[test]
    fn the_figure_stands_in_the_middle_of_the_picture() {
        let env = PaintEnv::new(Lang::En, ThemeKind::Dark);
        let mut figures = Figures::load().unwrap();
        let red = [0u8, 0, 200, 255].repeat(300 * 200);
        let mut draw = |seconds| {
            let mut c = Canvas::from_bgrx(300, 200, red.clone()).unwrap();
            figures.draw(&mut c, env, seconds);
            c
        };
        let (one, ten) = (draw(1), draw(10));
        let differs = |c: &Canvas, x, y| c.pixel(x, y).unwrap().r != 200;
        assert!(!differs(&one, 5, 5) && !differs(&one, 40, 100), "around");
        assert!(differs(&one, 150, 65) && differs(&one, 115, 100), "plate");
        let ink = |c: &Canvas| {
            let light = |(x, y): &(i32, i32)| c.pixel(*x, *y).unwrap().g > 180;
            let all = (110..190).flat_map(|x| (60..140).map(move |y| (x, y)));
            all.filter(light).count()
        };
        assert!(ink(&one) > 40, "{}", ink(&one));
        assert!(ink(&ten) > ink(&one), "two figures");
    }
}

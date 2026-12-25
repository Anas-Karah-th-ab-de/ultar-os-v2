use super::*;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::Lang;

fn view(lang: Lang) -> TextView {
    TextView::new(PaintEnv::new(lang, ThemeKind::Dark), false).unwrap()
}

fn lines(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

#[test]
fn renders_mixed_lines_and_marks() {
    let mut v = view(Lang::Ar);
    v.numbers = true;
    let text = lines(&["مرحبا بالعالم", "fn main() {}", ""]);
    let marks = Marks {
        caret: Some(Pos::new(1, 3)),
        selection: Some((Pos::new(0, 0), Pos::new(1, 2))),
    };
    let c = v.render(400, 120, &text, &marks).unwrap();
    assert_eq!((c.width(), c.height()), (400, 120));
    let ground = v.ground();
    let painted = (0..120)
        .flat_map(|y| (0..400).map(move |x| (x, y)))
        .filter(|(x, y)| c.pixel(*x, *y) != Some(ground))
        .count();
    assert!(
        painted > 500,
        "text, numbers, caret and selection are drawn"
    );
}

#[test]
fn arabic_lines_start_at_the_right_latin_at_the_left() {
    let mut v = view(Lang::En);
    let text = lines(&["abc", "عربي"]);
    let y = 8.0 + v.line_height() * 1.5;
    let ar_end = v.hit(400, 395.0, y, &text);
    assert_eq!(
        ar_end,
        Pos::new(1, 0),
        "the right edge of an Arabic line is its start"
    );
    let latin_start = v.hit(400, 9.0, 10.0, &text);
    assert_eq!(latin_start, Pos::new(0, 0));
    let latin_end = v.hit(400, 300.0, 10.0, &text);
    assert_eq!(latin_end, Pos::new(0, 3));
    assert!(v.is_rtl(&text, 1) && !v.is_rtl(&text, 0));
}

#[test]
fn hit_below_the_text_is_the_last_line() {
    let mut v = view(Lang::En);
    let text = lines(&["one", "two"]);
    assert_eq!(v.hit(300, 5.0, 500.0, &text).line, 1);
}

#[test]
fn scrolling_stays_in_the_text_and_reveals() {
    let mut v = view(Lang::En);
    v.scroll(5, 100, 10);
    assert_eq!(v.first, 5);
    v.scroll(-50, 100, 10);
    assert_eq!(v.first, 0);
    v.scroll(500, 100, 10);
    assert_eq!(v.first, 90);
    v.reveal(3, 10);
    assert_eq!(v.first, 3);
    v.reveal(40, 10);
    assert_eq!(v.first, 31);
    assert!(v.rows(400) >= 10);
}

#[test]
fn control_characters_keep_their_byte_length() {
    assert_eq!(shown_text("a\tb").len(), 3);
}

struct Coloured(Vec<String>, Vec<(usize, usize, ColorRole)>);

impl Source for Coloured {
    fn lines(&self) -> usize {
        self.0.len()
    }
    fn line(&self, i: usize) -> &str {
        &self.0[i]
    }
    fn colors(&self, _: usize) -> Vec<(usize, usize, ColorRole)> {
        self.1.clone()
    }
}

#[test]
fn a_piece_is_drawn_in_its_colour_and_the_letters_keep_their_places() {
    let mut v = view(Lang::En);
    let text = lines(&["let سلام = 1"]);
    let marks = Marks::default();
    let plain = v.render(300, 40, &text, &marks).unwrap();
    // a change of colour in the middle of a joined Arabic word
    let pieces = vec![(0, 3, ColorRole::Danger), (4, 8, ColorRole::Success)];
    let c = Coloured(text, pieces);
    let coloured = v.render(300, 40, &c, &marks).unwrap();
    let ground = v.ground();
    let mut seen = [false; 2];
    for y in 0..40 {
        for x in 0..300 {
            let (a, b) = (plain.pixel(x, y), coloured.pixel(x, y));
            assert_eq!(a == Some(ground), b == Some(ground), "ink moved at {x},{y}");
            // thin letters: the ink is mixed with the ground, its hue tells the role
            let Some(c) = b else { continue };
            let (r, g) = (i16::from(c.r), i16::from(c.g));
            seen[0] |= r > g + 20;
            seen[1] |= g > r + 20;
        }
    }
    assert_eq!(seen, [true, true], "both colours are drawn");
}

/// A touchpad and a finger turn the wheel by parts of a line. Before, a turn of less than half a
/// line did nothing, however often it came.
#[test]
fn parts_of_a_turn_add_up() {
    let mut v = view(Lang::En);
    assert_eq!(v.wheel(1.0), 3);
    let slowly: isize = (0..16).map(|_| v.wheel(0.125)).sum();
    assert_eq!(slowly, 6, "two turns");
    let back = [v.wheel(-0.1), v.wheel(-0.1), v.wheel(-0.1), v.wheel(0.3)];
    assert_eq!(back, [0, -1, 0, 1], "there and back again");
    assert_eq!(v.wheel(f32::NAN), 0);
    assert_eq!(v.wheel(2.0), 6, "and goes on");
}

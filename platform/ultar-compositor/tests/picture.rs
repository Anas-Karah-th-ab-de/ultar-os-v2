//! The picture of an output, set by the display service (right `ui.output-config`): brightness goes
//! to the display's driver – only where the display has one to set –, colours go over what is
//! presented and never over what is captured, and only changed pixels are worked out again.

mod common;

use common::{test_config, Peer};
use std::os::fd::BorrowedFd;
use std::sync::{Arc, Mutex};
use ultar_compositor::backend::{Backend, BackendOutput, Hotplug};
use ultar_compositor::geom::Rect;
use ultar_compositor::pixels::Image;
use ultar_compositor::{Compositor, Config, MonotonicClock, RightsTable};
use ultar_hal::{HalError, InputEvent};
use ultar_surface::proto::{
    ColourMap, ErrorCode, OutputId, OutputPicture, Request, Rights, CURVE_SAMPLES,
};

const UID_DISPLAYD: u32 = 817;
const UID_APP: u32 = 20_001;

/// Two displays; what they were given.
#[derive(Default)]
struct Bench {
    outputs: Vec<BackendOutput>,
    changes: Vec<Hotplug>,
    brightness: Vec<(u32, u16)>,
    shown: Vec<(u32, u32, Vec<Rect>)>,
}

#[derive(Clone)]
struct Shared(Arc<Mutex<Bench>>);

impl Backend for Shared {
    fn outputs(&self) -> Vec<BackendOutput> {
        self.0.lock().unwrap().outputs.clone()
    }
    fn present(&mut self, hal: u32, frame: &Image, damage: &[Rect]) -> Result<(), HalError> {
        let corner = frame.pixel(0, 0).unwrap_or(0);
        (self.0.lock().unwrap().shown).push((hal, corner, damage.to_vec()));
        Ok(())
    }
    fn input_fds(&self) -> Vec<BorrowedFd<'_>> {
        Vec::new()
    }
    fn read_input(&mut self) -> Vec<InputEvent> {
        Vec::new()
    }
    fn hotplug(&mut self) -> Vec<Hotplug> {
        std::mem::take(&mut self.0.lock().unwrap().changes)
    }
    fn set_brightness(&mut self, hal: u32, permille: u16) -> Result<(), HalError> {
        self.0.lock().unwrap().brightness.push((hal, permille));
        Ok(())
    }
}

/// The first display has a brightness to set, the second has none.
fn rig() -> (Compositor, Shared) {
    let output = |hal: u32, brightness| BackendOutput {
        hal,
        name: format!("out-{hal}"),
        width: 640,
        height: 480,
        refresh_millihertz: 60_000,
        picture: OutputPicture {
            brightness,
            ..OutputPicture::default()
        },
        ..BackendOutput::default()
    };
    let bench = Shared(Arc::new(Mutex::new(Bench {
        outputs: vec![output(0, Some(300)), output(1, None)],
        ..Bench::default()
    })));
    let mut rights = RightsTable::default();
    rights.grant(UID_DISPLAYD, Rights::OUTPUT_CONFIG);
    let config = Config {
        rights,
        ..test_config()
    };
    let clock = Box::new(MonotonicClock::default());
    let comp = Compositor::new(config, Box::new(bench.clone()), clock);
    (comp, bench)
}

fn of(comp: &Compositor, hal: u32) -> OutputId {
    let found = comp.state.layout.outputs().iter().find(|o| o.hal == hal);
    found.expect("output").id
}

/// Red and blue changed over; the curve of sRGB stays.
fn swapped() -> Box<ColourMap> {
    let curve: [u16; CURVE_SAMPLES] = std::array::from_fn(|i| {
        let light = (i as f64 / 255.0).powi(2);
        let value = if light <= 0.003_130_8 {
            light * 12.92
        } else {
            1.055 * light.powf(1.0 / 2.4) - 0.055
        };
        (value * 65_535.0).round() as u16
    });
    let one = 65_536;
    Box::new(ColourMap {
        matrix: [0, 0, one, 0, one, 0, one, 0, 0],
        curves: [curve; 3],
    })
}

fn swap(px: u32) -> u32 {
    let [a, r, g, b] = px.to_be_bytes();
    u32::from_be_bytes([a, b, g, r])
}

#[test]
fn brightness_goes_to_the_display_that_has_one() {
    let (mut comp, bench) = rig();
    let (with, without) = (of(&comp, 0), of(&comp, 1));
    let mut d = Peer::hello_as(&mut comp, UID_DISPLAYD);
    for (output, permille) in [(with, 500), (with, 650), (without, 400)] {
        d.send(&Request::ConfigureBrightness { output, permille });
    }
    // an output that left meanwhile is nobody's mistake
    d.send(&Request::ConfigureBrightness {
        output: OutputId(99),
        permille: 100,
    });
    d.pump(&mut comp);
    comp.render_now();
    assert_eq!(d.error(), None);
    let given = bench.0.lock().unwrap().brightness.clone();
    // (a slider sends many: the last one before the display is asked counts)
    assert_eq!(given.last(), Some(&(0, 650)), "{given:?}");
    assert!(given.iter().all(|(hal, _)| *hal == 0), "{given:?}");
}

#[test]
fn an_app_may_set_neither() {
    let (mut comp, bench) = rig();
    let output = of(&comp, 0);
    let map = Some(swapped());
    for request in [
        Request::ConfigureBrightness {
            output,
            permille: 10,
        },
        Request::ConfigureColour { output, map },
    ] {
        let mut app = Peer::hello_as(&mut comp, UID_APP);
        app.send(&request);
        app.pump(&mut comp);
        assert_eq!(app.error(), Some(ErrorCode::Permission), "{request:?}");
    }
    comp.render_now();
    assert!(bench.0.lock().unwrap().brightness.is_empty());
    assert!(comp.state.session.manage.pictures.colours(output).is_none());
}

#[test]
fn colours_go_over_what_is_shown_and_not_over_what_is_captured() {
    let (mut comp, bench) = rig();
    let (first, second) = (of(&comp, 0), of(&comp, 1));
    let mut w = Peer::hello(&mut comp);
    w.window(&mut comp, 1, 0x00ff_2010);
    w.pump(&mut comp);
    comp.render_now();
    let plain = comp.frame(first).unwrap().data().to_vec();
    assert_eq!(comp.presented(first).unwrap().data(), plain);

    let mut d = Peer::hello_as(&mut comp, UID_DISPLAYD);
    bench.0.lock().unwrap().shown.clear();
    d.send(&Request::ConfigureColour {
        output: first,
        map: Some(swapped()),
    });
    d.pump(&mut comp);
    comp.render_now();
    let want: Vec<u32> = plain.iter().map(|px| swap(*px)).collect();
    assert_eq!(comp.frame(first).unwrap().data(), plain, "captured");
    assert_eq!(comp.presented(first).unwrap().data(), want, "shown");
    // the other display keeps its picture
    let other = comp.frame(second).unwrap().data();
    assert_eq!(comp.presented(second).unwrap().data(), other);
    let shown = std::mem::take(&mut bench.0.lock().unwrap().shown);
    let corner = shown.iter().find(|(hal, _, _)| *hal == 0).expect("shown");
    assert_eq!(corner.1, want[0], "what the display got");

    // a small change: only that is presented again, and the whole picture stays right
    common::move_to(&mut comp, 30.0, 40.0);
    comp.render_now();
    let now: Vec<u32> = (comp.frame(first).unwrap().data().iter())
        .map(|px| swap(*px))
        .collect();
    assert_eq!(comp.presented(first).unwrap().data(), now, "after a change");

    // and back to the display's own way
    d.send(&Request::ConfigureColour {
        output: first,
        map: None,
    });
    d.pump(&mut comp);
    comp.render_now();
    let frame = comp.frame(first).unwrap().data();
    assert_eq!(comp.presented(first).unwrap().data(), frame);
}

#[test]
fn an_output_that_left_takes_its_colours_with_it() {
    let (mut comp, bench) = rig();
    let first = of(&comp, 0);
    let mut d = Peer::hello_as(&mut comp, UID_DISPLAYD);
    d.send(&Request::ConfigureColour {
        output: first,
        map: Some(swapped()),
    });
    d.pump(&mut comp);
    comp.render_now();
    {
        let mut b = bench.0.lock().unwrap();
        b.outputs.remove(0);
        b.changes.push(Hotplug::Removed(0));
    }
    comp.rescan_outputs();
    comp.render_now();
    assert!(comp.presented(first).is_none());
    // the next request sweeps
    let second = of(&comp, 1);
    d.send(&Request::ConfigureColour {
        output: second,
        map: None,
    });
    d.pump(&mut comp);
    assert!(comp.state.session.manage.pictures.colours(first).is_none());
}

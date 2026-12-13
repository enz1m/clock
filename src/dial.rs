//! Native face and progress rings. Labels always remain real text widgets.
use super::app::Msg;
use iced::widget::{
    canvas,
    canvas::{Frame, Geometry, LineCap, Path, Stroke, path::Arc},
};
use iced::{Color, Element, Point, Radians, Rectangle, Renderer, Theme, mouse};
use std::f32::consts::{FRAC_PI_2, TAU};

#[derive(Debug, Clone, Copy)]
pub enum Dial {
    Clock {
        hour: i8,
        minutes: i8,
        seconds: i8,
        small: bool,
        sweep: f32,
    },
    Ring {
        fraction: f32,
        timer: bool,
        done: bool,
        pulse: f32,
    },
}
impl Dial {
    pub fn face<'a>(time: &jiff::Zoned, small: bool, size: f32, sweep: f32) -> Element<'a, Msg> {
        canvas(Self::Clock {
            hour: time.hour(),
            minutes: time.minute(),
            seconds: time.second(),
            small,
            sweep,
        })
        .width(size)
        .height(size)
        .into()
    }
}
fn stroke(c: Color, w: f32) -> Stroke<'static> {
    Stroke::default()
        .with_width(w)
        .with_color(c)
        .with_line_cap(LineCap::Round)
}
/// Interpolate only consecutive one-second ticks. A resume, time jump or
/// widget remount snaps directly to the sampled time instead of replaying it.
#[derive(Clone, Copy, PartialEq)]
enum Plate {
    World([Color; 4]),
    Ring([Color; 2]),
}

#[derive(Default)]
pub struct Sweep {
    // One reusable geometry per actual canvas. The renderer handles size;
    // compare all paints and face types to invalidate on a theme/tab change.
    plate: canvas::Cache,
    key: std::cell::Cell<Option<Plate>>,
    last: Option<i8>,
    start: Option<iced::time::Instant>,
    lag: f32,
}
impl Sweep {
    fn cached(
        &self,
        key: Plate,
        r: &Renderer,
        b: Rectangle,
        paint: impl FnOnce(&mut Frame),
    ) -> Geometry {
        if self.key.replace(Some(key)) != Some(key) {
            self.plate.clear()
        }
        self.plate.draw(r, b.size(), paint)
    }
    pub fn step(&mut self, sec: i8, span: f32, now: iced::time::Instant) -> bool {
        if self.last != Some(sec) || span <= 0. {
            self.start =
                (span > 0. && self.last.is_some_and(|prev| (prev + 1) % 60 == sec)).then_some(now);
            self.last = Some(sec);
        }
        self.lag = self.start.map_or(0., |t| {
            (1. - now.saturating_duration_since(t).as_secs_f32() / span)
                .clamp(0., 1.)
                .powi(3)
        });
        if self.lag <= 0. {
            self.start = None
        }
        self.start.is_some()
    }
}
impl canvas::Program<Msg> for Dial {
    type State = Sweep;
    fn frame_interest(&self, s: &Sweep) -> bool {
        matches!(*self,Self::Clock{small:false,seconds,sweep,..} if sweep>0. && (s.last!=Some(seconds)||s.start.is_some()))
    }
    fn update(
        &self,
        s: &mut Sweep,
        event: &canvas::Event,
        _: Rectangle,
        _: mouse::Cursor,
    ) -> Option<iced::widget::Action<Msg>> {
        if let Self::Clock {
            small: false,
            seconds,
            sweep,
            ..
        } = *self
            && let canvas::Event::Window(iced::window::Event::RedrawRequested(now)) = event
            && s.step(seconds, sweep, *now)
        {
            return Some(iced::widget::Action::request_redraw());
        }
        None
    }
    fn draw(
        &self,
        s: &Sweep,
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<Geometry> {
        let p = enzui_widgets::theme_lookup::palette(theme);
        let mut layers = Vec::with_capacity(3);
        let mut f = Frame::new(renderer, bounds.size());
        let c = f.center();
        let r = f.width().min(f.height()) / 2.0 - 1.;
        let at = |portion: f32, len: f32| {
            let a = portion * TAU;
            Point::new(c.x + len * r * a.sin(), c.y - len * r * a.cos())
        };
        match *self {
            Self::Clock {
                hour,
                minutes,
                seconds,
                small,
                sweep,
            } => {
                let night = !(6..18).contains(&hour);
                let ink = if small && night {
                    Color::WHITE
                } else if small {
                    Color::from_rgb8(27, 48, 72)
                } else {
                    p.text
                };
                let paper = if small {
                    if night {
                        Color::from_rgb8(45, 58, 97)
                    } else {
                        Color::from_rgb8(255, 227, 160)
                    }
                } else {
                    p.surface_elevated
                };
                let plate = |f: &mut Frame| {
                    f.fill(&Path::circle(c, r), paper);
                    f.stroke(&Path::circle(c, r - 0.5), stroke(p.border, 1.));
                    for n in 0..60 {
                        let major = n % 5 == 0;
                        if small && n % 15 != 0 {
                            continue;
                        }
                        let t = n as f32 / 60.;
                        let (inner, outer, width, color) = if small {
                            (0.76, 0.81, 1.5, ink)
                        } else if major {
                            (0.78, 0.89, (r * 0.045).max(1.75), p.text)
                        } else {
                            (0.85, 0.89, 1., p.text_subtle)
                        };
                        f.stroke(
                            &Path::line(at(t, inner), at(t, outer)),
                            stroke(color, width),
                        )
                    }
                };
                if small {
                    plate(&mut f)
                } else {
                    layers.push(s.cached(
                        Plate::World([paper, p.border, p.text, p.text_subtle]),
                        renderer,
                        bounds,
                        plate,
                    ));
                }
                let m = minutes as f32 + seconds as f32 / 60.;
                for (t, l, w) in [
                    ((hour as f32 + m / 60.) / 12., 0.46, 0.088),
                    (m / 60., 0.68, 0.059),
                ] {
                    f.stroke(&Path::line(c, at(t, l)), stroke(ink, (r * w).max(1.85)))
                }
                if !small {
                    let lag = if s.last == Some(seconds) && sweep > 0. {
                        s.lag
                    } else {
                        0.
                    };
                    let t = (seconds as f32 - lag) / 60.;
                    f.stroke(
                        &Path::line(at(t, -0.17), at(t, 0.73)),
                        stroke(p.accent, (r * 0.026).max(1.5)),
                    );
                    f.fill(&Path::circle(c, r * 0.072), p.accent);
                    f.fill(&Path::circle(c, r * 0.025), p.surface_elevated)
                } else {
                    f.fill(&Path::circle(c, 1.65), ink)
                }
            }
            Self::Ring {
                fraction,
                timer,
                done,
                pulse,
            } => {
                let color = if done { p.success } else { p.accent };
                let thick = (r * 0.055).clamp(4., 9.);
                let radius = r - thick * 0.8;
                f.stroke(&Path::circle(c, radius), stroke(p.surface_alt, thick));
                let portion = fraction.clamp(0., 1.);
                if portion >= 0.99995 {
                    f.stroke(&Path::circle(c, radius), stroke(color, thick))
                } else if portion > 0.00001 {
                    let arc = Path::new(|b| {
                        b.arc(Arc {
                            center: c,
                            radius,
                            start_angle: Radians(-FRAC_PI_2),
                            end_angle: Radians(portion * TAU - FRAC_PI_2),
                        })
                    });
                    f.stroke(&arc, stroke(color, thick));
                }
                if r > 66. {
                    layers.push(f.into_geometry());
                    f = Frame::new(renderer, bounds.size());
                    layers.push(s.cached(
                        Plate::Ring([p.text_muted, p.border_strong]),
                        renderer,
                        bounds,
                        |f| {
                            for n in 0..60 {
                                let t = n as f32 / 60.;
                                let (start, width, tint) = if n % 5 == 0 {
                                    (0.82, 1.9, p.text_muted)
                                } else {
                                    (0.87, 1.0, p.border_strong)
                                };
                                f.stroke(
                                    &Path::line(at(t, start), at(t, 0.90)),
                                    stroke(tint, width),
                                )
                            }
                        },
                    ));
                }
                if !timer || (!done && portion < 1.) {
                    let center = at(portion, radius / r);
                    f.fill(&Path::circle(center, thick * 0.78), color);
                    f.fill(&Path::circle(center, thick * 0.34), p.surface_elevated)
                }
                if pulse > 0. {
                    f.stroke(
                        &Path::circle(c, r * (0.69 + 0.1 * (1. - pulse))),
                        stroke(
                            Color {
                                a: pulse * 0.65,
                                ..color
                            },
                            2.,
                        ),
                    );
                }
            }
        }
        layers.push(f.into_geometry());
        layers
    }
}

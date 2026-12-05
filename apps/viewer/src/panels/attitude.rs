//! The attitude of the aircraft at the playhead, drawn in 3D with the painter: seen from behind
//! and above, so that its pitch and roll always show, over a compass ring that turns with its
//! heading, and the camera of the gimbal as a pinhole

use egui::{vec2, Align2, Color32, Painter, Pos2, Rect, Sense, Shape, Stroke, Ui};

use flight_model::{Angle, Channel, FlightLog};

use crate::theme;

/// What is drawn, in degrees: pitch up and roll right positive, headings clockwise from north
#[derive(Debug, Clone, Copy, Default)]
struct Attitude {
    pub pitch: f64,
    pub roll: f64,
    pub yaw: f64,
    /// Pitch and heading of the gimbal, when the log has them
    pub gimbal: Option<(f64, f64)>,
}

/// How far above the aircraft the camera looks from, in radians: high enough that a nose down
/// at full speed still shows the top of the frame
const ELEVATION: f32 = 0.9;
/// The arms of the frame, from the center to each motor, the front ones first
const MOTORS: [[f32; 2]; 4] = [[0.62, 0.62], [-0.62, 0.62], [-0.62, -0.62], [0.62, -0.62]];
const PROPELLER: f32 = 0.34;
const RING: f32 = 1.3;
/// Room kept under the drawing for its values, on two rows at most
const READOUT_HEIGHT: f32 = 48.0;
/// Room between the drawing and its values
const VALUES_GAP: f32 = 8.0;
/// The height of the drawing for its width
const HEIGHT: f32 = 0.76;
/// How far the picture of the camera is drawn from its lens
const DEPTH: f32 = 0.85;
/// The ring lies under the aircraft
const GROUND: f32 = -0.45;
/// The colors of the front arms, as the lights of a drone's front
const FRONT: Color32 = Color32::from_rgb(0xf2, 0x5f, 0x5c);

/// A point of the aircraft or the ground: x right, y forward, z up, in units of the drawing
type Point = [f32; 3];

/// The panel: the drawing as large as the panel lets it, the values under it
pub fn ui(ui: &mut Ui, flight: &FlightLog, t: f64) {
    let attitude = attitude_at(flight, t);
    let readout = if attitude.is_some() {
        READOUT_HEIGHT
    } else {
        0.0
    };
    let width = ui
        .available_width()
        .min((ui.available_height() - readout) / HEIGHT)
        .max(120.0);
    ui.vertical_centered(|ui| {
        drawing(ui, attitude, width);
        if let Some(attitude) = &attitude {
            values(ui, attitude, width);
        }
    });
}

/// The attitude of the aircraft and the gimbal at a time
fn attitude_at(flight: &FlightLog, t: f64) -> Option<Attitude> {
    let at = |channel| flight.value_at(channel, t).filter(|v| v.is_finite());
    let gimbal = at(Channel::Gimbal(Angle::Pitch)).zip(at(Channel::Gimbal(Angle::Yaw)));
    Some(Attitude {
        pitch: at(Channel::Attitude(Angle::Pitch))?,
        roll: at(Channel::Attitude(Angle::Roll))?,
        yaw: at(Channel::Attitude(Angle::Yaw))?,
        gimbal,
    })
}

fn drawing(ui: &mut Ui, attitude: Option<Attitude>, width: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, width * HEIGHT), Sense::hover());
    let painter = ui.painter_at(rect);
    let Some(attitude) = attitude else {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            "No attitude in this log",
            theme::body(12.0),
            theme::ink_3(),
        );
        return;
    };
    let view = View::new(rect);
    ring(&painter, &view, attitude.yaw);
    aircraft(&painter, &view, &attitude);
}

/// The projection of the drawing into its rectangle
struct View {
    center: Pos2,
    scale: f32,
}

impl View {
    fn new(rect: Rect) -> Self {
        View {
            center: rect.center() - vec2(0.0, rect.width() * 0.03),
            scale: rect.width() * 0.27,
        }
    }

    /// A point on the screen, and its depth (larger is farther)
    fn project(&self, [x, y, z]: Point) -> (Pos2, f32) {
        let (sin, cos) = ELEVATION.sin_cos();
        let up = y * sin + z * cos;
        let depth = y * cos - z * sin;
        // A little perspective, so that the near side reads as near
        let perspective = 6.0 / (6.0 + depth);
        let at = self.center + vec2(x, -up) * self.scale * perspective;
        (at, depth)
    }

    fn at(&self, point: Point) -> Pos2 {
        self.project(point).0
    }
}

/// The level compass ring under the aircraft, turned so that its heading points ahead
fn ring(painter: &Painter, view: &View, yaw: f64) {
    let on_ring = |bearing: f64, radius: f32| -> Point {
        let relative = (bearing - yaw).to_radians() as f32;
        [relative.sin() * radius, relative.cos() * radius, GROUND]
    };
    let circle: Vec<Pos2> = (0..=72)
        .map(|i| view.at(on_ring(f64::from(i) * 5.0, RING)))
        .collect();
    painter.add(Shape::line(circle, Stroke::new(1.0, theme::line())));
    for tick in (0..360).step_by(30) {
        let bearing = f64::from(tick);
        let inner = if tick % 90 == 0 { 0.86 } else { 0.93 };
        painter.line_segment(
            [
                view.at(on_ring(bearing, RING * inner)),
                view.at(on_ring(bearing, RING)),
            ],
            Stroke::new(1.0, theme::ink_4()),
        );
    }
    for (bearing, name) in [(0.0, "N"), (90.0, "E"), (180.0, "S"), (270.0, "W")] {
        let color = if name == "N" {
            theme::ink()
        } else {
            theme::ink_3()
        };
        painter.text(
            view.at(on_ring(bearing, RING * 1.14)),
            Align2::CENTER_CENTER,
            name,
            theme::mono(11.0),
            color,
        );
    }
    // The heading ahead, on the ring
    painter.line_segment(
        [
            view.at([0.0, RING * 0.8, GROUND]),
            view.at([0.0, RING * 1.02, GROUND]),
        ],
        Stroke::new(2.0, theme::ink_2()),
    );
}

/// The frame and its propellers, then the body over the roots of the arms, then the direction of
/// the camera, which stays visible even when it looks under the aircraft
fn aircraft(painter: &Painter, view: &View, attitude: &Attitude) {
    let tilt = Tilt::new(attitude.pitch, attitude.roll);
    let center = view.at(tilt.apply([0.0, 0.0, 0.0]));

    let mut propellers: Vec<(f32, Shape)> = Vec::new();
    for (index, [x, y]) in MOTORS.into_iter().enumerate() {
        let color = if index < 2 { FRONT } else { theme::ink_2() };
        let (motor, depth) = view.project(tilt.apply([x, y, 0.0]));
        painter.line_segment([center, motor], Stroke::new(2.5, color));
        let disc: Vec<Pos2> = (0..24)
            .map(|i| {
                let angle = i as f32 / 24.0 * std::f32::consts::TAU;
                let edge = [
                    x + angle.cos() * PROPELLER,
                    y + angle.sin() * PROPELLER,
                    0.05,
                ];
                view.at(tilt.apply(edge))
            })
            .collect();
        propellers.push((
            depth,
            Shape::convex_polygon(
                disc,
                color.gamma_multiply(0.12),
                Stroke::new(1.0, color.gamma_multiply(0.7)),
            ),
        ));
    }
    propellers.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (_, shape) in propellers {
        painter.add(shape);
    }

    let body: Vec<Pos2> = [[0.2, 0.32], [-0.2, 0.32], [-0.22, -0.3], [0.22, -0.3]]
        .iter()
        .map(|&[x, y]| view.at(tilt.apply([x, y, 0.08])))
        .collect();
    painter.add(Shape::convex_polygon(
        body,
        theme::controls(),
        Stroke::new(1.5, theme::ink_2()),
    ));

    if let Some((pitch, heading)) = attitude.gimbal {
        camera(
            painter,
            view,
            tilt.apply([0.0, 0.3, 0.08]),
            pitch,
            heading - attitude.yaw,
        );
    }
}

/// The camera as a pinhole: a pyramid from the lens to a picture in 16:9, aimed by the gimbal.
/// Its angles are the gimbal's own, not tilted with the aircraft; `heading` is from the nose.
fn camera(painter: &Painter, view: &View, lens: Point, pitch: f64, heading: f64) {
    let (heading_sin, heading_cos) = (heading.to_radians() as f32).sin_cos();
    let (pitch_sin, pitch_cos) = (pitch.to_radians() as f32).clamp(-1.6, 1.6).sin_cos();
    let forward = [heading_sin * pitch_cos, heading_cos * pitch_cos, pitch_sin];
    // Level, so that it holds when the camera looks straight down
    let right = [heading_cos, -heading_sin, 0.0];
    let up = cross(right, forward);
    let corner = |r: f32, u: f32| -> Pos2 {
        let at = |i: usize| lens[i] + forward[i] * DEPTH + right[i] * r + up[i] * u;
        view.at([at(0), at(1), at(2)])
    };
    let (w, h) = (DEPTH * 0.5, DEPTH * 0.5 * 9.0 / 16.0);
    let picture = [corner(-w, h), corner(w, h), corner(w, -h), corner(-w, -h)];
    let apex = view.at(lens);
    let stroke = Stroke::new(1.5, theme::ACCENT);
    painter.add(Shape::convex_polygon(
        picture.to_vec(),
        theme::ACCENT.gamma_multiply(0.18),
        stroke,
    ));
    for corner in picture {
        painter.line_segment([apex, corner], stroke);
    }
    // The top of the picture, as Rerun marks it
    let top = [
        corner(-w * 0.3, h),
        corner(w * 0.3, h),
        corner(0.0, h * 1.5),
    ];
    painter.add(Shape::convex_polygon(
        top.to_vec(),
        theme::ACCENT.gamma_multiply(0.5),
        Stroke::NONE,
    ));
}

fn cross(a: Point, b: Point) -> Point {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// The rotation of the aircraft: roll about its length, then pitch about its width
struct Tilt {
    pitch: (f32, f32),
    roll: (f32, f32),
}

impl Tilt {
    fn new(pitch: f64, roll: f64) -> Self {
        Tilt {
            pitch: (pitch.to_radians() as f32).sin_cos(),
            roll: (roll.to_radians() as f32).sin_cos(),
        }
    }

    fn apply(&self, [x, y, z]: Point) -> Point {
        // Roll right: the right side goes down
        let (sin, cos) = self.roll;
        let (x, z) = (x * cos + z * sin, -x * sin + z * cos);
        // Pitch up: the front goes up
        let (sin, cos) = self.pitch;
        let (y, z) = (y * cos - z * sin, y * sin + z * cos);
        [x, y, z]
    }
}

/// The values under the drawing: pitch, roll, heading and the gimbal's pitch
fn values(ui: &mut Ui, attitude: &Attitude, width: f32) {
    // Signed, except 0: a small angle reads 0°, not -0° or +0°
    let signed = |v: f64| match v.round() {
        0.0 => "0°".to_owned(),
        v => format!("{v:+.0}°"),
    };
    let mut items = vec![
        format!("Pitch {}", signed(attitude.pitch)),
        format!("Roll {}", signed(attitude.roll)),
        format!("Heading {:03.0}°", attitude.yaw.round().rem_euclid(360.0)),
    ];
    if let Some((pitch, _)) = attitude.gimbal {
        items.push(format!("Gimbal {}", signed(pitch)));
    }
    // Each value whole, as many on a row as fit, each row centered
    let font = theme::mono(11.0);
    let gap = "   ";
    let fits = |row: &str| {
        let galley = ui
            .painter()
            .layout_no_wrap(row.to_owned(), font.clone(), theme::ink_2());
        galley.size().x <= width
    };
    let mut rows: Vec<String> = Vec::new();
    for item in items {
        match rows.last_mut() {
            Some(row) if fits(&format!("{row}{gap}{item}")) => {
                row.push_str(gap);
                row.push_str(&item);
            }
            _ => rows.push(item),
        }
    }
    ui.add_space(VALUES_GAP);
    ui.spacing_mut().item_spacing.y = 4.0;
    for row in rows {
        let text = egui::RichText::new(row)
            .font(font.clone())
            .color(theme::ink_2());
        ui.add(egui::Label::new(text).wrap_mode(egui::TextWrapMode::Extend));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::pos2;

    fn close(a: Point, b: Point) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-5)
    }

    #[test]
    fn pitch_up_raises_the_nose_and_roll_right_lowers_the_right() {
        let up = Tilt::new(90.0, 0.0);
        assert!(close(up.apply([0.0, 1.0, 0.0]), [0.0, 0.0, 1.0]));
        let right = Tilt::new(0.0, 90.0);
        assert!(close(right.apply([1.0, 0.0, 0.0]), [0.0, 0.0, -1.0]));
    }

    #[test]
    fn the_near_side_is_drawn_lower_and_the_far_side_higher() {
        let view = View {
            center: pos2(0.0, 0.0),
            scale: 100.0,
        };
        let (near, near_depth) = view.project([0.0, -1.0, 0.0]);
        let (far, far_depth) = view.project([0.0, 1.0, 0.0]);
        assert!(near.y > far.y && near_depth < far_depth);
    }
}

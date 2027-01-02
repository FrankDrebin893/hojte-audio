//! The instrument at the foot of a drawer's panel: one dark glass with the three meters of an amp
//! and the tone curve of a cabinet on it. What is lit on it is what is known about the sound,
//! in brass; the glass's own print is quiet. When the pointer goes to another card the meters and
//! the curve go to their new places over a moment, and then nothing is painted again.

use nih_plug_egui::egui::{
    epaint::Vertex, vec2, Align2, Color32, Id, Mesh, Painter, Pos2, Rect, Shadow, Shape, Stroke, Ui,
};
use suite_common::ui::{self, theme};

use super::card::{print_heading, quiet};
use crate::amp::model::CabModel;
use crate::guide::Meters;

/// How long the meters and the curve take to another card's, in seconds
const GLIDE_S: f64 = 0.16;
const LABEL_SIZE: f32 = 22.0;
const NUMBER_SIZE: f32 = 20.0;
const LEGEND_SIZE: f32 = 20.0;

/// The part of the glass the meters take, from its left edge
const METERS_WIDTH: f32 = 464.0;
const SEGMENTS: usize = 10;
const SEGMENT: f32 = 22.0;
const SEGMENT_GAP: f32 = 5.0;
const SEGMENT_HEIGHT: f32 = 12.0;

/// The lowest and highest frequency of a tone curve
const CURVE_HZ: [f32; 2] = [60.0, 10_000.0];
/// The level at a curve's top and at its foot
const CURVE_DB: [f32; 2] = [8.0, -26.0];
const CURVE_POINTS: usize = 192;
/// The width of a tone curve's line
const CURVE_STROKE: f32 = 3.0;
/// Where the lows end and the highs begin
const ZONES_HZ: [f32; 2] = [250.0, 2000.0];

/// Which curves the glass shows
pub(super) enum Curves<'a> {
    /// An amp's: its meters, and the curve of its own cabinet
    Amp(Meters, &'a CabModel),
    /// A cabinet's under a heading, and that of the one that plays now behind it if it is another
    Cabinet(&'a str, &'a CabModel, Option<&'a CabModel>),
    /// A file of the player's, which has none
    None,
}

/// The instrument filling `glass`. `id` tells one opening of a drawer from another: what it shows
/// first is there at once
pub(super) fn paint(ui: &Ui, glass: Rect, curves: &Curves, id: Id) {
    let painter = ui.painter();
    ui::led::paint_window(painter, glass);
    let mut plot = glass;
    match curves {
        Curves::Amp(meters, own) => {
            paint_meters(ui, glass, *meters, id);
            plot.min.x += METERS_WIDTH;
            painter.vline(
                plot.left(),
                glass.top() + 24.0..=glass.bottom() - 24.0,
                Stroke::new(1.0_f32, etched()),
            );
            plot_curve(ui, plot, "Tone of its own cabinet", own, None, id);
        }
        Curves::Cabinet(heading, model, playing) => {
            plot_curve(ui, plot, heading, model, *playing, id)
        }
        Curves::None => {
            paint_grid(painter, plot_area(plot));
            let text = "No tone curve for a file of your own";
            let font = theme::body(LABEL_SIZE);
            painter.text(glass.center(), Align2::CENTER_CENTER, text, font, quiet());
        }
    }
}

/// The thin lines etched in the glass
fn etched() -> Color32 {
    theme::SILK.gamma_multiply(0.14)
}

/// What is shown on its way to `target`, which is what `of` has: there at once the first time,
/// and over `GLIDE_S` when `of` has changed since. Asks for a repaint until it has arrived
fn glide(ui: &Ui, id: Id, of: u64, target: &[f32]) -> Vec<f32> {
    #[derive(Clone)]
    struct Glide {
        of: u64,
        from: Vec<f32>,
        shown: Vec<f32>,
        since: f64,
    }
    let now = ui.input(|input| input.time);
    let mut glide = ui.data(|data| data.get_temp::<Glide>(id)).unwrap_or_else(|| Glide {
        of,
        from: target.to_vec(),
        shown: target.to_vec(),
        since: now - GLIDE_S,
    });
    if glide.of != of {
        glide = Glide { of, from: glide.shown, shown: Vec::new(), since: now };
    }
    let along = ((now - glide.since) / GLIDE_S).clamp(0.0, 1.0) as f32;
    if along < 1.0 {
        ui.ctx().request_repaint();
    }
    let eased = 1.0 - (1.0 - along) * (1.0 - along);
    glide.shown =
        glide.from.iter().zip(target).map(|(from, to)| from + (to - from) * eased).collect();
    let shown = glide.shown.clone();
    ui.data_mut(|data| data.insert_temp(id, glide));
    shown
}

/// The three meters, one under another: the label, ten segments and the number
fn paint_meters(ui: &Ui, glass: Rect, meters: Meters, id: Id) {
    let painter = ui.painter();
    let named = meters.named();
    let target = named.map(|(_, value)| f32::from(value));
    let of = named.iter().fold(0, |of, (_, value)| of * 16 + u64::from(*value));
    let shown = glide(ui, id.with("meters"), of, &target);
    let pitch = glass.height() * 0.26;
    for (row, ((label, value), shown)) in named.into_iter().zip(shown).enumerate() {
        let y = glass.center().y + (row as f32 - 1.0) * pitch;
        let font = theme::body(LABEL_SIZE);
        let at = Pos2::new(glass.left() + 26.0, y);
        painter.text(at, Align2::LEFT_CENTER, label, font, theme::SILK);
        let left = glass.left() + 126.0;
        // Each lit segment has its own glow, and the dark ones stand before those
        let segments = (0..SEGMENTS).map(|segment| {
            let at = Pos2::new(
                left + segment as f32 * (SEGMENT + SEGMENT_GAP),
                y - SEGMENT_HEIGHT / 2.0,
            );
            let share = (shown - segment as f32).clamp(0.0, 1.0);
            (Rect::from_min_size(at, vec2(SEGMENT, SEGMENT_HEIGHT)), share)
        });
        for (at, share) in segments.clone().filter(|(_, share)| *share > 0.0) {
            let color = ui::BRASS.gamma_multiply(0.16 * share);
            let glow = Shadow { offset: [0, 0], blur: 14, spread: 1, color };
            painter.add(glow.as_shape(at, 3.0));
        }
        let dark = theme::blend(Color32::from_rgb(9, 12, 15), theme::SILK, 0.14);
        for (at, share) in segments {
            painter.rect_filled(at, 3.0, theme::blend(dark, ui::BRASS, share));
        }
        let at = Pos2::new(left + SEGMENTS as f32 * (SEGMENT + SEGMENT_GAP) + 32.0, y);
        painter.text(at, Align2::RIGHT_CENTER, value, theme::mono(NUMBER_SIZE), theme::SILK);
    }
}

/// How far along a tone curve `freq_hz` stands, 0 to 1
fn curve_x(freq_hz: f32) -> f32 {
    (freq_hz / CURVE_HZ[0]).ln() / (CURVE_HZ[1] / CURVE_HZ[0]).ln()
}

/// The level of a cabinet as it is designed at each point of its curve, in dB, evened out over a
/// third of an octave: the comb of a cabinet's reflections is finer than an ear hears as its tone
fn levels(model: &CabModel) -> Vec<f32> {
    const RATE: f32 = 48_000.0;
    /// How many points on either side of one have a say in it
    const REACH: usize = 9;
    let ir = crate::cab::design_ir(model, RATE);
    let power: Vec<f32> = (0..CURVE_POINTS + 2 * REACH)
        .map(|point| {
            let along = (point as f32 - REACH as f32) / (CURVE_POINTS - 1) as f32;
            let freq_hz = CURVE_HZ[0] * (CURVE_HZ[1] / CURVE_HZ[0]).powf(along);
            ir.magnitude(freq_hz, RATE).powi(2)
        })
        .collect();
    (0..CURVE_POINTS)
        .map(|point| {
            let (mut sum, mut shares) = (0.0, 0.0);
            for (place, power) in power[point..=point + 2 * REACH].iter().enumerate() {
                let away = (place as f32 - REACH as f32) / (REACH as f32 + 1.0);
                let share = (1.0 + (std::f32::consts::PI * away).cos()) / 2.0;
                sum += share * power;
                shares += share;
            }
            10.0 * (sum / shares).max(1e-12).log10()
        })
        .collect()
}

/// `levels` of a cabinet the editor shows again and again, worked out once
fn kept_levels(ui: &Ui, model: &CabModel) -> (u64, std::sync::Arc<Vec<f32>>) {
    let of = std::ptr::from_ref(model) as u64;
    let id = Id::new(("drawer-tone", of));
    if let Some(kept) = ui.data(|data| data.get_temp(id)) {
        return (of, kept);
    }
    let kept = std::sync::Arc::new(levels(model));
    ui.data_mut(|data| data.insert_temp(id, kept.clone()));
    (of, kept)
}

/// The line through `levels` across `area`, far enough inside it that its width stays in it. Where
/// it falls below the foot for good it ends, on the foot
fn line(levels: &[f32], area: Rect) -> Vec<Pos2> {
    let area = area.shrink(CURVE_STROKE);
    let at = |point: f32, level: f32| {
        let along = point / (CURVE_POINTS - 1) as f32;
        let level = level.clamp(CURVE_DB[1], CURVE_DB[0]);
        let down = (CURVE_DB[0] - level) / (CURVE_DB[0] - CURVE_DB[1]);
        Pos2::new(area.left() + along * area.width(), area.top() + down * area.height())
    };
    let last = levels.iter().rposition(|level| *level > CURVE_DB[1]).unwrap_or(0);
    let mut line: Vec<Pos2> =
        levels[..=last].iter().enumerate().map(|(place, level)| at(place as f32, *level)).collect();
    if let Some(next) = levels.get(last + 1) {
        let share = (levels[last] - CURVE_DB[1]) / (levels[last] - next);
        line.push(at(last as f32 + share.clamp(0.0, 1.0), CURVE_DB[1]));
    }
    line
}

/// The tone curve of a cabinet across `area`, as `paint` draws it
#[cfg(test)]
pub(crate) fn curve(model: &CabModel, area: Rect) -> Vec<Pos2> {
    line(&levels(model), area)
}

/// The tone curve of `model` with its print: `heading` above it, and under it where the lows, the
/// middle and the highs are. `behind` is another cabinet's, dashed, and a legend says which is
/// which
fn plot_curve(
    ui: &Ui,
    plot: Rect,
    heading: &str,
    model: &CabModel,
    behind: Option<&CabModel>,
    id: Id,
) {
    let painter = ui.painter();
    let (left, right) = (plot.left() + MARGIN, plot.right() - MARGIN);
    let header = plot.top() + 25.0;
    print_heading(painter, Pos2::new(left, header), heading);
    let area = plot_area(plot);
    paint_grid(painter, area);
    paint_axis(painter, area);

    if let Some(behind) = behind {
        let (of, levels) = kept_levels(ui, behind);
        let shown = glide(ui, id.with("behind"), of, &levels);
        let stroke = Stroke::new(2.0_f32, dashed());
        painter.extend(Shape::dashed_line(&line(&shown, area), stroke, 7.0, 6.0));
        paint_legend(painter, Pos2::new(right, header));
    }
    let (of, levels) = kept_levels(ui, model);
    let shown = line(&glide(ui, id.with("curve"), of, &levels), area);
    paint_fill(painter, &shown, area);
    let glow = Stroke::new(CURVE_STROKE * 3.0, ui::BRASS.gamma_multiply(0.12));
    painter.add(Shape::line(shown.clone(), glow));
    painter.add(Shape::line(shown, Stroke::new(CURVE_STROKE, ui::BRASS)));
}

/// The colour of the curve of the cabinet that plays, behind the one that is read about
fn dashed() -> Color32 {
    theme::CHROME
}

/// The space between a curve's sides and the edges of its part of the glass
const MARGIN: f32 = 26.0;

/// Where the curve stands on its part of the glass, `plot`: under the heading and over the print
fn plot_area(plot: Rect) -> Rect {
    Rect::from_min_max(
        Pos2::new(plot.left() + MARGIN, plot.top() + 44.0),
        Pos2::new(plot.right() - MARGIN, plot.bottom() - 38.0),
    )
}

/// Lines at the octaves that count and every 10 dB
fn paint_grid(painter: &Painter, area: Rect) {
    let x = |freq_hz: f32| area.left() + curve_x(freq_hz) * area.width();
    let faint = Stroke::new(1.0_f32, theme::SILK.gamma_multiply(0.06));
    for freq_hz in [100.0, 500.0, 1000.0, 5000.0] {
        painter.vline(x(freq_hz), area.y_range(), faint);
    }
    for db in [0.0, -10.0, -20.0] {
        let down = (CURVE_DB[0] - db) / (CURVE_DB[0] - CURVE_DB[1]);
        painter.hline(area.x_range(), area.top() + down * area.height(), faint);
    }
    let edge = Stroke::new(1.0_f32, etched());
    for freq_hz in ZONES_HZ {
        painter.vline(x(freq_hz), area.top()..=area.bottom() + 6.0, edge);
    }
    painter.hline(area.x_range(), area.bottom(), edge);
}

/// The print under a curve: the frequencies, and the name of each zone in the middle of what they
/// leave free
fn paint_axis(painter: &Painter, area: Rect) {
    let x = |freq_hz: f32| area.left() + curve_x(freq_hz) * area.width();
    let y = area.bottom() + 20.0;
    let printed = [
        (CURVE_HZ[0], "60 Hz", Align2::LEFT_CENTER),
        (ZONES_HZ[0], "250", Align2::CENTER_CENTER),
        (ZONES_HZ[1], "2 kHz", Align2::CENTER_CENTER),
        (CURVE_HZ[1], "10 kHz", Align2::RIGHT_CENTER),
    ]
    .map(|(freq_hz, label, align)| {
        painter.text(Pos2::new(x(freq_hz), y), align, label, theme::mono(18.0), quiet())
    });
    for (between, word) in printed.windows(2).zip(["Low", "Mid", "High"]) {
        let at = Pos2::new((between[0].right() + between[1].left()) / 2.0, y);
        painter.text(at, Align2::CENTER_CENTER, word, theme::body(LEGEND_SIZE), theme::SILK);
    }
}

/// Which line is which, ending at `right_center`
fn paint_legend(painter: &Painter, right_center: Pos2) {
    const SAMPLE: f32 = 30.0;
    let mut right = right_center.x;
    for (text, solid) in [("playing now", false), ("this cabinet", true)] {
        let font = theme::body(LEGEND_SIZE);
        let at = Pos2::new(right, right_center.y);
        let printed = painter.text(at, Align2::RIGHT_CENTER, text, font, theme::SILK);
        let end = Pos2::new(printed.left() - 10.0, right_center.y + 1.0);
        let sample = [end - vec2(SAMPLE, 0.0), end];
        if solid {
            painter.line_segment(sample, Stroke::new(CURVE_STROKE, ui::BRASS));
        } else {
            painter.extend(Shape::dashed_line(&sample, Stroke::new(2.0_f32, dashed()), 7.0, 6.0));
        }
        right = end.x - SAMPLE - 28.0;
    }
}

/// Light under a curve, gone at the foot of `area`
fn paint_fill(painter: &Painter, line: &[Pos2], area: Rect) {
    let mut mesh = Mesh::default();
    let foot = area.bottom();
    for at in line {
        let share = ((foot - at.y) / area.height()).clamp(0.0, 1.0);
        for (y, strength) in [(at.y, 0.34 * share), (foot, 0.0)] {
            mesh.vertices.push(Vertex {
                pos: Pos2::new(at.x, y),
                uv: nih_plug_egui::egui::epaint::WHITE_UV,
                color: ui::BRASS.gamma_multiply(strength),
            });
        }
    }
    for step in 0..(line.len() as u32).saturating_sub(1) {
        let at = step * 2;
        mesh.add_triangle(at, at + 1, at + 2);
        mesh.add_triangle(at + 1, at + 2, at + 3);
    }
    painter.add(Shape::mesh(mesh));
}

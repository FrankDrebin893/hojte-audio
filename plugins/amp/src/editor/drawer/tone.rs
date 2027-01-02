//! The instrument at the foot of a drawer's panel: one dark glass with the three meters of an amp
//! and the tone curve of a cabinet on it, or with what a pedal does to a sound (`trace.rs`). What
//! is lit on it is what is known about the sound, in brass; the glass's own print is quiet. When
//! the pointer goes to another card the meters and the curve go to their new places over a moment,
//! and then nothing is painted again.

use nih_plug_egui::egui::{
    epaint::Vertex, vec2, Align2, Color32, Id, Mesh, Painter, Pos2, Rect, Shadow, Shape, Stroke, Ui,
};
use suite_common::ui::{self, theme};

use super::card::{print_heading, quiet};
use crate::amp::model::CabModel;
use crate::guide::Meters;
use crate::slots::EffectKind;
use crate::trace::{self, Axis, Trace};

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
const CURVE_HZ: [f32; 2] = trace::TONE_HZ;
/// The level at a curve's top and at its foot
const CURVE_DB: [f32; 2] = [8.0, -26.0];
const CURVE_POINTS: usize = trace::POINTS;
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
    /// What a pedal does to a sound, with its meters if it distorts
    Pedal(EffectKind),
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
            plot = beside_meters(ui, glass, *meters, id);
            plot_curve(ui, plot, "Tone of its own cabinet", own, None, id);
        }
        Curves::Cabinet(heading, model, playing) => {
            plot_curve(ui, plot, heading, model, *playing, id)
        }
        Curves::Pedal(kind) => {
            let trace = trace::of(*kind);
            if let Some(meters) = trace.meters {
                plot = beside_meters(ui, glass, meters, id);
            }
            plot_trace(ui, plot, trace, kind.index() as u64, id);
        }
        Curves::None => {
            paint_grid(painter, plot_area(plot), CURVE_DB);
            let text = "No tone curve for a file of your own";
            let font = theme::body(LABEL_SIZE);
            painter.text(glass.center(), Align2::CENTER_CENTER, text, font, quiet());
        }
    }
}

/// The meters at the left end of `glass`. Returns what is left of it
fn beside_meters(ui: &Ui, glass: Rect, meters: Meters, id: Id) -> Rect {
    paint_meters(ui, glass, meters, id);
    let plot = glass.with_min_x(glass.left() + METERS_WIDTH);
    let edge = Stroke::new(1.0_f32, etched());
    ui.painter().vline(plot.left(), glass.top() + 24.0..=glass.bottom() - 24.0, edge);
    plot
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
    const REACH: usize = 18;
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

/// The line through `levels` across `area`, whose top and foot are at the levels of `range`, far
/// enough inside it that its width stays in it. Where it falls below the foot for good it ends, on
/// the foot
fn line(levels: &[f32], area: Rect, [top, foot]: [f32; 2]) -> Vec<Pos2> {
    let area = area.shrink(CURVE_STROKE);
    let at = |point: f32, level: f32| {
        let along = point / (CURVE_POINTS - 1) as f32;
        let down = (top - level.clamp(foot, top)) / (top - foot);
        Pos2::new(area.left() + along * area.width(), area.top() + down * area.height())
    };
    let last = levels.iter().rposition(|level| *level > foot).unwrap_or(0);
    let mut line: Vec<Pos2> =
        levels[..=last].iter().enumerate().map(|(place, level)| at(place as f32, *level)).collect();
    if let Some(next) = levels.get(last + 1) {
        let share = (levels[last] - foot) / (levels[last] - next);
        line.push(at(last as f32 + share.clamp(0.0, 1.0), foot));
    }
    line
}

/// The tone curve of a cabinet across `area`, as `paint` draws it
#[cfg(test)]
pub(crate) fn curve(model: &CabModel, area: Rect) -> Vec<Pos2> {
    line(&levels(model), area, CURVE_DB)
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
    let area = plot_area(plot);
    print_plot_heading(painter, plot, heading);
    paint_grid(painter, area, CURVE_DB);
    paint_axis(painter, area);

    if let Some(behind) = behind {
        let (of, levels) = kept_levels(ui, behind);
        let shown = glide(ui, id.with("behind"), of, &levels);
        paint_behind(painter, &line(&shown, area, CURVE_DB));
        paint_legend(painter, plot, Some("playing now"), "this cabinet");
    }
    let (of, levels) = kept_levels(ui, model);
    let shown = line(&glide(ui, id.with("curve"), of, &levels), area, CURVE_DB);
    paint_fill(painter, &shown, area, area.bottom());
    paint_line(painter, shown);
}

/// What a pedal does to a sound, with its print: the sound it is compared with dashed behind it,
/// and a legend that says which is which. `of` tells one pedal from another
fn plot_trace(ui: &Ui, plot: Rect, trace: &Trace, of: u64, id: Id) {
    let painter = ui.painter();
    let mut area = plot_area(plot);
    if trace.axis == Axis::Wave {
        // Nothing is printed under it
        area.max.y = plot.bottom() - 18.0;
    }
    let [behind, over] = &trace.names;
    print_plot_heading(painter, plot, &trace.heading);
    let behind = trace.is_two_lines().then_some(behind.as_str());
    paint_legend(painter, plot, behind, over);
    match trace.axis {
        Axis::Tone => {
            paint_grid(painter, area, trace.range);
            paint_axis(painter, area);
        }
        Axis::Seconds(seconds) => paint_seconds(painter, area, seconds, trace.range),
        Axis::Wave => {
            let edge = Stroke::new(1.0_f32, etched());
            painter.hline(area.x_range(), area.center().y, edge);
        }
    }
    // Two pedals' pictures have little in common but where they stand: the lines go from one to the
    // other as heights
    let [top, foot] = trace.range;
    let heights =
        |line: &[f32]| line.iter().map(|at| (at - foot) / (top - foot)).collect::<Vec<f32>>();
    let shown = |name: &str, heights: &[f32]| {
        line(&glide(ui, id.with(name), of, heights), area, [1.0, 0.0])
    };
    let [behind, over] = &trace.lines;
    paint_behind(painter, &shown("behind", &heights(behind)));
    let over = shown("curve", &heights(over));
    let middle = trace.axis == Axis::Wave;
    paint_fill(painter, &over, area, if middle { area.center().y } else { area.bottom() });
    paint_line(painter, over);
}

/// The heading of `plot`, over where its curve stands
fn print_plot_heading(painter: &Painter, plot: Rect, heading: &str) {
    print_heading(painter, Pos2::new(plot.left() + MARGIN, plot.top() + 25.0), heading);
}

/// The curve that is read about
fn paint_line(painter: &Painter, line: Vec<Pos2>) {
    let glow = Stroke::new(CURVE_STROKE * 3.0, ui::BRASS.gamma_multiply(0.12));
    painter.add(Shape::line(line.clone(), glow));
    painter.add(Shape::line(line, Stroke::new(CURVE_STROKE, ui::BRASS)));
}

/// The curve behind the one that is read about
fn paint_behind(painter: &Painter, line: &[Pos2]) {
    painter.extend(Shape::dashed_line(line, Stroke::new(2.0_f32, dashed()), 7.0, 6.0));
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

/// Lines at the octaves that count and every 10 dB of `range`
fn paint_grid(painter: &Painter, area: Rect, range: [f32; 2]) {
    let x = |freq_hz: f32| area.left() + curve_x(freq_hz) * area.width();
    let faint = Stroke::new(1.0_f32, theme::SILK.gamma_multiply(0.06));
    for freq_hz in [100.0, 500.0, 1000.0, 5000.0] {
        painter.vline(x(freq_hz), area.y_range(), faint);
    }
    paint_levels(painter, area, range);
    let edge = Stroke::new(1.0_f32, etched());
    for freq_hz in ZONES_HZ {
        painter.vline(x(freq_hz), area.top()..=area.bottom() + 6.0, edge);
    }
    painter.hline(area.x_range(), area.bottom(), edge);
}

/// A line every 10 dB of `range`, whose ends are at the top and the foot of `area`
fn paint_levels(painter: &Painter, area: Rect, [top, foot]: [f32; 2]) {
    let faint = Stroke::new(1.0_f32, theme::SILK.gamma_multiply(0.06));
    for db in (-4..=1).map(|tens| tens as f32 * 10.0).filter(|db| (foot..top).contains(db)) {
        let down = (top - db) / (top - foot);
        painter.hline(area.x_range(), area.top() + down * area.height(), faint);
    }
}

/// The lines and the print of a level as the time goes: every half second, a number at the whole
/// ones
fn paint_seconds(painter: &Painter, area: Rect, seconds: f32, range: [f32; 2]) {
    paint_levels(painter, area, range);
    let faint = Stroke::new(1.0_f32, theme::SILK.gamma_multiply(0.06));
    let edge = Stroke::new(1.0_f32, etched());
    let y = area.bottom() + 20.0;
    for half in 0..=(seconds * 2.0) as usize {
        let x = area.left() + half as f32 / (seconds * 2.0) * area.width();
        if half % 2 == 1 {
            painter.vline(x, area.y_range(), faint);
            continue;
        }
        let align = match half {
            0 => Align2::LEFT_CENTER,
            _ if half as f32 >= seconds * 2.0 => Align2::RIGHT_CENTER,
            _ => Align2::CENTER_CENTER,
        };
        painter.vline(x, area.top()..=area.bottom() + 6.0, faint);
        painter.text(Pos2::new(x, y), align, format!("{} s", half / 2), theme::mono(18.0), quiet());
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

/// How long the line beside each name of a legend is
const SAMPLE: f32 = 26.0;
/// The space between it and the name
const SAMPLE_GAP: f32 = 10.0;
/// The space between two entries
const LEGEND_GAP: f32 = 20.0;

/// How far to the left of its name an entry of a legend reaches
#[cfg(all(test, target_os = "linux"))]
pub(crate) fn legend_reach() -> f32 {
    SAMPLE_GAP + SAMPLE
}

/// Which line is which at the right end of `plot`'s heading: the dashed one, if it shows, and the
/// other
fn paint_legend(painter: &Painter, plot: Rect, behind: Option<&str>, over: &str) {
    let y = plot.top() + 25.0;
    let mut right = plot.right() - MARGIN;
    let behind = behind.map(|text| (text, false));
    for (text, solid) in behind.into_iter().chain([(over, true)]) {
        let font = theme::body(LEGEND_SIZE);
        let at = Pos2::new(right, y);
        let printed = painter.text(at, Align2::RIGHT_CENTER, text, font, theme::SILK);
        let end = Pos2::new(printed.left() - SAMPLE_GAP, y + 1.0);
        let sample = [end - vec2(SAMPLE, 0.0), end];
        if solid {
            painter.line_segment(sample, Stroke::new(CURVE_STROKE, ui::BRASS));
        } else {
            paint_behind(painter, &sample);
        }
        right = end.x - SAMPLE - LEGEND_GAP;
    }
}

/// Light between a curve across `area` and the height `foot`, where it is gone
fn paint_fill(painter: &Painter, line: &[Pos2], area: Rect, foot: f32) {
    let mut mesh = Mesh::default();
    for at in line {
        let share = ((foot - at.y).abs() / area.height()).clamp(0.0, 1.0);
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

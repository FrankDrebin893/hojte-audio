//! Counts the measurable faults of an editor's picture: controls that overlap, text that is clipped,
//! text too faint to read, controls too small to hit (track `look`, `tracks/look/README.md`).
//!
//! What is counted comes from two places. The **layout** is egui's own, read off a drawn frame: its record
//! of the last pass holds the rectangle and the layer of every widget that senses a click or a drag
//! (`ui.interact`), and the frame's shapes hold every piece of text with the rectangle it was
//! laid out in and the clip rectangle it was painted through. The **picture** is the render: the
//! pixels behind a piece of text. The counters themselves ([`overlapping_targets`],
//! [`clipped_texts`], [`faint_texts`], [`small_targets`]) take only that data, so a unit test counts
//! them on a made-up layout. [`capture`] fills it from a [`Harness`](super::snapshot::Harness).
//!
//! Only for tests: behind the `snapshot` feature, like [`snapshot`](super::snapshot).

use nih_plug_egui::egui::{Color32, Pos2, Rect};

/// A hit target of at least this many points on each side passes (WCAG 2.2, 2.5.8 Target Size)
pub const MIN_TARGET: f32 = 24.0;

/// The contrast ratio body text needs, and large text (WCAG 2.2, 1.4.3 Contrast)
pub const BODY_CONTRAST: f32 = 4.5;
pub const LARGE_CONTRAST: f32 = 3.0;

/// Text of this many points or more counts as large: 24 px, the 18 pt of WCAG
pub const LARGE_TEXT: f32 = 24.0;

/// Two targets overlap when they share more than this many square points and neither holds
/// the other (a plate with its buttons set into it is layered on purpose; two plates that
/// cross are not)
pub const MIN_OVERLAP_AREA: f32 = 4.0;

/// How far past its clip rectangle a piece of text may stand before it counts as clipped, in points:
/// the antialiasing edge of a glyph
pub const CLIP_SLACK: f32 = 0.75;

/// A widget that takes a click or a drag
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub rect: Rect,
    /// The window layer on top at the middle of the rectangle (an id for it): two targets in
    /// different layers are a plate over a face, not a pair that overlaps
    pub layer: u64,
}

/// A piece of text as it was laid out and painted
#[derive(Clone, Debug, PartialEq)]
pub struct TextRun {
    pub text: String,
    /// Where its glyphs stand in the window
    pub rect: Rect,
    /// The rectangle it was painted through: what is outside it is not drawn
    pub clip: Rect,
    /// Its colour, with its opacity
    pub color: Color32,
    /// Its size in points
    pub size: f32,
    /// egui shortened it (a row limit)
    pub elided: bool,
    /// Something opaque is painted over all of it afterwards (a plate over the face under it): it cannot
    /// be read, so it has no contrast and is not clipped
    pub covered: bool,
}

/// What one drawn window holds
#[derive(Clone, Debug, Default)]
pub struct Capture {
    pub width: u32,
    pub height: u32,
    pub targets: Vec<Target>,
    pub texts: Vec<TextRun>,
    /// The render, RGBA, `width` by `height`
    pub pixels: Vec<u8>,
}

/// The number of each fault in one capture
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub overlaps: usize,
    pub clipped: usize,
    pub faint: usize,
    pub small: usize,
}

impl Capture {
    pub fn counts(&self) -> Counts {
        Counts {
            overlaps: overlapping_targets(&self.targets),
            clipped: clipped_texts(&self.texts),
            faint: faint_texts(self),
            small: small_targets(&self.targets),
        }
    }
}

/// One fault found, for the verbose report and the marked picture
#[derive(Clone, Debug, PartialEq)]
pub struct Fault {
    pub kind: &'static str,
    pub rect: Rect,
    pub what: String,
}

impl Capture {
    /// Every fault the counters count, one by one (same rules, so `faults().len()` is the sum of the counts)
    pub fn faults(&self) -> Vec<Fault> {
        let mut found = Vec::new();
        for (index, a) in self.targets.iter().enumerate() {
            for b in &self.targets[index + 1..] {
                if overlapping_targets(&[a.clone(), b.clone()]) == 1 {
                    found.push(Fault {
                        kind: "overlap",
                        rect: a.rect.intersect(b.rect),
                        what: format!("{:?} with {:?}", a.rect, b.rect),
                    });
                }
            }
        }
        for run in self.texts.iter().filter(|run| is_clipped(run)) {
            found.push(Fault {
                kind: "clipped",
                rect: run.rect,
                what: format!("{:?} past {:?}", run.text, run.clip),
            });
        }
        for (run, ratio, needed) in readings(self) {
            if ratio < needed {
                found.push(Fault {
                    kind: "faint",
                    rect: run.rect,
                    what: format!(
                        "{:?} {ratio:.2}:1, needs {needed} (text {:?})",
                        run.text, run.color
                    ),
                });
            }
        }
        for target in self.targets.iter().filter(|t| small_targets(std::slice::from_ref(t)) == 1) {
            found.push(Fault {
                kind: "small",
                rect: target.rect,
                what: format!("{}x{}", target.rect.width(), target.rect.height()),
            });
        }
        found
    }
}

fn contains(outer: Rect, inner: Rect) -> bool {
    outer.expand(0.5).contains_rect(inner)
}

/// Pairs of targets that cross each other
pub fn overlapping_targets(targets: &[Target]) -> usize {
    let mut pairs = 0;
    for (index, a) in targets.iter().enumerate() {
        for b in &targets[index + 1..] {
            let shared = a.rect.intersect(b.rect);
            if a.layer == b.layer
                && shared.is_positive()
                && shared.area() > MIN_OVERLAP_AREA
                && !contains(a.rect, b.rect)
                && !contains(b.rect, a.rect)
            {
                pairs += 1;
            }
        }
    }
    pairs
}

/// Targets with a side under [`MIN_TARGET`]
pub fn small_targets(targets: &[Target]) -> usize {
    targets
        .iter()
        .filter(|target| target.rect.width() < MIN_TARGET || target.rect.height() < MIN_TARGET)
        .count()
}

/// Pieces of text that are cut off: shortened by egui, or standing past the clip they were painted through
/// (the window's edge is one). Text that is not drawn at all (no colour) is not counted
pub fn clipped_texts(texts: &[TextRun]) -> usize {
    texts.iter().filter(|run| is_clipped(run)).count()
}

fn is_clipped(run: &TextRun) -> bool {
    if run.color.a() == 0 || run.text.trim().is_empty() || run.covered {
        return false;
    }
    run.elided || !run.clip.expand(CLIP_SLACK).contains_rect(run.rect)
}

/// The WCAG relative luminance of an sRGB colour
fn luminance(color: [f32; 3]) -> f32 {
    let channel = |c: f32| {
        let c = c / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(color[0]) + 0.7152 * channel(color[1]) + 0.0722 * channel(color[2])
}

/// The WCAG contrast ratio of two sRGB colours, 1 to 21
pub fn contrast_ratio(a: [f32; 3], b: [f32; 3]) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// How near a pixel's channels must all be to the text's own colour for the pixel to count as the text (and
/// not what is behind it)
pub const INK_TOLERANCE: f32 = 40.0;

/// The colour that most pixels of `rect` have, as the mean of the pixels in the most crowded bucket of
/// a 16 by 16 by 16 grid of colours, leaving out the pixels within [`INK_TOLERANCE`] of `ink` (the text's own
/// colour, when it is solid, so that heavy lettering is not taken for its own background): what is behind a
/// text. `None` when the rectangle holds no such pixel of the picture
pub fn backdrop(
    pixels: &[u8],
    width: u32,
    height: u32,
    rect: Rect,
    ink: Option<[f32; 3]>,
) -> Option<[f32; 3]> {
    let x0 = rect.min.x.floor().max(0.0) as u32;
    let y0 = rect.min.y.floor().max(0.0) as u32;
    let x1 = (rect.max.x.ceil().max(0.0) as u32).min(width);
    let y1 = (rect.max.y.ceil().max(0.0) as u32).min(height);
    // Bucket -> (count, sum of r, g, b)
    let mut buckets = std::collections::HashMap::<u16, (u32, [u64; 3])>::new();
    for y in y0..y1 {
        for x in x0..x1 {
            let at = ((y * width + x) * 4) as usize;
            let (r, g, b) = (pixels[at], pixels[at + 1], pixels[at + 2]);
            if ink.is_some_and(|ink| {
                (r as f32 - ink[0]).abs() < INK_TOLERANCE
                    && (g as f32 - ink[1]).abs() < INK_TOLERANCE
                    && (b as f32 - ink[2]).abs() < INK_TOLERANCE
            }) {
                continue;
            }
            let key = ((r >> 4) as u16) << 8 | ((g >> 4) as u16) << 4 | (b >> 4) as u16;
            let bucket = buckets.entry(key).or_insert((0, [0; 3]));
            bucket.0 += 1;
            bucket.1[0] += r as u64;
            bucket.1[1] += g as u64;
            bucket.1[2] += b as u64;
        }
    }
    // Ties go to the lower key, so the same picture always gives the same colour
    let (_, (count, sum)) =
        buckets.into_iter().max_by_key(|(key, (count, _))| (*count, u16::MAX - key))?;
    Some(sum.map(|c| c as f32 / count as f32))
}

/// The contrast of a piece of text against the pixels behind it, `None` when it cannot be read off
/// the picture (it stands outside it, or is not drawn)
pub fn text_contrast(capture: &Capture, run: &TextRun) -> Option<f32> {
    if run.color.a() == 0 || run.text.trim().is_empty() || run.covered {
        return None;
    }
    let seen = run.rect.expand(2.0).intersect(Rect::from_min_size(
        Pos2::ZERO,
        nih_plug_egui::egui::vec2(capture.width as f32, capture.height as f32),
    ));
    if !seen.is_positive() {
        return None;
    }
    let alpha = run.color.a() as f32 / 255.0;
    let solid = run.color.a() == 255;
    let ink = solid.then(|| [run.color.r() as f32, run.color.g() as f32, run.color.b() as f32]);
    // A text in the colour of its ground leaves nothing once its own colour is left out: then it is that colour, 1:1
    let back = backdrop(&capture.pixels, capture.width, capture.height, seen, ink)
        .or_else(|| backdrop(&capture.pixels, capture.width, capture.height, seen, None))?;
    // `Color32` is premultiplied: its channels already carry the alpha, so only the backdrop is
    // scaled
    let front = [run.color.r(), run.color.g(), run.color.b()]
        .iter()
        .zip(back)
        .map(|(&c, b)| c as f32 + b * (1.0 - alpha))
        .collect::<Vec<_>>();
    Some(contrast_ratio([front[0], front[1], front[2]], back))
}

/// How far apart, in points, the same text may be drawn twice for the first to be a shadow of the second
pub const SHADOW_REACH: f32 = 4.0;

/// Whether the text at `index` is the shadow or extrusion of a later one: the same string, set a few points off, drawn
/// first so the later covers it. A shadow is not read, so it has no contrast to measure
fn is_shadow(texts: &[TextRun], index: usize) -> bool {
    let run = &texts[index];
    texts[index + 1..].iter().any(|later| {
        later.text == run.text && (later.rect.center() - run.rect.center()).length() <= SHADOW_REACH
    })
}

/// The text runs that are read, with the ratio their colour makes against what is behind them and the ratio they need
fn readings(capture: &Capture) -> impl Iterator<Item = (&TextRun, f32, f32)> {
    capture.texts.iter().enumerate().filter_map(|(index, run)| {
        if is_shadow(&capture.texts, index) {
            return None;
        }
        let needed = if run.size >= LARGE_TEXT { LARGE_CONTRAST } else { BODY_CONTRAST };
        text_contrast(capture, run).map(|ratio| (run, ratio, needed))
    })
}

/// Pieces of text whose contrast against what is behind them is under the WCAG ratio for their size
/// (a shadow set behind the same text is not one)
pub fn faint_texts(capture: &Capture) -> usize {
    readings(capture).filter(|(_, ratio, needed)| ratio < needed).count()
}

#[cfg(target_os = "linux")]
pub use self::read::{capture, report};

#[cfg(target_os = "linux")]
mod read {
    use super::{Capture, Counts, Target, TextRun};
    use crate::ui::snapshot::Harness;
    use nih_plug_egui::egui::epaint::Shape;
    use nih_plug_egui::egui::{pos2, Color32, LayerId, Rect};

    /// Reads one drawn window: the layout from egui's output and the picture from a render.
    ///
    /// # Panics
    ///
    /// When the window has no text or no widget that takes a click, or cannot be rendered: an
    /// editor always has both, so none means the reading is broken, not that the editor is clean
    pub fn capture(harness: &mut Harness) -> Capture {
        let image = harness.render().expect("the window could not be rendered");
        let (width, height) = (image.width(), image.height());
        let mut flat = Vec::new();
        for clipped in &harness.output().shapes {
            flatten(&clipped.shape, clipped.clip_rect, &mut flat);
        }
        let mut texts = Vec::new();
        for (index, (shape, clip)) in flat.iter().enumerate() {
            if let Some(mut run) = text_run(shape, *clip) {
                run.covered = flat[index + 1..].iter().any(|(later, _)| covers(later, run.rect));
                texts.push(run);
            }
        }
        // egui's own record of the widgets of the last pass, layer by layer. Those that sense a click or a
        // drag count; one that another layer is on top of at its middle (a plate over the face) cannot be
        // reached, and does not
        let widgets: Vec<(LayerId, Rect)> = harness.ctx.viewport(|viewport| {
            viewport
                .prev_pass
                .widgets
                .layers()
                .flat_map(|(layer, widgets)| {
                    widgets
                        .iter()
                        .filter(|widget| {
                            widget.sense.interactive() && widget.interact_rect.is_positive()
                        })
                        .map(move |widget| (*layer, widget.interact_rect))
                })
                .collect()
        });
        let targets: Vec<Target> = widgets
            .into_iter()
            .filter(|(layer, rect)| {
                harness.ctx.layer_id_at(rect.center()).is_none_or(|top| top.order <= layer.order)
            })
            .map(|(layer, rect)| {
                use std::hash::{Hash, Hasher};
                let mut hasher = std::collections::hash_map::DefaultHasher::new();
                layer.hash(&mut hasher);
                Target { rect, layer: hasher.finish() }
            })
            .collect();
        assert!(!texts.is_empty(), "the window drew no text: the reading of its shapes is broken");
        assert!(
            !targets.is_empty(),
            "the window has no widget that takes a click: the reading of its layout is broken"
        );
        Capture { width, height, targets, texts, pixels: image.into_raw() }
    }

    fn flatten<'a>(shape: &'a Shape, clip: Rect, out: &mut Vec<(&'a Shape, Rect)>) {
        match shape {
            Shape::Vec(shapes) => shapes.iter().for_each(|shape| flatten(shape, clip, out)),
            other => out.push((other, clip)),
        }
    }

    /// Whether `shape` paints an opaque fill over all of `rect`
    fn covers(shape: &Shape, rect: Rect) -> bool {
        match shape {
            Shape::Rect(fill) => fill.fill.a() == 255 && fill.rect.contains_rect(rect),
            _ => false,
        }
    }

    fn text_run(shape: &Shape, clip: Rect) -> Option<TextRun> {
        match shape {
            Shape::Text(text) => {
                let galley = &text.galley;
                let first = galley.job.sections.first();
                let section_color = first.map(|s| s.format.color).unwrap_or(Color32::PLACEHOLDER);
                let color =
                    text.override_text_color.unwrap_or(if section_color == Color32::PLACEHOLDER {
                        text.fallback_color
                    } else {
                        section_color
                    });
                let color = color.gamma_multiply(text.opacity_factor);
                let size = first.map_or(0.0, |s| s.format.font_id.size);
                let mut rect = galley.mesh_bounds.translate(text.pos.to_vec2());
                if text.angle != 0.0 {
                    // The corners turned about `pos`, then boxed
                    let (sin, cos) = text.angle.sin_cos();
                    let turn = |p: nih_plug_egui::egui::Pos2| {
                        let d = p - text.pos;
                        pos2(text.pos.x + d.x * cos - d.y * sin, text.pos.y + d.x * sin + d.y * cos)
                    };
                    rect = Rect::from_points(&[
                        turn(rect.left_top()),
                        turn(rect.right_top()),
                        turn(rect.left_bottom()),
                        turn(rect.right_bottom()),
                    ]);
                }
                if galley.job.text.trim().is_empty() || !rect.is_finite() {
                    return None;
                }
                Some(TextRun {
                    text: galley.job.text.clone(),
                    rect,
                    clip,
                    color,
                    size,
                    elided: galley.elided,
                    covered: false,
                })
            }
            _ => None,
        }
    }

    /// One line of an audit report: `AUDIT <plugin> <state> <width>x<height> overlaps=.. clipped=.. faint=.. small=..`.
    /// `tracks/look/score.py` reads these lines, so the shape is part of the scorecard
    pub fn report(plugin: &str, state: &str, harness: &mut Harness) -> Counts {
        let capture = capture(harness);
        let counts = capture.counts();
        let verbose = std::env::var_os("AUDIT_VERBOSE").is_some();
        let marked = std::env::var_os("AUDIT_OUT").map(std::path::PathBuf::from);
        if verbose || marked.is_some() {
            let faults = capture.faults();
            assert_eq!(
                faults.len(),
                counts.overlaps + counts.clipped + counts.faint + counts.small,
                "the list of faults and the counts disagree"
            );
            if verbose {
                for fault in &faults {
                    println!(
                        "FAULT {plugin} {state} {} {:?}: {}",
                        fault.kind, fault.rect, fault.what
                    );
                }
            }
            if let Some(dir) = marked {
                super::mark(&capture, &faults, &dir.join(format!("{plugin}-{state}.png")));
            }
        }
        println!(
            "AUDIT {plugin} {state} {}x{} overlaps={} clipped={} faint={} small={}",
            capture.width,
            capture.height,
            counts.overlaps,
            counts.clipped,
            counts.faint,
            counts.small
        );
        counts
    }
}

/// Writes the picture with a coloured box round each fault: red overlap, yellow clipped, magenta faint, cyan small
#[cfg(target_os = "linux")]
fn mark(capture: &Capture, faults: &[Fault], path: &std::path::Path) {
    let mut pixels = capture.pixels.clone();
    let (width, height) = (capture.width as i32, capture.height as i32);
    for fault in faults {
        let color = match fault.kind {
            "overlap" => [255, 0, 0, 255],
            "clipped" => [255, 220, 0, 255],
            "faint" => [255, 0, 255, 255],
            _ => [0, 220, 255, 255],
        };
        let r = fault.rect.expand(1.5);
        let (x0, x1) = (r.min.x.floor() as i32, r.max.x.ceil() as i32);
        let (y0, y1) = (r.min.y.floor() as i32, r.max.y.ceil() as i32);
        let mut put = |x: i32, y: i32| {
            if (0..width).contains(&x) && (0..height).contains(&y) {
                let at = ((y * width + x) * 4) as usize;
                pixels[at..at + 4].copy_from_slice(&color);
            }
        };
        for x in x0..=x1 {
            put(x, y0);
            put(x, y1);
        }
        for y in y0..=y1 {
            put(x0, y);
            put(x1, y);
        }
    }
    let file = std::fs::File::create(path).expect("the marked picture could not be created");
    let mut encoder =
        png::Encoder::new(std::io::BufWriter::new(file), capture.width, capture.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .and_then(|mut writer| writer.write_image_data(&pixels))
        .expect("the marked picture could not be written");
}

#[cfg(test)]
mod tests {
    use super::*;
    use nih_plug_egui::egui::{pos2, vec2};

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(pos2(x, y), vec2(w, h))
    }

    fn target(x: f32, y: f32, w: f32, h: f32) -> Target {
        Target { rect: rect(x, y, w, h), layer: 0 }
    }

    fn run(text: &str, at: Rect, clip: Rect, color: Color32, size: f32) -> TextRun {
        TextRun { text: text.into(), rect: at, clip, color, size, elided: false, covered: false }
    }

    /// A picture of one flat colour
    fn flat(width: u32, height: u32, color: [u8; 3]) -> Capture {
        let pixels =
            (0..width * height).flat_map(|_| [color[0], color[1], color[2], 255]).collect();
        Capture { width, height, pixels, ..Default::default() }
    }

    #[test]
    fn test_crossing_targets_are_counted_and_nested_or_apart_ones_are_not() {
        let targets = [
            target(0.0, 0.0, 40.0, 40.0),
            target(30.0, 30.0, 40.0, 40.0), // crosses the first: 1
            target(100.0, 0.0, 40.0, 40.0),
            target(105.0, 5.0, 10.0, 10.0), // inside the third: layered on purpose
            target(200.0, 0.0, 40.0, 40.0),
            target(240.0, 0.0, 40.0, 40.0), // touches the fifth: no area
            target(0.0, 100.0, 40.0, 40.0),
            target(39.0, 100.0, 40.0, 40.0), // a 1 by 40 sliver: 40 square points, counted
            target(0.0, 200.0, 40.0, 40.0),
            target(39.0, 239.0, 40.0, 40.0), // a 1 by 1 corner: under the area, not counted
        ];
        assert_eq!(overlapping_targets(&targets), 2);
    }

    #[test]
    fn test_small_targets_are_those_with_a_side_under_24() {
        let targets = [
            target(0.0, 0.0, 24.0, 24.0),  // exactly enough
            target(0.0, 0.0, 23.9, 40.0),  // too narrow
            target(0.0, 0.0, 40.0, 10.0),  // too flat
            target(0.0, 0.0, 16.0, 16.0),  // both
            target(0.0, 0.0, 100.0, 30.0), // fine
        ];
        assert_eq!(small_targets(&targets), 3);
    }

    #[test]
    fn test_text_past_its_clip_or_shortened_is_clipped() {
        let clip = rect(0.0, 0.0, 100.0, 20.0);
        let white = Color32::WHITE;
        let mut shortened = run("a", rect(10.0, 2.0, 30.0, 10.0), clip, white, 12.0);
        shortened.elided = true;
        let texts = [
            run("inside", rect(10.0, 2.0, 30.0, 10.0), clip, white, 12.0),
            run("edge", rect(0.0, 2.0, 100.0, 10.0), clip, white, 12.0), // on the edge: antialiasing only
            run("cut right", rect(80.0, 2.0, 30.0, 10.0), clip, white, 12.0),
            run("cut below", rect(10.0, 15.0, 30.0, 10.0), clip, white, 12.0),
            shortened,
            run("hidden", rect(80.0, 2.0, 30.0, 10.0), clip, Color32::TRANSPARENT, 12.0),
            run("  ", rect(80.0, 2.0, 30.0, 10.0), clip, white, 12.0),
        ];
        assert_eq!(clipped_texts(&texts), 3);
    }

    #[test]
    fn test_the_contrast_ratio_is_the_wcag_one() {
        assert!((contrast_ratio([0.0; 3], [255.0; 3]) - 21.0).abs() < 1e-3);
        assert!((contrast_ratio([119.0; 3], [255.0; 3]) - 4.48).abs() < 0.02); // #777 on white: just under 4.5
        assert!((contrast_ratio([90.0; 3], [90.0; 3]) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn test_faint_text_is_counted_by_its_size_and_its_backdrop() {
        let big = rect(0.0, 0.0, 100.0, 100.0);
        let mut capture = flat(100, 100, [255, 255, 255]);
        let clip = big;
        capture.texts = vec![
            run("fine", rect(5.0, 5.0, 40.0, 10.0), clip, Color32::BLACK, 12.0),
            run("faint small", rect(5.0, 20.0, 40.0, 10.0), clip, Color32::from_gray(150), 12.0), // 2.9:1: fails 4.5
            run("faint large", rect(5.0, 40.0, 40.0, 30.0), clip, Color32::from_gray(150), 30.0), // 2.9:1: fails 3 too
            run("large enough", rect(5.0, 40.0, 40.0, 30.0), clip, Color32::from_gray(110), 30.0), // 5:1
            run("mid small", rect(5.0, 75.0, 40.0, 10.0), clip, Color32::from_gray(110), 12.0), // 5:1, passes
            run("mid", rect(50.0, 75.0, 40.0, 10.0), clip, Color32::from_gray(130), 12.0), // 3.9:1: fails 4.5
            run(
                "off the picture",
                rect(500.0, 500.0, 40.0, 10.0),
                clip,
                Color32::from_gray(250),
                12.0,
            ), // not read
        ];
        assert_eq!(faint_texts(&capture), 3);
    }

    #[test]
    fn test_a_translucent_text_is_mixed_with_what_is_behind_it() {
        let mut capture = flat(50, 50, [255, 255, 255]);
        // Black at 40 % over white is grey 153: 2.85:1
        let color = Color32::from_rgba_unmultiplied(0, 0, 0, 102);
        capture.texts =
            vec![run("t", rect(5.0, 5.0, 20.0, 10.0), rect(0.0, 0.0, 50.0, 50.0), color, 12.0)];
        let ratio = text_contrast(&capture, &capture.texts[0]).unwrap();
        assert!((ratio - 2.85).abs() < 0.05, "{ratio}");
        assert_eq!(faint_texts(&capture), 1);
    }

    #[test]
    fn test_a_light_translucent_text_is_not_dimmed_twice() {
        // `Color32` holds premultiplied channels (egui premultiplies in linear light: white at 50 % is
        // grey 186), so over black it reads 11.1:1; scaling the channels by alpha again would read it
        // at 3.2:1
        let mut capture = flat(50, 50, [0, 0, 0]);
        let color = Color32::from_rgba_unmultiplied(255, 255, 255, 128);
        capture.texts =
            vec![run("t", rect(5.0, 5.0, 20.0, 10.0), rect(0.0, 0.0, 50.0, 50.0), color, 12.0)];
        let ratio = text_contrast(&capture, &capture.texts[0]).unwrap();
        assert!((ratio - 11.06).abs() < 0.1, "{ratio}");
        assert_eq!(faint_texts(&capture), 0);
    }

    #[test]
    fn test_heavy_text_is_not_taken_for_its_own_backdrop_and_a_shadow_is_not_read() {
        // A white ground with a black block that fills most of the text's box, as heavy lettering does
        let mut capture = flat(60, 40, [255, 255, 255]);
        for y in 10..30 {
            for x in 10..50 {
                let at = ((y * 60 + x) * 4) as usize;
                capture.pixels[at..at + 3].copy_from_slice(&[0, 0, 0]);
            }
        }
        let at = rect(10.0, 10.0, 40.0, 20.0);
        let clip = rect(0.0, 0.0, 60.0, 40.0);
        capture.texts = vec![run("T", at, clip, Color32::BLACK, 30.0)];
        assert_eq!(faint_texts(&capture), 0, "black on white, though the box is mostly black");
        // The same string set 2 points off and drawn first is a shadow, even in a colour that fails
        capture
            .texts
            .insert(0, run("T", at.translate(vec2(2.0, 2.0)), clip, Color32::from_gray(250), 30.0));
        assert_eq!(faint_texts(&capture), 0);
        // But the same string far away is a second text, and read
        capture
            .texts
            .insert(0, run("T", rect(10.0, 0.0, 40.0, 8.0), clip, Color32::from_gray(250), 30.0));
        assert_eq!(faint_texts(&capture), 1);
    }

    #[test]
    fn test_the_list_of_faults_agrees_with_the_counts() {
        let mut capture = flat(100, 100, [255, 255, 255]);
        let clip = rect(0.0, 0.0, 100.0, 100.0);
        capture.targets = vec![target(0.0, 0.0, 30.0, 30.0), target(20.0, 20.0, 30.0, 10.0)];
        capture.texts = vec![
            run("faint", rect(60.0, 60.0, 20.0, 10.0), clip, Color32::from_gray(200), 12.0),
            run("out", rect(95.0, 60.0, 20.0, 10.0), clip, Color32::BLACK, 12.0),
        ];
        let counts = capture.counts();
        assert_eq!(counts, Counts { overlaps: 1, clipped: 1, faint: 1, small: 1 });
        assert_eq!(capture.faults().len(), 4);
    }
}

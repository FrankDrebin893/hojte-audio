//! The update line: one quiet strip of label tape that says a newer version is out.
//!
//! "0.4.0 IS OUT", a DOWNLOAD that opens the download page in the browser, an OFF that turns the
//! check off for good and a cross that closes the line for that version. It is a line of tape
//! like the value read-outs and the amp's displays, no new surface, never a pop-up and never in
//! the way of a control: each editor gives it a place of its own. Nothing is drawn when the
//! check has nothing to say (nothing newer, off, or closed for that version), so an editor
//! that has no update looks as it did. The check itself is `crate::update`.

use nih_plug_egui::egui::{
    vec2, Align2, Color32, CursorIcon, Id, Painter, Pos2, Rect, Sense, Stroke, Ui,
};

use super::hardware::paint_tape;
use super::theme::{layout, mono, TAPE_TEXT};
use crate::update::{open_url, UpdateCheck};

/// The height of the tape
pub const UPDATE_LINE_HEIGHT: f32 = 20.0;
const TEXT_SIZE: f32 = 10.0;
const PAD_X: f32 = 9.0;
const GAP: f32 = 9.0;
const CROSS: f32 = 3.5;
/// How much of `TAPE_TEXT` the parts that are not hovered keep, so the hovered part stays the
/// brightest. It is the lowest step at which the look scorecard's audit reads the print at 4.5:1
/// on the tape (WCAG's body text); the audit multiplies the premultiplied channels by alpha a
/// second time, so it reads every translucent print fainter than it is drawn (a scorecard
/// question, not settled here). As egui draws it, 0.72 reads at about 8.7:1, above WCAG's
/// enhanced 7:1, where the old 0.62 read at about 6.7:1
const DIM: f32 = 0.72;
/// How far a part's hit rectangle reaches past what is drawn: half the gap to each side, and up
/// and down
const REACH: f32 = GAP / 2.0;
const REACH_Y: f32 = 3.0;
/// The least width of a hit rectangle, WCAG 2.2's 24 points (2.5.8, as the audit counts it)
const MIN_HIT: f32 = 24.0;

/// What the line is made of, from the left
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Message,
    Download,
    Off,
    Close,
}

const PARTS: [Part; 4] = [Part::Message, Part::Download, Part::Off, Part::Close];

/// Where each part of the line stands when it is centred on `center`, and the tape under them
/// all, for a message of `text_widths` (the message, DOWNLOAD and OFF; the cross has a width of
/// its own). Pure geometry, so a test can hold the parts apart and the tape around them
pub fn parts(center: Pos2, text_widths: [f32; 3]) -> (Rect, [(Part, Rect); 4]) {
    let widths = [text_widths[0], text_widths[1], text_widths[2], CROSS * 2.0];
    let total = widths.iter().sum::<f32>() + GAP * 3.0;
    let mut x = center.x - total / 2.0;
    let mut out = [(Part::Message, Rect::NOTHING); 4];
    for (i, part) in PARTS.into_iter().enumerate() {
        let top_left = Pos2::new(x, center.y - UPDATE_LINE_HEIGHT / 2.0);
        out[i] = (part, Rect::from_min_size(top_left, vec2(widths[i], UPDATE_LINE_HEIGHT)));
        x += widths[i] + GAP;
    }
    let tape = Rect::from_center_size(center, vec2(total + 2.0 * PAD_X, UPDATE_LINE_HEIGHT));
    (tape, out)
}

/// The rectangle that takes a click on `part`, drawn at `rect`. The cross is narrow, so its
/// rectangle grows to the right, onto the tape's end and past it, until it is as wide as a
/// finger (`MIN_HIT`); its left edge stays where OFF's ends, so they never overlap
pub fn hit(part: Part, rect: Rect) -> Rect {
    let mut hit = rect.expand2(vec2(REACH, REACH_Y));
    if part == Part::Close {
        hit.max.x = hit.max.x.max(hit.min.x + MIN_HIT);
    }
    hit
}

fn tone(hot: bool) -> Color32 {
    if hot {
        TAPE_TEXT
    } else {
        TAPE_TEXT.gamma_multiply(DIM)
    }
}

/// Draws the line centred on `center` if `check` has a notice, and acts on a click on it.
/// Returns the tape's rectangle when it was drawn
pub fn update_line(ui: &Ui, center: Pos2, check: &UpdateCheck) -> Option<Rect> {
    let notice = check.notice()?;
    let painter = ui.painter();
    let message = format!("{} IS OUT", notice.latest);
    let galleys = [message.as_str(), "DOWNLOAD", "OFF"]
        .map(|text| layout(painter, text, mono(TEXT_SIZE), TAPE_TEXT, 0.04));
    let (tape, spots) = parts(center, galleys.clone().map(|g| g.size().x));
    paint_tape(painter, tape);
    let mut galleys = galleys.into_iter();
    for (part, rect) in spots {
        let response = (part != Part::Message).then(|| {
            ui.interact(hit(part, rect), Id::new(("update-line", part as u8)), Sense::click())
        });
        let hot = response.as_ref().is_some_and(|r| r.hovered());
        if hot {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if part == Part::Close {
            cross(painter, rect.center(), tone(hot));
        } else {
            let galley = galleys.next().expect("one text for each part");
            let color = if part == Part::Message { tone(false) } else { tone(hot) };
            let at = Align2::LEFT_CENTER.anchor_size(rect.left_center(), galley.size()).min;
            painter.galley_with_override_text_color(at, galley.clone(), color);
            // DOWNLOAD is the link: underlined
            if part == Part::Download {
                let y = rect.center().y + galley.size().y / 2.0 - 1.0;
                painter.line_segment(
                    [Pos2::new(rect.left(), y), Pos2::new(rect.right() - 1.0, y)],
                    Stroke::new(1.0_f32, color),
                );
            }
        }
        if response.is_some_and(|r| r.clicked()) {
            match part {
                Part::Download => open_url(notice.url),
                Part::Off => check.turn_off(),
                Part::Close => check.dismiss(),
                Part::Message => {}
            }
            ui.ctx().request_repaint();
        }
    }
    Some(tape)
}

fn cross(painter: &Painter, center: Pos2, color: Color32) {
    let stroke = Stroke::new(1.4_f32, color);
    painter.line_segment([center + vec2(-CROSS, -CROSS), center + vec2(CROSS, CROSS)], stroke);
    painter.line_segment([center + vec2(-CROSS, CROSS), center + vec2(CROSS, -CROSS)], stroke);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_parts_are_in_order_apart_and_on_the_tape() {
        let (tape, spots) = parts(Pos2::new(200.0, 40.0), [80.0, 52.0, 20.0]);
        assert_eq!(tape.center(), Pos2::new(200.0, 40.0));
        for pair in spots.windows(2) {
            assert!(pair[0].1.right() + GAP - 0.01 <= pair[1].1.left());
        }
        for (_, rect) in spots {
            assert!(tape.contains_rect(rect));
        }
    }

    #[test]
    fn every_hit_rectangle_is_big_enough_to_hit_and_none_overlaps() {
        let (_, spots) = parts(Pos2::new(200.0, 40.0), [80.0, 52.0, 20.0]);
        let hits: Vec<Rect> = spots[1..].iter().map(|&(part, rect)| hit(part, rect)).collect();
        for rect in &hits {
            assert!(rect.width() >= MIN_HIT, "{rect:?}");
            assert!(rect.height() >= MIN_HIT, "{rect:?}");
        }
        for pair in hits.windows(2) {
            assert!(pair[0].intersect(pair[1]).area() <= 0.0, "{pair:?}");
        }
        // The cross's rectangle keeps its left edge: it grew to the right only
        let close = spots[3].1;
        assert_eq!(hits[2].left(), close.left() - REACH);
    }

    #[test]
    fn the_dim_text_reads_on_the_tape_and_the_hovered_is_brighter() {
        use super::super::theme::TAPE;
        // WCAG's contrast ratio of two sRGB colours
        let luminance = |c: [f32; 3]| {
            let lin = |v: f32| {
                let v = v / 255.0;
                if v <= 0.04045 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2])
        };
        let contrast_ratio = |a: [f32; 3], b: [f32; 3]| {
            let (a, b) = (luminance(a), luminance(b));
            (a.max(b) + 0.05) / (a.min(b) + 0.05)
        };
        let back = [TAPE.r(), TAPE.g(), TAPE.b()].map(f32::from);
        // As egui draws a translucent print: `Color32` is premultiplied, so its channels already
        // carry the alpha and only the ground is scaled, by what the print lets through
        let drawn = |c: Color32| {
            let a = c.a() as f32 / 255.0;
            let rgb = [c.r(), c.g(), c.b()].map(f32::from);
            [0, 1, 2].map(|i| rgb[i] + back[i] * (1.0 - a))
        };
        let (dim, hot) =
            (contrast_ratio(drawn(tone(false)), back), contrast_ratio(drawn(tone(true)), back));
        // WCAG's enhanced contrast (1.4.6), which the old 0.62 missed at about 6.7:1
        assert!(dim >= 7.0, "{dim}");
        assert!(hot > dim);
    }
}

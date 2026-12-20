use nih_plug_egui::egui::epaint::{CubicBezierShape, TextShape};
use nih_plug_egui::egui::{
    self, vec2, Align2, Color32, Context, CursorIcon, Id, Painter, Pos2, Rect, Response, Sense,
    Shape, Stroke, StrokeKind, Ui, Vec2,
};

use super::art::{self, Motif};
use super::hardware;
use super::raster;
use super::support::support;
use super::theme::*;
use super::widgets::badge;

/// Gap between the window edge and an enclosure, and between two enclosures of a rig
pub const BENCH_MARGIN: f32 = 10.0;
const CORNER_RADIUS: f32 = 24.0;
// Distance from the enclosure edge to the printing
const PRINT_INSET: f32 = 30.0;
// From the face's lower edge to the bottom of the model number and the logo
const PRINT_BOTTOM: f32 = 24.0;
// The size of the logo on a pedal's face (`badge`'s `size`)
const PRINT_LOGO_SIZE: f32 = 20.0;
// The gap between the logo and the ♥ SUPPORT over it (on a pedal) or under it (on a slim strip)
const SUPPORT_OVER_LOGO: f32 = 6.0;
const SUPPORT_UNDER_LOGO: f32 = 5.0;
const SUPPORT_UNDER_SLIM_LOGO: f32 = 6.0;
const SUPPORT_SCREW_GAP: f32 = 4.0;
/// Where the model number's left edge is, from the window's left edge: what a caption above it lines up with
pub const MODEL_LEFT: f32 = BENCH_MARGIN + PRINT_INSET;
// The darker lower edge of the box that shows below the top face
const EDGE_HEIGHT: f32 = 5.0;
const SCREW_INSET: f32 = 17.0;

const BAND_HEIGHT: f32 = 46.0;
const BAND_ANGLE_DEG: f32 = -4.0;
/// How much of a `strip`'s middle is left to the rig's own controls: the rest are its wings
pub const STRIP_BAND_WIDTH: f32 = 500.0;

// Mini pedals are small boxes: tighter corners, smaller screws
const MINI_CORNER_RADIUS: f32 = 14.0;
const MINI_SCREW_INSET: f32 = 13.0;
const MINI_SCREW_SCALE: f32 = 0.75;
// Centre of the title, from the top of the mini pedal
const MINI_TITLE_Y: f32 = 30.0;
const MINI_TITLE_SIZE: f32 = 24.0;
// The part of a mini pedal's top face that it is moved by: its title, between the screws
const GRIP_TOP: f32 = 12.0;
/// One point short of the 48 it was, so that the grip ends where the upper knob's hit square
/// begins (the title is drawn 18 to 42 down the face, and the knob's square starts 47 down):
/// the two no longer share a point's width
const GRIP_BOTTOM: f32 = 47.0;
const GRIP_INSET: f32 = 6.0;

/// On a mini pedal with two knobs one above the other, from the centre of its top edge: the
/// LED, the two knobs and the switch. The knobs stand on a diagonal, the upper one right and
/// the lower one left, as far from the middle as the pair of a pedal beside them. The heights
/// are those of a mini pedal with three knobs, so a row of both lines up. The LED has the
/// place of the upper left knob
pub const SLIM_LED: Vec2 = vec2(-45.0, 71.0);
pub const SLIM_KNOBS: [Vec2; 2] = [vec2(45.0, 71.0), vec2(-45.0, 172.0)];
pub const SLIM_KNOB_RADIUS: f32 = 17.0;
pub const SLIM_SWITCH: Vec2 = vec2(0.0, 273.0);

// The signal between the pieces of a rig: patch cables and couplers
const CABLE_INSET: f32 = 12.0;
const CABLE_WIDTH: f32 = 5.0;
/// Height of the plugs in the sides of a rig's pedals, from the top of the pedals
pub const PLUG_Y: f32 = 169.0;
// The jack a patch cable is plugged into on the face of an enclosure
const JACK_RADIUS: f32 = 8.0;
// How far a pedal that is held is above the bench
const LIFT: f32 = 4.0;

/// Drawing printed at both ends of the name band
#[derive(Clone, Copy, PartialEq)]
pub enum Ornament {
    /// Chevrons pointing up on the left and down on the right
    Arrows,
    /// Drum head seen from above
    Rings,
    /// Lightning bolts, mirrored
    Bolts,
    /// The four strings of a bass, thick to thin
    Strings,
    /// Three slow waves
    Waves,
    /// A large and a small four-pointed glint, mirrored
    Glints,
}

/// What makes one plugin's pedal differ from the next
pub struct PedalStyle {
    /// Printed on the name band
    pub name: &'static str,
    /// Model number printed in the lower left corner
    pub model: &'static str,
    pub paint: Color32,
    pub ornament: Ornament,
    /// Captions of the jacks, top left and top right
    pub jacks: [&'static str; 2],
    /// Vertical centre of the name band: from the top of the window for `pedal`,
    /// from the top of its rectangle for `strip`
    pub band_y: f32,
    /// Picture printed on the top face under everything else: one of `artwork`'s, or `None`
    pub art: Option<&'static [u8]>,
    /// Where the ♥ SUPPORT is printed by the logo of a pedal (a slim strip prints it under its logo)
    pub support: SupportAt,
}

/// Where a pedal prints its ♥ SUPPORT, on the logo's right edge
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum SupportAt {
    /// Over the logo: where it stands unless a control is in the way
    OverLogo,
    /// Under the logo, in the corner below it: for a face with a control close over the logo
    UnderLogo,
}

/// What makes one mini pedal of a rig differ from the next
#[derive(Clone, Copy)]
pub struct MiniStyle {
    /// Printed at the top, in capitals
    pub title: &'static str,
    pub paint: Color32,
    /// Painted under the controls, in darker tones of the paint and a little cream
    pub motif: Motif,
    /// Optional pre-rendered photorealistic blank stompbox enclosure PNG sprite
    pub artwork: Option<&'static [u8]>,
}

/// Draw the pedal and run `add_controls` on top of it.
///
/// The closure gets the window's top left corner. Controls are placed relative to it.
pub fn pedal(ctx: &Context, style: &PedalStyle, add_controls: impl FnOnce(&mut Ui, Pos2)) {
    rig(ctx, |ui, origin| {
        let window = ui.max_rect();
        let painter = ui.painter();
        let top = enclosure(painter, window.shrink(BENCH_MARGIN), style.paint);
        art_under_print(painter, top, style);
        let band = Band { left: top.left(), right: top.right(), angle_deg: BAND_ANGLE_DEG };
        let band_y = window.top() + style.band_y;
        print(painter, top, Some((band_y, band)), Flow::RightToLeft, style);
        let (at, anchor) = support_at(top, style.support);
        support(ui, at, anchor, SILK);
        add_controls(ui, origin);
    });
}

/// The layer a [`rig`] draws on. Setting a transform on this layer scales the rig while
/// leaving [`egui::LayerId::background`] (where `nih_plug_egui`'s `ResizableWindow` places
/// its corner handle) in window coordinates.
pub fn rig_layer() -> egui::LayerId {
    egui::LayerId::new(egui::Order::Background, egui::Id::new("rig"))
}

/// The bare bench, for a window that holds several enclosures: a `strip` and `mini_pedal`s.
///
/// The closure gets the window's top left corner. Enclosures and controls are placed relative to it.
pub fn rig(ctx: &Context, add_contents: impl FnOnce(&mut Ui, Pos2)) {
    let layer = rig_layer();
    ctx.memory_mut(|mem| mem.areas_mut().set_sublayer(egui::LayerId::background(), layer));
    egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| {
        let rect = ctx
            .layer_transform_from_global(layer)
            .map_or_else(|| ctx.screen_rect(), |from_global| from_global * ctx.screen_rect());
        let mut ui =
            ui.new_child(egui::UiBuilder::new().id_salt("rig").layer_id(layer).max_rect(rect));
        ui.set_clip_rect(rect);
        ui.painter().rect_filled(rect, 0.0, BENCH);
        add_contents(&mut ui, rect.min);
    });
}

fn art_under_print(painter: &Painter, top: Rect, style: &PedalStyle) {
    if let Some(art) = style.art {
        // The screws are on top of it: they are drawn with the box, so draw the art first
        super::artwork::paint_art(painter, top, CORNER_RADIUS, art);
        screws(painter, top, SCREW_INSET, 1.0);
    }
}

/// The strip across the top of a rig: a shallow enclosure filling `rect` with the jack
/// captions, model number, logo and art of a pedal. It has no name band: the middle of it is
/// left to the rig's own controls, with a wing at each end, `STRIP_BAND_WIDTH` apart. The
/// signal runs from left to right on it: the input's caption is the left one. Returns the
/// top face.
pub fn strip(ui: &Ui, rect: Rect, style: &PedalStyle) -> Rect {
    let painter = ui.painter();
    let top = enclosure(painter, rect, style.paint);
    art_under_print(painter, top, style);
    print(painter, top, None, Flow::LeftToRight, style);
    top
}

/// The height of a `slim_strip`'s rectangle: its face and the lower edge of the box
pub const SLIM_STRIP_HEIGHT: f32 = 82.0;
const SLIM_RADIUS: f32 = 16.0;
/// How far the jacks of a `slim_strip` stand in from the left and the right edge of its face, and
/// down from its top
pub const SLIM_JACK_X: f32 = 54.0;
pub const SLIM_JACK_Y: f32 = 30.0;
/// Where the caption of a jack of a `slim_strip` is, down from the jack
const SLIM_JACK_CAPTION_DY: f32 = 24.0;
const SLIM_LOGO_SIZE: f32 = 28.0;
const SLIM_LOGO_WIDTH: f32 = SLIM_LOGO_SIZE * super::widgets::BADGE_WIDTH;
const SLIM_MODEL_WIDTH: f32 = 56.0;
const SLIM_MODEL_GAP: f32 = 14.0;
/// The gap between the logo of a `slim_strip` and the jack at the right end, and the model
/// number's room left of the logo
const SLIM_LOGO_GAP: f32 = 58.0;

/// How far the print of a `slim_strip` reaches in from the right edge of its face: the right
/// jack, the logo and the model number, as `slim_print` places them. The controls end before it
pub const SLIM_PRINT_REACH: f32 =
    SLIM_JACK_X + SLIM_LOGO_GAP + SLIM_LOGO_WIDTH + SLIM_MODEL_GAP + SLIM_MODEL_WIDTH;

/// What a `slim_strip` prints and where, from the top left corner of its face: the two jacks,
/// the model number and the logo. The controls of the strip go in between
pub struct SlimPrint {
    /// The middle of each jack, left and right
    pub jacks: [Pos2; 2],
    /// The room the logo takes
    pub logo: Rect,
    /// The room the model number takes, left of the logo
    pub model: Rect,
    /// The room each jack's caption takes
    pub captions: [Rect; 2],
}

/// Where a `slim_strip` over `face`, its top face, prints what it prints
pub fn slim_print(face: Rect, style: &PedalStyle) -> SlimPrint {
    let jacks = [
        Pos2::new(face.left() + SLIM_JACK_X, face.top() + SLIM_JACK_Y),
        Pos2::new(face.right() - SLIM_JACK_X, face.top() + SLIM_JACK_Y),
    ];
    // The widest of the captions at the size they are printed, give or take a letter
    let caption = |at: Pos2, text: &str| {
        Rect::from_center_size(
            at + vec2(0.0, SLIM_JACK_CAPTION_DY),
            vec2(text.chars().count() as f32 * 8.6, 15.0),
        )
    };
    // The logo is as high as the badge makes it, on the strip's middle line
    let height = SLIM_LOGO_SIZE * 1.4;
    let width = SLIM_LOGO_WIDTH;
    let right = jacks[1].x - SLIM_LOGO_GAP;
    let middle = face.center().y;
    let logo = Rect::from_min_max(
        Pos2::new(right - width, middle - height / 2.0),
        Pos2::new(right, middle + height / 2.0),
    );
    let model = Rect::from_min_max(
        Pos2::new(logo.left() - SLIM_MODEL_GAP - SLIM_MODEL_WIDTH, middle - 14.0),
        Pos2::new(logo.left() - SLIM_MODEL_GAP, middle + 14.0),
    );
    SlimPrint {
        jacks,
        logo,
        model,
        captions: [caption(jacks[0], style.jacks[0]), caption(jacks[1], style.jacks[1])],
    }
}

/// The strip across the top of a rig when its controls are few: the same enclosure as `strip`,
/// shallow (`SLIM_STRIP_HEIGHT`), with no screws and no name band. The jacks are sockets with
/// their captions under them, left and right (the signal runs left to right), the model number
/// and the logo stand by the right one; the middle is the rig's own. Returns the top face.
pub fn slim_strip(ui: &Ui, rect: Rect, style: &PedalStyle) -> Rect {
    let painter = ui.painter();
    let is_amp = style.art == Some(super::artwork::AMP);
    let top = Rect::from_min_max(rect.min, rect.max - vec2(0.0, EDGE_HEIGHT));
    if is_amp {
        // The strip runs to the window's edges like the board at the bottom: the sprite's rack
        // ears are painted past them, where the window clips them off
        const EARS: f32 = 44.0;
        super::artwork::paint_sprite(
            painter,
            rect.expand2(vec2(EARS, 0.0)),
            super::artwork::RACK_STRIP,
        );
    } else {
        // One picture whatever the width (`raster::paint_box_wide`): a window that is dragged
        // wider or narrower never has a new one made
        raster::paint_box_wide(painter, rect, SLIM_RADIUS, EDGE_HEIGHT, style.paint);
        if let Some(art) = style.art {
            super::artwork::paint_art_wide(painter, top, SLIM_RADIUS, art);
        }
    }
    let print = slim_print(if is_amp { rect } else { top }, style);
    if !is_amp {
        for (at, text) in print.jacks.into_iter().zip(style.jacks) {
            jack_socket(painter, at);
            spaced_text(
                painter,
                at + vec2(0.0, SLIM_JACK_CAPTION_DY),
                Align2::CENTER_CENTER,
                &text.to_uppercase(),
                display(13.0),
                SILK,
                0.16,
            );
        }
    }
    let model_ink = if is_amp { Color32::from_rgb(242, 233, 218) } else { SILK };
    // The amp has no right-end jack, so tuck the brand + ♥ SUPPORT lockup toward the right edge
    // and vertically centre the combined stack (badge + gap + support) in the strip
    let (logo, model, support_gap) = if is_amp {
        const AMP_LOGO_RIGHT_INSET: f32 = 48.0;
        const AMP_MODEL_GAP: f32 = 42.0;
        const AMP_SUPPORT_GAP: f32 = 5.0;
        const SUPPORT_TEXT_H: f32 = 14.4;
        let lockup_h = print.logo.height() + AMP_SUPPORT_GAP + SUPPORT_TEXT_H;
        let logo_top = rect.center().y - lockup_h * 0.5;
        let logo_right = rect.right() - AMP_LOGO_RIGHT_INSET;
        let logo = Rect::from_min_max(
            Pos2::new(logo_right - print.logo.width(), logo_top),
            Pos2::new(logo_right, logo_top + print.logo.height()),
        );
        let model = Rect::from_min_max(
            Pos2::new(logo.left() - AMP_MODEL_GAP - SLIM_MODEL_WIDTH, rect.center().y - 14.0),
            Pos2::new(logo.left() - AMP_MODEL_GAP, rect.center().y + 14.0),
        );
        (logo, model, AMP_SUPPORT_GAP)
    } else {
        (print.logo, print.model, SUPPORT_UNDER_SLIM_LOGO)
    };
    badge(painter, logo.right_bottom(), SLIM_LOGO_SIZE);
    // ♥ SUPPORT under the logo, where the strip has room for it
    support(ui, logo.center_bottom() + vec2(0.0, support_gap), Align2::CENTER_TOP, model_ink);
    spaced_text(
        painter,
        model.right_top() + vec2(0.0, 8.0),
        Align2::RIGHT_CENTER,
        "MODEL",
        display(13.0),
        model_ink,
        0.16,
    );
    spaced_text(
        painter,
        model.right_bottom() - vec2(0.0, 8.0),
        Align2::RIGHT_CENTER,
        style.model,
        display(17.0),
        model_ink,
        0.16,
    );
    top
}

/// A jack socket on the face of an enclosure: the nut a patch cable's plug goes into
pub fn jack_socket(painter: &Painter, at: Pos2) {
    painter.circle_filled(at, JACK_RADIUS, CHROME_DARK);
    painter.circle_filled(at, JACK_RADIUS - 2.0, CHROME);
    painter.circle_filled(at, JACK_RADIUS - 4.0, CHROME_DARK);
}

/// A module plate on the strip: a recessed panel in dark wine, with a thin lit lip along its
/// lower edge and a shadow under its top, so a group of controls reads as one unit set into the
/// strip. The print on it is cream on near-black, so it reads at a glance. `rect` is the whole
/// plate; the controls stand on it.
pub fn strip_plate(painter: &Painter, rect: Rect) {
    const RADIUS: f32 = 7.0;
    // The bevel it is set into: a dark line round it and a lit one under it
    painter.rect_filled(
        rect.expand(2.0).translate(vec2(0.0, 1.0)),
        RADIUS + 2.0,
        Color32::from_white_alpha(34),
    );
    painter.rect_filled(rect.expand(2.0), RADIUS + 2.0, Color32::from_black_alpha(150));
    painter.rect_filled(rect, RADIUS, Color32::from_rgb(36, 9, 12));
    // Light from above: a wash that fades from the top edge down, inside the rounded corners
    let inner = rect.shrink2(vec2(RADIUS * 0.5, 1.0));
    let mut mesh = egui::Mesh::default();
    let (lit, dark) = (Color32::from_rgba_unmultiplied(255, 120, 110, 16), Color32::TRANSPARENT);
    for (pos, color) in [
        (inner.left_top(), lit),
        (inner.right_top(), lit),
        (Pos2::new(inner.right(), inner.top() + inner.height() * 0.6), dark),
        (Pos2::new(inner.left(), inner.top() + inner.height() * 0.6), dark),
    ] {
        mesh.colored_vertex(pos, color);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(mesh));
    painter.rect_stroke(
        rect,
        RADIUS,
        Stroke::new(1.0_f32, Color32::from_black_alpha(200)),
        StrokeKind::Inside,
    );
}

/// Small pedal of a rig, filling `rect`: an enclosure in its own paint with its art and
/// its title printed at the top. No band, model number or logo: the head carries those.
/// Returns the top face.
pub fn mini_pedal(ui: &Ui, rect: Rect, style: &MiniStyle) -> Rect {
    titled_box(ui.painter(), rect, style)
}

fn titled_box(painter: &Painter, rect: Rect, style: &MiniStyle) -> Rect {
    let top = if let Some(art) = style.artwork {
        super::artwork::paint_sprite(painter, rect, art);
        Rect::from_min_max(rect.min, rect.max - vec2(0.0, EDGE_HEIGHT))
    } else {
        let top = painted_box(painter, rect, style.paint, MINI_CORNER_RADIUS);
        // The print, then the art, go under the screws, the title and the controls
        super::artwork::paint_art(painter, top, MINI_CORNER_RADIUS, super::artwork::MINI);
        art::motif(painter, top, style.paint, style.motif);
        screws(painter, top, MINI_SCREW_INSET, MINI_SCREW_SCALE);
        top
    };
    spaced_text(
        painter,
        Pos2::new(top.center().x, top.top() + MINI_TITLE_Y),
        Align2::CENTER_CENTER,
        &style.title.to_uppercase(),
        display(MINI_TITLE_SIZE),
        SILK,
        0.16,
    );
    top
}

/// The title of a mini pedal as the handle it is moved by. `top` is the pedal's top face.
/// The pointer is an open hand over it and a closed one while it is held. Returns the
/// drag response: the caller moves the pedal.
pub fn title_grip(ui: &mut Ui, top: Rect, id_source: &str) -> Response {
    let grip = Rect::from_min_max(
        Pos2::new(top.left() + GRIP_INSET, top.top() + GRIP_TOP),
        Pos2::new(top.right() - GRIP_INSET, top.top() + GRIP_BOTTOM),
    );
    let response = ui.interact(grip, Id::new(("title_grip", id_source)), Sense::drag());
    if response.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
    } else if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::Grab);
    }
    response
}

/// Where a mini pedal that is held by its title is drawn: `rect` a little higher, with its
/// shadow on what is under it. Call it before drawing the pedal in the rectangle it returns.
pub fn lifted(painter: &Painter, rect: Rect) -> Rect {
    painter.rect_filled(
        rect.translate(vec2(0.0, LIFT)).expand(3.0),
        MINI_CORNER_RADIUS + 3.0,
        SHADOW,
    );
    rect.translate(vec2(0.0, -LIFT))
}

/// A patch cable from a jack on the face of an enclosure to an angled plug in the side of a
/// pedal of a rig. `jack` is the middle of the jack; `side` is where the plug goes into the
/// pedal, on its left edge (`outward` -1) or its right edge (`outward` 1). The plug's
/// housing stands out from the pedal on the bench, and the cable hangs from the jack down
/// to it and goes in at its top.
pub fn patch_cable(painter: &Painter, jack: Pos2, side: Pos2, outward: f32) {
    // The jack: a nut on the face and the plug in it, seen end on
    let ring = Stroke::new(1.0_f32, Color32::from_black_alpha(110));
    painter.circle_filled(jack, JACK_RADIUS, CHROME_DARK);
    painter.circle_filled(jack, JACK_RADIUS - 2.0, CHROME);
    painter.circle_stroke(jack, JACK_RADIUS, ring);

    let x = side.x + outward * CABLE_INSET;
    let housing = Rect::from_center_size(Pos2::new(x, side.y), vec2(13.0, 17.0));
    let into = Pos2::new(x, housing.top());
    // Down from the jack and into the housing from above, sagging with the distance
    let sag = 20.0 + 0.4 * (into.y - jack.y).abs() + 0.2 * (into.x - jack.x).abs();
    let points = [jack, jack + vec2(0.0, sag), into - vec2(0.0, sag), into];
    let shadow = points.map(|point| point + vec2(2.0, 3.0));
    for (points, color) in [(shadow, SHADOW), (points, CABLE)] {
        painter.add(CubicBezierShape::from_points_stroke(
            points,
            false,
            Color32::TRANSPARENT,
            Stroke::new(CABLE_WIDTH, color),
        ));
    }
    painter.circle_filled(jack, JACK_RADIUS - 4.0, CHROME_DARK);
    angled_plug(painter, side.x, housing);
}

/// A coupler between two pedals of a rig that stand side by side: a short chrome plug from
/// the right edge of the one on the left (`left`) to the left edge of the next (`right`), at
/// the height `y` of the plugs in their sides
pub fn coupler(painter: &Painter, left: f32, right: f32, y: f32) {
    let ring = Stroke::new(1.0_f32, Color32::from_black_alpha(110));
    let barrel =
        Rect::from_min_max(Pos2::new(left - 2.0, y - 4.0), Pos2::new(right + 2.0, y + 4.0));
    painter.rect_filled(barrel.translate(vec2(0.0, 2.0)), 1.5, SHADOW);
    painter.rect_filled(barrel, 1.5, CHROME_LIGHT);
    painter.rect_stroke(barrel, 1.5, ring, StrokeKind::Inside);
    // The grip in its middle
    let grip = Rect::from_center_size(barrel.center(), vec2((right - left).max(4.0), 12.0));
    painter.rect_filled(grip, 1.5, CHROME);
    painter.rect_stroke(grip, 1.5, ring, StrokeKind::Inside);
}

/// An angled plug in the side of a pedal at `edge`: its barrel, and the housing the cable
/// leaves upwards
fn angled_plug(painter: &Painter, edge: f32, housing: Rect) {
    let ring = Stroke::new(1.0_f32, Color32::from_black_alpha(110));
    let center = housing.center();
    let barrel = Rect::from_min_max(
        Pos2::new(edge.min(center.x), center.y - 3.5),
        Pos2::new(edge.max(center.x), center.y + 3.5),
    );
    painter.rect_filled(barrel, 0.0, CHROME_LIGHT);
    painter.rect_filled(housing.translate(vec2(0.0, 2.0)), 3.0, SHADOW);
    painter.rect_filled(housing, 3.0, CHROME);
    painter.rect_stroke(housing, 3.0, ring, StrokeKind::Inside);
}

/// Painted box with a screw in each corner, filling `rect`. Returns the top face,
/// which is `rect` without the lower edge of the box.
pub fn enclosure(painter: &Painter, rect: Rect, paint: Color32) -> Rect {
    shell(painter, rect, paint, CORNER_RADIUS, SCREW_INSET, 1.0)
}

fn shell(
    painter: &Painter,
    rect: Rect,
    paint: Color32,
    radius: f32,
    screw_inset: f32,
    screw_scale: f32,
) -> Rect {
    let top = painted_box(painter, rect, paint, radius);
    screws(painter, top, screw_inset, screw_scale);
    top
}

/// The box without its screws. Returns the top face
fn painted_box(painter: &Painter, rect: Rect, paint: Color32, radius: f32) -> Rect {
    raster::paint_box(painter, rect, radius, EDGE_HEIGHT, paint);
    Rect::from_min_max(rect.min, rect.max - vec2(0.0, EDGE_HEIGHT))
}

/// A screw in each corner of the top face `top`
fn screws(painter: &Painter, top: Rect, screw_inset: f32, screw_scale: f32) {
    for (corner, slot_angle) in [
        (top.left_top() + vec2(screw_inset, screw_inset), 35.0_f32),
        (top.right_top() + vec2(-screw_inset, screw_inset), -50.0),
        (top.left_bottom() + vec2(screw_inset, -screw_inset), -50.0),
        (top.right_bottom() + vec2(-screw_inset, -screw_inset), 35.0),
    ] {
        screw(painter, corner, slot_angle.to_radians(), screw_scale);
    }
}

/// Where the name band runs across a top face, from left to right, and how it is tilted
#[derive(Clone, Copy)]
struct Band {
    left: f32,
    right: f32,
    angle_deg: f32,
}

/// Which way the signal goes through an enclosure, as its jack captions say
#[derive(Clone, Copy, PartialEq)]
enum Flow {
    /// In at the right and out at the left, as on a pedal
    RightToLeft,
    /// In at the left and out at the right, as along a rig
    LeftToRight,
}

/// Everything printed on the top face `top`: jack captions, the name band if it has one, model
/// number, logo
fn print(painter: &Painter, top: Rect, band: Option<(f32, Band)>, flow: Flow, style: &PedalStyle) {
    let jack_y = top.top() + 29.0;
    let [left_jack, right_jack] = style.jacks;
    jack_label(
        painter,
        Pos2::new(top.left() + PRINT_INSET, jack_y),
        left_jack,
        Align2::LEFT_CENTER,
        flow,
    );
    jack_label(
        painter,
        Pos2::new(top.right() - PRINT_INSET, jack_y),
        right_jack,
        Align2::RIGHT_CENTER,
        flow,
    );

    if let Some((band_center_y, band)) = band {
        let across = Rect::from_x_y_ranges(band.left..=band.right, top.y_range());
        name_band(painter, across, band_center_y, band.angle_deg, style);
    }

    let print_bottom = top.bottom() - PRINT_BOTTOM;
    spaced_text(
        painter,
        Pos2::new(top.left() + PRINT_INSET, print_bottom),
        Align2::LEFT_BOTTOM,
        style.model,
        display(15.0),
        SILK,
        0.16,
    );
    spaced_text(
        painter,
        Pos2::new(top.left() + PRINT_INSET, print_bottom - 16.0),
        Align2::LEFT_BOTTOM,
        "MODEL",
        display(12.0),
        SILK,
        0.16,
    );
    // 20, not 22: the badge has a letter more, and at 22 it would run into a caption beside it
    badge(painter, Pos2::new(top.right() - PRINT_INSET, print_bottom), PRINT_LOGO_SIZE);
}

/// Where the ♥ SUPPORT is printed on the top face `top`, and how it is anchored there: on the
/// logo's right edge, a little over its plate or under it
fn support_at(top: Rect, at: SupportAt) -> (Pos2, Align2) {
    let right = top.right() - PRINT_INSET;
    let logo_bottom = top.bottom() - PRINT_BOTTOM;
    match at {
        SupportAt::OverLogo => (
            Pos2::new(right, logo_bottom - PRINT_LOGO_SIZE * 1.4 - SUPPORT_OVER_LOGO),
            Align2::RIGHT_BOTTOM,
        ),
        // A little in from the logo's edge: clear of the corner screw
        SupportAt::UnderLogo => (
            Pos2::new(right - SUPPORT_SCREW_GAP, logo_bottom + SUPPORT_UNDER_LOGO),
            Align2::RIGHT_TOP,
        ),
    }
}

/// Jack caption with an arrow for the signal direction, which `flow` says. The arrow sits
/// on the outer side: `anchor` is `LEFT_CENTER` or `RIGHT_CENTER`.
fn jack_label(painter: &Painter, pos: Pos2, text: &str, anchor: Align2, flow: Flow) {
    let arrow_width = 8.0;
    let gap = 6.0;
    let (arrow_x, text_pos) = if anchor == Align2::LEFT_CENTER {
        (pos.x, pos + vec2(arrow_width + gap, 0.0))
    } else {
        (pos.x - arrow_width, pos - vec2(arrow_width + gap, 0.0))
    };
    // Where the tip is, and the back of the arrow with its two corners
    let (tip, back) = match flow {
        Flow::RightToLeft => (arrow_x, arrow_x + arrow_width),
        Flow::LeftToRight => (arrow_x + arrow_width, arrow_x),
    };
    let y = pos.y - 1.0;
    painter.add(Shape::convex_polygon(
        vec![Pos2::new(tip, y), Pos2::new(back, y - 4.5), Pos2::new(back, y + 4.5)],
        SILK,
        Stroke::NONE,
    ));
    spaced_text(painter, text_pos, anchor, &text.to_uppercase(), display(13.0), SILK, 0.16);
}

/// Slotted screw head. `scale` is 1 on a pedal
fn screw(painter: &Painter, center: Pos2, slot_angle: f32, scale: f32) {
    raster::paint_screw(painter, center, slot_angle, scale);
}

/// Tilted cream band across the enclosure, with the plugin name in heavy letters
fn name_band(
    painter: &Painter,
    enclosure: Rect,
    center_y: f32,
    angle_deg: f32,
    style: &PedalStyle,
) {
    let angle = angle_deg.to_radians();
    let center = Pos2::new(enclosure.center().x, center_y);
    // Height of a line through the band's centre at horizontal position x, shifted by `offset`
    let edge = |offset: f32| {
        let rise = angle.tan() * enclosure.width() / 2.0;
        [
            Pos2::new(enclosure.left(), center.y - rise + offset),
            Pos2::new(enclosure.right(), center.y + rise + offset),
        ]
    };

    let half = BAND_HEIGHT / 2.0;
    let [top_left, top_right] = edge(-half);
    let [bottom_left, bottom_right] = edge(half);
    let corners = [top_left, top_right, bottom_right, bottom_left];
    painter.add(Shape::convex_polygon(
        corners.iter().map(|corner| *corner + vec2(0.0, 2.0)).collect(),
        SHADOW,
        Stroke::NONE,
    ));
    hardware::paint_paper(painter, corners, vec2(enclosure.width(), BAND_HEIGHT));
    // Ink line along each edge, then a thin cream line outside it
    for side in [-1.0, 1.0] {
        painter.line_segment(edge(side * (half - 1.5)), Stroke::new(3.0_f32, INK));
        painter.line_segment(edge(side * (half + 6.5)), Stroke::new(3.0_f32, SILK));
    }

    // Name, with a second print in the paint colour offset behind it
    let name = style.name.to_uppercase();
    let galley = layout(painter, &name, model(32.0), INK, 0.03);
    let along = Vec2::angled(angle);
    let down = vec2(-along.y, along.x);
    let text_size = galley.size();
    let origin = center - along * (text_size.x / 2.0) - down * (text_size.y / 2.0 - 1.0);
    painter.add(
        TextShape::new(origin + vec2(2.5, 2.5), galley.clone(), style.paint)
            .with_override_text_color(style.paint)
            .with_angle(angle),
    );
    painter.add(TextShape::new(origin, galley, INK).with_angle(angle));

    let ornament_distance = text_size.x / 2.0 + 30.0;
    let left = center - along * ornament_distance;
    let right = center + along * ornament_distance;
    match style.ornament {
        Ornament::Arrows => {
            chevrons(painter, left, -1.0);
            chevrons(painter, right, 1.0);
        }
        Ornament::Rings => {
            rings(painter, left);
            rings(painter, right);
        }
        Ornament::Bolts => {
            bolt(painter, left, 1.0);
            bolt(painter, right, -1.0);
        }
        Ornament::Strings => {
            strings(painter, left);
            strings(painter, right);
        }
        Ornament::Waves => {
            waves(painter, left);
            waves(painter, right);
        }
        Ornament::Glints => {
            glints(painter, left, 1.0);
            glints(painter, right, -1.0);
        }
    }
}

/// Four strings, the thickest at the top
fn strings(painter: &Painter, center: Pos2) {
    for (row, width) in [(-10.5, 4.0_f32), (-3.5, 3.2), (3.5, 2.4), (10.5, 1.6)] {
        let at = center + vec2(0.0, row);
        painter.line_segment([at - vec2(13.0, 0.0), at + vec2(13.0, 0.0)], Stroke::new(width, INK));
    }
}

/// Three waves of one and a half turns each
fn waves(painter: &Painter, center: Pos2) {
    for row in [-9.0, 0.0, 9.0] {
        let points = (0..=24)
            .map(|step| {
                let along = step as f32 / 24.0;
                center
                    + vec2(
                        (along - 0.5) * 28.0,
                        row - (along * 3.0 * std::f32::consts::PI).sin() * 3.2,
                    )
            })
            .collect();
        painter.add(Shape::line(points, Stroke::new(2.8_f32, INK)));
    }
}

/// A four-pointed star with hollow sides
fn glint(painter: &Painter, center: Pos2, radius: f32) {
    let waist = radius * 0.22;
    // Four kites around the centre: each is convex, the star as a whole is not
    for quarter in 0..4 {
        let turn = |x: f32, y: f32| match quarter {
            0 => center + vec2(x, y),
            1 => center + vec2(-y, x),
            2 => center + vec2(-x, -y),
            _ => center + vec2(y, -x),
        };
        painter.add(Shape::convex_polygon(
            vec![turn(0.0, 0.0), turn(waist, -waist), turn(radius, 0.0), turn(waist, waist)],
            INK,
            Stroke::NONE,
        ));
    }
}

/// `lean` is 1 with the small glint to the upper right, -1 mirrored
fn glints(painter: &Painter, center: Pos2, lean: f32) {
    glint(painter, center + vec2(-3.0 * lean, 3.0), 13.0);
    glint(painter, center + vec2(9.0 * lean, -10.0), 6.0);
}

/// Three stacked chevrons. `direction` is -1 for up, 1 for down
fn chevrons(painter: &Painter, center: Pos2, direction: f32) {
    let stroke = Stroke::new(3.2_f32, INK);
    for row in [-7.0, 0.0, 7.0] {
        let tip = center + vec2(0.0, row + direction * 4.0);
        let left = center + vec2(-9.0, row - direction * 4.0);
        let right = center + vec2(9.0, row - direction * 4.0);
        painter.add(Shape::line(vec![left, tip, right], stroke));
    }
}

fn rings(painter: &Painter, center: Pos2) {
    painter.circle_stroke(center, 12.5, Stroke::new(2.6_f32, INK));
    painter.circle_stroke(center, 7.0, Stroke::new(2.6_f32, INK));
    painter.circle_filled(center, 2.4, INK);
}

/// Lightning bolt striking downwards. `lean` is 1 with the top to the right, -1 mirrored
fn bolt(painter: &Painter, center: Pos2, lean: f32) {
    let at = |x: f32, y: f32| center + vec2(x * lean, y);
    // Two slanted halves that share the short edge between the inner corners
    let (upper_inner, lower_inner) = (at(3.0, -3.5), at(-3.0, 3.5));
    for half in [
        [at(6.5, -16.0), at(-10.5, 3.5), lower_inner, upper_inner],
        [at(-6.5, 16.0), at(10.5, -3.5), upper_inner, lower_inner],
    ] {
        painter.add(Shape::convex_polygon(half.to_vec(), INK, Stroke::NONE));
    }
    // Covers the seam left by the soft edges of the two halves
    painter.line_segment([upper_inner, lower_inner], Stroke::new(1.5_f32, INK));
}

#[cfg(test)]
mod tests {
    use super::*;
    use nih_plug_egui::egui::{CentralPanel, RawInput};

    const TEST_STYLE: PedalStyle = PedalStyle {
        name: "Test",
        model: "TS-1",
        paint: PAINT_OXBLOOD,
        ornament: Ornament::Bolts,
        jacks: ["In", "Out"],
        band_y: 62.0,
        art: None,
        support: SupportAt::OverLogo,
    };

    /// How many shapes `draw` paints on a rectangle of the size of a strip
    fn shapes(draw: impl FnOnce(&Ui, Rect)) -> usize {
        let mut draw = Some(draw);
        let ctx = Context::default();
        install(&ctx);
        // The fonts take effect from the next frame on
        let _ = ctx.run(RawInput::default(), |_| {});
        let output = ctx.run(RawInput::default(), |ctx| {
            CentralPanel::default().show(ctx, |ui| {
                let rect = Rect::from_min_size(Pos2::new(10.0, 10.0), vec2(1000.0, 130.0));
                (draw.take().unwrap())(ui, rect);
            });
        });
        output.shapes.len()
    }

    // `slim_print` says where the logo stands before it is drawn: the badge is as wide and as high
    // as it says, so what is placed by it never runs into the logo
    #[test]
    fn test_the_slim_strips_logo_is_where_it_says() {
        let ctx = Context::default();
        install(&ctx);
        let _ = ctx.run(RawInput::default(), |_| {});
        let mut drawn = Rect::NOTHING;
        let _ = ctx.run(RawInput::default(), |ctx| {
            CentralPanel::default().show(ctx, |ui| {
                let face = Rect::from_min_size(Pos2::new(10.0, 10.0), vec2(1000.0, 59.0));
                let print = slim_print(face, &TEST_STYLE);
                drawn = badge(ui.painter(), print.logo.right_bottom(), SLIM_LOGO_SIZE);
                assert!(
                    (drawn.width() - print.logo.width()).abs() < 3.0,
                    "{drawn:?} {print:?}",
                    print = print.logo
                );
                assert!((drawn.height() - print.logo.height()).abs() < 3.0);
                // The model number is clear of the logo and of the jack's caption
                assert!(print.model.right() < print.logo.left());
                assert!(print.logo.right() < print.captions[1].left());
            });
        });
        assert!(drawn.width() > 40.0);
    }

    #[test]
    fn test_a_strip_prints_no_name_band() {
        let with_band = shapes(|ui, rect| {
            let top = enclosure(ui.painter(), rect, TEST_STYLE.paint);
            let middle = top.center().x;
            let band = Band {
                left: middle - STRIP_BAND_WIDTH / 2.0,
                right: middle + STRIP_BAND_WIDTH / 2.0,
                angle_deg: BAND_ANGLE_DEG,
            };
            print(
                ui.painter(),
                top,
                Some((rect.top() + TEST_STYLE.band_y, band)),
                Flow::LeftToRight,
                &TEST_STYLE,
            );
        });
        let strip_shapes = shapes(|ui, rect| {
            strip(ui, rect, &TEST_STYLE);
        });
        assert!(
            strip_shapes < with_band,
            "a strip paints as many shapes as the same face with a name band"
        );
    }
}

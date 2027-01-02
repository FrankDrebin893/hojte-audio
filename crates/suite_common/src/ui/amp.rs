//! The half stack of a rig: an amp head and the speaker cabinet it stands on. They are not
//! painted like a pedal but covered, as amps are: tolex over the wood, a grille of cloth or
//! metal in front of the speakers, a plate the controls are mounted on, piping between the
//! covering and the grille. Every surface is lit pixel by pixel (see `raster`); the head
//! carries a handle on top and a jewel pilot lamp, the cabinet metal corners if it has them.
//!
//! `amp_head` and `cabinet` draw only the furniture and return the faces the caller puts its
//! controls on.

use nih_plug_egui::egui::{
    epaint::Vertex, pos2, vec2, Color32, ColorImage, Mesh, Painter, Pos2, Rect, Shape, Stroke, Ui,
    Vec2,
};

use super::artwork::{paint_sprite, paint_sprite_region_shifted, sprite_opaque_bounds};
use super::raster::{
    blit, cached, device, diffuse, hash, image, paint_grille, paint_grille_shifted, paint_plate,
    paint_screw, paint_tolex, rgb, rounded_box, shaded, smoothstep, specular, tilted, Cone, Grille,
    Pixel, Plate, Rgb, Tolex,
};
use super::theme::CHROME;

// Plain steel, for corners that are not chrome
const STEEL: Color32 = Color32::from_rgb(150, 152, 154);

/// Room over a head's box for its carry handle
pub const HANDLE_HEIGHT: f32 = 12.0;
const HANDLE_WIDTH: f32 = 120.0;
// The chrome caps the handle is fixed to the box with
const HANDLE_CAP: f32 = 16.0;
const HANDLE_MARGIN: f32 = 3.0;

const COVER_RADIUS: f32 = 10.0;
// Covering between the edge of the box and the faces
const HEAD_BORDER: f32 = 12.0;
const CAB_BORDER: f32 = 16.0;
/// How high the box of a cabinet with a picture stands on its feet
const CAB_PICTURE_FEET: f32 = 13.0;
/// How far its piping and its corners reach in over the cloth
const CAB_TRIM: f32 = 6.0;
// Covering between two faces
const FACE_GAP: f32 = 8.0;
const GRILLE_RADIUS: f32 = 4.0;
const PLATE_RADIUS: f32 = 3.0;
const PIPING_WIDTH: f32 = 2.5;
const PIPING_MARGIN: f32 = 3.0;
// The band across a grille, and the line along the top of a panel: how wide, and how far
// the line is from the panel's ends and from its top
const CLOTH_STRIPE_WIDTH: f32 = 3.0;
const PANEL_STRIPE_WIDTH: f32 = 1.5;
const PANEL_STRIPE_INSET: Vec2 = vec2(16.0, 3.0);
const PLATE_SCREW_INSET: f32 = 7.0;
const PLATE_SCREW_SCALE: f32 = 0.5;

/// The pilot lamp: its middle this far in from the right end of the head's panel
pub const JEWEL_INSET: f32 = 22.0;
const JEWEL_RADIUS: f32 = 7.0;
// The chrome bezel round the jewel, as a share of its radius
const JEWEL_BEZEL: f32 = 1.4;
const JEWEL_MARGIN: f32 = 4.0;

const CORNER_SIZE: f32 = 26.0;
const CORNER_MARGIN: f32 = 3.0;
// A speaker set high is lifted by this share of the room over it
const SET_HIGH_LIFT: f32 = 0.7;

/// Live audio-driven animation state for an amp head and its speaker cabinet
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AmpActivity {
    pub level: f32,
    pub punch: f32,
    pub thermal: f32,
    pub phase: f32,
}

impl AmpActivity {
    pub const IDLE: Self = Self { level: 0.0, punch: 0.0, thermal: 0.0, phase: 0.0 };
}

/// Configuration for warm internal vacuum-tube glow behind an amp head's grille
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TubeGlow {
    /// Warm amber/orange base colour of the tubes
    pub color: Color32,
    /// Normalized horizontal positions (`0.0..1.0` of head width) for visible tubes.
    /// An empty slice renders a soft, diffused warmth behind woven cloth grilles.
    pub tubes_x: &'static [f32],
    /// Normalized vertical centre (`0.0..1.0` of head height) of the tube bank
    pub tube_y: f32,
    /// Overall intensity (`0.0..1.0`): higher for open steel mesh / sheer black felt,
    /// lower for slotted grilles and woven cloth
    pub intensity: f32,
    /// Optional nameplate mask `[cx, cy, w, h]` in 420×236 coords to re-blit crisp in front of glow
    pub plaque_mask: Option<[f32; 4]>,
}

/// How an amp head looks
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeadStyle {
    pub tolex: Tolex,
    /// The colour of the tolex
    pub covering: Color32,
    /// The cord between the covering and the grille, if there is one
    pub piping: Option<Color32>,
    pub grille: Grille,
    /// The colour of the grille's cloth or steel
    pub cloth: Color32,
    /// A band of metallic thread of this colour woven across the middle of the grille
    pub cloth_stripe: Option<Color32>,
    /// The grille runs across the top of the head, this tall; the panel fills the rest
    pub grille_height: f32,
    pub panel: Plate,
    /// What is printed on the panel: `SILK` on a dark one, `INK` on metal
    pub print: Color32,
    /// A line of this colour printed along the top of the panel
    pub panel_stripe: Option<Color32>,
    /// The colour of the pilot lamp's jewel
    pub jewel: Color32,
    /// Metal corner guards on the head's box, if any
    pub corners: Option<Corners>,
    /// Warm internal vacuum-tube glow behind the grille while lit, if any
    pub tube_glow: Option<TubeGlow>,
    /// Optional pre-rendered photorealistic blank chassis PNG sprite
    pub artwork: Option<&'static [u8]>,
    /// Coordinates for baked faceplate controls when `artwork` includes labels, jack, jewel, and plaque
    pub baked_layout: Option<BakedLayout>,
}

/// Exact UI coordinates (within the 420×236 head rect) for baked-faceplate amp sprites
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BakedLayout {
    pub knob_x: [f32; 6],
    pub knob_y: f32,
    pub knob_radius: f32,
    pub jack: [f32; 2],
    pub jewel: [f32; 2],
    pub plaque_center: [f32; 2],
}

/// Where an amp head's controls go: the nameplate on the grille, the knobs on the panel
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeadFaces {
    pub grille: Rect,
    pub panel: Rect,
}

/// The speakers in a cabinet: how many, and how large
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Speakers {
    One8,
    One10,
    One12,
    Two10,
    Two12,
    Four10,
    Four12,
    One15,
}

/// Every layout of speakers
pub const SPEAKER_LAYOUTS: [Speakers; 8] = [
    Speakers::One8,
    Speakers::One10,
    Speakers::One12,
    Speakers::Two10,
    Speakers::Two12,
    Speakers::Four10,
    Speakers::Four12,
    Speakers::One15,
];

impl Speakers {
    /// The speakers behind a grille of `size`, from its top left corner: a column and row
    /// each, a smaller speaker taking less of its share
    pub fn cones(self, size: Vec2) -> Vec<Cone> {
        let (columns, rows, share) = match self {
            Speakers::One8 => (1, 1, 0.5),
            Speakers::One10 => (1, 1, 0.62),
            Speakers::One12 => (1, 1, 0.78),
            Speakers::One15 => (1, 1, 0.94),
            Speakers::Two10 => (2, 1, 0.72),
            Speakers::Two12 => (2, 1, 0.86),
            Speakers::Four10 => (2, 2, 0.74),
            Speakers::Four12 => (2, 2, 0.88),
        };
        let cell = vec2(size.x / columns as f32, size.y / rows as f32);
        let radius = cell.min_elem() / 2.0 * share;
        let mut cones = Vec::with_capacity(columns * rows);
        for row in 0..rows {
            for column in 0..columns {
                let center = vec2(cell.x * (column as f32 + 0.5), cell.y * (row as f32 + 0.5));
                cones.push(Cone { center, radius });
            }
        }
        cones
    }
}

/// The metal corners on a cabinet's corners
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Corners {
    /// Polished: bright, with a sharp highlight
    Chrome,
    /// Plain steel: greyer and duller
    Steel,
}

/// How a speaker cabinet looks
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CabStyle {
    pub tolex: Tolex,
    /// The colour of the tolex
    pub covering: Color32,
    /// The cord between the covering and the grille, if it has one
    pub piping: Option<Color32>,
    pub grille: Grille,
    /// The colour of the grille's cloth or steel
    pub cloth: Color32,
    pub speakers: Speakers,
    /// The speakers in the upper part of the grille, as a small cabinet has its one; or in
    /// the middle of it
    pub set_high: bool,
    /// The corners, if it has metal ones
    pub corners: Option<Corners>,
    /// The control plate runs across the top of the cabinet, this tall; the grille fills
    /// the rest
    pub plate: Plate,
    pub plate_height: f32,
    /// What is printed on the plate: `SILK` on a dark one, `INK` on metal
    pub print: Color32,
    /// Optional pre-rendered photorealistic blank cabinet PNG sprite
    pub artwork: Option<&'static [u8]>,
    /// True when `artwork` carries its own baked `OWN` badge
    pub baked_own: bool,
    /// True when `artwork` shows no cloth, so nothing in it moves with the sound: strings and wood
    /// grain would be seen to break where the moving part ends
    pub still: bool,
}

/// Where a cabinet's controls go: on its plate. The grille is where the speakers are
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CabFaces {
    pub grille: Rect,
    pub plate: Rect,
}

/// The box of a head in `rect`: under the room for the handle
fn head_box(rect: Rect) -> Rect {
    Rect::from_min_max(rect.min + vec2(0.0, HANDLE_HEIGHT), rect.max)
}

/// Where `amp_head` puts the faces of a head of `style` filling `rect`
pub fn head_faces(rect: Rect, style: &HeadStyle) -> HeadFaces {
    if style.artwork.is_some() {
        let ((g_top, g_bot), (p_side, p_top, p_bot)) = match style.panel {
            Plate::BrushedBrass => ((0.185, 0.390), (0.080, 0.515, 0.925)),
            Plate::BlackAnodised => ((0.175, 0.410), (0.042, 0.525, 0.925)),
            _ => ((0.200, 0.460), (0.042, 0.538, 0.935)),
        };
        let grille = Rect::from_min_max(
            pos2(rect.left() + rect.width() * 0.045, rect.top() + rect.height() * g_top),
            pos2(rect.right() - rect.width() * 0.045, rect.top() + rect.height() * g_bot),
        );
        let panel = Rect::from_min_max(
            pos2(rect.left() + rect.width() * p_side, rect.top() + rect.height() * p_top),
            pos2(rect.right() - rect.width() * p_side, rect.top() + rect.height() * p_bot),
        );
        return HeadFaces { grille, panel };
    }
    let inner = head_box(rect).shrink(HEAD_BORDER);
    let grille_height = style.grille_height.clamp(0.0, (inner.height() - FACE_GAP).max(0.0));
    let grille = Rect::from_min_size(inner.min, vec2(inner.width(), grille_height));
    let top = (grille.bottom() + FACE_GAP).min(inner.bottom());
    let panel = Rect::from_min_max(pos2(inner.left(), top), inner.max);
    HeadFaces { grille, panel }
}

/// Where `cabinet` puts the faces of a cabinet of `style` filling `rect`
pub fn cab_faces(rect: Rect, style: &CabStyle) -> CabFaces {
    let inner = rect.shrink(CAB_BORDER);
    let plate_height = style.plate_height.clamp(0.0, (inner.height() - FACE_GAP).max(0.0));
    let plate = Rect::from_min_size(inner.min, vec2(inner.width(), plate_height));
    let top = (plate.bottom() + FACE_GAP).min(inner.bottom());
    let grille = Rect::from_min_max(pos2(inner.left(), top), inner.max);
    CabFaces { grille, plate }
}

/// An amp head filling `rect`: a carry handle on top, the box covered in tolex, the grille
/// across its top with piping round it, the panel under it with a jewel pilot lamp at its
/// right end, `lit` or not. Returns the faces, for the caller's nameplate and knobs.
pub fn amp_head(ui: &Ui, rect: Rect, style: &HeadStyle, lit: bool) -> HeadFaces {
    amp_head_live(ui, rect, style, lit, AmpActivity::IDLE)
}

/// Like [`amp_head`], with live audio-reactive tube glow, jewel shimmer and grille vibration.
pub fn amp_head_live(
    ui: &Ui,
    rect: Rect,
    style: &HeadStyle,
    lit: bool,
    activity: AmpActivity,
) -> HeadFaces {
    let painter = ui.painter();
    let faces = head_faces(rect, style);
    let grille_offset = if activity.level > 0.005 {
        let amp = (activity.level * 0.45).min(0.45);
        vec2((activity.phase * 1.9).sin() * amp, (activity.phase * 2.3).cos() * amp)
    } else {
        Vec2::ZERO
    };
    if let Some(art) = style.artwork {
        if let Some(layout) = style.baked_layout {
            paint_sprite(painter, rect, art);
            if lit {
                let warmth = tube_warmth(activity);
                if warmth > 0.0 {
                    if let Some(glow) = style.tube_glow {
                        let grille_area = baked_grille_rect(rect, &layout);
                        paint_tube_glow(painter, rect, grille_area, glow, warmth, activity.phase);
                        if let Some([cx, cy, pw, ph]) = glow.plaque_mask {
                            let (sx, sy) = (rect.width() / 420.0, rect.height() / 236.0);
                            let plaque_rect = Rect::from_center_size(
                                pos2(rect.left() + cx * sx, rect.top() + cy * sy),
                                vec2((pw - 2.0).max(1.0) * sx, (ph - 2.0).max(1.0) * sy),
                            );
                            paint_sprite_region_shifted(
                                painter,
                                rect,
                                plaque_rect,
                                art,
                                Vec2::ZERO,
                                1.0,
                            );
                        }
                    }
                }
                if activity.level > 0.005 {
                    let sx = rect.width() / 420.0;
                    let jewel_at = scaled_jewel_pos(rect, &layout);
                    paint_jewel_glow(
                        painter,
                        jewel_at,
                        JEWEL_RADIUS * sx,
                        style.jewel,
                        activity.level,
                    );
                }
            }
            return faces;
        }
        let behind_mesh = style.grille == Grille::Mesh && style.tube_glow.is_some();
        if behind_mesh {
            painter.rect_filled(faces.grille, 0.0, Color32::from_rgb(10, 9, 9));
            if lit {
                if let Some(glow) = style.tube_glow {
                    paint_tube_glow_behind(painter, faces.grille, glow.color, activity);
                }
            }
        }
        paint_sprite(painter, rect, art);
        if activity.level > 0.005 {
            paint_sprite_region_shifted(painter, rect, faces.grille, art, grille_offset, 1.0);
        }
        if !behind_mesh && lit {
            let warmth = tube_warmth(activity);
            if warmth > 0.0 {
                if let Some(glow) = style.tube_glow {
                    paint_tube_glow(painter, rect, faces.grille, glow, warmth, activity.phase);
                }
            }
        }
    } else {
        let body = head_box(rect);
        paint_tolex(painter, body, COVER_RADIUS, style.tolex, style.covering);
        paint_handle(
            painter,
            Rect::from_center_size(
                pos2(rect.center().x, rect.top() + HANDLE_HEIGHT / 2.0 + 1.0),
                vec2(HANDLE_WIDTH, HANDLE_HEIGHT),
            ),
        );
        paint_grille_shifted(
            painter,
            faces.grille,
            GRILLE_RADIUS,
            style.grille,
            style.cloth,
            &[],
            grille_offset,
            1.0,
        );
        if let Some(stripe) = style.cloth_stripe {
            paint_grille(painter, cloth_stripe(faces.grille), 0.0, Grille::Silver, stripe, &[]);
        }
        if lit {
            let warmth = tube_warmth(activity);
            if warmth > 0.0 {
                if let Some(glow) = style.tube_glow {
                    paint_tube_glow(painter, rect, faces.grille, glow, warmth, activity.phase);
                }
            }
        }
        paint_recess(painter, faces.grille, GRILLE_RADIUS);
        if let Some(piping) = style.piping {
            paint_piping(painter, faces.grille, piping);
        }
        mounted_plate(painter, faces.panel, style.panel);
        paint_recess(painter, faces.panel, PLATE_RADIUS);
        if let Some(stripe) = style.panel_stripe {
            painter
                .line_segment(panel_stripe(faces.panel), Stroke::new(PANEL_STRIPE_WIDTH, stripe));
        }
        if let Some(metal) = style.corners {
            for (corner, flip) in box_corners(body) {
                paint_corner(painter, corner, flip, metal);
            }
        }
    }
    let jewel_center = pos2(faces.panel.right() - JEWEL_INSET, faces.panel.center().y);
    paint_jewel(painter, jewel_center, style.jewel, lit);
    if lit && activity.level > 0.005 {
        paint_jewel_glow(painter, jewel_center, JEWEL_RADIUS, style.jewel, activity.level);
    }
    faces
}

/// Inset shadow along the top/left and subtle catch-light along the bottom/right of a recessed face
fn paint_recess(painter: &Painter, rect: Rect, radius: f32) {
    if rect.width() <= 4.0 || rect.height() <= 4.0 {
        return;
    }
    let top_shadow = Stroke::new(1.5_f32, Color32::from_black_alpha(120));
    painter.line_segment(
        [
            pos2(rect.left() + radius, rect.top() + 0.5),
            pos2(rect.right() - radius, rect.top() + 0.5),
        ],
        top_shadow,
    );
    painter.line_segment(
        [
            pos2(rect.left() + 0.5, rect.top() + radius),
            pos2(rect.left() + 0.5, rect.bottom() - radius),
        ],
        top_shadow,
    );
    let bottom_lip = Stroke::new(1.0_f32, Color32::from_white_alpha(20));
    painter.line_segment(
        [
            pos2(rect.left() + radius, rect.bottom() - 0.5),
            pos2(rect.right() - radius, rect.bottom() - 0.5),
        ],
        bottom_lip,
    );
    painter.line_segment(
        [
            pos2(rect.right() - 0.5, rect.top() + radius),
            pos2(rect.right() - 0.5, rect.bottom() - radius),
        ],
        bottom_lip,
    );
}

/// Append a smooth 24-segment elliptical triangle-fan gradient mesh (zero step banding)
fn paint_elliptical_glow_mesh(
    painter: &Painter,
    center: Pos2,
    rx: f32,
    ry: f32,
    center_color: Color32,
) {
    const SEGMENTS: usize = 24;
    let mut mesh = Mesh::default();
    mesh.vertices.reserve(SEGMENTS + 1);
    mesh.indices.reserve(SEGMENTS * 3);

    mesh.vertices.push(Vertex { pos: center, uv: Pos2::ZERO, color: center_color });
    for i in 0..SEGMENTS {
        let angle = (i as f32 / SEGMENTS as f32) * std::f32::consts::TAU;
        mesh.vertices.push(Vertex {
            pos: pos2(center.x + rx * angle.cos(), center.y + ry * angle.sin()),
            uv: Pos2::ZERO,
            color: Color32::TRANSPARENT,
        });
    }
    for i in 0..SEGMENTS {
        let next = (i + 1) % SEGMENTS;
        mesh.indices.push(0);
        mesh.indices.push(1 + i as u32);
        mesh.indices.push(1 + next as u32);
    }
    painter.add(Shape::mesh(mesh));
}

/// Realistic vertical vacuum-tube silhouettes glowing behind an alpha-cutout steel mesh
fn paint_tube_glow_behind(
    painter: &Painter,
    grille_rect: Rect,
    glow: Color32,
    activity: AmpActivity,
) {
    let warmth = (0.28 + activity.thermal * 0.48 + activity.level * 0.24).clamp(0.28, 1.0);
    let clipped = painter.with_clip_rect(grille_rect.shrink2(vec2(2.0, 3.0)));
    let shimmer = 0.94 + 0.06 * (activity.phase * 0.37).sin();
    let y = grille_rect.center().y + grille_rect.height() * 0.14;
    let tube_h = grille_rect.height() * 0.72;
    let tube_w = (grille_rect.height() * 0.28).clamp(12.0, 22.0);
    let base_r = grille_rect.height() * (0.42 + warmth * 0.14);

    for t in 0..4 {
        let frac = (t as f32 + 0.5) / 4.0;
        let x = grille_rect.left() + grille_rect.width() * (0.14 + frac * 0.72);
        let center = pos2(x, y);

        // Smooth GPU radial ambient bloom (24-segment triangle fan, zero step banding)
        paint_elliptical_glow_mesh(
            &clipped,
            center,
            base_r * 1.45,
            base_r * 1.65,
            Color32::from_rgba_unmultiplied(
                glow.r(),
                glow.g().saturating_add(36),
                glow.b().saturating_add(18),
                (95.0 * warmth * shimmer).clamp(32.0, 125.0) as u8,
            ),
        );

        // Soft vertical glass-tube halo
        paint_elliptical_glow_mesh(
            &clipped,
            center,
            tube_w * 0.85,
            tube_h * 0.62,
            Color32::from_rgba_unmultiplied(
                glow.r(),
                glow.g().saturating_add(24),
                glow.b().saturating_add(12),
                (110.0 * warmth * shimmer).clamp(36.0, 140.0) as u8,
            ),
        );

        // Soft vertical filament core mesh (warm amber -> white-hot center)
        paint_elliptical_glow_mesh(
            &clipped,
            center,
            tube_w * 0.34,
            tube_h * 0.38,
            Color32::from_rgba_unmultiplied(
                255,
                (195.0 + 50.0 * warmth).min(255.0) as u8,
                (110.0 + 95.0 * warmth).min(255.0) as u8,
                (190.0 * warmth * shimmer).clamp(65.0, 230.0) as u8,
            ),
        );
    }
}

/// Scaled pilot jewel position in `rect` from `layout.jewel` (which is in `420×236` coords)
fn scaled_jewel_pos(rect: Rect, layout: &BakedLayout) -> Pos2 {
    let (sx, sy) = (rect.width() / 420.0, rect.height() / 236.0);
    pos2(rect.left() + layout.jewel[0] * sx, rect.top() + layout.jewel[1] * sy)
}

/// Grille clip rectangle for a baked-layout amp head, clamped above the control panel knobs
fn baked_grille_rect(rect: Rect, layout: &BakedLayout) -> Rect {
    let sy = rect.height() / 236.0;
    let bottom_420 = (layout.knob_y - 34.0).clamp(112.0, 146.0);
    Rect::from_min_max(
        pos2(rect.left() + rect.width() * 0.045, rect.top() + rect.height() * 0.20),
        pos2(rect.right() - rect.width() * 0.045, rect.top() + bottom_420 * sy),
    )
}

/// Smooth, continuous thermal warmth ramp (`0.0` at `AmpActivity::IDLE`, `1.0` at peak)
fn tube_warmth(activity: AmpActivity) -> f32 {
    let raw = (activity.thermal * 0.72 + activity.level * 0.28).clamp(0.0, 1.0);
    if raw <= 0.005 {
        0.0
    } else {
        raw.powf(0.82)
    }
}

/// Soft 2-layer radial glow over the pilot jewel lens
fn paint_jewel_glow(painter: &Painter, center: Pos2, radius: f32, color: Color32, level: f32) {
    let level = level.clamp(0.0, 1.0);
    if level <= 0.005 {
        return;
    }
    let outer_r = radius * (1.8 + level * 0.45);
    paint_elliptical_glow_mesh(
        painter,
        center,
        outer_r,
        outer_r,
        Color32::from_rgba_unmultiplied(
            color.r(),
            color.g(),
            color.b(),
            (level * 48.0).clamp(0.0, 48.0) as u8,
        ),
    );
    let inner_r = radius * 0.72;
    paint_elliptical_glow_mesh(
        painter,
        center,
        inner_r,
        inner_r,
        Color32::from_rgba_unmultiplied(
            color.r().saturating_add(45),
            color.g().saturating_add(55),
            color.b().saturating_add(40),
            (level * 58.0).clamp(0.0, 58.0) as u8,
        ),
    );
}

/// Soft, realistic vacuum-tube glow behind the grille using smooth radial gradient meshes
fn paint_tube_glow(
    painter: &Painter,
    head_rect: Rect,
    grille_rect: Rect,
    glow: TubeGlow,
    warmth: f32,
    phase: f32,
) {
    let strength = (warmth * glow.intensity).clamp(0.0, 1.0);
    if strength <= 0.005 {
        return;
    }
    let clipped = painter.with_clip_rect(grille_rect);
    let grille_h = grille_rect.height();
    let grille_w = grille_rect.width();
    let tube_y = head_rect.top() + head_rect.height() * glow.tube_y;

    if !glow.tubes_x.is_empty() {
        let min_x = glow.tubes_x.iter().copied().fold(f32::INFINITY, f32::min);
        let max_x = glow.tubes_x.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let bank_center_x = head_rect.left() + head_rect.width() * ((min_x + max_x) * 0.5);
        let span = ((max_x - min_x) * head_rect.width()).max(grille_w * 0.32);

        // Layer 1: Soft chassis cavity ambient warmth
        paint_elliptical_glow_mesh(
            &clipped,
            pos2(bank_center_x, tube_y),
            span * 0.62,
            grille_h * 0.42,
            Color32::from_rgba_unmultiplied(
                glow.color.r(),
                (glow.color.g() as f32 * 0.65) as u8,
                (glow.color.b() as f32 * 0.35) as u8,
                (22.0 * strength).clamp(0.0, 26.0) as u8,
            ),
        );

        // Layer 2 & 3: Individual vertical glass-tube envelopes and filament cores
        for (i, &nx) in glow.tubes_x.iter().enumerate() {
            let x = head_rect.left() + head_rect.width() * nx;
            let center = pos2(x, tube_y);
            let shimmer = 0.94 + 0.06 * (phase * 0.37 + i as f32 * 1.17).sin();

            paint_elliptical_glow_mesh(
                &clipped,
                center,
                grille_h * 0.145,
                grille_h * 0.34,
                Color32::from_rgba_unmultiplied(
                    glow.color.r(),
                    glow.color.g().saturating_add(16),
                    glow.color.b().saturating_add(8),
                    (44.0 * strength * shimmer).clamp(0.0, 50.0) as u8,
                ),
            );

            paint_elliptical_glow_mesh(
                &clipped,
                center,
                grille_h * 0.065,
                grille_h * 0.16,
                Color32::from_rgba_unmultiplied(
                    255,
                    208,
                    120,
                    (62.0 * strength * shimmer).clamp(0.0, 72.0) as u8,
                ),
            );
        }
    } else {
        // Cloth-grille diffused internal warmth
        for (i, &nx) in [0.34_f32, 0.50, 0.66].iter().enumerate() {
            let shimmer = 0.95 + 0.05 * (phase * 0.31 + i as f32 * 1.1).sin();
            paint_elliptical_glow_mesh(
                &clipped,
                pos2(head_rect.left() + head_rect.width() * nx, tube_y),
                grille_w * 0.22,
                grille_h * 0.38,
                Color32::from_rgba_unmultiplied(
                    glow.color.r(),
                    (glow.color.g() as f32 * 0.78) as u8,
                    (glow.color.b() as f32 * 0.45) as u8,
                    (28.0 * strength * shimmer).clamp(0.0, 32.0) as u8,
                ),
            );
        }
    }
}

/// The band woven across the middle of a grille
fn cloth_stripe(grille: Rect) -> Rect {
    Rect::from_center_size(grille.center(), vec2(grille.width(), CLOTH_STRIPE_WIDTH))
}

/// The line printed along the top of a panel, between its screws
pub fn panel_stripe(panel: Rect) -> [Pos2; 2] {
    let y = panel.top() + PANEL_STRIPE_INSET.y;
    [pos2(panel.left() + PANEL_STRIPE_INSET.x, y), pos2(panel.right() - PANEL_STRIPE_INSET.x, y)]
}

/// The speakers behind the grille of a cabinet of `style`, from the grille's top left corner
pub fn cab_cones(style: &CabStyle, grille: Vec2) -> Vec<Cone> {
    let mut cones = style.speakers.cones(grille);
    if style.set_high {
        let room = cones.iter().map(|cone| cone.center.y - cone.radius).fold(f32::MAX, f32::min);
        for cone in &mut cones {
            cone.center.y -= room * SET_HIGH_LIFT;
        }
    }
    cones
}

/// The four corners of `rect`, each with how a corner is mirrored for it
fn box_corners(rect: Rect) -> [(Pos2, [bool; 2]); 4] {
    [
        (rect.left_top(), [false, false]),
        (rect.right_top(), [true, false]),
        (rect.right_bottom(), [true, true]),
        (rect.left_bottom(), [false, true]),
    ]
}

/// What of a cabinet's picture in `rect` moves with its speakers: the cloth, and neither the box
/// with its feet nor the piping and the corners that reach in over the cloth
fn pictured_grille(rect: Rect, art: &'static [u8]) -> Rect {
    let [left, top, right, bottom] = sprite_opaque_bounds(art);
    let at = |x: f32, y: f32| rect.min + vec2(x * rect.width(), y * rect.height());
    let foot = vec2(0.0, CAB_PICTURE_FEET);
    Rect::from_min_max(at(left, top), at(right, bottom) - foot).shrink(CAB_BORDER + CAB_TRIM)
}

/// A speaker cabinet filling `rect`: the box covered in tolex with a metal corner on each
/// corner if it has them, the control plate across its top, the grille under it with the
/// speakers behind it and piping round it if it has it. Returns the faces, for the caller's
/// controls.
pub fn cabinet(ui: &Ui, rect: Rect, style: &CabStyle) -> CabFaces {
    cabinet_live(ui, rect, style, AmpActivity::IDLE)
}

/// Like [`cabinet`], with live audio-reactive speaker cone excursion and grille-net vibration.
pub fn cabinet_live(ui: &Ui, rect: Rect, style: &CabStyle, activity: AmpActivity) -> CabFaces {
    let painter = ui.painter();
    let faces = cab_faces(rect, style);
    if let Some(art) = style.artwork {
        paint_sprite(painter, rect, art);
        if !style.still && (activity.level > 0.005 || activity.punch > 0.005) {
            let amp = ((activity.level * 0.6 + activity.punch * 0.8) * 0.9).min(1.2);
            let offset =
                vec2((activity.phase * 1.9).sin() * amp, (activity.phase * 2.3).cos() * amp);
            let scale = 1.0 + (activity.punch * 0.014 + activity.level * 0.005).min(0.02);
            let cloth = pictured_grille(rect, art);
            paint_sprite_region_shifted(painter, rect, cloth, art, offset, scale);
        }
        return faces;
    }
    paint_tolex(painter, rect, COVER_RADIUS, style.tolex, style.covering);
    let cones = cab_cones(style, faces.grille.size());
    if activity.level > 0.005 || activity.punch > 0.005 {
        let amp = ((activity.level * 0.6 + activity.punch * 0.8) * 0.9).min(1.2);
        let offset = vec2((activity.phase * 1.9).sin() * amp, (activity.phase * 2.3).cos() * amp);
        let scale = 1.0 + (activity.punch * 0.014 + activity.level * 0.005).min(0.02);
        paint_grille_shifted(
            painter,
            faces.grille,
            GRILLE_RADIUS,
            style.grille,
            style.cloth,
            &cones,
            offset,
            scale,
        );
    } else {
        paint_grille(painter, faces.grille, GRILLE_RADIUS, style.grille, style.cloth, &cones);
    }
    paint_recess(painter, faces.grille, GRILLE_RADIUS);
    if let Some(piping) = style.piping {
        paint_piping(painter, faces.grille, piping);
    }
    mounted_plate(painter, faces.plate, style.plate);
    if let Some(metal) = style.corners {
        for (corner, flip) in box_corners(rect) {
            paint_corner(painter, corner, flip, metal);
        }
    }
    faces
}

/// A plate on `rect` with a small screw in each corner: for a cabinet's control plate, a
/// head's panel, or a small plate of the caller's, such as one a jack is mounted on
pub fn mounted_plate(painter: &Painter, rect: Rect, plate: Plate) {
    paint_plate(painter, rect, PLATE_RADIUS, plate);
    let inset = PLATE_SCREW_INSET;
    for (corner, slot) in [
        (rect.left_top() + vec2(inset, inset), 35.0_f32),
        (rect.right_top() + vec2(-inset, inset), -50.0),
        (rect.left_bottom() + vec2(inset, -inset), -50.0),
        (rect.right_bottom() + vec2(-inset, -inset), 35.0),
    ] {
        paint_screw(painter, corner, slot.to_radians(), PLATE_SCREW_SCALE);
    }
}

/// The cord laid round a face of `size` with corners of `radius`: a round tube `width` wide
/// over the face's edge, with a little shadow outside it. Its image runs `PIPING_MARGIN`
/// points past the face
pub fn piping_image(size: Vec2, radius: f32, width: f32, color: Color32, ppp: f32) -> ColorImage {
    let m = device(PIPING_MARGIN, ppp).round();
    let (face_w, face_h) = (device(size.x, ppp).round(), device(size.y, ppp).round());
    let (w, h) = (face_w as usize + 2 * m as usize, face_h as usize + 2 * m as usize);
    let (centre, half) = ([m + face_w / 2.0, m + face_h / 2.0], [face_w / 2.0, face_h / 2.0]);
    let radius = device(radius, ppp);
    let half_width = device(width, ppp) / 2.0;
    let blur = device(1.0, ppp);
    let base = rgb(color);
    let distance = |p: [f32; 2]| rounded_box(p, centre, half, radius);
    let mut pixels = vec![Pixel::default(); w * h];
    for y in 0..h {
        for x in 0..w {
            let p = [x as f32 + 0.5, y as f32 + 0.5];
            let d = distance(p);
            let mut pixel = Pixel::default();
            let below = distance([p[0], p[1] - device(0.8, ppp)]) - half_width;
            if below > 0.0 {
                pixel.over([0.0; 3], 0.4 * (-(below / blur).powi(2)).exp());
            }
            let coverage = (half_width - d.abs() + 0.5).clamp(0.0, 1.0);
            if coverage > 0.0 {
                let gx = distance([p[0] + 0.5, p[1]]) - distance([p[0] - 0.5, p[1]]);
                let gy = distance([p[0], p[1] + 0.5]) - distance([p[0], p[1] - 0.5]);
                // Across the tube: falling away inwards and outwards from its crest
                let across = (d / half_width).clamp(-1.0, 1.0) * 1.5;
                let normal = tilted(gx * across, gy * across);
                let color = shaded(base, diffuse(normal), specular(normal, 30.0) * 0.5);
                pixel.over(color, coverage);
            }
            pixels[y * w + x] = pixel;
        }
    }
    image(w, h, pixels)
}

fn paint_piping(painter: &Painter, face: Rect, color: Color32) {
    let ctx = painter.ctx();
    let ppp = ctx.pixels_per_point();
    let key = ("piping", face.width().to_bits(), face.height().to_bits(), color, ppp.to_bits());
    let texture =
        cached(ctx, key, || piping_image(face.size(), GRILLE_RADIUS, PIPING_WIDTH, color, ppp));
    blit(painter, &texture, face.expand(device(PIPING_MARGIN, ppp).round() / ppp));
}

/// A carry handle `size` large seen from the front: a black strap that bulges towards the
/// viewer between two chrome caps, and its shadow. Its image runs `HANDLE_MARGIN` points
/// past it
pub fn handle_image(size: Vec2, ppp: f32) -> ColorImage {
    let m = device(HANDLE_MARGIN, ppp).round();
    let (hw, hh) = (device(size.x, ppp).round(), device(size.y, ppp).round());
    let (w, h) = (hw as usize + 2 * m as usize, hh as usize + 2 * m as usize);
    let cap = device(HANDLE_CAP, ppp);
    let strap = [32.0, 29.0, 26.0];
    let chrome = rgb(CHROME);
    let centre = [m + hw / 2.0, m + hh / 2.0];
    let strap_half = [hw / 2.0 - cap * 0.6, hh * 0.38];
    let cap_half = [cap / 2.0, hh / 2.0];
    let caps = [[m + cap / 2.0, centre[1]], [m + hw - cap / 2.0, centre[1]]];
    let mut pixels = vec![Pixel::default(); w * h];
    for y in 0..h {
        for x in 0..w {
            let p = [x as f32 + 0.5, y as f32 + 0.5];
            let mut pixel = Pixel::default();
            let shadow = rounded_box(
                [p[0], p[1] - device(1.5, ppp)],
                centre,
                [hw / 2.0, hh / 2.0],
                hh / 2.0,
            );
            pixel.over([0.0; 3], 0.45 * (-(shadow.max(0.0) / device(1.2, ppp)).powi(2)).exp());

            let d = rounded_box(p, centre, strap_half, strap_half[1]);
            let coverage = (0.5 - d).clamp(0.0, 1.0);
            if coverage > 0.0 {
                let v = (p[1] - centre[1]) / strap_half[1];
                let grain = (hash(x as i32, y as i32, 113) - 0.5) * 0.16;
                // Subtle top/bottom stitch highlight along the leather strap edges
                let stitch_band = (v.abs() - 0.64).abs() < 0.10;
                let stitch_dash = ((p[0] / device(3.5, ppp)).floor() as i32).rem_euclid(2) == 0;
                let strap_col = if stitch_band && stitch_dash { [78.0, 68.0, 56.0] } else { strap };
                let normal = tilted(grain, v * 1.45 + grain);
                pixel.over(
                    shaded(strap_col, diffuse(normal), specular(normal, 24.0) * 0.36),
                    coverage,
                );
            }
            for c in caps {
                let d = rounded_box(p, c, cap_half, device(2.0, ppp));
                let coverage = (0.5 - d).clamp(0.0, 1.0);
                if coverage > 0.0 {
                    let (u, v) = ((p[0] - c[0]) / cap_half[0], (p[1] - c[1]) / cap_half[1]);
                    let normal = tilted(u.powi(3) * 0.8, v.powi(3) * 0.8 + v * 0.4);
                    let color = shaded(chrome, diffuse(normal), specular(normal, 20.0) * 0.6);
                    pixel.over(color, coverage);
                }
            }
            pixels[y * w + x] = pixel;
        }
    }
    image(w, h, pixels)
}

fn paint_handle(painter: &Painter, rect: Rect) {
    let ctx = painter.ctx();
    let ppp = ctx.pixels_per_point();
    let key = ("handle", rect.width().to_bits(), rect.height().to_bits(), ppp.to_bits());
    let texture = cached(ctx, key, || handle_image(rect.size(), ppp));
    blit(painter, &texture, rect.expand(device(HANDLE_MARGIN, ppp).round() / ppp));
}

/// A pilot lamp: a faceted jewel of `color` `radius` large in a chrome bezel. While it is
/// `lit` it glows from within and round it; unlit it is the dark glass alone
pub fn jewel_image(radius: f32, color: Color32, lit: bool, ppp: f32) -> ColorImage {
    let side = ((radius * JEWEL_BEZEL + JEWEL_MARGIN) * 2.0 * ppp).ceil() as usize;
    let c = side as f32 / 2.0;
    let r = device(radius, ppp);
    let bezel = r * JEWEL_BEZEL;
    let base = rgb(color);
    let (base, halo, within) = if lit {
        (base, 0.44, 108.0)
    } else {
        ([base[0] * 0.26, base[1] * 0.26, base[2] * 0.26], 0.0, 0.0)
    };
    let chrome = rgb(CHROME);
    let facet = std::f32::consts::TAU / 8.0;
    let mut pixels = vec![Pixel::default(); side * side];
    for y in 0..side {
        for x in 0..side {
            let (dx, dy) = (x as f32 + 0.5 - c, y as f32 + 0.5 - c);
            let dist = (dx * dx + dy * dy).sqrt();
            let mut pixel = Pixel::default();
            pixel.over(base, halo * (-(dist / (bezel * 1.18)).powi(2)).exp());
            let outer = (bezel - dist + 0.5).clamp(0.0, 1.0);
            if outer > 0.0 {
                let t = ((dist - r) / (bezel - r)).clamp(0.0, 1.0);
                let slope = 0.3 + t * t * 1.0;
                let (ux, uy) = if dist > 0.0 { (dx / dist, dy / dist) } else { (0.0, 0.0) };
                let normal = tilted(ux * slope, uy * slope);
                let color = shaded(chrome, diffuse(normal), specular(normal, 18.0) * 0.6);
                pixel.over(color, outer);
            }
            let lens = (r - dist + 0.5).clamp(0.0, 1.0);
            if lens > 0.0 {
                let t = dist / r;
                // Eight facets round a flat table
                let phi = (dy.atan2(dx) / facet).round() * facet;
                let slope = if t < 0.45 { 0.0 } else { 0.6 };
                let normal = tilted(phi.cos() * slope, phi.sin() * slope);
                let glow = (1.0 - t).powi(2) * within;
                let light = 0.75 + 0.35 * diffuse(normal);
                let gloss = specular(normal, 24.0) * 0.8;
                let color = [
                    base[0] * light + glow + (255.0 - base[0]) * gloss,
                    base[1] * light + glow * 0.6 + (240.0 - base[1]) * gloss,
                    base[2] * light + glow * 0.4 + (230.0 - base[2]) * gloss,
                ];
                pixel.over(color, lens);
            }
            pixels[y * side + x] = pixel;
        }
    }
    image(side, side, pixels)
}

fn paint_jewel(painter: &Painter, center: Pos2, color: Color32, lit: bool) {
    let ctx = painter.ctx();
    let ppp = ctx.pixels_per_point();
    let key = ("jewel", color, lit, ppp.to_bits());
    let texture = cached(ctx, key, || jewel_image(JEWEL_RADIUS, color, lit, ppp));
    let side = (JEWEL_RADIUS * JEWEL_BEZEL + JEWEL_MARGIN) * 2.0;
    blit(painter, &texture, Rect::from_center_size(center, Vec2::splat(side)));
}

/// A metal corner of `metal` for the corner of a box: a quarter of a dome round the corner
/// with a rivet in it, wrapping the box's edges. Drawn for the top left corner, mirrored by
/// `flip` (left to right, top to bottom) for the others; the light stays where it is. Its
/// image runs `CORNER_MARGIN` points past it on every side
pub fn corner_image(flip: [bool; 2], metal: Corners, ppp: f32) -> ColorImage {
    let m = CORNER_MARGIN;
    let side = ((CORNER_SIZE + 2.0 * m) * ppp).ceil() as usize;
    let (chrome, shine) = match metal {
        Corners::Chrome => (rgb(CHROME), 0.6),
        Corners::Steel => (rgb(STEEL), 0.25),
    };
    let size = CORNER_SIZE;
    let rivet = [size * 0.34, size * 0.34];
    // From a pixel to the corner's own points, the corner at the origin
    let local = |at: f32, flipped: bool| if flipped { size + m - at } else { at - m };
    let mut pixels = vec![Pixel::default(); side * side];
    for y in 0..side {
        for x in 0..side {
            let lx = local((x as f32 + 0.5) / ppp, flip[0]);
            let ly = local((y as f32 + 0.5) / ppp, flip[1]);
            let mut pixel = Pixel::default();
            // Where it is: inside the quarter circle round the corner, on the box
            let dist = (lx * lx + ly * ly).sqrt();
            let shadow_dist = ((lx - 0.4).powi(2) + (ly - 1.0).powi(2)).sqrt();
            if lx > -0.5 && ly > -0.5 {
                let gap = (shadow_dist - size).max(0.0);
                pixel.over([0.0; 3], 0.4 * (-(gap / 1.3).powi(2)).exp());
            }
            let coverage = ((size - dist) * ppp + 0.5).clamp(0.0, 1.0)
                * ((lx * ppp + 0.5).clamp(0.0, 1.0))
                * ((ly * ppp + 0.5).clamp(0.0, 1.0));
            if coverage > 0.0 {
                let (ux, uy) = if dist > 0.0 { (lx / dist, ly / dist) } else { (0.0, 0.0) };
                // Falling away to its curved edge, and round the box's edges
                let rim = (1.0 - smoothstep(0.0, 5.0, size - dist)) * 1.1;
                let wrap_x = (1.0 - smoothstep(0.0, 3.5, lx)) * 1.0;
                let wrap_y = (1.0 - smoothstep(0.0, 3.5, ly)) * 1.0;
                let mut slope = [ux * rim - wrap_x, uy * rim - wrap_y];
                // The rivet, a small dome with a subtle dark recess around it
                let (rx, ry) = (lx - rivet[0], ly - rivet[1]);
                let rd = (rx * rx + ry * ry).sqrt();
                let mut rivet_ring = 1.0;
                if rd < 3.0 {
                    slope = [rx / 3.0 * 1.35, ry / 3.0 * 1.35];
                } else if rd < 3.8 {
                    rivet_ring = 0.72;
                }
                let seen = [
                    if flip[0] { -slope[0] } else { slope[0] },
                    if flip[1] { -slope[1] } else { slope[1] },
                ];
                let normal = tilted(seen[0], seen[1]);
                let mut color: Rgb =
                    shaded(chrome, diffuse(normal), specular(normal, 22.0) * shine);
                // A reflected horizon: what faces up is lighter
                let sky = (1.0 - 0.12 * seen[1].clamp(-1.0, 1.0)) * rivet_ring;
                color = [color[0] * sky, color[1] * sky, color[2] * sky];
                pixel.over(color, coverage);
            }
            pixels[y * side + x] = pixel;
        }
    }
    image(side, side, pixels)
}

fn paint_corner(painter: &Painter, corner: Pos2, flip: [bool; 2], metal: Corners) {
    let ctx = painter.ctx();
    let ppp = ctx.pixels_per_point();
    let texture =
        cached(ctx, ("corner", flip, metal, ppp.to_bits()), || corner_image(flip, metal, ppp));
    let reach = |flipped: bool| {
        if flipped {
            -(CORNER_SIZE + CORNER_MARGIN)
        } else {
            -CORNER_MARGIN
        }
    };
    let min = corner + vec2(reach(flip[0]), reach(flip[1]));
    blit(
        painter,
        &texture,
        Rect::from_min_size(min, Vec2::splat(CORNER_SIZE + 2.0 * CORNER_MARGIN)),
    );
}

/// A head on a cabinet as `amp_head` and `cabinet` draw them, put together from the images
/// for the raster preview: `top_left` and the sizes in points, `put` lays an image down with
/// its top left corner at a pixel. A row of knobs of `cap` on the panel and a nameplate on
/// the grille stand in for the controls
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn preview_stack(
    put: &mut dyn FnMut(&ColorImage, usize, usize),
    top_left: Pos2,
    size: Vec2,
    head_height: f32,
    head: &HeadStyle,
    cab: &CabStyle,
    cap: super::raster::KnobCap,
    ppp: f32,
) {
    use super::raster::{
        grille_image, knob_image, plate_image, screw_image, tolex_image, KNOB_MARGIN,
    };
    let at = |pos: Pos2, margin: f32| {
        (((pos.x - margin) * ppp).round() as usize, ((pos.y - margin) * ppp).round() as usize)
    };
    let mut lay = |image: &ColorImage, pos: Pos2, margin: f32| {
        let (x, y) = at(pos, margin);
        put(image, x, y);
    };
    let plate = |lay: &mut dyn FnMut(&ColorImage, Pos2, f32), rect: Rect, kind: Plate| {
        let (image, m) = plate_image(rect.size(), PLATE_RADIUS, kind, ppp);
        lay(&image, rect.min, m as f32 / ppp);
        let inset = PLATE_SCREW_INSET;
        let screw = 6.0 * PLATE_SCREW_SCALE + 3.0;
        for (corner, slot) in [
            (rect.left_top() + vec2(inset, inset), 35.0_f32),
            (rect.right_top() + vec2(-inset, inset), -50.0),
            (rect.left_bottom() + vec2(inset, -inset), -50.0),
            (rect.right_bottom() + vec2(-inset, -inset), 35.0),
        ] {
            lay(&screw_image(PLATE_SCREW_SCALE, slot.to_radians(), ppp), corner, screw);
        }
    };

    let head_rect = Rect::from_min_size(top_left, vec2(size.x, head_height));
    let faces = head_faces(head_rect, head);
    let body = head_box(head_rect);
    let (image, m) = tolex_image(body.size(), COVER_RADIUS, head.tolex, head.covering, ppp);
    lay(&image, body.min, m as f32 / ppp);
    let handle = Rect::from_center_size(
        pos2(head_rect.center().x, head_rect.top() + HANDLE_HEIGHT / 2.0 + 1.0),
        vec2(HANDLE_WIDTH, HANDLE_HEIGHT),
    );
    lay(&handle_image(handle.size(), ppp), handle.min, HANDLE_MARGIN);
    let grille =
        grille_image(faces.grille.size(), GRILLE_RADIUS, head.grille, head.cloth, &[], ppp);
    lay(&grille, faces.grille.min, 0.0);
    if let Some(stripe) = head.cloth_stripe {
        let band = cloth_stripe(faces.grille);
        lay(&grille_image(band.size(), 0.0, Grille::Silver, stripe, &[], ppp), band.min, 0.0);
    }
    if let Some(piping) = head.piping {
        let piping = piping_image(faces.grille.size(), GRILLE_RADIUS, PIPING_WIDTH, piping, ppp);
        lay(&piping, faces.grille.min, PIPING_MARGIN);
    }
    plate(&mut lay, faces.panel, head.panel);
    let nameplate = Rect::from_center_size(faces.grille.center(), vec2(140.0, 30.0));
    plate(&mut lay, nameplate, head.panel);
    for index in 0..6 {
        let center =
            pos2(faces.panel.left() + 50.0 + index as f32 * 60.0, faces.panel.top() + 34.0);
        lay(&knob_image(20.0, cap, ppp), center, 20.0 + KNOB_MARGIN);
    }
    let jewel = pos2(faces.panel.right() - JEWEL_INSET, faces.panel.center().y);
    lay(
        &jewel_image(JEWEL_RADIUS, head.jewel, true, ppp),
        jewel,
        JEWEL_RADIUS * JEWEL_BEZEL + JEWEL_MARGIN,
    );

    let cab_rect = Rect::from_min_size(
        pos2(top_left.x, head_rect.bottom()),
        vec2(size.x, size.y - head_height),
    );
    let faces = cab_faces(cab_rect, cab);
    let (image, m) = tolex_image(cab_rect.size(), COVER_RADIUS, cab.tolex, cab.covering, ppp);
    lay(&image, cab_rect.min, m as f32 / ppp);
    let cones = cab_cones(cab, faces.grille.size());
    let grille =
        grille_image(faces.grille.size(), GRILLE_RADIUS, cab.grille, cab.cloth, &cones, ppp);
    lay(&grille, faces.grille.min, 0.0);
    if let Some(piping) = cab.piping {
        let piping = piping_image(faces.grille.size(), GRILLE_RADIUS, PIPING_WIDTH, piping, ppp);
        lay(&piping, faces.grille.min, PIPING_MARGIN);
    }
    plate(&mut lay, faces.plate, cab.plate);
    if let Some(metal) = cab.corners {
        for (corner, flip) in box_corners(cab_rect) {
            let reach =
                |flipped: bool| if flipped { CORNER_SIZE + CORNER_MARGIN } else { CORNER_MARGIN };
            let image = corner_image(flip, metal, ppp);
            lay(&image, corner - vec2(reach(flip[0]), reach(flip[1])), 0.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::theme::{INK, SILK};

    fn head_style(grille_height: f32) -> HeadStyle {
        HeadStyle {
            tolex: Tolex::Levant,
            covering: Color32::from_rgb(24, 22, 21),
            piping: Some(Color32::from_rgb(220, 214, 200)),
            grille: Grille::Basketweave,
            cloth: Color32::from_rgb(120, 110, 90),
            cloth_stripe: Some(Color32::from_rgb(200, 160, 70)),
            grille_height,
            panel: Plate::BrushedBrass,
            print: INK,
            panel_stripe: None,
            jewel: Color32::from_rgb(200, 30, 24),
            corners: None,
            tube_glow: None,
            artwork: None,
            baked_layout: None,
        }
    }

    fn cab_style(speakers: Speakers, plate_height: f32) -> CabStyle {
        CabStyle {
            tolex: Tolex::Bronco,
            covering: Color32::from_rgb(24, 22, 21),
            piping: Some(Color32::from_rgb(220, 214, 200)),
            grille: Grille::SaltPepper,
            cloth: Color32::from_rgb(30, 28, 26),
            speakers,
            set_high: false,
            corners: Some(Corners::Chrome),
            plate: Plate::BlackAnodised,
            plate_height,
            print: SILK,
            artwork: None,
            baked_own: false,
            still: false,
        }
    }

    fn rects() -> [Rect; 4] {
        [
            Rect::from_min_size(pos2(10.0, 20.0), vec2(450.0, 180.0)),
            Rect::from_min_size(pos2(0.0, 0.0), vec2(440.0, 480.0)),
            Rect::from_min_size(pos2(5.0, 5.0), vec2(200.0, 120.0)),
            Rect::from_min_size(pos2(0.0, 0.0), vec2(60.0, 40.0)),
        ]
    }

    #[test]
    fn test_head_faces_lie_inside_the_head_and_apart() {
        for rect in rects() {
            for grille_height in [0.0, 40.0, 60.0, 1000.0] {
                let faces = head_faces(rect, &head_style(grille_height));
                for face in [faces.grille, faces.panel] {
                    assert!(rect.contains_rect(face), "{face:?} not in {rect:?}");
                    assert!(face.width() >= 0.0 && face.height() >= 0.0, "{face:?}");
                }
                assert!(faces.grille.bottom() <= faces.panel.top(), "{faces:?}");
                // The handle has its room over the box
                assert!(faces.grille.top() >= rect.top() + HANDLE_HEIGHT);
                assert!(faces.panel.top() <= faces.panel.bottom(), "{faces:?}");
            }
        }
    }

    #[test]
    fn test_cab_faces_lie_inside_the_cabinet_and_apart() {
        for rect in rects() {
            for plate_height in [0.0, 120.0, 1000.0] {
                let faces = cab_faces(rect, &cab_style(Speakers::Four12, plate_height));
                for face in [faces.grille, faces.plate] {
                    assert!(rect.contains_rect(face), "{face:?} not in {rect:?}");
                    assert!(face.width() >= 0.0 && face.height() >= 0.0, "{face:?}");
                }
                assert!(faces.plate.bottom() <= faces.grille.top(), "{faces:?}");
                assert!(faces.grille.top() <= faces.grille.bottom(), "{faces:?}");
            }
        }
    }

    // Under loud sound the cloth in a cabinet's picture moves. What is round it would be seen to
    // jump: Bloom's bright piping and corners, and Sting's chrome and pale wood. Where the cloth
    // is, in the picture's 420 by 420 pixels, is from `scripts/bloom-art.py` and
    // `scripts/sting-art.py`, and the amp shows it 294 points wide and high
    #[test]
    fn test_only_the_cloth_moves_in_the_picture_of_a_cabinet() {
        use crate::ui::artwork::{CAB_BLOOM, CAB_STING};
        let shown = Rect::from_min_size(Pos2::ZERO, Vec2::splat(294.0));
        for (name, art, [left, top, right, bottom]) in [
            ("Bloom", CAB_BLOOM, [26.0, 72.0, 394.0, 376.0]),
            ("Sting", CAB_STING, [31.0, 77.0, 389.0, 371.0]),
        ] {
            let moves = pictured_grille(shown, art);
            let cloth = Rect::from_min_max(pos2(left, top) * 0.7, pos2(right, bottom) * 0.7);
            assert!(cloth.contains_rect(moves), "{name}: {moves:?} is not inside {cloth:?}");
            assert!(moves.area() > 0.75 * cloth.area(), "{name}: only {moves:?} moves");
        }
    }

    // A cabinet without cloth, as Folk's guitar top, is the same picture however loud it is played
    #[test]
    fn test_nothing_moves_in_the_picture_of_a_cabinet_that_stands_still() {
        let shapes = |still: bool, activity: AmpActivity| {
            let style = CabStyle {
                artwork: Some(crate::ui::artwork::CAB_FOLK),
                still,
                ..cab_style(Speakers::One8, 40.0)
            };
            let ctx = nih_plug_egui::egui::Context::default();
            let output = ctx.run(Default::default(), |ctx| {
                nih_plug_egui::egui::CentralPanel::default().show(ctx, |ui| {
                    cabinet_live(
                        ui,
                        Rect::from_min_size(pos2(10.0, 10.0), Vec2::splat(294.0)),
                        &style,
                        activity,
                    );
                });
            });
            output.shapes.len()
        };
        let loud = AmpActivity { level: 1.0, punch: 1.0, thermal: 1.0, phase: 1.0 };
        assert_eq!(shapes(true, loud), shapes(true, AmpActivity::IDLE));
        assert!(shapes(false, loud) > shapes(false, AmpActivity::IDLE));
    }

    #[test]
    fn test_speakers_lie_inside_the_grille_and_apart_for_every_layout() {
        for size in [vec2(418.0, 150.0), vec2(408.0, 300.0), vec2(150.0, 300.0), vec2(80.0, 80.0)] {
            for speakers in SPEAKER_LAYOUTS {
                let cones = speakers.cones(size);
                assert!(!cones.is_empty());
                for cone in &cones {
                    let c = cone.center;
                    assert!(cone.radius > 0.0);
                    assert!(c.x - cone.radius >= 0.0 && c.x + cone.radius <= size.x, "{cone:?}");
                    assert!(c.y - cone.radius >= 0.0 && c.y + cone.radius <= size.y, "{cone:?}");
                }
                for (i, a) in cones.iter().enumerate() {
                    for b in &cones[i + 1..] {
                        assert!((a.center - b.center).length() >= a.radius + b.radius);
                    }
                }
            }
        }
    }

    // A speaker set high stays inside the grille and above the middle of it
    #[test]
    fn test_speakers_set_high_lie_inside_the_grille_and_above_its_middle() {
        for size in [vec2(418.0, 146.0), vec2(150.0, 300.0)] {
            for speakers in SPEAKER_LAYOUTS {
                let style = CabStyle { set_high: true, ..cab_style(speakers, 120.0) };
                let middle = cab_cones(&cab_style(speakers, 120.0), size);
                for (cone, centred) in cab_cones(&style, size).iter().zip(&middle) {
                    assert!(cone.center.y - cone.radius >= 0.0, "{speakers:?}: {cone:?}");
                    assert!(cone.center.y <= centred.center.y, "{speakers:?}: {cone:?}");
                    assert_eq!(cone.radius, centred.radius);
                }
            }
        }
        let size = vec2(418.0, 146.0);
        let high = cab_cones(&CabStyle { set_high: true, ..cab_style(Speakers::One10, 0.0) }, size);
        assert!(high[0].center.y < size.y / 2.0 - 10.0, "{high:?}");
    }

    fn valid(image: &ColorImage) {
        for c in &image.pixels {
            assert!(c.r() <= c.a() && c.g() <= c.a() && c.b() <= c.a(), "{c:?}");
        }
    }

    #[test]
    fn test_furniture_is_valid_premultiplied_and_clear_at_its_corners() {
        let images = [
            piping_image(vec2(100.0, 60.0), 4.0, 2.5, Color32::from_rgb(220, 214, 200), 2.0),
            handle_image(vec2(120.0, 12.0), 2.0),
            jewel_image(6.0, Color32::from_rgb(200, 30, 24), true, 2.0),
            jewel_image(6.0, Color32::from_rgb(200, 30, 24), false, 2.0),
            corner_image([false, false], Corners::Chrome, 2.0),
            corner_image([true, true], Corners::Steel, 2.0),
        ];
        for image in images {
            valid(&image);
            let [w, h] = image.size;
            // The piping's inside is the grille's: it is clear in the middle too
            for (x, y) in [(0, 0), (w - 1, 0), (0, h - 1), (w - 1, h - 1)] {
                assert!(image.pixels[y * w + x].a() < 8, "{:?}", image.pixels[y * w + x]);
            }
        }
    }

    #[test]
    fn test_scaled_jewel_pos_scales_with_head_rect() {
        let layout = BakedLayout {
            knob_x: [106.0, 148.0, 190.0, 231.0, 272.0, 315.0],
            knob_y: 179.0,
            knob_radius: 11.5,
            jack: [65.5, 179.0],
            jewel: [353.5, 179.0],
            plaque_center: [210.0, 92.0],
        };
        let rect = Rect::from_min_size(pos2(100.0, 50.0), vec2(588.0, 330.0));
        let pos = scaled_jewel_pos(rect, &layout);
        let sx = 588.0 / 420.0;
        let sy = 330.0 / 236.0;
        assert!((pos.x - (100.0 + 353.5 * sx)).abs() < 0.01, "pos.x={}", pos.x);
        assert!((pos.y - (50.0 + 179.0 * sy)).abs() < 0.01, "pos.y={}", pos.y);
        // Must sit on the lower control panel, well below the grille
        assert!(pos.y > rect.top() + rect.height() * 0.70, "pos.y={}", pos.y);
    }

    #[test]
    fn test_tube_warmth_is_zero_at_idle_and_smooth() {
        assert_eq!(tube_warmth(AmpActivity::IDLE), 0.0);
        let low = tube_warmth(AmpActivity { level: 0.02, punch: 0.0, thermal: 0.02, phase: 0.0 });
        assert!(low > 0.0 && low < 0.08, "low={low} should ramp smoothly without popping");
        let mid = tube_warmth(AmpActivity { level: 0.4, punch: 0.0, thermal: 0.5, phase: 0.0 });
        let high = tube_warmth(AmpActivity { level: 1.0, punch: 0.0, thermal: 1.0, phase: 0.0 });
        assert!(mid > low && high > mid && (high - 1.0).abs() < 1e-5);
    }

    #[test]
    fn test_baked_grille_rect_stays_above_knobs() {
        let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(588.0, 330.0));
        let sy = rect.height() / 236.0;
        for knob_y in [154.5_f32, 169.0, 179.0, 192.0] {
            let layout = BakedLayout {
                knob_x: [100.0, 140.0, 180.0, 220.0, 260.0, 300.0],
                knob_y,
                knob_radius: 11.5,
                jack: [60.0, knob_y],
                jewel: [355.0, knob_y],
                plaque_center: [210.0, 92.0],
            };
            let grille = baked_grille_rect(rect, &layout);
            assert!(
                grille.bottom() < knob_y * sy - 10.0,
                "knob_y={knob_y}, bottom={}",
                grille.bottom()
            );
            assert!(grille.height() > 50.0);
        }
    }
}

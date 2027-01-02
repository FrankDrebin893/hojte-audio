//! Bespoke artwork: PNG pictures printed on the top face of an enclosure, under the controls.
//!
//! The pictures are files in `assets/art/`, made by `scripts/make-art.py` or by hand (painted,
//! drawn, generated: anything that ends up as an RGBA PNG). A picture is scaled to cover the
//! top face, cut to its rounded corners and kept as a texture. Nothing else knows how it was made.

use nih_plug_egui::egui::{
    epaint::RectShape, Color32, ColorImage, CornerRadius, Painter, Pos2, Rangef, Rect,
    TextureHandle, Vec2,
};

use super::raster::{blit, cached, rounded_box};

/// The artwork of the Pitch Shifter
pub const PITCH_SHIFTER: &[u8] = include_bytes!("../../assets/art/pitch_shifter.png");
/// The artwork of the Drum Synth
pub const DRUMS: &[u8] = include_bytes!("../../assets/art/drums.png");
/// The artwork of the Bass Synth
pub const BASS: &[u8] = include_bytes!("../../assets/art/bass.png");
/// The artwork of the Shimmer Pad
pub const PAD: &[u8] = include_bytes!("../../assets/art/pad.png");
/// The artwork of the Glass Bells
pub const BELLS: &[u8] = include_bytes!("../../assets/art/bells.png");
/// The print of every mini pedal, in neutral inks so that it suits any paint
pub const MINI: &[u8] = include_bytes!("../../assets/art/mini.png");
/// Photorealistic chassis sprites for the amp heads and their OWN cabinets
pub const HEAD_CLEAR: &[u8] = include_bytes!("../../assets/art/amps/head_clear.png");
pub const HEAD_ROAR: &[u8] = include_bytes!("../../assets/art/amps/head_roar.png");
pub const HEAD_THUNDER: &[u8] = include_bytes!("../../assets/art/amps/head_thunder.png");
pub const HEAD_GLOW: &[u8] = include_bytes!("../../assets/art/amps/head_glow.png");
pub const HEAD_SONG: &[u8] = include_bytes!("../../assets/art/amps/head_song.png");
pub const HEAD_RUMBLE: &[u8] = include_bytes!("../../assets/art/amps/head_rumble.png");
pub const HEAD_CRACK: &[u8] = include_bytes!("../../assets/art/amps/head_crack.png");
pub const HEAD_SPARK: &[u8] = include_bytes!("../../assets/art/amps/head_spark.png");
pub const HEAD_SHARP: &[u8] = include_bytes!("../../assets/art/amps/head_sharp.png");
pub const HEAD_EDGE: &[u8] = include_bytes!("../../assets/art/amps/head_edge.png");
pub const HEAD_WOOD: &[u8] = include_bytes!("../../assets/art/amps/head_wood.png");
pub const HEAD_SNAP: &[u8] = include_bytes!("../../assets/art/amps/head_snap.png");
pub const HEAD_FLAT: &[u8] = include_bytes!("../../assets/art/amps/head_flat.png");
pub const HEAD_VELVET: &[u8] = include_bytes!("../../assets/art/amps/head_velvet.png");
pub const HEAD_POCKET: &[u8] = include_bytes!("../../assets/art/amps/head_pocket.png");
pub const HEAD_SOLID: &[u8] = include_bytes!("../../assets/art/amps/head_solid.png");
pub const HEAD_BLOOM: &[u8] = include_bytes!("../../assets/art/amps/head_bloom.png");
pub const HEAD_BLOOM_LIT: &[u8] = include_bytes!("../../assets/art/amps/head_bloom_lit.png");

pub const CAB_CLEAR: &[u8] = include_bytes!("../../assets/art/amps/cab_clear.png");
pub const CAB_ROAR: &[u8] = include_bytes!("../../assets/art/amps/cab_roar.png");
pub const CAB_THUNDER: &[u8] = include_bytes!("../../assets/art/amps/cab_thunder.png");
pub const CAB_GLOW: &[u8] = include_bytes!("../../assets/art/amps/cab_glow.png");
pub const CAB_SONG: &[u8] = include_bytes!("../../assets/art/amps/cab_song.png");
pub const CAB_RUMBLE: &[u8] = include_bytes!("../../assets/art/amps/cab_rumble.png");
pub const CAB_CRACK: &[u8] = include_bytes!("../../assets/art/amps/cab_crack.png");
pub const CAB_SPARK: &[u8] = include_bytes!("../../assets/art/amps/cab_spark.png");
pub const CAB_SHARP: &[u8] = include_bytes!("../../assets/art/amps/cab_sharp.png");
pub const CAB_EDGE: &[u8] = include_bytes!("../../assets/art/amps/cab_edge.png");
pub const CAB_WOOD: &[u8] = include_bytes!("../../assets/art/amps/cab_wood.png");
pub const CAB_SNAP: &[u8] = include_bytes!("../../assets/art/amps/cab_snap.png");
pub const CAB_FLAT: &[u8] = include_bytes!("../../assets/art/amps/cab_flat.png");
pub const CAB_VELVET: &[u8] = include_bytes!("../../assets/art/amps/cab_velvet.png");
pub const CAB_POCKET: &[u8] = include_bytes!("../../assets/art/amps/cab_pocket.png");
pub const CAB_SOLID: &[u8] = include_bytes!("../../assets/art/amps/cab_solid.png");
pub const CAB_BLOOM: &[u8] = include_bytes!("../../assets/art/amps/cab_bloom.png");
pub const CAB_BLOOM_LIT: &[u8] = include_bytes!("../../assets/art/amps/cab_bloom_lit.png");

/// Photorealistic blank stompbox enclosure sprites for all 13 guitar pedals
pub const PEDAL_GATE: &[u8] = include_bytes!("../../assets/art/pedals/pedal_gate.png");
pub const PEDAL_DRIVE: &[u8] = include_bytes!("../../assets/art/pedals/pedal_drive.png");
pub const PEDAL_DELAY: &[u8] = include_bytes!("../../assets/art/pedals/pedal_delay.png");
pub const PEDAL_REVERB: &[u8] = include_bytes!("../../assets/art/pedals/pedal_reverb.png");
pub const PEDAL_COMP: &[u8] = include_bytes!("../../assets/art/pedals/pedal_comp.png");
pub const PEDAL_CHORUS: &[u8] = include_bytes!("../../assets/art/pedals/pedal_chorus.png");
pub const PEDAL_PHASER: &[u8] = include_bytes!("../../assets/art/pedals/pedal_phaser.png");
pub const PEDAL_FLANGER: &[u8] = include_bytes!("../../assets/art/pedals/pedal_flanger.png");
pub const PEDAL_TREMOLO: &[u8] = include_bytes!("../../assets/art/pedals/pedal_tremolo.png");
pub const PEDAL_FUZZ: &[u8] = include_bytes!("../../assets/art/pedals/pedal_fuzz.png");
pub const PEDAL_PITCH: &[u8] = include_bytes!("../../assets/art/pedals/pedal_pitch.png");
pub const PEDAL_EQ: &[u8] = include_bytes!("../../assets/art/pedals/pedal_eq.png");
pub const PEDAL_WAH: &[u8] = include_bytes!("../../assets/art/pedals/pedal_wah.png");

/// Photorealistic studio cabinet sprites for the 17 built-in speaker cabs and the file cab
pub const CAB_1X10_SMALL: &[u8] = include_bytes!("../../assets/art/cabs/cab_1x10_small.png");
pub const CAB_1X12_OPEN: &[u8] = include_bytes!("../../assets/art/cabs/cab_1x12_open.png");
pub const CAB_2X12_OPEN: &[u8] = include_bytes!("../../assets/art/cabs/cab_2x12_open.png");
pub const CAB_4X10_CRISP: &[u8] = include_bytes!("../../assets/art/cabs/cab_4x10_crisp.png");
pub const CAB_4X12_MID: &[u8] = include_bytes!("../../assets/art/cabs/cab_4x12_mid.png");
pub const CAB_4X12_TIGHT: &[u8] = include_bytes!("../../assets/art/cabs/cab_4x12_tight.png");
pub const CAB_1X15_DEEP: &[u8] = include_bytes!("../../assets/art/cabs/cab_1x15_deep.png");
pub const CAB_1X8_TINY: &[u8] = include_bytes!("../../assets/art/cabs/cab_1x8_tiny.png");
pub const CAB_2X12_PUNCH: &[u8] = include_bytes!("../../assets/art/cabs/cab_2x12_punch.png");
pub const CAB_4X12_HEAVY: &[u8] = include_bytes!("../../assets/art/cabs/cab_4x12_heavy.png");
pub const CAB_1X12_CLEAR: &[u8] = include_bytes!("../../assets/art/cabs/cab_1x12_clear.png");
pub const CAB_1X10_SNAP: &[u8] = include_bytes!("../../assets/art/cabs/cab_1x10_snap.png");
pub const CAB_2X12_CHIME: &[u8] = include_bytes!("../../assets/art/cabs/cab_2x12_chime.png");
pub const CAB_FULL_RANGE: &[u8] = include_bytes!("../../assets/art/cabs/cab_full_range.png");
pub const CAB_1X12_CLOSED: &[u8] = include_bytes!("../../assets/art/cabs/cab_1x12_closed.png");
pub const CAB_2X12_VINTAGE: &[u8] = include_bytes!("../../assets/art/cabs/cab_2x12_vintage.png");
pub const CAB_1X12_HUSH: &[u8] = include_bytes!("../../assets/art/cabs/cab_1x12_hush.png");
pub const CAB_FILE_CAB: &[u8] = include_bytes!("../../assets/art/cabs/cab_file_cab.png");

/// The plate of the amp's strip, and the room its rig stands in: a console along a plaster wall.
/// Both are rendered in 3D by `scripts/amp-room.py`, which knows where the editor stands the amps
pub const RACK_STRIP: &[u8] = include_bytes!("../../assets/art/ui/rack_strip.png");
pub const AMP_ROOM: &[u8] = include_bytes!("../../assets/art/ui/amp_room.png");

struct Picture {
    width: usize,
    height: usize,
    /// Straight RGBA, 8 bits
    rgba: Vec<u8>,
}

fn decode(png_bytes: &[u8]) -> Option<Picture> {
    let mut decoder = png::Decoder::new(png_bytes);
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut buffer = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buffer).ok()?;
    let channels = match info.color_type {
        png::ColorType::Rgba => 4,
        png::ColorType::Rgb => 3,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Grayscale => 1,
        png::ColorType::Indexed => return None,
    };
    let (width, height) = (info.width as usize, info.height as usize);
    let mut rgba = Vec::with_capacity(width * height * 4);
    for pixel in buffer[..width * height * channels].chunks_exact(channels) {
        rgba.extend_from_slice(&match channels {
            4 => [pixel[0], pixel[1], pixel[2], pixel[3]],
            3 => [pixel[0], pixel[1], pixel[2], 255],
            2 => [pixel[0], pixel[0], pixel[0], pixel[1]],
            _ => [pixel[0], pixel[0], pixel[0], 255],
        });
    }
    Some(Picture { width, height, rgba })
}

impl Picture {
    /// Bilinear sample at (`x`, `y`) in picture pixels, as premultiplied floats
    fn sample(&self, x: f32, y: f32) -> [f32; 4] {
        let x = (x - 0.5).clamp(0.0, (self.width - 1) as f32);
        let y = (y - 0.5).clamp(0.0, (self.height - 1) as f32);
        let (x0, y0) = (x.floor() as usize, y.floor() as usize);
        let (x1, y1) = ((x0 + 1).min(self.width - 1), (y0 + 1).min(self.height - 1));
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let at = |x: usize, y: usize| {
            let p = &self.rgba[(y * self.width + x) * 4..][..4];
            let a = p[3] as f32 / 255.0;
            [p[0] as f32 * a, p[1] as f32 * a, p[2] as f32 * a, a * 255.0]
        };
        let (a, b, c, d) = (at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1));
        let mut out = [0.0; 4];
        for i in 0..4 {
            let top = a[i] + (b[i] - a[i]) * fx;
            let bottom = c[i] + (d[i] - c[i]) * fx;
            out[i] = top + (bottom - top) * fy;
        }
        out
    }
}

/// The picture scaled to cover `width` x `height` pixels, with its corners cut round
pub fn fit_image(png_bytes: &[u8], width: usize, height: usize, radius: f32) -> ColorImage {
    let mut pixels = vec![Color32::TRANSPARENT; width * height];
    let Some(picture) = decode(png_bytes) else {
        return ColorImage { size: [width, height], pixels };
    };
    // Cover: the picture's shorter side fills the face, the rest is cut off
    let scale = (width as f32 / picture.width as f32).max(height as f32 / picture.height as f32);
    let (offset_x, offset_y) = (
        (picture.width as f32 * scale - width as f32) / 2.0,
        (picture.height as f32 * scale - height as f32) / 2.0,
    );
    let (c, half) =
        ([width as f32 / 2.0, height as f32 / 2.0], [width as f32 / 2.0, height as f32 / 2.0]);
    for y in 0..height {
        for x in 0..width {
            let p = [x as f32 + 0.5, y as f32 + 0.5];
            let cut = (0.5 - rounded_box(p, c, half, radius)).clamp(0.0, 1.0);
            if cut <= 0.0 {
                continue;
            }
            let s = picture.sample((p[0] + offset_x) / scale, (p[1] + offset_y) / scale);
            let channel = |v: f32| (v * cut).round().clamp(0.0, 255.0) as u8;
            let alpha = channel(s[3]);
            pixels[y * width + x] = Color32::from_rgba_premultiplied(
                channel(s[0]).min(alpha),
                channel(s[1]).min(alpha),
                channel(s[2]).min(alpha),
                alpha,
            );
        }
    }
    ColorImage { size: [width, height], pixels }
}

/// Print `png_bytes` over `top`, the top face of an enclosure with corners of `radius`
pub fn paint_art(painter: &Painter, top: Rect, radius: f32, png_bytes: &'static [u8]) {
    let ctx = painter.ctx();
    let ppp = ctx.pixels_per_point();
    let key = (
        "art",
        png_bytes.as_ptr() as usize,
        top.width().to_bits(),
        top.height().to_bits(),
        radius.to_bits(),
        ppp.to_bits(),
    );
    let texture = cached(ctx, key, || {
        let width = (top.width() * ppp).round().max(1.0) as usize;
        let height = (top.height() * ppp).round().max(1.0) as usize;
        fit_image(png_bytes, width, height, radius * ppp)
    });
    blit(painter, &texture, top);
}

fn sprite_texture(ctx: &nih_plug_egui::egui::Context, png_bytes: &'static [u8]) -> TextureHandle {
    let key = ("sprite", png_bytes.as_ptr() as usize, png_bytes.len());
    cached(ctx, key, || sprite_image(png_bytes))
}

/// The tests open hundreds of editors in one process, and decoding their sprites was over half of
/// what those tests took: they keep every sprite once decoded. What a sprite decodes to depends on
/// nothing but its bytes, which are fixed when the program is built
#[cfg(feature = "snapshot")]
fn sprite_image(png_bytes: &'static [u8]) -> std::sync::Arc<ColorImage> {
    use std::collections::HashMap;
    use std::sync::{Arc, LazyLock, Mutex};

    type Decoded = HashMap<(usize, usize), Arc<ColorImage>>;
    static DECODED: LazyLock<Mutex<Decoded>> = LazyLock::new(Default::default);
    let key = (png_bytes.as_ptr() as usize, png_bytes.len());
    let mut decoded = DECODED.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    decoded.entry(key).or_insert_with(|| Arc::new(decode_sprite(png_bytes))).clone()
}

/// An editor decodes a sprite once, into a texture, and does not keep the pixels
#[cfg(not(feature = "snapshot"))]
fn sprite_image(png_bytes: &'static [u8]) -> ColorImage {
    decode_sprite(png_bytes)
}

fn decode_sprite(png_bytes: &[u8]) -> ColorImage {
    let Some(picture) = decode(png_bytes) else {
        return ColorImage { size: [1, 1], pixels: vec![Color32::TRANSPARENT] };
    };
    let mut pixels = Vec::with_capacity(picture.width * picture.height);
    for p in picture.rgba.as_chunks::<4>().0 {
        let a = p[3] as f32 / 255.0;
        let r = (p[0] as f32 * a).round().clamp(0.0, 255.0) as u8;
        let g = (p[1] as f32 * a).round().clamp(0.0, 255.0) as u8;
        let b = (p[2] as f32 * a).round().clamp(0.0, 255.0) as u8;
        pixels.push(Color32::from_rgba_premultiplied(r.min(p[3]), g.min(p[3]), b.min(p[3]), p[3]));
    }
    ColorImage { size: [picture.width, picture.height], pixels }
}

/// How many times smaller than its own pixels a sprite is shown before a halved copy is drawn:
/// a texture is read four pixels at a time, so at three times and more it skips some and the
/// weave of a grille turns to stripes
const SHRUNK: f32 = 3.0;

/// How often a sprite `pixels` wide is halved to be shown `shown` pixels wide
fn halvings(pixels: f32, shown: f32) -> u32 {
    let shrink = pixels / shown.max(1.0);
    if shrink < SHRUNK {
        0
    } else {
        shrink.log2() as u32
    }
}

/// `image` at half its size, each pixel the mean of four
fn halved(image: &ColorImage) -> ColorImage {
    let [width, height] = image.size;
    let size = [(width / 2).max(1), (height / 2).max(1)];
    let mut pixels = Vec::with_capacity(size[0] * size[1]);
    for y in 0..size[1] {
        for x in 0..size[0] {
            let mut sum = [0u32; 4];
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let at = (2 * y + dy).min(height - 1) * width + (2 * x + dx).min(width - 1);
                for (sum, channel) in sum.iter_mut().zip(image.pixels[at].to_array()) {
                    *sum += u32::from(channel);
                }
            }
            let [r, g, b, a] = sum.map(|sum| ((sum + 2) / 4) as u8);
            pixels.push(Color32::from_rgba_premultiplied(r, g, b, a));
        }
    }
    ColorImage { size, pixels }
}

/// A PNG's width, in its header
fn png_width(png_bytes: &[u8]) -> f32 {
    png_bytes
        .get(16..20)
        .and_then(|bytes| bytes.try_into().ok())
        .map_or(0.0, |bytes| u32::from_be_bytes(bytes) as f32)
}

/// Blit a pre-rendered RGBA PNG sprite into `rect`, decoding and caching its texture once. Shown
/// much smaller than it is (a miniature), a smaller copy of it is made and drawn
pub fn paint_sprite(painter: &Painter, rect: Rect, png_bytes: &'static [u8]) {
    let ctx = painter.ctx();
    let scale =
        ctx.layer_transform_to_global(painter.layer_id()).map_or(1.0, |layer| layer.scaling);
    let shown = rect.width() * scale * ctx.pixels_per_point();
    let times = halvings(png_width(png_bytes), shown);
    if times == 0 {
        blit(painter, &sprite_texture(ctx, png_bytes), rect);
        return;
    }
    let key = ("sprite-small", png_bytes.as_ptr() as usize, png_bytes.len(), times);
    let texture = cached(ctx, key, || {
        let mut small = halved(&sprite_image(png_bytes));
        for _ in 1..times {
            small = halved(&small);
        }
        small
    });
    blit(painter, &texture, rect);
}

/// Lay a picture of nothing but light over `rect`: what is there stays, and `strength` (0 to 1) of
/// the light is added to it
pub fn paint_light(painter: &Painter, rect: Rect, png_bytes: &'static [u8], strength: f32) {
    let level = (strength.clamp(0.0, 1.0) * 255.0).round() as u8;
    if level == 0 {
        return;
    }
    let texture = sprite_texture(painter.ctx(), png_bytes);
    let whole = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    // Without alpha it covers nothing of what is under it
    let light = Color32::from_rgba_premultiplied(level, level, level, 0);
    painter.image(texture.id(), rect, whole, light);
}

/// The part `source` of a picture (in its pixels) laid on `rect`, its corners cut round by
/// `radius` and every pixel dimmed by `tint` (white leaves it as it is)
pub fn paint_part(
    painter: &Painter,
    rect: Rect,
    radius: impl Into<CornerRadius>,
    png_bytes: &'static [u8],
    source: Rect,
    tint: Color32,
) {
    let texture = sprite_texture(painter.ctx(), png_bytes);
    let size = texture.size_vec2();
    let share = |at: Pos2| Pos2::new(at.x / size.x, at.y / size.y);
    let uv = Rect::from_min_max(share(source.min), share(source.max));
    painter.add(RectShape::filled(rect, radius, tint).with_texture(texture.id(), uv));
}

/// How far out from the ends of a room's picture its shade has nearly its full depth
const SHADE_REACH: f32 = 1200.0;
/// The part of a room's picture, up from its foot, over which it fades into the colour under it
const ROOM_FADE: f32 = 0.25;

/// Paint a picture of a room behind a rig: at its own size with its top edge along the top of
/// `rect` and its middle over `rect`'s, so what stands in the room keeps its place however wide the
/// window is. Wider than the picture, the room goes on as its own reflection, seen through the
/// outer `margin` at each end, which holds nothing but wall and floor. Under the picture's foot it
/// is `under`, which the picture fades into
pub fn paint_room(
    painter: &Painter,
    rect: Rect,
    png_bytes: &'static [u8],
    margin: f32,
    under: Color32,
) {
    use nih_plug_egui::egui::{Mesh, Shape};
    let texture = sprite_texture(painter.ctx(), png_bytes);
    let size = texture.size_vec2();
    let picture = Rect::from_min_size(Pos2::new(rect.center().x - size.x / 2.0, rect.top()), size);
    painter.rect_filled(rect, 0.0, under);
    let mut mesh = Mesh::with_texture(texture.id());
    for (place, columns) in room_tiles(picture, rect.x_range(), margin) {
        let uv = Rect::from_x_y_ranges(0.0..=1.0, 0.0..=1.0)
            .with_min_x(columns[0])
            .with_max_x(columns[1]);
        mesh.add_rect_with_uv(place, uv, Color32::WHITE);
    }
    painter.add(Shape::mesh(mesh));
    // The room falls into shade once over the whole window, from where its repeated ends begin
    let mut shade = Mesh::default();
    for (edge, away) in [(picture.left() + margin, -1.0), (picture.right() - margin, 1.0)] {
        let first = shade.vertices.len() as u32;
        for (step, alpha) in [(0.0, 0), (0.4, 5), (1.0, 14), (4.0, 36)] {
            let x = edge + away * step * SHADE_REACH;
            shade.colored_vertex(Pos2::new(x, rect.top()), Color32::from_black_alpha(alpha));
            shade.colored_vertex(Pos2::new(x, rect.bottom()), Color32::from_black_alpha(alpha));
        }
        for at in (first..first + 6).step_by(2) {
            shade.add_triangle(at, at + 1, at + 2);
            shade.add_triangle(at + 1, at + 2, at + 3);
        }
    }
    painter.add(Shape::mesh(shade));
    // Into that colour towards the picture's foot, only where the window is that high
    let foot = picture.bottom();
    let mut fade = Mesh::default();
    for (y, color) in [(foot - size.y * ROOM_FADE, Color32::TRANSPARENT), (foot, under)] {
        fade.colored_vertex(Pos2::new(rect.left(), y), color);
        fade.colored_vertex(Pos2::new(rect.right(), y), color);
    }
    fade.add_triangle(0, 1, 2);
    fade.add_triangle(1, 2, 3);
    painter.add(Shape::mesh(fade));
}

/// The pieces a room over `reach` is painted in, each with the columns of the picture it shows (0
/// to 1, the first larger than the second where it is seen in reverse): the picture, then its outer
/// `margin` turned over at each end and back again until `reach` is covered. Each piece starts on
/// the column the last one ended on
fn room_tiles(picture: Rect, reach: Rangef, margin: f32) -> Vec<(Rect, [f32; 2])> {
    let share = margin / picture.width();
    let mut tiles = vec![(picture, [0.0, 1.0])];
    let (mut left, mut right) = (picture.left(), picture.right());
    // From the end of the picture inwards, and then outwards again
    let mut from = 0.0;
    while left > reach.min || right < reach.max {
        let to = share - from;
        let rows = picture.y_range();
        tiles.push((Rect::from_x_y_ranges(left - margin..=left, rows), [to, from]));
        tiles.push((Rect::from_x_y_ranges(right..=right + margin, rows), [1.0 - from, 1.0 - to]));
        left -= margin;
        right += margin;
        from = to;
    }
    tiles
}

/// The shadow a thing throws where it stands: `alpha` deep inside `rect`, fading over `soft` to
/// either side of its edges. It may be flatter than it is soft, where egui's own `Shadow` lays its
/// corners over each other and shows dark lines
pub fn paint_contact_shadow(painter: &Painter, rect: Rect, soft: f32, alpha: u8) {
    use nih_plug_egui::egui::{Mesh, Shape};
    const STEPS: usize = 8;
    // Lines across the fade at both ends of a side, and how deep the shadow is on each
    let lines = |low: f32, high: f32| -> Vec<(f32, f32)> {
        let rise = |at: f32| {
            let t = (at / (2.0 * soft) + 0.5).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        let middle = (low + high) / 2.0;
        let start = low - soft;
        let first = (0..=STEPS)
            .map(|step| start + (middle.min(low + soft) - start) * step as f32 / STEPS as f32);
        let half: Vec<f32> = first.collect();
        let other = half.iter().rev().map(|at| low + high - at);
        half.iter().copied().chain(other).map(|at| (at, rise(at - low) * rise(high - at))).collect()
    };
    let (columns, rows) = (lines(rect.left(), rect.right()), lines(rect.top(), rect.bottom()));
    let mut mesh = Mesh::default();
    for (y, down) in &rows {
        for (x, across) in &columns {
            let color = Color32::from_black_alpha((f32::from(alpha) * down * across) as u8);
            mesh.colored_vertex(Pos2::new(*x, *y), color);
        }
    }
    let wide = columns.len() as u32;
    for row in 0..rows.len() as u32 - 1 {
        for column in 0..wide - 1 {
            let at = row * wide + column;
            mesh.add_triangle(at, at + 1, at + wide);
            mesh.add_triangle(at + 1, at + wide, at + wide + 1);
        }
    }
    painter.add(Shape::mesh(mesh));
}

/// The reflection of a sprite drawn in `rect` in the polished top it stands on: upside down from
/// `floor` down, gone `depth` further on
pub fn paint_reflection(
    painter: &Painter,
    rect: Rect,
    png_bytes: &'static [u8],
    floor: f32,
    depth: f32,
    strength: u8,
) {
    use nih_plug_egui::egui::{epaint::Vertex, Mesh, Shape};
    let texture = sprite_texture(painter.ctx(), png_bytes);
    let foot = (floor - rect.top()) / rect.height();
    let mut mesh = Mesh::with_texture(texture.id());
    for (y, v, alpha) in [(floor, foot, strength), (floor + depth, foot - depth / rect.height(), 0)]
    {
        for (x, u) in [(rect.left(), 0.0), (rect.right(), 1.0)] {
            let color = Color32::from_white_alpha(alpha);
            mesh.vertices.push(Vertex { pos: Pos2::new(x, y), uv: Pos2::new(u, v), color });
        }
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 2, 3);
    painter.add(Shape::mesh(mesh));
}

/// Blit a pre-rendered RGBA PNG sprite clipped to `clip_rect` with `offset` and `scale` around `clip_rect`'s centre.
pub fn paint_sprite_region_shifted(
    painter: &Painter,
    rect: Rect,
    clip_rect: Rect,
    png_bytes: &'static [u8],
    offset: Vec2,
    scale: f32,
) {
    let texture = sprite_texture(painter.ctx(), png_bytes);
    let clipped = painter.with_clip_rect(clip_rect);
    let center = clip_rect.center();
    let dest = Rect::from_min_max(
        center + (rect.min - center) * scale + offset,
        center + (rect.max - center) * scale + offset,
    );
    blit(&clipped, &texture, dest);
}

/// Normalized visible opaque bounds `[min_x, min_y, max_x, max_y]` (`alpha > 80`) of a sprite.
/// Cached once per embedded PNG slice so sprites with transparent padding sit flush on shelves.
pub fn sprite_opaque_bounds(png_bytes: &'static [u8]) -> [f32; 4] {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};

    type OpaqueBoundsCache = Mutex<HashMap<(usize, usize), [f32; 4]>>;
    static CACHE: OnceLock<OpaqueBoundsCache> = OnceLock::new();
    let map = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let key = (png_bytes.as_ptr() as usize, png_bytes.len());
    if let Some(&cached_bounds) = map.lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
        return cached_bounds;
    }

    let bounds = decode(png_bytes)
        .and_then(|pic| {
            let (w, h) = (pic.width, pic.height);
            let (mut min_x, mut min_y, mut max_x, mut max_y) = (w, h, 0usize, 0usize);
            for y in 0..h {
                for x in 0..w {
                    if pic.rgba[(y * w + x) * 4 + 3] > 80 {
                        min_x = min_x.min(x);
                        min_y = min_y.min(y);
                        max_x = max_x.max(x);
                        max_y = max_y.max(y);
                    }
                }
            }
            (min_x <= max_x && min_y <= max_y).then(|| {
                [
                    (min_x as f32 / w as f32).clamp(0.0, 1.0),
                    (min_y as f32 / h as f32).clamp(0.0, 1.0),
                    ((max_x + 1) as f32 / w as f32).clamp(0.0, 1.0),
                    ((max_y + 1) as f32 / h as f32).clamp(0.0, 1.0),
                ]
            })
        })
        .unwrap_or([0.0, 0.0, 1.0, 1.0]);

    map.lock().unwrap_or_else(|e| e.into_inner()).insert(key, bounds);
    bounds
}

#[cfg(test)]
mod tests {
    use super::*;

    // A sprite shown near its own size is drawn as it is, and a miniature from a copy that is
    // less than three times as large as it is shown
    #[test]
    fn test_a_miniature_is_drawn_from_a_copy_near_its_size() {
        assert_eq!(halvings(1200.0, 1200.0), 0);
        assert_eq!(halvings(1200.0, 500.0), 0);
        for shown in [30.0, 64.0, 96.0, 200.0, 399.0] {
            let times = halvings(1200.0, shown);
            let shrink = 1200.0 / 2.0_f32.powi(times as i32) / shown;
            assert!(times > 0 && (1.0..2.0).contains(&shrink), "{shown}: {times}, {shrink}");
        }
    }

    // Each pixel of a halved image is the mean of four, and an odd edge is not read past
    #[test]
    fn test_a_halved_image_is_the_mean_of_its_pixels() {
        let gray = |level| Color32::from_rgb(level, level, level);
        let pixels = vec![gray(0), gray(100), gray(40), gray(100), gray(200), gray(80)];
        let small = halved(&ColorImage { size: [3, 2], pixels });
        assert_eq!(small.size, [1, 1]);
        assert_eq!(small.pixels, [gray(100)]);
        let line = halved(&ColorImage { size: [1, 3], pixels: vec![gray(10), gray(20), gray(90)] });
        assert_eq!((line.size, line.pixels), ([1, 1], vec![gray(15)]));
    }

    // The width in a PNG's header is that of the picture in it
    #[test]
    fn test_a_pngs_width_is_read_from_its_header() {
        for png in [HEAD_ROAR, CAB_ROAR, AMP_ROOM] {
            assert_eq!(png_width(png) as usize, decode(png).unwrap().width);
        }
        assert_eq!(png_width(&[1, 2, 3]), 0.0);
    }

    // A window wider than the picture of the room shows no seam and no gap: the pieces cover it
    // from end to end, and where two meet they show the same column of the picture
    #[test]
    fn test_a_room_goes_on_past_its_picture_without_a_seam() {
        for width in [2600.0, 3600.0, 3601.0, 5800.0, 9000.0] {
            let picture = Rect::from_min_size(
                Pos2::new(width / 2.0 - 1800.0, 0.0),
                Vec2::new(3600.0, 1400.0),
            );
            let mut tiles = room_tiles(picture, Rangef::new(0.0, width), 380.0);
            tiles.sort_by(|(a, _), (b, _)| a.left().total_cmp(&b.left()));
            assert!(tiles[0].0.left() <= 0.0, "{width}: bare at the left");
            assert!(tiles[tiles.len() - 1].0.right() >= width, "{width}: bare at the right");
            for pair in tiles.windows(2) {
                let ((a, shown_a), (b, shown_b)) = (pair[0], pair[1]);
                assert!(
                    (a.right() - b.left()).abs() < 0.01,
                    "{width}: a gap between {a:?} and {b:?}"
                );
                assert!((shown_a[1] - shown_b[0]).abs() < 1e-5, "{width}: a seam at {}", b.left());
            }
        }
    }

    /// Every `.png` under `dir`, as a path relative to `assets/art/` with `/` separators.
    fn pictures_in(dir: &std::path::Path, prefix: &str, found: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).expect("assets/art is readable") {
            let entry = entry.expect("a directory entry");
            let name = entry.file_name().to_string_lossy().into_owned();
            if entry.path().is_dir() {
                pictures_in(&entry.path(), &format!("{prefix}{name}/"), found);
            } else if name.ends_with(".png") {
                found.push(format!("{prefix}{name}"));
            }
        }
    }

    #[test]
    fn test_every_picture_is_used() {
        // The code above this module only: the test's own strings do not count as a use
        let source = include_str!("artwork.rs");
        let source = source.split("#[cfg(test)]").next().expect("the source");
        let art = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/art");
        let mut files = Vec::new();
        pictures_in(&art, "", &mut files);
        let unused: Vec<&String> =
            files.iter().filter(|file| !source.contains(&format!("assets/art/{file}\""))).collect();
        assert!(
            unused.is_empty(),
            "pictures in assets/art that artwork.rs does not name: {unused:?}"
        );
        let named = source.split("assets/art/").skip(1).filter_map(|rest| {
            let end = rest.find(".png")? + ".png".len();
            Some(&rest[..end]).filter(|name| !name.contains(['"', ' ', '\n']))
        });
        let missing: Vec<&str> = named.filter(|name| !files.iter().any(|f| f == name)).collect();
        assert!(
            missing.is_empty(),
            "pictures artwork.rs names that are not in assets/art: {missing:?}"
        );
    }

    #[test]
    fn test_art_decodes_and_is_mostly_clear_in_the_middle() {
        for art in [PITCH_SHIFTER, DRUMS, BASS, PAD, BELLS, MINI] {
            let picture = decode(art).expect("the PNG decodes");
            assert!(picture.width >= 400 && picture.height >= 300);
            let alpha_at = |x: usize, y: usize| picture.rgba[(y * picture.width + x) * 4 + 3];
            let middle: u32 = (0..8)
                .map(|i| alpha_at(picture.width / 2 + i, picture.height / 2 + i) as u32)
                .sum();
            assert!(middle / 8 < 40, "the middle is for the controls");
        }
    }

    #[test]
    fn test_art_is_cut_to_the_rounded_corners() {
        let image = fit_image(DRUMS, 400, 150, 24.0);
        assert_eq!(image.pixels[0], Color32::TRANSPARENT);
        assert!(image.pixels.iter().any(|pixel| pixel.a() > 0));
    }

    #[test]
    fn test_a_picture_that_does_not_decode_leaves_the_face_bare() {
        let image = fit_image(b"not a png", 20, 10, 4.0);
        assert!(image.pixels.iter().all(|pixel| *pixel == Color32::TRANSPARENT));
    }

    #[test]
    fn test_sprite_opaque_bounds_detects_transparent_padding() {
        let glow = sprite_opaque_bounds(CAB_GLOW);
        let thunder = sprite_opaque_bounds(CAB_THUNDER);
        assert!(glow[3] < 0.92, "expected CAB_GLOW bottom padding, got {glow:?}");
        assert!(thunder[3] > 0.98, "expected CAB_THUNDER flush bottom, got {thunder:?}");
    }

    /// Writes the lit box with its art as raw RGB (width, height, pixels) to `ART_PREVIEW`
    #[test]
    #[ignore]
    fn preview() {
        use crate::ui::raster::box_image;
        use nih_plug_egui::egui::vec2;
        let Ok(path) = std::env::var("ART_PREVIEW") else { return };
        let (ppp, size) = (1.0, vec2(960.0, 354.0));
        let (base, margin) = box_image(size, 24.0, 5.0, crate::ui::theme::PAINT_OXBLOOD, ppp);
        let art = fit_image(DRUMS, size.x as usize, size.y as usize - 5, 24.0);
        let (w, h) = (base.size[0], base.size[1]);
        let mut out = Vec::new();
        out.extend((w as u32).to_le_bytes());
        out.extend((h as u32).to_le_bytes());
        for y in 0..h {
            for x in 0..w {
                let b = base.pixels[y * w + x];
                let (ax, ay) = (x as isize - margin as isize, y as isize - margin as isize);
                let a = if ax >= 0
                    && ay >= 0
                    && (ax as usize) < art.size[0]
                    && (ay as usize) < art.size[1]
                {
                    art.pixels[ay as usize * art.size[0] + ax as usize]
                } else {
                    Color32::TRANSPARENT
                };
                let k = 1.0 - a.a() as f32 / 255.0;
                let ch = |b: u8, a: u8| {
                    (a as f32 + b as f32 * k + 18.0 * (1.0 - b as f32 / 255.0).max(0.0) * 0.0) as u8
                };
                out.extend([ch(b.r(), a.r()), ch(b.g(), a.g()), ch(b.b(), a.b())]);
            }
        }
        std::fs::write(path, out).unwrap();
    }
}

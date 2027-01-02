//! What each amp's head and each cabinet looks like. The sound of an amp is in `amp/model.rs`;
//! its look is here, one `Look` per amp in the order of `Amp::ALL`, so stepping to another amp
//! changes the head at once. The cabinet under it looks as the cabinet that plays (`cab_look`).
//! All our own designs: no maker's logo, script or plate shape.

use nih_plug_egui::egui::Color32;
use suite_common::ui::artwork;
use suite_common::ui::theme::{INK, SILK};
use suite_common::ui::{
    BakedLayout, CabStyle, Corners, Grille, HeadStyle, KnobCap, Plate, Speakers, Tolex, TubeGlow,
};

use crate::amp::model::SPEAKERS;
use crate::cab_stage::CabStatus;
use crate::user_cab;
use crate::Amp;

/// How tall the grille across the top of a head drawn by code is (one with a picture has its own):
/// nearly two thirds of the box of a head in its lane, as on the pictures, which leaves the panel
/// room for its one line of knobs and the lane's name
pub(crate) const GRILLE_HEIGHT: f32 = 186.0;

/// An amp's head, and the caps of the knobs on its panel
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Look {
    pub(crate) head: HeadStyle,
    pub(crate) knobs: KnobCap,
}

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

const PILOT_RED: Color32 = rgb(214, 36, 28);
const PILOT_AMBER: Color32 = rgb(236, 150, 40);
const PILOT_GREEN: Color32 = rgb(60, 214, 92);
const PILOT_ROSE: Color32 = rgb(232, 92, 150);
// Bloom's metal and its cloth
const ROSE_GOLD: Color32 = rgb(222, 160, 134);
const PURPLE_CLOTH: Color32 = rgb(112, 62, 150);
// Sting's wood and its cloth
const PALE_ASH: Color32 = rgb(232, 218, 184);
const BLACK_CLOTH: Color32 = rgb(52, 46, 41);

/// The looks, in the order of `Amp::ALL`
const LOOKS: [Look; 19] = [
    // Clear: ivory, a wheat cloth with a fine gold thread, a chrome panel and chrome knobs
    Look {
        head: HeadStyle {
            tolex: Tolex::Smooth,
            covering: rgb(226, 216, 190),
            piping: None,
            grille: Grille::Silver,
            cloth: rgb(196, 168, 112),
            cloth_stripe: None,
            grille_height: GRILLE_HEIGHT,
            panel: Plate::BrushedChrome,
            print: INK,
            panel_stripe: None,
            jewel: PILOT_RED,
            corners: None,
            tube_glow: Some(TubeGlow {
                color: rgb(255, 148, 56),
                tubes_x: &[],
                tube_y: 0.46,
                intensity: 0.34,
                plaque_mask: Some([210.0, 92.0, 114.0, 31.0]),
            }),
            artwork: Some(artwork::HEAD_CLEAR),
            baked_layout: Some(BakedLayout {
                knob_x: [106.0, 148.0, 190.0, 231.0, 272.0, 315.0],
                knob_y: 179.0,
                knob_radius: 11.5,
                jack: [63.5, 176.2],
                jewel: [353.5, 179.0],
                plaque_center: [210.0, 92.0],
            }),
        },
        knobs: KnobCap::ChromeSkirt,
    },
    // Roar: black, a salt-and-pepper basketweave piped in white, a brass panel and gold tops
    Look {
        head: HeadStyle {
            tolex: Tolex::Levant,
            covering: rgb(26, 24, 23),
            piping: Some(rgb(226, 222, 212)),
            grille: Grille::Basketweave,
            cloth: rgb(128, 124, 116),
            cloth_stripe: None,
            grille_height: GRILLE_HEIGHT,
            panel: Plate::BrushedBrass,
            print: INK,
            panel_stripe: None,
            jewel: PILOT_RED,
            corners: Some(Corners::Chrome),
            tube_glow: Some(TubeGlow {
                color: rgb(255, 136, 42),
                tubes_x: &[],
                tube_y: 0.46,
                intensity: 0.48,
                plaque_mask: Some([210.0, 92.0, 114.0, 31.0]),
            }),
            artwork: Some(artwork::HEAD_ROAR),
            baked_layout: Some(BakedLayout {
                knob_x: [107.0, 148.0, 191.0, 232.0, 274.5, 316.5],
                knob_y: 181.0,
                knob_radius: 11.5,
                jack: [64.0, 179.2],
                jewel: [353.5, 181.0],
                plaque_center: [210.0, 92.0],
            }),
        },
        knobs: KnobCap::GoldTop,
    },
    // Thunder: black, perforated steel piped in red, a black panel with one red line, and the
    // pedals' black fluted knobs
    Look {
        head: HeadStyle {
            tolex: Tolex::Bronco,
            covering: rgb(24, 22, 21),
            piping: Some(rgb(184, 30, 26)),
            grille: Grille::Mesh,
            cloth: rgb(150, 150, 148),
            cloth_stripe: None,
            grille_height: GRILLE_HEIGHT,
            panel: Plate::BlackAnodised,
            print: SILK,
            panel_stripe: Some(rgb(196, 34, 28)),
            jewel: PILOT_RED,
            corners: Some(Corners::Steel),
            tube_glow: Some(TubeGlow {
                color: rgb(255, 128, 38),
                tubes_x: &[0.265, 0.320, 0.435, 0.530, 0.625, 0.725],
                tube_y: 0.525,
                intensity: 0.95,
                plaque_mask: Some([210.0, 104.0, 147.0, 33.0]),
            }),
            artwork: Some(artwork::HEAD_THUNDER),
            baked_layout: Some(BakedLayout {
                knob_x: [96.0, 142.25, 188.25, 234.5, 280.5, 326.5],
                knob_y: 192.0,
                knob_radius: 14.5,
                jack: [50.9, 188.1],
                jewel: [374.6, 192.1],
                plaque_center: [210.0, 104.0],
            }),
        },
        knobs: KnobCap::MachinedDark,
    },
    // Glow: lacquered tweed, an oxblood-brown cloth with a gold stripe, a dark wood panel and
    // cream chicken-heads
    Look {
        head: HeadStyle {
            tolex: Tolex::Tweed,
            covering: rgb(198, 172, 122),
            piping: None,
            grille: Grille::Wheat,
            cloth: rgb(104, 44, 34),
            cloth_stripe: Some(rgb(204, 164, 76)),
            grille_height: GRILLE_HEIGHT,
            panel: Plate::DarkWood,
            print: SILK,
            panel_stripe: None,
            jewel: PILOT_AMBER,
            corners: None,
            tube_glow: Some(TubeGlow {
                color: rgb(255, 136, 42),
                tubes_x: &[],
                tube_y: 0.46,
                intensity: 0.52,
                plaque_mask: Some([210.0, 92.0, 98.0, 26.0]),
            }),
            artwork: Some(artwork::HEAD_GLOW),
            baked_layout: Some(BakedLayout {
                knob_x: [99.0, 143.0, 186.5, 230.5, 274.5, 318.0],
                knob_y: 176.5,
                knob_radius: 11.5,
                jack: [60.5, 184.2],
                jewel: [355.5, 176.5],
                plaque_center: [210.0, 92.0],
            }),
        },
        knobs: KnobCap::CreamChickenHead,
    },
    // Song: deep blue smooth vinyl piped in silver, a salt-and-pepper cloth, a brass panel and
    // black chicken-heads
    Look {
        head: HeadStyle {
            tolex: Tolex::Smooth,
            covering: rgb(24, 40, 78),
            piping: Some(rgb(200, 198, 190)),
            grille: Grille::SaltPepper,
            cloth: rgb(150, 148, 144),
            cloth_stripe: None,
            grille_height: GRILLE_HEIGHT,
            panel: Plate::BrushedBrass,
            print: INK,
            panel_stripe: None,
            jewel: PILOT_AMBER,
            corners: None,
            tube_glow: Some(TubeGlow {
                color: rgb(255, 148, 56),
                tubes_x: &[],
                tube_y: 0.46,
                intensity: 0.38,
                plaque_mask: Some([210.0, 92.0, 88.0, 31.0]),
            }),
            artwork: Some(artwork::HEAD_SONG),
            baked_layout: Some(BakedLayout {
                knob_x: [102.0, 146.5, 189.5, 234.0, 278.0, 322.0],
                knob_y: 172.0,
                knob_radius: 11.5,
                jack: [59.5, 179.8],
                jewel: [357.0, 172.0],
                plaque_center: [210.0, 92.0],
            }),
        },
        knobs: KnobCap::ChickenHead,
    },
    // Rumble: dark green coarse vinyl, black felt, a dark wood panel and gold-topped knobs
    Look {
        head: HeadStyle {
            tolex: Tolex::Bronco,
            covering: rgb(28, 52, 40),
            piping: None,
            grille: Grille::Felt,
            cloth: rgb(30, 30, 32),
            cloth_stripe: None,
            grille_height: GRILLE_HEIGHT,
            panel: Plate::DarkWood,
            print: SILK,
            panel_stripe: None,
            jewel: PILOT_RED,
            corners: Some(Corners::Steel),
            tube_glow: Some(TubeGlow {
                color: rgb(255, 124, 38),
                tubes_x: &[0.335, 0.440, 0.555, 0.650],
                tube_y: 0.505,
                intensity: 0.78,
                plaque_mask: Some([210.0, 92.0, 117.0, 32.0]),
            }),
            artwork: Some(artwork::HEAD_RUMBLE),
            baked_layout: Some(BakedLayout {
                knob_x: [105.0, 146.5, 188.0, 230.0, 272.0, 314.5],
                knob_y: 168.0,
                knob_radius: 11.5,
                jack: [65.0, 168.0],
                jewel: [352.5, 168.0],
                plaque_center: [210.0, 92.0],
            }),
        },
        knobs: KnobCap::GoldTop,
    },
    // Crack: cream coarse vinyl, a gold-wheat cloth, a brass panel and black chicken-heads
    Look {
        head: HeadStyle {
            tolex: Tolex::Levant,
            covering: rgb(232, 218, 176),
            piping: None,
            grille: Grille::Wheat,
            cloth: rgb(188, 154, 84),
            cloth_stripe: None,
            grille_height: GRILLE_HEIGHT,
            panel: Plate::BrushedBrass,
            print: INK,
            panel_stripe: None,
            jewel: PILOT_AMBER,
            corners: None,
            tube_glow: Some(TubeGlow {
                color: rgb(255, 148, 56),
                tubes_x: &[],
                tube_y: 0.46,
                intensity: 0.36,
                plaque_mask: Some([210.0, 92.0, 102.0, 32.0]),
            }),
            artwork: Some(artwork::HEAD_CRACK),
            baked_layout: Some(BakedLayout {
                knob_x: [107.5, 149.0, 190.5, 232.0, 274.0, 315.5],
                knob_y: 168.0,
                knob_radius: 11.5,
                jack: [65.5, 168.0],
                jewel: [355.0, 168.0],
                plaque_center: [210.0, 92.0],
            }),
        },
        knobs: KnobCap::ChickenHead,
    },
    // Spark: brown tweed, a tan basketweave, a chrome panel and black chicken-heads
    Look {
        head: HeadStyle {
            tolex: Tolex::Tweed,
            covering: rgb(132, 94, 62),
            piping: None,
            grille: Grille::Basketweave,
            cloth: rgb(178, 150, 104),
            cloth_stripe: None,
            grille_height: GRILLE_HEIGHT,
            panel: Plate::BrushedChrome,
            print: INK,
            panel_stripe: None,
            jewel: PILOT_AMBER,
            corners: None,
            tube_glow: Some(TubeGlow {
                color: rgb(255, 148, 56),
                tubes_x: &[],
                tube_y: 0.46,
                intensity: 0.38,
                plaque_mask: Some([210.0, 92.0, 106.0, 31.0]),
            }),
            artwork: Some(artwork::HEAD_SPARK),
            baked_layout: Some(BakedLayout {
                knob_x: [99.0, 143.5, 187.0, 231.5, 276.0, 320.5],
                knob_y: 169.0,
                knob_radius: 11.5,
                jack: [54.7, 167.8],
                jewel: [365.5, 169.0],
                plaque_center: [210.0, 92.0],
            }),
        },
        knobs: KnobCap::ChickenHead,
    },
    // Sharp: black smooth vinyl with one white line, perforated steel, a chrome panel and the
    // pedals' black fluted knobs
    Look {
        head: HeadStyle {
            tolex: Tolex::Smooth,
            covering: rgb(18, 18, 20),
            piping: Some(rgb(236, 234, 228)),
            grille: Grille::Mesh,
            cloth: rgb(150, 150, 148),
            cloth_stripe: None,
            grille_height: GRILLE_HEIGHT,
            panel: Plate::BrushedChrome,
            print: INK,
            panel_stripe: None,
            jewel: PILOT_RED,
            corners: Some(Corners::Chrome),
            tube_glow: Some(TubeGlow {
                color: rgb(255, 138, 48),
                tubes_x: &[0.295, 0.375, 0.455, 0.550, 0.640],
                tube_y: 0.505,
                intensity: 0.90,
                plaque_mask: Some([210.0, 92.0, 108.0, 30.0]),
            }),
            artwork: Some(artwork::HEAD_SHARP),
            baked_layout: Some(BakedLayout {
                knob_x: [96.5, 141.0, 185.5, 230.0, 274.5, 319.0],
                knob_y: 169.0,
                knob_radius: 11.5,
                jack: [53.2, 167.8],
                jewel: [364.0, 169.0],
                plaque_center: [210.0, 92.0],
            }),
        },
        knobs: KnobCap::Fluted,
    },
    // Edge: dark red coarse vinyl, black felt, a black panel and cream chicken-heads
    Look {
        head: HeadStyle {
            tolex: Tolex::Levant,
            covering: rgb(98, 22, 26),
            piping: None,
            grille: Grille::Felt,
            cloth: rgb(30, 30, 32),
            cloth_stripe: None,
            grille_height: GRILLE_HEIGHT,
            panel: Plate::BlackAnodised,
            print: SILK,
            panel_stripe: None,
            jewel: PILOT_RED,
            corners: Some(Corners::Steel),
            tube_glow: Some(TubeGlow {
                color: rgb(255, 114, 34),
                tubes_x: &[0.365, 0.445, 0.545, 0.635],
                tube_y: 0.485,
                intensity: 0.75,
                plaque_mask: Some([210.0, 92.0, 91.0, 28.0]),
            }),
            artwork: Some(artwork::HEAD_EDGE),
            baked_layout: Some(BakedLayout {
                knob_x: [107.0, 148.0, 188.5, 229.0, 270.0, 311.0],
                knob_y: 169.0,
                knob_radius: 11.5,
                jack: [66.5, 169.0],
                jewel: [352.0, 169.0],
                plaque_center: [210.0, 92.0],
            }),
        },
        knobs: KnobCap::CreamChickenHead,
    },
    // Wood: the honey of a spruce top, smooth, a dark brown cloth, a dark wood panel and gold tops
    Look {
        head: HeadStyle {
            tolex: Tolex::Smooth,
            covering: rgb(204, 156, 92),
            piping: None,
            grille: Grille::Wheat,
            cloth: rgb(84, 56, 36),
            cloth_stripe: None,
            grille_height: GRILLE_HEIGHT,
            panel: Plate::DarkWood,
            print: SILK,
            panel_stripe: None,
            jewel: PILOT_AMBER,
            corners: None,
            tube_glow: None,
            artwork: Some(artwork::HEAD_WOOD),
            baked_layout: Some(BakedLayout {
                knob_x: [104.5, 147.5, 190.0, 232.5, 275.0, 317.5],
                knob_y: 169.5,
                knob_radius: 11.5,
                jack: [63.5, 169.5],
                jewel: [356.5, 169.5],
                plaque_center: [210.0, 92.0],
            }),
        },
        knobs: KnobCap::GoldTop,
    },
    // Snap: butterscotch smooth vinyl, a silver salt-and-pepper cloth, a black panel and
    // chrome skirted knobs
    Look {
        head: HeadStyle {
            tolex: Tolex::Smooth,
            covering: rgb(206, 160, 84),
            piping: None,
            grille: Grille::SaltPepper,
            cloth: rgb(176, 176, 170),
            cloth_stripe: None,
            grille_height: GRILLE_HEIGHT,
            panel: Plate::BlackAnodised,
            print: SILK,
            panel_stripe: None,
            jewel: PILOT_AMBER,
            corners: None,
            tube_glow: Some(TubeGlow {
                color: rgb(255, 148, 56),
                tubes_x: &[],
                tube_y: 0.44,
                intensity: 0.34,
                plaque_mask: Some([210.0, 92.0, 114.0, 33.0]),
            }),
            artwork: Some(artwork::HEAD_SNAP),
            baked_layout: Some(BakedLayout {
                knob_x: [98.0, 141.5, 185.0, 228.5, 272.0, 315.5],
                knob_y: 154.5,
                knob_radius: 11.5,
                jack: [53.5, 154.5],
                jewel: [362.0, 154.5],
                plaque_center: [210.0, 92.0],
            }),
        },
        knobs: KnobCap::ChromeSkirt,
    },
    // Flat (the picture: light grey steel, a silver slotted grille, a black panel, a green lamp; the
    // colours here are the code-drawn fallback's): mid grey bronco, a silver cloth, a black panel and chrome skirted knobs: nothing
    // in it has a colour (#565)
    Look {
        head: HeadStyle {
            tolex: Tolex::Bronco,
            covering: rgb(120, 124, 128),
            piping: None,
            grille: Grille::Silver,
            cloth: rgb(172, 172, 168),
            cloth_stripe: None,
            grille_height: GRILLE_HEIGHT,
            panel: Plate::BlackAnodised,
            print: SILK,
            panel_stripe: None,
            jewel: PILOT_GREEN,
            corners: None,
            tube_glow: Some(TubeGlow {
                color: rgb(255, 168, 86),
                tubes_x: &[0.32, 0.44, 0.56, 0.68],
                tube_y: 0.47,
                intensity: 0.34,
                plaque_mask: Some([210.0, 96.0, 91.0, 29.0]),
            }),
            artwork: Some(artwork::HEAD_FLAT),
            baked_layout: Some(BakedLayout {
                knob_x: [103.5, 146.0, 189.0, 232.0, 275.0, 318.0],
                knob_y: 175.5,
                knob_radius: 11.5,
                jack: [55.0, 176.0],
                jewel: [365.0, 176.0],
                plaque_center: [210.0, 96.0],
            }),
        },
        knobs: KnobCap::ChromeSkirt,
    },
    // Velvet (the picture: deep teal, a dark chocolate cloth, brass nameplate, a rosewood panel; the
    // colours here are the fallback's): burgundy levant, a salt-and-pepper cloth, a dark wood panel and cream chicken-head
    // knobs (#565)
    Look {
        head: HeadStyle {
            tolex: Tolex::Levant,
            covering: rgb(92, 34, 44),
            piping: None,
            grille: Grille::SaltPepper,
            cloth: rgb(150, 148, 144),
            cloth_stripe: None,
            grille_height: GRILLE_HEIGHT,
            panel: Plate::DarkWood,
            print: SILK,
            panel_stripe: None,
            jewel: PILOT_AMBER,
            corners: None,
            tube_glow: Some(TubeGlow {
                color: rgb(255, 136, 42),
                tubes_x: &[],
                tube_y: 0.47,
                intensity: 0.55,
                plaque_mask: Some([210.5, 104.0, 101.0, 31.0]),
            }),
            artwork: Some(artwork::HEAD_VELVET),
            baked_layout: Some(BakedLayout {
                knob_x: [103.0, 146.5, 190.0, 233.5, 277.0, 320.5],
                knob_y: 186.5,
                knob_radius: 11.5,
                jack: [61.0, 186.0],
                jewel: [363.0, 186.5],
                plaque_center: [210.5, 104.0],
            }),
        },
        knobs: KnobCap::CreamChickenHead,
    },
    // Pocket (the picture: sage green with ivory corners, an oatmeal cloth, a cream panel; the colours
    // here are the fallback's): a small amp in warm red smooth vinyl, a basketweave of tan threads, a chrome panel
    // and gold-topped knobs (#565)
    Look {
        head: HeadStyle {
            tolex: Tolex::Smooth,
            covering: rgb(168, 62, 48),
            piping: None,
            grille: Grille::Basketweave,
            cloth: rgb(178, 150, 104),
            cloth_stripe: None,
            grille_height: GRILLE_HEIGHT,
            panel: Plate::BrushedChrome,
            print: INK,
            panel_stripe: None,
            jewel: PILOT_RED,
            corners: None,
            tube_glow: Some(TubeGlow {
                color: rgb(255, 148, 56),
                tubes_x: &[],
                tube_y: 0.47,
                intensity: 0.32,
                plaque_mask: Some([210.0, 104.5, 78.0, 23.0]),
            }),
            artwork: Some(artwork::HEAD_POCKET),
            baked_layout: Some(BakedLayout {
                knob_x: [111.0, 150.5, 190.0, 229.0, 268.5, 308.0],
                knob_y: 184.5,
                knob_radius: 11.5,
                jack: [67.0, 184.5],
                jewel: [353.5, 185.5],
                plaque_center: [210.0, 104.5],
            }),
        },
        knobs: KnobCap::GoldTop,
    },
    // Solid (the picture: graphite hammertone, a black perforated grille, orange print; the colours here
    // are the fallback's): slate smooth vinyl, a silver cloth, a black panel and the pedals' black fluted knobs:
    // an amp with no tubes to glow (#565)
    Look {
        head: HeadStyle {
            tolex: Tolex::Smooth,
            covering: rgb(52, 58, 66),
            piping: None,
            grille: Grille::Silver,
            cloth: rgb(172, 172, 168),
            cloth_stripe: None,
            grille_height: GRILLE_HEIGHT,
            panel: Plate::BlackAnodised,
            print: SILK,
            panel_stripe: None,
            jewel: PILOT_AMBER,
            corners: None,
            tube_glow: None,
            artwork: Some(artwork::HEAD_SOLID),
            baked_layout: Some(BakedLayout {
                knob_x: [105.5, 148.5, 191.0, 233.0, 275.5, 318.0],
                knob_y: 184.0,
                knob_radius: 11.5,
                jack: [62.5, 184.0],
                jewel: [359.0, 184.0],
                plaque_center: [209.5, 101.5],
            }),
        },
        knobs: KnobCap::Fluted,
    },
    // Bloom: deep purple levant with rose gold corners, a purple cloth with a rose gold thread in
    // it, a brushed rose gold panel with dark print, the black machined knobs and a rose lamp
    // (rendered by `scripts/bloom-art.py`)
    Look {
        head: HeadStyle {
            tolex: Tolex::Levant,
            covering: rgb(62, 34, 92),
            piping: Some(ROSE_GOLD),
            grille: Grille::Silver,
            cloth: PURPLE_CLOTH,
            cloth_stripe: None,
            grille_height: GRILLE_HEIGHT,
            panel: Plate::BrushedBrass,
            print: INK,
            panel_stripe: None,
            jewel: PILOT_ROSE,
            corners: Some(Corners::Chrome),
            tube_glow: Some(TubeGlow {
                color: rgb(255, 150, 170),
                tubes_x: &[],
                tube_y: 0.39,
                intensity: 0.9,
                plaque_mask: Some([210.0, 92.0, 110.0, 32.0]),
            }),
            artwork: Some(artwork::HEAD_BLOOM),
            baked_layout: Some(BakedLayout {
                knob_x: [102.5, 146.0, 189.5, 233.0, 276.5, 320.0],
                knob_y: 175.5,
                knob_radius: 12.5,
                jack: [61.0, 175.5],
                jewel: [362.0, 175.5],
                plaque_center: [210.0, 92.0],
            }),
        },
        knobs: KnobCap::MachinedDark,
    },
    // Folk: the top of an acoustic guitar, rendered by `scripts/folk-art.py`. Spruce bound in ivory
    // round an oval sound hole, with the name on the maker's label inside it, the knobs on a
    // rosewood bridge and an amber lamp. The covering and the felt here are the fallback's
    Look {
        head: HeadStyle {
            tolex: Tolex::Smooth,
            covering: rgb(226, 182, 116),
            piping: Some(rgb(243, 230, 198)),
            grille: Grille::Felt,
            cloth: rgb(58, 28, 18),
            cloth_stripe: None,
            grille_height: GRILLE_HEIGHT,
            panel: Plate::DarkWood,
            print: SILK,
            panel_stripe: None,
            jewel: PILOT_AMBER,
            corners: None,
            tube_glow: None,
            artwork: Some(artwork::HEAD_FOLK),
            baked_layout: Some(BakedLayout {
                knob_x: [102.5, 146.0, 189.5, 233.0, 276.5, 320.0],
                knob_y: 173.5,
                knob_radius: 11.5,
                jack: [61.0, 173.5],
                jewel: [362.0, 173.5],
                plaque_center: [210.0, 93.5],
            }),
        },
        knobs: KnobCap::CreamChickenHead,
    },
    // Sting: a front of pale ash with a black cloth in it, a steel control plate with round ends
    // and dark print, black knobs in chrome skirts and a red lamp (`scripts/sting-art.py`)
    Look {
        head: HeadStyle {
            tolex: Tolex::Tweed,
            covering: PALE_ASH,
            piping: None,
            grille: Grille::Felt,
            cloth: BLACK_CLOTH,
            cloth_stripe: None,
            grille_height: GRILLE_HEIGHT,
            panel: Plate::BrushedChrome,
            print: INK,
            panel_stripe: None,
            jewel: PILOT_RED,
            corners: None,
            tube_glow: Some(TubeGlow {
                color: rgb(255, 128, 72),
                tubes_x: &[],
                tube_y: 0.39,
                intensity: 0.9,
                plaque_mask: Some([210.0, 92.0, 107.0, 31.0]),
            }),
            artwork: Some(artwork::HEAD_STING),
            baked_layout: Some(BakedLayout {
                knob_x: [102.5, 146.0, 189.5, 233.0, 276.5, 320.0],
                knob_y: 175.5,
                knob_radius: 12.5,
                jack: [61.0, 175.5],
                jewel: [362.0, 175.5],
                plaque_center: [210.0, 92.0],
            }),
        },
        knobs: KnobCap::ChromeSkirt,
    },
];

/// The look of `amp`'s head
pub(crate) fn look(amp: Amp) -> &'static Look {
    &LOOKS[amp.index()]
}

// The cabinet under the head looks as the cabinet that plays: the amp's own, one of the
// built-in ones or a file. Its box keeps one size and its control plate one place whichever
// it is, so nothing on it moves; only the covering, the grille and the speakers change. The
// plate is the same black one on every cabinet, with the print in cream

/// How tall the control plate across the top of every cabinet is
pub(crate) const CAB_PLATE_HEIGHT: f32 = 124.0;

const fn cab(
    tolex: Tolex,
    covering: Color32,
    grille: Grille,
    cloth: Color32,
    speakers: Speakers,
) -> CabStyle {
    CabStyle {
        tolex,
        covering,
        piping: None,
        grille,
        cloth,
        speakers,
        set_high: false,
        corners: None,
        plate: Plate::BlackAnodised,
        plate_height: CAB_PLATE_HEIGHT,
        print: SILK,
        artwork: None,
        baked_own: false,
        still: false,
    }
}

const BLACK: Color32 = rgb(24, 22, 21);
const WHITE_PIPING: Color32 = rgb(226, 222, 212);
const BASKETWEAVE: Color32 = rgb(128, 124, 116);
const STEEL_MESH: Color32 = rgb(150, 150, 148);
const SILVER_CLOTH: Color32 = rgb(172, 172, 168);

/// The amps' own cabinets, in the order of `Amp::ALL`
const OWN_CABS: [CabStyle; 19] = [
    // Clear: one 12" in an open back, ivory with a wheat cloth like its head's
    CabStyle {
        artwork: Some(artwork::CAB_CLEAR),
        baked_own: true,
        ..cab(Tolex::Smooth, rgb(226, 216, 190), Grille::Wheat, rgb(196, 168, 112), Speakers::One12)
    },
    // Roar: four 12" in a closed box, black with a basketweave piped in white, chrome corners
    CabStyle {
        piping: Some(WHITE_PIPING),
        corners: Some(Corners::Chrome),
        artwork: Some(artwork::CAB_ROAR),
        baked_own: true,
        ..cab(Tolex::Levant, BLACK, Grille::Basketweave, BASKETWEAVE, Speakers::Four12)
    },
    // Thunder: four 12" in a closed box, coarse black with perforated steel, steel corners
    CabStyle {
        corners: Some(Corners::Steel),
        artwork: Some(artwork::CAB_THUNDER),
        baked_own: true,
        ..cab(Tolex::Bronco, BLACK, Grille::Mesh, STEEL_MESH, Speakers::Four12)
    },
    // Glow: two 12" in an open back, tweed with an oxblood-brown cloth
    CabStyle {
        artwork: Some(artwork::CAB_GLOW),
        baked_own: true,
        ..cab(Tolex::Tweed, rgb(198, 172, 122), Grille::Wheat, rgb(104, 44, 34), Speakers::Two12)
    },
    // Song: two 12" in a closed box, deep blue with a salt-and-pepper cloth
    CabStyle {
        piping: Some(rgb(200, 198, 190)),
        artwork: Some(artwork::CAB_SONG),
        baked_own: true,
        ..cab(
            Tolex::Smooth,
            rgb(24, 40, 78),
            Grille::SaltPepper,
            rgb(150, 148, 144),
            Speakers::Two12,
        )
    },
    // Rumble: four 12" in a big closed box, dark green with black felt
    CabStyle {
        artwork: Some(artwork::CAB_RUMBLE),
        baked_own: true,
        ..cab(Tolex::Bronco, rgb(28, 52, 40), Grille::Felt, rgb(30, 30, 32), Speakers::Four12)
    },
    // Crack: four 12" in a closed box, cream with a gold-wheat cloth like its head's
    CabStyle {
        artwork: Some(artwork::CAB_CRACK),
        baked_own: true,
        ..cab(Tolex::Levant, rgb(232, 218, 176), Grille::Wheat, rgb(188, 154, 84), Speakers::Four12)
    },
    // Spark: two 12" in a lightly closed box, brown tweed with a tan basketweave
    CabStyle {
        artwork: Some(artwork::CAB_SPARK),
        baked_own: true,
        ..cab(
            Tolex::Tweed,
            rgb(132, 94, 62),
            Grille::Basketweave,
            rgb(178, 150, 104),
            Speakers::Two12,
        )
    },
    // Sharp: four 12" in a closed box, black with one white line, perforated steel, chrome corners
    CabStyle {
        piping: Some(rgb(236, 234, 228)),
        corners: Some(Corners::Chrome),
        artwork: Some(artwork::CAB_SHARP),
        baked_own: true,
        ..cab(Tolex::Smooth, rgb(18, 18, 20), Grille::Mesh, STEEL_MESH, Speakers::Four12)
    },
    // Edge: two 12" in a closed box, dark red with black felt
    CabStyle {
        artwork: Some(artwork::CAB_EDGE),
        baked_own: true,
        ..cab(Tolex::Levant, rgb(98, 22, 26), Grille::Felt, rgb(30, 30, 32), Speakers::Two12)
    },
    // Wood: a guitar's body, not a speaker box: honey spruce with a dark cloth, one round opening
    CabStyle {
        artwork: Some(artwork::CAB_WOOD),
        baked_own: true,
        ..cab(Tolex::Smooth, rgb(204, 156, 92), Grille::Wheat, rgb(84, 56, 36), Speakers::One12)
    },
    // Snap: one 12" in an open back, butterscotch with a silver salt-and-pepper cloth
    CabStyle {
        artwork: Some(artwork::CAB_SNAP),
        baked_own: true,
        ..cab(
            Tolex::Smooth,
            rgb(206, 160, 84),
            Grille::SaltPepper,
            rgb(176, 176, 170),
            Speakers::One12,
        )
    },
    // Flat: one 12" in an open back; the picture is light grey steel with a silver slotted grille
    // like its head's, the code-drawn fallback mid grey bronco with a silver cloth (#565)
    CabStyle {
        artwork: Some(artwork::CAB_FLAT),
        baked_own: true,
        ..cab(
            Tolex::Bronco,
            rgb(120, 124, 128),
            Grille::Silver,
            rgb(172, 172, 168),
            Speakers::One12,
        )
    },
    // Velvet: one 15" in a closed box; the picture is deep teal with a dark chocolate cloth, the
    // fallback burgundy levant with a salt-and-pepper cloth (#565)
    CabStyle {
        artwork: Some(artwork::CAB_VELVET),
        baked_own: true,
        ..cab(
            Tolex::Levant,
            rgb(92, 34, 44),
            Grille::SaltPepper,
            rgb(150, 148, 144),
            Speakers::One15,
        )
    },
    // Pocket: one 8" in a small box, set high; the picture is sage green with ivory corners and an
    // oatmeal cloth, the fallback warm red with a tan basketweave (#565)
    CabStyle {
        set_high: true,
        artwork: Some(artwork::CAB_POCKET),
        baked_own: true,
        ..cab(
            Tolex::Smooth,
            rgb(168, 62, 48),
            Grille::Basketweave,
            rgb(178, 150, 104),
            Speakers::One8,
        )
    },
    // Solid: two 10" in a closed box; the picture is graphite hammertone with a black perforated
    // grille, the fallback slate with a silver cloth (#565)
    CabStyle {
        artwork: Some(artwork::CAB_SOLID),
        baked_own: true,
        ..cab(Tolex::Smooth, rgb(52, 58, 66), Grille::Silver, rgb(172, 172, 168), Speakers::Two10)
    },
    // Bloom: two 12" in a closed box, deep purple with rose gold corners and a purple cloth like
    // its head's
    CabStyle {
        piping: Some(ROSE_GOLD),
        corners: Some(Corners::Chrome),
        artwork: Some(artwork::CAB_BLOOM),
        baked_own: true,
        ..cab(Tolex::Levant, rgb(62, 34, 92), Grille::Silver, PURPLE_CLOTH, Speakers::Two12)
    },
    // Folk: no speaker but a guitar's sound hole, its strings running down to the bridge. The
    // fallback is the nearest there is: one 8" behind felt
    CabStyle {
        piping: Some(rgb(243, 230, 198)),
        artwork: Some(artwork::CAB_FOLK),
        baked_own: true,
        still: true,
        ..cab(Tolex::Smooth, rgb(226, 182, 116), Grille::Felt, rgb(58, 28, 18), Speakers::One8)
    },
    // Sting: one 12" in a closed box of pale ash, with a black cloth like its head's
    CabStyle {
        artwork: Some(artwork::CAB_STING),
        baked_own: true,
        ..cab(Tolex::Tweed, PALE_ASH, Grille::Felt, BLACK_CLOTH, Speakers::One12)
    },
];

/// The built-in cabinets' looks, by the id of each in `SPEAKERS`
const SPEAKER_CABS: [(&str, CabStyle); 17] = [
    // Tan, a wheat cloth, the one small speaker high in the box
    (
        "1x10-small",
        CabStyle {
            set_high: true,
            artwork: Some(artwork::CAB_1X10_SMALL),
            ..cab(
                Tolex::Smooth,
                rgb(178, 140, 94),
                Grille::Wheat,
                rgb(204, 178, 124),
                Speakers::One10,
            )
        },
    ),
    (
        "1x12-open",
        CabStyle {
            artwork: Some(artwork::CAB_1X12_OPEN),
            ..cab(Tolex::Levant, rgb(232, 222, 196), Grille::Silver, SILVER_CLOTH, Speakers::One12)
        },
    ),
    (
        "2x12-open",
        CabStyle {
            artwork: Some(artwork::CAB_2X12_OPEN),
            ..cab(Tolex::Levant, rgb(112, 112, 110), Grille::Silver, SILVER_CLOTH, Speakers::Two12)
        },
    ),
    (
        "4x10-crisp",
        CabStyle {
            artwork: Some(artwork::CAB_4X10_CRISP),
            ..cab(Tolex::Smooth, BLACK, Grille::Silver, SILVER_CLOTH, Speakers::Four10)
        },
    ),
    (
        "4x12-mid",
        CabStyle {
            piping: Some(WHITE_PIPING),
            artwork: Some(artwork::CAB_4X12_MID),
            ..cab(Tolex::Levant, BLACK, Grille::Basketweave, BASKETWEAVE, Speakers::Four12)
        },
    ),
    (
        "4x12-tight",
        CabStyle {
            artwork: Some(artwork::CAB_4X12_TIGHT),
            ..cab(Tolex::Bronco, BLACK, Grille::Mesh, STEEL_MESH, Speakers::Four12)
        },
    ),
    (
        "1x15-deep",
        CabStyle {
            artwork: Some(artwork::CAB_1X15_DEEP),
            ..cab(Tolex::Levant, rgb(30, 38, 64), Grille::Felt, rgb(26, 26, 28), Speakers::One15)
        },
    ),
    // Walnut-brown, a faded brown cloth, the one small speaker high in the box
    (
        "1x8-tiny",
        CabStyle {
            set_high: true,
            artwork: Some(artwork::CAB_1X8_TINY),
            ..cab(Tolex::Tweed, rgb(120, 84, 56), Grille::Wheat, rgb(150, 120, 86), Speakers::One8)
        },
    ),
    // Dark green bronco with a basketweave cloth
    (
        "2x12-punch",
        CabStyle {
            artwork: Some(artwork::CAB_2X12_PUNCH),
            ..cab(Tolex::Bronco, rgb(30, 58, 44), Grille::Basketweave, BASKETWEAVE, Speakers::Two12)
        },
    ),
    // Black and smooth with a dark felt, the biggest box
    (
        "4x12-heavy",
        CabStyle {
            artwork: Some(artwork::CAB_4X12_HEAVY),
            ..cab(Tolex::Smooth, BLACK, Grille::Felt, rgb(34, 34, 36), Speakers::Four12)
        },
    ),
    // Pale blue and smooth with a salt-and-pepper cloth
    (
        "1x12-clear",
        CabStyle {
            artwork: Some(artwork::CAB_1X12_CLEAR),
            ..cab(
                Tolex::Smooth,
                rgb(150, 176, 190),
                Grille::SaltPepper,
                rgb(150, 148, 144),
                Speakers::One12,
            )
        },
    ),
    // Red levant with a salt-and-pepper cloth, the one small speaker high in the box
    (
        "1x10-snap",
        CabStyle {
            set_high: true,
            artwork: Some(artwork::CAB_1X10_SNAP),
            ..cab(
                Tolex::Levant,
                rgb(150, 36, 34),
                Grille::SaltPepper,
                rgb(150, 148, 144),
                Speakers::One10,
            )
        },
    ),
    // Pale tweed with a silver cloth
    (
        "2x12-chime",
        CabStyle {
            artwork: Some(artwork::CAB_2X12_CHIME),
            ..cab(Tolex::Tweed, rgb(214, 196, 150), Grille::Silver, SILVER_CLOTH, Speakers::Two12)
        },
    ),
    // A grey monitor behind perforated steel
    (
        "full-range",
        CabStyle {
            artwork: Some(artwork::CAB_FULL_RANGE),
            ..cab(Tolex::Smooth, rgb(92, 96, 102), Grille::Mesh, STEEL_MESH, Speakers::One12)
        },
    ),
    // Black smooth with a charcoal cloth in the picture (the look here is the fallback's: charcoal
    // bronco, basketweave): a sealed box
    (
        "1x12-closed",
        CabStyle {
            artwork: Some(artwork::CAB_1X12_CLOSED),
            ..cab(Tolex::Bronco, rgb(52, 50, 48), Grille::Basketweave, BASKETWEAVE, Speakers::One12)
        },
    ),
    // Oxblood-brown with an aged wheat cloth and a wood strip in the picture (fallback: brown levant,
    // wheat): old and warm
    (
        "2x12-vintage",
        CabStyle {
            artwork: Some(artwork::CAB_2X12_VINTAGE),
            ..cab(
                Tolex::Levant,
                rgb(96, 62, 40),
                Grille::Wheat,
                rgb(204, 178, 124),
                Speakers::Two12,
            )
        },
    ),
    // Charcoal-grey felt-like covering with a dark foam grille in the picture (fallback: slate green,
    // felt): the sound dampened
    (
        "1x12-hush",
        CabStyle {
            artwork: Some(artwork::CAB_1X12_HUSH),
            ..cab(Tolex::Smooth, rgb(62, 78, 70), Grille::Felt, rgb(40, 42, 42), Speakers::One12)
        },
    ),
];

/// A file from the cabinets folder: a plain studio cabinet in grey felt, the one speaker
/// behind it only a shadow, for nobody knows what is in it
const FILE_CAB: CabStyle = CabStyle {
    artwork: Some(artwork::CAB_FILE_CAB),
    ..cab(Tolex::Smooth, rgb(52, 52, 54), Grille::Felt, rgb(118, 118, 116), Speakers::One12)
};

/// The look of the cabinet that plays when `chosen` is the choice of cabinet and the loader
/// says `status` of it: what plays instead of a choice that is missing or cannot be used is
/// `amp`'s own, and so is its look
pub(crate) fn cab_look(amp: Amp, chosen: &str, status: CabStatus) -> &'static CabStyle {
    let own = &OWN_CABS[amp.index()];
    if chosen.is_empty() {
        own
    } else if let Some(speaker) = user_cab::speaker_of(chosen) {
        speaker_look(SPEAKERS[speaker].id).unwrap_or(own)
    } else if user_cab::is_speaker_choice(chosen) || status != CabStatus::Fine {
        own
    } else {
        &FILE_CAB
    }
}

/// The look of the built-in cabinet with this id
fn speaker_look(id: &str) -> Option<&'static CabStyle> {
    SPEAKER_CABS.iter().find(|(look_id, _)| *look_id == id).map(|(_, look)| look)
}

#[cfg(test)]
mod tests {
    use super::*;
    use suite_common::ui::theme::{contrast, least_contrast};

    // Each amp gets the look the spec gave it, whatever order the lists are in
    #[test]
    fn test_every_amp_has_its_own_look() {
        assert_eq!(LOOKS.len(), Amp::ALL.len());
        let expected = [
            (Amp::Clear, Tolex::Smooth, Plate::BrushedChrome, KnobCap::ChromeSkirt),
            (Amp::Glow, Tolex::Tweed, Plate::DarkWood, KnobCap::CreamChickenHead),
            (Amp::Roar, Tolex::Levant, Plate::BrushedBrass, KnobCap::GoldTop),
            (Amp::Thunder, Tolex::Bronco, Plate::BlackAnodised, KnobCap::MachinedDark),
            (Amp::Song, Tolex::Smooth, Plate::BrushedBrass, KnobCap::ChickenHead),
            (Amp::Rumble, Tolex::Bronco, Plate::DarkWood, KnobCap::GoldTop),
            (Amp::Crack, Tolex::Levant, Plate::BrushedBrass, KnobCap::ChickenHead),
            (Amp::Spark, Tolex::Tweed, Plate::BrushedChrome, KnobCap::ChickenHead),
            (Amp::Sharp, Tolex::Smooth, Plate::BrushedChrome, KnobCap::Fluted),
            (Amp::Edge, Tolex::Levant, Plate::BlackAnodised, KnobCap::CreamChickenHead),
            (Amp::Wood, Tolex::Smooth, Plate::DarkWood, KnobCap::GoldTop),
            (Amp::Snap, Tolex::Smooth, Plate::BlackAnodised, KnobCap::ChromeSkirt),
            (Amp::Flat, Tolex::Bronco, Plate::BlackAnodised, KnobCap::ChromeSkirt),
            (Amp::Velvet, Tolex::Levant, Plate::DarkWood, KnobCap::CreamChickenHead),
            (Amp::Pocket, Tolex::Smooth, Plate::BrushedChrome, KnobCap::GoldTop),
            (Amp::Solid, Tolex::Smooth, Plate::BlackAnodised, KnobCap::Fluted),
            (Amp::Bloom, Tolex::Levant, Plate::BrushedBrass, KnobCap::MachinedDark),
            (Amp::Folk, Tolex::Smooth, Plate::DarkWood, KnobCap::CreamChickenHead),
            (Amp::Sting, Tolex::Tweed, Plate::BrushedChrome, KnobCap::ChromeSkirt),
        ];
        for (amp, tolex, panel, knobs) in expected {
            let look = look(amp);
            assert_eq!((look.head.tolex, look.head.panel, look.knobs), (tolex, panel, knobs));
        }
    }

    // Each head is told from the others at a glance: of its covering, its grille, its panel
    // and its knobs, at least two differ from any other head's (there are only four of
    // some, so with this many amps some are shared), and so does the colour of its covering
    #[test]
    fn test_no_two_heads_are_alike() {
        for (i, a) in LOOKS.iter().enumerate() {
            for b in &LOOKS[i + 1..] {
                let differing = [
                    a.head.tolex != b.head.tolex,
                    a.head.grille != b.head.grille,
                    a.head.panel != b.head.panel,
                    a.knobs != b.knobs,
                ];
                assert!(differing.iter().filter(|&&d| d).count() >= 2, "{a:?} and {b:?}");
                assert_ne!(a.head.covering, b.head.covering, "{a:?} and {b:?}");
            }
        }
    }

    // Ink on brass and chrome must read as well as cream on paint does
    #[test]
    fn test_the_print_on_every_panel_reads() {
        for amp in Amp::ALL {
            let head = look(amp).head;
            let reads = contrast(head.print, head.panel.color());
            assert!(reads >= least_contrast(), "{amp:?}: {reads} under {}", least_contrast());
        }
    }

    // Every built-in cabinet has a look: one added to `SPEAKERS` without one fails here
    #[test]
    fn test_every_built_in_cabinet_has_a_look_of_its_own() {
        assert_eq!(SPEAKER_CABS.len(), SPEAKERS.len());
        for speaker in &SPEAKERS {
            assert!(speaker_look(speaker.id).is_some(), "{} has no look", speaker.id);
        }
        let expected = [
            ("1x10-small", Tolex::Smooth, Grille::Wheat, Speakers::One10),
            ("1x12-open", Tolex::Levant, Grille::Silver, Speakers::One12),
            ("2x12-open", Tolex::Levant, Grille::Silver, Speakers::Two12),
            ("4x10-crisp", Tolex::Smooth, Grille::Silver, Speakers::Four10),
            ("4x12-mid", Tolex::Levant, Grille::Basketweave, Speakers::Four12),
            ("4x12-tight", Tolex::Bronco, Grille::Mesh, Speakers::Four12),
            ("1x15-deep", Tolex::Levant, Grille::Felt, Speakers::One15),
            ("1x8-tiny", Tolex::Tweed, Grille::Wheat, Speakers::One8),
            ("2x12-punch", Tolex::Bronco, Grille::Basketweave, Speakers::Two12),
            ("4x12-heavy", Tolex::Smooth, Grille::Felt, Speakers::Four12),
            ("1x12-clear", Tolex::Smooth, Grille::SaltPepper, Speakers::One12),
            ("1x10-snap", Tolex::Levant, Grille::SaltPepper, Speakers::One10),
            ("2x12-chime", Tolex::Tweed, Grille::Silver, Speakers::Two12),
            ("full-range", Tolex::Smooth, Grille::Mesh, Speakers::One12),
            ("1x12-closed", Tolex::Bronco, Grille::Basketweave, Speakers::One12),
            ("2x12-vintage", Tolex::Levant, Grille::Wheat, Speakers::Two12),
            ("1x12-hush", Tolex::Smooth, Grille::Felt, Speakers::One12),
        ];
        for (id, tolex, grille, speakers) in expected {
            let look = speaker_look(id).unwrap();
            assert_eq!((look.tolex, look.grille, look.speakers), (tolex, grille, speakers), "{id}");
        }
        assert!(speaker_look("1x10-small").unwrap().set_high);
        assert!(speaker_look("1x8-tiny").unwrap().set_high);
        assert!(speaker_look("1x10-snap").unwrap().set_high);
        assert_eq!(speaker_look("4x12-mid").unwrap().piping, Some(WHITE_PIPING));
    }

    // Each built-in cabinet is told from the others at a glance: by its covering, its grille
    // or its speakers
    #[test]
    fn test_no_two_built_in_cabinets_are_alike() {
        let seen = |look: &CabStyle| (look.tolex, look.grille, look.speakers);
        for (i, (a_id, a)) in SPEAKER_CABS.iter().enumerate() {
            for (b_id, b) in &SPEAKER_CABS[i + 1..] {
                assert_ne!(seen(a), seen(b), "{a_id} and {b_id}");
            }
        }
    }

    // The amp's own cabinet has a look for each amp, as the spec gave it
    #[test]
    fn test_every_amp_has_a_cabinet_of_its_own() {
        assert_eq!(OWN_CABS.len(), Amp::ALL.len());
        let expected = [
            (Amp::Clear, Tolex::Smooth, Grille::Wheat, Speakers::One12, None),
            (Amp::Glow, Tolex::Tweed, Grille::Wheat, Speakers::Two12, None),
            (
                Amp::Roar,
                Tolex::Levant,
                Grille::Basketweave,
                Speakers::Four12,
                Some(Corners::Chrome),
            ),
            (Amp::Thunder, Tolex::Bronco, Grille::Mesh, Speakers::Four12, Some(Corners::Steel)),
            (Amp::Song, Tolex::Smooth, Grille::SaltPepper, Speakers::Two12, None),
            (Amp::Rumble, Tolex::Bronco, Grille::Felt, Speakers::Four12, None),
            (Amp::Crack, Tolex::Levant, Grille::Wheat, Speakers::Four12, None),
            (Amp::Spark, Tolex::Tweed, Grille::Basketweave, Speakers::Two12, None),
            (Amp::Sharp, Tolex::Smooth, Grille::Mesh, Speakers::Four12, Some(Corners::Chrome)),
            (Amp::Edge, Tolex::Levant, Grille::Felt, Speakers::Two12, None),
            (Amp::Wood, Tolex::Smooth, Grille::Wheat, Speakers::One12, None),
            (Amp::Snap, Tolex::Smooth, Grille::SaltPepper, Speakers::One12, None),
            (Amp::Flat, Tolex::Bronco, Grille::Silver, Speakers::One12, None),
            (Amp::Velvet, Tolex::Levant, Grille::SaltPepper, Speakers::One15, None),
            (Amp::Pocket, Tolex::Smooth, Grille::Basketweave, Speakers::One8, None),
            (Amp::Solid, Tolex::Smooth, Grille::Silver, Speakers::Two10, None),
            (Amp::Bloom, Tolex::Levant, Grille::Silver, Speakers::Two12, Some(Corners::Chrome)),
            (Amp::Folk, Tolex::Smooth, Grille::Felt, Speakers::One8, None),
            (Amp::Sting, Tolex::Tweed, Grille::Felt, Speakers::One12, None),
        ];
        for (amp, tolex, grille, speakers, corners) in expected {
            let look = cab_look(amp, "", CabStatus::Fine);
            assert_eq!(
                (look.tolex, look.grille, look.speakers, look.corners),
                (tolex, grille, speakers, corners),
                "{amp:?}"
            );
        }
        assert_eq!(cab_look(Amp::Roar, "", CabStatus::Fine).piping, Some(WHITE_PIPING));
    }

    // What plays is what is shown: a built-in cabinet's own look, a file's look, and the amp's
    // own for a choice that is missing or cannot be used
    #[test]
    fn test_the_cab_looks_as_what_plays() {
        for amp in Amp::ALL {
            let own = cab_look(amp, "", CabStatus::Fine);
            for (index, (speaker, (id, look))) in SPEAKERS.iter().zip(&SPEAKER_CABS).enumerate() {
                assert_eq!(speaker.id, *id, "the looks are in the order of SPEAKERS");
                let chosen = user_cab::speaker_choice(index);
                assert_eq!(cab_look(amp, &chosen, CabStatus::Fine), look);
            }
            assert_eq!(cab_look(amp, "room.wav", CabStatus::Fine), &FILE_CAB);
            for status in [CabStatus::Missing, CabStatus::Bad] {
                assert_eq!(cab_look(amp, "room.wav", status), own, "{amp:?}");
            }
            // A built-in cabinet of another build plays the amp's own
            assert_eq!(cab_look(amp, "speaker:8x10-huge", CabStatus::Missing), own);
            assert_eq!(cab_look(amp, "speaker:8x10-huge", CabStatus::Fine), own);
            // Every one has a cloth that moves with the sound, but for the guitar top
            assert_eq!(own.still, amp == Amp::Folk, "{amp:?}");
        }
    }

    // Cream print on every cabinet's plate reads
    #[test]
    fn test_the_print_on_every_cab_plate_reads() {
        let all = OWN_CABS.iter().chain(SPEAKER_CABS.iter().map(|(_, look)| look));
        for look in all.chain([&FILE_CAB]) {
            assert!(contrast(look.print, look.plate.color()) >= least_contrast(), "{look:?}");
            assert_eq!(look.plate_height, CAB_PLATE_HEIGHT);
        }
    }
}

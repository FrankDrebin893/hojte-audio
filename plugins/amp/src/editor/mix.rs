use nih_plug_egui::egui::{
    vec2, Align2, Color32, CursorIcon, Id, Painter, Pos2, Rangef, Rect, Sense, Stroke, StrokeKind,
    Ui,
};

use super::*;

// The mixer's controls on the panel in the console's front (1340 x 142; the panel is in the picture
// of the room): a group a job, four with one amp and five with two, with an engraved line between
// each two
const POD_MARGIN_X: f32 = 20.0;
const POD_MARGIN_Y: f32 = 8.0;
const POD_GAP: f32 = 16.0;
const HEADER_SIZE: f32 = 13.0;
const KNOB_RADIUS: f32 = 15.0;
const FADER_LENGTH: f32 = 124.0;
const MIC_STEPPER_WIDTH: f32 = 66.0;

const WARM_IVORY: Color32 = Color32::from_rgb(242, 233, 218);
const WARM_SUBTLE: Color32 = Color32::from_rgb(206, 190, 168);
const PILL_FILL: Color32 = Color32::from_rgb(21, 14, 12);

/// Exact click target of the `AMPS` head-glyph pill in single and dual modes.
pub(crate) fn amps_icon_rect(plate: Rect, two: bool) -> Rect {
    let amps_pod = pod_rects(plate, two)[0];
    let ctrl_y = plate.center().y + 6.0;
    let pill = vec2(112.0, 42.0);
    let pair_gap = 16.0;
    if two {
        Rect::from_center_size(Pos2::new(amps_pod.center().x, ctrl_y), pill)
    } else {
        let group_w = pill.x * 2.0 + pair_gap;
        let gx = amps_pod.center().x - group_w * 0.5 + pill.x * 0.5;
        Rect::from_center_size(Pos2::new(gx, ctrl_y), pill)
    }
}

fn pod_rects(plate: Rect, two: bool) -> Vec<Rect> {
    let pod_top = plate.top() + POD_MARGIN_Y;
    let pod_bot = plate.bottom() - POD_MARGIN_Y;
    let pod_widths: &[f32] =
        if two { &[154.0, 344.0, 240.0, 226.0, 272.0] } else { &[318.0, 308.0, 308.0, 318.0] };
    let mut pods = Vec::with_capacity(pod_widths.len());
    let mut px = plate.left() + POD_MARGIN_X;
    for &w in pod_widths {
        pods.push(Rect::from_min_max(Pos2::new(px, pod_top), Pos2::new(px + w, pod_bot)));
        px += w + POD_GAP;
    }
    pods
}

/// The line engraved in the panel between two groups: a dark cut with a lit edge right of it
fn paint_divider(painter: &Painter, x: f32, rows: Rangef) {
    for (x, color) in
        [(x, Color32::from_black_alpha(220)), (x + 1.0, Color32::from_white_alpha(34))]
    {
        painter.vline(x, rows, Stroke::new(1.0_f32, color));
    }
}

fn pod_header(painter: &Painter, center_x: f32, header_y: f32, text: &str) {
    ui::theme::spaced_text(
        painter,
        Pos2::new(center_x, header_y),
        Align2::CENTER_CENTER,
        &text.to_uppercase(),
        ui::theme::display(HEADER_SIZE),
        WARM_IVORY,
        0.16,
    );
}

fn value_pill(painter: &Painter, center: Pos2, text: &str, min_w: f32) {
    let galley =
        ui::theme::layout(painter, &text.to_uppercase(), ui::theme::mono(11.0), WARM_IVORY, 0.08);
    let pill_w = (galley.size().x + 14.0).max(min_w);
    let pill = Rect::from_center_size(center, vec2(pill_w, 19.0));
    painter.rect_filled(pill, 4.0, PILL_FILL);
    painter.rect_stroke(
        pill,
        4.0,
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(198, 176, 146, 92)),
        StrokeKind::Inside,
    );
    painter.galley(pill.center() - galley.size() * 0.5, galley, WARM_IVORY);
}

fn console_knob<P: Param>(
    ui: &mut Ui,
    setter: &ParamSetter,
    param: &P,
    center_x: f32,
    cy: f32,
    header_y: f32,
    caption: &str,
) {
    pod_header(ui.painter(), center_x, header_y, caption);
    // Compact ticks reach radius+9 = 24pt -> top cy-24 (8.5pt below caption), bot cy+17 (9.5pt above pill)
    ui::bare_param_knob_compact(
        ui,
        setter,
        param,
        Pos2::new(center_x, cy),
        KNOB_RADIUS,
        WARM_IVORY,
    );
    let norm = param.unmodulated_normalized_value();
    let value = param.normalized_value_to_string(norm, true);
    value_pill(ui.painter(), Pos2::new(center_x, cy + 36.0), &value, 42.0);
}

fn paint_amp_glyph(painter: &Painter, rect: Rect, lit: bool) {
    let scale = rect.width() / 38.0;
    let ink = if lit { WARM_IVORY } else { WARM_IVORY.gamma_multiply(0.45) };
    painter.rect_stroke(rect, 3.5 * scale, Stroke::new(1.8 * scale, ink), StrokeKind::Inside);
    let inner = rect.shrink(4.5 * scale);
    for dot in 0..3 {
        let at = inner.left_top() + vec2((2.0 + 7.5 * dot as f32) * scale, 2.0 * scale);
        painter.circle_filled(at, 1.8 * scale, ink);
    }
    let lamp = if lit { ui::theme::LED_ON } else { ui::theme::LED_OFF };
    painter.circle_filled(inner.right_top() + vec2(-2.0 * scale, 2.0 * scale), 2.3 * scale, lamp);
    let step = 3.8 * scale;
    for line in 0..((inner.width() / step) as usize) {
        let x = inner.left() + scale + step * line as f32;
        painter.line_segment(
            [Pos2::new(x, inner.bottom() - 5.5 * scale), Pos2::new(x, inner.bottom())],
            Stroke::new(scale.max(1.0), ink),
        );
    }
}

impl Pedals<'_> {
    /// The mixer's controls on the console's panel, `plate`
    pub(super) fn mix_plate(&self, ui: &mut Ui, plate: Rect) {
        let (params, setter) = (self.params, self.setter);
        let cy = plate.center().y;
        let header_y = cy - 39.0;
        let ctrl_y = cy + 6.0;
        let two = params.amp2_on.value();

        let pods = pod_rects(plate, two);
        for pair in pods.windows(2) {
            let x = (pair[0].right() + pair[1].left()) / 2.0;
            paint_divider(ui.painter(), x, pair[0].shrink(8.0).y_range());
        }

        // Pod 0: AMPS selector
        let amps_pod = pods[0];
        pod_header(ui.painter(), amps_pod.center().x, header_y, "Amps");
        let action_pill_size = vec2(112.0, 42.0);
        let pair_gap = 16.0;
        let glyph_rect = amps_icon_rect(plate, two);

        let mut clicked = false;
        let mut hovered = false;
        let glyph_resp = ui.interact(glyph_rect, Id::new("amps-icon-pill"), Sense::click());
        clicked |= glyph_resp.clicked();
        hovered |= glyph_resp.hovered();

        let action_rect = (!two).then(|| {
            Rect::from_center_size(
                Pos2::new(glyph_rect.right() + pair_gap + action_pill_size.x * 0.5, ctrl_y),
                action_pill_size,
            )
        });
        if let Some(ar) = action_rect {
            let act_resp = ui.interact(ar, Id::new("amps-add-pill"), Sense::click());
            clicked |= act_resp.clicked();
            hovered |= act_resp.hovered();
        }
        if hovered {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if clicked {
            setter.begin_set_parameter(&params.amp2_on);
            setter.set_parameter(&params.amp2_on, !two);
            setter.end_set_parameter(&params.amp2_on);
        }
        let hover_msg =
            if two { "Two amps: click for one" } else { "One amp: click to add a second" };
        glyph_resp.on_hover_text(hover_msg);

        {
            let p = ui.painter();
            let stroke_color = if hovered {
                Color32::from_rgba_unmultiplied(244, 228, 202, 180)
            } else {
                Color32::from_rgba_unmultiplied(210, 188, 158, 118)
            };
            p.rect_filled(glyph_rect, 6.0, PILL_FILL);
            p.rect_stroke(glyph_rect, 6.0, Stroke::new(1.0_f32, stroke_color), StrokeKind::Inside);
            let gw = 38.0;
            let gh = 21.0;
            let ggap = 10.0;
            for (i, lit) in [true, two].into_iter().enumerate() {
                let gx =
                    glyph_rect.center().x + (if i == 0 { -1.0 } else { 1.0 }) * (gw + ggap) * 0.5;
                paint_amp_glyph(
                    p,
                    Rect::from_center_size(Pos2::new(gx, ctrl_y), vec2(gw, gh)),
                    lit,
                );
            }
            if let Some(ar) = action_rect {
                p.rect_filled(ar, 6.0, Color32::from_rgba_unmultiplied(28, 19, 16, 220));
                p.rect_stroke(ar, 6.0, Stroke::new(1.0_f32, stroke_color), StrokeKind::Inside);
                ui::theme::spaced_text(
                    p,
                    ar.center(),
                    Align2::CENTER_CENTER,
                    "+ ADD AMP 2",
                    ui::theme::display(12.5),
                    WARM_IVORY,
                    0.12,
                );
            }
        }

        let (mic_res_pod, mic_type_pod, cabs_pod) = if two {
            // Pod 1: BLEND crossfader (exact horizontal centering inside pod)
            let blend_pod = pods[1];
            pod_header(ui.painter(), blend_pod.center().x, header_y, "Blend");
            let l1 = ui::theme::layout(
                ui.painter(),
                "AMP 1",
                ui::theme::display(12.5),
                WARM_IVORY,
                0.14,
            );
            let l2 = ui::theme::layout(
                ui.painter(),
                "AMP 2",
                ui::theme::display(12.5),
                WARM_IVORY,
                0.14,
            );
            let pill_w = 44.0;
            let cap_overhang = 13.0;
            let gap = 12.0;
            let total_w = l1.size().x
                + gap
                + cap_overhang
                + FADER_LENGTH
                + cap_overhang
                + gap
                + l2.size().x
                + gap
                + pill_w;
            let start_x = blend_pod.center().x - total_w * 0.5;
            let amp1_cx = start_x + l1.size().x * 0.5;
            let fader_left_x = start_x + l1.size().x + gap + cap_overhang;
            let amp2_cx = fader_left_x + FADER_LENGTH + cap_overhang + gap + l2.size().x * 0.5;
            let pill_cx = amp2_cx + l2.size().x * 0.5 + gap + pill_w * 0.5;

            ui::theme::spaced_text(
                ui.painter(),
                Pos2::new(amp1_cx, ctrl_y),
                Align2::CENTER_CENTER,
                "AMP 1",
                ui::theme::display(12.5),
                WARM_IVORY,
                0.14,
            );
            ui::crossfader_horizontal(
                ui,
                setter,
                &params.amp_blend,
                Pos2::new(fader_left_x, ctrl_y),
                FADER_LENGTH,
                WARM_IVORY,
            );
            ui::theme::spaced_text(
                ui.painter(),
                Pos2::new(amp2_cx, ctrl_y),
                Align2::CENTER_CENTER,
                "AMP 2",
                ui::theme::display(12.5),
                WARM_IVORY,
                0.14,
            );
            let blend = params.amp_blend.unmodulated_normalized_value();
            let blend_str = params.amp_blend.normalized_value_to_string(blend, true);
            value_pill(ui.painter(), Pos2::new(pill_cx, ctrl_y), &blend_str, pill_w);

            (pods[2], pods[3], pods[4])
        } else {
            (pods[1], pods[2], pods[3])
        };

        // Mic & Res Pod
        let dx = if two { 60.0 } else { 70.0 };
        console_knob(ui, setter, &params.cab_mic, mic_res_pod.center().x - dx, cy, header_y, "Mic");
        console_knob(ui, setter, &params.cab_res, mic_res_pod.center().x + dx, cy, header_y, "Res");

        // Mic Type Pod
        let mic_cx = mic_type_pod.center().x;
        pod_header(ui.painter(), mic_cx, header_y, "Mic Type");
        let mic_shown = params.cab_mic_type.value();
        if let Some(step) =
            stepper(ui, Pos2::new(mic_cx, ctrl_y), MIC_STEPPER_WIDTH, mic_shown.short_name(), "mic")
        {
            setter.begin_set_parameter(&params.cab_mic_type);
            setter.set_parameter(&params.cab_mic_type, neighbour_mic(mic_shown, step));
            setter.end_set_parameter(&params.cab_mic_type);
        }
        let mic_desc = match mic_shown {
            MicType::Dynamic => "DYNAMIC",
            MicType::Ribbon => "RIBBON",
            MicType::Condenser => "CONDENSER",
            MicType::Close => "CLOSE",
            MicType::Air => "AIR",
        };
        ui::theme::spaced_text(
            ui.painter(),
            Pos2::new(mic_cx, cy + 36.0),
            Align2::CENTER_CENTER,
            mic_desc,
            ui::theme::mono(10.0),
            WARM_SUBTLE.gamma_multiply(0.85),
            0.12,
        );

        // The footswitch sits right under its header, the lamp well clear to its left
        let switch_x = cabs_pod.center().x;
        pod_header(ui.painter(), switch_x, header_y, "Cabs");
        param_switch(
            ui,
            setter,
            &params.cab_on,
            Pos2::new(switch_x, ctrl_y),
            Pos2::new(switch_x - 64.0, ctrl_y),
        );
    }
}

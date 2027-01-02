//! The pedals' drawer as a player uses it: the chevron and the title that open it from a pedal, a
//! pedal that takes another's place, the rig that slides up over it, and its print
use super::*;
use crate::bank;
use crate::order::Zone;
use nih_plug_egui::egui::{epaint::Shape, Context, RawInput};
use suite_common::ui::audit;

/// What the pedals in front of the amps are, in order
fn front(params: &GuitarAmpParams) -> Vec<EffectKind> {
    params.chain.get().front().iter().map(|block| block.kind).collect()
}

/// Where the pedal of `kind`, which is in front of the amps, stands in a window at full size with
/// the drawer closed
fn pedal_rect(chain: &Chain, kind: EffectKind) -> Rect {
    let place = chain.front().iter().position(|block| block.kind == kind).unwrap();
    // The gate is the first piece of the line
    let left = Line::of_chain(chain).places_for_test()[place + 1] + board_offset(chain);
    Rect::from_min_size(Pos2::new(left, PEDAL_TOP), vec2(PEDAL_WIDTH, PEDAL_HEIGHT))
}

/// The chevron on its corner
fn chevron(chain: &Chain, kind: EffectKind) -> Pos2 {
    pedal_rect(chain, kind).left_top() + vec2(crate::board::CROSS_INSET, crate::board::CROSS_INSET)
}

/// What the drawer would swap, if it is open
fn swapping(view: &Rc<RefCell<View>>, chain: &Chain) -> Option<EffectKind> {
    let slot = view.borrow().effects.as_ref()?.swap?;
    chain.block_on(slot).map(|block| block.kind)
}

/// Runs the window until what moves in it has come to rest
fn rest(harness: &mut Harness) {
    for _ in 0..6 {
        harness.run_ok();
    }
}

// The chevron shows while the pointer is on a pedal. It and a double-click on the title open the
// drawer for that pedal, and close it again; a double-click lower down does not
#[test]
fn test_the_chevron_and_a_double_click_on_the_title_open_the_drawer_for_that_pedal() {
    let params = GuitarAmpParams::default();
    params.chain.put(half_chain());
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (mut harness, view) = bank_harness(&params, &setter);
    let chain = params.chain.get();
    let up = vec2(0.0, lift_at_rest());

    hover(&mut harness, pedal_rect(&chain, EffectKind::Comp).center() + vec2(0.0, 40.0));
    click(&mut harness, chevron(&chain, EffectKind::Comp));
    assert_eq!(swapping(&view, &chain), Some(EffectKind::Comp));
    rest(&mut harness);
    // The pedals have slid up. Another's chevron takes the drawer to that one, its own closes it
    click(&mut harness, chevron(&chain, EffectKind::Drive) - up);
    assert_eq!(swapping(&view, &chain), Some(EffectKind::Drive));
    // Not as the second half of a double-click
    harness.run_steps(30);
    click(&mut harness, chevron(&chain, EffectKind::Drive) - up);
    assert!(view.borrow().effects.is_none());
    rest(&mut harness);

    let drive = pedal_rect(&chain, EffectKind::Drive);
    double_click(&mut harness, drive.center() + vec2(0.0, 60.0));
    assert!(view.borrow().effects.is_none(), "a double-click under the title opens nothing");
    double_click(&mut harness, drive.center_top() + vec2(0.0, 28.0));
    assert_eq!(swapping(&view, &chain), Some(EffectKind::Drive));
    rest(&mut harness);
    double_click(&mut harness, drive.center_top() + vec2(0.0, 28.0) - up);
    assert!(view.borrow().effects.is_none());
    assert_eq!(params.chain.get(), chain, "nothing was moved or taken out");
}

// The sheet rises over the corners of the pedals, so the second half of a double-click on a
// chevron, a cross or a plus can land on a card. Nobody aimed at that one: nothing comes of it, and
// a click a moment later picks as ever
#[test]
fn test_a_double_click_on_what_opens_the_drawer_picks_no_card() {
    use nih_plug_egui::egui::{Event, Modifiers, PointerButton};
    use EffectKind::*;
    let half = half_chain();
    let comp = pedal_rect(&half, Comp);
    let cross = comp.right_top() + vec2(-crate::board::CROSS_INSET, crate::board::CROSS_INSET);
    let plus = gap_plus(&half, Zone::Front, 2);
    let whole = vec![Fuzz, Comp, Drive, Phaser];
    for (at, left) in [
        (chevron(&half, Comp), whole.clone()),
        (cross, vec![Fuzz, Drive, Phaser]),
        (plus, whole.clone()),
    ] {
        // How many frames of a sixtieth the second press is after the first
        for frames in [3, 6, 9, 12, 16, 20] {
            let params = GuitarAmpParams::default();
            params.chain.put(half);
            let host = NoHost;
            let setter = ParamSetter::new(&host);
            let (mut harness, view) = bank_harness(&params, &setter);
            hover(&mut harness, comp.center() + vec2(0.0, 40.0));
            hover(&mut harness, at);
            let press = |harness: &mut Harness| {
                for pressed in [true, false] {
                    let (button, modifiers) = (PointerButton::Primary, Modifiers::NONE);
                    let event = Event::PointerButton { pos: at, button, pressed, modifiers };
                    harness.input_mut().events.push(event);
                    harness.step();
                }
            };
            press(&mut harness);
            harness.run_steps(frames - 2);
            press(&mut harness);
            rest(&mut harness);
            assert_eq!(front(&params), left, "{frames} frames after a click at {at:?}");
            assert!(view.borrow().effects.is_some(), "{frames} frames after a click at {at:?}");
            harness.run_steps(30);
            click(&mut harness, pedal_card(Wah).center());
            assert!(front(&params).contains(&Wah), "{frames} frames after a click at {at:?}");
        }
    }
}

// The view is the slot's: the pedal that is swapped in, on the slot the old one left, shows its
// face though the old one was turned to its More side
#[test]
fn test_a_pedal_that_is_swapped_in_shows_its_face() {
    use EffectKind::*;
    let params = GuitarAmpParams::default();
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (mut harness, view) = bank_harness(&params, &setter);
    let on = |kind| {
        let chain = params.chain.get();
        let block = chain.blocks().iter().find(|block| block.kind == kind).copied().unwrap();
        (block.slot, view.borrow().views.of(block.slot))
    };
    let (slot, _) = on(Drive);
    view.borrow_mut().views = more::Views::default().turned(slot);
    risen(&view, (Zone::Front, 0));
    view.borrow_mut().effects.as_mut().unwrap().swap = Some(slot);
    rest(&mut harness);
    assert_eq!(on(Drive), (slot, more::PedalView::More));
    // The default chain has every other kind already, and a second of one takes the free slot
    click(&mut harness, pedal_card(Reverb).center());
    assert!(!front(&params).contains(&Drive));
    assert_eq!(view.borrow().views, more::Views::default());
}

// Opened from a pedal, a click on a card puts that card's pedal in its place and the drawer stays
// for the next try; the card of the one that stands there does nothing
#[test]
fn test_a_card_takes_the_place_of_the_pedal_the_drawer_was_opened_from() {
    use EffectKind::*;
    let params = GuitarAmpParams::default();
    params.chain.put(half_chain());
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (mut harness, view) = bank_harness(&params, &setter);
    hover(&mut harness, pedal_rect(&params.chain.get(), Comp).center() + vec2(0.0, 40.0));
    click(&mut harness, chevron(&params.chain.get(), Comp));
    rest(&mut harness);
    for (picked, expected) in [
        (Eq, [Fuzz, Eq, Drive, Phaser]),
        (Eq, [Fuzz, Eq, Drive, Phaser]),
        (Wah, [Fuzz, Wah, Drive, Phaser]),
        (Comp, [Fuzz, Comp, Drive, Phaser]),
    ] {
        click(&mut harness, pedal_card(picked).center());
        assert_eq!(front(&params), expected, "after {picked:?}");
        assert_eq!(swapping(&view, &params.chain.get()), Some(picked));
    }
    assert_eq!(params.chain.get().blocks().len(), 7);
}

// With every slot taken none can be added, but one can still stand in another's place
#[test]
fn test_a_full_chain_takes_a_swap_and_no_more() {
    use EffectKind::*;
    let params = GuitarAmpParams::default();
    params.chain.put(sixteen_blocks());
    let before = front(&params);
    let gone = before.iter().position(|kind| *kind == Drive).unwrap();
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    // A window that shows all sixteen at full size
    let width = Line::of_chain(&params.chain.get()).width();
    let (mut harness, view) = line_harness(width as u32, WINDOW_HEIGHT, &params, &setter, 0.0);
    let on = bank::contents_rect(bank::risen_rect(width, WINDOW_HEIGHT as f32));
    let index = bank::CARDS.iter().position(|kind| *kind == Fuzz).unwrap();
    let fuzz = bank::card_rect(on, index).center();
    risen(&view, (Zone::Front, 1));
    rest(&mut harness);
    click(&mut harness, fuzz);
    assert_eq!(front(&params), before);
    let slot = params.chain.get().front()[gone].slot;
    view.borrow_mut().effects.as_mut().unwrap().swap = Some(slot);
    rest(&mut harness);
    click(&mut harness, fuzz);
    let mut expected = before;
    expected[gone] = Fuzz;
    assert_eq!(front(&params), expected);
}

// The pedal it was opened from goes (here by its cross): the drawer is there to add one then
#[test]
fn test_the_drawer_adds_when_the_pedal_it_was_opened_from_is_gone() {
    let params = GuitarAmpParams::default();
    params.chain.put(half_chain());
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (mut harness, view) = bank_harness(&params, &setter);
    risen(&view, (Zone::Front, 1));
    view.borrow_mut().effects.as_mut().unwrap().swap = Some(params.chain.get().front()[1].slot);
    rest(&mut harness);
    use EffectKind::*;
    params.chain.put(chain_of(&[Fuzz, Drive, Phaser], &[Chorus, Delay, Reverb]));
    rest(&mut harness);
    assert!(view.borrow().effects.as_ref().is_some_and(|sheet| sheet.swap.is_none()));
    click(&mut harness, pedal_card(Comp).center());
    assert_eq!(front(&params), [Fuzz, Comp, Drive, Phaser]);
}

// While the drawer is open the rig stands higher, so that the whole of every pedal is over the
// sheet and can be used there: a click on a foot switch does not close it, and the plus in a gap
// takes the drawer to that gap
#[test]
fn test_the_pedals_stand_over_the_open_drawer_and_can_be_used() {
    let params = GuitarAmpParams::default();
    params.chain.put(half_chain());
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (mut harness, view) = bank_harness(&params, &setter);
    risen(&view, (Zone::Front, 1));
    rest(&mut harness);
    let chain = params.chain.get();
    let up = vec2(0.0, lift_at_rest());
    let pedal = pedal_rect(&chain, EffectKind::Drive).translate(-up);
    let sheet_top = WINDOW_HEIGHT as f32 - bank::SHEET_HEIGHT;
    assert!(pedal.bottom() + 10.0 < sheet_top, "{pedal:?} under the sheet at {sheet_top}");
    assert!(pedal.top() > STRIP_Y + 40.0, "{pedal:?} under the strip");

    click(&mut harness, Pos2::new(pedal.center().x, pedal.top() + 273.0));
    assert!(view.borrow().effects.is_some(), "the foot switch closes the drawer");
    let plus = gap_plus(&chain, Zone::Front, 3) - up;
    hover(&mut harness, plus + vec2(0.0, -40.0));
    click(&mut harness, plus);
    assert_eq!(view.borrow().effects.as_ref().map(|sheet| sheet.from), Some((Zone::Front, 3)));
    // Beside the pedals is outside
    click(&mut harness, Pos2::new(60.0, pedal.center().y));
    assert!(view.borrow().effects.is_none());
    rest(&mut harness);
    // And the rig is back where it was
    click(&mut harness, gap_plus(&chain, Zone::Front, 2));
    assert_eq!(view.borrow().effects.as_ref().map(|sheet| sheet.from), Some((Zone::Front, 2)));
}

// Opened from a pedal, and with the pointer on a card: nothing moves once it has come to rest
#[test]
fn test_the_drawer_for_a_swap_at_rest_asks_for_no_repaint() {
    let params = GuitarAmpParams::default();
    params.chain.put(half_chain());
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (mut harness, view) = bank_harness(&params, &setter);
    risen(&view, (Zone::Front, 1));
    view.borrow_mut().effects.as_mut().unwrap().swap = Some(params.chain.get().front()[1].slot);
    hover(&mut harness, pedal_card(EffectKind::Wah).center());
    for _ in 0..40 {
        harness.step();
    }
    let delays: Vec<_> =
        harness.output().viewport_output.values().map(|viewport| viewport.repaint_delay).collect();
    assert!(delays.iter().all(|delay| *delay == std::time::Duration::MAX), "{delays:?}");
}

// What the drawer prints can be read: no word is cut off, under something or over another, none is
// faint, and nothing that takes a click lies over another, in the window as it is and at its
// smallest. The pedals' own print in the pictures is as it is on the pedals, and is left out
#[test]
fn test_the_drawers_print_is_whole_and_readable() {
    let params = GuitarAmpParams::default();
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    for (width, height) in [(WINDOW_WIDTH, WINDOW_HEIGHT), (MIN_WIDTH, MIN_HEIGHT)] {
        let (params, setter) = (&params, &setter);
        let zoom = height as f32 / WINDOW_HEIGHT as f32;
        let sheet = bank::risen_rect(width as f32 / zoom, height as f32 / zoom);
        let on = bank::contents_rect(sheet);
        let large = bank::panel_rect(on);
        // The pull on the sheet's edge is lower than what else is clicked: Close and Escape do the
        // same. It is the one thing that may be small
        let pull = Rect::from_center_size(sheet.center_top() + vec2(0.0, 11.0), vec2(152.0, 22.0));
        let pictures: Vec<Rect> = (0..bank::CARDS.len())
            .map(|index| bank::card_rect(on, index))
            .map(|card| card.with_max_x(card.left() + 88.0))
            .chain([large.with_max_x(large.left() + 300.0)])
            .collect();
        for kind in [EffectKind::Drive, EffectKind::Wah, EffectKind::Delay] {
            let (mut harness, view) = line_harness(width, height, params, setter, 0.0);
            risen(&view, (Zone::Front, 1));
            view.borrow_mut().effects.as_mut().unwrap().about = Some(kind);
            rest(&mut harness);
            let drawn = audit::capture(&mut harness);
            // The sheet's own print stands apart, the heading on the glass from the legend too
            let print: Vec<_> = drawn
                .texts
                .iter()
                .filter(|run| !run.text.is_empty())
                .map(|run| (run.rect / zoom, &run.text, run.covered))
                // A name in the glass's legend has its line before it
                .map(|(at, text, covered)| {
                    let legend = crate::trace::of(kind).names.contains(text);
                    let reach = if legend { drawer::legend_reach() } else { 0.0 };
                    (at.with_min_x(at.left() - reach), text, covered)
                })
                .filter(|(at, ..)| sheet.contains(at.center()))
                .filter(|(at, ..)| !pictures.iter().any(|picture| picture.contains(at.center())))
                .inspect(|(_, text, covered)| assert!(!covered, "{kind:?}: {text:?} is covered"))
                .map(|(at, text, _)| (at, text))
                .collect();
            assert!(print.iter().any(|(_, text)| *text == "ITS CONTROLS"), "{print:?}");
            for (index, (at, text)) in print.iter().enumerate() {
                for (other, beside) in &print[index + 1..] {
                    let apart = !at.shrink(1.0).intersects(other.shrink(1.0));
                    assert!(apart, "{kind:?} at {width} wide: {text:?} over {beside:?}");
                }
            }
            let faults: Vec<_> = drawn
                .faults()
                .into_iter()
                .map(|fault| (fault.rect / zoom, fault))
                .filter(|(at, _)| sheet.contains(at.center()))
                .filter(|(at, fault)| fault.kind != "small" || !pull.contains_rect(*at))
                .filter(|(at, _)| !pictures.iter().any(|picture| picture.contains(at.center())))
                .collect();
            assert!(faults.is_empty(), "{kind:?} at {width} wide: {faults:#?}");
        }
    }
}

/// Everything printed in `draw`, a picture `PEDAL_WIDTH` wide
fn printed(draw: impl Fn(&mut nih_plug_egui::egui::Ui, Rect)) -> Vec<String> {
    let ctx = Context::default();
    suite_common::ui::install(&ctx);
    let _ = ctx.run(RawInput::default(), |_| {});
    let face = Rect::from_min_size(Pos2::ZERO, vec2(PEDAL_WIDTH, PEDAL_HEIGHT));
    let drawn = || {
        ctx.run(RawInput::default(), |ctx| {
            nih_plug_egui::egui::CentralPanel::default().show(ctx, |ui| draw(ui, face));
        })
    };
    // What is drawn in a layer of its own shows from the second frame
    let _ = drawn();
    let output = drawn();
    let mut texts = Vec::new();
    let mut shapes: Vec<Shape> = output.shapes.into_iter().map(|shape| shape.shape).collect();
    while let Some(shape) = shapes.pop() {
        match shape {
            Shape::Vec(more) => shapes.extend(more),
            Shape::Text(text) => texts.push(text.galley.text().to_uppercase()),
            _ => {}
        }
    }
    texts
}

// What the panel says is on a pedal's More side is what its plate has: each of the knobs, by a word
// that stands for its name there, and no voicing that is not there to be picked
#[test]
fn test_the_more_side_told_about_is_the_one_on_the_plate() {
    for told in &crate::guide::PEDALS {
        let (count, lists) = (told.kind.more_count(), more::SHIPPED);
        let voicings = (0..count).any(|index| !(lists.steps)(told.kind, index).is_empty());
        assert_eq!(told.more.contains("voicing"), voicings, "{:?}: {}", told.kind, told.more);
        for index in 0..count.min(more::MORE_PLATE_KNOBS) {
            let caption = (lists.caption)(told.kind, index).to_lowercase();
            let word = match caption.as_str() {
                "blend" => "clean",
                "pre-dly" => "pre-delay",
                cut if cut.ends_with(" cut") => "cut",
                named => named,
            };
            assert!(told.more.contains(word), "{:?}: no {word} in {}", told.kind, told.more);
        }
    }
}

// The dials the drawer tells about are the ones on the pedal, by the names printed there, and the
// large picture in the panel has them too
#[test]
fn test_the_dials_told_about_are_the_ones_printed_on_the_pedal() {
    for told in &crate::guide::PEDALS {
        let params = GuitarAmpParams::default();
        params.chain.put(chain_of(&[told.kind], &[]));
        let host = NoHost;
        let setter = ParamSetter::new(&host);
        let (mut harness, _) = bank_harness(&params, &setter);
        let pedal = pedal_rect(&params.chain.get(), told.kind);
        let on_face: Vec<String> = audit::capture(&mut harness)
            .texts
            .into_iter()
            .filter(|run| pedal.contains_rect(run.rect))
            .map(|run| run.text.to_uppercase())
            .collect();
        let in_picture = printed(|ui, face| {
            crate::editor::paint_portrait(ui, face, told.kind, false);
        });
        for (name, _) in told.dials {
            let name = name.to_uppercase();
            assert!(on_face.contains(&name), "{:?} has no {name}: {on_face:?}", told.kind);
            // The Wah's rocker is its treadle there, between Toe and Heel
            assert!(
                in_picture.contains(&name) || name == "ROCKER",
                "the picture of {:?} has no {name}: {in_picture:?}",
                told.kind
            );
        }
    }
}

//! A standalone card with only one way out. All coordinates are logical and
//! derived from the authored boxes, not the runtime's control bounds.
use super::super::standalone::session_in;
use super::*;

const ENTRY: &str = r#"<!doctype html><head><style>
  body { margin:0 }
  aside { position:relative; width:256px; height:180px; background:white }
  #scroller { position:absolute; left:12px; top:10px; width:100px; height:70px;
              overflow:auto; transform-origin:top left; transform:scale(2) }
  #before { height:40px }
  #exit { display:block; width:100px; height:8px; margin:0; border:0; padding:0; background:red }
  #exit:hover { background:lime }
  #exit:active { background:yellow }
  #after { height:120px }
  @media (max-width:320px) { #scroller { height:10px } }
</style></head><body>
<header id="bar" data-htm-surface="panel">
  <button type="button" id="open" data-htm-element="action-button"
          data-htm-action="overlay.toggle" data-htm-target="details">Details</button>
</header>
<aside id="details" data-htm-surface="overlay" data-htm-keyboard-interactivity="on-demand">
  <div id="scroller"><div id="before"></div><button type="button" id="exit"
       data-htm-element="action-button" data-htm-action="overlay.close"></button><div id="after"></div></div>
</aside></body>"#;

fn resize(events: &LayerEventFixture, state: &mut State, owner: u64, width: u32) {
    let role = surface(state, owner).layer_surface.clone().unwrap();
    events.configure(state, &role, 2, width, 480);
    drain(events, state);
}

pub(in crate::wayland::tests) fn scrolled_cards() -> (TestPackage, LayerEventFixture, State) {
    let (fixture, events, mut state) = session_in(TestPackage::new("scroll-close"), ENTRY, true);
    for id in [41, 42] {
        events.advertise(&mut state, id);
    }
    drain(&events, &mut state);
    for bar in [0, 1].map(|i| state.output_instances[i].panel_owner()) {
        click(&mut state, bar, "open");
        drain(&events, &mut state);
    }
    let [card, other] = [0, 1].map(|i| state.output_instances[i].overlay_owner());
    resize(&events, &mut state, other, 400);
    let frames = [card, other].map(|id| surface(&state, id).summary.frames_committed);
    state.clear_pointer_focus();
    state.pointer_focus = Some(card);
    // y = 10 + 2*(40 + 8/2 - 25) = 48. The stationary viewport spans [10,150).
    state.pointer_move(card, 40., 48.);
    state.vertical_axis(25., 9);
    state.finish_axis_frame();
    drain(&events, &mut state);
    assert!(surface(&state, card).mapped && surface(&state, other).mapped);
    assert_eq!(
        surface(&state, card).summary.frames_committed,
        frames[0] + 1
    );
    assert_eq!(surface(&state, other).summary.frames_committed, frames[1]);
    assert_eq!(pixel(&frame(&mut state, card), 40, 48), [0, 255, 0, 255]);
    assert_eq!(pixel(&frame(&mut state, other), 40, 98), [255, 0, 0, 255]);
    (fixture, events, state)
}

#[test]
fn scrolled_close_survives_rejection_but_its_press_cannot_cross_publication() {
    let (fixture, events, mut state) = scrolled_cards();
    let [card, other] = [0, 1].map(|i| state.output_instances[i].overlay_owner());
    let docs = serials(&state);
    let path = fixture.0.join("desktop.html");
    // Replacement starts at scroll zero. Keep the new Close at the exact old
    // pointer position, but clip it entirely on the second (400px) output.
    let next = ENTRY
        .replace("height:40px", "height:15px")
        .replace("background:lime", "background:blue");
    std::fs::write(&path, next.replace("320px", "400px")).unwrap();
    let error = state.prepare_replacement().err().unwrap().to_string();
    assert!(error.contains("reachable overlay.close"), "{error}");
    assert_eq!(serials(&state), docs);
    assert_eq!(generation(&state), 1);
    assert_eq!(pixel(&frame(&mut state, card), 40, 48), [0, 255, 0, 255]);
    assert_eq!(pixel(&frame(&mut state, other), 40, 98), [255, 0, 0, 255]);

    state.pointer_button(card, true);
    assert_eq!(pixel(&frame(&mut state, card), 40, 48), [255, 255, 0, 255]);
    std::fs::write(path, next).unwrap();
    let candidate = state.prepare_replacement().unwrap();
    state.commit_replacement(candidate).unwrap();
    drain(&events, &mut state);
    assert_eq!(generation(&state), 2);
    assert_eq!(pixel(&frame(&mut state, card), 40, 48), [0, 0, 255, 255]);
    state.pointer_button(card, false);
    assert_eq!(state.manifest_actions, 2);
    state.pointer_button(card, true);
    state.pointer_button(card, false);
    assert_eq!(state.manifest_actions, 3);
    assert!(!surface(&state, card).mapped && surface(&state, other).mapped);
}

#[test]
fn fully_clipped_scrolled_close_dismisses_only_its_output_and_stays_idle() {
    let (_fixture, events, mut state) = scrolled_cards();
    let [card, other] = [0, 1].map(|i| state.output_instances[i].overlay_owner());
    let bar = state.output_instances[0].panel_owner();
    let frames = [card, other].map(|id| surface(&state, id).summary.frames_committed);
    // The viewport now ends at y=30, strictly above Close at [40,56).
    resize(&events, &mut state, card, 320);
    let closed = surface(&state, card);
    assert!(!closed.mapped && !closed.desired_mapped && closed.surface.is_none());
    assert_eq!(state.manifest_actions, 2);
    assert!(surface(&state, other).mapped);
    assert_eq!(surface(&state, other).summary.frames_committed, frames[1]);
    state.pointer_focus = Some(other);
    state.pointer_move(other, 40., 98.);
    state.pointer_button(other, true);
    state.pointer_button(other, false);
    drain(&events, &mut state);
    assert_eq!(state.manifest_actions, 3);
    assert!(!surface(&state, other).mapped);
    assert_eq!(surface(&state, card).summary.frames_committed, frames[0]);
    // A fresh 800px configure restores the viewport with the saved offset.
    click(&mut state, bar, "open");
    drain(&events, &mut state);
    assert!(surface(&state, card).mapped);
    assert_eq!(pixel(&frame(&mut state, card), 40, 48), [255, 0, 0, 255]);
    state.clear_pointer_focus();
    state.pointer_focus = Some(card);
    state.pointer_move(card, 40., 48.);
    state.pointer_button(card, true);
    state.pointer_button(card, false);
    assert_eq!(state.manifest_actions, 5);
    assert!(!surface(&state, card).mapped);
}

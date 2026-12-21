//! Chart tests. They assert relations (a connector never enters a card, every card has one drop,
//! the trunk stops at the first bar) at every role count and width, plus the state words and the
//! accessible name the screen reader gets (egui_kittest).

use super::card::over;
use super::layout::{ARROW, CARD_H, LINK_H, Wire, columns, layout};
use super::view::{Status, role_icon};
use super::{Card, CardView, chart, next_index};
use crate::theme::Tokens;
use crate::{icons, theme};
use craft_anything_ai::team::AgentState;
use egui::{Color32, Pos2, Rect, pos2};
use egui_kittest::kittest::Queryable as _;

const WIDTHS: [f32; 6] = [120.0, 210.0, 300.0, 480.0, 760.0, 1200.0];

/// Everything a wire paints as one rectangle: the line and its arrowhead.
fn wire_box(w: &Wire) -> Rect {
    let mut r = Rect::from_two_pos(w.from, w.to);
    if let Some(tip) = w.head {
        let half = ARROW * 0.6;
        r = r.union(Rect::from_min_max(pos2(tip.x - half, tip.y - ARROW), pos2(tip.x + half, tip.y)));
    }
    r
}

/// Whether a wire's box runs into a card's interior by more than half a pixel. Touching an edge is fine.
fn crosses(b: Rect, c: Rect) -> bool {
    b.min.x < c.max.x - 0.5 && c.min.x + 0.5 < b.max.x && b.min.y < c.max.y - 0.5 && c.min.y + 0.5 < b.max.y
}

#[test]
fn connectors_never_cross_a_card() {
    for roles in 0..=8 {
        for width in WIDTHS {
            let lay = layout(Pos2::ZERO, width, roles);
            let cards: Vec<Rect> = std::iter::once(lay.builder).chain(lay.cards.iter().copied()).collect();
            for wire in &lay.wires {
                let b = wire_box(wire);
                for card in &cards {
                    assert!(!crosses(b, *card), "roles {roles}, width {width}: wire {b:?} runs into card {card:?}");
                }
            }
        }
    }
}

#[test]
fn every_card_is_fed_by_exactly_one_drop_onto_its_top_edge() {
    for roles in 1..=8 {
        for width in WIDTHS {
            let lay = layout(Pos2::ZERO, width, roles);
            assert_eq!(lay.cards.len(), roles);
            for (i, card) in lay.cards.iter().enumerate() {
                let drops: Vec<&Wire> = lay.wires.iter().filter(|w| w.head.is_some() && w.feeds == (i..i + 1)).collect();
                assert_eq!(drops.len(), 1, "roles {roles}, width {width}: card {i} needs one drop");
                assert_eq!(drops[0].head, Some(card.center_top()));
            }
        }
    }
}

#[test]
fn the_trunk_stops_at_the_first_bar_and_cards_stay_in_the_width() {
    for roles in 1..=8 {
        for width in WIDTHS {
            let lay = layout(Pos2::ZERO, width, roles);
            let trunk = &lay.wires[0];
            assert_eq!(trunk.from, lay.builder.center_bottom());
            assert_eq!(trunk.to.y, lay.cards[0].top() - LINK_H / 2.0, "roles {roles}, width {width}: the trunk ends at the first row's bar");
            for r in std::iter::once(&lay.builder).chain(&lay.cards) {
                assert!(r.left() >= -0.01 && r.right() <= width + 0.01, "{r:?} outside width {width}");
            }
        }
    }
}

#[test]
fn the_chart_grows_one_row_at_a_time() {
    let width = 760.0;
    let cols = columns(width);
    assert_eq!(cols, 3, "the width this test assumes fits three cards");
    for roles in 0..=8 {
        let lay = layout(Pos2::ZERO, width, roles);
        let rows = roles.div_ceil(cols);
        assert_eq!(lay.size.y, CARD_H + rows as f32 * (LINK_H + CARD_H), "roles {roles}");
    }
}

#[test]
fn a_narrow_area_shrinks_the_card_instead_of_overflowing() {
    let lay = layout(Pos2::ZERO, 120.0, 2);
    assert!((lay.builder.width() - 120.0).abs() < 0.01, "{:?}", lay.builder);
    assert!(lay.cards.iter().all(|r| (r.width() - 120.0).abs() < 0.01));
}

#[test]
fn selected_fill_is_opaque_over_the_card() {
    let base = Color32::from_rgb(40, 40, 46);
    let translucent = Color32::from_rgba_unmultiplied(0x16, 0x59, 0xc4, 40);
    let mixed = over(translucent, base);
    assert_eq!(mixed.a(), 255, "the fill must not let a connector show through");
    assert!(mixed.r() > 0x16 && mixed.r() < base.r(), "a blend, not one colour: {mixed:?}");
    assert_eq!(over(Color32::from_rgba_unmultiplied(1, 2, 3, 0), base), base);
    assert_eq!(over(Color32::from_rgb(9, 8, 7), base), Color32::from_rgb(9, 8, 7));
}

#[test]
fn every_agent_state_maps_to_a_pill_word_and_an_icon() {
    let states = [
        AgentState::Running,
        AgentState::InTool("Bash".into()),
        AgentState::Idle,
        AgentState::Quiet,
        AgentState::Done,
        AgentState::Failed,
        AgentState::Stopped,
    ];
    let want = [Status::Working, Status::Working, Status::Waiting, Status::Quiet, Status::Done, Status::Failed, Status::Stopped];
    for (state, want) in states.iter().zip(want) {
        assert_eq!(Status::of(state), want, "{state:?}");
    }
    for status in [Status::NotStarted, Status::Working, Status::Waiting, Status::Quiet, Status::Done, Status::Failed, Status::Stopped] {
        assert!(icons::exists(status.icon()), "{status:?} needs an embedded icon");
        assert!(!status.label().is_empty(), "{status:?} needs words");
    }
}

#[test]
fn role_icons_are_embedded_and_stable_for_an_id() {
    for id in ["analyst", "asset-porter", "ui-rebuilder", "logic-porter", "tester", "x", "a-much-longer-role-id"] {
        assert!(icons::exists(role_icon(id)), "{id}");
        assert_eq!(role_icon(id), role_icon(id));
    }
}

#[test]
fn arrow_keys_wrap_between_cards() {
    assert_eq!(next_index(0, 3, true), 1);
    assert_eq!(next_index(2, 3, true), 0);
    assert_eq!(next_index(0, 3, false), 2);
    assert_eq!(next_index(0, 1, true), 0);
}

fn view(card: Card, title: &str, status: Status, now: &str, live: bool) -> CardView {
    CardView { card, title: title.into(), tag: String::new(), icon: "bot", status, now: now.into(), detail: vec!["2 tool call(s)".into()], live }
}

#[test]
fn a_card_names_its_title_state_and_current_step_and_takes_a_click() {
    let builder = view(Card::Builder, "Builder (Claude Code)", Status::Waiting, "", false);
    let cards = vec![
        view(Card::Role("analyst".into()), "Analyst", Status::Working, "Now: Read notes.md", true),
        view(Card::Role("tester".into()), "Tester", Status::NotStarted, "", false),
    ];
    // egui applies installed fonts on the next pass, so the first pass only installs them.
    let mut fonted = false;
    let mut h = egui_kittest::Harness::new_ui_state(
        move |ui, sel: &mut Card| {
            if !fonted {
                theme::install_fonts(ui.ctx());
                fonted = true;
                ui.ctx().request_repaint();
                return;
            }
            let t = Tokens::get(ui.ctx());
            if let Some(pick) = chart(ui, &t, &builder, &cards, sel) {
                *sel = pick;
            }
        },
        Card::Builder,
    );
    // First step installs the fonts; the second draws the chart. Stepping, not running: a live card
    // asks for a timed repaint, and the card is checked frame by frame.
    h.step();
    h.step();
    h.get_by_label_contains("Analyst, Working, Now: Read notes.md");
    h.get_by_label_contains("Tester, Not started");
    h.get_by_label_contains("Tester, Not started").click();
    h.step();
    h.step();
    assert_eq!(*h.state(), Card::Role("tester".into()));
}

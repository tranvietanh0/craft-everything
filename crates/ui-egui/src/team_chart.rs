//! The Team tab's org chart: the builder's card on top, one card per role on the project's team
//! below it, joined by connectors, and a card for helpers that aren't a role. A card lights up while
//! a subagent works as its role. Cards take keyboard focus (Tab, or the arrow keys between cards);
//! Enter or a click selects one.

mod card;
mod layout;
mod links;
#[cfg(test)]
mod tests;
mod view;

pub use view::{CardView, builder_card, file_line, others_card, role_card};

use crate::theme::Tokens;
use egui::{Key, Pos2, Response, Sense, Ui};

/// Which card is selected.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub enum Card {
    #[default]
    Builder,
    Role(String),
    Others,
}

/// The chart: `builder` on top, `cards` below. Returns the card picked this frame.
pub fn chart(ui: &mut Ui, t: &Tokens, builder: &CardView, cards: &[CardView], selected: &Card) -> Option<Card> {
    let width = ui.available_width();
    let probe = layout::layout(Pos2::ZERO, width, cards.len());
    let (area, _) = ui.allocate_exact_size(probe.size, Sense::hover());
    let lay = layout::layout(area.min, width, cards.len());
    let live: Vec<bool> = cards.iter().map(|c| c.live).collect();
    links::paint(ui.painter(), t, &lay.wires, &live);
    let views = || std::iter::once(builder).chain(cards);
    let rects = std::iter::once(lay.builder).chain(lay.cards.iter().copied());
    let mut resps: Vec<Response> = Vec::with_capacity(cards.len() + 1);
    for (view, rect) in views().zip(rects) {
        resps.push(card::paint(ui, t, view, rect, *selected == view.card));
    }
    let forward = ui.input(|i| i.key_pressed(Key::ArrowRight) || i.key_pressed(Key::ArrowDown));
    let back = ui.input(|i| i.key_pressed(Key::ArrowLeft) || i.key_pressed(Key::ArrowUp));
    if let (Some(i), true) = (resps.iter().position(Response::has_focus), forward != back) {
        resps[next_index(i, resps.len(), forward)].request_focus();
    }
    let mut picked = None;
    for (view, resp) in views().zip(&resps) {
        if resp.clicked() {
            resp.request_focus();
            picked = Some(view.card.clone());
        }
    }
    picked
}

/// The card after (`forward`) or before `i` among `count` cards, wrapping round. `count` is at least 1.
fn next_index(i: usize, count: usize, forward: bool) -> usize {
    if forward { (i + 1) % count } else { (i + count - 1) % count }
}

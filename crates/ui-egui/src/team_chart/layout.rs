//! Where the chart's cards and connectors go. Pure geometry, no painting, so the layout is tested
//! without a window. Every connector runs inside the gap between two rows of cards, never over a
//! card: the trunk stops at the first row's bar, and each later row is fed from the gap above it.

use crate::theme;
use egui::{Pos2, Rect, Vec2, pos2, vec2};
use std::ops::Range;

/// A card's size, at most this wide. A narrower area shrinks the card to fit.
pub const CARD_W: f32 = 210.0;
pub const CARD_H: f32 = 140.0;
pub const GAP: f32 = theme::space::MD;
/// The gap between two rows: the bar runs across its middle and each drop ends at a card's top.
pub const LINK_H: f32 = theme::space::XXL;
/// The arrowhead at the end of each drop: its base sits this far above the card's top edge.
pub const ARROW: f32 = 6.0;

/// One connector: a straight line, and an arrowhead tip when it ends at a card.
pub struct Wire {
    pub from: Pos2,
    pub to: Pos2,
    /// The arrowhead's tip, on a card's top edge.
    pub head: Option<Pos2>,
    /// The role cards it carries work to (indexes into the roles, not the builder). Lit while one works.
    pub feeds: Range<usize>,
}

pub struct Layout {
    pub size: Vec2,
    pub builder: Rect,
    pub cards: Vec<Rect>,
    pub wires: Vec<Wire>,
}

/// How many cards fit across `width`, one at least.
pub fn columns(width: f32) -> usize {
    (((width + GAP) / (CARD_W + GAP)).floor() as usize).max(1)
}

/// The chart for `roles` role cards in an area `width` wide, from `origin`.
pub fn layout(origin: Pos2, width: f32, roles: usize) -> Layout {
    let width = width.max(0.0);
    let card_w = CARD_W.min(width);
    let cols = columns(width);
    let cx = origin.x + width / 2.0;
    let row_top = |row: usize| origin.y + CARD_H + LINK_H + row as f32 * (CARD_H + LINK_H);
    let builder = Rect::from_min_size(pos2(cx - card_w / 2.0, origin.y), vec2(card_w, CARD_H));
    let mut cards = Vec::with_capacity(roles);
    let mut wires = Vec::new();
    let mut row_start = 0;
    while row_start < roles {
        let row = row_start / cols;
        let row_end = (row_start + cols).min(roles);
        let n = row_end - row_start;
        let row_w = n as f32 * card_w + (n as f32 - 1.0) * GAP;
        let left = cx - row_w / 2.0;
        let top = row_top(row);
        let bar_y = top - LINK_H / 2.0;
        let xs: Vec<f32> = (0..n).map(|i| left + card_w / 2.0 + i as f32 * (card_w + GAP)).collect();
        for &x in &xs {
            cards.push(Rect::from_min_size(pos2(x - card_w / 2.0, top), vec2(card_w, CARD_H)));
        }
        if row == 0 {
            wires.push(Wire { from: builder.center_bottom(), to: pos2(cx, bar_y), head: None, feeds: 0..roles });
        } else {
            let gap_top = top - LINK_H;
            wires.push(Wire { from: pos2(cx, gap_top), to: pos2(cx, bar_y), head: None, feeds: row_start..roles });
        }
        let bar_left = xs.first().copied().unwrap_or(cx).min(cx);
        let bar_right = xs.last().copied().unwrap_or(cx).max(cx);
        wires.push(Wire { from: pos2(bar_left, bar_y), to: pos2(bar_right, bar_y), head: None, feeds: row_start..row_end });
        for (i, &x) in xs.iter().enumerate() {
            let card = row_start + i;
            wires.push(Wire { from: pos2(x, bar_y), to: pos2(x, top - ARROW), head: Some(pos2(x, top)), feeds: card..card + 1 });
        }
        row_start = row_end;
    }
    let rows = roles.div_ceil(cols);
    let size = vec2(width, CARD_H + rows as f32 * (LINK_H + CARD_H));
    Layout { size, builder, cards, wires }
}

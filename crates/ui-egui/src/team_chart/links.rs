//! The connectors: a trunk from the builder, a bar across each row, a drop and arrowhead to each
//! card. A wire is lit (accent, thicker) while a card it feeds is working.

use super::layout::{ARROW, Wire};
use crate::theme::Tokens;
use egui::{Color32, Painter, Pos2, Shape, Stroke, pos2};

const QUIET_W: f32 = 1.5;
const LIT_W: f32 = 2.5;

pub fn paint(p: &Painter, t: &Tokens, wires: &[Wire], live: &[bool]) {
    for wire in wires {
        let lit = live.get(wire.feeds.clone()).is_some_and(|s| s.iter().any(|&l| l));
        let (colour, width) = if lit { (t.accent, LIT_W) } else { (t.field_border, QUIET_W) };
        p.line_segment([wire.from, wire.to], Stroke::new(width, colour));
        if let Some(tip) = wire.head {
            arrowhead(p, tip, colour);
        }
    }
}

fn arrowhead(p: &Painter, tip: Pos2, colour: Color32) {
    let half = ARROW * 0.6;
    let points = vec![tip, pos2(tip.x - half, tip.y - ARROW), pos2(tip.x + half, tip.y - ARROW)];
    p.add(Shape::convex_polygon(points, colour, Stroke::NONE));
}

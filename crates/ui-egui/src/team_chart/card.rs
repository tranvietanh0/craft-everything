//! One card, painted: an icon tile with the title and role id, a status pill (icon and words, plus a
//! pulsing dot while it works), the current step and the counts. Fills are opaque so no connector
//! shows through a card. The name a screen reader hears starts with the visible title.

use super::view::CardView;
use crate::theme::{self, Tokens};
use crate::{icons, widgets};
use egui::{Color32, FontId, Galley, Painter, Pos2, Rect, Response, RichText, Sense, Stroke, TextWrapMode, Ui, Vec2, WidgetText, pos2, vec2};
use std::sync::Arc;
use std::time::Duration;

const TILE: f32 = 28.0;
const PILL_H: f32 = 20.0;
const PILL_PAD: f32 = theme::space::SM;
const DOT: f32 = 6.0;

/// `top` drawn over the opaque `base`. The result is opaque: nothing behind the card shows through.
pub fn over(top: Color32, base: Color32) -> Color32 {
    let a = f32::from(top.a()) / 255.0;
    let mix = |t: u8, b: u8| (f32::from(t) * a + f32::from(b) * (1.0 - a)).round() as u8;
    Color32::from_rgb(mix(top.r(), base.r()), mix(top.g(), base.g()), mix(top.b(), base.b()))
}

fn with_alpha(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

/// One line of text, cut with an ellipsis when it doesn't fit `width`.
fn fit(ui: &Ui, text: &str, font: FontId, colour: Color32, width: f32) -> Arc<Galley> {
    WidgetText::from(RichText::new(text).font(font).color(colour)).into_galley(ui, Some(TextWrapMode::Truncate), width.max(0.0), egui::FontSelection::Default)
}

/// Paints a caption line at `at` and returns its height.
fn line(p: &Painter, ui: &Ui, text: &str, colour: Color32, at: Pos2, width: f32) -> f32 {
    let g = fit(ui, text, FontId::proportional(theme::CAPTION), colour, width);
    let h = g.size().y;
    p.galley(at, g, colour);
    h
}

/// Paints one card and returns its response (click, focus, hover).
pub fn paint(ui: &mut Ui, t: &Tokens, view: &CardView, rect: Rect, selected: bool) -> Response {
    let id = ui.id().with(("team-card", &view.card));
    let resp = ui.interact(rect, id, Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let h = widgets::hover_t(ui, &resp);
    let body = if selected { over(t.accent_soft, t.card) } else { over(with_alpha(t.hover, (h * 255.0) as u8), t.card) };
    let edge = if selected {
        Stroke::new(2.0, t.accent_ink)
    } else if view.live {
        Stroke::new(1.5, t.accent)
    } else {
        Stroke::new(1.0, theme::mix(t.card_border, t.field_border, h))
    };
    ui.painter().rect_filled(rect.translate(vec2(0.0, 2.0)), t.radius_lg, t.shadow.gamma_multiply(0.5));
    ui.painter().rect(rect, t.radius_lg, body, edge, egui::StrokeKind::Inside);
    let inner = rect.shrink(theme::space::MD);
    let p = ui.painter().with_clip_rect(rect.shrink(theme::space::XS));
    let tile = Rect::from_min_size(inner.min, Vec2::splat(TILE));
    p.rect_filled(tile, t.radius, over(with_alpha(t.accent, 40), body));
    icons::paint(ui, tile, view.icon, theme::icon::MD, t.accent_ink);
    let text_x = tile.right() + theme::space::SM;
    let check = if selected { theme::icon::SM + theme::space::XS } else { 0.0 };
    let text_w = inner.right() - text_x - check;
    let title = fit(ui, &view.title, theme::semibold(theme::SMALL), t.text, text_w);
    let mut y = inner.top() + title.size().y;
    p.galley(pos2(text_x, inner.top()), title, t.text);
    if !view.tag.is_empty() {
        let tag = fit(ui, &view.tag, theme::mono(theme::CAPTION), t.text_faint, text_w);
        let tag_h = tag.size().y;
        p.galley(pos2(text_x, y), tag, t.text_faint);
        y += tag_h;
    }
    y = y.max(tile.bottom());
    if selected {
        icons::paint(
            ui,
            Rect::from_min_size(pos2(inner.right() - theme::icon::SM, inner.top()), Vec2::splat(theme::icon::SM)),
            "check",
            theme::icon::SM,
            t.accent_ink,
        );
    }
    y += theme::space::XS;
    let colour = view.status.colour(t);
    let dot = if view.live { DOT + theme::space::XS } else { 0.0 };
    let label_w = inner.width() - 2.0 * PILL_PAD - theme::icon::SM - theme::space::XS - dot;
    let label = fit(ui, &view.status.label(), FontId::proportional(theme::CAPTION), colour, label_w);
    let pill_w = 2.0 * PILL_PAD + theme::icon::SM + theme::space::XS + dot + label.size().x;
    let pill = Rect::from_min_size(pos2(inner.left(), y), vec2(pill_w, PILL_H));
    let pill_bg = over(with_alpha(colour, 40), body);
    p.rect_filled(pill, PILL_H / 2.0, pill_bg);
    let icon_rect = Rect::from_min_size(pos2(pill.left() + PILL_PAD, pill.top()), vec2(theme::icon::SM, PILL_H));
    icons::paint(ui, icon_rect, view.status.icon(), theme::icon::SM, colour);
    p.galley(pos2(icon_rect.right() + theme::space::XS, pill.top() + (PILL_H - label.size().y) / 2.0), label, colour);
    if view.live {
        let pulse = 0.5 + 0.5 * ((ui.input(|i| i.time) as f32) * 3.0).sin();
        let radius = DOT / 2.0 * (0.75 + 0.25 * pulse);
        let at = pos2(pill.right() - PILL_PAD - DOT / 2.0, pill.center().y);
        p.circle_filled(at, radius, over(with_alpha(colour, (110.0 + 145.0 * pulse) as u8), pill_bg));
        ui.ctx().request_repaint_after(Duration::from_millis(100));
    }
    y = pill.bottom() + theme::space::XS;
    if !view.now.is_empty() {
        y += line(&p, ui, &view.now, t.text, pos2(inner.left(), y), inner.width());
    }
    for text in view.detail.iter().take(2) {
        y += line(&p, ui, text, t.text_dim, pos2(inner.left(), y), inner.width());
    }
    widgets::focus_ring(ui, &resp, rect);
    let mut name = format!("{}, {}", view.title, view.status.label());
    for part in std::iter::once(&view.now).chain(&view.detail).filter(|s| !s.is_empty()) {
        name.push_str(", ");
        name.push_str(part);
    }
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, selected, &name));
    resp
}

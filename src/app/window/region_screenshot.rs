use egui::{
    Align2, Color32, Context, CursorIcon, FontId, Id, Order, Pos2, Rect, Sense, Stroke, StrokeKind,
    Vec2,
};

/// Minimum selection size in UI points before a capture is taken.
const MIN_SELECTION_SIZE: f32 = 4.0;
const DIM_COLOR: Color32 = Color32::from_black_alpha(140);
const SELECTION_BORDER: Color32 = Color32::from_rgb(255, 255, 255);
const INSTRUCTION_BG: Color32 = Color32::from_black_alpha(180);

#[derive(Debug, Clone, Copy)]
pub struct PendingRegionCapture {
    pub selection: Rect,
    pub viewport: Rect,
}

#[derive(Debug)]
pub struct RegionScreenshotState {
    pub active: bool,
    pub viewport_rect: Rect,
    pub pending: Option<PendingRegionCapture>,
    drag_start: Option<Pos2>,
}

impl Default for RegionScreenshotState {
    fn default() -> Self {
        Self {
            active: false,
            viewport_rect: Rect::ZERO,
            pending: None,
            drag_start: None,
        }
    }
}

impl RegionScreenshotState {
    pub fn begin(&mut self) {
        self.active = true;
        self.drag_start = None;
    }

    pub fn cancel(&mut self) {
        self.active = false;
        self.drag_start = None;
    }
}

/// Draw a Windows-style region snipping overlay.
///
/// Returns the selected rectangle in viewport points when the user finishes dragging.
pub fn region_screenshot_overlay(ctx: &Context, state: &mut RegionScreenshotState) -> Option<Rect> {
    if !state.active {
        return None;
    }

    let mut captured = None;
    let screen = ctx.content_rect();

    ctx.set_cursor_icon(CursorIcon::Crosshair);

    egui::Area::new(Id::new("region_screenshot_overlay"))
        .fixed_pos(screen.min)
        .order(Order::Foreground)
        .interactable(true)
        .show(ctx, |ui| {
            let response = ui.allocate_rect(screen, Sense::click_and_drag());
            let painter = ui.painter();

            let pointer_pos = response
                .interact_pointer_pos()
                .or_else(|| ui.input(|i| i.pointer.hover_pos()))
                .or_else(|| ui.input(|i| i.pointer.latest_pos()));

            if response.drag_started()
                && let Some(pos) = pointer_pos
            {
                state.drag_start = Some(pos);
            }

            let selection = state.drag_start.and_then(|start| {
                pointer_pos.map(|end| Rect::from_two_pos(start, end).intersect(screen))
            });

            if let Some(selection) = selection.filter(|rect| rect.is_positive()) {
                dim_around_selection(painter, screen, selection);
                painter.rect_stroke(
                    selection,
                    0.0,
                    Stroke::new(1.0, SELECTION_BORDER),
                    StrokeKind::Outside,
                );

                let ppp = ui.pixels_per_point();
                let width_px = (selection.width() * ppp).round() as u32;
                let height_px = (selection.height() * ppp).round() as u32;
                let size_text = format!("{width_px} × {height_px}");
                let label_pos = Pos2::new(
                    selection.center().x,
                    (selection.max.y + 8.0).min(screen.max.y - 20.0),
                );
                painter.text(
                    label_pos,
                    Align2::CENTER_TOP,
                    size_text,
                    FontId::proportional(14.0),
                    Color32::WHITE,
                );
            } else {
                painter.rect_filled(screen, 0.0, DIM_COLOR);
            }

            let instruction_pos = Pos2::new(screen.center().x, screen.min.y + 16.0);
            let instruction = "Drag to select a region  •  Esc to cancel";
            let galley = painter.layout_no_wrap(
                instruction.to_owned(),
                FontId::proportional(16.0),
                Color32::WHITE,
            );
            let text_rect = Rect::from_center_size(
                instruction_pos + Vec2::new(0.0, galley.size().y * 0.5),
                galley.size() + Vec2::splat(16.0),
            );
            painter.rect_filled(text_rect, 4.0, INSTRUCTION_BG);
            painter.galley(text_rect.min + Vec2::splat(8.0), galley, Color32::WHITE);

            let cancelled = ui.input_mut(|i| {
                i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)
                    || i.pointer.secondary_released()
            });
            if cancelled {
                state.cancel();
                return;
            }

            if response.drag_stopped()
                && let Some(selection) = selection
                && selection.width() >= MIN_SELECTION_SIZE
                && selection.height() >= MIN_SELECTION_SIZE
            {
                captured = Some(selection);
                state.cancel();
            }
        });

    captured
}

fn dim_around_selection(painter: &egui::Painter, screen: Rect, selection: Rect) {
    let selection = selection.intersect(screen);
    // Top
    painter.rect_filled(
        Rect::from_min_max(screen.min, Pos2::new(screen.max.x, selection.min.y)),
        0.0,
        DIM_COLOR,
    );
    // Bottom
    painter.rect_filled(
        Rect::from_min_max(Pos2::new(screen.min.x, selection.max.y), screen.max),
        0.0,
        DIM_COLOR,
    );
    // Left
    painter.rect_filled(
        Rect::from_min_max(
            Pos2::new(screen.min.x, selection.min.y),
            Pos2::new(selection.min.x, selection.max.y),
        ),
        0.0,
        DIM_COLOR,
    );
    // Right
    painter.rect_filled(
        Rect::from_min_max(
            Pos2::new(selection.max.x, selection.min.y),
            Pos2::new(screen.max.x, selection.max.y),
        ),
        0.0,
        DIM_COLOR,
    );
}

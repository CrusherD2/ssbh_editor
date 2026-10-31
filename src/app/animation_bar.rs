use egui::{Button, DragValue, Pos2, Sense, Stroke, StrokeKind, Ui, Vec2};

use crate::AnimationState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnimationBarAction {
    ScreenshotToClipboard,
    RegionScreenshot,
    RecordGifToClipboard,
}

pub fn display_animation_bar(
    ui: &mut Ui,
    animation_state: &mut AnimationState,
    final_frame_index: f32,
    is_recording_gif: bool,
    is_selecting_region: bool,
) -> Option<AnimationBarAction> {
    let mut action = None;

    // TODO: Find a better layout for this.
    ui.vertical(|ui| {
        ui.horizontal(|ui| {
            if ui
                .button("Screenshot")
                .on_hover_text("Capture the viewport at 2K (2560x1440) and copy it to the clipboard.")
                .clicked()
            {
                action = Some(AnimationBarAction::ScreenshotToClipboard);
            }

            if region_select_icon_button(ui, is_selecting_region)
                .on_hover_text(
                    "Select a region of the window to screenshot, like the Windows snipping tool.",
                )
                .clicked()
            {
                action = Some(AnimationBarAction::RegionScreenshot);
            }

            if ui
                .add_enabled(!is_recording_gif, Button::new("Record GIF"))
                .on_hover_text(
                    "Record the full animation at HD (1920x1080) as a GIF and copy it to the clipboard.",
                )
                .clicked()
            {
                action = Some(AnimationBarAction::RecordGifToClipboard);
            }

            ui.separator();

            ui.label("Speed");
            ui.add(
                DragValue::new(&mut animation_state.playback_speed)
                    .min_decimals(2)
                    .speed(0.01)
                    .range(0.25..=2.0),
            );

            // TODO: Custom checkbox widget so label is on the left side.
            ui.checkbox(&mut animation_state.should_loop, "Loop");
            if ui
                .checkbox(&mut animation_state.whole_frames, "Whole frames")
                .on_hover_text(
                    "Play only whole frames instead of interpolating between them. Useful for animations with hard cuts.",
                )
                .changed()
                && animation_state.whole_frames
            {
                animation_state.current_frame = animation_state.current_frame.floor();
                animation_state.whole_frame_remainder = 0.0;
                animation_state.should_update_animations = true;
            }
        });
        ui.horizontal_centered(|ui| {
            // TODO: How to fill available space?
            // TODO: Get the space that would normally be taken up by the central panel?
            ui.spacing_mut().slider_width = (ui.available_width() - 520.0).max(0.0);

            // Only round frames when not interpolating so playback can use sub-frames.
            let step = if animation_state.is_playing && !animation_state.whole_frames {
                0.0
            } else {
                1.0
            };

            let response = ui.add(
                // TODO: Show ticks?
                egui::Slider::new(&mut animation_state.current_frame, 0.0..=final_frame_index)
                    .step_by(step)
                    .show_value(false),
            );
            if response.hovered() {
                ui.input_mut(|i| {
                    if i.consume_key(egui::Modifiers::default(), egui::Key::ArrowLeft) {
                        //Go back one frame
                        animation_state.current_frame =
                            (animation_state.current_frame - 1.0).ceil();
                        animation_state.should_update_animations = true;
                    } else if i.consume_key(egui::Modifiers::default(), egui::Key::ArrowRight) {
                        //Go forward one frame
                        animation_state.current_frame =
                            (animation_state.current_frame + 1.0).floor();
                        animation_state.should_update_animations = true;
                    } else if i.consume_key(egui::Modifiers::COMMAND, egui::Key::ArrowLeft) {
                        //Go back to first frame
                        animation_state.current_frame = 0.0;
                        animation_state.should_update_animations = true;
                    } else if i.consume_key(egui::Modifiers::COMMAND, egui::Key::ArrowRight) {
                        //Go forward to last frame
                        animation_state.current_frame = final_frame_index;
                        animation_state.should_update_animations = true;
                    } else if i.consume_key(egui::Modifiers::default(), egui::Key::ArrowUp) {
                        //Speed up by 0.01
                        animation_state.playback_speed += 0.01;
                    } else if i.consume_key(egui::Modifiers::default(), egui::Key::ArrowDown) {
                        //Slow down by 0.01
                        animation_state.playback_speed -= 0.01;
                    } else if i.consume_key(egui::Modifiers::COMMAND, egui::Key::ArrowUp) {
                        //Speed up to multiple of 0.25
                        animation_state.playback_speed =
                            (animation_state.playback_speed * 4.0 + 1.0).floor() / 4.0;
                    } else if i.consume_key(egui::Modifiers::COMMAND, egui::Key::ArrowDown) {
                        //Slow down to multiple of 0.25
                        animation_state.playback_speed =
                            (animation_state.playback_speed * 4.0 - 1.0).ceil() / 4.0;
                    }
                })
            };

            if response.changed() {
                // Manually trigger an update in case the playback is paused.
                animation_state.should_update_animations = true;
            }

            // Use a separate widget from the slider value to force the size.
            // This reduces the chances of the widget resizing during animations.

            let size = [60.0, 30.0];
            if animation_state.is_playing {
                // Nest these conditions to avoid displaying both "Pause" and "Play" at once.
                if ui.add_sized(size, Button::new("Pause")).clicked() {
                    animation_state.is_playing = false;
                }
            } else if ui.add_sized(size, Button::new("Play")).clicked() {
                animation_state.is_playing = true;
            }

            let mut frame_value = egui::DragValue::new(&mut animation_state.current_frame)
                .range(0.0..=final_frame_index);
            if animation_state.whole_frames {
                frame_value = frame_value.min_decimals(0).max_decimals(0).speed(1.0);
            }
            if ui.add_sized([60.0, 20.0], frame_value).changed() {
                // Manually trigger an update in case the playback is paused.
                animation_state.should_update_animations = true;
            }
            ui.label(format!("/ {final_frame_index}"));
        });
    });

    action
}

fn region_select_icon_button(ui: &mut Ui, selected: bool) -> egui::Response {
    let height = ui.spacing().interact_size.y;
    let size = Vec2::new(height + 6.0, height);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let visuals = ui.style().interact_selectable(&response, selected);

    ui.painter().rect(
        rect,
        visuals.corner_radius,
        visuals.weak_bg_fill,
        visuals.bg_stroke,
        StrokeKind::Inside,
    );

    let icon = rect.shrink2(Vec2::new(6.0, 5.0));
    let stroke = Stroke::new(1.5, visuals.fg_stroke.color);
    let arm = 4.5;
    let painter = ui.painter();
    draw_corner(
        painter,
        icon.left_top(),
        Vec2::new(arm, 0.0),
        Vec2::new(0.0, arm),
        stroke,
    );
    draw_corner(
        painter,
        icon.right_top(),
        Vec2::new(-arm, 0.0),
        Vec2::new(0.0, arm),
        stroke,
    );
    draw_corner(
        painter,
        icon.left_bottom(),
        Vec2::new(arm, 0.0),
        Vec2::new(0.0, -arm),
        stroke,
    );
    draw_corner(
        painter,
        icon.right_bottom(),
        Vec2::new(-arm, 0.0),
        Vec2::new(0.0, -arm),
        stroke,
    );

    response
}

fn draw_corner(
    painter: &egui::Painter,
    origin: Pos2,
    along_x: Vec2,
    along_y: Vec2,
    stroke: Stroke,
) {
    painter.line_segment([origin, origin + along_x], stroke);
    painter.line_segment([origin, origin + along_y], stroke);
}

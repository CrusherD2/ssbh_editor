use crate::{model_folder::ModelFolderState, path::folder_display_name};
use egui::{DragValue, Grid, ScrollArea};

/// A window for offsetting loaded models in the viewport.
///
/// This is useful for side-by-side comparisons or previewing duo characters
/// together. Offsets only affect rendering and never modify the model files.
pub fn move_tool_window(
    ctx: &egui::Context,
    open: &mut bool,
    spacing: &mut f32,
    models: &mut [ModelFolderState],
) {
    egui::Window::new("Move Models")
        .open(open)
        .resizable(true)
        .default_size([450.0, 300.0])
        .show(ctx, |ui| {
            ui.label(
                "Offset each loaded model in the viewport for side-by-side comparisons. \
                 This only affects rendering and does not change the model files.",
            );
            ui.separator();

            ui.horizontal(|ui| {
                if ui
                    .button("Arrange Side by Side")
                    .on_hover_text("Spread all loaded models evenly along the X axis.")
                    .clicked()
                {
                    arrange_side_by_side(models, *spacing);
                }

                ui.label("Spacing");
                ui.add(
                    DragValue::new(spacing)
                        .speed(0.5)
                        .range(0.0..=f32::INFINITY),
                );

                if ui.button("Reset All").clicked() {
                    for model in models.iter_mut() {
                        model.model_translation = glam::Vec3::ZERO;
                    }
                }
            });
            ui.separator();

            if models.is_empty() {
                ui.label("No models loaded.");
                return;
            }

            ScrollArea::vertical()
                .auto_shrink([false; 2])
                .show(ui, |ui| {
                    Grid::new("move_tool_grid")
                        .num_columns(5)
                        .striped(true)
                        .show(ui, |ui| {
                            ui.label("Model");
                            ui.label("X");
                            ui.label("Y");
                            ui.label("Z");
                            ui.label("");
                            ui.end_row();

                            for model in models.iter_mut() {
                                ui.label(folder_display_name(model));
                                ui.add(DragValue::new(&mut model.model_translation.x).speed(0.25));
                                ui.add(DragValue::new(&mut model.model_translation.y).speed(0.25));
                                ui.add(DragValue::new(&mut model.model_translation.z).speed(0.25));
                                if ui.button("Reset").clicked() {
                                    model.model_translation = glam::Vec3::ZERO;
                                }
                                ui.end_row();
                            }
                        });
                });
        });
}

/// Spread models evenly along the X axis, centered around the origin.
fn arrange_side_by_side(models: &mut [ModelFolderState], spacing: f32) {
    let count = models.len();
    if count == 0 {
        return;
    }

    let start = -(count as f32 - 1.0) * 0.5 * spacing;
    for (i, model) in models.iter_mut().enumerate() {
        model.model_translation = glam::Vec3::new(start + i as f32 * spacing, 0.0, 0.0);
    }
}

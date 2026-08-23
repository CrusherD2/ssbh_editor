use crate::app::ScreenshotSettings;
use egui::DragValue;

pub fn screenshot_settings_window(
    ctx: &egui::Context,
    open: &mut bool,
    settings: &mut ScreenshotSettings,
) -> bool {
    let mut changed = false;

    egui::Window::new("Screenshot Settings")
        .resizable(false)
        .open(open)
        .show(ctx, |ui| {
            ui.heading("Resolution Settings");
            ui.separator();

            ui.checkbox(&mut settings.use_custom_resolution, "Use Custom Resolution")
                .on_hover_text("When enabled, screenshots will use the custom resolution instead of the viewport size.");

            ui.add_space(8.0);

            ui.label("Custom Resolution:");
            ui.horizontal(|ui| {
                ui.label("Width:");
                ui.add(DragValue::new(&mut settings.custom_width)
                    .range(1..=8192)
                    .speed(1.0));
                
                ui.label("Height:");
                ui.add(DragValue::new(&mut settings.custom_height)
                    .range(1..=8192)
                    .speed(1.0));
            });

            ui.add_space(8.0);

            // Common resolution presets
            ui.label("Common Resolutions:");
            ui.horizontal(|ui| {
                if ui.button("1920x1080").clicked() {
                    settings.custom_width = 1920;
                    settings.custom_height = 1080;
                    changed = true;
                }
                if ui.button("2560x1440").clicked() {
                    settings.custom_width = 2560;
                    settings.custom_height = 1440;
                    changed = true;
                }
                if ui.button("3840x2160").clicked() {
                    settings.custom_width = 3840;
                    settings.custom_height = 2160;
                    changed = true;
                }
            });

            ui.horizontal(|ui| {
                if ui.button("1280x720").clicked() {
                    settings.custom_width = 1280;
                    settings.custom_height = 720;
                    changed = true;
                }
                if ui.button("1024x768").clicked() {
                    settings.custom_width = 1024;
                    settings.custom_height = 768;
                    changed = true;
                }
                if ui.button("800x600").clicked() {
                    settings.custom_width = 800;
                    settings.custom_height = 600;
                    changed = true;
                }
            });

            ui.add_space(16.0);

            // Information about current settings
            if settings.use_custom_resolution {
                ui.label(format!("Screenshots will be saved at {}x{} resolution.", 
                    settings.custom_width, settings.custom_height));
            } else {
                ui.label("Screenshots will use the current viewport resolution.");
            }

            ui.add_space(8.0);

            // Reset button
            if ui.button("Reset to Defaults").clicked() {
                *settings = ScreenshotSettings::default();
                changed = true;
            }
        });

    changed
}

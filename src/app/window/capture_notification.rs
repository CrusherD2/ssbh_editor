use egui::{Align2, Context, Id, ProgressBar};

const TOAST_DURATION_SECS: f64 = 3.0;

pub struct CaptureNotification {
    pub message: String,
    pub shown_at: f64,
}

impl CaptureNotification {
    pub fn new(ctx: &Context, message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            shown_at: ctx.input(|i| i.time),
        }
    }

    pub fn expired(&self, ctx: &Context) -> bool {
        ctx.input(|i| i.time) - self.shown_at > TOAST_DURATION_SECS
    }
}

pub fn capture_notification_toast(ctx: &Context, message: &str) {
    egui::Area::new(Id::new("capture_notification_toast"))
        .anchor(Align2::CENTER_TOP, [0.0, 48.0])
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style())
                .inner_margin(egui::Margin::symmetric(16, 10))
                .show(ui, |ui| {
                    ui.label(message);
                });
        });
}

pub fn gif_recording_window(ctx: &Context, frames_completed: u32, total_frames: u32) {
    let progress = if total_frames > 0 {
        frames_completed as f32 / total_frames as f32
    } else {
        0.0
    };

    egui::Window::new("Recording GIF")
        .collapsible(false)
        .resizable(false)
        .movable(false)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            ui.label(format!(
                "Rendering frame {frames_completed} of {total_frames}"
            ));
            ui.add(ProgressBar::new(progress).show_percentage());
            ui.label("Please wait...");
        });
}

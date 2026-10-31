use crate::{
    RenderState,
    app::SsbhApp,
    clipboard::{
        CLIPBOARD_CAPTURE_HEIGHT, CLIPBOARD_CAPTURE_WIDTH, copy_gif_to_clipboard,
        copy_image_file_to_clipboard, copy_image_to_clipboard,
    },
};
use std::{fs::File, io::BufWriter, path::PathBuf};

use futures::executor::block_on;
use image::{
    Delay,
    codecs::gif::{GifEncoder, Repeat},
};
use log::{error, info};

/// Encode two animation frames per captured GIF frame (30 FPS instead of 60).
const GIF_FRAME_STEP: f32 = 2.0;
const GIF_FRAME_DELAY_MS: u32 = 33;
/// GifEncoder speed: 1 is slowest/best quality, 30 is fastest. 10 is a good tradeoff.
const GIF_ENCODER_SPEED: i32 = 10;
/// Encode a few frames per UI tick so recording finishes faster without freezing.
const GIF_FRAMES_PER_TICK: u32 = 2;

pub fn render_screenshot(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    render_state: &mut RenderState,
    width: u32,
    height: u32,
    surface_format: wgpu::TextureFormat,
) -> image::ImageBuffer<image::Rgba<u8>, Vec<u8>> {
    // Force transparent for screenshots.
    render_state.renderer.set_clear_color([0.0; 4]);

    // Round up to satisfy alignment requirements for texture copies.
    let screenshot_width = width.next_multiple_of(64);
    let screenshot_height = height;

    // Use a separate texture for drawing since the swapchain isn't COPY_SRC.
    let screenshot_texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("screenshot texture"),
        size: wgpu::Extent3d {
            width: screenshot_width,
            height: screenshot_height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: surface_format,
        usage: wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let screenshot_view = screenshot_texture.create_view(&wgpu::TextureViewDescriptor::default());
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("Screenshot Render Encoder"),
    });
    let final_pass = render_state.renderer.render_models(
        &mut encoder,
        &screenshot_view,
        &render_state.render_models,
        render_state.shared_data.database(),
        &render_state.model_render_options,
    );
    drop(final_pass);

    read_texture_to_image(
        encoder,
        device,
        queue,
        &screenshot_texture,
        screenshot_width,
        screenshot_height,
        surface_format,
    )
}

fn read_texture_to_image(
    mut encoder: wgpu::CommandEncoder,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    output: &wgpu::Texture,
    width: u32,
    height: u32,
    surface_format: wgpu::TextureFormat,
) -> image::ImageBuffer<image::Rgba<u8>, Vec<u8>> {
    let output_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        size: width as u64 * height as u64 * 4,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        label: None,
        mapped_at_creation: false,
    });

    let texture_desc = wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: surface_format,
        usage: wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    };

    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            aspect: wgpu::TextureAspect::All,
            texture: output,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &output_buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                // TODO: This needs to be aligned to 256 bytes?
                bytes_per_row: Some(width * 4),
                rows_per_image: None,
            },
        },
        texture_desc.size,
    );

    queue.submit([encoder.finish()]);

    let image = read_buffer_to_image(&output_buffer, device, width, height);
    output_buffer.unmap();

    image
}

fn read_buffer_to_image(
    output_buffer: &wgpu::Buffer,
    device: &wgpu::Device,
    width: u32,
    height: u32,
) -> image::ImageBuffer<image::Rgba<u8>, Vec<u8>> {
    // Save the output texture.
    // Adapted from WGPU Example https://github.com/gfx-rs/wgpu/tree/master/wgpu/examples/capture
    // TODO: Find ways to optimize this?
    let buffer_slice = output_buffer.slice(..);
    // TODO: Do this without another crate?
    let (tx, rx) = futures_intrusive::channel::shared::oneshot_channel();
    buffer_slice.map_async(wgpu::MapMode::Read, move |result| {
        tx.send(result).unwrap();
    });
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    block_on(rx.receive()).unwrap().unwrap();
    let data = buffer_slice.get_mapped_range();
    let mut buffer =
        image::ImageBuffer::<image::Rgba<u8>, _>::from_raw(width, height, data.to_owned()).unwrap();

    // Convert BGRA to RGBA.
    buffer.pixels_mut().for_each(|p| p.0.swap(0, 2));

    buffer
}

pub fn render_screenshot_at_resolution(
    app: &mut SsbhApp,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    render_state: &mut RenderState,
    width: u32,
    height: u32,
    surface_format: wgpu::TextureFormat,
) -> image::ImageBuffer<image::Rgba<u8>, Vec<u8>> {
    app.prepare_capture_view(render_state, queue, width as f32, height as f32);
    render_screenshot(device, queue, render_state, width, height, surface_format)
}

pub fn save_screenshot_to_clipboard(
    app: &mut SsbhApp,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    render_state: &mut RenderState,
    width: u32,
    height: u32,
    surface_format: wgpu::TextureFormat,
    output_path: std::path::PathBuf,
) -> Result<(), String> {
    let image = render_screenshot_at_resolution(
        app,
        device,
        queue,
        render_state,
        width,
        height,
        surface_format,
    );

    image
        .save(&output_path)
        .map_err(|e| format!("Error saving temporary screenshot to {output_path:?}: {e}"))?;

    copy_image_file_to_clipboard(&output_path, &image)?;

    render_state.update_clear_color(app.preferences.viewport_color);
    Ok(())
}

const MIN_REGION_PIXELS: u32 = 2;

/// Capture a region of the 3D viewport with a transparent background.
pub fn save_region_screenshot_to_clipboard(
    app: &mut SsbhApp,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    render_state: &mut RenderState,
    selection: egui::Rect,
    viewport: egui::Rect,
    surface_format: wgpu::TextureFormat,
) -> Result<(), String> {
    let region = selection.intersect(viewport);
    if region.width() < 1.0 || region.height() < 1.0 || !viewport.is_positive() {
        render_state.update_clear_color(app.preferences.viewport_color);
        return Err("Selected region did not cover the 3D viewport.".into());
    }

    let aspect = viewport.width() / viewport.height();
    let (capture_width, capture_height) = capture_size_for_aspect(aspect);

    let image = render_screenshot_at_resolution(
        app,
        device,
        queue,
        render_state,
        capture_width,
        capture_height,
        surface_format,
    );

    // Strip wgpu row-alignment padding, then crop to the selected viewport region.
    let image = crop_rgba_image(&image, 0, 0, capture_width, capture_height)
        .ok_or_else(|| "Failed to crop screenshot padding.".to_owned())?;

    let nx0 = ((region.min.x - viewport.min.x) / viewport.width()).clamp(0.0, 1.0);
    let ny0 = ((region.min.y - viewport.min.y) / viewport.height()).clamp(0.0, 1.0);
    let nx1 = ((region.max.x - viewport.min.x) / viewport.width()).clamp(0.0, 1.0);
    let ny1 = ((region.max.y - viewport.min.y) / viewport.height()).clamp(0.0, 1.0);

    let x = (nx0 * capture_width as f32).floor() as u32;
    let y = (ny0 * capture_height as f32).floor() as u32;
    let w = ((nx1 - nx0) * capture_width as f32).ceil() as u32;
    let h = ((ny1 - ny0) * capture_height as f32).ceil() as u32;

    let cropped = crop_rgba_image(
        &image,
        x,
        y,
        w.max(MIN_REGION_PIXELS),
        h.max(MIN_REGION_PIXELS),
    )
    .ok_or_else(|| "Selected region was too small to capture.".to_owned())?;

    copy_image_to_clipboard(&cropped)?;
    info!(
        "Region screenshot copied to clipboard ({}x{})",
        cropped.width(),
        cropped.height()
    );

    render_state.update_clear_color(app.preferences.viewport_color);
    Ok(())
}

fn capture_size_for_aspect(aspect: f32) -> (u32, u32) {
    let target_w = CLIPBOARD_CAPTURE_WIDTH as f32;
    let target_h = CLIPBOARD_CAPTURE_HEIGHT as f32;
    if aspect >= target_w / target_h {
        let height = (target_w / aspect).round().max(1.0) as u32;
        (CLIPBOARD_CAPTURE_WIDTH, height)
    } else {
        let width = (target_h * aspect).round().max(1.0) as u32;
        (width, CLIPBOARD_CAPTURE_HEIGHT)
    }
}

fn crop_rgba_image(
    image: &image::RgbaImage,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
) -> Option<image::RgbaImage> {
    if width == 0 || height == 0 || x >= image.width() || y >= image.height() {
        return None;
    }
    let width = width.min(image.width() - x);
    let height = height.min(image.height() - y);
    Some(image::imageops::crop_imm(image, x, y, width, height).to_image())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GifRecordingTick {
    InProgress,
    Complete,
}

pub struct GifRecordingState {
    output_path: PathBuf,
    width: u32,
    height: u32,
    surface_format: wgpu::TextureFormat,
    copy_to_clipboard: bool,
    saved_frame: f32,
    saved_is_playing: bool,
    final_frame: f32,
    next_frame: f32,
    total_frames: u32,
    frames_completed: u32,
    encoder: GifEncoder<BufWriter<File>>,
    frame_delay: Delay,
    frame_step: f32,
}

impl GifRecordingState {
    pub fn new(
        app: &mut SsbhApp,
        render_state: &RenderState,
        output_path: PathBuf,
        width: u32,
        height: u32,
        surface_format: wgpu::TextureFormat,
        copy_to_clipboard: bool,
    ) -> Result<Self, String> {
        let final_frame = app.max_final_frame_index(render_state);
        if final_frame <= 0.0 {
            return Err("No animation loaded to record as a GIF.".into());
        }

        let file = File::create(&output_path)
            .map_err(|e| format!("Error creating file {output_path:?}: {e}"))?;
        let mut encoder = GifEncoder::new_with_speed(BufWriter::new(file), GIF_ENCODER_SPEED);
        encoder
            .set_repeat(Repeat::Infinite)
            .map_err(|e| format!("Error configuring GIF encoder: {e}"))?;
        let total_frames = (final_frame / GIF_FRAME_STEP).floor() as u32 + 1;
        let saved_is_playing = app.animation_state.is_playing;
        app.animation_state.is_playing = false;

        Ok(Self {
            output_path,
            width,
            height,
            surface_format,
            copy_to_clipboard,
            saved_frame: app.animation_state.current_frame,
            saved_is_playing,
            final_frame,
            next_frame: 0.0,
            total_frames,
            frames_completed: 0,
            encoder,
            frame_delay: Delay::from_numer_denom_ms(GIF_FRAME_DELAY_MS, 1),
            frame_step: GIF_FRAME_STEP,
        })
    }

    pub fn progress(&self) -> (u32, u32) {
        (self.frames_completed, self.total_frames)
    }

    pub fn tick(
        &mut self,
        app: &mut SsbhApp,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        render_state: &mut RenderState,
    ) -> Result<GifRecordingTick, String> {
        if self.next_frame > self.final_frame {
            return Ok(GifRecordingTick::Complete);
        }

        for _ in 0..GIF_FRAMES_PER_TICK {
            if self.next_frame > self.final_frame {
                break;
            }

            app.animation_state.current_frame = self.next_frame;
            app.animation_state.should_update_animations = true;

            render_state
                .renderer
                .update_current_frame(queue, self.next_frame);

            let rgba = render_screenshot_at_resolution(
                app,
                device,
                queue,
                render_state,
                self.width,
                self.height,
                self.surface_format,
            );

            let frame = image::Frame::from_parts(rgba, 0, 0, self.frame_delay);
            self.encoder
                .encode_frame(frame)
                .map_err(|e| format!("Error encoding GIF frame: {e}"))?;

            self.frames_completed += 1;
            self.next_frame += self.frame_step;
        }

        if self.next_frame > self.final_frame {
            Ok(GifRecordingTick::Complete)
        } else {
            Ok(GifRecordingTick::InProgress)
        }
    }

    pub fn copies_to_clipboard(&self) -> bool {
        self.copy_to_clipboard
    }

    pub fn finish(self, app: &mut SsbhApp, render_state: &mut RenderState) -> Result<(), String> {
        app.animation_state.current_frame = self.saved_frame;
        app.animation_state.is_playing = self.saved_is_playing;
        app.animation_state.should_update_animations = true;
        render_state.update_clear_color(app.preferences.viewport_color);

        drop(self.encoder);

        if self.copy_to_clipboard {
            copy_gif_to_clipboard(&self.output_path)?;
        } else {
            info!("GIF saved to {:?}", self.output_path);
        }

        Ok(())
    }

    pub fn cancel(self, app: &mut SsbhApp, render_state: &mut RenderState) {
        app.animation_state.current_frame = self.saved_frame;
        app.animation_state.is_playing = self.saved_is_playing;
        app.animation_state.should_update_animations = true;
        render_state.update_clear_color(app.preferences.viewport_color);
        let _ = std::fs::remove_file(&self.output_path);
    }
}

pub fn render_animation_to_gif(
    app: &mut SsbhApp,
    render_state: &RenderState,
    output_path: PathBuf,
    width: u32,
    height: u32,
    surface_format: wgpu::TextureFormat,
    copy_to_clipboard: bool,
) -> Result<GifRecordingState, String> {
    GifRecordingState::new(
        app,
        render_state,
        output_path,
        width,
        height,
        surface_format,
        copy_to_clipboard,
    )
}

pub fn render_animation_to_image_sequence(
    app: &mut SsbhApp,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    render_state: &mut RenderState,
    width: u32,
    height: u32,
    file: std::path::PathBuf,
    surface_format: wgpu::TextureFormat,
) {
    // TODO: Rendering modifies the app, so this needs to be on the UI thread for now.
    let images = render_animation_sequence(
        app,
        device,
        queue,
        render_state,
        width,
        height,
        surface_format,
    );

    // TODO: Add progress indication.
    std::thread::spawn(move || {
        for (i, image) in images.iter().enumerate() {
            // TODO: Find a simpler way to do this.
            let file_name = file
                .with_extension("")
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "img".to_owned());
            let extension = file
                .extension()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "png".to_owned());
            let output = file
                .with_file_name(file_name + &i.to_string())
                .with_extension(extension);
            if let Err(e) = image.save(output) {
                error!("Error saving image to {file:?}: {e}");
            }
        }
    });
}

fn render_animation_sequence(
    app: &mut SsbhApp,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    render_state: &mut RenderState,
    width: u32,
    height: u32,
    surface_format: wgpu::TextureFormat,
) -> Vec<image::ImageBuffer<image::Rgba<u8>, Vec<u8>>> {
    let saved_frame = app.animation_state.current_frame;

    let mut frames = Vec::new();

    // Render out an animation sequence using the loaded animations.
    let final_frame = app.max_final_frame_index(render_state);
    app.animation_state.current_frame = 0.0;
    while app.animation_state.current_frame <= final_frame {
        render_state
            .renderer
            .update_current_frame(queue, app.animation_state.current_frame);
        app.animate_viewport_camera(render_state, queue, width as f32, height as f32, 1.0);
        app.animate_models(queue, render_state);

        let frame = render_screenshot_at_resolution(
            app,
            device,
            queue,
            render_state,
            width,
            height,
            surface_format,
        );
        frames.push(frame);

        app.animation_state.current_frame += 1.0;
    }

    // Restore any state we modified while animating.
    app.animation_state.current_frame = saved_frame;

    frames
}

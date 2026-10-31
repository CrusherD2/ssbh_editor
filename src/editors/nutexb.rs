use crate::{EditorResponse, RenderState, app::NutexbViewerState, horizontal_separator_empty};
use egui::{ComboBox, DragValue, Scene, Slider, special_emojis::GITHUB};
use egui_wgpu::{Callback, CallbackTrait};
use image_dds::{ImageFormat, Mipmaps, Quality, Surface};
use nutexb::{NutexbFile, NutexbFormat};
use nutexb_wgpu::RenderSettings;
use std::path::Path;

pub fn combine_lightness(general: i32, channel_lightness: [i32; 4]) -> [i32; 4] {
    channel_lightness.map(|value| (value + general).clamp(-100, 100))
}

pub fn render_settings_with_lightness(
    settings: &RenderSettings,
    general_lightness: i32,
) -> RenderSettings {
    let mut settings = settings.clone();
    settings.channel_lightness = combine_lightness(general_lightness, settings.channel_lightness);
    settings
}

pub fn nutexb_viewer(
    ctx: &egui::Context,
    title: &str,
    state: &mut NutexbViewerState,
    nutexb: &mut NutexbFile,
    settings: &mut RenderSettings,
    folder_name: &Path,
    file_name: &str,
) -> EditorResponse {
    let mut open = true;
    let mut saved = false;
    let mut changed = false;

    egui::Window::new(format!("Nutexb Viewer ({title})"))
        .open(&mut open)
        .default_size((500.0, 650.0))
        .show(ctx, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                ui.menu_button("File", |ui| {
                    if ui.button("Save").clicked() {
                        match save_edited_nutexb(
                            nutexb,
                            settings,
                            &mut state.general_lightness,
                            folder_name,
                            file_name,
                        ) {
                            Ok(did_edit) => {
                                saved = true;
                                changed |= did_edit;
                            }
                            Err(e) => {
                                log::error!("Failed to save nutexb {file_name}: {e}");
                            }
                        }
                        ui.close();
                    }
                });

                ui.menu_button("Help", |ui| {
                    if ui.button(format!("{GITHUB} Nutexb Editor Wiki")).clicked() {
                        let link =
                            "https://github.com/ScanMountGoat/ssbh_editor/wiki/Nutexb-Editor";
                        if let Err(e) = open::that(link) {
                            log::error!("Failed to open {link}: {e}");
                        }
                    }
                });
            });
            ui.separator();

            ui.heading("Footer");
            egui::Grid::new("nutexb_grid").show(ui, |ui| {
                ui.label("Name");
                ui.label(nutexb.footer.string.to_string());
                ui.end_row();

                ui.label("Dimensions");
                ui.label(format!(
                    "{} x {} x {}",
                    nutexb.footer.width, nutexb.footer.height, nutexb.footer.depth
                ));
                ui.end_row();

                ui.label("Image Format");
                ui.label(format_name(nutexb.footer.image_format));
                ui.end_row();

                ui.label("Mipmap Count");
                ui.label(nutexb.footer.mipmap_count.to_string());
                ui.end_row();

                ui.label("Layer Count");
                ui.label(nutexb.footer.layer_count.to_string());
                ui.end_row();

                // TODO: Show an error if this doesn't match the actual data?
                // TODO: Show an error if this doesn't match the expected size?
                ui.label("Data Size");
                ui.label(nutexb.footer.data_size.to_string());
                ui.end_row();
            });
            horizontal_separator_empty(ui);

            ui.heading("Image Data");
            ui.horizontal(|ui| {
                ui.checkbox(&mut settings.render_rgba[0], "R");
                ui.checkbox(&mut settings.render_rgba[1], "G");
                ui.checkbox(&mut settings.render_rgba[2], "B");
                ui.checkbox(&mut settings.render_rgba[3], "A");

                if nutexb.footer.mipmap_count > 1 {
                    ui.label("Mipmap");
                    let mut mip = settings.mipmap as u32;
                    if ui
                        .add(Slider::new(
                            &mut mip,
                            0..=nutexb.footer.mipmap_count.saturating_sub(1),
                        ))
                        .changed()
                    {
                        settings.mipmap = mip as f32;
                    }
                }

                if nutexb.footer.layer_count == 6 {
                    let layers = ["X+", "X-", "Y+", "Y-", "Z+", "Z-"];
                    ui.label("Layer");
                    ComboBox::from_id_salt("nutexb_layer")
                        .selected_text(
                            layers
                                .get(settings.layer as usize)
                                .copied()
                                .unwrap_or_default(),
                        )
                        .show_ui(ui, |ui| {
                            for (i, layer) in layers.into_iter().enumerate() {
                                ui.selectable_value(&mut settings.layer, i as u32, layer);
                            }
                        });
                } else if nutexb.footer.layer_count > 1 {
                    // This case won't be used for in game nutexb files.
                    ui.label("Layer");
                    ui.add(
                        DragValue::new(&mut settings.layer)
                            .range(0..=nutexb.footer.layer_count - 1),
                    );
                } else if nutexb.footer.depth > 1 {
                    // TODO: Should this be "Slice" instead?
                    ui.label("Depth");
                    ui.add(DragValue::new(&mut settings.layer).range(0..=nutexb.footer.depth - 1));
                }
            });

            ui.horizontal(|ui| {
                ui.label("All");
                ui.add(Slider::new(&mut state.general_lightness, -100..=100).text("Lightness"));
                if invert_button(ui).clicked() {
                    changed |= invert_nutexb_channels(nutexb, [true; 4]);
                }
            });

            ui.horizontal(|ui| {
                ui.label("R");
                ui.add(
                    Slider::new(&mut settings.channel_lightness[0], -100..=100).text("Lightness"),
                );
                if invert_button(ui).clicked() {
                    changed |= invert_nutexb_channels(nutexb, [true, false, false, false]);
                }
            });
            ui.horizontal(|ui| {
                ui.label("G");
                ui.add(
                    Slider::new(&mut settings.channel_lightness[1], -100..=100).text("Lightness"),
                );
                if invert_button(ui).clicked() {
                    changed |= invert_nutexb_channels(nutexb, [false, true, false, false]);
                }
            });
            ui.horizontal(|ui| {
                ui.label("B");
                ui.add(
                    Slider::new(&mut settings.channel_lightness[2], -100..=100).text("Lightness"),
                );
                if invert_button(ui).clicked() {
                    changed |= invert_nutexb_channels(nutexb, [false, false, true, false]);
                }
            });
            ui.horizontal(|ui| {
                ui.label("A");
                ui.add(
                    Slider::new(&mut settings.channel_lightness[3], -100..=100).text("Lightness"),
                );
                if invert_button(ui).clicked() {
                    changed |= invert_nutexb_channels(nutexb, [false, false, false, true]);
                }
            });

            // TODO: Show a pixel grid in screen space?
            // TODO: Composite with a background color for alpha?
            // TODO: show controls for pan+zoom?
            // TODO: This shouldn't stretch on the bottom and left sides.
            // TODO: Add option to reset the view.
            egui::Frame::group(ui.style())
                .inner_margin(0.0)
                .show(ui, |ui| {
                    Scene::new()
                        .zoom_range(0.0..=f32::INFINITY)
                        .show(ui, &mut state.rect, |ui| {
                            // Preserve the aspect ratio of the texture.
                            let image_rect = if nutexb.footer.width > nutexb.footer.height {
                                egui::Rect {
                                    min: egui::Pos2::ZERO,
                                    max: egui::Pos2::new(
                                        512.0,
                                        512.0
                                            * (nutexb.footer.height as f32
                                                / nutexb.footer.width as f32),
                                    ),
                                }
                            } else {
                                egui::Rect {
                                    min: egui::Pos2::ZERO,
                                    max: egui::Pos2::new(
                                        512.0
                                            * (nutexb.footer.width as f32
                                                / nutexb.footer.height as f32),
                                        512.0,
                                    ),
                                }
                            };
                            let cb = Callback::new_paint_callback(image_rect, PaintTextureCallback);
                            ui.painter().add(cb);
                        });
                });
        });

    EditorResponse {
        open,
        changed,
        saved,
        message: None,
    }
}

/// Bake pending channel lightness into `nutexb` if needed, write to disk, and reset sliders.
///
/// Returns `true` when pixel data was modified.
fn save_edited_nutexb(
    nutexb: &mut NutexbFile,
    settings: &mut RenderSettings,
    general_lightness: &mut i32,
    folder_name: &Path,
    file_name: &str,
) -> anyhow::Result<bool> {
    let mut did_edit = false;

    let combined = combine_lightness(*general_lightness, settings.channel_lightness);
    if combined != [0; 4] {
        *nutexb = apply_channel_lightness(nutexb, combined)?;
        settings.channel_lightness = [0; 4];
        *general_lightness = 0;
        did_edit = true;
    }

    let path = folder_name.join(file_name);
    nutexb.write_to_file(&path)?;
    log::info!("Saved {path:?}");
    Ok(did_edit)
}

pub fn apply_channel_lightness(
    nutexb: &NutexbFile,
    channel_lightness: [i32; 4],
) -> anyhow::Result<NutexbFile> {
    let image_format = to_image_dds_format(nutexb.footer.image_format).ok_or_else(|| {
        anyhow::anyhow!("unsupported nutexb format {:?}", nutexb.footer.image_format)
    })?;

    let encoded = if is_float_format(nutexb.footer.image_format) {
        let mut rgba = decode_rgba_f32(nutexb)?;
        apply_lightness_f32(&mut rgba.data, channel_lightness);
        rgba.encode(image_format, Quality::Fast, Mipmaps::FromSurface)?
    } else {
        let mut rgba = decode_rgba_u8(nutexb)?;
        apply_lightness_u8(&mut rgba.data, channel_lightness);
        rgba.encode(image_format, Quality::Fast, Mipmaps::FromSurface)?
    };

    encode_nutexb(nutexb, encoded)
}

pub fn apply_channel_invert(
    nutexb: &NutexbFile,
    channels: [bool; 4],
) -> anyhow::Result<NutexbFile> {
    let image_format = to_image_dds_format(nutexb.footer.image_format).ok_or_else(|| {
        anyhow::anyhow!("unsupported nutexb format {:?}", nutexb.footer.image_format)
    })?;

    let encoded = if is_float_format(nutexb.footer.image_format) {
        let mut rgba = decode_rgba_f32(nutexb)?;
        apply_invert_f32(&mut rgba.data, channels);
        rgba.encode(image_format, Quality::Fast, Mipmaps::FromSurface)?
    } else {
        let mut rgba = decode_rgba_u8(nutexb)?;
        apply_invert_u8(&mut rgba.data, channels);
        rgba.encode(image_format, Quality::Fast, Mipmaps::FromSurface)?
    };

    encode_nutexb(nutexb, encoded)
}

fn encode_nutexb(nutexb: &NutexbFile, encoded: Surface<Vec<u8>>) -> anyhow::Result<NutexbFile> {
    let name = nutexb.footer.string.to_string();
    NutexbFile::from_surface(
        nutexb::Surface {
            width: encoded.width,
            height: encoded.height,
            depth: encoded.depth,
            image_data: encoded.data,
            mipmap_count: encoded.mipmaps,
            layer_count: encoded.layers,
            image_format: nutexb.footer.image_format,
        },
        name,
    )
    .map_err(|e| anyhow::anyhow!("failed to swizzle nutexb: {e}"))
}

fn invert_button(ui: &mut egui::Ui) -> egui::Response {
    ui.button("Invert")
        .on_hover_text("Invert this channel in the texture. Save to write the change to disk.")
}

fn invert_nutexb_channels(nutexb: &mut NutexbFile, channels: [bool; 4]) -> bool {
    match apply_channel_invert(nutexb, channels) {
        Ok(edited) => {
            *nutexb = edited;
            true
        }
        Err(e) => {
            log::error!("Failed to invert nutexb channels: {e}");
            false
        }
    }
}

/// Adjusted base-mip RGBA8 for live model preview, using the same lightness math as Save.
///
/// Returns `(rgba_bytes, width, height, wgpu_format)`.
pub fn lightness_preview_rgba8(
    nutexb: &NutexbFile,
    channel_lightness: [i32; 4],
) -> anyhow::Result<(Vec<u8>, u32, u32, wgpu::TextureFormat)> {
    let format = if is_srgb_format(nutexb.footer.image_format) {
        wgpu::TextureFormat::Rgba8UnormSrgb
    } else {
        wgpu::TextureFormat::Rgba8Unorm
    };

    if is_float_format(nutexb.footer.image_format) {
        let mut rgba = decode_rgba_f32(nutexb)?;
        apply_lightness_f32(&mut rgba.data, channel_lightness);
        let width = rgba.width;
        let height = rgba.height;
        let floats = rgba
            .get(0, 0, 0)
            .ok_or_else(|| anyhow::anyhow!("missing base mip for lightness preview"))?;
        let bytes = floats
            .chunks_exact(4)
            .flat_map(|pixel| {
                pixel
                    .iter()
                    .map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8)
            })
            .collect();
        return Ok((bytes, width, height, format));
    }

    let mut rgba = decode_rgba_u8(nutexb)?;
    apply_lightness_u8(&mut rgba.data, channel_lightness);

    let width = rgba.width;
    let height = rgba.height;
    let layer0_mip0 = rgba
        .get(0, 0, 0)
        .ok_or_else(|| anyhow::anyhow!("missing base mip for lightness preview"))?
        .to_vec();

    Ok((layer0_mip0, width, height, format))
}

fn decode_rgba_u8(nutexb: &NutexbFile) -> anyhow::Result<image_dds::SurfaceRgba8<Vec<u8>>> {
    let image_format = to_image_dds_format(nutexb.footer.image_format).ok_or_else(|| {
        anyhow::anyhow!("unsupported nutexb format {:?}", nutexb.footer.image_format)
    })?;
    let data = nutexb
        .deswizzled_data()
        .map_err(|e| anyhow::anyhow!("failed to deswizzle nutexb: {e}"))?;
    let surface = Surface {
        width: nutexb.footer.width,
        height: nutexb.footer.height,
        depth: nutexb.footer.depth,
        layers: nutexb.footer.layer_count,
        mipmaps: nutexb.footer.mipmap_count,
        image_format,
        data: data.as_slice(),
    };
    Ok(surface.decode_rgba8()?)
}

fn decode_rgba_f32(nutexb: &NutexbFile) -> anyhow::Result<image_dds::SurfaceRgba32Float<Vec<f32>>> {
    let image_format = to_image_dds_format(nutexb.footer.image_format).ok_or_else(|| {
        anyhow::anyhow!("unsupported nutexb format {:?}", nutexb.footer.image_format)
    })?;
    let data = nutexb
        .deswizzled_data()
        .map_err(|e| anyhow::anyhow!("failed to deswizzle nutexb: {e}"))?;
    let surface = Surface {
        width: nutexb.footer.width,
        height: nutexb.footer.height,
        depth: nutexb.footer.depth,
        layers: nutexb.footer.layer_count,
        mipmaps: nutexb.footer.mipmap_count,
        image_format,
        data: data.as_slice(),
    };
    Ok(surface.decode_rgbaf32()?)
}

fn apply_lightness_u8(data: &mut [u8], channel_lightness: [i32; 4]) {
    let offsets = channel_lightness.map(|v| v as f32 / 100.0);
    for pixel in data.chunks_exact_mut(4) {
        for (channel, offset) in pixel.iter_mut().zip(offsets.iter()) {
            let value = *channel as f32 / 255.0 + offset;
            *channel = (value.clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    }
}

fn apply_lightness_f32(data: &mut [f32], channel_lightness: [i32; 4]) {
    let offsets = channel_lightness.map(|v| v as f32 / 100.0);
    for pixel in data.chunks_exact_mut(4) {
        for (channel, offset) in pixel.iter_mut().zip(offsets.iter()) {
            *channel = (*channel + offset).clamp(0.0, 1.0);
        }
    }
}

fn apply_invert_u8(data: &mut [u8], channels: [bool; 4]) {
    for pixel in data.chunks_exact_mut(4) {
        for (i, channel) in pixel.iter_mut().enumerate() {
            if channels[i] {
                *channel = 255 - *channel;
            }
        }
    }
}

fn apply_invert_f32(data: &mut [f32], channels: [bool; 4]) {
    for pixel in data.chunks_exact_mut(4) {
        for (i, channel) in pixel.iter_mut().enumerate() {
            if channels[i] {
                *channel = (1.0 - *channel).clamp(0.0, 1.0);
            }
        }
    }
}

fn is_float_format(format: NutexbFormat) -> bool {
    matches!(
        format,
        NutexbFormat::R32G32B32A32Float | NutexbFormat::BC6Ufloat | NutexbFormat::BC6Sfloat
    )
}

fn is_srgb_format(format: NutexbFormat) -> bool {
    matches!(
        format,
        NutexbFormat::R8G8B8A8Srgb
            | NutexbFormat::B8G8R8A8Srgb
            | NutexbFormat::BC1Srgb
            | NutexbFormat::BC2Srgb
            | NutexbFormat::BC3Srgb
            | NutexbFormat::BC7Srgb
    )
}

fn to_image_dds_format(format: NutexbFormat) -> Option<ImageFormat> {
    Some(match format {
        NutexbFormat::R8Unorm => ImageFormat::R8Unorm,
        NutexbFormat::R8G8B8A8Unorm => ImageFormat::Rgba8Unorm,
        NutexbFormat::R8G8B8A8Srgb => ImageFormat::Rgba8UnormSrgb,
        NutexbFormat::R32G32B32A32Float => ImageFormat::Rgba32Float,
        NutexbFormat::B8G8R8A8Unorm => ImageFormat::Bgra8Unorm,
        NutexbFormat::B8G8R8A8Srgb => ImageFormat::Bgra8UnormSrgb,
        NutexbFormat::BC1Unorm => ImageFormat::BC1RgbaUnorm,
        NutexbFormat::BC1Srgb => ImageFormat::BC1RgbaUnormSrgb,
        NutexbFormat::BC2Unorm => ImageFormat::BC2RgbaUnorm,
        NutexbFormat::BC2Srgb => ImageFormat::BC2RgbaUnormSrgb,
        NutexbFormat::BC3Unorm => ImageFormat::BC3RgbaUnorm,
        NutexbFormat::BC3Srgb => ImageFormat::BC3RgbaUnormSrgb,
        NutexbFormat::BC4Unorm => ImageFormat::BC4RUnorm,
        NutexbFormat::BC4Snorm => ImageFormat::BC4RSnorm,
        NutexbFormat::BC5Unorm => ImageFormat::BC5RgUnorm,
        NutexbFormat::BC5Snorm => ImageFormat::BC5RgSnorm,
        NutexbFormat::BC6Ufloat => ImageFormat::BC6hRgbUfloat,
        NutexbFormat::BC6Sfloat => ImageFormat::BC6hRgbSfloat,
        NutexbFormat::BC7Unorm => ImageFormat::BC7RgbaUnorm,
        NutexbFormat::BC7Srgb => ImageFormat::BC7RgbaUnormSrgb,
    })
}

struct PaintTextureCallback;

impl CallbackTrait for PaintTextureCallback {
    // TODO: Handle the size of the texture?
    fn paint(
        &self,
        _info: egui::PaintCallbackInfo,
        render_pass: &mut wgpu::RenderPass<'static>,
        callback_resources: &egui_wgpu::CallbackResources,
    ) {
        let render_state: &RenderState = callback_resources.get().unwrap();
        render_state.texture_renderer.render(render_pass);
    }
}

fn format_name(format: NutexbFormat) -> &'static str {
    match format {
        NutexbFormat::R8Unorm => "R8Unorm",
        NutexbFormat::R8G8B8A8Unorm => "R8G8B8A8Unorm",
        NutexbFormat::R8G8B8A8Srgb => "R8G8B8A8Srgb",
        NutexbFormat::R32G32B32A32Float => "R32G32B32A32Float",
        NutexbFormat::B8G8R8A8Unorm => "B8G8R8A8Unorm",
        NutexbFormat::B8G8R8A8Srgb => "B8G8R8A8Srgb",
        NutexbFormat::BC1Unorm => "BC1Unorm",
        NutexbFormat::BC1Srgb => "BC1Srgb",
        NutexbFormat::BC2Unorm => "BC2Unorm",
        NutexbFormat::BC2Srgb => "BC2Srgb",
        NutexbFormat::BC3Unorm => "BC3Unorm",
        NutexbFormat::BC3Srgb => "BC3Srgb",
        NutexbFormat::BC4Unorm => "BC4Unorm",
        NutexbFormat::BC4Snorm => "BC4Snorm",
        NutexbFormat::BC5Unorm => "BC5Unorm",
        NutexbFormat::BC5Snorm => "BC5Snorm",
        NutexbFormat::BC6Ufloat => "BC6Ufloat",
        NutexbFormat::BC6Sfloat => "BC6Sfloat",
        NutexbFormat::BC7Unorm => "BC7Unorm",
        NutexbFormat::BC7Srgb => "BC7Srgb",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combine_lightness_adds_general_to_each_channel() {
        assert_eq!(combine_lightness(10, [0, 5, -5, 0]), [10, 15, 5, 10]);
        assert_eq!(
            combine_lightness(100, [50, 50, 50, 50]),
            [100, 100, 100, 100]
        );
        assert_eq!(
            combine_lightness(-100, [-50, 0, 0, 0]),
            [-100, -100, -100, -100]
        );
    }

    #[test]
    fn invert_u8_flips_selected_channels() {
        let mut data = [10u8, 20, 30, 40, 50, 60, 70, 80];
        apply_invert_u8(&mut data, [true, false, true, false]);
        assert_eq!(data, [245, 20, 225, 40, 205, 60, 185, 80]);
    }

    #[test]
    fn invert_f32_flips_selected_channels() {
        let mut data = [0.25f32, 0.4, 0.75, 1.0];
        apply_invert_f32(&mut data, [false, true, false, true]);
        assert!((data[0] - 0.25).abs() < f32::EPSILON);
        assert!((data[1] - 0.6).abs() < f32::EPSILON);
        assert!((data[2] - 0.75).abs() < f32::EPSILON);
        assert!((data[3] - 0.0).abs() < f32::EPSILON);
    }
}

use crate::{
    AnimationIndex, AnimationSlot, ModelFolderState, ThrownLinkState,
    app::{SsbhApp, folder_display_name},
    model_folder::find_anim_folders,
    widgets::EyeCheckBox,
};
use egui::{CollapsingHeader, Ui, collapsing_header::CollapsingState};

pub fn anim_list(app: &mut SsbhApp, ui: &mut Ui) {
    ui.horizontal(|ui| {
        if ui
            .checkbox(
                &mut app.animation_state.animate_helper_bones,
                "Helper Bones",
            )
            .on_hover_text("Uncheck to keep bones whose names start with H_ at their rest pose.")
            .changed()
        {
            app.animation_state.should_update_animations = true;
        }
        if ui
            .checkbox(&mut app.animation_state.animate_swing_bones, "Swing Bones")
            .on_hover_text("Uncheck to keep bones whose names start with S_ at their rest pose.")
            .changed()
        {
            app.animation_state.should_update_animations = true;
        }
    });
    ui.separator();

    let mut folder_to_add = None;

    let model_folder_indices: Vec<usize> = app
        .models
        .iter()
        .enumerate()
        .filter(|(_, model)| model.is_model_folder())
        .map(|(model_index, _)| model_index)
        .collect();

    // Only assign animations to folders with model files.
    for model_index in model_folder_indices {
        let mut slot_to_remove = None;
        let mut thrown_changed = false;

        let id = ui.make_persistent_id("animlist").with(model_index);
        CollapsingHeader::new(folder_display_name(&app.models[model_index]))
            .id_salt(id)
            .default_open(true)
            .show(ui, |ui| {
                let available_folders =
                    find_anim_folders(&app.models[model_index], &app.models);

                thrown_changed |= show_thrown_link_ui(
                    ui,
                    &mut app.thrown_link_state,
                    &app.models,
                    model_index,
                    id.with("thrown"),
                );

                if available_folders.is_empty() {
                    let message = "No matching animations found for this folder. \
                        Add the matching animation folder(s) with File > Add Folder to Workspace.";
                    ui.label(message);
                } else {
                    // TODO: Disable the UI instead?
                    let model_animations = app.animation_state.animations.get_mut(model_index);
                    if let Some(model_animations) = model_animations {
                        ui.horizontal(|ui| {
                            if ui.button("Add Slot").clicked() {
                                model_animations.push(AnimationSlot::new());
                            }
                            if ui
                                .button("Add visibility slot")
                                .on_hover_text(
                                    "Layer visibility and material tracks on top of the other slots.\n\
                                     Mesh visibility and material parameters from the selected animation play over Slot 0.\n\
                                     Bone movement stays on the motion slots.",
                                )
                                .clicked()
                            {
                                model_animations.push(AnimationSlot::visibility());
                            }
                        });

                        for (slot, anim_slot) in model_animations.iter_mut().enumerate().rev() {
                            app.animation_state.should_update_animations |= show_anim_slot(
                                ui,
                                anim_slot,
                                &app.models,
                                &available_folders,
                                model_index,
                                slot,
                                &mut slot_to_remove,
                                &mut app.animation_state.current_frame,
                            );
                        }

                        if let Some(slot) = slot_to_remove {
                            model_animations.remove(slot);
                            // TODO: This doesn't properly update material animations?
                            app.animation_state.should_update_animations = true;
                        }
                    }
                }

                let motion_path = app.models[model_index]
                    .folder_path
                    .as_os_str()
                    .to_string_lossy()
                    .replace("model", "motion");

                let added_motion_folder = available_folders
                    .iter()
                    .any(|(_, f)| f.folder_path.as_os_str() == motion_path.as_str());

                if !added_motion_folder
                    && ui
                        .button("Add Motion Folder")
                        .on_hover_text(&motion_path)
                        .clicked()
                {
                    folder_to_add = Some(motion_path);
                }
            });

        if thrown_changed {
            app.animation_state.should_update_animations = true;
        }
    }

    if let Some(folder) = folder_to_add {
        app.add_folder_to_workspace(folder, false);
    }
}

fn show_thrown_link_ui(
    ui: &mut Ui,
    thrown_link_state: &mut ThrownLinkState,
    models: &[ModelFolderState],
    model_index: usize,
    id: egui::Id,
) -> bool {
    let other_models: Vec<(usize, &ModelFolderState)> = models
        .iter()
        .enumerate()
        .filter(|(i, model)| *i != model_index && model.is_model_folder())
        .collect();

    let link = thrown_link_state.attacker_model.get_mut(model_index);

    let Some(link) = link else {
        return false;
    };

    ui.separator();

    let mut changed = false;
    let mut is_thrown = link.is_some();
    if ui
        .checkbox(&mut is_thrown, "Make character thrown")
        .on_hover_text(
            "Link this model's rot bone to the throw bone on another model.\n\
             Animations on both models can still be loaded independently.",
        )
        .changed()
    {
        if is_thrown {
            *link = other_models.first().map(|(i, _)| *i);
        } else {
            *link = None;
        }
        changed = true;
    }

    if is_thrown {
        if other_models.is_empty() {
            ui.label("Add another model folder to link as the attacker.");
            *link = None;
        } else {
            ui.horizontal(|ui| {
                ui.label("Attacker model");
                changed |= thrown_attacker_combo_box(ui, &other_models, id.with("attacker"), link);
            });

            if link.is_none() {
                *link = other_models.first().map(|(i, _)| *i);
            }
        }
    }

    changed
}

fn thrown_attacker_combo_box(
    ui: &mut Ui,
    models: &[(usize, &ModelFolderState)],
    id: egui::Id,
    attacker_index: &mut Option<usize>,
) -> bool {
    let selected_text = attacker_index
        .and_then(|index| models.iter().find(|(i, _)| *i == index))
        .map(|(_, model)| folder_display_name(model))
        .unwrap_or_else(|| "Select attacker model...".to_owned());

    let mut changed = false;
    egui::ComboBox::from_id_salt(id)
        .width(200.0)
        .selected_text(selected_text)
        .show_ui(ui, |ui| {
            for (index, model) in models {
                changed |= ui
                    .selectable_value(attacker_index, Some(*index), folder_display_name(model))
                    .changed();
            }
        });

    changed
}

fn show_anim_slot(
    ui: &mut Ui,
    anim_slot: &mut AnimationSlot,
    models: &[ModelFolderState],
    available_folders: &[(usize, &ModelFolderState)],
    model_index: usize,
    slot: usize,
    slot_to_remove: &mut Option<usize>,
    current_frame: &mut f32,
) -> bool {
    let mut update_animations = false;

    let id = ui.make_persistent_id(model_index).with("slot").with(slot);
    CollapsingState::load_with_default_open(ui, id, false)
        .show_header(ui, |ui| {
            let name = anim_slot
                .animation
                .as_ref()
                .and_then(|anim_index| anim_index.get_animation(models))
                .map(|(name, _)| name.as_str())
                .unwrap_or_else(|| "Select an animation...");

            ui.horizontal(|ui| {
                // TODO: Disabling anims with visibility tracks has confusing behavior.
                // Disabling a vis track currently only disables the effects on later frames.
                let slot_name = if anim_slot.visibility_only {
                    "Visibility".to_owned()
                } else {
                    format!("Slot {slot}")
                };
                let mut eye = ui.add(EyeCheckBox::new(&mut anim_slot.is_enabled, slot_name));
                if anim_slot.visibility_only {
                    eye = eye.on_hover_text(
                        "Applies visibility and material tracks on top of the other slots. Bone transforms stay on the motion slots.",
                    );
                }
                if eye.changed() {
                    update_animations = true;
                }

                if anim_combo_box(
                    ui,
                    available_folders,
                    id.with("anim"),
                    name,
                    anim_slot,
                    current_frame,
                ) {
                    // Reflect selecting a new animation in the viewport.
                    update_animations = true;
                }

                // Use "Remove" since this doesn't delete the actual animation.
                if ui.button("Remove").clicked() {
                    *slot_to_remove = Some(slot);
                }
            });
        })
        .body(|ui| {
            if anim_slot.visibility_only {
                ui.label(
                    "Visibility and material tracks from this animation play on top of the other slots.",
                );
            }
            if let Some((_, Some(anim))) = anim_slot
                .animation
                .as_ref()
                .and_then(|anim_index| anim_index.get_animation(models))
            {
                for group in &anim.groups {
                    CollapsingHeader::new(group.group_type.to_string())
                        .default_open(false)
                        .show(ui, |ui| {
                            for node in &group.nodes {
                                match node.tracks.as_slice() {
                                    [_] => {
                                        // Don't use a collapsing header if there is only one track.
                                        // This simplifies the layout for most boolean and transform tracks.
                                        // TODO: How to toggle visibility for rendering?
                                        ui.label(&node.name);
                                    }
                                    _ => {
                                        CollapsingHeader::new(&node.name).default_open(true).show(
                                            ui,
                                            |ui| {
                                                for track in &node.tracks {
                                                    // TODO: How to toggle visibility for rendering?
                                                    ui.label(&track.name);
                                                }
                                            },
                                        );
                                    }
                                }
                            }
                        });
                }
            }
        });

    update_animations
}

fn anim_combo_box(
    ui: &mut Ui,
    anim_folders: &[(usize, &ModelFolderState)],
    id: egui::Id,
    name: &str,
    anim_slot: &mut AnimationSlot,
    current_frame: &mut f32,
) -> bool {
    // TODO: Union the responses instead?
    // TODO: How to cleanly implement change tracking for complex editors?
    let mut changed = false;

    // Collect all available animations in order for scroll navigation
    let mut all_animations: Vec<AnimationIndex> = Vec::new();
    for (folder_index, folder) in anim_folders.iter().rev() {
        for anim_index in 0..folder.model.anims.len() {
            all_animations.push(AnimationIndex {
                folder_index: *folder_index,
                anim_index,
            });
        }
    }

    let combo_width = 200.0;
    let (button_rect, combo_response) = ui.allocate_exact_size(
        egui::vec2(combo_width, ui.spacing().interact_size.y),
        egui::Sense::click(),
    );
    let popup_id = id.with("popup");
    let open_id = id.with("popup_open");
    let resize_id = id.with("popup_resize");
    let mut is_open = ui
        .ctx()
        .data(|d| d.get_temp::<bool>(open_id).unwrap_or(false));

    if ui.is_rect_visible(button_rect) {
        let visuals = if is_open {
            &ui.visuals().widgets.open
        } else {
            ui.style().interact(&combo_response)
        };
        ui.painter().rect(
            button_rect.expand(visuals.expansion),
            visuals.corner_radius,
            visuals.weak_bg_fill,
            visuals.bg_stroke,
            egui::StrokeKind::Inside,
        );

        let icon_size = egui::Vec2::splat(ui.spacing().icon_width);
        let icon_rect = egui::Align2::RIGHT_CENTER
            .align_size_within_rect(icon_size, button_rect.shrink2(ui.spacing().button_padding));
        let icon_rect = egui::Rect::from_center_size(
            icon_rect.center(),
            egui::vec2(icon_rect.width() * 0.7, icon_rect.height() * 0.45),
        );
        ui.painter().add(egui::Shape::convex_polygon(
            vec![
                icon_rect.left_top(),
                icon_rect.right_top(),
                icon_rect.center_bottom(),
            ],
            visuals.fg_stroke.color,
            egui::Stroke::NONE,
        ));

        let text_galley = egui::WidgetText::from(name).into_galley(
            ui,
            Some(egui::TextWrapMode::Truncate),
            icon_rect.left() - button_rect.left() - ui.spacing().button_padding.x * 2.0,
            egui::TextStyle::Button,
        );
        let text_pos = egui::Align2::LEFT_CENTER.align_size_within_rect(
            text_galley.size(),
            button_rect.shrink2(ui.spacing().button_padding),
        );
        ui.painter()
            .galley(text_pos.min, text_galley, visuals.text_color());
    }

    if combo_response.clicked() {
        is_open = !is_open;
    }

    let popup_height = (ui.ctx().viewport_rect().bottom() - button_rect.bottom() - 8.0).max(200.0);
    // Area remembers last height, so collapsing a folder pins a short size.
    // Re-measure after open/toggle so the list can grow again.
    let needs_resize = ui
        .ctx()
        .data(|d| d.get_temp::<bool>(resize_id).unwrap_or(false));

    if is_open {
        let mut folder_toggled = false;
        let popup_response = egui::Area::new(popup_id)
            .kind(egui::UiKind::Menu)
            .order(egui::Order::Foreground)
            .fixed_pos(button_rect.left_bottom())
            .default_width(combo_width)
            .default_height(popup_height)
            .constrain(true)
            .movable(false)
            .sizing_pass(needs_resize)
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_min_width(combo_width);
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                    egui::ScrollArea::vertical()
                        .max_height(popup_height)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            for (folder_index, folder) in anim_folders.iter().rev() {
                                let header_id =
                                    ui.make_persistent_id(id.with(("folder", *folder_index)));
                                let mut state = CollapsingState::load_with_default_open(
                                    ui.ctx(),
                                    header_id,
                                    true,
                                );
                                let header_response = ui.horizontal(|ui| {
                                    let toggle = state.show_toggle_button(
                                        ui,
                                        egui::collapsing_header::paint_default_icon,
                                    );
                                    ui.label(folder_display_name(folder));
                                    toggle
                                });
                                if header_response.inner.clicked() {
                                    folder_toggled = true;
                                } else if header_response.response.clicked() {
                                    state.toggle(ui);
                                    folder_toggled = true;
                                }
                                if state.is_open() {
                                    ui.indent(header_id, |ui| {
                                        for (anim_index, (name, _)) in
                                            folder.model.anims.iter().enumerate()
                                        {
                                            let available_anim = AnimationIndex {
                                                folder_index: *folder_index,
                                                anim_index,
                                            };

                                            let anim_response = ui.selectable_value(
                                                &mut anim_slot.animation,
                                                Some(available_anim),
                                                name,
                                            );
                                            changed |= anim_response.changed();
                                            if anim_response.clicked() {
                                                is_open = false;
                                            }
                                        }
                                    });
                                }
                                state.store(ui.ctx());
                            }
                        });
                });
            });

        ui.ctx()
            .data_mut(|d| d.insert_temp(resize_id, folder_toggled));
        if folder_toggled {
            ui.ctx().request_repaint();
        }

        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            is_open = false;
        } else if ui.input(|i| i.pointer.any_click())
            && let Some(pos) = ui.ctx().pointer_interact_pos()
            && !button_rect.contains(pos)
            && !popup_response.response.rect.contains(pos)
        {
            is_open = false;
        }
    } else {
        ui.ctx().data_mut(|d| d.insert_temp(resize_id, true));
    }

    ui.ctx().data_mut(|d| d.insert_temp(open_id, is_open));

    // Handle mouse wheel scrolling to change animations
    if combo_response.hovered() {
        // Only react to actual wheel events from this frame.
        // Aggregate all MouseWheel events and collapse to a single step (-1, 0, +1).
        // Use only the latest MouseWheel event this frame. If none, do nothing.
        let step = ui.ctx().input(|i| {
            for e in i.events.iter().rev() {
                if let egui::Event::MouseWheel { delta, .. } = e {
                    return delta.y.signum() as i32;
                }
            }
            0
        });
        if step != 0 {
            // Find current animation index in the list
            let current_index = anim_slot.animation.as_ref().and_then(|current_anim| {
                all_animations.iter().position(|anim| {
                    anim.folder_index == current_anim.folder_index
                        && anim.anim_index == current_anim.anim_index
                })
            });

            if let Some(current_idx) = current_index {
                let new_index = if step > 0 {
                    // Scroll up - go to previous animation
                    if current_idx > 0 {
                        current_idx - 1
                    } else {
                        all_animations.len() - 1 // Wrap around to last
                    }
                } else {
                    // Scroll down - go to next animation
                    if current_idx < all_animations.len() - 1 {
                        current_idx + 1
                    } else {
                        0 // Wrap around to first
                    }
                };

                if new_index != current_idx {
                    anim_slot.animation = Some(all_animations[new_index]);
                    *current_frame = 0.0;
                    changed = true;
                }
            } else if !all_animations.is_empty() {
                // No animation selected, select first/last based on scroll direction
                let new_index = if step > 0 {
                    all_animations.len() - 1 // Scroll up - go to last
                } else {
                    0 // Scroll down - go to first
                };
                anim_slot.animation = Some(all_animations[new_index]);
                *current_frame = 0.0;
                changed = true;
            }
        }
    }

    changed
}

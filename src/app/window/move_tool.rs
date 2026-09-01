use crate::{model_folder::ModelFolderState, path::folder_display_name};
use egui::{
    Color32, CursorIcon, FontId, Frame, Id, Order, Pos2, Rect, Shadow, Stroke, Ui, Vec2,
};
use glam::{Mat4, Quat, Vec3, Vec4Swizzles};
use ssbh_wgpu::RenderModel;

const TOOLBAR_WIDTH: f32 = 132.0;
const GIZMO_PIXELS: f32 = 128.0;
const HANDLE_PIXELS: f32 = 12.0;
const RING_PIXELS: f32 = 10.0;
const AXIS_X: Vec3 = Vec3::X;
const AXIS_Y: Vec3 = Vec3::Y;
const AXIS_Z: Vec3 = Vec3::Z;
const COLOR_X: Color32 = Color32::from_rgb(232, 76, 76);
const COLOR_Y: Color32 = Color32::from_rgb(80, 200, 80);
const COLOR_Z: Color32 = Color32::from_rgb(70, 130, 255);
const COLOR_HOVER: Color32 = Color32::from_rgb(255, 220, 70);
const COLOR_CENTER: Color32 = Color32::from_rgb(230, 230, 230);
const HINT_BG: Color32 = Color32::from_black_alpha(180);

/// How the viewport move tool is currently being used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MoveToolPhase {
    #[default]
    Idle,
    Selecting,
    Editing,
}

/// Active transform gizmo, matching Blender's move / rotate / scale tools.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TransformTool {
    #[default]
    Move,
    Rotate,
    Scale,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GizmoHandle {
    Axis(Axis),
    Plane(Axis, Axis),
    Center,
    Ring(Axis),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Axis {
    X,
    Y,
    Z,
}

impl Axis {
    fn vector(self) -> Vec3 {
        match self {
            Self::X => AXIS_X,
            Self::Y => AXIS_Y,
            Self::Z => AXIS_Z,
        }
    }

    fn color(self) -> Color32 {
        match self {
            Self::X => COLOR_X,
            Self::Y => COLOR_Y,
            Self::Z => COLOR_Z,
        }
    }
}

#[derive(Clone, Copy)]
struct GizmoDrag {
    handle: GizmoHandle,
    tool: TransformTool,
    start_translation: Vec3,
    start_rotation: Quat,
    start_scale: Vec3,
    start_hit: Vec3,
    start_angle: f32,
    start_pointer: Pos2,
    gizmo_len: f32,
}

/// Viewport model-transform tool. Offsets only affect rendering.
pub struct MoveToolState {
    pub phase: MoveToolPhase,
    pub tool: TransformTool,
    pub selected_model: Option<usize>,
    pub spacing: f32,
    hovered_model: Option<usize>,
    hovered_handle: Option<GizmoHandle>,
    drag: Option<GizmoDrag>,
    pending_reset: bool,
}

impl Default for MoveToolState {
    fn default() -> Self {
        Self {
            phase: MoveToolPhase::Idle,
            tool: TransformTool::Move,
            selected_model: None,
            spacing: 25.0,
            hovered_model: None,
            hovered_handle: None,
            drag: None,
            pending_reset: false,
        }
    }
}

impl MoveToolState {
    pub fn begin_selecting(&mut self) {
        self.phase = MoveToolPhase::Selecting;
        self.selected_model = None;
        self.hovered_model = None;
        self.hovered_handle = None;
        self.drag = None;
        self.tool = TransformTool::Move;
    }

    pub fn exit_edit(&mut self) {
        self.phase = MoveToolPhase::Idle;
        self.selected_model = None;
        self.hovered_model = None;
        self.hovered_handle = None;
        self.drag = None;
    }

    pub fn is_selecting(&self) -> bool {
        self.phase == MoveToolPhase::Selecting
    }

    pub fn is_editing(&self) -> bool {
        self.phase == MoveToolPhase::Editing
    }

    pub fn is_dragging(&self) -> bool {
        self.drag.is_some()
    }

    pub fn on_model_removed(&mut self, index: usize) {
        if let Some(selected) = self.selected_model {
            if selected == index {
                self.exit_edit();
            } else if selected > index {
                self.selected_model = Some(selected - 1);
            }
        }
        self.hovered_model = None;
        self.drag = None;
    }

    fn select_model(&mut self, index: usize) {
        self.phase = MoveToolPhase::Editing;
        self.selected_model = Some(index);
        self.hovered_model = Some(index);
        self.tool = TransformTool::Move;
        self.drag = None;
        self.hovered_handle = None;
    }
}

/// Camera controls to suppress while the move tool is using the pointer.
#[derive(Debug, Clone, Copy)]
pub struct CameraLock {
    pub allow_camera: bool,
    pub allow_primary_drag: bool,
}

impl CameraLock {
    fn none() -> Self {
        Self {
            allow_camera: true,
            allow_primary_drag: true,
        }
    }
}

/// Hover highlight, click-to-select, and gizmo dragging.
pub fn handle_move_tool_input(
    ui: &mut Ui,
    viewport: Rect,
    mvp: Mat4,
    camera_pos: Vec3,
    state: &mut MoveToolState,
    models: &mut [ModelFolderState],
    render_models: &mut [RenderModel],
    region_screenshot_active: bool,
) -> CameraLock {
    if region_screenshot_active {
        return CameraLock::none();
    }

    let pointer = ui.input(|i| i.pointer.hover_pos());
    let in_viewport = pointer.is_some_and(|p| viewport.contains(p));
    let over_chrome = pointer.is_some_and(|p| overlay_chrome_rect(viewport, state).contains(p));

    if ui.input(|i| i.key_pressed(egui::Key::Escape)) && !ui.egui_wants_keyboard_input() {
        match state.phase {
            MoveToolPhase::Idle => {}
            MoveToolPhase::Selecting | MoveToolPhase::Editing => state.exit_edit(),
        }
    }

    if state.is_editing() && !ui.egui_wants_keyboard_input() && !ui.input(|i| i.modifiers.command) {
        if ui.input(|i| i.key_pressed(egui::Key::G)) {
            state.tool = TransformTool::Move;
            state.drag = None;
        }
        if ui.input(|i| i.key_pressed(egui::Key::R)) {
            state.tool = TransformTool::Rotate;
            state.drag = None;
        }
        if ui.input(|i| i.key_pressed(egui::Key::S)) {
            state.tool = TransformTool::Scale;
            state.drag = None;
        }
    }

    let mut lock = CameraLock::none();
    if over_chrome {
        lock.allow_primary_drag = false;
    }
    if state.is_selecting() {
        lock.allow_primary_drag = false;
    }
    if state.is_dragging() {
        lock.allow_camera = false;
        lock.allow_primary_drag = false;
    }

    if state.is_editing()
        && let Some(index) = state.selected_model
        && let Some(model) = models.get_mut(index)
    {
        let origin = model.model_translation;
        let gizmo_len = state
            .drag
            .map(|drag| drag.gizmo_len)
            .unwrap_or_else(|| gizmo_world_length(origin, camera_pos, mvp, viewport));
        let rotation = model.model_rotation;

        if let Some(drag) = state.drag
            && let Some(pos) = pointer
        {
            state.hovered_handle = Some(drag.handle);
            apply_gizmo_drag(model, &drag, pos, rotation, mvp, viewport, camera_pos);
            ui.ctx().request_repaint();
            if ui.input(|i| i.pointer.primary_released()) {
                state.drag = None;
            }
            lock.allow_camera = false;
            lock.allow_primary_drag = false;
        } else if in_viewport && !over_chrome {
            state.hovered_handle = hit_test_gizmo(
                pointer,
                origin,
                gizmo_len,
                rotation,
                state.tool,
                mvp,
                viewport,
                camera_pos,
            );
            if state.hovered_handle.is_some() {
                lock.allow_primary_drag = false;
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                if ui.input(|i| i.pointer.primary_pressed())
                    && let Some(handle) = state.hovered_handle
                    && let Some(pos) = pointer
                {
                    state.drag = start_gizmo_drag(
                        handle,
                        state.tool,
                        model,
                        pos,
                        origin,
                        gizmo_len,
                        rotation,
                        mvp,
                        viewport,
                        camera_pos,
                    );
                    lock.allow_camera = false;
                }
            }
        } else if state.drag.is_none() {
            state.hovered_handle = None;
        }
    }

    if state.pending_reset {
        state.pending_reset = false;
        if let Some(index) = state.selected_model
            && let Some(model) = models.get_mut(index)
        {
            model.reset_viewport_transform();
        }
    }

    if state.is_selecting() {
        state.hovered_model = None;
        if in_viewport && !over_chrome && let Some(pos) = pointer {
            ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
            state.hovered_model = pick_model(pos, mvp, viewport, camera_pos, models, render_models);
            if ui.input(|i| i.pointer.primary_clicked())
                && let Some(index) = state.hovered_model
            {
                state.select_model(index);
                lock.allow_primary_drag = false;
            }
        }
    } else if !state.is_editing() {
        state.hovered_model = None;
    }

    apply_highlights(state, render_models);
    lock
}

/// Draw the Select Model button, edit-mode toolbar, and transform gizmos.
pub fn draw_move_tool_overlay(
    ui: &mut Ui,
    viewport: Rect,
    mvp: Mat4,
    camera_pos: Vec3,
    state: &mut MoveToolState,
    models: &[ModelFolderState],
    region_screenshot_active: bool,
) {
    if region_screenshot_active || models.iter().all(|m| !m.is_model_folder()) {
        return;
    }

    match state.phase {
        MoveToolPhase::Idle | MoveToolPhase::Selecting => {
            draw_select_model_button(ui, viewport, state);
            if state.is_selecting() {
                draw_hint(
                    ui,
                    viewport,
                    "Hover a model to highlight it  •  Click to edit  •  Esc to cancel",
                );
                if let Some(index) = state.hovered_model
                    && let Some(model) = models.get(index)
                    && let Some(pointer) = ui.input(|i| i.pointer.hover_pos())
                {
                    let painter = ui.painter();
                    let name = folder_display_name(model);
                    let galley = painter.layout_no_wrap(
                        name,
                        FontId::proportional(13.0),
                        Color32::WHITE,
                    );
                    let rect = Rect::from_min_size(
                        pointer + Vec2::new(16.0, 18.0),
                        galley.size() + Vec2::splat(10.0),
                    );
                    painter.rect_filled(rect, 3.0, HINT_BG);
                    painter.galley(rect.min + Vec2::splat(5.0), galley, Color32::WHITE);
                }
            }
        }
        MoveToolPhase::Editing => {
            draw_edit_toolbar(ui, viewport, state, models);
            if let Some(index) = state.selected_model
                && let Some(model) = models.get(index)
            {
                let gizmo_len = state
                    .drag
                    .map(|drag| drag.gizmo_len)
                    .unwrap_or_else(|| {
                        gizmo_world_length(model.model_translation, camera_pos, mvp, viewport)
                    });
                draw_gizmo(
                    ui,
                    model.model_translation,
                    model.model_rotation,
                    gizmo_len,
                    state.tool,
                    state.hovered_handle,
                    mvp,
                    viewport,
                    camera_pos,
                );
            }
        }
    }
}

/// Spread models evenly along the X axis, centered around the origin.
pub fn arrange_side_by_side(models: &mut [ModelFolderState], spacing: f32) {
    let count = models.len();
    if count == 0 {
        return;
    }

    let start = -(count as f32 - 1.0) * 0.5 * spacing;
    for (i, model) in models.iter_mut().enumerate() {
        model.model_translation = Vec3::new(start + i as f32 * spacing, 0.0, 0.0);
    }
}

fn overlay_chrome_rect(viewport: Rect, state: &MoveToolState) -> Rect {
    match state.phase {
        MoveToolPhase::Idle | MoveToolPhase::Selecting => {
            Rect::from_min_size(viewport.min, Vec2::new(118.0, 32.0))
        }
        MoveToolPhase::Editing => {
            Rect::from_min_size(viewport.min, Vec2::new(TOOLBAR_WIDTH, 236.0))
        }
    }
}

fn docked_frame() -> Frame {
    Frame::new()
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::NONE)
        .inner_margin(egui::Margin::same(6))
        .shadow(Shadow::NONE)
}

fn draw_select_model_button(ui: &mut Ui, viewport: Rect, state: &mut MoveToolState) {
    egui::Area::new(Id::new("move_tool_select_button"))
        .fixed_pos(viewport.min)
        .order(Order::Middle)
        .show(ui.ctx(), |ui| {
            docked_frame().inner_margin(egui::Margin::symmetric(6, 4)).show(ui, |ui| {
                let selected = state.is_selecting();
                if ui
                    .add(egui::Button::new("Select Model").selected(selected))
                    .on_hover_text(
                        "Click a model in the viewport to move, rotate, or scale it. \
                         This only affects rendering.",
                    )
                    .clicked()
                {
                    if selected {
                        state.exit_edit();
                    } else {
                        state.begin_selecting();
                    }
                }
            });
        });
}

fn draw_edit_toolbar(
    ui: &mut Ui,
    viewport: Rect,
    state: &mut MoveToolState,
    models: &[ModelFolderState],
) {
    let name = state
        .selected_model
        .and_then(|i| models.get(i))
        .map(folder_display_name)
        .unwrap_or_default();

    egui::Area::new(Id::new("move_tool_edit_toolbar"))
        .fixed_pos(viewport.min)
        .order(Order::Middle)
        .show(ui.ctx(), |ui| {
            docked_frame().show(ui, |ui| {
                    ui.set_width(TOOLBAR_WIDTH - 12.0);
                    ui.spacing_mut().item_spacing.y = 6.0;

                    if ui
                        .add_sized([ui.available_width(), 28.0], egui::Button::new("Exit edit mode"))
                        .clicked()
                    {
                        state.exit_edit();
                    }

                    ui.separator();
                    if !name.is_empty() {
                        ui.label(egui::RichText::new(name).small().color(Color32::LIGHT_GRAY));
                    }

                    toolbar_tool_button(ui, state, TransformTool::Move, "Move", "G");
                    toolbar_tool_button(ui, state, TransformTool::Rotate, "Rotate", "R");
                    toolbar_tool_button(ui, state, TransformTool::Scale, "Scale", "S");

                    ui.separator();
                    if ui
                        .add_sized([ui.available_width(), 24.0], egui::Button::new("Reset"))
                        .on_hover_text("Reset this model's viewport transform.")
                        .clicked()
                    {
                        state.pending_reset = true;
                    }
                });
        });
}

fn toolbar_tool_button(
    ui: &mut Ui,
    state: &mut MoveToolState,
    tool: TransformTool,
    label: &str,
    shortcut: &str,
) {
    let selected = state.tool == tool;
    if ui
        .add_sized(
            [ui.available_width(), 32.0],
            egui::Button::new(format!("{label}  ({shortcut})")).selected(selected),
        )
        .clicked()
    {
        state.tool = tool;
        state.drag = None;
    }
}

fn draw_hint(ui: &mut Ui, viewport: Rect, text: &str) {
    let painter = ui.painter();
    let pos = Pos2::new(viewport.center().x, viewport.min.y + 44.0);
    let galley = painter.layout_no_wrap(text.to_owned(), FontId::proportional(14.0), Color32::WHITE);
    let rect = Rect::from_center_size(
        pos + Vec2::new(0.0, galley.size().y * 0.5),
        galley.size() + Vec2::splat(16.0),
    );
    painter.rect_filled(rect, 4.0, HINT_BG);
    painter.galley(rect.min + Vec2::splat(8.0), galley, Color32::WHITE);
}

fn apply_highlights(state: &MoveToolState, render_models: &mut [RenderModel]) {
    let highlighted = match state.phase {
        MoveToolPhase::Selecting => state.hovered_model,
        MoveToolPhase::Editing => state.selected_model,
        MoveToolPhase::Idle => None,
    };
    if let Some(index) = highlighted
        && let Some(render_model) = render_models.get_mut(index)
    {
        for mesh in &mut render_model.meshes {
            if mesh.is_visible {
                mesh.is_selected = true;
            }
        }
    }
}

fn pick_model(
    pointer: Pos2,
    mvp: Mat4,
    viewport: Rect,
    _camera_pos: Vec3,
    models: &[ModelFolderState],
    render_models: &[RenderModel],
) -> Option<usize> {
    let mut best: Option<(usize, f32)> = None;

    for (i, (model, render_model)) in models.iter().zip(render_models.iter()).enumerate() {
        if !model.is_model_folder() || !render_model.is_visible {
            continue;
        }
        let Some(score) = model_screen_pick_score(pointer, mvp, viewport, model, render_model)
        else {
            continue;
        };
        if best.is_none_or(|(_, best_score)| score < best_score) {
            best = Some((i, score));
        }
    }

    best.map(|(i, _)| i)
}

/// Screen-space distance from the cursor to the nearest posed bone or visible mesh.
/// A single bounding sphere around the whole skeleton is too large and makes the
/// front model steal hovers meant for a character standing behind it.
fn model_screen_pick_score(
    pointer: Pos2,
    mvp: Mat4,
    viewport: Rect,
    model: &ModelFolderState,
    render_model: &RenderModel,
) -> Option<f32> {
    let mut best = f32::MAX;
    let bones = render_model.bone_world_transforms();

    if !bones.is_empty() {
        for (_, world) in &bones {
            consider_projected(
                &mut best,
                world.transform_point3(Vec3::ZERO),
                pointer,
                mvp,
                viewport,
            );
        }
    } else {
        let transform = model.viewport_transform();
        if let Some(meshex) = model.model.find_meshex() {
            for group in &meshex.mesh_object_groups {
                if !mesh_group_visible(
                    render_model,
                    &group.mesh_object_full_name,
                    &group.mesh_object_name,
                ) {
                    continue;
                }
                let center = transform.transform_point3(Vec3::new(
                    group.bounding_sphere.center.x,
                    group.bounding_sphere.center.y,
                    group.bounding_sphere.center.z,
                ));
                consider_projected(&mut best, center, pointer, mvp, viewport);
            }
        }
        consider_projected(
            &mut best,
            transform.transform_point3(Vec3::ZERO),
            pointer,
            mvp,
            viewport,
        );
    }

    if best.is_finite() {
        Some(best)
    } else {
        None
    }
}

fn consider_projected(
    best: &mut f32,
    point: Vec3,
    pointer: Pos2,
    mvp: Mat4,
    viewport: Rect,
) {
    if let Some(screen) = project_world(point, mvp, viewport) {
        *best = best.min(screen.distance(pointer));
    }
}

fn mesh_group_visible(render_model: &RenderModel, full_name: &str, name: &str) -> bool {
    render_model
        .meshes
        .iter()
        .any(|m| m.is_visible && (m.name == full_name || m.name == name))
}

fn gizmo_world_length(origin: Vec3, camera_pos: Vec3, mvp: Mat4, viewport: Rect) -> f32 {
    // Measure against a camera-facing direction so the gizmo keeps a stable
    // screen size while translating, instead of growing when an axis foreshortens.
    let to_cam = (camera_pos - origin).try_normalize().unwrap_or(AXIS_Y);
    let right = to_cam.cross(AXIS_Y).try_normalize().unwrap_or(AXIS_X);
    let Some(p0) = project_world(origin, mvp, viewport) else {
        return 8.0;
    };
    let Some(p1) = project_world(origin + right, mvp, viewport) else {
        return 8.0;
    };
    let pixels = (p1 - p0).length().max(0.001);
    (GIZMO_PIXELS / pixels).clamp(0.25, 80.0)
}

fn project_world(point: Vec3, mvp: Mat4, viewport: Rect) -> Option<Pos2> {
    let clip = mvp * point.extend(1.0);
    if clip.w <= 1e-4 {
        return None;
    }
    let ndc = clip.xyz() / clip.w;
    if !ndc.x.is_finite() || !ndc.y.is_finite() {
        return None;
    }
    Some(Pos2::new(
        viewport.min.x + (ndc.x * 0.5 + 0.5) * viewport.width(),
        viewport.min.y + (1.0 - (ndc.y * 0.5 + 0.5)) * viewport.height(),
    ))
}

fn camera_ray(pointer: Pos2, viewport: Rect, mvp: Mat4) -> Option<(Vec3, Vec3)> {
    let inv = mvp.inverse();
    let local = (pointer - viewport.min) / viewport.size();
    if !local.x.is_finite() {
        return None;
    }
    let ndc = glam::vec2(local.x * 2.0 - 1.0, 1.0 - local.y * 2.0);
    let near = ndc_to_world(ndc, 0.0, inv)?;
    let far = ndc_to_world(ndc, 1.0, inv)?;
    let dir = (far - near).try_normalize()?;
    Some((near, dir))
}

fn ndc_to_world(ndc: glam::Vec2, z: f32, inv: Mat4) -> Option<Vec3> {
    let clip = inv * glam::vec4(ndc.x, ndc.y, z, 1.0);
    if clip.w.abs() < 1e-8 {
        return None;
    }
    Some(clip.xyz() / clip.w)
}

fn ray_plane(origin: Vec3, dir: Vec3, point: Vec3, normal: Vec3) -> Option<Vec3> {
    let denom = dir.dot(normal);
    if denom.abs() < 1e-6 {
        return None;
    }
    let t = (point - origin).dot(normal) / denom;
    if t < 0.0 {
        None
    } else {
        Some(origin + dir * t)
    }
}

fn axis_drag_plane_normal(axis: Vec3, camera_pos: Vec3, origin: Vec3) -> Vec3 {
    let to_cam = (camera_pos - origin).normalize_or(AXIS_Y);
    let n = axis.cross(to_cam).cross(axis);
    n.try_normalize().unwrap_or(to_cam)
}

fn hit_test_gizmo(
    pointer: Option<Pos2>,
    origin: Vec3,
    gizmo_len: f32,
    rotation: Quat,
    tool: TransformTool,
    mvp: Mat4,
    viewport: Rect,
    camera_pos: Vec3,
) -> Option<GizmoHandle> {
    let pos = pointer?;
    let Some(origin_screen) = project_world(origin, mvp, viewport) else {
        return None;
    };

    match tool {
        TransformTool::Move => hit_test_move(pos, origin, origin_screen, gizmo_len, mvp, viewport),
        TransformTool::Rotate => {
            hit_test_rotate(pos, origin, gizmo_len, mvp, viewport, camera_pos)
        }
        TransformTool::Scale => {
            hit_test_scale(pos, origin, origin_screen, gizmo_len, rotation, mvp, viewport)
        }
    }
}

fn hit_test_move(
    pos: Pos2,
    origin: Vec3,
    origin_screen: Pos2,
    gizmo_len: f32,
    mvp: Mat4,
    viewport: Rect,
) -> Option<GizmoHandle> {
    let mut best: Option<(GizmoHandle, f32)> = None;
    let center_radius = HANDLE_PIXELS + 4.0;
    if origin_screen.distance(pos) <= center_radius {
        return Some(GizmoHandle::Center);
    }

    for (a, b) in [(Axis::X, Axis::Y), (Axis::X, Axis::Z), (Axis::Y, Axis::Z)] {
        if let Some(plane_pos) = plane_handle_screen(origin, a, b, gizmo_len, mvp, viewport) {
            let d = plane_pos.distance(pos);
            if d <= HANDLE_PIXELS + 2.0 {
                consider(&mut best, GizmoHandle::Plane(a, b), d);
            }
        }
    }

    for axis in [Axis::X, Axis::Y, Axis::Z] {
        if let Some(end) = project_world(origin + axis.vector() * gizmo_len, mvp, viewport) {
            let d = distance_to_segment(pos, origin_screen, end);
            if d <= HANDLE_PIXELS {
                consider(&mut best, GizmoHandle::Axis(axis), d);
            }
        }
    }

    best.map(|(h, _)| h)
}

fn hit_test_scale(
    pos: Pos2,
    origin: Vec3,
    origin_screen: Pos2,
    gizmo_len: f32,
    rotation: Quat,
    mvp: Mat4,
    viewport: Rect,
) -> Option<GizmoHandle> {
    let mut best: Option<(GizmoHandle, f32)> = None;
    if origin_screen.distance(pos) <= HANDLE_PIXELS + 2.0 {
        best = Some((GizmoHandle::Center, origin_screen.distance(pos)));
    }
    for axis in [Axis::X, Axis::Y, Axis::Z] {
        let dir = rotation * axis.vector();
        if let Some(end) = project_world(origin + dir * gizmo_len, mvp, viewport) {
            let d = end.distance(pos).min(distance_to_segment(pos, origin_screen, end));
            if d <= HANDLE_PIXELS {
                consider(&mut best, GizmoHandle::Axis(axis), d);
            }
        }
    }
    best.map(|(h, _)| h)
}

fn hit_test_rotate(
    pos: Pos2,
    origin: Vec3,
    gizmo_len: f32,
    mvp: Mat4,
    viewport: Rect,
    camera_pos: Vec3,
) -> Option<GizmoHandle> {
    let mut best: Option<(GizmoHandle, f32)> = None;
    for axis in [Axis::X, Axis::Y, Axis::Z] {
        let d = ring_screen_distance(pos, origin, axis.vector(), gizmo_len, mvp, viewport, camera_pos);
        if d <= RING_PIXELS {
            consider(&mut best, GizmoHandle::Ring(axis), d);
        }
    }
    if best.is_some() {
        return best.map(|(h, _)| h);
    }

    let Some(origin_screen) = project_world(origin, mvp, viewport) else {
        return None;
    };
    let to_cam = (camera_pos - origin).normalize_or(AXIS_Y);
    let right = to_cam.cross(AXIS_Y).try_normalize().unwrap_or(AXIS_X);
    let radius = project_world(origin + right * gizmo_len, mvp, viewport)
        .map(|p| p.distance(origin_screen))
        .unwrap_or(GIZMO_PIXELS);
    if origin_screen.distance(pos) <= radius {
        Some(GizmoHandle::Center)
    } else {
        None
    }
}

fn consider(best: &mut Option<(GizmoHandle, f32)>, handle: GizmoHandle, distance: f32) {
    match best {
        Some((_, best_d)) if distance >= *best_d => {}
        _ => *best = Some((handle, distance)),
    }
}

fn plane_handle_screen(
    origin: Vec3,
    a: Axis,
    b: Axis,
    gizmo_len: f32,
    mvp: Mat4,
    viewport: Rect,
) -> Option<Pos2> {
    let p = origin + (a.vector() + b.vector()) * gizmo_len * 0.32;
    project_world(p, mvp, viewport)
}

fn distance_to_segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let len_sq = ab.length_sq();
    if len_sq < 1e-4 {
        return p.distance(a);
    }
    let t = ((p - a).dot(ab) / len_sq).clamp(0.0, 1.0);
    (a + ab * t).distance(p)
}

fn ring_screen_distance(
    pos: Pos2,
    origin: Vec3,
    axis: Vec3,
    radius: f32,
    mvp: Mat4,
    viewport: Rect,
    camera_pos: Vec3,
) -> f32 {
    let (u, v) = ring_axes(axis);
    let mut best = f32::MAX;
    let facing = axis.dot((camera_pos - origin).normalize_or(AXIS_Y));
    // Edge-on rings look like lines through the sphere center; ignore them so
    // a center/trackball grab is not stolen by an axis line.
    if facing.abs() < 0.35 {
        return f32::MAX;
    }
    let steps = 48;
    let mut prev = None;
    for i in 0..=steps {
        let t = i as f32 / steps as f32 * std::f32::consts::TAU;
        let p = origin + (u * t.cos() + v * t.sin()) * radius;
        if let Some(screen) = project_world(p, mvp, viewport) {
            if let Some(prev) = prev {
                best = best.min(distance_to_segment(pos, prev, screen));
            }
            prev = Some(screen);
        } else {
            prev = None;
        }
    }
    best
}

fn ring_axes(axis: Vec3) -> (Vec3, Vec3) {
    let other = if axis.dot(AXIS_Y).abs() < 0.9 {
        AXIS_Y
    } else {
        AXIS_X
    };
    let u = axis.cross(other).normalize();
    let v = axis.cross(u).normalize();
    (u, v)
}

fn start_gizmo_drag(
    handle: GizmoHandle,
    tool: TransformTool,
    model: &ModelFolderState,
    pointer: Pos2,
    origin: Vec3,
    gizmo_len: f32,
    rotation: Quat,
    mvp: Mat4,
    viewport: Rect,
    camera_pos: Vec3,
) -> Option<GizmoDrag> {
    let start_hit = drag_hit(handle, tool, pointer, origin, rotation, mvp, viewport, camera_pos)
        .unwrap_or(origin);
    let start_angle = match handle {
        GizmoHandle::Ring(_) => project_world(origin, mvp, viewport)
            .map(|origin_screen| screen_angle(pointer, origin_screen))
            .unwrap_or(0.0),
        _ => 0.0,
    };
    Some(GizmoDrag {
        handle,
        tool,
        start_translation: model.model_translation,
        start_rotation: model.model_rotation,
        start_scale: model.model_scale,
        start_hit,
        start_angle,
        start_pointer: pointer,
        gizmo_len,
    })
}

fn apply_gizmo_drag(
    model: &mut ModelFolderState,
    drag: &GizmoDrag,
    pointer: Pos2,
    rotation: Quat,
    mvp: Mat4,
    viewport: Rect,
    camera_pos: Vec3,
) {
    let origin = drag.start_translation;

    match (drag.tool, drag.handle) {
        (TransformTool::Rotate, GizmoHandle::Ring(axis)) => {
            let Some(origin_screen) = project_world(origin, mvp, viewport) else {
                return;
            };
            let delta = screen_angle(pointer, origin_screen) - drag.start_angle;
            model.model_rotation =
                Quat::from_axis_angle(axis.vector(), -delta) * drag.start_rotation;
        }
        (TransformTool::Rotate, GizmoHandle::Center) => {
            let delta = pointer - drag.start_pointer;
            let (cam_right, cam_up) = camera_screen_axes(origin, camera_pos);
            let yaw = -delta.x * 0.008;
            let pitch = -delta.y * 0.008;
            model.model_rotation = Quat::from_axis_angle(cam_up, yaw)
                * Quat::from_axis_angle(cam_right, pitch)
                * drag.start_rotation;
        }
        _ => {
            let Some(hit) = drag_hit(
                drag.handle,
                drag.tool,
                pointer,
                origin,
                rotation,
                mvp,
                viewport,
                camera_pos,
            ) else {
                return;
            };

            match (drag.tool, drag.handle) {
                (TransformTool::Scale, GizmoHandle::Axis(axis)) => {
                    let dir = rotation * axis.vector();
                    let start = (drag.start_hit - origin).dot(dir);
                    let current = (hit - origin).dot(dir);
                    if start.abs() > 1e-4 {
                        let factor = (current / start).abs().clamp(0.05, 20.0);
                        let mut scale = drag.start_scale;
                        match axis {
                            Axis::X => scale.x = drag.start_scale.x * factor,
                            Axis::Y => scale.y = drag.start_scale.y * factor,
                            Axis::Z => scale.z = drag.start_scale.z * factor,
                        }
                        model.model_scale = scale.max(Vec3::splat(0.05));
                    }
                }
                (TransformTool::Scale, GizmoHandle::Center) => {
                    let start = (drag.start_hit - origin).length();
                    let current = (hit - origin).length();
                    if start > 1e-4 {
                        let factor = (current / start).abs().clamp(0.05, 20.0);
                        model.model_scale = (drag.start_scale * factor).max(Vec3::splat(0.05));
                    }
                }
                (TransformTool::Move, GizmoHandle::Axis(axis)) => {
                    let dir = axis.vector();
                    let delta = (hit - drag.start_hit).dot(dir) * dir;
                    model.model_translation = drag.start_translation + delta;
                }
                (TransformTool::Move, GizmoHandle::Plane(a, b)) => {
                    let n = a.vector().cross(b.vector());
                    let delta = hit - drag.start_hit;
                    let projected = delta - n * delta.dot(n);
                    model.model_translation = drag.start_translation + projected;
                }
                (TransformTool::Move, GizmoHandle::Center) => {
                    model.model_translation = drag.start_translation + (hit - drag.start_hit);
                }
                _ => {}
            }
        }
    }
}

fn screen_angle(pointer: Pos2, origin_screen: Pos2) -> f32 {
    let delta = pointer - origin_screen;
    delta.y.atan2(delta.x)
}

fn camera_screen_axes(origin: Vec3, camera_pos: Vec3) -> (Vec3, Vec3) {
    let forward = (origin - camera_pos).normalize_or(AXIS_Z);
    let right = AXIS_Y.cross(forward).try_normalize().unwrap_or(AXIS_X);
    let up = forward.cross(right).normalize_or(AXIS_Y);
    (right, up)
}

fn drag_hit(
    handle: GizmoHandle,
    tool: TransformTool,
    pointer: Pos2,
    origin: Vec3,
    rotation: Quat,
    mvp: Mat4,
    viewport: Rect,
    camera_pos: Vec3,
) -> Option<Vec3> {
    let (ray_o, ray_d) = camera_ray(pointer, viewport, mvp)?;
    match handle {
        GizmoHandle::Axis(axis) => {
            let dir = if tool == TransformTool::Scale {
                rotation * axis.vector()
            } else {
                axis.vector()
            };
            let n = axis_drag_plane_normal(dir, camera_pos, origin);
            let hit = ray_plane(ray_o, ray_d, origin, n)?;
            let t = (hit - origin).dot(dir);
            Some(origin + dir * t)
        }
        GizmoHandle::Plane(a, b) => {
            let n = a.vector().cross(b.vector()).normalize_or(AXIS_Y);
            ray_plane(ray_o, ray_d, origin, n)
        }
        GizmoHandle::Center => {
            let n = (camera_pos - origin).normalize_or(AXIS_Y);
            ray_plane(ray_o, ray_d, origin, n)
        }
        GizmoHandle::Ring(axis) => ray_plane(ray_o, ray_d, origin, axis.vector()),
    }
}

fn draw_gizmo(
    ui: &mut Ui,
    origin: Vec3,
    rotation: Quat,
    gizmo_len: f32,
    tool: TransformTool,
    hovered: Option<GizmoHandle>,
    mvp: Mat4,
    viewport: Rect,
    camera_pos: Vec3,
) {
    let painter = ui.painter();
    let Some(origin_screen) = project_world(origin, mvp, viewport) else {
        return;
    };

    match tool {
        TransformTool::Move => {
            draw_plane_handles(painter, origin, gizmo_len, hovered, mvp, viewport);
            draw_move_axes(painter, origin, origin_screen, gizmo_len, hovered, mvp, viewport);
            draw_center(painter, origin_screen, hovered == Some(GizmoHandle::Center));
        }
        TransformTool::Rotate => {
            for axis in [Axis::X, Axis::Y, Axis::Z] {
                let color = if hovered == Some(GizmoHandle::Ring(axis)) {
                    COLOR_HOVER
                } else {
                    axis.color()
                };
                draw_ring(
                    painter,
                    origin,
                    axis.vector(),
                    gizmo_len,
                    color,
                    mvp,
                    viewport,
                    camera_pos,
                );
            }
            draw_center(painter, origin_screen, hovered == Some(GizmoHandle::Center));
        }
        TransformTool::Scale => {
            draw_scale_axes(
                painter,
                origin,
                origin_screen,
                gizmo_len,
                rotation,
                hovered,
                mvp,
                viewport,
            );
            draw_center(painter, origin_screen, hovered == Some(GizmoHandle::Center));
        }
    }
}

fn draw_move_axes(
    painter: &egui::Painter,
    origin: Vec3,
    origin_screen: Pos2,
    gizmo_len: f32,
    hovered: Option<GizmoHandle>,
    mvp: Mat4,
    viewport: Rect,
) {
    for axis in [Axis::X, Axis::Y, Axis::Z] {
        let Some(end) = project_world(origin + axis.vector() * gizmo_len, mvp, viewport) else {
            continue;
        };
        let color = if hovered == Some(GizmoHandle::Axis(axis)) {
            COLOR_HOVER
        } else {
            axis.color()
        };
        painter.line_segment(
            [origin_screen, end],
            Stroke::new(2.5, color),
        );
        draw_arrow_head(painter, origin_screen, end, color);
    }
}

fn draw_scale_axes(
    painter: &egui::Painter,
    origin: Vec3,
    origin_screen: Pos2,
    gizmo_len: f32,
    rotation: Quat,
    hovered: Option<GizmoHandle>,
    mvp: Mat4,
    viewport: Rect,
) {
    for axis in [Axis::X, Axis::Y, Axis::Z] {
        let dir = rotation * axis.vector();
        let Some(end) = project_world(origin + dir * gizmo_len, mvp, viewport) else {
            continue;
        };
        let color = if hovered == Some(GizmoHandle::Axis(axis)) {
            COLOR_HOVER
        } else {
            axis.color()
        };
        painter.line_segment([origin_screen, end], Stroke::new(2.5, color));
        let cube = Rect::from_center_size(end, Vec2::splat(9.0));
        painter.rect_filled(cube, 1.0, color);
    }
}

fn draw_plane_handles(
    painter: &egui::Painter,
    origin: Vec3,
    gizmo_len: f32,
    hovered: Option<GizmoHandle>,
    mvp: Mat4,
    viewport: Rect,
) {
    for (a, b) in [(Axis::X, Axis::Y), (Axis::X, Axis::Z), (Axis::Y, Axis::Z)] {
        let Some(p) = plane_handle_screen(origin, a, b, gizmo_len, mvp, viewport) else {
            continue;
        };
        let hovered_here = hovered == Some(GizmoHandle::Plane(a, b));
        let fill = if hovered_here {
            COLOR_HOVER.gamma_multiply(0.55)
        } else {
            Color32::from_rgba_unmultiplied(
                ((a.color().r() as u16 + b.color().r() as u16) / 2) as u8,
                ((a.color().g() as u16 + b.color().g() as u16) / 2) as u8,
                ((a.color().b() as u16 + b.color().b() as u16) / 2) as u8,
                90,
            )
        };
        painter.rect_filled(Rect::from_center_size(p, Vec2::splat(11.0)), 1.0, fill);
    }
}

fn draw_arrow_head(painter: &egui::Painter, start: Pos2, end: Pos2, color: Color32) {
    let dir = (end - start).normalized();
    if !dir.x.is_finite() {
        return;
    }
    let n = Vec2::new(-dir.y, dir.x);
    let tip = end;
    let base = end - dir * 12.0;
    painter.add(egui::Shape::convex_polygon(
        vec![tip, base + n * 5.0, base - n * 5.0],
        color,
        Stroke::NONE,
    ));
}

fn draw_center(painter: &egui::Painter, origin_screen: Pos2, hovered: bool) {
    let color = if hovered { COLOR_HOVER } else { COLOR_CENTER };
    painter.circle_filled(origin_screen, 5.5, color);
    painter.circle_stroke(origin_screen, 5.5, Stroke::new(1.0, Color32::BLACK));
}

fn draw_ring(
    painter: &egui::Painter,
    origin: Vec3,
    axis: Vec3,
    radius: f32,
    color: Color32,
    mvp: Mat4,
    viewport: Rect,
    camera_pos: Vec3,
) {
    let (u, v) = ring_axes(axis);
    let to_cam = (camera_pos - origin).normalize_or(AXIS_Y);
    let steps = 64;
    let mut points = Vec::new();
    for i in 0..=steps {
        let t = i as f32 / steps as f32 * std::f32::consts::TAU;
        let p = origin + (u * t.cos() + v * t.sin()) * radius;
        let facing = (p - origin).dot(to_cam);
        if let Some(screen) = project_world(p, mvp, viewport) {
            let alpha = if facing > 0.0 { 255 } else { 70 };
            if let Some(last) = points.last().copied() {
                painter.line_segment(
                    [last, screen],
                    Stroke::new(2.2, Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)),
                );
            }
            points.push(screen);
        } else {
            points.clear();
        }
    }
}

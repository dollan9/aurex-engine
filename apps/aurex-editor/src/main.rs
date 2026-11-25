#![forbid(unsafe_code)]

//! Aurex Engine Native Desktop Editor (`aurex-editor`).
//! Supports full native winit + wgpu + egui desktop windowing as well as deterministic
//! `--smoke-test` and `--headless-screenshot <out.png>` verification modes.

use aurex_core::EngineResult;
use aurex_editor_ui::{AurexEditorApp, NewGameStep, ProjectManagerSection, WorkspaceKind};
use aurex_project::ProjectManager;
use aurex_rendering::{AurexGpuRenderer, GizmoMode, RenderStats};
use clap::Parser;
use egui_wgpu::ScreenDescriptor;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tracing_subscriber::EnvFilter;
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId};

/// Gentle idle wakeup cadence used strictly for non-blocking IPC polling when no repaint is due.
const IDLE_IPC_POLL_INTERVAL: Duration = Duration::from_millis(50);
/// Upper bound beyond which an `egui` `repaint_delay` is treated as "no scheduled repaint".
const MAX_SCHEDULED_REPAINT_DELAY: Duration = Duration::from_secs(3600);
const MIN_VIEWPORT_DIMENSION: u32 = 64;
const MAX_VIEWPORT_DIMENSION: u32 = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FrameSchedule {
    control_flow: ControlFlow,
    request_immediate_redraw: bool,
    next_repaint_at: Option<Instant>,
}

/// Computes physical pixel dimensions for the 3D viewport render target using HiDPI scale.
#[must_use]
fn compute_physical_viewport_size(logical_size: [u32; 2], scale_factor: f64) -> [u32; 2] {
    let scale = if scale_factor.is_finite() && scale_factor > 0.0 {
        scale_factor.clamp(0.5, 4.0)
    } else {
        1.0
    };
    let w = ((f64::from(logical_size[0].max(MIN_VIEWPORT_DIMENSION)) * scale).round() as u32)
        .clamp(MIN_VIEWPORT_DIMENSION, MAX_VIEWPORT_DIMENSION);
    let h = ((f64::from(logical_size[1].max(MIN_VIEWPORT_DIMENSION)) * scale).round() as u32)
        .clamp(MIN_VIEWPORT_DIMENSION, MAX_VIEWPORT_DIMENSION);
    [w, h]
}

/// Returns `true` only when the 3D viewport can be visible (skipped when Project Manager covers the screen).
#[must_use]
const fn should_render_3d_viewport(show_project_manager: bool) -> bool {
    !show_project_manager
}

/// Maps `GizmoMode` to its renderer identifier without per-frame `String` allocation.
#[must_use]
const fn gizmo_mode_str(mode: GizmoMode) -> &'static str {
    match mode {
        GizmoMode::Move => "Move",
        GizmoMode::Rotate => "Rotate",
        GizmoMode::Scale => "Scale",
    }
}

/// Computes the next `winit` `ControlFlow` and repaint deadline honoring `egui` `repaint_delay`,
/// continuous PIE/simulation cadence, and low-CPU idle IPC polling.
#[must_use]
fn compute_frame_schedule(
    now: Instant,
    repaint_delay: Duration,
    continuous_active: bool,
    ipc_active: bool,
    target_fps: u32,
) -> FrameSchedule {
    let mut desired_repaint_delay = if repaint_delay < MAX_SCHEDULED_REPAINT_DELAY {
        Some(repaint_delay)
    } else {
        None
    };

    if continuous_active {
        let fps = f64::from(target_fps.clamp(30, 360));
        let frame_interval = Duration::from_secs_f64(1.0 / fps);
        desired_repaint_delay = Some(match desired_repaint_delay {
            Some(existing) => existing.min(frame_interval),
            None => frame_interval,
        });
    }

    if let Some(delay) = desired_repaint_delay {
        if delay.is_zero() {
            return FrameSchedule {
                control_flow: ControlFlow::WaitUntil(now),
                request_immediate_redraw: true,
                next_repaint_at: None,
            };
        }
        let repaint_at = now.checked_add(delay).unwrap_or(now);
        let wake_at = if ipc_active {
            let ipc_at = now.checked_add(IDLE_IPC_POLL_INTERVAL).unwrap_or(now);
            repaint_at.min(ipc_at)
        } else {
            repaint_at
        };
        return FrameSchedule {
            control_flow: ControlFlow::WaitUntil(wake_at),
            request_immediate_redraw: false,
            next_repaint_at: Some(repaint_at),
        };
    }

    if ipc_active {
        let ipc_at = now.checked_add(IDLE_IPC_POLL_INTERVAL).unwrap_or(now);
        FrameSchedule {
            control_flow: ControlFlow::WaitUntil(ipc_at),
            request_immediate_redraw: false,
            next_repaint_at: None,
        }
    } else {
        FrameSchedule {
            control_flow: ControlFlow::Wait,
            request_immediate_redraw: false,
            next_repaint_at: None,
        }
    }
}

#[derive(Debug, Parser)]
#[command(
    name = "dorex-editor",
    version,
    about = "Dorex Engine Native Desktop Editor"
)]
struct EditorArgs {
    /// Optional project directory to open immediately, bypassing Project Manager.
    #[arg(long)]
    project: Option<PathBuf>,

    /// Open directly into a specific workspace (e.g. `world_observer`, `visual_scripting`).
    #[arg(long)]
    workspace: Option<String>,

    /// Run headless initialization smoke test and exit 0.
    #[arg(long)]
    smoke_test: bool,

    /// Render the live editor UI + 3D wgpu viewport offscreen into a PNG file and exit.
    #[arg(long)]
    headless_screenshot: Option<PathBuf>,

    /// Spawn a sample lit 3D scene when taking a headless screenshot with no project open.
    #[arg(long)]
    demo_scene: bool,

    /// Optional Project Manager section (`recent`, `new_game`, `templates`, `settings`).
    #[arg(long)]
    pm_section: Option<String>,

    /// Optional New Game wizard step (`1`, `2`, `3`, `4`).
    #[arg(long)]
    wizard_step: Option<u8>,
}

fn render_headless_editor_screenshot(args: &EditorArgs, out_path: &Path) -> EngineResult<()> {
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
        apply_limit_buckets: false,
    }))
    .map_err(|e| {
        aurex_core::EngineError::new(aurex_core::ErrorCode::RenderFailure, e.to_string())
    })?;
    let (device, queue) =
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).map_err(
            |e| aurex_core::EngineError::new(aurex_core::ErrorCode::RenderFailure, e.to_string()),
        )?;
    let device = Arc::new(device);
    let queue = Arc::new(queue);

    let width = 1440u32;
    let height = 900u32;
    let format = wgpu::TextureFormat::Rgba8Unorm;

    let mut gpu_3d = AurexGpuRenderer::from_device(device.clone(), queue.clone(), format)?;
    let mut egui_renderer =
        egui_wgpu::Renderer::new(&device, format, egui_wgpu::RendererOptions::default());

    let mut app = AurexEditorApp::new(ProjectManager::default_user_registry(), false);
    if let Some(sec) = &args.pm_section {
        app.state.show_project_manager = true;
        app.state.pm_section = match sec.as_str() {
            "home" => ProjectManagerSection::Home,
            "new_game" => ProjectManagerSection::NewGame,
            "templates" => ProjectManagerSection::ProjectTemplates,
            "settings" => ProjectManagerSection::EngineSettings,
            _ => ProjectManagerSection::RecentProjects,
        };
    }
    if let Some(step) = args.wizard_step {
        app.state.show_project_manager = true;
        app.state.pm_section = ProjectManagerSection::NewGame;
        app.state.wizard_step = match step {
            2 => NewGameStep::Configure,
            3 => NewGameStep::Modules,
            4 => NewGameStep::Review,
            _ => NewGameStep::Template,
        };
    }
    if let Some(proj) = &args.project {
        app.session.context.open_project_at(proj)?;
        app.state.show_project_manager = false;
    } else if args.demo_scene || args.workspace.is_some() {
        app.load_demo_showcase();
    }
    if let Some(ws_name) = &args.workspace
        && let Some(ws) = WorkspaceKind::from_cli_name(ws_name)
    {
        app.focus_workspace(ws);
    }

    let egui_ctx = egui::Context::default();
    let screen_rect =
        egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width as f32, height as f32));
    // Warm-up layout pass so dock pane sizes, fonts, and viewport_size_px settle accurately.
    let warmup_out = egui_ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen_rect),
            ..Default::default()
        },
        |ui| {
            app.render_ui(ui);
        },
    );
    for (id, deltas) in &warmup_out.textures_delta.set {
        for delta in deltas {
            egui_renderer.update_texture(&device, &queue, *id, delta);
        }
    }

    // Create 2x supersampled offscreen 3D viewport texture only when Project Manager is not covering the screen.
    let _vp_keepalive = if should_render_3d_viewport(app.state.show_project_manager) {
        let vp_w = (app.viewport_size_px[0].max(480) * 2).min(2560);
        let vp_h = (app.viewport_size_px[1].max(270) * 2).min(1440);
        let vp_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("aurex_headless_vp"),
            size: wgpu::Extent3d {
                width: vp_w,
                height: vp_h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let vp_view = vp_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let gizmo_opt = (!app.state.select_tool_active && app.state.viewport_show_gizmos)
            .then_some(gizmo_mode_str(app.state.gizmo_mode));
        let _stats = gpu_3d.render_world_to_target(
            &app.session.context.ecs_world,
            Some(&app.session.context.asset_db),
            &app.state.viewport_camera,
            app.state.render_mode,
            &app.session.context.selected_entities,
            gizmo_opt,
            &vp_view,
            vp_w,
            vp_h,
        )?;
        let vp_id =
            egui_renderer.register_native_texture(&device, &vp_view, wgpu::FilterMode::Linear);
        app.viewport_texture = Some(vp_id);
        Some((vp_tex, vp_view))
    } else {
        None
    };

    let mut raw_input = egui::RawInput {
        screen_rect: Some(screen_rect),
        ..Default::default()
    };
    let mut full_output = egui_ctx.run_ui(raw_input.take(), |ui| {
        app.render_ui(ui);
    });
    let paint_jobs = egui_ctx.tessellate(
        std::mem::take(&mut full_output.shapes),
        full_output.pixels_per_point,
    );

    for (id, deltas) in &full_output.textures_delta.set {
        for delta in deltas {
            egui_renderer.update_texture(&device, &queue, *id, delta);
        }
    }
    full_output.textures_delta.clear();

    let out_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("aurex_ui_screenshot"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let out_view = out_tex.create_view(&wgpu::TextureViewDescriptor::default());
    let screen_desc = ScreenDescriptor {
        size_in_pixels: [width, height],
        pixels_per_point: 1.0,
    };

    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("aurex_ui_encoder"),
    });
    egui_renderer.update_buffers(&device, &queue, &mut encoder, &paint_jobs, &screen_desc);
    {
        let rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("aurex_ui_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &out_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        r: 0.063,
                        g: 0.067,
                        b: 0.078,
                        a: 1.0,
                    }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        egui_renderer.render(&mut rpass.forget_lifetime(), &paint_jobs, &screen_desc);
    }

    let bytes_per_row = (width * 4).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
        * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let staging = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("aurex_ui_readback"),
        size: u64::from(bytes_per_row) * u64::from(height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        out_tex.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &staging,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(bytes_per_row),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    queue.submit(std::iter::once(encoder.finish()));

    let slice = staging.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    let _ = device.poll(wgpu::PollType::Wait {
        submission_index: None,
        timeout: Some(std::time::Duration::from_secs(5)),
    });
    rx.recv()
        .map_err(|e| {
            aurex_core::EngineError::new(aurex_core::ErrorCode::RenderFailure, e.to_string())
        })?
        .map_err(|e| {
            aurex_core::EngineError::new(aurex_core::ErrorCode::RenderFailure, e.to_string())
        })?;

    let mapped = slice.get_mapped_range().map_err(|e| {
        aurex_core::EngineError::new(aurex_core::ErrorCode::RenderFailure, e.to_string())
    })?;
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for row in 0..height as usize {
        let start = row * bytes_per_row as usize;
        rgba.extend_from_slice(&mapped[start..start + (width * 4) as usize]);
    }
    drop(mapped);
    staging.unmap();

    AurexGpuRenderer::save_rgba_as_png(&rgba, width, height, out_path)?;
    Ok(())
}

struct LiveEditorWindowState {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    surface_config: wgpu::SurfaceConfiguration,
    device: Arc<wgpu::Device>,
    queue: Arc<wgpu::Queue>,
    egui_ctx: egui::Context,
    egui_winit: egui_winit::State,
    egui_renderer: egui_wgpu::Renderer,
    gpu_3d: AurexGpuRenderer,
    vp_texture: wgpu::Texture,
    vp_view: wgpu::TextureView,
    vp_size: [u32; 2],
}

struct LiveEditorRunner {
    app: AurexEditorApp,
    windowed: Option<LiveEditorWindowState>,
    next_repaint_at: Option<Instant>,
}

impl ApplicationHandler for LiveEditorRunner {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.windowed.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("Dorex Engine")
            .with_inner_size(winit::dpi::LogicalSize::new(1440.0, 900.0));
        let Ok(window) = event_loop.create_window(attrs) else {
            event_loop.exit();
            return;
        };
        let window = Arc::new(window);
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_with_display_handle_from_env(
                Box::new(event_loop.owned_display_handle()),
            ));
        let Ok(surface) = instance.create_surface(window.clone()) else {
            event_loop.exit();
            return;
        };
        let Ok(adapter) =
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
                apply_limit_buckets: false,
            }))
        else {
            event_loop.exit();
            return;
        };
        let Ok((device, queue)) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
        else {
            event_loop.exit();
            return;
        };
        let device = Arc::new(device);
        let queue = Arc::new(queue);
        let size = window.inner_size();
        let caps = surface.get_capabilities(&adapter);
        let surface_format = caps
            .formats
            .iter()
            .copied()
            .find(|f| !f.is_srgb())
            .unwrap_or(wgpu::TextureFormat::Bgra8Unorm);

        let surface_config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: surface_format,
            color_space: wgpu::SurfaceColorSpace::default(),
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::AutoVsync,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &surface_config);

        let egui_ctx = egui::Context::default();
        let egui_winit = egui_winit::State::new(
            egui_ctx.clone(),
            egui::ViewportId::ROOT,
            window.as_ref(),
            Some(window.scale_factor() as f32),
            None,
            None,
        );
        let mut egui_renderer = egui_wgpu::Renderer::new(
            &device,
            surface_format,
            egui_wgpu::RendererOptions::default(),
        );
        let Ok(gpu_3d) = AurexGpuRenderer::from_device(
            device.clone(),
            queue.clone(),
            wgpu::TextureFormat::Rgba8Unorm,
        ) else {
            event_loop.exit();
            return;
        };

        let vp_size =
            compute_physical_viewport_size(self.app.viewport_size_px, window.scale_factor());
        let (vp_texture, vp_view) = create_vp_target(&device, vp_size[0], vp_size[1]);
        let tex_id =
            egui_renderer.register_native_texture(&device, &vp_view, wgpu::FilterMode::Linear);
        self.app.viewport_texture = Some(tex_id);

        self.windowed = Some(LiveEditorWindowState {
            window,
            surface,
            surface_config,
            device,
            queue,
            egui_ctx,
            egui_winit,
            egui_renderer,
            gpu_3d,
            vp_texture,
            vp_view,
            vp_size,
        });
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let Some(win_state) = &mut self.windowed else {
            return;
        };
        let resp = win_state
            .egui_winit
            .on_window_event(&win_state.window, &event);
        if resp.repaint {
            win_state.window.request_redraw();
        }
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(new_size) => {
                if new_size.width > 0 && new_size.height > 0 {
                    win_state.surface_config.width = new_size.width;
                    win_state.surface_config.height = new_size.height;
                    win_state
                        .surface
                        .configure(&win_state.device, &win_state.surface_config);
                }
            }
            WindowEvent::RedrawRequested => {
                let frame_start = Instant::now();
                let mut render_ms = 0.0f32;
                let mut render_stats: Option<RenderStats> = None;

                if should_render_3d_viewport(self.app.state.show_project_manager) {
                    if self.app.viewport_size_px[0] >= MIN_VIEWPORT_DIMENSION
                        && self.app.viewport_size_px[1] >= MIN_VIEWPORT_DIMENSION
                    {
                        let desired = compute_physical_viewport_size(
                            self.app.viewport_size_px,
                            win_state.window.scale_factor(),
                        );
                        if desired != win_state.vp_size {
                            let (t, v) =
                                create_vp_target(&win_state.device, desired[0], desired[1]);
                            win_state.vp_texture = t;
                            win_state.vp_view = v;
                            win_state.vp_size = desired;
                            if let Some(existing_tid) = self.app.viewport_texture {
                                win_state
                                    .egui_renderer
                                    .update_egui_texture_from_wgpu_texture(
                                        &win_state.device,
                                        &win_state.vp_view,
                                        wgpu::FilterMode::Linear,
                                        existing_tid,
                                    );
                            } else {
                                let tid = win_state.egui_renderer.register_native_texture(
                                    &win_state.device,
                                    &win_state.vp_view,
                                    wgpu::FilterMode::Linear,
                                );
                                self.app.viewport_texture = Some(tid);
                            }
                        }
                    }

                    let gizmo_opt = (!self.app.state.select_tool_active
                        && self.app.state.viewport_show_gizmos)
                        .then_some(gizmo_mode_str(self.app.state.gizmo_mode));
                    let render_start = Instant::now();
                    if let Ok(stats) = win_state.gpu_3d.render_world_to_target(
                        &self.app.session.context.ecs_world,
                        Some(&self.app.session.context.asset_db),
                        &self.app.state.viewport_camera,
                        self.app.state.render_mode,
                        &self.app.session.context.selected_entities,
                        gizmo_opt,
                        &win_state.vp_view,
                        win_state.vp_size[0],
                        win_state.vp_size[1],
                    ) {
                        render_stats = Some(stats);
                    }
                    render_ms = render_start.elapsed().as_secs_f32() * 1000.0;
                }

                let raw_input = win_state.egui_winit.take_egui_input(&win_state.window);
                let mut full_output = win_state.egui_ctx.run_ui(raw_input, |ui| {
                    self.app.render_ui(ui);
                });
                let repaint_delay = full_output
                    .viewport_output
                    .get(&egui::ViewportId::ROOT)
                    .map_or(Duration::MAX, |v| v.repaint_delay);
                win_state.egui_winit.handle_platform_output(
                    &win_state.window,
                    std::mem::take(&mut full_output.platform_output),
                );
                let paint_jobs = win_state.egui_ctx.tessellate(
                    std::mem::take(&mut full_output.shapes),
                    full_output.pixels_per_point,
                );

                for (id, deltas) in &full_output.textures_delta.set {
                    for delta in deltas {
                        win_state.egui_renderer.update_texture(
                            &win_state.device,
                            &win_state.queue,
                            *id,
                            delta,
                        );
                    }
                }

                if let wgpu::CurrentSurfaceTexture::Success(frame)
                | wgpu::CurrentSurfaceTexture::Suboptimal(frame) =
                    win_state.surface.get_current_texture()
                {
                    let view = frame
                        .texture
                        .create_view(&wgpu::TextureViewDescriptor::default());
                    let screen_desc = ScreenDescriptor {
                        size_in_pixels: [
                            win_state.surface_config.width,
                            win_state.surface_config.height,
                        ],
                        pixels_per_point: win_state.window.scale_factor() as f32,
                    };
                    let mut encoder =
                        win_state
                            .device
                            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                                label: Some("aurex_editor_frame"),
                            });
                    win_state.egui_renderer.update_buffers(
                        &win_state.device,
                        &win_state.queue,
                        &mut encoder,
                        &paint_jobs,
                        &screen_desc,
                    );
                    {
                        let rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                            label: Some("aurex_editor_ui_pass"),
                            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                                view: &view,
                                depth_slice: None,
                                resolve_target: None,
                                ops: wgpu::Operations {
                                    load: wgpu::LoadOp::Clear(wgpu::Color {
                                        r: 0.043,
                                        g: 0.055,
                                        b: 0.078,
                                        a: 1.0,
                                    }),
                                    store: wgpu::StoreOp::Store,
                                },
                            })],
                            depth_stencil_attachment: None,
                            timestamp_writes: None,
                            occlusion_query_set: None,
                            multiview_mask: None,
                        });
                        win_state.egui_renderer.render(
                            &mut rpass.forget_lifetime(),
                            &paint_jobs,
                            &screen_desc,
                        );
                    }
                    win_state.queue.submit(std::iter::once(encoder.finish()));
                    win_state.queue.present(frame);
                }

                for id in &full_output.textures_delta.free {
                    win_state.egui_renderer.free_texture(id);
                }
                full_output.textures_delta.clear();

                let frame_ms = frame_start.elapsed().as_secs_f32() * 1000.0;
                self.app
                    .record_frame_timing(frame_ms, render_ms, render_stats.as_ref());

                if self.app.exit_requested {
                    event_loop.exit();
                    return;
                }

                let schedule = compute_frame_schedule(
                    Instant::now(),
                    repaint_delay,
                    self.app.needs_continuous_redraw(),
                    self.app.ipc_server.is_some(),
                    self.app.state.settings.budgets.target_fps,
                );
                self.next_repaint_at = schedule.next_repaint_at;
                event_loop.set_control_flow(schedule.control_flow);
                if schedule.request_immediate_redraw {
                    win_state.window.request_redraw();
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let Some(win_state) = &self.windowed else {
            return;
        };

        let handled_ipc = self.app.poll_ipc_counted();
        let now = Instant::now();
        let mut need_redraw = handled_ipc > 0;

        if let Some(deadline) = self.next_repaint_at
            && now >= deadline
        {
            self.next_repaint_at = None;
            need_redraw = true;
        }

        if need_redraw {
            win_state.window.request_redraw();
            return;
        }

        let wake_at = match (self.next_repaint_at, self.app.ipc_server.is_some()) {
            (Some(repaint_at), true) => {
                let ipc_at = now.checked_add(IDLE_IPC_POLL_INTERVAL).unwrap_or(now);
                Some(repaint_at.min(ipc_at))
            }
            (Some(repaint_at), false) => Some(repaint_at),
            (None, true) => Some(now.checked_add(IDLE_IPC_POLL_INTERVAL).unwrap_or(now)),
            (None, false) => None,
        };
        if let Some(deadline) = wake_at {
            event_loop.set_control_flow(ControlFlow::WaitUntil(deadline));
        } else {
            event_loop.set_control_flow(ControlFlow::Wait);
        }
    }
}

fn create_vp_target(
    device: &wgpu::Device,
    width: u32,
    height: u32,
) -> (wgpu::Texture, wgpu::TextureView) {
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("aurex_viewport_3d_tex"),
        size: wgpu::Extent3d {
            width: width.max(1),
            height: height.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
    (tex, view)
}

fn run() -> EngineResult<()> {
    let args = EditorArgs::parse();

    if args.smoke_test {
        let mut app = AurexEditorApp::new(ProjectManager::default_user_registry(), false);
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            app.render_ui(ui);
        });
        out.textures_delta.clear();
        println!("dorex-editor smoke_test: ok");
        return Ok(());
    }

    if let Some(out_path) = &args.headless_screenshot {
        render_headless_editor_screenshot(&args, out_path)?;
        println!(
            "dorex-editor headless_screenshot saved: {}",
            out_path.display()
        );
        return Ok(());
    }

    let mut app = AurexEditorApp::new(ProjectManager::default_user_registry(), true);
    if let Some(proj) = &args.project {
        app.session.context.open_project_at(proj)?;
        app.state.show_project_manager = false;
    } else if args.demo_scene {
        app.load_demo_showcase();
    }
    if let Some(ws_name) = &args.workspace
        && let Some(ws) = WorkspaceKind::from_cli_name(ws_name)
    {
        app.focus_workspace(ws);
    }

    let event_loop = EventLoop::new().map_err(|e| {
        aurex_core::EngineError::new(aurex_core::ErrorCode::InternalError, e.to_string())
    })?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let mut runner = LiveEditorRunner {
        app,
        windowed: None,
        next_repaint_at: None,
    };
    event_loop.run_app(&mut runner).map_err(|e| {
        aurex_core::EngineError::new(aurex_core::ErrorCode::InternalError, e.to_string())
    })?;
    Ok(())
}

fn main() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env())
        .try_init();
    if let Err(err) = run() {
        eprintln!("dorex-editor error: {err}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn physical_viewport_size_scales_with_hidpi_and_clamps() {
        assert_eq!(compute_physical_viewport_size([960, 540], 1.0), [960, 540]);
        assert_eq!(compute_physical_viewport_size([960, 540], 1.5), [1440, 810]);
        assert_eq!(
            compute_physical_viewport_size([960, 540], 2.0),
            [1920, 1080]
        );
        assert_eq!(compute_physical_viewport_size([10, 10], 1.0), [64, 64]);
        assert_eq!(
            compute_physical_viewport_size([3000, 3000], 2.0),
            [4096, 4096]
        );
        assert_eq!(
            compute_physical_viewport_size([800, 600], f64::NAN),
            [800, 600]
        );
    }

    #[test]
    fn viewport_3d_skipped_when_project_manager_covers_screen() {
        assert!(!should_render_3d_viewport(true));
        assert!(should_render_3d_viewport(false));
    }

    #[test]
    fn frame_schedule_honors_repaint_delay_pie_and_idle_ipc() {
        let now = Instant::now();

        // Immediate egui animation frame
        let immediate = compute_frame_schedule(now, Duration::ZERO, false, true, 60);
        assert!(immediate.request_immediate_redraw);
        assert_eq!(immediate.next_repaint_at, None);

        // Finite egui repaint_delay shorter than IPC interval
        let anim = compute_frame_schedule(now, Duration::from_millis(20), false, true, 60);
        assert!(!anim.request_immediate_redraw);
        assert_eq!(anim.next_repaint_at, Some(now + Duration::from_millis(20)));
        assert_eq!(
            anim.control_flow,
            ControlFlow::WaitUntil(now + Duration::from_millis(20))
        );

        // Continuous PIE / unpaused simulation wakes at target FPS cadence without mouse movement
        let pie = compute_frame_schedule(now, Duration::MAX, true, true, 60);
        assert!(!pie.request_immediate_redraw);
        assert!(pie.next_repaint_at.is_some());
        if let ControlFlow::WaitUntil(wake) = pie.control_flow {
            let delta = wake.saturating_duration_since(now);
            assert!(delta >= Duration::from_millis(15) && delta <= Duration::from_millis(18));
        } else {
            assert!(matches!(pie.control_flow, ControlFlow::WaitUntil(_)));
        }

        // Idle with IPC active wakes gently via WaitUntil without scheduling an unnecessary UI repaint
        let idle_ipc = compute_frame_schedule(now, Duration::MAX, false, true, 60);
        assert!(!idle_ipc.request_immediate_redraw);
        assert_eq!(idle_ipc.next_repaint_at, None);
        assert_eq!(
            idle_ipc.control_flow,
            ControlFlow::WaitUntil(now + IDLE_IPC_POLL_INTERVAL)
        );

        // Idle with IPC disabled parks cleanly in ControlFlow::Wait
        let idle_no_ipc = compute_frame_schedule(now, Duration::MAX, false, false, 60);
        assert!(!idle_no_ipc.request_immediate_redraw);
        assert_eq!(idle_no_ipc.next_repaint_at, None);
        assert_eq!(idle_no_ipc.control_flow, ControlFlow::Wait);
    }

    #[test]
    fn gizmo_mode_str_is_static_and_complete() {
        assert_eq!(gizmo_mode_str(GizmoMode::Move), "Move");
        assert_eq!(gizmo_mode_str(GizmoMode::Rotate), "Rotate");
        assert_eq!(gizmo_mode_str(GizmoMode::Scale), "Scale");
    }
}

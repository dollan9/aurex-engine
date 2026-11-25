#![forbid(unsafe_code)]

//! Aurex Engine Native Desktop Editor (`aurex-editor`).
//! Supports full native winit + wgpu + egui desktop windowing as well as deterministic
//! `--smoke-test` and `--headless-screenshot <out.png>` verification modes.

use aurex_core::EngineResult;
use aurex_editor_ui::{AurexEditorApp, NewGameStep, ProjectManagerSection, WorkspaceKind};
use aurex_project::ProjectManager;
use aurex_rendering::AurexGpuRenderer;
use clap::Parser;
use egui_wgpu::ScreenDescriptor;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tracing_subscriber::EnvFilter;
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId};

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

    // Create 2x supersampled offscreen 3D viewport texture matching the exact dock viewport aspect.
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
    let _stats = gpu_3d.render_world_to_target(
        &app.session.context.ecs_world,
        Some(&app.session.context.asset_db),
        &app.state.viewport_camera,
        app.state.render_mode,
        &app.session.context.selected_entities,
        Some(&format!("{:?}", app.state.gizmo_mode)),
        &vp_view,
        vp_w,
        vp_h,
    )?;
    let vp_id = egui_renderer.register_native_texture(&device, &vp_view, wgpu::FilterMode::Linear);
    app.viewport_texture = Some(vp_id);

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

        let vp_size = [960, 540];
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
                let desired = self.app.viewport_size_px;
                if desired != win_state.vp_size && desired[0] >= 64 && desired[1] >= 64 {
                    let (t, v) = create_vp_target(&win_state.device, desired[0], desired[1]);
                    win_state.vp_texture = t;
                    win_state.vp_view = v;
                    win_state.vp_size = desired;
                    let tid = win_state.egui_renderer.register_native_texture(
                        &win_state.device,
                        &win_state.vp_view,
                        wgpu::FilterMode::Linear,
                    );
                    self.app.viewport_texture = Some(tid);
                }

                let _ = win_state.gpu_3d.render_world_to_target(
                    &self.app.session.context.ecs_world,
                    Some(&self.app.session.context.asset_db),
                    &self.app.state.viewport_camera,
                    self.app.state.render_mode,
                    &self.app.session.context.selected_entities,
                    Some(&format!("{:?}", self.app.state.gizmo_mode)),
                    &win_state.vp_view,
                    win_state.vp_size[0],
                    win_state.vp_size[1],
                );

                let raw_input = win_state.egui_winit.take_egui_input(&win_state.window);
                let mut full_output = win_state.egui_ctx.run_ui(raw_input, |ui| {
                    self.app.render_ui(ui);
                });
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
                if self.app.exit_requested {
                    event_loop.exit();
                }
            }
            _ => {}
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

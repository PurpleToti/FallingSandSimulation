use std::{sync::Arc, time::Duration};

use wgpu::util::DeviceExt;
use wgpu::*;

use winit::{
    application::ApplicationHandler,
    event::{ElementState, MouseButton, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    window::{Window, WindowButtons, WindowId},
};

use std::time::Instant;

struct State {
    window: Arc<Window>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    size: winit::dpi::PhysicalSize<u32>,
    surface: wgpu::Surface<'static>,
    surface_format: wgpu::TextureFormat,

    draw_texture_infos: Option<DrawTextureInfos>,
    blit_screen_infos: Option<BlitScreenInfos>,

    timer_infos: TimerInfos,

    brush: Brush,
}

struct Brush {
    position: [u32; 2],
    to_draw: bool,
    size: f32,
}

struct TimerInfos {
    last_frame_time: Instant,
    frame_count: u32,
    fps_timer: Instant,

    last_fixed_update_time: Instant,
    fixed_update_timer: Instant,
}

struct DrawTextureInfos {
    uniforms: ComputeUniforms,
    texture_1: wgpu::Texture,
    texture_2: wgpu::Texture,

    bind_group_layout: wgpu::BindGroupLayout,
    pipeline: wgpu::ComputePipeline,
}

struct BlitScreenInfos {
    uniform_buffer: Buffer,

    bind_group_layout: wgpu::BindGroupLayout,
    pipeline: wgpu::RenderPipeline,
}

#[repr(C)]
#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
struct ComputeUniforms {
    grid_size: [u32; 2],
    tile_offset: [i32; 2],
}

#[repr(C)]
#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
struct BlitUniforms {
    screen_size: [f32; 2],
}

const INITIAL_SCREEN_SIZE: [f32; 2] = [800.0, 800.0];

const GRID_SIZE: [u32; 2] = [500, 500];

const COMPUTE_SHADER_WORKGROUP_SIZE: [u32; 2] = [8, 8];

const SIMULATION_UPDATE_SPEED: u64 = 1; // millis

const SIMULATION_BLOCK_SIZE: [u32; 2] = [2, 2];

// HELPER FUNCTION
fn pack_color(r: u8, g: u8, b: u8, a: u8) -> u32 {
    (a as u32) << 24 | (b as u32) << 16 | (g as u32) << 8 | r as u32
}

impl State {
    async fn new(window: Arc<Window>) -> State {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions::default())
            .await
            .unwrap();
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor::default())
            .await
            .unwrap();

        let size = window.inner_size();

        let surface = instance.create_surface(window.clone()).unwrap();
        let cap = surface.get_capabilities(&adapter);
        let surface_format = cap.formats[0];

        let mut state = State {
            window,
            device,
            queue,
            size,
            surface,
            surface_format,

            draw_texture_infos: None,
            blit_screen_infos: None,

            timer_infos: TimerInfos {
                last_frame_time: Instant::now(),
                frame_count: 0,
                fps_timer: Instant::now(),

                last_fixed_update_time: Instant::now(),
                fixed_update_timer: Instant::now() - Duration::from_millis(SIMULATION_UPDATE_SPEED),
            },

            brush: Brush {
                position: [0, 0],
                to_draw: false,
                size: 10.0,
            },
        };

        // Configure surface for the first time
        state.configure_surface();

        state.setup_draw_pipeline();
        state.setup_blit_pipeline();

        state
    }

    fn get_window(&self) -> &Window {
        &self.window
    }

    fn configure_surface(&self) {
        let surface_config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: self.surface_format,
            // Request compatibility with the sRGB-format texture view we‘re going to create later.
            view_formats: vec![self.surface_format.add_srgb_suffix()],
            alpha_mode: wgpu::CompositeAlphaMode::Auto,
            width: self.size.width,
            height: self.size.height,
            desired_maximum_frame_latency: 2,
            present_mode: wgpu::PresentMode::AutoVsync,
        };
        self.surface.configure(&self.device, &surface_config);
    }

    fn resize(&mut self, _new_size: winit::dpi::PhysicalSize<u32>) {}

    fn setup_draw_pipeline(&mut self) {
        let shader = self.device.create_shader_module(ShaderModuleDescriptor {
            label: Some("Compute Shader"),
            source: ShaderSource::Wgsl(include_str!("compute.wgsl").into()),
        });

        let uniforms = ComputeUniforms {
            grid_size: [GRID_SIZE[0], GRID_SIZE[1]],
            tile_offset: [0, 0],
        };

        let texture_extent = wgpu::Extent3d {
            width: GRID_SIZE[0],
            height: GRID_SIZE[1],
            depth_or_array_layers: 1,
        };

        let texture_1 = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Custom Texture 1"),
            size: texture_extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R32Uint,
            usage: wgpu::TextureUsages::STORAGE_BINDING
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });

        let texture_2 = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Custom Texture 2"),
            size: texture_extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R32Uint,
            usage: wgpu::TextureUsages::STORAGE_BINDING
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });

        let bind_group_layout =
            self.device
                .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                    entries: &[
                        wgpu::BindGroupLayoutEntry {
                            binding: 0,
                            visibility: wgpu::ShaderStages::COMPUTE,
                            ty: wgpu::BindingType::Buffer {
                                ty: wgpu::BufferBindingType::Uniform,
                                has_dynamic_offset: false,
                                min_binding_size: None,
                            },
                            count: None,
                        },
                        wgpu::BindGroupLayoutEntry {
                            binding: 1,
                            visibility: wgpu::ShaderStages::COMPUTE,
                            ty: wgpu::BindingType::StorageTexture {
                                access: wgpu::StorageTextureAccess::ReadOnly,
                                format: wgpu::TextureFormat::R32Uint,
                                view_dimension: wgpu::TextureViewDimension::D2,
                            },
                            count: None,
                        },
                        wgpu::BindGroupLayoutEntry {
                            binding: 2,
                            visibility: wgpu::ShaderStages::COMPUTE,
                            ty: wgpu::BindingType::StorageTexture {
                                access: wgpu::StorageTextureAccess::WriteOnly,
                                format: wgpu::TextureFormat::R32Uint,
                                view_dimension: wgpu::TextureViewDimension::D2,
                            },
                            count: None,
                        },
                    ],
                    label: None,
                });

        let pipeline_layout = self
            .device
            .create_pipeline_layout(&PipelineLayoutDescriptor {
                label: None,
                bind_group_layouts: &[&bind_group_layout],
                immediate_size: 0,
            });

        let pipeline = self
            .device
            .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("Grid Compute Pipeline"),
                layout: Some(&pipeline_layout),
                module: &shader,
                entry_point: Some("main"),
                compilation_options: Default::default(),
                cache: None,
            });

        let draw_texture_infos = DrawTextureInfos {
            uniforms,
            texture_1,
            texture_2,

            bind_group_layout,
            pipeline,
        };

        self.draw_texture_infos = Some(draw_texture_infos);
    }

    fn setup_blit_pipeline(&mut self) {
        let shader = self.device.create_shader_module(ShaderModuleDescriptor {
            label: Some("Blit Shader"),
            source: ShaderSource::Wgsl(include_str!("blit.wgsl").into()),
        });

        let uniforms = BlitUniforms {
            screen_size: [INITIAL_SCREEN_SIZE[0] as f32, INITIAL_SCREEN_SIZE[1] as f32],
        };

        let uniform_buffer = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("Uniform Draw Buffer"),
                contents: bytemuck::bytes_of(&uniforms),
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            });

        let bind_group_layout =
            self.device
                .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                    entries: &[
                        wgpu::BindGroupLayoutEntry {
                            binding: 0,
                            visibility: wgpu::ShaderStages::FRAGMENT,
                            ty: wgpu::BindingType::Buffer {
                                ty: wgpu::BufferBindingType::Uniform,
                                has_dynamic_offset: false,
                                min_binding_size: None,
                            },
                            count: None,
                        },
                        wgpu::BindGroupLayoutEntry {
                            binding: 1,
                            visibility: wgpu::ShaderStages::FRAGMENT,
                            ty: wgpu::BindingType::Texture {
                                sample_type: wgpu::TextureSampleType::Uint,
                                view_dimension: wgpu::TextureViewDimension::D2,
                                multisampled: false,
                            },
                            count: None,
                        },
                    ],
                    label: None,
                });

        let pipeline_layout = self
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("Blit Pipeline Layout"),
                bind_group_layouts: &[&bind_group_layout],
                immediate_size: 0,
            });

        let pipeline = self
            .device
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("Blit Pipeline"),
                layout: Some(&pipeline_layout), // Created from your bind group layout
                vertex: wgpu::VertexState {
                    module: &shader, // Your WGSL shader
                    entry_point: Some("vs_main"),
                    buffers: &[], // No vertex buffers - we generate positions in shader
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_main"),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: self.surface_format, // Match your swapchain format
                        blend: Some(wgpu::BlendState::REPLACE),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            });

        let blit_screen_infos = BlitScreenInfos {
            uniform_buffer,

            bind_group_layout,
            pipeline,
        };

        self.blit_screen_infos = Some(blit_screen_infos);
    }

    fn show_performance(&mut self) {
        let now = Instant::now();
        self.timer_infos.last_frame_time = now;

        self.timer_infos.frame_count += 1;

        // Print FPS every second
        if now.duration_since(self.timer_infos.fps_timer).as_secs() >= 1 {
            println!("UPS: {}", self.timer_infos.frame_count);
            self.timer_infos.frame_count = 0;
            self.timer_infos.fps_timer = now;
        }
    }

    fn fixed_update(&mut self) {
        self.timer_infos.last_fixed_update_time = Instant::now();

        if self
            .timer_infos
            .last_fixed_update_time
            .duration_since(self.timer_infos.fixed_update_timer)
            .as_millis()
            >= SIMULATION_UPDATE_SPEED as u128
        {
            self.timer_infos.fixed_update_timer = self.timer_infos.last_fixed_update_time;

            self.brush_draw();

            self.run_compute_shader();

            self.show_performance();
        }
    }

    fn to_grid_position(&mut self, x: f32, y: f32) -> (u32, u32) {
        let x = (x / INITIAL_SCREEN_SIZE[0] as f32 * GRID_SIZE[0] as f32).floor() as u32;
        let y = (y / INITIAL_SCREEN_SIZE[1] as f32 * GRID_SIZE[1] as f32).floor() as u32;
        (x, y)
    }

    fn brush_draw(&mut self) {
        if self.brush.to_draw {
            let (x, y) =
                self.to_grid_position(self.brush.position[0] as f32, self.brush.position[1] as f32);
            for i in 0..self.brush.size as i32 {
                for j in 0..self.brush.size as i32 {
                    let (nx, ny) = (
                        x as i32 + i - (self.brush.size / 2.0).floor() as i32,
                        y as i32 + j - (self.brush.size / 2.0).floor() as i32,
                    );
                    if (nx >= 0 && nx < GRID_SIZE[0] as i32)
                        && (ny >= 0 && ny < GRID_SIZE[1] as i32)
                    {
                        self.add_sand(nx as u32, ny as u32);
                    }
                }
            }
        }
    }

    fn add_sand(&mut self, x: u32, y: u32) {
        if x >= GRID_SIZE[0] || y >= GRID_SIZE[1] {
            return;
        }

        if let Some(infos) = &self.draw_texture_infos {
            self.queue.write_texture(
                TexelCopyTextureInfo {
                    texture: &infos.texture_1,
                    mip_level: 0,
                    origin: Origin3d { x, y, z: 0 },
                    aspect: TextureAspect::All,
                },
                bytemuck::cast_slice(&[pack_color(250, 223, 168, 255)]),
                TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(4),
                    rows_per_image: Some(1),
                },
                Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: 1,
                },
            );
        }
    }

    fn run_compute_shader(&mut self) {
        if let Some(mut extra_draw) = self.draw_texture_infos.take() {
            let mut encoder = self.device.create_command_encoder(&Default::default());
            {
                let uniform_buffer =
                    self.device
                        .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                            label: Some("Uniform Compute Buffer"),
                            contents: bytemuck::bytes_of(&extra_draw.uniforms),
                            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                        });

                let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("Compute Bind Group"),
                    layout: &extra_draw.bind_group_layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: uniform_buffer.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::TextureView(
                                &extra_draw
                                    .texture_1
                                    .create_view(&wgpu::TextureViewDescriptor::default()),
                            ),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: wgpu::BindingResource::TextureView(
                                &extra_draw
                                    .texture_2
                                    .create_view(&wgpu::TextureViewDescriptor::default()),
                            ),
                        },
                    ],
                });

                let mut compute_pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some("Grid Compute Pass"),
                    timestamp_writes: None,
                });

                compute_pass.set_bind_group(0, &bind_group, &[]);
                compute_pass.set_pipeline(&extra_draw.pipeline);

                compute_pass.dispatch_workgroups(
                    GRID_SIZE[0].div_ceil(
                        COMPUTE_SHADER_WORKGROUP_SIZE[0].div_ceil(SIMULATION_BLOCK_SIZE[0]),
                    ) + 1,
                    GRID_SIZE[1].div_ceil(
                        COMPUTE_SHADER_WORKGROUP_SIZE[1].div_ceil(SIMULATION_BLOCK_SIZE[1]),
                    ) + 1,
                    1,
                );
            }
            self.queue.submit([encoder.finish()]);

            extra_draw.uniforms.tile_offset[0] = (extra_draw.uniforms.tile_offset[0]
                - (SIMULATION_BLOCK_SIZE[0] / 2) as i32)
                % SIMULATION_BLOCK_SIZE[0] as i32;
            extra_draw.uniforms.tile_offset[1] = (extra_draw.uniforms.tile_offset[1]
                - (SIMULATION_BLOCK_SIZE[1] / 2) as i32)
                % SIMULATION_BLOCK_SIZE[1] as i32;

            (extra_draw.texture_1, extra_draw.texture_2) =
                (extra_draw.texture_2, extra_draw.texture_1);

            self.draw_texture_infos = Some(extra_draw); // PUT IT BACK !!!
        }
    }

    fn render(&mut self) {
        // self.show_render_performance();

        self.fixed_update();

        let surface_texture = self
            .surface
            .get_current_texture()
            .expect("failed to acquire next swapchain texture");
        let surface_view = surface_texture
            .texture
            .create_view(&wgpu::TextureViewDescriptor {
                // Without add_srgb_suffix() the image we will be working with
                // might not be "gamma correct".
                format: Some(self.surface_format.add_srgb_suffix()),
                ..Default::default()
            });

        let mut encoder = self.device.create_command_encoder(&Default::default());

        if let Some(extra_blit) = &self.blit_screen_infos {
            let draw_texture_infos = self.draw_texture_infos.as_ref().unwrap();
            let texture_view = draw_texture_infos
                .texture_1
                .create_view(&wgpu::TextureViewDescriptor::default());

            let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Blit Bind Group"),
                layout: &extra_blit.bind_group_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: extra_blit.uniform_buffer.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&texture_view),
                    },
                ],
            });

            let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Blit Pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &surface_view, // Swapchain
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                ..Default::default()
            });

            render_pass.set_pipeline(&extra_blit.pipeline);
            render_pass.set_bind_group(0, &bind_group, &[]);
            render_pass.draw(0..3, 0..1);
        }

        // Submit the command in the queue to execute
        self.queue.submit([encoder.finish()]);
        self.window.pre_present_notify();
        surface_texture.present();
    }
}

#[derive(Default)]
struct App {
    state: Option<State>,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        // Create window object
        let window = Arc::new(
            event_loop
                .create_window(
                    Window::default_attributes()
                        .with_title("My App")
                        .with_inner_size(winit::dpi::PhysicalSize::new(
                            INITIAL_SCREEN_SIZE[0],
                            INITIAL_SCREEN_SIZE[1],
                        ))
                        .with_resizable(false)
                        .with_enabled_buttons(WindowButtons::CLOSE),
                )
                .unwrap(),
        );

        let state = pollster::block_on(State::new(window.clone()));
        self.state = Some(state);

        window.request_redraw();
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let state = self.state.as_mut().unwrap();
        match event {
            WindowEvent::CloseRequested => {
                println!("The close button was pressed; stopping");
                event_loop.exit();
            }
            WindowEvent::RedrawRequested => {
                state.render();
                // Emits a new redraw requested event.
                state.get_window().request_redraw();
            }
            WindowEvent::Resized(size) => {
                // Reconfigures the size of the surface. We do not re-render
                // here as this event is always followed up by redraw request.
                state.resize(size);
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if button == MouseButton::Left {
                    match state {
                        ElementState::Pressed => {
                            let brush = &mut self.state.as_mut().unwrap().brush;
                            brush.to_draw = true;
                        }
                        ElementState::Released => {
                            let brush = &mut self.state.as_mut().unwrap().brush;
                            brush.to_draw = false;
                        }
                    }
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let state = self.state.as_mut().unwrap();

                // Physical pixels (f64 → u32)
                let x = position.x as u32;
                let y = position.y as u32;

                state.brush.position = [x, y];
            }
            _ => (),
        }
    }
}

fn main() {
    // wgpu uses `log` for all of our logging, so we initialize a logger with the `env_logger` crate.
    //
    // To change the log level, set the `RUST_LOG` environment variable. See the `env_logger`
    // documentation for more information.
    env_logger::init();

    let event_loop = EventLoop::new().unwrap();

    // When the current loop iteration finishes, immediately begin a new
    // iteration regardless of whether or not new events are available to
    // process. Preferred for applications that want to render as fast as
    // possible, like games.
    event_loop.set_control_flow(ControlFlow::Poll);

    // When the current loop iteration finishes, suspend the thread until
    // another event arrives. Helps keeping CPU utilization low if nothing
    // is happening, which is preferred if the application might be idling in
    // the background.
    // event_loop.set_control_flow(ControlFlow::Wait);

    let mut app = App::default();
    event_loop.run_app(&mut app).unwrap();
}

//! 形を選んだ時の、空間の点の描き（wasm の時だけ）。点を [`crate::form`] の立体と輪で描く。[`crate::gpu`] の callback が呼ぶ。
//!
//! - 網目（形ごとの三角の並び）は、初めて使う時に 1 度だけ送る。点は形の番号の順に並んだ instance（[`crate::gpu`] が並べる）で、
//!   形ごとに 1 度の命令で描く。
//! - 形は、どこへ回しても同じ向きを目に見せる（目の右・上・手前を uniform で送り、vertex shader で向ける）。だから、回しても段の
//!   見分けが変わらない。光も目から見て決まった向き（[`crate::form::LIGHT`]）で、凡例の絵と同じ明暗になる。光の向きは uniform の
//!   1 つの値なので、ここだけを替えれば、ほかの光にできる。
//! - 立体の角と縁を滑らかにするには、1 画素に 4 つの標本が要る。eframe の枠は標本が 1 つなので、空間の枠と同じ大きさの自前の絵
//!   （標本 4 つ・深さ付き）に描き、滑らかにまとめた絵を egui の枠に重ねる。絵は、大きさが替わった時だけ作り直し、空間を見せて
//!   いない時と形を外した時に手放す（[`Solid::release`]）。
//! - 描きは 2 度: 窓の内の点を深さ付きで描き、その後に窓の外の点を、深さを比べるだけで書かずに、灰で薄く重ねる（丸の道と同じ決まり。
//!   形は保つ）。奥ほど霞むのも、丸の道と同じ。時の窓が動いても、点は送り直さない。
use eframe::egui_wgpu::{self, wgpu};
use heptascope_core::Matrix;

use crate::form::{self, FORMS, LIGHT, SHADE, Vertex};
use crate::gpu::{Instance, TO_LINEAR, Uniform, fragment};
use crate::light::DEPTH_BITS;

/// 1 画素の標本の数（どの GPU でも使える数）。
const SAMPLES: u32 = 4;

/// 自前の絵の深さの形。
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth24Plus;

/// 形ごとの、点の並びの初めと数。
pub(crate) type Parts = [(u32, u32); FORMS];

/// 毎枚送る値（[`Uniform`] に、形を目に向ける向きと光を足した物）。
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct Look {
    base: Uniform,
    /// 目から見た右・上・手前（世界の向き。長さ 1）。`right` の 4 つ目は、目の距離の所での、画面の 1 点の世界の長さ。
    right: [f32; 4],
    up: [f32; 4],
    back: [f32; 4],
    /// 光の来る向き（右・上・手前）・使わない。
    light: [f32; 4],
    /// 面の明るさの、いちばん暗い所と明るい所・使わない・使わない。
    shade: [f32; 4],
}

impl Look {
    fn new(base: Uniform) -> Self {
        let m: &Matrix = &base.matrix;
        // 芯の行列の行は、初めの 3 つの値で見ると、右・上（どちらも写しの倍が掛かる）・深さ・目の向き。
        let length = |v: [f32; 4]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        let unit = |v: [f32; 4], w: f32| {
            let n = length(v);
            [v[0] / n, v[1] / n, v[2] / n, w]
        };
        let [_, height, _, distance] = base.frame;
        let point = distance * 2.0 / (length(m[1]) * height.max(1.0));
        let [x, y, z] = LIGHT;
        Self {
            base,
            right: unit(m[0], point),
            up: unit(m[1], 0.0),
            back: unit(m[3].map(|x| -x), 0.0),
            light: [x, y, z, 0.0],
            shade: [SHADE[0], SHADE[1], 0.0, 0.0],
        }
    }
}

const SHADER: &str = r#"
struct U {
    m: mat4x4<f32>,
    frame: vec4<f32>,
    edge: vec4<f32>,
    misc: vec4<f32>,
    window: vec4<f32>,
    outside: vec4<f32>,
    haze: vec4<f32>,
    ground: vec4<f32>,
    foot: vec4<f32>,
    right: vec4<f32>,
    up: vec4<f32>,
    back: vec4<f32>,
    light: vec4<f32>,
    shade: vec4<f32>,
};
@group(0) @binding(0) var<uniform> u: U;

struct In {
    // 網目の頂点（右・上・手前。点の半径が 1）・面の法線・面の縁までの長さ。
    @location(0) v: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) inset: f32,
    // 点（instance）。
    @location(3) at: vec3<f32>,
    @location(4) radius: f32,
    @location(5) fill: vec4<f32>,
    @location(6) t: f32,
};

struct Out {
    @builtin(position) pos: vec4<f32>,
    @location(0) inset: f32,
    // 面の色（面の中では同じ）と、濃さ。
    @location(1) @interpolate(flat) fill: vec4<f32>,
    // 霞の深さ（丸の道と同じ。いちばん手前で 0、いちばん奥で 1。窓の外の点は 0）。
    @location(2) @interpolate(flat) depth: f32,
};

fn place(i: In, outside: bool) -> Out {
    var out: Out;
    // 窓の外（窓が在り、[始め, 終わり) の外）の点は、2 度目に描く。この回で描かない点は、三角をつぶして枠の外へ出す。
    if ((u.window.z > 0.5 && (i.t < u.window.x || i.t >= u.window.y)) != outside) {
        out.pos = vec4<f32>(2.0, 2.0, 2.0, 1.0);
        return out;
    }
    // 中心が手前の限りより近い点は、丸と同じく描かない。
    let center = vec4<f32>(i.at, 1.0) * u.m;
    if (center.z < 0.0) {
        out.pos = vec4<f32>(2.0, 2.0, 2.0, 1.0);
        return out;
    }
    let turned = u.right.xyz * i.v.x + u.up.xyz * i.v.y + u.back.xyz * i.v.z;
    out.pos = vec4<f32>(i.at + turned * i.radius * u.right.w, 1.0) * u.m;
    // 寄せきった時に、手前の限りを越えた角が切れて穴が開かないよう、深さを限りに留める（絵の位置は変わらない。立体は裏の面を
    // 描かないので、同じ深さになっても 1 つの点の中で重ならない）。
    out.pos.z = max(out.pos.z, 0.0);
    out.inset = i.inset;
    let lit = mix(u.shade.x, u.shade.y, 0.5 + 0.5 * dot(i.normal, u.light.xyz));
    let fill = select(i.fill.rgb, u.outside.rgb, outside);
    out.fill = vec4<f32>(min(fill * lit, vec3<f32>(1.0)), select(1.0, u.window.w, outside));
    out.depth = select(clamp((center.w - u.haze.x) * u.haze.y, 0.0, 1.0), 0.0, outside);
    return out;
}

@vertex
fn vs_inside(i: In) -> Out {
    return place(i, false);
}

@vertex
fn vs_outside(i: In) -> Out {
    return place(i, true);
}

// 面の色に、面の縁の白い線（1 画素）を混ぜる。`inset` は縁で 0 で、1 画素の替わり（fwidth）で割れば、縁からの画素の数になる。
fn shade(i: Out) -> vec4<f32> {
    let line = clamp(1.0 - i.inset / max(fwidth(i.inset), 1e-6), 0.0, 1.0);
    let fill = mix(i.fill.rgb, u.ground.rgb, i.depth * u.haze.z);
    let edge = mix(vec3<f32>(1.0), u.ground.rgb, i.depth * u.haze.w);
    return vec4<f32>(mix(fill, edge, u.edge.a * line), 1.0) * i.fill.a;
}

@fragment
fn fs_gamma(i: Out) -> @location(0) vec4<f32> {
    return shade(i);
}

@fragment
fn fs_linear(i: Out) -> @location(0) vec4<f32> {
    return to_linear(shade(i));
}
"#;

/// 自前の絵を、egui の枠の同じ所に重ねる（同じ大きさなので、画素ごとに写す）。
const COPY: &str = r#"
@group(0) @binding(0) var image: texture_2d<f32>;

struct Out {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs(@builtin(vertex_index) v: u32) -> Out {
    let c = vec2<f32>(f32(v & 1u) * 2.0 - 1.0, f32(v >> 1u) * 2.0 - 1.0);
    return Out(vec4<f32>(c, 0.0, 1.0), vec2<f32>(0.5 + 0.5 * c.x, 0.5 - 0.5 * c.y));
}

@fragment
fn fs(i: Out) -> @location(0) vec4<f32> {
    let size = vec2<f32>(textureDimensions(image));
    return textureLoad(image, vec2<i32>(clamp(i.uv * size, vec2<f32>(0.0), size - 1.0)), 0);
}
"#;

/// 自前の絵（空間の枠と同じ大きさ）。
struct Target {
    size: [u32; 2],
    /// 標本 4 つの色と深さ。
    color: wgpu::TextureView,
    depth: wgpu::TextureView,
    /// 標本をまとめた絵と、それを読む bind group。
    resolved: wgpu::TextureView,
    bind: wgpu::BindGroup,
}

/// 立体の描きに要る、GPU に置く物。
pub(crate) struct Solid {
    format: wgpu::TextureFormat,
    uniform: wgpu::Buffer,
    bind: wgpu::BindGroup,
    inside: wgpu::RenderPipeline,
    outside: wgpu::RenderPipeline,
    copy: wgpu::RenderPipeline,
    copy_layout: wgpu::BindGroupLayout,
    mesh: wgpu::Buffer,
    /// 形ごとの、網目の頂点の初めと数。
    meshes: Parts,
    target: Option<Target>,
}

const LABEL: Option<&str> = Some("heptascope の立体");

fn texture(
    device: &wgpu::Device,
    [width, height]: [u32; 2],
    samples: u32,
    format: wgpu::TextureFormat,
    usage: wgpu::TextureUsages,
) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: LABEL,
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: samples,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: usage | wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        })
        .create_view(&Default::default())
}

impl Target {
    fn new(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        format: wgpu::TextureFormat,
        size: [u32; 2],
    ) -> Self {
        let none = wgpu::TextureUsages::empty();
        let resolved = texture(
            device,
            size,
            1,
            format,
            wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: LABEL,
            layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&resolved),
            }],
        });
        Self {
            size,
            color: texture(device, size, SAMPLES, format, none),
            depth: texture(device, size, SAMPLES, DEPTH, none),
            resolved,
            bind,
        }
    }
}

impl Solid {
    /// `format` は、egui の枠の色の形（自前の絵も同じ形にする）。
    pub(crate) fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
    ) -> Self {
        let mut vertices: Vec<Vertex> = Vec::new();
        let meshes = std::array::from_fn(|form| {
            let mesh = form::mesh(form);
            let from = vertices.len() as u32;
            vertices.extend_from_slice(&mesh);
            (from, mesh.len() as u32)
        });
        let mesh = device.create_buffer(&wgpu::BufferDescriptor {
            label: LABEL,
            size: size_of_val(vertices.as_slice()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&mesh, 0, bytemuck::cast_slice(&vertices));

        let shader = |code: String| {
            device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: LABEL,
                source: wgpu::ShaderSource::Wgsl(code.into()),
            })
        };
        let solid = shader(format!("{SHADER}{TO_LINEAR}"));
        let copy = shader(COPY.to_owned());
        let group = |visibility, ty| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: LABEL,
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility,
                    ty,
                    count: None,
                }],
            })
        };
        let look_layout = group(
            wgpu::ShaderStages::VERTEX_FRAGMENT,
            wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
        );
        let copy_layout = group(
            wgpu::ShaderStages::FRAGMENT,
            wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
        );
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: LABEL,
            size: size_of::<Look>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: LABEL,
            layout: &look_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });

        let mesh_at = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32];
        let dot_at =
            wgpu::vertex_attr_array![3 => Float32x3, 4 => Float32, 5 => Unorm8x4, 6 => Float32];
        let buffers = [
            Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<Vertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &mesh_at,
            }),
            Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<Instance>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &dot_at,
            }),
        ];
        let targets = [Some(wgpu::ColorTargetState {
            format,
            blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
            write_mask: wgpu::ColorWrites::ALL,
        })];
        let depth = |format, write, compare| wgpu::DepthStencilState {
            format,
            depth_write_enabled: Some(write),
            depth_compare: Some(compare),
            stencil: Default::default(),
            bias: Default::default(),
        };
        let pipeline_layout = |layout: &wgpu::BindGroupLayout| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: LABEL,
                bind_group_layouts: &[Some(layout)],
                immediate_size: 0,
            })
        };
        let solid_layout = pipeline_layout(&look_layout);
        // 立体の pipeline。`vertex` は vertex shader の入口、`write` は深さを書くか。
        let make = |vertex: &str, write: bool| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: LABEL,
                layout: Some(&solid_layout),
                vertex: wgpu::VertexState {
                    module: &solid,
                    entry_point: Some(vertex),
                    buffers: &buffers,
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &solid,
                    entry_point: Some(fragment(format)),
                    targets: &targets,
                    compilation_options: Default::default(),
                }),
                // 立体はへこみが無いので、裏の面を描かなければ、1 つの点の中で重なりは出ない。
                primitive: wgpu::PrimitiveState {
                    cull_mode: Some(wgpu::Face::Back),
                    ..Default::default()
                },
                depth_stencil: Some(depth(DEPTH, write, wgpu::CompareFunction::LessEqual)),
                multisample: wgpu::MultisampleState {
                    count: SAMPLES,
                    ..Default::default()
                },
                multiview_mask: None,
                cache: None,
            })
        };
        let inside = make("vs_inside", true);
        let outside = make("vs_outside", false);
        let copy = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: LABEL,
            layout: Some(&pipeline_layout(&copy_layout)),
            vertex: wgpu::VertexState {
                module: &copy,
                entry_point: Some("vs"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &copy,
                entry_point: Some("fs"),
                targets: &targets,
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            // eframe の枠は深さを持つので、重ねる pipeline も同じ形を名乗る（比べず、書かない）。
            depth_stencil: egui_wgpu::depth_format_from_bits(DEPTH_BITS, 0)
                .map(|format| depth(format, false, wgpu::CompareFunction::Always)),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        Self {
            format,
            uniform,
            bind,
            inside,
            outside,
            copy,
            copy_layout,
            mesh,
            meshes,
            target: None,
        }
    }

    /// 枠と同じ大きさの絵を手放す（次に描く時に作り直す）。
    pub(crate) fn release(&mut self) {
        self.target = None;
    }

    /// 形の順に並んだ点 `instances`（形ごとの初めと数は `parts`）を、`size` 画素の自前の絵に描く。
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        base: Uniform,
        size: [u32; 2],
        instances: &wgpu::Buffer,
        parts: &Parts,
    ) {
        // 枠がつぶれている間は描かない（大きさ 0 の絵は作れない）。
        if size.contains(&0) {
            self.target = None;
            return;
        }
        queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&Look::new(base)));
        self.target.take_if(|target| target.size != size);
        let target = self
            .target
            .get_or_insert_with(|| Target::new(device, &self.copy_layout, self.format, size));
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: LABEL,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &target.color,
                depth_slice: None,
                resolve_target: Some(&target.resolved),
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Discard,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &target.depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_bind_group(0, &self.bind, &[]);
        pass.set_vertex_buffer(0, self.mesh.slice(..));
        // 窓が無ければ、窓の外の点も無い。
        let windowed = base.windowed().then_some(&self.outside);
        for pipeline in std::iter::once(&self.inside).chain(windowed) {
            pass.set_pipeline(pipeline);
            for (&(from, vertices), &(start, count)) in self.meshes.iter().zip(parts) {
                if count > 0 {
                    // WebGL2 は途中の instance から描けないので、並びの読み始めをずらす。
                    let offset = u64::from(start) * size_of::<Instance>() as u64;
                    pass.set_vertex_buffer(1, instances.slice(offset..));
                    pass.draw(from..from + vertices, 0..count);
                }
            }
        }
    }

    /// 自前の絵を、egui の枠に重ねる。
    pub(crate) fn paint(&self, pass: &mut wgpu::RenderPass<'static>) {
        if let Some(target) = &self.target {
            pass.set_pipeline(&self.copy);
            pass.set_bind_group(0, &target.bind, &[]);
            pass.draw(0..4, 0..1);
        }
    }
}

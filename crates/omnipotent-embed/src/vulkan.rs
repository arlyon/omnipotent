//! FP32 Vulkan backend for the pinned EmbeddingGemma 2 text profile.
//! Token gathers use the same mapped BF16 table as the reference encoder. Only
//! the input and final states cross the host boundary during a forward pass.
use crate::{DIMENSIONS, MAX_INPUT_TOKENS};
use anyhow::{Context, Result, ensure};
use embeddinggemma2::{config::TextConfig, ops, weights::Weights};
use std::sync::Arc;
use wgpu::{Buffer, BufferUsages as Usage, ComputePipeline, ShaderStages, util::DeviceExt};

const H: usize = 512;
const LAYERS: usize = 24;
const FF: usize = 2048;
const PLE: usize = H * LAYERS;
pub const MAX_ROWS: usize = 2048;

struct Layer {
    width: usize,
    input: Buffer,
    post: Buffer,
    pre_ff: Buffer,
    post_ff: Buffer,
    q: Buffer,
    k: Buffer,
    v: Buffer,
    o: Buffer,
    q_norm: Buffer,
    k_norm: Buffer,
    gate: Buffer,
    up: Buffer,
    down: Buffer,
    ple_gate: Buffer,
    ple_projection: Buffer,
    ple_norm: Buffer,
    scalar: f32,
    rope: Buffer,
}

pub struct Model {
    device: wgpu::Device,
    queue: wgpu::Queue,
    layout: wgpu::BindGroupLayout,
    linear: ComputePipeline,
    norm: ComputePipeline,
    rotate: ComputePipeline,
    attention: ComputePipeline,
    gate: ComputePipeline,
    weights: Arc<Weights>,
    layers: Vec<Layer>,
    ones: Buffer,
    ple: Buffer,
    ple_norm: Buffer,
    final_norm: Buffer,
    projection: Buffer,
}

fn upload<T: bytemuck::Pod>(device: &wgpu::Device, values: &[T]) -> Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None,
        contents: bytemuck::cast_slice(values),
        usage: Usage::STORAGE,
    })
}

impl Model {
    pub fn load(cfg: &TextConfig, weights: Arc<Weights>) -> Result<Self> {
        ensure!(
            cfg.hidden_size == H
                && cfg.num_hidden_layers == LAYERS
                && cfg.num_attention_heads == 4
                && cfg.hidden_size_per_layer_input == H
                && cfg.intermediate_size == FF
                && cfg.embedding_dim == DIMENSIONS
                && cfg.rms_norm_eps == 1e-6
                && cfg.sliding_window >= MAX_INPUT_TOKENS
                && cfg.layer_types.len() == LAYERS
                && MAX_INPUT_TOKENS <= 384,
            "unsupported Vulkan text configuration"
        );
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::VULKAN,
            ..Default::default()
        });
        let adapter = instance
            .enumerate_adapters(wgpu::Backends::VULKAN)
            .into_iter()
            .find(|a| {
                matches!(
                    a.get_info().device_type,
                    wgpu::DeviceType::IntegratedGpu | wgpu::DeviceType::DiscreteGpu
                )
            })
            .context("no hardware Vulkan adapter; refusing software fallback")?;
        let (device, queue) =
            futures_lite::future::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
                required_features: wgpu::Features::PUSH_CONSTANTS,
                required_limits: wgpu::Limits {
                    max_push_constant_size: 20,
                    ..Default::default()
                },
                ..Default::default()
            }))?;
        device.push_error_scope(wgpu::ErrorFilter::Validation);
        let shader = device.create_shader_module(wgpu::include_wgsl!("vulkan.wgsl"));
        let entries = [0, 1, 2, 3, 4].map(|binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage {
                    read_only: binding != 2,
                },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &entries,
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[wgpu::PushConstantRange {
                stages: ShaderStages::COMPUTE,
                range: 0..20,
            }],
        });
        let pipeline = |name| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(name),
                layout: Some(&pipeline_layout),
                module: &shader,
                entry_point: Some(name),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let [linear, norm, rotate, attention, gate] =
            ["linear", "norm", "rotate", "attention", "gate"].map(pipeline);
        if let Some(err) = futures_lite::future::block_on(device.pop_error_scope()) {
            anyhow::bail!("Vulkan pipeline: {err}");
        }
        let load = |key: &str, shape: &[usize]| -> Result<Buffer> {
            let values = weights.f32_shaped(&format!("language_model.{key}.weight"), shape)?;
            Ok(upload(&device, &values))
        };
        let mut layers = Vec::new();
        for i in 0..LAYERS {
            let (width, kv) = cfg.layer_dims(i);
            ensure!(
                matches!((width, kv), (256, 2) | (512, 1)),
                "unsupported attention profile"
            );
            let layer = |name: &str, shape: &[usize]| load(&format!("layers.{i}.{name}"), shape);
            let inv = ops::rope_inv_freq(cfg.rope_theta(i), width);
            let mut table = Vec::with_capacity(MAX_INPUT_TOKENS * width);
            for pos in 0..MAX_INPUT_TOKENS {
                for freq in &inv {
                    let (s, c) = (pos as f32 * freq).sin_cos();
                    table.extend([c, s]);
                }
            }
            layers.push(Layer {
                width,
                rope: upload(&device, &table),
                input: layer("input_layernorm", &[H])?,
                post: layer("post_attention_layernorm", &[H])?,
                pre_ff: layer("pre_feedforward_layernorm", &[H])?,
                post_ff: layer("post_feedforward_layernorm", &[H])?,
                q: layer("self_attn.q_proj", &[4 * width, H])?,
                k: layer("self_attn.k_proj", &[H, H])?,
                v: layer("self_attn.v_proj", &[H, H])?,
                o: layer("self_attn.o_proj", &[H, 4 * width])?,
                q_norm: layer("self_attn.q_norm", &[width])?,
                k_norm: layer("self_attn.k_norm", &[width])?,
                gate: layer("mlp.gate_proj", &[FF, H])?,
                up: layer("mlp.up_proj", &[FF, H])?,
                down: layer("mlp.down_proj", &[H, FF])?,
                ple_gate: layer("ple_block.per_layer_input_gate", &[H, H])?,
                ple_projection: layer("ple_block.per_layer_projection", &[H, H])?,
                ple_norm: layer("ple_block.post_per_layer_input_norm", &[H])?,
                scalar: weights.scalar(&format!("language_model.layers.{i}.layer_scalar"))?,
            });
        }
        eprintln!(
            "device=vulkan precision=FP32 adapter={}",
            adapter.get_info().name
        );
        Ok(Self {
            layers,
            ones: upload(&device, &[1f32; H]),
            ple: load("ple.per_layer_model_projection", &[PLE, H])?,
            ple_norm: load("ple.per_layer_projection_norm", &[H])?,
            final_norm: load("norm", &[H])?,
            projection: load("embedding_projection", &[DIMENSIONS, H])?,
            device,
            queue,
            layout,
            linear,
            norm,
            rotate,
            attention,
            gate,
            weights,
        })
    }

    pub fn embed_tokens(&self, ids: &[u32], out: &mut [f32]) -> Result<()> {
        for (&id, row) in ids.iter().zip(out.as_chunks_mut::<H>().0.iter_mut()) {
            self.weights
                .row_into("language_model.embed_tokens.weight", id as usize, row)?;
            for x in row {
                *x *= (H as f32).sqrt();
            }
        }
        Ok(())
    }

    pub fn forward(&self, inputs: &[f32], lens: &[usize]) -> Result<Vec<f32>> {
        let rows = inputs.len() / H;
        ensure!(
            rows <= MAX_ROWS,
            "Vulkan supports up to {MAX_ROWS} tokens per batch; lower --batch-tokens"
        );
        let padded = rows.next_multiple_of(64);
        let mut ranges = Vec::with_capacity(rows);
        for &len in lens {
            let start = ranges.len() as u32;
            ranges.extend(std::iter::repeat_n([start, start + len as u32], len));
        }
        let ranges = upload(&self.device, &ranges);
        let alloc = |n: usize, usage| {
            self.device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: (n * 4) as u64,
                usage,
                mapped_at_creation: false,
            })
        };
        let scratch = |width| alloc(padded * width, Usage::STORAGE);
        let hidden = alloc(padded * H, Usage::STORAGE | Usage::COPY_DST);
        self.queue
            .write_buffer(&hidden, 0, bytemuck::cast_slice(inputs));
        let [x, k, v, tmp] = std::array::from_fn(|_| scratch(H));
        let [q, wide, product] = std::array::from_fn(|_| scratch(FF));
        let raw = scratch(PLE);
        let ple = scratch(PLE);
        let projected = alloc(padded * DIMENSIONS, Usage::STORAGE | Usage::COPY_SRC);
        let result = alloc(rows * DIMENSIONS, Usage::COPY_DST | Usage::MAP_READ);
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            let dispatch = |pass: &mut wgpu::ComputePass<'_>,
                            pipeline: &ComputePipeline,
                            buffers: [&Buffer; 4],
                            args: [u32; 5],
                            groups: [usize; 2]| {
                let [a, b, out, value] = buffers;
                let entries = [a, b, out, &ranges, value]
                    .iter()
                    .enumerate()
                    .map(|(i, buf)| wgpu::BindGroupEntry {
                        binding: i as u32,
                        resource: buf.as_entire_binding(),
                    })
                    .collect::<Vec<_>>();
                let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: None,
                    layout: &self.layout,
                    entries: &entries,
                });
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, &group, &[]);
                pass.set_push_constants(0, bytemuck::cast_slice(&args));
                pass.dispatch_workgroups(groups[0] as u32, groups[1] as u32, 1);
            };
            let mm = |pass: &mut wgpu::ComputePass<'_>,
                      a: &Buffer,
                      b: &Buffer,
                      out: &Buffer,
                      width: usize,
                      cols: usize| {
                dispatch(
                    pass,
                    &self.linear,
                    [a, b, out, &self.ones],
                    [rows as u32, width as u32, cols as u32, 0, 0],
                    [cols / 64, padded / 64],
                );
            };
            let norm = |pass: &mut wgpu::ComputePass<'_>,
                        a: &Buffer,
                        b: &Buffer,
                        out: &Buffer,
                        width: usize,
                        heads: usize,
                        mode: u32,
                        scale: f32| {
                dispatch(
                    pass,
                    &self.norm,
                    [a, b, out, &self.ones],
                    [rows as u32, width as u32, 0, mode, scale.to_bits()],
                    [rows * heads, 1],
                );
            };
            mm(&mut pass, &hidden, &self.ple, &raw, H, PLE);
            norm(
                &mut pass,
                &raw,
                &self.ple_norm,
                &ple,
                H,
                LAYERS,
                2,
                (H as f32).sqrt().recip(),
            );
            for (index, l) in self.layers.iter().enumerate() {
                // Bound command duration on integrated GPUs sharing a desktop queue.
                if index % 2 == 0 {
                    drop(pass);
                    self.queue.submit([encoder.finish()]);
                    self.device.poll(wgpu::PollType::wait_indefinitely())?;
                    encoder = self.device.create_command_encoder(&Default::default());
                    pass = encoder.begin_compute_pass(&Default::default());
                }
                let w = l.width;
                let kv = H / w;
                norm(&mut pass, &hidden, &l.input, &x, H, 1, 0, 1.);
                for (matrix, weight, out, heads, rotate) in [
                    (&l.q, &l.q_norm, &q, 4, true),
                    (&l.k, &l.k_norm, &k, kv, true),
                    (&l.v, &self.ones, &v, kv, false),
                ] {
                    mm(&mut pass, &x, matrix, &wide, H, w * heads);
                    norm(&mut pass, &wide, weight, out, w, heads, 0, 1.);
                    if rotate {
                        dispatch(
                            &mut pass,
                            &self.rotate,
                            [&self.ones, &l.rope, out, &self.ones],
                            [rows as u32, w as u32, heads as u32, 0, 0],
                            [rows * heads, 1],
                        );
                    }
                }
                dispatch(
                    &mut pass,
                    &self.attention,
                    [&q, &k, &wide, &v],
                    [rows as u32, w as u32, kv as u32, 0, 0],
                    [rows * 4, 1],
                );
                mm(&mut pass, &wide, &l.o, &tmp, w * 4, H);
                norm(&mut pass, &tmp, &l.post, &hidden, H, 1, 1, 1.);
                norm(&mut pass, &hidden, &l.pre_ff, &x, H, 1, 0, 1.);
                mm(&mut pass, &x, &l.gate, &wide, H, FF);
                mm(&mut pass, &x, &l.up, &q, H, FF);
                dispatch(
                    &mut pass,
                    &self.gate,
                    [&wide, &q, &product, &self.ones],
                    [rows as u32, FF as u32, FF as u32, 0, 0],
                    [rows * FF / 128, 1],
                );
                mm(&mut pass, &product, &l.down, &tmp, FF, H);
                norm(&mut pass, &tmp, &l.post_ff, &hidden, H, 1, 1, 1.);
                mm(&mut pass, &hidden, &l.ple_gate, &x, H, H);
                dispatch(
                    &mut pass,
                    &self.gate,
                    [&x, &ple, &tmp, &self.ones],
                    [rows as u32, H as u32, PLE as u32, (index * H) as u32, 0],
                    [rows * H / 128, 1],
                );
                mm(&mut pass, &tmp, &l.ple_projection, &x, H, H);
                norm(&mut pass, &x, &l.ple_norm, &hidden, H, 1, 1, l.scalar);
            }
            norm(&mut pass, &hidden, &self.final_norm, &x, H, 1, 0, 1.);
            mm(&mut pass, &x, &self.projection, &projected, H, DIMENSIONS);
        }
        encoder.copy_buffer_to_buffer(&projected, 0, &result, 0, result.size());
        self.queue.submit([encoder.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        result
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |ready| {
                let _ = tx.send(ready);
            });
        self.device.poll(wgpu::PollType::wait_indefinitely())?;
        rx.recv()??;
        let view = result.slice(..).get_mapped_range();
        Ok(bytemuck::cast_slice(&view).to_vec())
    }
}

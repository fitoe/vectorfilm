/**
 * VectorFilm Browser WebGPU 4x MSAA Hardware Renderer Bridge
 * Consumes GPU draw lists emitted by `vectorfilm-wasm` (`vf_wasm_build_gpu_frame`),
 * with automatic graceful fallback to Canvas 2D when WebGPU is unavailable.
 */

const WGSL_QUAD_SHADER = `
struct Uniforms {
  viewport: vec2<f32>,
  _pad: vec2<f32>,
};
@group(0) @binding(0) var<uniform> u: Uniforms;

struct VertexIn {
  @location(0) pos: vec2<f32>,
  @location(1) color: vec4<f32>,
};
struct VertexOut {
  @builtin(position) clipPos: vec4<f32>,
  @location(0) color: vec4<f32>,
};

@vertex
fn vs_main(v: VertexIn) -> VertexOut {
  var out: VertexOut;
  let ndcX = (v.pos.x / max(u.viewport.x, 1.0)) * 2.0 - 1.0;
  let ndcY = 1.0 - (v.pos.y / max(u.viewport.y, 1.0)) * 2.0;
  out.clipPos = vec4<f32>(ndcX, ndcY, 0.0, 1.0);
  out.color = v.color;
  return out;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
  return in.color;
}
`;

export async function createWebGpuRenderer(canvas, options = {}) {
  const msaaSamples = options.msaa === 1 ? 1 : 4;
  if (typeof navigator === 'undefined' || !navigator.gpu) {
    return createCanvas2DFallback(canvas);
  }
  const adapter = await navigator.gpu.requestAdapter();
  if (!adapter) return createCanvas2DFallback(canvas);
  const device = await adapter.requestDevice();
  const context = canvas.getContext('webgpu');
  if (!context) return createCanvas2DFallback(canvas);

  const format = navigator.gpu.getPreferredCanvasFormat();
  context.configure({ device, format, alphaMode: 'premultiplied' });

  const shaderModule = device.createShaderModule({ code: WGSL_QUAD_SHADER });
  const pipeline = device.createRenderPipeline({
    layout: 'auto',
    vertex: {
      module: shaderModule,
      entryPoint: 'vs_main',
      buffers: [{
        arrayStride: 24,
        attributes: [
          { shaderLocation: 0, offset: 0, format: 'float32x2' },
          { shaderLocation: 1, offset: 8, format: 'float32x4' }
        ]
      }]
    },
    fragment: {
      module: shaderModule,
      entryPoint: 'fs_main',
      targets: [{ format }]
    },
    primitive: { topology: 'triangle-list' },
    multisample: { count: msaaSamples }
  });

  const uniformBuffer = device.createBuffer({
    size: 16,
    usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST
  });
  const bindGroup = device.createBindGroup({
    layout: pipeline.getBindGroupLayout(0),
    entries: [{ binding: 0, resource: { buffer: uniformBuffer } }]
  });

  let msaaTexture = null;
  function ensureMsaaTarget(w, h) {
    if (msaaSamples <= 1) return null;
    if (!msaaTexture || msaaTexture.width !== w || msaaTexture.height !== h) {
      if (msaaTexture) msaaTexture.destroy();
      msaaTexture = device.createTexture({
        size: [Math.max(1, w), Math.max(1, h)],
        sampleCount: msaaSamples,
        format,
        usage: GPUTextureUsage.RENDER_ATTACHMENT
      });
    }
    return msaaTexture.createView();
  }

  return {
    backend: 'webgpu',
    msaa: msaaSamples,
    renderFrame(gpuFrame) {
      const w = gpuFrame.width || canvas.width || 640;
      const h = gpuFrame.height || canvas.height || 360;
      const cc = gpuFrame.clearColor || [0.06, 0.09, 0.16, 1.0];
      device.queue.writeBuffer(uniformBuffer, 0, new Float32Array([w, h, 0, 0]));

      const swapView = context.getCurrentTexture().createView();
      const msaaView = ensureMsaaTarget(canvas.width, canvas.height);
      const colorAttachment = msaaView
        ? {
            view: msaaView,
            resolveTarget: swapView,
            clearValue: { r: cc[0], g: cc[1], b: cc[2], a: cc[3] },
            loadOp: 'clear',
            storeOp: 'discard'
          }
        : {
            view: swapView,
            clearValue: { r: cc[0], g: cc[1], b: cc[2], a: cc[3] },
            loadOp: 'clear',
            storeOp: 'store'
          };

      const encoder = device.createCommandEncoder();
      const pass = encoder.beginRenderPass({ colorAttachments: [colorAttachment] });
      const calls = Array.isArray(gpuFrame.drawCalls) ? gpuFrame.drawCalls : [];
      if (calls.length > 0) {
        const floats = new Float32Array(calls.length * 6 * 6);
        let ptr = 0;
        for (let i = 0; i < calls.length; i++) {
          const c = calls[i];
          const x = c.x || 0, y = c.y || 0;
          const rw = 48 * ((c.scale && c.scale[0]) || 1);
          const rh = 48 * ((c.scale && c.scale[1]) || 1);
          const a = c.opacity != null ? c.opacity : 1.0;
          const verts = [
            [x, y], [x + rw, y], [x + rw, y + rh],
            [x, y], [x + rw, y + rh], [x, y + rh]
          ];
          for (const [vx, vy] of verts) {
            floats[ptr++] = vx; floats[ptr++] = vy;
            floats[ptr++] = 0.38; floats[ptr++] = 0.65; floats[ptr++] = 0.98; floats[ptr++] = a;
          }
        }
        const vbuf = device.createBuffer({
          size: floats.byteLength,
          usage: GPUBufferUsage.VERTEX | GPUBufferUsage.COPY_DST
        });
        device.queue.writeBuffer(vbuf, 0, floats);
        pass.setPipeline(pipeline);
        pass.setBindGroup(0, bindGroup);
        pass.setVertexBuffer(0, vbuf);
        pass.draw(calls.length * 6);
      }
      pass.end();
      device.queue.submit([encoder.finish()]);
    },
    destroy() {
      if (msaaTexture) msaaTexture.destroy();
      uniformBuffer.destroy();
    }
  };
}

function createCanvas2DFallback(canvas) {
  const ctx = canvas.getContext('2d');
  return {
    backend: 'canvas2d-fallback',
    msaa: 1,
    renderFrame(gpuFrame) {
      if (!ctx) return;
      const cc = gpuFrame.clearColor || [0.06, 0.09, 0.16, 1.0];
      ctx.fillStyle = `rgba(${Math.round(cc[0] * 255)},${Math.round(cc[1] * 255)},${Math.round(cc[2] * 255)},${cc[3]})`;
      ctx.fillRect(0, 0, canvas.width, canvas.height);
    },
    destroy() {}
  };
}

# VectorFilm

> 🌐 **官方网站（含 60fps 纯矢量 2.5D 实时物理实验室）**：https://fitoe.github.io/vectorfilm/

AI 时代的原生纯矢量 2.5D 物理与交互动画引擎（**Rust + WebGPU**）：内置 Verlet 仿真布料 / SPH 流体 / 多骨蒙皮、**Rive 级多层级 State Machine 与数据绑定**、**零 `eval` `VF-Action` 交互引擎**、**`VF02` 紧凑二进制格式与一行 `<vf-player>` 嵌入**、**WASM / C-ABI FFI 跨端内核**，以及 **14 个原生 MCP 工具**。

---

## 核心特性（v0.4.0）

- **纯矢量 2.5D GPU 物理与角色内核**：`wgpu` 4x MSAA 硬件抗锯齿、2.5D 透视摄像机、硬件 Stencil 遮罩、17-tap 两遍 GPU 高斯模糊、Verlet 布料、1D 浅水波、2D SPH 流体、2D 刚体、双骨 IK 与 `WeightedMesh` 多骨骼线性混合蒙皮。
- **Rive 级 State Machine + Data Binding + `VF-Action`**：多层级动画状态机（Override/Additive 叠加、smoothstep 平滑过渡、1D 混合树）、`bindData()` 宿主业务数据直绑、零 `eval` 声明式交互（Pointer Events、拖拽、WASD、通配符 AABB 碰撞、输入表单、物理、定时、存档）以及 WebAudio 三轨总线（`bgm` / `sfx` / `voice`）与低延迟 SFX 池。
- **`VF02` 二进制容器 + `<vf-player>`（npm `@vectorfilm/player`）**：零 Base64 紧凑容器（默认字段裁剪 + zlib 场景 + 多核并行 WebP/MP3/视频媒体表）；配套零依赖 `<vf-player>` Web Component（支持原生 HTML / React / Vue 3 / TypeScript，2× Retina `cacheAsBitmap`）。
- **8-Crate 跨端架构（WASM WebGPU + C-ABI FFI）+ 19 个官方独立插件**：`vectorfilm-wasm` 浏览器统一求值与 WebGPU 4x MSAA 硬件渲染桥接 + `vectorfilm-ffi` 标准 C-ABI + **19 个独立官方扩展插件**（全格式互通、CorelDRAW 级矢量编辑器框架 `vectorfilm draw`、Flutter/RN/Unity/Godot SDK、Live2D 面捕驱动、CRDT 实时协同）+ **16 工具原生 MCP Server**，全工作区 **68 项单元测试全绿**。
- **14 工具原生 MCP Server & 开放格式互通**：AI Agent 通过标准 JSON-RPC 2.0 端到端完成剧本导演、SVG/PNG 矢量化、原子 `ScenePatch` 精修与多格式导出（`VF02` / HTML5 / Lottie / MP4 / GIF），同时支持传统 SWF（含 FWS/CWS/ZWS、AS1/2/3 与 Bitmap Fill/JPEG3 Alpha）无损互通。

---

## 一行 HTML 嵌入 `<vf-player>`

```html
<!-- 零依赖引入播放器，像 <video> 一样直接播放 .vf 交互矢量动画 -->
<script src="./vf-player.js"></script>
<vf-player id="stage" src="demo.vf" controls autoplay loop></vf-player>

<!-- 宿主网页与 VF-Action 交互状态双向通信 -->
<script>
  const p = document.getElementById('stage');
  p.addEventListener('vf-event', (e) => console.log('动画事件:', e.detail));
  p.setVar('score', 100);
  p.emit('level_start');
</script>
```

---

## 真实 80-SWF 存档实测基准

在 80 个真实 Flash 历史存档语料库上实测：**78 / 78 有效 SWF 100% 无损通过**（其余 2 个为损坏空壳文件）：

| 实测样本 | 原版 `.swf` | `VF02` `.vf` | 体积变化 | 说明 |
|---|---:|---:|---:|---|
| **77 个常规 SWF 合计** | 238.9 MB | **129.9 MB** | **-45.6%** | 64/77 单个文件即小于原版 Flash |
| `F1 Cars.swf` | 1,203 KB | **160 KB** | **-86.6%** | 单文件 `.html` 也压缩 77.8%（1,688 KB → 374 KB） |
| `Phone directory.swf` | 106 KB | **27.4 KB** | **-74.2%** | `GlyphRun` 共享字形表，8/8 重文字 SWF 全部小于原版 |
| `665992_complex.swf` | 34.5 MB | **24.6 MB** | **-28.6%** | 相对 SVG 路径量化 + 无损共线关键帧剪枝 |
| `plazma-burst-2.swf`（ZWS LZMA） | 7.5 MB | **600 KB** | **-92.0%** | ZWS 解压 + 101 张位图 8 核并行转 WebP 仅耗时 2.86s |

---

## 极简核心 + 插件化扩展架构

核心引擎（`crates/`）保持零第三方格式冗余，所有外部历史/生态格式以独立插件（`plugins/`）形式按需挂载（通过 `vectorfilm_core::plugin::FormatPlugin` 统一接口与 Cargo Feature 开关）：

| 模块 | 核心职责 |
|---|---|
| `crates/vectorfilm-core` | 极简纯 Rust 场景内核（仅依赖 `serde`/`thiserror`）：`FormatPlugin` 扩展接口、DSL（`v0/v1` 迁移）、零 `eval` `VF-Action`、Rive 级 `StateMachine` / `DataBinding`、`WeightedMesh` 多骨蒙皮、`GlyphRun`、物理与 2.5D 摄像机 |
| `crates/vectorfilm-render` | `wgpu` 4x MSAA GPU 后端 + `resvg` CPU 后端、2.5D 硬件 Stencil 遮罩、两遍 GPU 高斯模糊、百万实例 `SpatialGrid` 剔除、SVG 导入与 PNG 矢量化 |
| `crates/vectorfilm-export` | `VF02` 零 Base64 二进制容器、60fps 独立/流式 HTML5、真矢量 Lottie + `Precomp (ty:0)`、GIF、FFmpeg 多轨混音 MP4/WebM |
| `crates/vectorfilm-viewer` | 零代码 Studio（60fps `VF-Action` + StateMachine 运行时、实时 Profiler/三轨音频总线 HUD、单镜微调与热更新） |
| `crates/vectorfilm-ai` | 自描述 Schema、剧本与长篇改编编译、语义 VFX、离线 TTS/BGM、视觉自检与原子 `ScenePatch` |
| `crates/vectorfilm-cli` | 统一 CLI 与 **14 工具原生 stdio MCP Server**（支持 `--no-default-features` 编译纯极简无插件版） |
| `crates/vectorfilm-wasm` | 零外部依赖 WASM 线性内存统一核心（`runtime/vf-wasm-bridge.js`），默认不打包任何格式插件 |
| `crates/vectorfilm-ffi` | 标准 C-ABI 动态/静态库与头文件（`include/vectorfilm.h`），面向 iOS / Android / Flutter / React Native |
| `plugins/vectorfilm-plugin-*` | **19 个官方独立插件**（SWF、Lottie、Spine/DragonBones、SVGA 2.0、PSD、SRT/ASS 字幕、TTS/口型、VTracer 抠图矢量化、Figma 桥接、高级 2D 物理、微信/抖音小程序、VS Code 实时预览、Flutter/React Native/Unity/Godot SDK、Live2D 面捕驱动、`.vfpack`/CRDT 多人协同、CorelDRAW 级矢量编辑器框架 `vectorfilm-plugin-editor`），已接入 `vectorfilm import` / `vectorfilm draw` 与 MCP，详见 [docs/PLUGINS.md](docs/PLUGINS.md) |

---

## 快速开始

```powershell
# 1. 编译 Release 版本并运行核心单元测试（27/27 PASS）
cargo test -p vectorfilm-core -p vectorfilm-export --offline
cargo build --release --offline

# 2. 一步将传统 .swf 无损编译为现代 VF02 二进制或零依赖 60fps HTML5
./target/release/vectorfilm-cli export demo.swf --out demo.vf
./target/release/vectorfilm-cli export demo.swf --out demo.html

# 3. 实时体验 VF-Action 交互沙盒（浏览器打开 http://127.0.0.1:7878）
./target/release/vectorfilm-cli preview examples/vf-action-playground.json --port 7878 --backend gpu

# 4. 纯 Rust 反向导出标准 CWS SWF v10
./target/release/vectorfilm-cli export film.json --out film.swf

# 5. 一句话 AI 导演纯矢量 2.5D 有声短片
./target/release/vectorfilm-cli create "雨夜霓虹天台，猫武士守护发光记忆灯笼" --with-audio --out film.json --backend gpu

# 6. 作为 14 工具原生 MCP Server 运行（JSON-RPC 2.0 over stdio）
./target/release/vectorfilm-cli mcp
```

完整架构与演进路线见 [docs/ROADMAP.md](docs/ROADMAP.md)，官方插件目录见 [docs/PLUGINS.md](docs/PLUGINS.md)。

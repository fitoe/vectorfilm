# VectorFilm

> 🌐 **官方网站（含 60fps 纯矢量 2.5D 实时物理实验室）**：https://fitoe.github.io/vectorfilm/

AI 时代的原生纯矢量 2.5D 物理与交互动画引擎（**Rust + WebGPU**），现代 Adobe Flash 继任者：支持**双向无损 SWF 编译**、**`VF02` 零 Base64 二进制容器（比原版 SWF 总体积小 45.6%）**、一行 `<vf-player>` 网页直出、**原生零 `eval` `VF-Action` 交互引擎**、Verlet 布料 / SPH 流体 / 骨骼 IK / GPU 硬件遮罩，以及 **14 个原生 MCP 工具**。

---

## 核心特性（v0.3.0）

- **双向无损 SWF 编译（FWS / CWS / ZWS）**：纯 Rust 完整解析 `DefineShape 1–4`（双填充拼合相对路径量化）、`DefineMorphShape`、`DefineSprite`、`PlaceObject 2/3`（2D Skew / CXFORM / 混合模式 / `clip_depth` 遮罩 / DropShadow·Blur·Glow 滤镜）、`DefineButton2`、`DefineEditText`、`DefineFont 1–3 + GlyphRun` 紧凑共享字形、ADPCM/MP3 音频与内嵌 FLV/VP6 视频，并支持纯 Rust 反向导出标准 `CWS` SWF v10。
- **`VF02` 零 Base64 二进制格式 + `<vf-player>`**：默认字段裁剪 + zlib 压缩场景 + 多核并行转码的裸二进制 WebP / MP3 / MP4·WebM 媒体表；配套零依赖 `<vf-player>` HTML5 Web Component（浏览器原生 `DecompressionStream` + 零拷贝 `Blob` URL + 2× Retina `cacheAsBitmap` 离屏加速）。
- **原生零 `eval` `VF-Action` 交互引擎**：以声明式安全表达式原生实现 Pointer Events（鼠标/触屏/触控笔）、边界拖拽、WASD 键盘、通配符 AABB 碰撞（`$self` / `$other`）、动态 `spawn/destroy`、`tween_prop` 补间、`every/after` 定时器、`save_var/load_var` 本地存档、速度/重力物理及宿主网页双向事件桥。
- **GPU 4x MSAA 2.5D 矢量与物理内核**：`wgpu` 硬件抗锯齿、`Depth24PlusStencil8` 任意 Bézier 遮罩、17-tap 两遍 GPU 高斯模糊、百万实例 `SpatialGrid` 空间剔除、Verlet 仿真布料、1D 浅水波、2D SPH 流体、2D 刚体与双骨解析 IK。
- **14 工具原生 MCP Server**：让 AI Agent 通过标准 JSON-RPC 2.0 直接完成剧本分镜编译、长篇改编、SWF 无损导入（`vectorfilm_import_swf`）、`VF-Action` 交互编排、SVG/PNG 矢量化、原子 `ScenePatch` 精修以及一键导出 `VF02`/HTML5/SWF/Lottie/MP4（`vectorfilm_export`）。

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

## 6-Crate Workspace 架构

| Crate | 核心职责 |
|---|---|
| `crates/vectorfilm-core` | 强类型场景 DSL、SWF 无损导入（`swf_import.rs`）、零 `eval` `VF-Action` 交互（`interactive.rs`）、`GlyphRun` 紧凑字形、SVG `d` / `EvenOdd` 孔洞、Shape Hints、MovieClip 嵌套时间轴、2D FK/IK、Verlet/水波/SPH/刚体、2.5D 摄像机与流式运行时 |
| `crates/vectorfilm-render` | `wgpu` 4x MSAA GPU 后端 + `resvg` CPU 后端、2.5D 硬件 Stencil 遮罩、17-tap 两遍 GPU 高斯模糊、硬件混合模式、百万实例 `SpatialGrid` 剔除、GPU LRU、SVG 导入（`svg_import`）与原生 PNG 矢量化（`trace_image`） |
| `crates/vectorfilm-export` | `VF02` 零 Base64 二进制容器（`vf_container.rs`）、纯 Rust `CWS` SWF v10 导出（`swf_export.rs`）、60fps 独立/流式 HTML5、真矢量 Lottie + `Precomp (ty:0)`、GIF、FFmpeg 多轨混音 MP4/WebM |
| `crates/vectorfilm-viewer` | 零代码只读 Studio（60fps `VF-Action` 运行时、热更新、音画同步、骨骼调试视图与一键多格式导出） |
| `crates/vectorfilm-ai` | 自描述 Schema、剧本与长篇改编编译、语义 VFX 自动绑定、多角色离线 TTS 配音与纯 Rust BGM/SFX、视觉自检与原子 `ScenePatch` |
| `crates/vectorfilm-cli` | 统一 CLI（一步 SWF 多核并行转码、批处理导出、Studio 预览）与 **14 工具原生 stdio MCP Server** |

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

完整架构与演进路线见 [docs/ROADMAP.md](docs/ROADMAP.md)。

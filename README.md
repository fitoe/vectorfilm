# VectorFilm

> 🌐 **官方网站（含 60fps 纯矢量 2.5D 实时交互演示）**：https://fitoe.github.io/vectorfilm/

AI 时代的原生纯矢量 2.5D 动画引擎（Rust + WebGPU），目标是成为现代 Adobe Flash 替代品，让 AI 通过剧本、分镜与 MCP 直接生成可编辑、可复用、无限清晰的纯矢量动画电影。

## 项目目标

VectorFilm 不是一次性生成视频的工具，而是一套 AI 生成结构化矢量动画、用户可以继续编辑和制作电影的生产系统。

核心目标：

- 提供类似 Flash/Animate 的矢量动画和时间轴工作流
- 让 AI 生成角色、场景、道具、动作、镜头和分镜
- 保持生成结果矢量化、可编辑、可复用、可重新组合
- 支持骨骼、补间、变形、口型同步、摄像机和多镜头合成
- 使用 Rust 和 GPU 实现高性能实时预览与视频渲染
- 支持网页平台、协作创作、批量渲染和多格式导出

## 目标工作流

```text
自然语言 / 故事
        ↓
AI 分镜与镜头规划
        ↓
角色、场景、道具生成
        ↓
SVG / 参数化矢量资产
        ↓
骨骼绑定、动作生成、口型同步
        ↓
时间轴与镜头合成
        ↓
Rust GPU 实时渲染
        ↓
MP4 / WebM / GIF / Lottie / SVG
```

## 技术原则

- Rust-first。新增核心能力优先使用 Rust
- AI 输出结构化动画数据和工程资产，而不是只输出不可编辑的视频
- 工程文件与导出格式分离
- 渲染内核、动画数据、编辑器和 AI 编排层保持清晰边界
- 优先复用成熟的开源组件，再补齐平台特有能力

## 初步技术方向

### 核心引擎

- Rust
- `wgpu`
- `lyon`
- `kurbo`
- `usvg` / `resvg`
- `glam`
- `serde`
- `rayon`
- FFmpeg 或 `ffmpeg-next`

### 动画能力

- 关键帧和补间
- 骨骼、IK、Skinning
- 路径变形和网格变形
- 状态机和程序化动作
- 口型同步
- 摄像机和多镜头合成
- 蒙版、透明度、混合模式和音频时间轴

### 工程格式

建议使用独立的项目格式，不把 SVG 直接作为完整工程文件：

```text
project.json
assets/
  characters/
  backgrounds/
  props/
shots/
  shot-001.json
  shot-002.json
```

工程数据可以使用 JSON 或 MessagePack，按需导出为 SVG、Lottie、WebM、MP4、PNG 序列和 WebAssembly 播放包。

## AI 动画 DSL 方向

AI 应生成可验证、可修改的动画描述，例如：

```json
{
  "shot": "close_up",
  "duration": 4.0,
  "characters": [
    {
      "id": "fox",
      "action": "talk",
      "emotion": "surprised"
    }
  ],
  "camera": {
    "move": "slow_push_in"
  }
}
```

后续需要定义版本化的场景、角色、动作、镜头和时间轴 schema，并提供校验、迁移和回放能力。

## GitHub 候选项目

这些项目用于研究、复用或对比，暂不代表已经确定依赖：

- [Rash](https://github.com/ruvnet/Rash) - Rust、SVG、WebAssembly 方向，目标接近 Flash 式矢量互动运行时
- [Osatura](https://github.com/chiuta/osatura) - Rust 2D 矢量绑定与动画，包含骨骼、IK、变形器、状态机和浏览器 Studio
- [Rigby2D](https://github.com/jaisurya-dev-art/rigby2d) - 开源 2D 骨骼动画编辑器，包含自动绑定、IK、物理、口型同步、视频渲染和 MCP 方向
- [tlottie](https://github.com/erfanmola/tlottie) - Rust/WASM Lottie 渲染器，适合研究 Web 实时播放
- [inlottie](https://github.com/mhfan/inlottie) - Rust Lottie 解析、渲染和查看器
- [rusvid](https://github.com/LetsMelon/rusvid) - Rust 编写的 After Effects 类合成和视频渲染方向项目
- [ux-animate](https://github.com/angular-rust/ux-animate) - Rust 补间、弹簧物理和动画计算库

现阶段没有发现一个成熟的 Rust 开源项目能够直接覆盖“Flash 式编辑器 + AI 矢量电影制作 + 平台化协作 + 视频导出”的完整目标。VectorFilm 需要组合底层能力，并建立自己的工程格式、AI DSL 和编辑器体验。

## 推荐的第一阶段

1. 定义最小工程格式和动画数据模型
2. 实现 Rust 矢量场景和关键帧播放内核
3. 实现 SVG 资产导入与基础导出
4. 实现一个命令行或最小 Web 预览器
5. 加入 AI 生成结构化场景和镜头的接口
6. 再扩展骨骼、口型、编辑器、音频和视频导出

## 当前实现状态（v0.2.0）

仓库已演进为完整的 **6-Crate 纯 Rust 2.5D 纯矢量物理与动画引擎**（**34 项单元测试全绿，零警告**），覆盖 **自描述 DSL -> 2.5D 物理/骨骼/MovieClip 求值 -> GPU 4x MSAA 渲染 -> 实时热更新 Studio -> 流式分片 HTML5 / Lottie Precomp / GIF / 多轨 MP4 导出 -> 11 工具原生 MCP Server** 完整链路：

### Workspace 结构

| Crate | 职责 |
|---|---|
| `crates/vectorfilm-core` | `vectorfilm.scene/v0` 强类型 DSL、SVG `d` 与 `EvenOdd` 孔洞、Shape Hints 防扭曲形变、Flash `MovieClip` 嵌套时间轴、2D FK/IK、Verlet 布料/水波/SPH/刚体/羽化体积光、2.5D 摄像机（`z/yaw/pitch/roll`）、程序化表演与音频对口型、HLS 风格 `StreamManifest` 滑动窗口流式运行时 |
| `crates/vectorfilm-render` | `wgpu` 4x MSAA GPU 后端 + `resvg` CPU 后端、2.5D 硬件 Stencil 遮罩、17-tap 两遍 GPU 高斯模糊、硬件混合模式、百万实例 `SpatialGrid` 剔除、GPU LRU 显存回收、外部 SVG 导入（`svg_import`）与原生 PNG 矢量化（`trace_image`） |
| `crates/vectorfilm-export` | 60fps 独立纯矢量 HTML5（现代 SWF）、HLS 风格流式分片 HTML5 播放器（`export_streaming_web_bundle`）、真矢量 Lottie + `Precomp (ty:0)`、GIF、多轨混音 FFmpeg MP4/WebM |
| `crates/vectorfilm-viewer` | 极简零代码只读 Studio（项目切换、素材灯箱、热更新、音画同步、骨骼调试视图与一键导出） |
| `crates/vectorfilm-ai` | 自描述引擎 Schema、动态分镜规划与 11 层关节人偶、语义 VFX 自动绑定、多角色配音与纯 Rust Foley SFX、视觉自检与 `ScenePatch` 原子补丁 |
| `crates/vectorfilm-cli` | 统一 CLI 与 11 工具 stdio MCP Server（`create` / `story` / `pack-stream` / `import-svg` / `trace-image` / `preview` / `render` / `export` / `validate` / `patch` / `mcp`） |

### 快速开始

```powershell
# 运行全工作区 34 项单元测试
cargo test --workspace --offline

# 一句话生成动态分镜纯矢量 2.5D 有声短片 + GPU 关键帧拼图
cargo run --offline -p vectorfilm-cli -- create "雨夜霓虹天台，猫武士守护发光记忆灯笼" --with-audio --out film.json --contact-sheet sheet.png --backend gpu

# 启动 GPU 4x MSAA 实时 Studio 预览（浏览器打开 http://127.0.0.1:7878）
cargo run --offline -p vectorfilm-cli -- preview film.json --port 7878 --backend gpu

# 将长片打包为 HLS 风格流式分片目录（manifest.vf.json + 边下边播 HTML5 播放器）
cargo run --offline -p vectorfilm-cli -- pack-stream film.json --out-dir dist-stream --fps 24 --chunk-secs 10

# 作为 11 工具原生 MCP Server 运行（JSON-RPC 2.0 over stdio）
cargo run --release --offline -p vectorfilm-cli -- mcp
```

完整架构与演进路线见 [docs/ROADMAP.md](docs/ROADMAP.md)。

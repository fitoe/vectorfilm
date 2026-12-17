# VectorFilm 整体架构与演进规划（Roadmap）

本文档综合 [PROJECT_CONTEXT.md](PROJECT_CONTEXT.md)、[PRODUCT_BOUNDARY.md](PRODUCT_BOUNDARY.md)、[AI_DSL_DRAFT.md](AI_DSL_DRAFT.md) 与 [MIN_RENDER_BENCHMARK.md](MIN_RENDER_BENCHMARK.md)，明确 VectorFilm 从当前最小 Rust 原型（M0）演进至 AI 驱动矢量电影编译与渲染平台的完整架构与阶段计划。

---

## 1. 产品定位与核心原则

- **核心定位**：面向 AI 的矢量电影编译与渲染系统。人通过自然语言、剧本、API 或 Agent 提交创作与修改需求；系统产出**结构化、可校验、可复现、可局部修改**的矢量动画工程，并提供只读预览、诊断信息与成片导出。
- **产品边界**：前中期**不做**人工时间轴/画布拖拽编辑器、通用矢量绘图工具或重型游戏引擎，聚焦“AI 规划 -> DSL 编译 -> 确定性渲染 -> 成片导出”闭环。
- **技术原则**：
  1. **Rust-first**：核心模型、校验、求值、编译与渲染底座优先用 Rust 实现，保持轻量与跨平台。
  2. **单一求值源**：实时预览与离线视频导出必须共用同一套 `vectorfilm-core` 求值与 IR 编译逻辑，确保帧级确定性与画面一致。
  3. **工程与导出分离**：内部以版本化 DSL/IR 作为唯一事实源，按需导出 PNG 序列、GIF、MP4/WebM、Lottie 或 SVG。
  4. **可增量与可回滚**：所有 AI 修改表示为结构化 Patch 并保留版本快照，避免整片重写。

---

## 2. 系统分层架构与 Crate 拓扑

```mermaid
flowchart TD
    User["自然语言 / 剧本 / Agent"] --> AI["vectorfilm-ai\n(Intent -> Scene DSL / Patch / 自动修复)"]
    AI --> Core["vectorfilm-core\n(DSL Schema / 校验诊断 / 时间线求值 / IR 编译)"]
    Core --> Render["vectorfilm-render\n(统一渲染接口)"]
    Render --> Resvg["cpu-resvg 后端\n(参考基准 / 离线兜底)"]
    Render --> Wgpu["gpu-wgpu 后端\n(lyon + wgpu 实时渲染)"]
    Render --> Export["vectorfilm-export\n(PNG序列 / GIF / MP4 / WebM / 音频合流)"]
    Render --> Viewer["vectorfilm-viewer\n(只读预览 / 播放控制 / 镜头列表 / 版本对比)"]
    Core --> CLI["vectorfilm-cli\n(统一命令行与 Agent 工具入口)"]
    Export --> CLI
    AI --> CLI
```

### Workspace Crate 规划

| Crate | 状态 | 核心职责 |
|---|---|---|
| `vectorfilm-core` | ✅ M0 已建 | DSL 数据模型（`Intent` / `Scene` / `IR`）、静态校验与诊断、时间线求值、资源依赖解析 |
| `vectorfilm-cli` | ✅ M0 已建 | 开发者与 Agent 统一入口：`validate` / `sample` / `evaluate` / `render` / `export` / `bench` / `plan` |
| `vectorfilm-render` | 🔜 M2 拆分 | 从 `core::render` 独立；定义 `Renderer` trait，同时支持 `resvg`（CPU 参考）与 `lyon + wgpu`（GPU 实时） |
| `vectorfilm-export` | 🔜 M1 新建 | 帧序列编码、纯 Rust GIF 导出、FFmpeg 管道 MP4/WebM 合成与音频合流 |
| `vectorfilm-ai` | 🔜 M3 新建 | 剧本到 DSL 规划、JSON Schema 约束、校验错误自动回传修复闭环、结构化 Patch 与版本管理 |
| `vectorfilm-viewer` | 🔜 M2 新建 | 轻量只读预览器（桌面或 Web/WASM），提供播放/暂停/跳转、镜头导航、诊断信息与版本对比 |

---

## 3. 分阶段里程碑（M0 → M4）

### M0：最小 Rust 原型（已完成 ✅）
- [x] `vectorfilm.scene/v0` 强类型 DSL 与关键帧模型
- [x] `Project::validate()` 静态校验（Schema、时长、画布、摄像机、可见性、关键帧单调性、资产引用）
- [x] `Project::evaluate_at()` 确定性时间线求值
- [x] `resvg` SVG 资产加载、缓存与 PNG 单帧/序列离线渲染
- [x] `vectorfilm-cli`（`validate` / `sample` / `evaluate` / `render`）与 `examples/first-shot.json` + `fox.svg` 端到端跑通

---

### M1：成片闭环与动画表达增强（下一阶段 🎯）
**目标**：从“能出几张图”升级为“能直接渲染出有镜头感、可直接播放的动画短片视频”。

- **DSL v0.2 增强**：
  - 缓动函数（`linear` / `ease_in` / `ease_out` / `ease_in_out` / `cubic_bezier`）
  - 摄像机关键帧动画（`position` / `zoom` 随时间推拉摇移）
  - 多镜头编排与基础转场（硬切 `cut`、叠化/黑场淡入淡出 `fade`）
  - 基础背景色/渐变层、纯色/简单矢量图元与静态字幕文本层
  - 内部时间归一化为整数 tick（消除浮点累计误差）
- **视频/动图导出（`vectorfilm-export`）**：
  - 内置纯 Rust GIF 导出（零外部依赖，方便快速预览与分享）
  - 接入 `ffmpeg` 标准输入管道（raw RGBA frames → MP4/WebM），无需复杂 C 绑定编译
- **验收标准**：
  - 新增一个 3 镜头、8~12 秒的多资产动画短片示例，一条 CLI 命令直接输出可播放的 `.mp4` 与 `.gif`。

---

### M2：渲染基准与实时只读预览
**目标**：完成 [MIN_RENDER_BENCHMARK.md](MIN_RENDER_BENCHMARK.md) 验证，确定 GPU 渲染路线并交付实时只读预览能力。

- **标准基准套件（`vectorfilm bench`）**：
  - 构建 32 个矢量对象、4 个角色实例（含共享资产）、3 个镜头、12 秒、720p 的标准基准工程
  - 自动统计首次编译耗时、单帧求值/渲染时间、12 秒离线导出耗时、内存峰值与像素一致性
- **渲染架构解耦（`vectorfilm-render`）**：
  - 抽离 `Renderer` trait，保留 `resvg` 作为兼容性与像素基准
  - 实现 `lyon + wgpu` 最小 GPU 路径渲染原型，与 `resvg` 对比性能与像素差异
- **只读预览器（`vectorfilm-viewer`）**：
  - 优先在“轻量桌面窗口（`winit`）”或“WASM Web 播放器”中二选一落地第一版
  - 支持播放/暂停、进度条拖动、镜头列表切换、帧率与校验诊断展示

---

### M3：AI 导演与结构化修改闭环
**目标**：打通“自然语言/剧本 → 可运行工程 → 局部迭代修改”的核心产品体验。

- **Intent → Scene DSL 生成（`vectorfilm-ai`）**：
  - 导出严格的 DSL JSON Schema 约束模型输出
  - 实现 **Compile-Validate-Repair Loop**：AI 生成后自动执行 `validate()` 与资产检查，若出错将结构化诊断反馈给模型自动修复（限最大重试次数）
- **结构化 Patch 与版本管理**：
  - 定义原子修改操作（如 `AddShot`、`UpdateCamera`、`ReplaceAsset`、`AdjustDuration`）
  - 每次修改生成新版本快照并记录 Diff，支持回退与双版本画面对比
- **Agent / MCP 集成**：
  - 将 `validate` / `evaluate` / `render` / `patch` 封装为标准 CLI JSON 接口或 MCP 工具，供外部 AI Agent 直接编排制片

---

### M4：高级动画、音画同步与工程化扩展
**目标**：补齐完整短片生产所需的高级表现力与批处理性能。

- **音频与口型同步**：
  - 音频轨道时间轴（对白、BGM、音效）与 FFmpeg 音视频合流
  - 口型关键帧（Viseme / 嘴型状态切换）驱动角色说话动画
- **高级视觉与角色动画**：
  - 蒙版（Mask）、混合模式（Blend Mode）
  - 轻量 2D 骨骼/部件层级绑定与程序化动作（参考 Osatura / Rive 机制，控制复杂度）
- **增量编译与批量渲染**：
  - 按镜头粒度做 IR 与帧缓存，局部修改不重编无关镜头
  - 基于 `rayon` 的多帧并行渲染与批量任务队列

---

## 4. 关键技术决策与风险控制

### 待确认的关键决策
1. **视频导出方式（M1）**：优先通过子进程管道调用本机 `ffmpeg`（零 C/C++ 编译负担，跨平台简单），同时内置纯 Rust GIF 作为无 `ffmpeg` 时的开箱即用方案。
2. **预览端形态（M2）**：
   - **方案 A（Web/WASM）**：更贴合“网页平台、分享与协作”长期愿景，但初期需要桥接前端壳与 WASM 打包。
   - **方案 B（轻量桌面窗口）**：纯 Rust 开发调试最快，可直接复用 `wgpu` 原生调试工具。
3. **DSL 演进策略**：保持 `vectorfilm.scene/v0` 向后兼容直到结构稳定，破坏性变更升级为 `v1` 并提供自动迁移函数。

### 主要风险与缓解
| 风险 | 缓解策略 |
|---|---|
| `lyon + wgpu` 难以覆盖复杂 SVG 语义（文本、滤镜、蒙版） | 严格限定第一阶段 SVG 子集；复杂资产在编译期通过 `usvg` 展平或降级为纹理缓存，`resvg` 始终作为参考基准 |
| AI 生成的 JSON 容易出现引用断裂或时间线越界 | 强类型 Schema + 结构化 `ValidationError` 诊断 + 自动重试修复环，绝不静默吞错 |
| 过早引入重型编辑器或游戏引擎导致迭代变慢 | 严格遵守 [PRODUCT_BOUNDARY.md](PRODUCT_BOUNDARY.md)，所有新特性必须服务于“AI 生产 -> 编译 -> 预览 -> 导出”闭环 |

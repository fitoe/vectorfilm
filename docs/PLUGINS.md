# VectorFilm Official Plugins Catalog

核心引擎（`crates/`）严格保持极简，所有格式互通、设计工具桥接、AI 音频扩展、物理扩展、实时面捕、多人协同与跨端 SDK 均以独立插件形式维护在 `plugins/` 目录下，统一遵循 [vectorfilm-core/src/plugin.rs](../crates/vectorfilm-core/src/plugin.rs) 的 `FormatPlugin` / 扩展规范，并已统一挂载到 CLI（`vectorfilm plugins` / `vectorfilm import`）与 MCP Server（16 个工具）。

## 插件清单与状态（19 / 19 已完成）

| # | 插件目录 | 类别 | 核心能力 | 状态 |
|---|---|---|---|---|
| 0 | `plugins/vectorfilm-plugin-swf` | 格式互通 | 双向无损 Adobe Flash `.swf`（FWS/CWS/ZWS、AS1/2/3、Bitmap Fill、JPEG3 Alpha） | ✅ 已完成 |
| 1 | `plugins/vectorfilm-plugin-lottie` | 格式互通 | Lottie JSON（`ty:4` Shape / `ty:0` Precomp / `ty:1` Solid / `ty:5` Text、Bézier 关键帧、Trim Paths）反向导入 | ✅ 已完成 |
| 2 | `plugins/vectorfilm-plugin-spine` | 格式互通 | Spine & DragonBones（龙骨）骨骼、IK、权重网格与动画导入 | ✅ 已完成 |
| 3 | `plugins/vectorfilm-plugin-svga` | 格式互通 | SVGA 2.0（zlib + 纯 Rust Protobuf 线协议，零 `prost` 依赖）双向导入导出 | ✅ 已完成 |
| 4 | `plugins/vectorfilm-plugin-psd` | 格式互通 | Adobe Photoshop `.psd` 二进制（`8BPS`）图层树、位置、透明度与混合模式解析导入 | ✅ 已完成 |
| 5 | `plugins/vectorfilm-plugin-subtitle` | 音视频/AI | `.srt` / `.ass` 字幕双向导入导出、自动镜头切分与安全区描边字幕生成 | ✅ 已完成 |
| 6 | `plugins/vectorfilm-plugin-tts` | 音视频/AI | 可插拔多引擎配音接口 `TtsProvider` + 离线合成器 + PCM 包络自动口型 `LipSyncTrack` 绑定 | ✅ 已完成 |
| 7 | `plugins/vectorfilm-plugin-vtracer` | AI 资产 | 高精度 RGBA 语义分色 / Chroma-Key 抠图与分层矢量部件切分增强插件 | ✅ 已完成 |
| 8 | `plugins/vectorfilm-plugin-figma` | 设计桥接 | Figma REST / JSON 节点树（`FRAME` / `RECTANGLE` / `ELLIPSE` / `VECTOR` / `TEXT`）双向转换器 | ✅ 已完成 |
| 9 | `plugins/vectorfilm-plugin-vscode` | 开发工具 | VS Code / Cursor 侧栏 60fps 实时预览扩展（`.vf` / `.vectorfilm.json`，保存热重载） | ✅ 已完成 |
| 10 | `plugins/vectorfilm-plugin-miniprogram` | 跨端运行时 | 微信（`wx`）/ 抖音（`tt`）小程序 Canvas 2D `<vf-canvas>` 运行时适配包 | ✅ 已完成 |
| 11 | `plugins/vectorfilm-plugin-physics` | 物理扩展 | 高级 2D 冲量碰撞、地面弹跳与 `DistanceJoint` 距离关节约束求解插件 | ✅ 已完成 |
| 12 | `plugins/vectorfilm-plugin-flutter` | 移动端 SDK | Flutter `dart:ffi` 原生绑定与 60/120fps `VectorFilmView` 组件 | ✅ 已完成 |
| 13 | `plugins/vectorfilm-plugin-react-native` | 移动端 SDK | React Native 原生 FFI 桥接模块与 TypeScript 控制器 | ✅ 已完成 |
| 14 | `plugins/vectorfilm-plugin-unity` | 游戏引擎 | Unity C# P/Invoke（`DllImport`）原生运行时插件 | ✅ 已完成 |
| 15 | `plugins/vectorfilm-plugin-godot` | 游戏引擎 | Godot 4 `VectorFilmPlayer` Node2D 纯矢量播放节点插件 | ✅ 已完成 |
| 16 | `plugins/vectorfilm-plugin-live2d` | 实时虚拟人 | Live2D 级摄像头面捕 + 语音流实时口型 + 头发/衣袖二级弹簧物理驱动插件 | ✅ 已完成 |
| 17 | `plugins/vectorfilm-plugin-collab` | 组件与协同 | 参数化 `.vfpack` 组件模板实例化 + Lamport LWW-Map CRDT 多人实时协同同步引擎 | ✅ 已完成 |
| 18 | `plugins/vectorfilm-plugin-editor` | 矢量编辑器框架 | CorelDRAW 级无头矢量编辑器框架（贝塞尔节点 Cusp/Smooth/Symmetric、智能吸附、布尔运算、无限 Undo/Redo、SVG/VectorFilm 互导 + Web 工作台 + `vectorfilm draw`） | ✅ 已完成 |

## 验证命令

```powershell
# 查看当前 CLI 已注册的所有格式插件
vectorfilm-cli plugins

# 一行泛用导入任意外部格式为原生 VectorFilm 场景 JSON
vectorfilm-cli import hero.figma.json --out hero.json
vectorfilm-cli import anim.lottie.json --out anim.json

# 运行全工作区（8 个核心 crate + 12 个 Rust 官方插件）测试
cargo test --workspace --offline
```

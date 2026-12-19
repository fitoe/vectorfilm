# VectorFilm Official Plugins Catalog

核心引擎（`crates/`）严格保持极简，所有格式互通、设计工具桥接、AI 音频扩展、物理扩展与跨端适配均以独立插件形式维护在 `plugins/` 目录下，统一遵循 [vectorfilm-core/src/plugin.rs](../crates/vectorfilm-core/src/plugin.rs) 的 `FormatPlugin` / 扩展规范。

## 插件清单与状态（12 / 12 已完成）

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

## 验证命令

```powershell
# 运行全工作区（8 个核心 crate + 10 个 Rust 官方插件）测试
cargo test --workspace --offline

# 校验 JS/TS 生态插件语法
node --check plugins/vectorfilm-plugin-miniprogram/index.js
node --check plugins/vectorfilm-plugin-vscode/extension.js
```

# Rust prototype

```powershell
cargo run --offline -p vectorfilm-cli -- validate examples/fox-adventure.json --check-assets
cargo run --offline -p vectorfilm-cli -- sample examples/fox-adventure.json shot-day fox-walk 2
cargo run --offline -p vectorfilm-cli -- evaluate examples/fox-adventure.json 5
cargo run --offline -p vectorfilm-cli -- render examples/fox-adventure.json --time 2 --out out_frames
cargo run --offline -p vectorfilm-cli -- export examples/fox-adventure.json --fps 12 --out fox-adventure.gif
```

当前支持（M1）：
- 读取并校验 `vectorfilm.scene/v0` DSL 与资产引用
- `position` / `scale` / `rotation` / `opacity` 与摄像机关键帧动画（支持 `linear`、`ease_in`、`ease_out`、`ease_in_out`、`step`）
- 多镜头编排、镜头背景色与淡入淡出转场（`fade`）
- 通过 `resvg` 渲染单帧 PNG、PNG 序列，以及内置纯 Rust GIF / FFmpeg MP4/WebM 导出

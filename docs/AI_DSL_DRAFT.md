# VectorFilm AI DSL 草案

## 设计目标

DSL 服务于 AI 生成、机器校验、局部修改、版本迁移和 Rust 编译。它描述电影意图与结构，不暴露 GPU 或底层绘制指令。

## 分层模型

```text
Intent   用户目标、风格、约束和修改请求
Scene    角色、场景、道具、对白、镜头和时间
IR       解析后的资源引用、曲线、变换和渲染参数
```

## 最小结构

```json
{
  "schema": "vectorfilm.scene/v0",
  "project": "demo",
  "duration": 8.0,
  "assets": [
    {"id": "fox", "kind": "character", "source": "assets/fox.svg"}
  ],
  "shots": [
    {
      "id": "shot-001",
      "start": 0.0,
      "duration": 8.0,
      "camera": {"position": [0, 0], "zoom": 1.0},
      "layers": [
        {
          "id": "fox-main",
          "asset": "fox",
          "transform": {
            "position": {"keyframes": [[0, [0, 0]], [8, [120, 0]]]}
          },
          "visibility": {"from": 0, "to": 8}
        }
      ]
    }
  ]
}
```

## 必须具备的约束

- 所有对象和资源都有稳定 ID
- 时间统一使用秒，内部可转换为整数 tick
- 引用必须可解析
- 镜头和项目时长必须一致
- 关键帧顺序必须合法
- 资产、字体和音频依赖可追踪
- schema 版本显式声明
- 未知字段按策略拒绝或保留

## AI 修改方式

修改应表示为结构化操作，例如新增镜头、替换角色、调整对白时长或改变风格。系统生成新版本并记录差异，不直接覆盖历史版本。

## 编译阶段

1. 解析和 schema 校验
2. 引用解析与资源检查
3. 时间线归一化
4. 路径和资产优化
5. 编译为紧凑 IR
6. 预览或离线渲染

## 后续再加入

骨骼、口型、状态机、蒙版、混合模式、音频波形和程序化动作应在基础 DSL 稳定后增加，并保持向后兼容。

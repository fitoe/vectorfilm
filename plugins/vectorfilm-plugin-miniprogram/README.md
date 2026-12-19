# `@vectorfilm/plugin-miniprogram`

WeChat (`wx`) and Douyin (`tt`) MiniProgram Canvas 2D `<vf-canvas>` runtime adapter for VectorFilm scenes (`.vf` / `.json`).

## Usage

1. Register the component in your page's `.json`:
```json
{
  "usingComponents": {
    "vf-canvas": "@vectorfilm/plugin-miniprogram/vf-canvas"
  }
}
```

2. Render in `.wxml` / `.ttml`:
```xml
<vf-canvas src="https://cdn.example.com/scene.json" width="375" height="240" autoplay="true" loop="true" />
```

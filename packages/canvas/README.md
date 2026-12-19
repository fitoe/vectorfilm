# `@vectorfilm/canvas`

LeaferJS-inspired declarative 2D vector canvas SDK for VectorFilm:
- **DOM-like API**: `new Rect({ x, y, width, height, fill, cornerRadius, editable: true })`
- **QuadTree spatial index** + **Path2D `isPointInPath` / `isPointInStroke` precise hit-testing**
- **Dirty-flag coalesced rendering** + built-in `editable: true` selection & drag

'use strict';

/**
 * @vectorfilm/canvas
 * LeaferJS-inspired declarative 2D vector canvas SDK:
 * - DOM-like primitives: Rect, Ellipse, Path, Text with `editable: true`
 * - QuadTree spatial index for fast hit-testing & marquee box selection
 * - Dirty-flag coalesced rAF rendering (zero redundant redraws)
 * - 3-stage hit testing: QuadTree AABB -> Path2D `isPointInPath` / `isPointInStroke`
 * - Built-in pointer event emitter (`tap`, `drag`, `pointerdown`, `pointermove`)
 */

class QuadTree {
  constructor(bounds, maxItems = 12, depth = 0, maxDepth = 6) {
    this.bounds = bounds; // [x0, y0, x1, y1]
    this.maxItems = maxItems;
    this.depth = depth;
    this.maxDepth = maxDepth;
    this.items = [];
    this.children = null;
  }

  _intersects(a, b) {
    return a[0] <= b[2] && a[2] >= b[0] && a[1] <= b[3] && a[3] >= b[1];
  }

  _split() {
    const [x0, y0, x1, y1] = this.bounds;
    const mx = (x0 + x1) / 2, my = (y0 + y1) / 2;
    this.children = [
      new QuadTree([x0, y0, mx, my], this.maxItems, this.depth + 1, this.maxDepth),
      new QuadTree([mx, y0, x1, my], this.maxItems, this.depth + 1, this.maxDepth),
      new QuadTree([x0, my, mx, y1], this.maxItems, this.depth + 1, this.maxDepth),
      new QuadTree([mx, my, x1, y1], this.maxItems, this.depth + 1, this.maxDepth)
    ];
  }

  insert(node) {
    const b = node.getBounds();
    if (!this._intersects(this.bounds, b)) return;
    if (!this.children) {
      this.items.push(node);
      if (this.items.length > this.maxItems && this.depth < this.maxDepth) {
        this._split();
        const prev = this.items;
        this.items = [];
        for (const it of prev) this.insert(it);
      }
      return;
    }
    for (const ch of this.children) ch.insert(node);
  }

  query(rect, out = new Set()) {
    if (!this._intersects(this.bounds, rect)) return out;
    for (const it of this.items) {
      if (this._intersects(it.getBounds(), rect)) out.add(it);
    }
    if (this.children) {
      for (const ch of this.children) ch.query(rect, out);
    }
    return out;
  }
}

class VfNode {
  constructor(tag, props = {}) {
    this.tag = tag;
    this.id = props.id || `${tag}_${Math.random().toString(36).slice(2, 8)}`;
    this.x = props.x || 0;
    this.y = props.y || 0;
    this.width = props.width || 100;
    this.height = props.height || 100;
    this.rotation = props.rotation || 0;
    this.cornerRadius = props.cornerRadius || 0;
    this.fill = props.fill !== undefined ? props.fill : '#3b82f6';
    this.stroke = props.stroke || null;
    this.strokeWidth = props.strokeWidth || 0;
    this.opacity = props.opacity !== undefined ? props.opacity : 1;
    this.shadow = props.shadow || null;
    this.editable = !!props.editable;
    this.hittable = props.hittable !== false;
    this.visible = props.visible !== false;
    this.d = props.d || '';
    this.text = props.text || '';
    this.fontSize = props.fontSize || 18;
    this._listeners = {};
    this._app = null;
  }

  on(event, fn) {
    if (!this._listeners[event]) this._listeners[event] = [];
    this._listeners[event].push(fn);
    return this;
  }

  emit(event, payload) {
    const list = this._listeners[event];
    if (list) list.forEach((fn) => fn(payload));
  }

  set(patch) {
    Object.assign(this, patch);
    if (this._app) this._app.markDirty();
    return this;
  }

  getBounds() {
    return [this.x, this.y, this.x + this.width, this.y + this.height];
  }

  buildPath2D() {
    if (typeof Path2D === 'undefined') return null;
    if (this.tag === 'Path' && this.d) return new Path2D(this.d);
    const p = new Path2D();
    if (this.tag === 'Ellipse') {
      p.ellipse(this.x + this.width / 2, this.y + this.height / 2, Math.abs(this.width / 2), Math.abs(this.height / 2), 0, 0, Math.PI * 2);
    } else {
      const r = Math.min(this.cornerRadius, this.width / 2, this.height / 2);
      if (r > 0 && typeof p.roundRect === 'function') p.roundRect(this.x, this.y, this.width, this.height, r);
      else p.rect(this.x, this.y, this.width, this.height);
    }
    return p;
  }

  hitTest(ctx, wx, wy) {
    if (!this.visible || !this.hittable) return false;
    const [x0, y0, x1, y1] = this.getBounds();
    if (wx < x0 - 4 || wx > x1 + 4 || wy < y0 - 4 || wy > y1 + 4) return false;
    if (this.tag === 'Text') return true;
    const p = this.buildPath2D();
    if (!p || !ctx) return true;
    if (this.fill && ctx.isPointInPath(p, wx, wy)) return true;
    if (this.stroke && this.strokeWidth > 0) {
      ctx.lineWidth = Math.max(6, this.strokeWidth);
      if (ctx.isPointInStroke(p, wx, wy)) return true;
    }
    return false;
  }
}

class Rect extends VfNode { constructor(props) { super('Rect', props); } }
class Ellipse extends VfNode { constructor(props) { super('Ellipse', props); } }
class Path extends VfNode { constructor(props) { super('Path', props); } }
class Text extends VfNode { constructor(props) { super('Text', props); } }

class VfCanvas {
  constructor(canvas, options = {}) {
    this.canvas = canvas;
    this.ctx = canvas && canvas.getContext ? canvas.getContext('2d') : null;
    this.width = options.width || (canvas ? canvas.width : 800);
    this.height = options.height || (canvas ? canvas.height : 600);
    this.background = options.background || '#ffffff';
    this.children = [];
    this.selection = [];
    this._dirty = true;
    this._raf = null;
    this._tree = null;
    if (canvas && typeof canvas.addEventListener === 'function') {
      this._bindEvents();
    }
  }

  add(node) {
    node._app = this;
    this.children.push(node);
    this.markDirty();
    return this;
  }

  remove(node) {
    this.children = this.children.filter((c) => c !== node);
    this.selection = this.selection.filter((s) => s !== node);
    this.markDirty();
    return this;
  }

  markDirty() {
    this._dirty = true;
    if (!this._raf && typeof requestAnimationFrame === 'function') {
      this._raf = requestAnimationFrame(() => {
        this._raf = null;
        if (this._dirty) this.render();
      });
    }
  }

  _rebuildIndex() {
    this._tree = new QuadTree([-10000, -10000, 10000, 10000]);
    for (const c of this.children) this._tree.insert(c);
  }

  pickAt(wx, wy) {
    if (!this._tree) this._rebuildIndex();
    const candidates = Array.from(this._tree.query([wx - 2, wy - 2, wx + 2, wy + 2]));
    for (let i = this.children.length - 1; i >= 0; i--) {
      const node = this.children[i];
      if (candidates.includes(node) && node.hitTest(this.ctx, wx, wy)) return node;
    }
    return null;
  }

  pickBox(x0, y0, x1, y1) {
    if (!this._tree) this._rebuildIndex();
    return Array.from(this._tree.query([Math.min(x0, x1), Math.min(y0, y1), Math.max(x0, x1), Math.max(y0, y1)]));
  }

  render() {
    this._dirty = false;
    this._rebuildIndex();
    const ctx = this.ctx;
    if (!ctx) return;
    ctx.clearRect(0, 0, this.width, this.height);
    ctx.fillStyle = this.background;
    ctx.fillRect(0, 0, this.width, this.height);

    for (const n of this.children) {
      if (!n.visible) continue;
      ctx.save();
      ctx.globalAlpha = n.opacity;
      if (n.shadow) {
        ctx.shadowColor = n.shadow.color || 'rgba(0,0,0,0.25)';
        ctx.shadowBlur = n.shadow.blur || 12;
        ctx.shadowOffsetX = n.shadow.x || 0;
        ctx.shadowOffsetY = n.shadow.y || 6;
      }
      if (n.tag === 'Text') {
        ctx.fillStyle = n.fill || '#111827';
        ctx.font = `600 ${n.fontSize}px system-ui, sans-serif`;
        ctx.fillText(n.text, n.x, n.y + n.fontSize * 0.85);
      } else {
        const p = n.buildPath2D();
        if (p) {
          if (n.fill) { ctx.fillStyle = n.fill; ctx.fill(p); }
          if (n.stroke && n.strokeWidth > 0) { ctx.strokeStyle = n.stroke; ctx.lineWidth = n.strokeWidth; ctx.stroke(p); }
        }
      }
      ctx.restore();
    }

    for (const n of this.selection) {
      if (!n.editable) continue;
      const [x0, y0, x1, y1] = n.getBounds();
      ctx.strokeStyle = '#0d99ff';
      ctx.lineWidth = 1.5;
      ctx.strokeRect(x0, y0, x1 - x0, y1 - y0);
    }
  }

  _bindEvents() {
    let dragging = null;
    this.canvas.addEventListener('pointerdown', (e) => {
      const r = this.canvas.getBoundingClientRect();
      const x = e.clientX - r.left, y = e.clientY - r.top;
      const hit = this.pickAt(x, y);
      if (hit) {
        this.selection = hit.editable ? [hit] : [];
        hit.emit('tap', { x, y, target: hit });
        if (hit.editable) dragging = { node: hit, ox: x, oy: y, sx: hit.x, sy: hit.y };
      } else {
        this.selection = [];
      }
      this.markDirty();
    });
    window.addEventListener('pointermove', (e) => {
      if (!dragging) return;
      const r = this.canvas.getBoundingClientRect();
      const x = e.clientX - r.left, y = e.clientY - r.top;
      dragging.node.set({ x: dragging.sx + (x - dragging.ox), y: dragging.sy + (y - dragging.oy) });
      dragging.node.emit('drag', { x, y, target: dragging.node });
    });
    window.addEventListener('pointerup', () => { dragging = null; });
  }
}

module.exports = { VfCanvas, VfNode, Rect, Ellipse, Path, Text, QuadTree };

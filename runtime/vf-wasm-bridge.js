// VectorFilm WASM Unified Core Bridge
// Loads `vectorfilm_wasm.wasm` (built from `crates/vectorfilm-wasm`) for 100% deterministic
// Rust scene evaluation, SWF decoding, and v0->v1 schema migration directly in the browser.

export class VectorFilmWasmCore {
  constructor(instance) {
    this.instance = instance;
    this.exports = instance.exports;
    this.enc = new TextEncoder();
    this.dec = new TextDecoder();
  }

  static async load(wasmUrl) {
    const resp = await fetch(wasmUrl);
    if (!resp.ok) throw new Error(`Failed to fetch WASM (${resp.status}): ${wasmUrl}`);
    const bytes = await resp.arrayBuffer();
    const { instance } = await WebAssembly.instantiate(bytes, {});
    return new VectorFilmWasmCore(instance);
  }

  _callBytes(fnName, inputBytes, extraArgs = []) {
    const { memory, vf_wasm_alloc, vf_wasm_dealloc, vf_wasm_last_len } = this.exports;
    const ptr = vf_wasm_alloc(inputBytes.length);
    new Uint8Array(memory.buffer, ptr, inputBytes.length).set(inputBytes);
    const outPtr = this.exports[fnName](ptr, inputBytes.length, ...extraArgs);
    const outLen = vf_wasm_last_len();
    const outBytes = new Uint8Array(memory.buffer, outPtr, outLen).slice();
    vf_wasm_dealloc(ptr, inputBytes.length);
    return outBytes;
  }

  evaluateScene(projectJson, timeSec) {
    const bytes = this.enc.encode(typeof projectJson === "string" ? projectJson : JSON.stringify(projectJson));
    const out = this._callBytes("vf_wasm_evaluate", bytes, [timeSec]);
    return JSON.parse(this.dec.decode(out));
  }

  migrateProject(projectJson) {
    const bytes = this.enc.encode(typeof projectJson === "string" ? projectJson : JSON.stringify(projectJson));
    const out = this._callBytes("vf_wasm_migrate", bytes);
    return JSON.parse(this.dec.decode(out));
  }

  importSwf(swfBytes) {
    const u8 = swfBytes instanceof Uint8Array ? swfBytes : new Uint8Array(swfBytes);
    const out = this._callBytes("vf_wasm_import_swf", u8);
    return JSON.parse(this.dec.decode(out));
  }
}

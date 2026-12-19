//! Pure-Rust SWF AS3 (`DoABC` Tag 72/82 + `SymbolClass` Tag 76) AVM2 bytecode
//! static transpiler -> Native `VF-Action` (`InteractiveAction`).
//!
//! Instead of shipping a multi-megabyte AVM2 virtual machine in the browser, this
//! module statically parses the ABC constant pool, class/script method traits, and
//! method body bytecode, lifting common ActionScript 3 timeline scripts, button/mouse
//! event listeners, drag calls, property mutations, URL navigation, and sound control
//! directly into declarative zero-`eval` `VF-Action` commands.

use vectorfilm_core::interactive::InteractiveAction;
use std::collections::HashMap;

/// Extracted AS3 interaction summary from one `DoABC` block.
#[derive(Debug, Default, Clone)]
pub struct TranspiledAbc {
    /// Timeline frame actions keyed by 0-based frame index (`frame1` -> `0`).
    pub frame_actions: HashMap<u32, Vec<InteractiveAction>>,
    /// Per-instance event listeners: `(instance_name, event_kind) -> Vec<InteractiveAction>`.
    /// `event_kind` is normalized to `"click" | "down" | "up" | "hover_in" | "hover_out"`.
    pub instance_events: HashMap<(String, String), Vec<InteractiveAction>>,
    /// Instances that called `startDrag()`.
    pub draggable_instances: Vec<String>,
    /// Stage-level `ENTER_FRAME` tick actions.
    pub on_tick: Vec<InteractiveAction>,
    /// Stage-level `KEY_DOWN` actions.
    pub on_key_down: Vec<InteractiveAction>,
    /// Number of ABC methods successfully scanned.
    pub method_count: usize,
}

/// Parses `SymbolClass` (Tag 76) payload -> `character_id -> class_name`.
pub fn parse_symbol_class(bytes: &[u8]) -> HashMap<u16, String> {
    let mut map = HashMap::new();
    if bytes.len() < 2 {
        return map;
    }
    let count = u16::from_le_bytes([bytes[0], bytes[1]]) as usize;
    let mut pos = 2usize;
    for _ in 0..count {
        if pos + 2 > bytes.len() {
            break;
        }
        let cid = u16::from_le_bytes([bytes[pos], bytes[pos + 1]]);
        pos += 2;
        let start = pos;
        while pos < bytes.len() && bytes[pos] != 0 {
            pos += 1;
        }
        let name = String::from_utf8_lossy(&bytes[start..pos]).to_string();
        if pos < bytes.len() {
            pos += 1; // skip NUL
        }
        if !name.is_empty() {
            map.insert(cid, name);
        }
    }
    map
}

/// Parses a `DoABC2` (Tag 82: `u32 flags` + NUL-terminated name + ABC bytes) or raw
/// `DoABC` (Tag 72) payload and statically transpiles recognized AS3 logic to `VF-Action`.
pub fn parse_and_transpile_do_abc(tag_bytes: &[u8], is_do_abc2: bool, fps: f32) -> TranspiledAbc {
    let abc_bytes = if is_do_abc2 {
        if tag_bytes.len() < 5 {
            return TranspiledAbc::default();
        }
        let mut pos = 4usize; // skip u32 flags
        while pos < tag_bytes.len() && tag_bytes[pos] != 0 {
            pos += 1;
        }
        if pos >= tag_bytes.len() {
            return TranspiledAbc::default();
        }
        &tag_bytes[pos + 1..]
    } else {
        tag_bytes
    };

    parse_abc_file(abc_bytes, fps).unwrap_or_default()
}

struct AbcReader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> AbcReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }

    fn read_u8(&mut self) -> Option<u8> {
        let b = *self.data.get(self.pos)?;
        self.pos += 1;
        Some(b)
    }

    fn read_u16(&mut self) -> Option<u16> {
        let lo = self.read_u8()? as u16;
        let hi = self.read_u8()? as u16;
        Some(lo | (hi << 8))
    }

    fn read_s24(&mut self) -> Option<i32> {
        let b0 = self.read_u8()? as i32;
        let b1 = self.read_u8()? as i32;
        let b2 = self.read_u8()? as i32;
        let mut v = b0 | (b1 << 8) | (b2 << 16);
        if (v & 0x80_0000) != 0 {
            v |= !0xFF_FFFF;
        }
        Some(v)
    }

    fn read_f64(&mut self) -> Option<f64> {
        if self.remaining() < 8 {
            return None;
        }
        let mut arr = [0u8; 8];
        arr.copy_from_slice(&self.data[self.pos..self.pos + 8]);
        self.pos += 8;
        Some(f64::from_le_bytes(arr))
    }

    fn read_u30(&mut self) -> Option<u32> {
        let mut result = 0u32;
        for shift in (0..35).step_by(7) {
            let b = self.read_u8()? as u32;
            result |= (b & 0x7f) << shift;
            if (b & 0x80) == 0 {
                return Some(result);
            }
        }
        None
    }

    fn read_s32(&mut self) -> Option<i32> {
        let mut result = 0u32;
        for shift in (0..35).step_by(7) {
            let b = self.read_u8()? as u32;
            result |= (b & 0x7f) << shift;
            if (b & 0x80) == 0 {
                if shift < 28 && (b & 0x40) != 0 {
                    result |= !0u32 << (shift + 7);
                }
                return Some(result as i32);
            }
        }
        None
    }

    fn read_bytes(&mut self, len: usize) -> Option<&'a [u8]> {
        if self.remaining() < len {
            return None;
        }
        let s = &self.data[self.pos..self.pos + len];
        self.pos += len;
        Some(s)
    }
}

struct ConstantPool {
    ints: Vec<i32>,
    uints: Vec<u32>,
    doubles: Vec<f64>,
    strings: Vec<String>,
    multinames: Vec<String>,
}

impl ConstantPool {
    fn multiname(&self, idx: usize) -> &str {
        self.multinames.get(idx).map(|s| s.as_str()).unwrap_or("")
    }

    fn string(&self, idx: usize) -> &str {
        self.strings.get(idx).map(|s| s.as_str()).unwrap_or("")
    }
}

fn skip_traits(r: &mut AbcReader<'_>, cpool: &ConstantPool, method_names: &mut HashMap<u32, String>) -> Option<()> {
    let trait_count = r.read_u30()? as usize;
    for _ in 0..trait_count {
        let name_idx = r.read_u30()? as usize;
        let kind_byte = r.read_u8()?;
        let kind = kind_byte & 0x0f;
        let attr = kind_byte >> 4;
        match kind {
            0 | 6 => {
                // Slot / Const
                let _slot_id = r.read_u30()?;
                let _type_name = r.read_u30()?;
                let vindex = r.read_u30()?;
                if vindex != 0 {
                    let _vkind = r.read_u8()?;
                }
            }
            1 | 2 | 3 => {
                // Method / Getter / Setter
                let _disp_id = r.read_u30()?;
                let method_idx = r.read_u30()?;
                let tname = cpool.multiname(name_idx);
                if !tname.is_empty() {
                    method_names.entry(method_idx).or_insert_with(|| tname.to_string());
                }
            }
            4 => {
                // Class
                let _slot_id = r.read_u30()?;
                let _classi = r.read_u30()?;
            }
            5 => {
                // Function
                let _slot_id = r.read_u30()?;
                let func_idx = r.read_u30()?;
                let tname = cpool.multiname(name_idx);
                if !tname.is_empty() {
                    method_names.entry(func_idx).or_insert_with(|| tname.to_string());
                }
            }
            _ => return None,
        }
        if (attr & 0x04) != 0 {
            let meta_count = r.read_u30()? as usize;
            for _ in 0..meta_count {
                let _ = r.read_u30()?;
            }
        }
    }
    Some(())
}

fn parse_abc_file(bytes: &[u8], fps: f32) -> Option<TranspiledAbc> {
    let mut r = AbcReader::new(bytes);
    let _minor = r.read_u16()?;
    let major = r.read_u16()?;
    if major < 46 {
        return None;
    }

    // 1. Constant pool
    let mut ints = vec![0i32];
    let int_count = r.read_u30()? as usize;
    for _ in 1..int_count {
        ints.push(r.read_s32()?);
    }

    let mut uints = vec![0u32];
    let uint_count = r.read_u30()? as usize;
    for _ in 1..uint_count {
        uints.push(r.read_u30()?);
    }

    let mut doubles = vec![f64::NAN];
    let double_count = r.read_u30()? as usize;
    for _ in 1..double_count {
        doubles.push(r.read_f64()?);
    }

    let mut strings = vec![String::new()];
    let string_count = r.read_u30()? as usize;
    for _ in 1..string_count {
        let len = r.read_u30()? as usize;
        let s = r.read_bytes(len)?;
        strings.push(String::from_utf8_lossy(s).to_string());
    }

    let ns_count = r.read_u30()? as usize;
    for _ in 1..ns_count {
        let _kind = r.read_u8()?;
        let _name = r.read_u30()?;
    }

    let ns_set_count = r.read_u30()? as usize;
    for _ in 1..ns_set_count {
        let cnt = r.read_u30()? as usize;
        for _ in 0..cnt {
            let _ = r.read_u30()?;
        }
    }

    let mut multinames = vec![String::new()];
    let mn_count = r.read_u30()? as usize;
    for _ in 1..mn_count {
        let kind = r.read_u8()?;
        let name = match kind {
            0x07 | 0x0D => {
                // QName / QNameA
                let _ns = r.read_u30()?;
                let n = r.read_u30()? as usize;
                strings.get(n).cloned().unwrap_or_default()
            }
            0x0F | 0x10 => {
                // RTQName / RTQNameA
                let n = r.read_u30()? as usize;
                strings.get(n).cloned().unwrap_or_default()
            }
            0x11 | 0x12 => String::new(), // RTQNameL / RTQNameLA
            0x09 | 0x0E => {
                // Multiname / MultinameA
                let n = r.read_u30()? as usize;
                let _ns_set = r.read_u30()?;
                strings.get(n).cloned().unwrap_or_default()
            }
            0x1B | 0x1C => {
                // MultinameL / MultinameLA
                let _ns_set = r.read_u30()?;
                String::new()
            }
            0x1D => {
                // TypeName (Vector.<T>)
                let q = r.read_u30()? as usize;
                let pcount = r.read_u30()? as usize;
                for _ in 0..pcount {
                    let _ = r.read_u30()?;
                }
                multinames.get(q).cloned().unwrap_or_default()
            }
            _ => return None,
        };
        multinames.push(name);
    }

    let cpool = ConstantPool {
        ints,
        uints,
        doubles,
        strings,
        multinames,
    };

    // 2. Method infos
    let method_count = r.read_u30()? as usize;
    let mut method_names: HashMap<u32, String> = HashMap::new();
    for mid in 0..method_count {
        let param_count = r.read_u30()? as usize;
        let _ret_type = r.read_u30()?;
        for _ in 0..param_count {
            let _ = r.read_u30()?;
        }
        let name_idx = r.read_u30()? as usize;
        let flags = r.read_u8()?;
        let mname = cpool.string(name_idx);
        if !mname.is_empty() {
            method_names.insert(mid as u32, mname.to_string());
        }
        if (flags & 0x08) != 0 {
            // HAS_OPTIONAL
            let opt_count = r.read_u30()? as usize;
            for _ in 0..opt_count {
                let _val = r.read_u30()?;
                let _kind = r.read_u8()?;
            }
        }
        if (flags & 0x80) != 0 {
            // HAS_PARAM_NAMES
            for _ in 0..param_count {
                let _ = r.read_u30()?;
            }
        }
    }

    // 3. Metadata infos
    let meta_count = r.read_u30()? as usize;
    for _ in 0..meta_count {
        let _name = r.read_u30()?;
        let item_count = r.read_u30()? as usize;
        for _ in 0..item_count {
            let _k = r.read_u30()?;
            let _v = r.read_u30()?;
        }
    }

    // 4. Instance & Class infos (collect trait method names like `frame1`, `onClick`)
    let class_count = r.read_u30()? as usize;
    for _ in 0..class_count {
        let _name = r.read_u30()?;
        let _super_name = r.read_u30()?;
        let flags = r.read_u8()?;
        if (flags & 0x08) != 0 {
            let _protected_ns = r.read_u30()?;
        }
        let iface_count = r.read_u30()? as usize;
        for _ in 0..iface_count {
            let _ = r.read_u30()?;
        }
        let _iinit = r.read_u30()?;
        skip_traits(&mut r, &cpool, &mut method_names)?;
    }
    for _ in 0..class_count {
        let _cinit = r.read_u30()?;
        skip_traits(&mut r, &cpool, &mut method_names)?;
    }

    // 5. Script infos
    let script_count = r.read_u30()? as usize;
    for _ in 0..script_count {
        let _init = r.read_u30()?;
        skip_traits(&mut r, &cpool, &mut method_names)?;
    }

    // 6. Method bodies -> extract bytecode per method
    let body_count = r.read_u30()? as usize;
    let mut method_bodies: HashMap<u32, Vec<u8>> = HashMap::new();
    for _ in 0..body_count {
        let method_idx = r.read_u30()?;
        let _max_stack = r.read_u30()?;
        let _local_count = r.read_u30()?;
        let _init_scope = r.read_u30()?;
        let _max_scope = r.read_u30()?;
        let code_len = r.read_u30()? as usize;
        let code = r.read_bytes(code_len)?.to_vec();
        method_bodies.insert(method_idx, code);
        let exc_count = r.read_u30()? as usize;
        for _ in 0..exc_count {
            let _from = r.read_u30()?;
            let _to = r.read_u30()?;
            let _target = r.read_u30()?;
            let _exc_type = r.read_u30()?;
            let _var_name = r.read_u30()?;
        }
        skip_traits(&mut r, &cpool, &mut method_names)?;
    }

    // Pass 1: transpile each method's own direct VF-Actions & record listener registrations
    let mut method_actions: HashMap<String, Vec<InteractiveAction>> = HashMap::new();
    let mut pending_listeners: Vec<(String, String, String)> = Vec::new(); // (target, event, handler_name)
    let mut pending_frame_scripts: Vec<(u32, String)> = Vec::new(); // (frame0, handler_name)
    let mut out = TranspiledAbc {
        method_count: method_bodies.len(),
        ..Default::default()
    };

    for (&mid, code) in &method_bodies {
        let mname = method_names
            .get(&mid)
            .cloned()
            .unwrap_or_else(|| format!("method_{mid}"));
        let res = analyze_avm2_method(code, &cpool, fps);
        if !res.actions.is_empty() {
            method_actions.insert(mname.clone(), res.actions.clone());
            // Flash CS/Animate compiles AS3 timeline frame N scripts into `frameN` (1-based)
            if let Some(num_str) = mname.strip_prefix("frame") {
                if let Ok(f1) = num_str.parse::<u32>() {
                    if f1 >= 1 {
                        out.frame_actions
                            .entry(f1 - 1)
                            .or_default()
                            .extend(res.actions);
                    }
                }
            }
        }
        pending_listeners.extend(res.listeners);
        pending_frame_scripts.extend(res.frame_scripts);
        for d in res.draggables {
            if !out.draggable_instances.contains(&d) {
                out.draggable_instances.push(d);
            }
        }
    }

    // Pass 2: resolve `addFrameScript(frameIdx0, handler)` & `addEventListener(event, handler)`
    for (frame0, handler) in pending_frame_scripts {
        if let Some(acts) = method_actions.get(&handler) {
            let entry = out.frame_actions.entry(frame0).or_default();
            for a in acts {
                if !entry.contains(a) {
                    entry.push(a.clone());
                }
            }
        }
    }

    for (target, ev, handler) in pending_listeners {
        let Some(acts) = method_actions.get(&handler) else {
            continue;
        };
        match ev.as_str() {
            "enter_frame" => out.on_tick.extend(acts.clone()),
            "key_down" => out.on_key_down.extend(acts.clone()),
            "click" | "down" | "up" | "hover_in" | "hover_out" => {
                out.instance_events
                    .entry((target, ev))
                    .or_default()
                    .extend(acts.clone());
            }
            _ => {}
        }
    }

    Some(out)
}

#[derive(Debug, Clone)]
enum SymVal {
    Unknown,
    This,
    Num(f64),
    Bool(bool),
    Str(String),
    Ident(String),
    UrlReq(String),
}

#[derive(Default)]
struct MethodAnalysis {
    actions: Vec<InteractiveAction>,
    listeners: Vec<(String, String, String)>,
    frame_scripts: Vec<(u32, String)>,
    draggables: Vec<String>,
}

fn normalize_as3_event(raw: &str) -> Option<&'static str> {
    let lower = raw.to_ascii_lowercase();
    match lower.as_str() {
        "click" => Some("click"),
        "mousedown" | "mouse_down" => Some("down"),
        "mouseup" | "mouse_up" => Some("up"),
        "rollover" | "roll_over" | "mouseover" | "mouse_over" => Some("hover_in"),
        "rollout" | "roll_out" | "mouseout" | "mouse_out" => Some("hover_out"),
        "enterframe" | "enter_frame" => Some("enter_frame"),
        "keydown" | "key_down" => Some("key_down"),
        _ => None,
    }
}

fn analyze_avm2_method(code: &[u8], cpool: &ConstantPool, fps: f32) -> MethodAnalysis {
    let mut r = AbcReader::new(code);
    let mut stack: Vec<SymVal> = Vec::new();
    let mut out = MethodAnalysis::default();
    let safe_fps = fps.max(1.0);

    while r.remaining() > 0 {
        let Some(op) = r.read_u8() else { break };
        match op {
            // Simple zero-operand opcodes
            0x01 | 0x02 | 0x03 | 0x1D | 0x29 | 0x47 | 0x48 | 0x70 | 0x73 | 0x74 | 0x75 | 0x76
            | 0x82 | 0x85 | 0x90 | 0x91 | 0x93 | 0x96 | 0x97 | 0xA0..=0xB4 | 0xC0..=0xC7 => {
                if op == 0x29 {
                    stack.pop();
                } else if op == 0x47 || op == 0x48 {
                    stack.clear();
                }
            }
            0x20 => stack.push(SymVal::Unknown), // pushnull
            0x21 => stack.push(SymVal::Unknown), // pushundefined
            0x24 => {
                let Some(b) = r.read_u8() else { break };
                stack.push(SymVal::Num((b as i8) as f64));
            }
            0x25 => {
                let Some(v) = r.read_u30() else { break };
                stack.push(SymVal::Num(v as f64));
            }
            0x26 => stack.push(SymVal::Bool(true)),
            0x27 => stack.push(SymVal::Bool(false)),
            0x28 => stack.push(SymVal::Num(f64::NAN)),
            0x2A => {
                if let Some(top) = stack.last().cloned() {
                    stack.push(top);
                }
            }
            0x2B => {
                let n = stack.len();
                if n >= 2 {
                    stack.swap(n - 1, n - 2);
                }
            }
            0x2C => {
                let Some(idx) = r.read_u30() else { break };
                stack.push(SymVal::Str(cpool.string(idx as usize).to_string()));
            }
            0x2D => {
                let Some(idx) = r.read_u30() else { break };
                let v = cpool.ints.get(idx as usize).copied().unwrap_or(0);
                stack.push(SymVal::Num(v as f64));
            }
            0x2E => {
                let Some(idx) = r.read_u30() else { break };
                let v = cpool.uints.get(idx as usize).copied().unwrap_or(0);
                stack.push(SymVal::Num(v as f64));
            }
            0x2F => {
                let Some(idx) = r.read_u30() else { break };
                let v = cpool.doubles.get(idx as usize).copied().unwrap_or(0.0);
                stack.push(SymVal::Num(v));
            }
            0x30 => {
                stack.pop(); // pushscope
            }
            0xD0 => stack.push(SymVal::This), // getlocal_0 (`this`)
            0xD1..=0xD3 => stack.push(SymVal::Unknown),
            0xD4..=0xD7 => {
                stack.pop();
            }
            0x62 | 0x63 | 0x64 | 0x65 => {
                let Some(_) = r.read_u30() else { break };
                if op == 0x62 {
                    stack.push(SymVal::Unknown);
                } else if op == 0x63 {
                    stack.pop();
                }
            }
            // Branching (skip s24 offset)
            0x0C..=0x1A => {
                let Some(_) = r.read_s24() else { break };
            }
            0x1B => {
                // lookupswitch
                let Some(_) = r.read_s24() else { break };
                let Some(cnt) = r.read_u30() else { break };
                for _ in 0..=cnt {
                    if r.read_s24().is_none() {
                        return out;
                    }
                }
            }
            0x5D | 0x5E | 0x60 => {
                // findpropstrict / findproperty / getlex
                let Some(idx) = r.read_u30() else { break };
                let name = cpool.multiname(idx as usize).to_string();
                stack.push(SymVal::Ident(name));
            }
            0x66 => {
                // getproperty
                let Some(idx) = r.read_u30() else { break };
                let prop = cpool.multiname(idx as usize).to_string();
                let _obj = stack.pop();
                stack.push(SymVal::Ident(prop));
            }
            0x61 | 0x68 => {
                // setproperty / initproperty: [obj, value] -> []
                let Some(idx) = r.read_u30() else { break };
                let prop = cpool.multiname(idx as usize);
                let val = stack.pop().unwrap_or(SymVal::Unknown);
                let obj = stack.pop().unwrap_or(SymVal::Unknown);
                if let SymVal::Ident(target) = obj {
                    match (prop, val) {
                        ("visible", SymVal::Bool(vis)) => {
                            out.actions.push(InteractiveAction::SetVisible {
                                layer: target,
                                visible: vis,
                            });
                        }
                        ("alpha", SymVal::Num(a)) => {
                            out.actions.push(InteractiveAction::SetProp {
                                layer: target,
                                prop: "opacity".to_string(),
                                value: Some(a.clamp(0.0, 1.0) as f32),
                                expr: None,
                            });
                        }
                        ("x" | "y" | "rotation", SymVal::Num(n)) => {
                            out.actions.push(InteractiveAction::SetProp {
                                layer: target,
                                prop: prop.to_string(),
                                value: Some(n as f32),
                                expr: None,
                            });
                        }
                        ("scaleX", SymVal::Num(n)) => {
                            out.actions.push(InteractiveAction::SetProp {
                                layer: target,
                                prop: "scale_x".to_string(),
                                value: Some(n as f32),
                                expr: None,
                            });
                        }
                        ("scaleY", SymVal::Num(n)) => {
                            out.actions.push(InteractiveAction::SetProp {
                                layer: target,
                                prop: "scale_y".to_string(),
                                value: Some(n as f32),
                                expr: None,
                            });
                        }
                        _ => {}
                    }
                }
            }
            0x4A => {
                // constructprop (e.g. `new URLRequest("https://...")`)
                let Some(idx) = r.read_u30() else { break };
                let Some(argc) = r.read_u30() else { break };
                let mut args = Vec::with_capacity(argc as usize);
                for _ in 0..argc {
                    args.push(stack.pop().unwrap_or(SymVal::Unknown));
                }
                args.reverse();
                let _obj = stack.pop();
                let cname = cpool.multiname(idx as usize);
                if cname == "URLRequest" {
                    if let Some(SymVal::Str(url)) = args.first() {
                        stack.push(SymVal::UrlReq(url.clone()));
                        continue;
                    }
                }
                stack.push(SymVal::Unknown);
            }
            0x46 | 0x4C | 0x4F => {
                // callproperty / callproplex / callpropvoid
                let Some(idx) = r.read_u30() else { break };
                let Some(argc) = r.read_u30() else { break };
                let mut args = Vec::with_capacity(argc as usize);
                for _ in 0..argc {
                    args.push(stack.pop().unwrap_or(SymVal::Unknown));
                }
                args.reverse();
                let obj = stack.pop().unwrap_or(SymVal::Unknown);
                let method = cpool.multiname(idx as usize);

                match method {
                    "stop" => out.actions.push(InteractiveAction::Stop),
                    "play" => out.actions.push(InteractiveAction::Play),
                    "nextFrame" => out.actions.push(InteractiveAction::NextFrame),
                    "prevFrame" => out.actions.push(InteractiveAction::PrevFrame),
                    "stopAll" | "stopAllSounds" => out.actions.push(InteractiveAction::StopSounds),
                    "gotoAndPlay" => match args.first() {
                        Some(SymVal::Num(f)) if *f >= 1.0 => {
                            out.actions.push(InteractiveAction::GotoAndPlay {
                                label: None,
                                time: Some((*f as f32 - 1.0) / safe_fps),
                            });
                        }
                        Some(SymVal::Str(lbl)) => {
                            out.actions.push(InteractiveAction::GotoAndPlay {
                                label: Some(lbl.clone()),
                                time: None,
                            });
                        }
                        _ => {}
                    },
                    "gotoAndStop" => match args.first() {
                        Some(SymVal::Num(f)) if *f >= 1.0 => {
                            out.actions.push(InteractiveAction::GotoAndStop {
                                label: None,
                                time: Some((*f as f32 - 1.0) / safe_fps),
                            });
                        }
                        Some(SymVal::Str(lbl)) => {
                            out.actions.push(InteractiveAction::GotoAndStop {
                                label: Some(lbl.clone()),
                                time: None,
                            });
                        }
                        _ => {}
                    },
                    "navigateToURL" => match args.first() {
                        Some(SymVal::UrlReq(url)) | Some(SymVal::Str(url)) => {
                            out.actions.push(InteractiveAction::OpenUrl { url: url.clone() });
                        }
                        _ => {}
                    },
                    "startDrag" => {
                        if let SymVal::Ident(target) = obj {
                            out.draggables.push(target);
                        }
                    }
                    "addFrameScript" => {
                        let mut i = 0;
                        while i + 1 < args.len() {
                            if let (SymVal::Num(f0), SymVal::Ident(handler)) =
                                (&args[i], &args[i + 1])
                            {
                                if *f0 >= 0.0 {
                                    out.frame_scripts.push((*f0 as u32, handler.clone()));
                                }
                            }
                            i += 2;
                        }
                    }
                    "addEventListener" if args.len() >= 2 => {
                        let ev_raw = match &args[0] {
                            SymVal::Str(s) | SymVal::Ident(s) => s.as_str(),
                            _ => "",
                        };
                        let handler = match &args[1] {
                            SymVal::Ident(h) => h.clone(),
                            _ => String::new(),
                        };
                        if let (Some(ev_norm), false) = (normalize_as3_event(ev_raw), handler.is_empty()) {
                            let target = match obj {
                                SymVal::Ident(t) => t,
                                _ => "stage".to_string(),
                            };
                            out.listeners.push((target, ev_norm.to_string(), handler));
                        }
                    }
                    _ => {}
                }

                if op != 0x4F {
                    stack.push(SymVal::Unknown);
                }
            }
            0x49 | 0x42 | 0x55 | 0x56 => {
                // constructsuper / construct / newobject / newarray
                let Some(cnt) = r.read_u30() else { break };
                let pop_n = if op == 0x55 { cnt * 2 } else { cnt };
                for _ in 0..pop_n {
                    stack.pop();
                }
                if op != 0x49 {
                    stack.push(SymVal::Unknown);
                }
            }
            0x40 | 0x58 | 0x80 | 0x86 => {
                let Some(_) = r.read_u30() else { break };
                stack.push(SymVal::Unknown);
            }
            0xF0 | 0xF1 => {
                // debugline / debugfile
                let Some(_) = r.read_u30() else { break };
            }
            0xEF => {
                // debug (u8 type, u30 index, u8 reg, u30 extra)
                if r.read_u8().is_none()
                    || r.read_u30().is_none()
                    || r.read_u8().is_none()
                    || r.read_u30().is_none()
                {
                    break;
                }
            }
            _ => {
                // Unknown opcode: stop scanning this method safely without panicking
                break;
            }
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn push_u30(out: &mut Vec<u8>, mut v: u32) {
        loop {
            let mut b = (v & 0x7f) as u8;
            v >>= 7;
            if v != 0 {
                b |= 0x80;
            }
            out.push(b);
            if v == 0 {
                break;
            }
        }
    }

    #[test]
    fn transpiles_as3_do_abc_frame_stop_and_button_click_listener() {
        // Build minimal valid AVM2 ABC v46.16 with:
        // method 0 (`frame1`): stop(); playBtn.addEventListener("click", onPlayClick);
        // method 1 (`onPlayClick`): gotoAndPlay(13); panel.visible = true;
        let mut abc = Vec::new();
        abc.extend_from_slice(&16u16.to_le_bytes()); // minor
        abc.extend_from_slice(&46u16.to_le_bytes()); // major

        push_u30(&mut abc, 0); // ints
        push_u30(&mut abc, 0); // uints
        push_u30(&mut abc, 0); // doubles

        let strs = [
            "frame1",          // 1
            "onPlayClick",     // 2
            "stop",            // 3
            "playBtn",         // 4
            "click",           // 5
            "addEventListener",// 6
            "gotoAndPlay",     // 7
            "panel",           // 8
            "visible",         // 9
            "MainTimeline",    // 10
        ];
        push_u30(&mut abc, (strs.len() + 1) as u32);
        for s in strs {
            push_u30(&mut abc, s.len() as u32);
            abc.extend_from_slice(s.as_bytes());
        }

        // 1 namespace (index 1: public "")
        push_u30(&mut abc, 2);
        abc.push(0x16);
        push_u30(&mut abc, 0);

        push_u30(&mut abc, 0); // ns_sets

        // Multinames 1..=10 matching strings 1..=10
        push_u30(&mut abc, (strs.len() + 1) as u32);
        for i in 1..=strs.len() {
            abc.push(0x07); // QName
            push_u30(&mut abc, 1); // ns
            push_u30(&mut abc, i as u32);
        }

        // 2 methods: 0=`frame1`, 1=`onPlayClick`
        push_u30(&mut abc, 2);
        for name_idx in [1u32, 2u32] {
            push_u30(&mut abc, 0); // param_count
            push_u30(&mut abc, 0); // return_type
            push_u30(&mut abc, name_idx);
            abc.push(0); // flags
        }

        push_u30(&mut abc, 0); // metadata
        push_u30(&mut abc, 0); // classes
        push_u30(&mut abc, 0); // scripts

        // Method bodies (2)
        let mut body0 = Vec::new();
        // findpropstrict stop (3); callpropvoid stop (3), 0
        body0.push(0x5D); push_u30(&mut body0, 3);
        body0.push(0x4F); push_u30(&mut body0, 3); push_u30(&mut body0, 0);
        // getlex playBtn (4); pushstring "click" (5); getlex onPlayClick (2); callpropvoid addEventListener (6), 2
        body0.push(0x60); push_u30(&mut body0, 4);
        body0.push(0x2C); push_u30(&mut body0, 5);
        body0.push(0x60); push_u30(&mut body0, 2);
        body0.push(0x4F); push_u30(&mut body0, 6); push_u30(&mut body0, 2);
        body0.push(0x47); // returnvoid

        let mut body1 = Vec::new();
        // findpropstrict gotoAndPlay (7); pushbyte 13; callpropvoid gotoAndPlay (7), 1
        body1.push(0x5D); push_u30(&mut body1, 7);
        body1.push(0x24); body1.push(13);
        body1.push(0x4F); push_u30(&mut body1, 7); push_u30(&mut body1, 1);
        // getlex panel (8); pushtrue; setproperty visible (9)
        body1.push(0x60); push_u30(&mut body1, 8);
        body1.push(0x26);
        body1.push(0x61); push_u30(&mut body1, 9);
        body1.push(0x47);

        push_u30(&mut abc, 2);
        for (mid, code) in [(0u32, body0), (1u32, body1)] {
            push_u30(&mut abc, mid);
            push_u30(&mut abc, 4);
            push_u30(&mut abc, 1);
            push_u30(&mut abc, 0);
            push_u30(&mut abc, 1);
            push_u30(&mut abc, code.len() as u32);
            abc.extend_from_slice(&code);
            push_u30(&mut abc, 0); // exceptions
            push_u30(&mut abc, 0); // traits
        }

        // Wrap in DoABC2 header (flags=1 + "frame1\0")
        let mut do_abc2 = vec![1, 0, 0, 0];
        do_abc2.extend_from_slice(b"frame1\0");
        do_abc2.extend_from_slice(&abc);

        let res = parse_and_transpile_do_abc(&do_abc2, true, 24.0);
        assert_eq!(res.method_count, 2);
        assert_eq!(res.frame_actions[&0], vec![InteractiveAction::Stop]);
        let click_acts = &res.instance_events[&("playBtn".to_string(), "click".to_string())];
        assert_eq!(click_acts.len(), 2);
        assert_eq!(
            click_acts[0],
            InteractiveAction::GotoAndPlay {
                label: None,
                time: Some(0.5),
            }
        );
        assert_eq!(
            click_acts[1],
            InteractiveAction::SetVisible {
                layer: "panel".to_string(),
                visible: true,
            }
        );
    }
}

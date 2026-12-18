//! VectorFilm Native Action Engine (`VF-Action`) — modern, sandboxed, zero-`eval`
//! event + state-machine + expression + command runtime for interactive vector cinema & games.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Native declarative & programmable action command (JSON-serializable, `VF02`-compatible,
/// zero-`eval` sandboxed, and clean compile target for SWF `DoAction` / `DefineButton2`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum InteractiveAction {
    Play,
    Stop,
    TogglePlay,
    NextFrame,
    PrevFrame,
    StopSounds,
    SetSpeed {
        speed: f32,
    },
    GotoAndPlay {
        #[serde(default)]
        label: Option<String>,
        #[serde(default)]
        time: Option<f32>,
    },
    GotoAndStop {
        #[serde(default)]
        label: Option<String>,
        #[serde(default)]
        time: Option<f32>,
    },
    SetSlot {
        layer: String,
        slot: String,
        variant: String,
    },
    SetVar {
        name: String,
        value: serde_json::Value,
    },
    AddVar {
        name: String,
        delta: f64,
    },
    /// Evaluates a safe sandboxed expression (e.g. `clamp(score + 10, 0, 999)`) into `vars[name]`.
    EvalVar {
        name: String,
        expr: String,
    },
    /// Sets a per-instance private variable on `layer` (supports `"$self"` and `"$other"`).
    SetLocalVar {
        layer: String,
        name: String,
        value: serde_json::Value,
    },
    /// Persists `vars[name]` into browser `localStorage`.
    SaveVar {
        name: String,
        #[serde(default)]
        key: Option<String>,
    },
    /// Restores `vars[name]` from browser `localStorage` (falling back to `default`).
    LoadVar {
        name: String,
        #[serde(default)]
        key: Option<String>,
        #[serde(default)]
        default: Option<serde_json::Value>,
    },
    SetVisible {
        layer: String,
        visible: bool,
    },
    /// Sets or offsets a live runtime transform property (`x`, `y`, `dx`, `dy`, `scale_x`, `scale_y`, `rotation`, `opacity`).
    SetProp {
        layer: String,
        prop: String,
        #[serde(default)]
        value: Option<f32>,
        #[serde(default)]
        expr: Option<String>,
    },
    /// Sets continuous physics velocity (`vx`, `vy` px/s) and optional `gravity` (px/s²) on `layer`.
    SetVelocity {
        layer: String,
        vx: f32,
        vy: f32,
        #[serde(default)]
        gravity: Option<f32>,
    },
    /// Adds an instantaneous velocity impulse (`vx`, `vy` px/s) on `layer` (ideal for jumps/bounces).
    ApplyImpulse {
        layer: String,
        vx: f32,
        vy: f32,
    },
    /// Smoothly tweens a live layer property over `duration` seconds (`linear`, `ease_out`, `ease_in_out`, `back_out`).
    TweenProp {
        layer: String,
        prop: String,
        to: f32,
        #[serde(default = "default_tween_dur")]
        duration: f32,
        #[serde(default = "default_tween_easing")]
        easing: String,
    },
    /// Dynamically spawns a reusable `VectorSymbol` instance on the live stage with optional TTL (seconds).
    Spawn {
        symbol: String,
        id: String,
        #[serde(default)]
        x: f32,
        #[serde(default)]
        y: f32,
        #[serde(default)]
        scale: Option<f32>,
        #[serde(default)]
        ttl: Option<f32>,
    },
    /// Removes a dynamically spawned layer (or hides a static layer).
    Destroy {
        layer: String,
    },
    /// Emits a decoupled custom message on the stage event bus (`on_event`).
    Emit {
        event: String,
        #[serde(default)]
        payload: Option<serde_json::Value>,
    },
    /// Schedules child actions after `delay` seconds.
    After {
        delay: f32,
        actions: Vec<InteractiveAction>,
    },
    /// Runs child actions repeatedly every `interval` seconds under identifier `id`.
    Every {
        id: String,
        interval: f32,
        actions: Vec<InteractiveAction>,
    },
    /// Cancels a running `Every` repeating timer by `id`.
    CancelTimer {
        id: String,
    },
    /// Conditional branching (`condition` or sandboxed `expr`).
    If {
        #[serde(default)]
        condition: Option<ActionCondition>,
        #[serde(default)]
        expr: Option<String>,
        #[serde(default)]
        then_actions: Vec<InteractiveAction>,
        #[serde(default)]
        else_actions: Vec<InteractiveAction>,
    },
    PlaySfx {
        source: String,
        #[serde(default = "default_sfx_vol")]
        volume: f32,
    },
    OpenUrl {
        url: String,
    },
}

fn default_sfx_vol() -> f32 {
    0.75
}

fn default_tween_dur() -> f32 {
    0.35
}

fn default_tween_easing() -> String {
    "ease_out".to_string()
}

/// Optional condition guard (`{ var, eq?, gt?, lt? }`) for state-machine branching.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct ActionCondition {
    pub var: String,
    #[serde(default)]
    pub eq: Option<serde_json::Value>,
    #[serde(default)]
    pub gt: Option<f64>,
    #[serde(default)]
    pub lt: Option<f64>,
}

/// AABB collision trigger between the owning layer and `target` layer ID.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct CollisionTrigger {
    pub target: String,
    #[serde(default = "default_collide_cooldown")]
    pub cooldown: f32,
    #[serde(default)]
    pub actions: Vec<InteractiveAction>,
}

fn default_collide_cooldown() -> f32 {
    0.35
}

/// Keyboard input trigger attached to a shot (`event`: `"down"`, `"up"`, or `"hold"` per-frame).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct KeyTrigger {
    pub key: String,
    #[serde(default = "default_key_event")]
    pub event: String,
    #[serde(default)]
    pub actions: Vec<InteractiveAction>,
}

fn default_key_event() -> String {
    "down".to_string()
}

/// Custom event bus listener attached to a shot (`emit` -> `on_event`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct EventTrigger {
    pub event: String,
    #[serde(default)]
    pub actions: Vec<InteractiveAction>,
}

/// Interactive event & drag/collision bindings on any vector shape, text, or symbol layer.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct LayerInteraction {
    #[serde(default)]
    pub cursor: Option<String>,
    #[serde(default)]
    pub hit_padding: f32,
    #[serde(default)]
    pub draggable: bool,
    #[serde(default)]
    pub drag_bounds: Option<[f32; 4]>,
    #[serde(default)]
    pub on_click: Vec<InteractiveAction>,
    #[serde(default)]
    pub on_press: Vec<InteractiveAction>,
    #[serde(default)]
    pub on_release: Vec<InteractiveAction>,
    #[serde(default)]
    pub on_hover_in: Vec<InteractiveAction>,
    #[serde(default)]
    pub on_hover_out: Vec<InteractiveAction>,
    #[serde(default)]
    pub on_drag_start: Vec<InteractiveAction>,
    #[serde(default)]
    pub on_drag: Vec<InteractiveAction>,
    #[serde(default)]
    pub on_drag_end: Vec<InteractiveAction>,
    #[serde(default)]
    pub on_collide: Vec<CollisionTrigger>,
}

/// Evaluates whether `cond` holds against `vars`.
pub fn eval_condition(cond: &ActionCondition, vars: &HashMap<String, serde_json::Value>) -> bool {
    let val = vars.get(&cond.var);
    if let Some(ref expected) = cond.eq {
        if val != Some(expected) {
            return false;
        }
    }
    if let Some(gt) = cond.gt {
        let num = val.and_then(|v| v.as_f64()).unwrap_or(0.0);
        if !(num > gt) {
            return false;
        }
    }
    if let Some(lt) = cond.lt {
        let num = val.and_then(|v| v.as_f64()).unwrap_or(0.0);
        if !(num < lt) {
            return false;
        }
    }
    true
}

// ============================================================================
// Pure-Rust Zero-`eval` Sandboxed Expression Evaluator
// Supports: numbers, identifiers, + - * / %, ( ), == != < <= > >=, && || !,
// and safe math functions: clamp, min, max, abs, sin, cos, floor, round.
// ============================================================================

#[derive(Debug, Clone, PartialEq)]
enum ExprTok {
    Num(f64),
    Ident(String),
    Op(String),
    LParen,
    RParen,
    Comma,
}

fn tokenize_expr(input: &str) -> Result<Vec<ExprTok>, String> {
    let bytes = input.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
        } else if b.is_ascii_digit() || (b == b'.' && i + 1 < bytes.len() && bytes[i + 1].is_ascii_digit()) {
            let start = i;
            i += 1;
            while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                i += 1;
            }
            let n: f64 = input[start..i]
                .parse()
                .map_err(|_| format!("invalid number '{}'", &input[start..i]))?;
            out.push(ExprTok::Num(n));
        } else if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            i += 1;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            out.push(ExprTok::Ident(input[start..i].to_string()));
        } else if b == b'(' {
            out.push(ExprTok::LParen);
            i += 1;
        } else if b == b')' {
            out.push(ExprTok::RParen);
            i += 1;
        } else if b == b',' {
            out.push(ExprTok::Comma);
            i += 1;
        } else {
            let two = if i + 1 < bytes.len() {
                &input[i..i + 2]
            } else {
                ""
            };
            if matches!(two, "==" | "!=" | "<=" | ">=" | "&&" | "||") {
                out.push(ExprTok::Op(two.to_string()));
                i += 2;
            } else if matches!(b, b'+' | b'-' | b'*' | b'/' | b'%' | b'<' | b'>' | b'!') {
                out.push(ExprTok::Op((b as char).to_string()));
                i += 1;
            } else {
                return Err(format!("unexpected char '{}' in expression", b as char));
            }
        }
    }
    Ok(out)
}

struct ExprParser<'a> {
    toks: &'a [ExprTok],
    pos: usize,
    vars: &'a HashMap<String, f64>,
}

impl<'a> ExprParser<'a> {
    fn peek(&self) -> Option<&ExprTok> {
        self.toks.get(self.pos)
    }

    fn parse_or(&mut self) -> Result<f64, String> {
        let mut lhs = self.parse_and()?;
        while matches!(self.peek(), Some(ExprTok::Op(s)) if s == "||") {
            self.pos += 1;
            let rhs = self.parse_and()?;
            lhs = if lhs != 0.0 || rhs != 0.0 { 1.0 } else { 0.0 };
        }
        Ok(lhs)
    }

    fn parse_and(&mut self) -> Result<f64, String> {
        let mut lhs = self.parse_cmp()?;
        while matches!(self.peek(), Some(ExprTok::Op(s)) if s == "&&") {
            self.pos += 1;
            let rhs = self.parse_cmp()?;
            lhs = if lhs != 0.0 && rhs != 0.0 { 1.0 } else { 0.0 };
        }
        Ok(lhs)
    }

    fn parse_cmp(&mut self) -> Result<f64, String> {
        let mut lhs = self.parse_add()?;
        while let Some(ExprTok::Op(op)) = self.peek().cloned() {
            if !matches!(op.as_str(), "==" | "!=" | "<" | "<=" | ">" | ">=") {
                break;
            }
            self.pos += 1;
            let rhs = self.parse_add()?;
            let b = match op.as_str() {
                "==" => (lhs - rhs).abs() < 1e-6,
                "!=" => (lhs - rhs).abs() >= 1e-6,
                "<" => lhs < rhs,
                "<=" => lhs <= rhs,
                ">" => lhs > rhs,
                ">=" => lhs >= rhs,
                _ => false,
            };
            lhs = if b { 1.0 } else { 0.0 };
        }
        Ok(lhs)
    }

    fn parse_add(&mut self) -> Result<f64, String> {
        let mut lhs = self.parse_mul()?;
        while let Some(ExprTok::Op(op)) = self.peek().cloned() {
            if op != "+" && op != "-" {
                break;
            }
            self.pos += 1;
            let rhs = self.parse_mul()?;
            lhs = if op == "+" { lhs + rhs } else { lhs - rhs };
        }
        Ok(lhs)
    }

    fn parse_mul(&mut self) -> Result<f64, String> {
        let mut lhs = self.parse_unary()?;
        while let Some(ExprTok::Op(op)) = self.peek().cloned() {
            if !matches!(op.as_str(), "*" | "/" | "%") {
                break;
            }
            self.pos += 1;
            let rhs = self.parse_unary()?;
            lhs = match op.as_str() {
                "*" => lhs * rhs,
                "/" => if rhs.abs() < 1e-9 { 0.0 } else { lhs / rhs },
                "%" => if rhs.abs() < 1e-9 { 0.0 } else { lhs % rhs },
                _ => lhs,
            };
        }
        Ok(lhs)
    }

    fn parse_unary(&mut self) -> Result<f64, String> {
        if let Some(ExprTok::Op(op)) = self.peek().cloned() {
            if op == "-" {
                self.pos += 1;
                return Ok(-self.parse_unary()?);
            }
            if op == "!" {
                self.pos += 1;
                return Ok(if self.parse_unary()? == 0.0 { 1.0 } else { 0.0 });
            }
        }
        self.parse_primary()
    }

    fn parse_primary(&mut self) -> Result<f64, String> {
        match self.peek().cloned() {
            Some(ExprTok::Num(n)) => {
                self.pos += 1;
                Ok(n)
            }
            Some(ExprTok::Ident(name)) => {
                self.pos += 1;
                if matches!(self.peek(), Some(ExprTok::LParen)) {
                    self.pos += 1;
                    let mut args = Vec::new();
                    if !matches!(self.peek(), Some(ExprTok::RParen)) {
                        loop {
                            args.push(self.parse_or()?);
                            if matches!(self.peek(), Some(ExprTok::Comma)) {
                                self.pos += 1;
                            } else {
                                break;
                            }
                        }
                    }
                    if !matches!(self.peek(), Some(ExprTok::RParen)) {
                        return Err(format!("expected ')' after function {name}"));
                    }
                    self.pos += 1;
                    let a0 = args.first().copied().unwrap_or(0.0);
                    let a1 = args.get(1).copied().unwrap_or(0.0);
                    let a2 = args.get(2).copied().unwrap_or(1.0);
                    Ok(match name.as_str() {
                        "clamp" => a0.clamp(a1, a2),
                        "min" => a0.min(a1),
                        "max" => a0.max(a1),
                        "abs" => a0.abs(),
                        "sin" => a0.sin(),
                        "cos" => a0.cos(),
                        "floor" => a0.floor(),
                        "round" => a0.round(),
                        _ => 0.0,
                    })
                } else {
                    Ok(match name.as_str() {
                        "true" => 1.0,
                        "false" => 0.0,
                        _ => self.vars.get(&name).copied().unwrap_or(0.0),
                    })
                }
            }
            Some(ExprTok::LParen) => {
                self.pos += 1;
                let v = self.parse_or()?;
                if !matches!(self.peek(), Some(ExprTok::RParen)) {
                    return Err("expected ')'".to_string());
                }
                self.pos += 1;
                Ok(v)
            }
            other => Err(format!("unexpected token {other:?}")),
        }
    }
}

/// Evaluates a sandboxed `VF-Action` numeric/boolean expression against numeric `vars`.
pub fn eval_safe_expr(expr: &str, vars: &HashMap<String, f64>) -> Result<f64, String> {
    let toks = tokenize_expr(expr)?;
    if toks.is_empty() {
        return Ok(0.0);
    }
    let mut p = ExprParser { toks: &toks, pos: 0, vars };
    p.parse_or()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_swf_interactive_actions_and_conditions() {
        let json = r#"{
            "cursor": "pointer",
            "hit_padding": 8,
            "draggable": true,
            "on_click": [
                { "action": "add_var", "name": "score", "delta": 10 },
                { "action": "tween_prop", "layer": "orb", "prop": "scale_x", "to": 1.3, "duration": 0.25 },
                { "action": "spawn", "symbol": "spark", "id": "sp1", "x": 320, "y": 240, "ttl": 0.8 },
                { "action": "emit", "event": "goal_hit" },
                { "action": "goto_and_play", "label": "branch_a" }
            ],
            "on_hover_in": [
                { "action": "set_slot", "layer": "btn_start", "slot": "state", "variant": "over" }
            ]
        }"#;
        let inter: LayerInteraction = serde_json::from_str(json).unwrap();
        assert_eq!(inter.cursor.as_deref(), Some("pointer"));
        assert!(inter.draggable);
        assert_eq!(inter.on_click.len(), 5);
        assert_eq!(inter.on_hover_in.len(), 1);

        let mut vars = HashMap::new();
        vars.insert("score".to_string(), serde_json::json!(15));
        let cond = ActionCondition {
            var: "score".into(),
            eq: None,
            gt: Some(10.0),
            lt: None,
        };
        assert!(eval_condition(&cond, &vars));

        // Test sandboxed expression evaluator (zero eval)
        let mut nvars = HashMap::new();
        nvars.insert("score".to_string(), 95.0);
        nvars.insert("has_key".to_string(), 1.0);
        assert_eq!(eval_safe_expr("clamp(score + 20, 0, 100)", &nvars).unwrap(), 100.0);
        assert_eq!(eval_safe_expr("score >= 90 && has_key == 1", &nvars).unwrap(), 1.0);
        assert_eq!(eval_safe_expr("!(score < 50)", &nvars).unwrap(), 1.0);
    }
}

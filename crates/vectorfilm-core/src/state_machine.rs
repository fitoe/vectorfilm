use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

/// Input parameter driving a Rive-style animation State Machine.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum StateInput {
    Bool {
        name: String,
        #[serde(default)]
        default: bool,
    },
    Number {
        name: String,
        #[serde(default)]
        default: f32,
    },
    Trigger {
        name: String,
    },
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum StateLayerBlend {
    #[default]
    Override,
    Additive,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CompareOp {
    Eq,
    Ne,
    Gt,
    Gte,
    Lt,
    Lte,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TransitionCondition {
    pub input: String,
    pub op: CompareOp,
    pub value: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BlendTreeStop {
    pub threshold: f32,
    #[serde(default)]
    pub props: HashMap<String, f32>,
}

/// 1D Blend Tree driven by a numeric input (e.g., `speed` blending Idle -> Walk -> Run).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BlendTree1D {
    pub input: String,
    pub stops: Vec<BlendTreeStop>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StateNode {
    pub name: String,
    /// Optional layer ID targeted by this state's property overrides / blend tree.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_layer: Option<String>,
    /// Optional `[start_sec, end_sec]` timeline clip range.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_range: Option<[f32; 2]>,
    #[serde(default = "default_true")]
    pub loop_clip: bool,
    #[serde(default = "default_one")]
    pub speed: f32,
    /// Static or target property overrides (`x`, `y`, `scale`, `scale_x`, `scale_y`, `rotation`, `opacity`).
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub props: HashMap<String, f32>,
    /// Optional 1D Blend Tree for continuous input-driven interpolation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blend_tree: Option<BlendTree1D>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StateTransition {
    /// Source state name, or `"*"` for Any-State transition.
    pub from: String,
    pub to: String,
    /// Smooth crossfade duration in seconds.
    #[serde(default = "default_blend_duration")]
    pub blend_duration: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trigger: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conditions: Vec<TransitionCondition>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StateLayer {
    pub name: String,
    pub initial_state: String,
    #[serde(default)]
    pub blend_mode: StateLayerBlend,
    pub states: Vec<StateNode>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub transitions: Vec<StateTransition>,
}

/// Rive-style multi-layer Animation State Machine with smooth crossfade & 1D Blend Trees.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StateMachine {
    pub id: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inputs: Vec<StateInput>,
    pub layers: Vec<StateLayer>,
}

/// Commercial Data Binding: maps external host data paths directly to layer properties.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DataBinding {
    /// Dot-separated path in host data object (e.g. `"player.hp"` or `"score"`).
    pub source: String,
    pub target_layer: String,
    /// Property name: `"text"`, `"x"`, `"y"`, `"scale"`, `"scale_x"`, `"scale_y"`, `"rotation"`, `"opacity"`, `"visible"`.
    pub target_prop: String,
    /// Optional format template for text properties (e.g. `"HP: {}%"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    #[serde(default = "default_one")]
    pub scale: f32,
    #[serde(default)]
    pub offset: f32,
}

fn default_true() -> bool {
    true
}

fn default_one() -> f32 {
    1.0
}

fn default_blend_duration() -> f32 {
    0.2
}

#[derive(Debug, Clone)]
struct LayerRuntimeState {
    current: String,
    previous: Option<String>,
    blend_elapsed: f32,
    blend_duration: f32,
    state_time: f32,
}

/// Deterministic Rust runtime for evaluating a `StateMachine` frame by frame.
#[derive(Debug, Clone)]
pub struct StateMachineRuntime {
    machine: StateMachine,
    values: HashMap<String, f32>,
    triggers: HashMap<String, bool>,
    layer_states: Vec<LayerRuntimeState>,
}

impl StateMachineRuntime {
    pub fn new(machine: StateMachine) -> Self {
        let mut values = HashMap::new();
        for inp in &machine.inputs {
            match inp {
                StateInput::Bool { name, default } => {
                    values.insert(name.clone(), if *default { 1.0 } else { 0.0 });
                }
                StateInput::Number { name, default } => {
                    values.insert(name.clone(), *default);
                }
                StateInput::Trigger { .. } => {}
            }
        }
        let layer_states = machine
            .layers
            .iter()
            .map(|l| LayerRuntimeState {
                current: l.initial_state.clone(),
                previous: None,
                blend_elapsed: 0.0,
                blend_duration: 0.0,
                state_time: 0.0,
            })
            .collect();
        Self {
            machine,
            values,
            triggers: HashMap::new(),
            layer_states,
        }
    }

    pub fn set_bool(&mut self, name: &str, value: bool) {
        self.values.insert(name.to_string(), if value { 1.0 } else { 0.0 });
    }

    pub fn set_number(&mut self, name: &str, value: f32) {
        self.values.insert(name.to_string(), value);
    }

    pub fn fire_trigger(&mut self, name: &str) {
        self.triggers.insert(name.to_string(), true);
    }

    pub fn active_states(&self) -> HashMap<String, String> {
        self.machine
            .layers
            .iter()
            .zip(self.layer_states.iter())
            .map(|(l, s)| (l.name.clone(), s.current.clone()))
            .collect()
    }

    fn eval_conditions(&self, conds: &[TransitionCondition]) -> bool {
        conds.iter().all(|c| {
            let v = self.values.get(&c.input).copied().unwrap_or(0.0);
            match c.op {
                CompareOp::Eq => (v - c.value).abs() < 1e-4,
                CompareOp::Ne => (v - c.value).abs() >= 1e-4,
                CompareOp::Gt => v > c.value,
                CompareOp::Gte => v >= c.value,
                CompareOp::Lt => v < c.value,
                CompareOp::Lte => v <= c.value,
            }
        })
    }

    fn eval_node_props(&self, node: &StateNode) -> HashMap<String, f32> {
        let mut out = node.props.clone();
        if let Some(bt) = &node.blend_tree {
            if !bt.stops.is_empty() {
                let x = self.values.get(&bt.input).copied().unwrap_or(0.0);
                let mut sorted = bt.stops.clone();
                sorted.sort_by(|a, b| a.threshold.total_cmp(&b.threshold));
                if x <= sorted[0].threshold {
                    for (k, v) in &sorted[0].props {
                        out.insert(k.clone(), *v);
                    }
                } else if x >= sorted[sorted.len() - 1].threshold {
                    for (k, v) in &sorted[sorted.len() - 1].props {
                        out.insert(k.clone(), *v);
                    }
                } else {
                    for w in sorted.windows(2) {
                        if x >= w[0].threshold && x <= w[1].threshold {
                            let span = (w[1].threshold - w[0].threshold).max(1e-6);
                            let t = ((x - w[0].threshold) / span).clamp(0.0, 1.0);
                            for (k, v0) in &w[0].props {
                                let v1 = w[1].props.get(k).copied().unwrap_or(*v0);
                                out.insert(k.clone(), v0 + (v1 - v0) * t);
                            }
                            for (k, v1) in &w[1].props {
                                if !w[0].props.contains_key(k) {
                                    out.insert(k.clone(), *v1 * t);
                                }
                            }
                            break;
                        }
                    }
                }
            }
        }
        out
    }

    /// Advance the state machine by `dt` seconds and return resolved per-layer property overrides.
    pub fn step(&mut self, dt: f32) -> HashMap<String, HashMap<String, f32>> {
        let dt = dt.max(0.0);
        let mut result: HashMap<String, HashMap<String, f32>> = HashMap::new();

        for idx in 0..self.machine.layers.len() {
            let layer = &self.machine.layers[idx];
            let cur_name = self.layer_states[idx].current.clone();

            // Check transitions
            let mut matched: Option<(String, f32)> = None;
            for tr in &layer.transitions {
                if tr.from != "*" && tr.from != cur_name {
                    continue;
                }
                if tr.to == cur_name {
                    continue;
                }
                if let Some(ref trig) = tr.trigger {
                    if !self.triggers.get(trig).copied().unwrap_or(false) {
                        continue;
                    }
                }
                if !self.eval_conditions(&tr.conditions) {
                    continue;
                }
                matched = Some((tr.to.clone(), tr.blend_duration.max(0.0)));
                break;
            }

            let (cur_state_name, prev_state_name, blend_elapsed, blend_duration) = {
                let st = &mut self.layer_states[idx];
                if let Some((next_state, blend_dur)) = matched {
                    st.previous = Some(st.current.clone());
                    st.current = next_state;
                    st.blend_elapsed = 0.0;
                    st.blend_duration = blend_dur;
                    st.state_time = 0.0;
                } else {
                    st.state_time += dt;
                    if st.previous.is_some() {
                        st.blend_elapsed += dt;
                        if st.blend_elapsed >= st.blend_duration {
                            st.previous = None;
                        }
                    }
                }
                (
                    st.current.clone(),
                    st.previous.clone(),
                    st.blend_elapsed,
                    st.blend_duration,
                )
            };

            let layer = &self.machine.layers[idx];
            let cur_node = layer.states.iter().find(|s| s.name == cur_state_name);
            let prev_node = prev_state_name
                .as_ref()
                .and_then(|p| layer.states.iter().find(|s| &s.name == p));

            let Some(cur_node) = cur_node else { continue };
            let target = cur_node
                .target_layer
                .clone()
                .unwrap_or_else(|| layer.name.clone());
            let mut props = self.eval_node_props(cur_node);

            if let Some(prev) = prev_node {
                let raw_t = if blend_duration > 1e-5 {
                    (blend_elapsed / blend_duration).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                // Smoothstep crossfade
                let w = raw_t * raw_t * (3.0 - 2.0 * raw_t);
                let prev_props = self.eval_node_props(prev);
                let mut blended = HashMap::new();
                for (k, v1) in &props {
                    let v0 = prev_props.get(k).copied().unwrap_or(*v1);
                    blended.insert(k.clone(), v0 + (v1 - v0) * w);
                }
                for (k, v0) in &prev_props {
                    if !props.contains_key(k) {
                        blended.insert(k.clone(), v0 * (1.0 - w));
                    }
                }
                props = blended;
            }

            let entry = result.entry(target).or_default();
            for (k, v) in props {
                match layer.blend_mode {
                    StateLayerBlend::Override => {
                        entry.insert(k, v);
                    }
                    StateLayerBlend::Additive => {
                        *entry.entry(k).or_insert(0.0) += v;
                    }
                }
            }
        }

        // Triggers are one-shot per step
        self.triggers.clear();
        result
    }
}

/// Resolve a dot-separated path inside a host JSON data object.
pub fn resolve_data_path<'a>(data: &'a Value, path: &str) -> Option<&'a Value> {
    let mut cur = data;
    for seg in path.split('.') {
        cur = cur.get(seg)?;
    }
    Some(cur)
}

/// Evaluate commercial `DataBinding` rules against external host data.
pub fn evaluate_data_bindings(
    bindings: &[DataBinding],
    host_data: &Value,
) -> HashMap<String, HashMap<String, Value>> {
    let mut out: HashMap<String, HashMap<String, Value>> = HashMap::new();
    for b in bindings {
        let Some(raw) = resolve_data_path(host_data, &b.source) else {
            continue;
        };
        let resolved = if b.target_prop == "text" {
            let s = match raw {
                Value::String(s) => s.clone(),
                Value::Number(n) => {
                    let v = n.as_f64().unwrap_or(0.0) * b.scale as f64 + b.offset as f64;
                    if (v - v.round()).abs() < 1e-6 {
                        format!("{}", v.round() as i64)
                    } else {
                        format!("{v:.2}")
                    }
                }
                Value::Bool(v) => v.to_string(),
                other => other.to_string(),
            };
            let formatted = if let Some(ref fmt) = b.format {
                fmt.replace("{}", &s)
            } else {
                s
            };
            Value::String(formatted)
        } else if b.target_prop == "visible" {
            let vis = match raw {
                Value::Bool(v) => *v,
                Value::Number(n) => n.as_f64().unwrap_or(0.0) != 0.0,
                Value::String(s) => !s.is_empty(),
                Value::Null => false,
                _ => true,
            };
            Value::Bool(vis)
        } else if let Some(n) = raw.as_f64() {
            let v = n * b.scale as f64 + b.offset as f64;
            serde_json::json!(v)
        } else {
            raw.clone()
        };

        out.entry(b.target_layer.clone())
            .or_default()
            .insert(b.target_prop.clone(), resolved);
    }
    out
}

/// Lossless schema migration helper (`v0` / legacy -> `vectorfilm.scene/v1` normalized structure).
pub fn migrate_project_json(mut val: Value) -> Result<Value, String> {
    let obj = val
        .as_object_mut()
        .ok_or_else(|| "project root must be a JSON object".to_string())?;
    let schema = obj
        .get("schema")
        .and_then(|s| s.as_str())
        .unwrap_or("vectorfilm.scene/v0")
        .to_string();
    if schema == "vectorfilm.scene/v0" || schema.is_empty() {
        obj.insert("schema".into(), Value::String("vectorfilm.scene/v1".into()));
    }
    obj.entry("assets").or_insert_with(|| Value::Array(Vec::new()));
    obj.entry("audio").or_insert_with(|| Value::Array(Vec::new()));
    obj.entry("symbols").or_insert_with(|| Value::Array(Vec::new()));
    obj.entry("shots").or_insert_with(|| Value::Array(Vec::new()));
    Ok(val)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_machine_crossfades_and_evaluates_blend_tree() {
        let sm = StateMachine {
            id: "hero_sm".into(),
            inputs: vec![
                StateInput::Number {
                    name: "speed".into(),
                    default: 0.0,
                },
                StateInput::Trigger {
                    name: "jump".into(),
                },
            ],
            layers: vec![
                StateLayer {
                    name: "base".into(),
                    initial_state: "locomotion".into(),
                    blend_mode: StateLayerBlend::Override,
                    states: vec![
                        StateNode {
                            name: "locomotion".into(),
                            target_layer: Some("hero".into()),
                            time_range: None,
                            loop_clip: true,
                            speed: 1.0,
                            props: HashMap::new(),
                            blend_tree: Some(BlendTree1D {
                                input: "speed".into(),
                                stops: vec![
                                    BlendTreeStop {
                                        threshold: 0.0,
                                        props: HashMap::from([("rotation".into(), 0.0)]),
                                    },
                                    BlendTreeStop {
                                        threshold: 10.0,
                                        props: HashMap::from([("rotation".into(), 20.0)]),
                                    },
                                ],
                            }),
                        },
                        StateNode {
                            name: "airborne".into(),
                            target_layer: Some("hero".into()),
                            time_range: None,
                            loop_clip: false,
                            speed: 1.0,
                            props: HashMap::from([("y".into(), -80.0), ("rotation".into(), 0.0)]),
                            blend_tree: None,
                        },
                    ],
                    transitions: vec![StateTransition {
                        from: "locomotion".into(),
                        to: "airborne".into(),
                        blend_duration: 0.2,
                        trigger: Some("jump".into()),
                        conditions: vec![],
                    }],
                },
                StateLayer {
                    name: "overlay".into(),
                    initial_state: "wave".into(),
                    blend_mode: StateLayerBlend::Additive,
                    states: vec![StateNode {
                        name: "wave".into(),
                        target_layer: Some("hero".into()),
                        time_range: None,
                        loop_clip: true,
                        speed: 1.0,
                        props: HashMap::from([("rotation".into(), 5.0)]),
                        blend_tree: None,
                    }],
                    transitions: vec![],
                },
            ],
        };

        let mut rt = StateMachineRuntime::new(sm);
        rt.set_number("speed", 5.0);
        let out = rt.step(0.016);
        // BlendTree at speed=5.0 gives rotation=10.0 + additive overlay 5.0 = 15.0
        assert!((out["hero"]["rotation"] - 15.0).abs() < 1e-3);

        rt.fire_trigger("jump");
        let mid = rt.step(0.1);
        assert_eq!(rt.active_states()["base"], "airborne");
        assert!(mid["hero"]["y"] < 0.0);
    }

    #[test]
    fn data_bindings_and_schema_migration_work() {
        let bindings = vec![
            DataBinding {
                source: "player.hp".into(),
                target_layer: "hp_label".into(),
                target_prop: "text".into(),
                format: Some("HP: {}%".into()),
                scale: 100.0,
                offset: 0.0,
            },
            DataBinding {
                source: "player.hp".into(),
                target_layer: "hp_bar".into(),
                target_prop: "scale_x".into(),
                format: None,
                scale: 1.0,
                offset: 0.0,
            },
        ];
        let host = serde_json::json!({ "player": { "hp": 0.75 } });
        let out = evaluate_data_bindings(&bindings, &host);
        assert_eq!(out["hp_label"]["text"], "HP: 75%");
        assert_eq!(out["hp_bar"]["scale_x"], 0.75);

        let migrated = migrate_project_json(serde_json::json!({
            "schema": "vectorfilm.scene/v0",
            "project": "demo",
            "duration": 2.0
        }))
        .unwrap();
        assert_eq!(migrated["schema"], "vectorfilm.scene/v1");
    }
}

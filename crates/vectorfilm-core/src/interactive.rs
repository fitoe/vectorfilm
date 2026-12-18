use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Flash/SWF-grade declarative interactive action (safe, sandboxed, JSON-serializable,
/// 1-to-1 mappable to SWF DoAction / DefineButton2 actions).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum InteractiveAction {
    Play,
    Stop,
    TogglePlay,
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
    SetVisible {
        layer: String,
        visible: bool,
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

/// Optional condition guard (`if: { var, eq?, gt?, lt? }`) for state-machine branching.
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

/// Interactive event bindings on any vector shape, text, or symbol layer (Flash Button / MovieClip model).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct LayerInteraction {
    #[serde(default)]
    pub cursor: Option<String>,
    #[serde(default)]
    pub hit_padding: f32,
    #[serde(default)]
    pub on_click: Vec<InteractiveAction>,
    #[serde(default)]
    pub on_press: Vec<InteractiveAction>,
    #[serde(default)]
    pub on_hover_in: Vec<InteractiveAction>,
    #[serde(default)]
    pub on_hover_out: Vec<InteractiveAction>,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_swf_interactive_actions_and_conditions() {
        let json = r#"{
            "cursor": "pointer",
            "hit_padding": 8,
            "on_click": [
                { "action": "add_var", "name": "score", "delta": 10 },
                { "action": "goto_and_play", "label": "branch_a" }
            ],
            "on_hover_in": [
                { "action": "set_slot", "layer": "btn_start", "slot": "state", "variant": "over" }
            ]
        }"#;
        let inter: LayerInteraction = serde_json::from_str(json).unwrap();
        assert_eq!(inter.cursor.as_deref(), Some("pointer"));
        assert_eq!(inter.on_click.len(), 2);
        assert_eq!(inter.on_hover_in.len(), 1);

        let mut vars = HashMap::new();
        vars.insert("score".to_string(), serde_json::json!(15));
        let cond = ActionCondition { var: "score".into(), eq: None, gt: Some(10.0), lt: None };
        assert!(eval_condition(&cond, &vars));
    }
}

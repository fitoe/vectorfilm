//! Parameterized `.vfpack` component registry + Lamport LWW-CRDT real-time collaboration plugin.
//!
//! 1. `VfPackTemplate`: reusable parameterized UI/character/VFX pack with typed parameter slots
//!    that instantiate directly into native `vectorfilm_core::Project` instances.
//! 2. `CollabDoc`: deterministic, commutative, idempotent LWW-Map CRDT for multi-user
//!    simultaneous scene editing over WebSocket / WebRTC / LAN.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use vectorfilm_core::Project;

/// Parameter definition exposed by a reusable `.vfpack` template.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParamDef {
    pub key: String,
    pub label: String,
    pub default_value: serde_json::Value,
}

/// Reusable parameterized `.vfpack` template bundle.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VfPackTemplate {
    pub id: String,
    pub version: String,
    pub title: String,
    pub params: Vec<ParamDef>,
    pub base_project: Project,
}

impl VfPackTemplate {
    /// Instantiates the template by replacing `{{param_key}}` tokens across the serialized project JSON.
    pub fn instantiate(
        &self,
        overrides: &BTreeMap<String, serde_json::Value>,
    ) -> Result<Project, String> {
        let mut text = serde_json::to_string(&self.base_project).map_err(|e| e.to_string())?;
        for p in &self.params {
            let val = overrides.get(&p.key).unwrap_or(&p.default_value);
            let replacement = match val {
                serde_json::Value::String(s) => s.clone(),
                other => other.to_string(),
            };
            text = text.replace(&format!("{{{{{}}}}}", p.key), &replacement);
        }
        serde_json::from_str(&text).map_err(|e| e.to_string())
    }
}

/// Single Last-Write-Wins entry tagged with a Lamport timestamp and peer ID tie-breaker.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LwwEntry {
    pub lamport: u64,
    pub peer_id: String,
    pub value: serde_json::Value,
}

/// Commutative, associative, idempotent LWW-Map CRDT for real-time multi-user scene editing.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CollabDoc {
    pub clock: u64,
    pub entries: BTreeMap<String, LwwEntry>,
}

impl CollabDoc {
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets a scene property path (e.g. `"shot0.hero.x"`) from a local peer.
    pub fn set(&mut self, peer_id: &str, key: &str, value: serde_json::Value) {
        self.clock += 1;
        self.entries.insert(
            key.to_string(),
            LwwEntry {
                lamport: self.clock,
                peer_id: peer_id.to_string(),
                value,
            },
        );
    }

    /// Merges a remote `CollabDoc` snapshot deterministically.
    pub fn merge(&mut self, remote: &CollabDoc) {
        self.clock = self.clock.max(remote.clock);
        for (k, r_entry) in &remote.entries {
            let should_replace = match self.entries.get(k) {
                None => true,
                Some(l_entry) => {
                    (r_entry.lamport, &r_entry.peer_id) > (l_entry.lamport, &l_entry.peer_id)
                }
            };
            if should_replace {
                self.entries.insert(k.clone(), r_entry.clone());
            }
        }
    }

    pub fn get(&self, key: &str) -> Option<&serde_json::Value> {
        self.entries.get(key).map(|e| &e.value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use vectorfilm_core::Canvas;

    #[test]
    fn vfpack_template_instantiates_with_param_overrides() {
        let base = Project {
            schema: "vectorfilm.scene/v1".into(),
            project: "{{title}}".into(),
            duration: 3.0,
            canvas: Canvas {
                width: 640,
                height: 360,
                background: [15, 23, 42, 255],
            },
            assets: Vec::new(),
            audio: Vec::new(),
            symbols: Vec::new(),
            glyph_fonts: HashMap::new(),
            state_machines: Vec::new(),
            data_bindings: Vec::new(),
            tracks: Vec::new(),
            shots: Vec::new(),
        };
        let tpl = VfPackTemplate {
            id: "ui-button-pack".into(),
            version: "1.0.0".into(),
            title: "Animated Button".into(),
            params: vec![ParamDef {
                key: "title".into(),
                label: "Project Title".into(),
                default_value: serde_json::json!("DefaultBtn"),
            }],
            base_project: base,
        };
        let mut ov = BTreeMap::new();
        ov.insert("title".into(), serde_json::json!("CheckoutCTA"));
        let inst = tpl.instantiate(&ov).expect("instantiate");
        assert_eq!(inst.project, "CheckoutCTA");
    }

    #[test]
    fn crdt_collab_doc_merges_commutatively_across_peers() {
        let mut peer_a = CollabDoc::new();
        let mut peer_b = CollabDoc::new();

        peer_a.set("alice", "hero.x", serde_json::json!(120.0));
        peer_b.set("bob", "hero.x", serde_json::json!(240.0));
        peer_b.set("bob", "hero.y", serde_json::json!(80.0));

        let mut ab = peer_a.clone();
        ab.merge(&peer_b);

        let mut ba = peer_b.clone();
        ba.merge(&peer_a);

        // Both peers converge to identical deterministic state
        assert_eq!(ab.entries, ba.entries);
        // Tie-breaker at lamport=1 picks "bob" > "alice"
        assert_eq!(ab.get("hero.x"), Some(&serde_json::json!(240.0)));
        assert_eq!(ab.get("hero.y"), Some(&serde_json::json!(80.0)));
    }
}

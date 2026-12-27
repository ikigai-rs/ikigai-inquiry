//! The confirmed spam examples: a CHANNEL layer of `inq:SpamExample` entries, read into
//! memory for each pass and compared by a direct scan. There is no vector database and no
//! index beside the channel: the channel is the store.
//!
//! The layers client's `confirm-spam` writes the entries ([`crate::layer::example`]), with
//! the embedding when its mount has an embedder. An entry without one is never compared.
//!
//! Nothing in a channel is edited or removed, so an example is taken back by a later
//! `inq:ExampleWithdrawal` entry naming the same inquiry ([`crate::layer::withdrawal`]). For
//! each inquiry the newest of its entries wins: an example said after a withdrawal counts
//! again, and every example said before one does not. [`load`] and the confirmed view both
//! leave out a withdrawn example.

use std::collections::HashMap;

use base64::Engine;
use ikigai_core::{Invocation, Result};
use serde_json::Value;

use crate::layer::{self, value};

/// One confirmed example. `text` is a stranger's words: compared and shown to the local model
/// as data, never interpreted, and never printed.
#[derive(Clone, PartialEq)]
pub struct SpamExample {
    /// The entry's IRI in the examples channel: the example's id.
    pub id: String,
    /// The inquiry it came from.
    pub inquiry: String,
    /// The site whose form it came from.
    pub site: String,
    /// What the visitor wrote.
    pub text: String,
    /// Its embedding.
    pub vector: Vec<f32>,
    /// The model that made the embedding, as the embedder named it.
    pub model: String,
    /// That model's digest.
    pub digest: String,
    /// A person's word for the kind of spam, if they gave one.
    pub label: Option<String>,
}

impl std::fmt::Debug for SpamExample {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SpamExample")
            .field("id", &self.id)
            .field("inquiry", &self.inquiry)
            .field("model", &self.model)
            .field("digest", &self.digest)
            .field("dimensions", &self.vector.len())
            .finish_non_exhaustive()
    }
}

impl SpamExample {
    /// The example a channel entry is, or `None` when the node is not one, or its embedding
    /// does not decode.
    pub fn from_node(node: &Value) -> Option<SpamExample> {
        if !layer::has_type(node, "SpamExample") {
            return None;
        }
        Some(SpamExample {
            id: node.get("@id")?.as_str()?.to_string(),
            inquiry: value(node, "inquiry")?,
            site: value(node, "site")?,
            text: value(node, "text")?,
            vector: decode(&value(node, "embedding")?)?,
            model: value(node, "embeddingModel")?,
            digest: value(node, "embeddingDigest")?,
            label: value(node, "label"),
        })
    }
}

/// An embedding as the channel stores it: base64 (standard alphabet, padded) of
/// little-endian f32s.
pub fn encode(vector: &[f32]) -> String {
    let bytes: Vec<u8> = vector.iter().flat_map(|x| x.to_le_bytes()).collect();
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

/// The inverse of [`encode`]; `None` for anything that is not whole f32s, or holds a value
/// that is not finite.
pub fn decode(text: &str) -> Option<Vec<f32>> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(text.trim())
        .ok()?;
    if bytes.is_empty() || bytes.len() % 4 != 0 {
        return None;
    }
    let vector: Vec<f32> = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| f32::from_le_bytes(*c))
        .collect();
    vector.iter().all(|x| x.is_finite()).then_some(vector)
}

/// A model name as the embedder compares it: `embeddinggemma` is `embeddinggemma:latest`.
fn model_name(name: &str) -> String {
    let name = name.trim();
    if name.contains(':') {
        name.to_string()
    } else {
        format!("{name}:latest")
    }
}

/// A digest as compared: lowercase, without a `sha256:` prefix.
fn digest(text: &str) -> String {
    let text = text.trim().to_ascii_lowercase();
    text.strip_prefix("sha256:").unwrap_or(&text).to_string()
}

/// Whether two vectors were made by the same model at the same digest: the only vectors that
/// are ever compared.
pub fn same_model(a_model: &str, a_digest: &str, b_model: &str, b_digest: &str) -> bool {
    model_name(a_model) == model_name(b_model) && digest(a_digest) == digest(b_digest)
}

/// The cosine of two vectors of one length; `None` when the lengths differ or either is zero.
pub fn cosine(a: &[f32], b: &[f32]) -> Option<f32> {
    if a.len() != b.len() || a.is_empty() {
        return None;
    }
    let (mut dot, mut na, mut nb) = (0f64, 0f64, 0f64);
    for (x, y) in a.iter().zip(b) {
        let (x, y) = (f64::from(*x), f64::from(*y));
        dot += x * y;
        na += x * x;
        nb += y * y;
    }
    if na == 0.0 || nb == 0.0 {
        return None;
    }
    Some((dot / (na.sqrt() * nb.sqrt())) as f32)
}

/// The examples made by `model` at `digest`, ranked by cosine with `vector`, closest first.
/// An example another model made, or another digest of this one, is never compared.
pub fn nearest<'a>(
    vector: &[f32],
    model: &str,
    digest: &str,
    examples: &'a [SpamExample],
) -> Vec<(f32, &'a SpamExample)> {
    let mut ranked: Vec<(f32, &SpamExample)> = examples
        .iter()
        .filter(|e| same_model(&e.model, &e.digest, model, digest))
        .filter_map(|e| cosine(vector, &e.vector).map(|score| (score, e)))
        .collect();
    ranked.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.id.cmp(&b.1.id)));
    ranked
}

/// Every example in the channel `layer` that is not withdrawn, read into memory.
pub async fn load(inv: &Invocation<'_>, layer: &str) -> Result<Vec<SpamExample>> {
    let nodes = layer::entries(inv, layer).await?;
    let withdrawn = withdrawals(&nodes);
    Ok(nodes
        .iter()
        .filter(|node| !is_withdrawn(node, &withdrawn))
        .filter_map(SpamExample::from_node)
        .collect())
}

/// An entry's place in its channel's feed.
fn seq_of(node: &Value) -> Option<u64> {
    value(node, "seq")?.parse().ok()
}

/// For each inquiry with a withdrawal, the newest withdrawal's place in the feed.
fn withdrawals(nodes: &[Value]) -> HashMap<String, u64> {
    let mut newest: HashMap<String, u64> = HashMap::new();
    for node in nodes.iter().filter(|n| layer::has_type(n, WITHDRAWAL)) {
        if let (Some(inquiry), Some(seq)) = (value(node, "inquiry"), seq_of(node)) {
            let at = newest.entry(inquiry).or_default();
            *at = (*at).max(seq);
        }
    }
    newest
}

/// Whether a withdrawal newer than the example `node` names its inquiry. A node that is not
/// an example, or carries no place in the feed, is never withdrawn by this rule.
fn is_withdrawn(node: &Value, withdrawn: &HashMap<String, u64>) -> bool {
    let (Some(inquiry), Some(seq)) = (value(node, "inquiry"), seq_of(node)) else {
        return false;
    };
    withdrawn.get(&inquiry).is_some_and(|w| *w > seq)
}

/// The class of a withdrawal entry: `inq:ExampleWithdrawal`.
pub const WITHDRAWAL: &str = "ExampleWithdrawal";

/// One confirmed example as the confirmed view reads it: what a person confirmed and when,
/// with or without an embedding. `text` is a stranger's words: shown only escaped, and never
/// printed by `Debug`.
#[derive(Clone, PartialEq, Eq)]
pub struct Confirmed {
    /// The entry's IRI in the examples channel.
    pub entry: String,
    /// The inquiry it came from.
    pub inquiry: String,
    /// The site whose form it came from.
    pub site: String,
    /// What the visitor wrote.
    pub text: String,
    /// When the host stamped the entry: when it was confirmed (`xsd:dateTime`).
    pub created: String,
    /// Its place in the channel's feed.
    pub seq: u64,
}

impl std::fmt::Debug for Confirmed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Confirmed")
            .field("entry", &self.entry)
            .field("inquiry", &self.inquiry)
            .field("seq", &self.seq)
            .finish_non_exhaustive()
    }
}

impl Confirmed {
    /// The example a channel entry is, embedded or not, or `None` when the node is not one.
    /// Unlike [`SpamExample::from_node`] it needs no embedding: every example a mount
    /// without an embedder saved has none.
    pub fn from_node(node: &Value) -> Option<Confirmed> {
        if !layer::has_type(node, "SpamExample") {
            return None;
        }
        Some(Confirmed {
            entry: node.get("@id")?.as_str()?.to_string(),
            inquiry: value(node, "inquiry")?,
            site: value(node, "site")?,
            text: value(node, "text")?,
            created: value(node, "created").unwrap_or_default(),
            seq: seq_of(node)?,
        })
    }
}

/// The confirmed examples in `nodes` (a channel's entries) that count: no withdrawal newer
/// than the example names its inquiry, and only the newest example of each inquiry. Newest
/// first.
pub fn confirmed(nodes: &[Value]) -> Vec<Confirmed> {
    let withdrawn = withdrawals(nodes);
    let mut newest: HashMap<String, Confirmed> = HashMap::new();
    for example in nodes
        .iter()
        .filter(|node| !is_withdrawn(node, &withdrawn))
        .filter_map(Confirmed::from_node)
    {
        match newest.get(&example.inquiry) {
            Some(kept) if kept.seq >= example.seq => {}
            _ => {
                newest.insert(example.inquiry.clone(), example);
            }
        }
    }
    let mut all: Vec<Confirmed> = newest.into_values().collect();
    all.sort_by_key(|e| std::cmp::Reverse(e.seq));
    all
}

/// Every confirmed example in the channel `layer` that counts ([`confirmed`]), newest first.
/// The channel is read in pages of at most 1000 entries, never as one unbounded answer.
pub async fn confirmed_in(inv: &Invocation<'_>, layer: &str) -> Result<Vec<Confirmed>> {
    Ok(confirmed(&layer::entries(inv, layer).await?))
}

/// Whether inquiry `id` has an example in the channel `layer` that counts.
pub async fn is_kept(inv: &Invocation<'_>, layer: &str, id: &str) -> Result<bool> {
    Ok(confirmed_in(inv, layer)
        .await?
        .iter()
        .any(|example| example.inquiry == id))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example(id: &str, vector: Vec<f32>, model: &str, digest: &str) -> SpamExample {
        SpamExample {
            id: id.into(),
            inquiry: id.into(),
            site: "a.example".into(),
            text: "t".into(),
            vector,
            model: model.into(),
            digest: digest.into(),
            label: None,
        }
    }

    #[test]
    fn embeddings_round_trip_as_little_endian_f32() {
        let v = vec![1.0f32, -0.5, 0.25];
        assert_eq!(decode(&encode(&v)), Some(v));
        // 1.0f32 little-endian is 00 00 80 3f.
        assert_eq!(encode(&[1.0]), "AACAPw==");
        assert_eq!(decode("AACA"), None, "three bytes are no f32");
        assert_eq!(decode(&encode(&[f32::NAN])), None);
        assert_eq!(decode("not base64!"), None);
    }

    #[test]
    fn cosine_is_the_angle() {
        assert_eq!(cosine(&[1.0, 0.0], &[2.0, 0.0]), Some(1.0));
        assert_eq!(cosine(&[1.0, 0.0], &[0.0, 3.0]), Some(0.0));
        assert_eq!(cosine(&[1.0, 0.0], &[1.0, 0.0, 0.0]), None);
        assert_eq!(cosine(&[0.0, 0.0], &[1.0, 0.0]), None);
    }

    fn entry(kind: &str, inquiry: &str, seq: u64) -> Value {
        serde_json::json!({
            "@id": format!("urn:layer:inquiry-example-b:entry:{seq}"),
            "@type": kind,
            "inquiry": inquiry,
            "site": "a.example",
            "text": "t",
            "created": "2026-12-27T10:00:00.000Z",
            "seq": seq,
        })
    }

    #[test]
    fn the_newest_entry_of_an_inquiry_wins() {
        let nodes = vec![
            entry("SpamExample", "a", 1),
            entry("SpamExample", "b", 2),
            entry("ExampleWithdrawal", "a", 3),
            entry("SpamExample", "c", 4),
            entry("ExampleWithdrawal", "c", 5),
            // Confirmed again after its withdrawal: it counts again.
            entry("SpamExample", "c", 6),
            // Two examples of one inquiry are one row, the newer.
            entry("SpamExample", "b", 7),
        ];
        let kept: Vec<(String, u64)> = confirmed(&nodes)
            .into_iter()
            .map(|c| (c.inquiry, c.seq))
            .collect();
        assert_eq!(kept, [("b".to_string(), 7), ("c".to_string(), 6)]);
        let withdrawn = withdrawals(&nodes);
        assert!(is_withdrawn(&nodes[0], &withdrawn));
        assert!(!is_withdrawn(&nodes[1], &withdrawn));
        assert!(is_withdrawn(&nodes[3], &withdrawn));
        assert!(!is_withdrawn(&nodes[5], &withdrawn));
    }

    #[test]
    fn an_example_without_an_embedding_is_still_confirmed() {
        let node = entry("SpamExample", "a", 1);
        assert!(SpamExample::from_node(&node).is_none(), "never compared");
        let shown = Confirmed::from_node(&node).unwrap();
        assert_eq!(shown.inquiry, "a");
        assert_eq!(shown.created, "2026-12-27T10:00:00.000Z");
        assert!(!format!("{shown:?}").contains("\"t\""));
    }

    #[test]
    fn vectors_from_another_model_are_never_compared() {
        let examples = vec![
            example("same", vec![0.0, 1.0], "embeddinggemma:latest", "sha256:AB"),
            example("other-model", vec![1.0, 0.0], "nomic-embed-text", "ab"),
            example("other-digest", vec![1.0, 0.0], "embeddinggemma", "cd"),
        ];
        // The other two are identical to the query; only the same model's vector is ranked.
        let ranked = nearest(&[1.0, 0.0], "embeddinggemma", "ab", &examples);
        let ids: Vec<&str> = ranked.iter().map(|(_, e)| e.id.as_str()).collect();
        assert_eq!(ids, ["same"]);
        assert_eq!(ranked[0].0, 0.0);
    }
}

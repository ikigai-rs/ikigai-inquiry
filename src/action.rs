//! The actions: each a Sink, `urn:iki:inquiry:action:name:{action} inquiry=<id>`, run under the
//! caller's own grant.
//!
//! A move is OUT the new copy, THEN TAKE the old one, so a failure between the two leaves the
//! inquiry in both layers, never in neither. A copy's name is fixed by the copy it came from,
//! so a retried action writes the same tuple again (a replay the layer answers the same) and
//! its take is the layer's Conflict. An action on an inquiry another action already took is a
//! Conflict naming who took it, before anything is written. An intent is written only after
//! its take succeeded, so a lost race trains nothing.
//!
//! Confirm as spam keeps the message: it saves the example, OUTs a confirmed copy into the SAME
//! spam layer (named `…:confirmed:{seq}`, apart from any move's name), THEN TAKEs the unconfirmed
//! one, then trains. Its undo on the confirmed view, Not spam, moves the confirmed copy back to
//! the inquiries, trains it as not spam, and then withdraws its example. Each step can be run
//! again: a retry after a stop between any two finishes the rest, saves no second example and
//! writes no second intent.

use std::sync::Arc;

use async_trait::async_trait;
use ikigai_core::{
    ArgSpec, Description, Endpoint, Error, Invocation, ReprType, Representation, Result, Verb,
};

use serde_json::Value;

use crate::example;
use crate::funnel::{self, Embedding};
use crate::layer::{self, Inquiry};
use crate::mount::Mount;
use crate::vocab::is_inquiry_id;

/// The reason a spam copy carries once a person confirmed it as spam (Confirm as spam, or
/// Spam on a held inquiry). Its example is kept, so it is listed on the confirmed view and not
/// on the spam view, and the spam view's actions refuse it as already handled. A spam tuple
/// without it is unconfirmed.
pub const CONFIRMED: &str = "confirmed";

/// One action a person can take on an inquiry. Non-exhaustive: a later minor version may
/// add an action, so a `match` outside this crate needs a wildcard arm.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Action {
    /// Take it from spam: no training, no example.
    Remove,
    /// Out to inquiry, take from spam, and an intent to train it as ham.
    NotSpam,
    /// Add it to the examples channel (embedded, when the mount has an embedder), out a copy
    /// marked confirmed (reason [`CONFIRMED`]) to the same spam layer, take the unconfirmed
    /// one, and an intent to train it as spam.
    ConfirmSpam,
    /// Out to spam, take from inquiry, and an intent to train it as spam.
    FlagSpam,
    /// An intent for the edge to block its sender.
    Block,
    /// An intent for the edge to unblock its sender.
    Unblock,
    /// Mark it handled: take it from inquiry. The view offers the `mailto:` link to write
    /// the reply itself.
    Respond,
    /// Out to inquiry, take from holding, and an intent to train it as ham.
    HeldNotSpam,
    /// Add it to the examples channel (embedded, when the mount has an embedder), out to
    /// spam marked confirmed (reason [`CONFIRMED`]), take from holding, and an intent to
    /// train it as spam.
    HeldSpam,
    /// On the confirmed view: out the confirmed copy to inquiry, take it from spam, an intent
    /// to train it as ham, and a withdrawal of its example.
    ConfirmedNotSpam,
    /// On the confirmed view: take the confirmed copy from spam, so the sender's name and
    /// reply address are gone. The example stays.
    ConfirmedRemove,
}

impl Action {
    /// Every action.
    pub const ALL: [Action; 11] = [
        Action::Remove,
        Action::NotSpam,
        Action::ConfirmSpam,
        Action::FlagSpam,
        Action::Block,
        Action::Unblock,
        Action::Respond,
        Action::HeldNotSpam,
        Action::HeldSpam,
        Action::ConfirmedNotSpam,
        Action::ConfirmedRemove,
    ];

    /// The action's name: the last segment of its IRI and of the path a button posts to.
    pub fn name(self) -> &'static str {
        match self {
            Action::Remove => "remove",
            Action::NotSpam => "not-spam",
            Action::ConfirmSpam => "confirm-spam",
            Action::FlagSpam => "flag-spam",
            Action::Block => "block",
            Action::Unblock => "unblock",
            Action::Respond => "respond",
            Action::HeldNotSpam => "held-not-spam",
            Action::HeldSpam => "held-spam",
            Action::ConfirmedNotSpam => "confirmed-not-spam",
            Action::ConfirmedRemove => "confirmed-remove",
        }
    }

    /// `urn:iki:inquiry:action:name:{name}`.
    pub fn iri(self) -> String {
        format!("urn:iki:inquiry:action:name:{}", self.name())
    }

    fn summary(self) -> &'static str {
        match self {
            Action::Remove => "Takes the inquiry from spam, with no training and no example.",
            Action::NotSpam => {
                "Moves the inquiry from spam to inquiry (out the copy, then take the old), and \
                 writes an intent to train it as ham."
            }
            Action::ConfirmSpam => {
                "Adds the inquiry to the examples channel, embedded by the mount's local \
                 embedder when it has one, keeps the whole message in spam marked confirmed \
                 (out the copy, then take the old), and writes an intent to train it as spam. \
                 Refused as already handled on spam a person already confirmed."
            }
            Action::FlagSpam => {
                "Moves the inquiry from inquiry to spam (out the copy, then take the old), and \
                 writes an intent to train it as spam."
            }
            Action::Block => "Writes an intent for the edge to block the inquiry's sender.",
            Action::Unblock => "Writes an intent for the edge to unblock the inquiry's sender.",
            Action::Respond => {
                "Marks the inquiry handled by taking it from inquiry; the reply itself is \
                 written from the view's mailto: link."
            }
            Action::HeldNotSpam => {
                "Moves the inquiry from holding to inquiry (out the copy, then take the old), and \
                 writes an intent to train it as ham."
            }
            Action::HeldSpam => {
                "Adds the inquiry to the examples channel, moves it from holding to spam marked \
                 confirmed (out the copy, then take the old), and writes an intent to train it \
                 as spam."
            }
            Action::ConfirmedNotSpam => {
                "Moves confirmed spam back to inquiry (out the copy, then take the old), writes \
                 an intent to train it as ham, and then withdraws its example. When the examples \
                 layer refuses the withdrawal, the move and the intent stand and the answer says \
                 so."
            }
            Action::ConfirmedRemove => {
                "Takes confirmed spam's message from spam, so its sender's name and reply \
                 address are gone; its example stays."
            }
        }
    }
}

/// The endpoint of one action under one mount.
pub struct ActionEndpoint {
    action: Action,
    mount: Arc<Mount>,
}

impl ActionEndpoint {
    pub(crate) fn new(action: Action, mount: Arc<Mount>) -> Self {
        Self { action, mount }
    }
}

/// Refuses a request in any verb but `verb`, then a caller other than the mount's acting
/// identity, when it names one.
pub(crate) fn check_acting(mount: &Mount, inv: &Invocation<'_>, verb: Verb) -> Result<()> {
    if inv.request.verb != verb {
        return Err(Error::Unsupported {
            verb: Some(inv.request.verb),
            detail: format!("`{}` answers {verb:?} only", inv.request.target.as_str()),
        });
    }
    match &mount.acting {
        Some(acting) if inv.capability.principal() != Some(acting.as_str()) => Err(Error::Denied(
            format!("this inquiry client acts only as {acting}").into(),
        )),
        _ => Ok(()),
    }
}

fn done(message: String) -> Representation {
    Representation::new(ReprType::new("text/plain"), message.into_bytes())
}

fn is_confirmed(inquiry: &Inquiry) -> bool {
    inquiry.reason.as_deref() == Some(CONFIRMED)
}

/// The pending copy of `id` in `layer`, or why there is none.
async fn pending(inv: &Invocation<'_>, layer: &str, id: &str) -> Result<Inquiry> {
    match layer::find(inv, layer, id).await? {
        Some(found) => Ok(found),
        None => Err(layer::absent(inv, layer, id).await),
    }
}

/// Every pending copy of `id` in `layer`, in feed order.
async fn copies(inv: &Invocation<'_>, layer: &str, id: &str) -> Result<Vec<Inquiry>> {
    Ok(layer::pending(inv, layer)
        .await?
        .into_iter()
        .filter(|i| i.id == id)
        .collect())
}

/// The refusal of a spam view action on an inquiry a person already confirmed: it names who
/// confirmed it when the layer says, and where it is undone.
async fn already_confirmed(inv: &Invocation<'_>, spam: &str, copy: &Inquiry) -> Error {
    let who = layer::attributed(inv, spam, &copy.subject)
        .await
        .ok()
        .flatten()
        .map(|who| format!(" by {who}"))
        .unwrap_or_default();
    Error::Conflict(format!(
        "inquiry {} is already handled: it was confirmed as spam{who} and its example is kept; \
         Not spam on the confirmed spam page undoes it",
        copy.id
    ))
}

/// The unconfirmed spam copy of `id` a spam view action works on. A confirmed copy of the same
/// inquiry makes any other copy part of a confirm that stopped part way: the action is refused
/// as already handled, and only Confirm as spam finishes it.
async fn unconfirmed(inv: &Invocation<'_>, spam: &str, id: &str) -> Result<Inquiry> {
    let all = copies(inv, spam, id).await?;
    if let Some(confirmed) = all.iter().find(|i| is_confirmed(i)) {
        return Err(already_confirmed(inv, spam, confirmed).await);
    }
    match all.into_iter().next() {
        Some(found) => Ok(found),
        None => Err(layer::absent(inv, spam, id).await),
    }
}

/// OUT `tuple`, where a used name is the same tuple already written: a retry, or another
/// person's identical step. Every name this is used for is fixed by the copy it came from.
async fn out_once(inv: &Invocation<'_>, layer: &str, tuple: &Value) -> Result<()> {
    match layer::out(inv, layer, tuple).await {
        Ok(()) | Err(Error::Conflict(_)) => Ok(()),
        Err(e) => Err(e),
    }
}

/// OUT the copy, THEN TAKE the old.
async fn moved(
    inv: &Invocation<'_>,
    from: &str,
    to: &str,
    reason: &str,
    id: &str,
) -> Result<Inquiry> {
    let old = pending(inv, from, id).await?;
    layer::out(inv, to, &layer::copy(to, &old, reason)).await?;
    layer::take(inv, from, &old.subject).await?;
    Ok(old)
}

/// A train intent, named by the copy it is about, so a retry writes the same tuple again.
fn train_tuple(mount: &Mount, intent: &str, about: &Inquiry) -> Value {
    let suffix = format!("m{}", about.seq);
    layer::intent(
        &mount.layers.intents,
        intent,
        &about.id,
        &suffix,
        Some(about),
        true,
    )
}

/// A train intent, named by the copy it is about, so a retry writes the same tuple again.
async fn train(inv: &Invocation<'_>, mount: &Mount, intent: &str, about: &Inquiry) -> Result<()> {
    layer::out(
        inv,
        &mount.layers.intents,
        &train_tuple(mount, intent, about),
    )
    .await
}

/// A block or unblock intent: named by the kernel clock's time, since a sender may be
/// blocked and unblocked again.
async fn block(inv: &Invocation<'_>, mount: &Mount, intent: &str, id: &str) -> Result<()> {
    let now = inv.now().ok_or_else(|| {
        Error::Unavailable("the kernel has no clock, so an intent cannot be named".to_string())
    })?;
    let layers = &mount.layers;
    let mut about = None;
    for name in [&layers.inquiry, &layers.spam, &layers.holding] {
        if let Some(found) = layer::find(inv, name, id).await? {
            about = Some(found);
            break;
        }
    }
    let suffix = format!("t{}", now.as_millis());
    let tuple = layer::intent(&layers.intents, intent, id, &suffix, about.as_ref(), false);
    layer::out(inv, &layers.intents, &tuple).await
}

/// The example's embedding, when the mount has an embedder. A failing embedder fails the
/// action before anything is written, so a person can try again.
async fn embed(inv: &Invocation<'_>, mount: &Mount, text: &str) -> Result<Option<Embedding>> {
    let Some(embedder) = &mount.embedder else {
        return Ok(None);
    };
    funnel::embed_at(inv, embedder, &mount.embed_model, text, None)
        .await
        .map(Some)
}

/// Save `from` as an example, unless its inquiry already has one that counts: a retry after a
/// stop saves no second example.
async fn keep_example(inv: &Invocation<'_>, mount: &Mount, from: &Inquiry) -> Result<()> {
    let examples = &mount.layers.examples;
    if example::is_kept(inv, examples, &from.id).await? {
        return Ok(());
    }
    let embedding = embed(inv, mount, &from.text).await?;
    layer::say(inv, examples, &layer::example(from, embedding.as_ref())).await
}

/// `copy`, read as the tuple numbered `seq` it was made from: what a train intent about that
/// tuple carried, so a retry names and fills the intent the same way.
fn as_of(copy: &Inquiry, seq: u64) -> Inquiry {
    Inquiry {
        seq,
        ..copy.clone()
    }
}

/// Confirm as spam: the example, the confirmed copy, the take, the intent.
async fn confirm_spam(inv: &Invocation<'_>, mount: &Mount, id: &str) -> Result<String> {
    let spam = &mount.layers.spam;
    let all = copies(inv, spam, id).await?;
    let said = format!("Confirmed inquiry {id} as spam and kept it as an example.");
    if let Some(old) = all.iter().find(|i| !is_confirmed(i)) {
        keep_example(inv, mount, old).await?;
        out_once(inv, spam, &layer::confirmed_copy(spam, old)).await?;
        layer::take(inv, spam, &old.subject).await?;
        train(inv, mount, "train-spam", old).await?;
        return Ok(said);
    }
    let Some(confirmed) = all.into_iter().next() else {
        return Err(layer::absent(inv, spam, id).await);
    };
    // Only a confirmed copy is left. When this action made it and stopped before its intent,
    // the intent is the step left; written already (by anyone), the click is a late one.
    if let Some(seq) = layer::copied_from(&confirmed.subject, spam, id, "confirmed") {
        match layer::out(
            inv,
            &mount.layers.intents,
            &train_tuple(mount, "train-spam", &as_of(&confirmed, seq)),
        )
        .await
        {
            Ok(()) => return Ok(said),
            Err(Error::Conflict(_)) => {}
            Err(e) => return Err(e),
        }
    }
    Err(already_confirmed(inv, spam, &confirmed).await)
}

/// The words of a Not spam on confirmed spam whose example could not be withdrawn.
fn not_withdrawn(id: &str) -> String {
    format!(
        "Moved inquiry {id} from confirmed spam to your inquiries and asked to train it as not \
         spam, but its example could not be withdrawn: the examples layer refused it. The \
         example still counts as confirmed spam. Once the layer host has this version's example \
         shapes, Not spam on inquiry {id} again withdraws it."
    )
}

/// Not spam on the confirmed view: out to inquiry, take from spam, the intent, then the
/// withdrawal. After a stop part way, the copy already in inquiry finishes the last two.
async fn confirmed_not_spam(inv: &Invocation<'_>, mount: &Mount, id: &str) -> Result<String> {
    let layers = &mount.layers;
    let all = copies(inv, &layers.spam, id).await?;
    let about = match all.iter().find(|i| is_confirmed(i)) {
        Some(confirmed) => {
            out_once(
                inv,
                &layers.inquiry,
                &layer::copy(&layers.inquiry, confirmed, "not-spam"),
            )
            .await?;
            layer::take(inv, &layers.spam, &confirmed.subject).await?;
            // An unconfirmed copy left by a confirm that stopped part way is the same message.
            for leftover in all.iter().filter(|i| !is_confirmed(i)) {
                match layer::take(inv, &layers.spam, &leftover.subject).await {
                    Ok(_) | Err(Error::Conflict(_)) => {}
                    Err(e) => return Err(e),
                }
            }
            confirmed.clone()
        }
        None => {
            if !all.is_empty() {
                return Err(Error::Conflict(format!(
                    "inquiry {id} is not confirmed spam: Not spam on the spam page moves it"
                )));
            }
            // Moved back already: finish when its example still counts.
            let back = layer::pending(inv, &layers.inquiry)
                .await?
                .into_iter()
                .find_map(|i| {
                    let seq = layer::copied_from(&i.subject, &layers.inquiry, id, "move")?;
                    (i.id == id && i.reason.as_deref() == Some("not-spam")).then(|| as_of(&i, seq))
                });
            match back {
                Some(back) if example::is_kept(inv, &layers.examples, id).await? => back,
                _ => return Err(layer::absent(inv, &layers.spam, id).await),
            }
        }
    };
    out_once(
        inv,
        &layers.intents,
        &train_tuple(mount, "train-ham", &about),
    )
    .await?;
    if !example::is_kept(inv, &layers.examples, id).await? {
        return Ok(format!(
            "Moved inquiry {id} from confirmed spam to your inquiries; it had no example to \
             withdraw."
        ));
    }
    // The host refuses a withdrawal until its copy of the example shapes has the class: the
    // move and the intent stand, and the answer says what is left.
    if layer::say(inv, &layers.examples, &layer::withdrawal(id))
        .await
        .is_err()
    {
        return Ok(not_withdrawn(id));
    }
    Ok(format!(
        "Moved inquiry {id} from confirmed spam to your inquiries and withdrew its example."
    ))
}

/// Remove on the confirmed view: every pending copy of the message taken from spam.
async fn confirmed_remove(inv: &Invocation<'_>, mount: &Mount, id: &str) -> Result<String> {
    let spam = &mount.layers.spam;
    let all = copies(inv, spam, id).await?;
    if !all.iter().any(is_confirmed) {
        return Err(if all.is_empty() {
            layer::absent(inv, spam, id).await
        } else {
            Error::Conflict(format!(
                "inquiry {id} is not confirmed spam: Remove on the spam page takes it"
            ))
        });
    }
    // The confirmed copy first: a stop after it leaves nothing on the confirmed view to act on
    // but the example, and a leftover is taken on the next try of any confirmed action.
    let mut ordered: Vec<&Inquiry> = all.iter().filter(|i| is_confirmed(i)).collect();
    ordered.extend(all.iter().filter(|i| !is_confirmed(i)));
    for (n, copy) in ordered.into_iter().enumerate() {
        match layer::take(inv, spam, &copy.subject).await {
            Ok(_) => {}
            Err(Error::Conflict(_)) if n > 0 => {}
            Err(e) => return Err(e),
        }
    }
    Ok(format!(
        "Removed the message of inquiry {id} from spam: its sender's name and reply address \
         are gone. Its example is still kept as confirmed spam."
    ))
}

#[async_trait]
impl Endpoint for ActionEndpoint {
    async fn invoke(&self, inv: &Invocation<'_>) -> Result<Representation> {
        check_acting(&self.mount, inv, Verb::Sink)?;
        let id = inv.inline_str("inquiry")?;
        if !is_inquiry_id(id) {
            return Err(Error::InvalidArgument {
                name: "inquiry".to_string(),
                detail: "not an inquiry id: a letter or digit, then up to 63 letters, digits, \
                         dots, underscores or hyphens"
                    .to_string(),
            });
        }
        let mount = &self.mount;
        let layers = &mount.layers;
        let message = match self.action {
            Action::Remove => {
                let old = unconfirmed(inv, &layers.spam, id).await?;
                layer::take(inv, &layers.spam, &old.subject).await?;
                format!("Removed inquiry {id} from spam.")
            }
            Action::NotSpam => {
                let old = unconfirmed(inv, &layers.spam, id).await?;
                layer::out(
                    inv,
                    &layers.inquiry,
                    &layer::copy(&layers.inquiry, &old, "not-spam"),
                )
                .await?;
                layer::take(inv, &layers.spam, &old.subject).await?;
                train(inv, mount, "train-ham", &old).await?;
                format!("Moved inquiry {id} from spam to your inquiries.")
            }
            Action::ConfirmSpam => confirm_spam(inv, mount, id).await?,
            Action::FlagSpam => {
                let old = moved(inv, &layers.inquiry, &layers.spam, "flagged", id).await?;
                train(inv, mount, "train-spam", &old).await?;
                format!("Moved inquiry {id} to spam.")
            }
            Action::Block => {
                block(inv, mount, "block", id).await?;
                format!("Asked to block the sender of inquiry {id}.")
            }
            Action::Unblock => {
                block(inv, mount, "unblock", id).await?;
                format!("Asked to unblock the sender of inquiry {id}.")
            }
            Action::Respond => {
                let old = pending(inv, &layers.inquiry, id).await?;
                layer::take(inv, &layers.inquiry, &old.subject).await?;
                format!("Marked inquiry {id} handled.")
            }
            Action::HeldNotSpam => {
                let old = moved(inv, &layers.holding, &layers.inquiry, "not-spam", id).await?;
                train(inv, mount, "train-ham", &old).await?;
                format!("Moved inquiry {id} from not yet judged to your inquiries.")
            }
            Action::HeldSpam => {
                let old = pending(inv, &layers.holding, id).await?;
                keep_example(inv, mount, &old).await?;
                let old = moved(inv, &layers.holding, &layers.spam, CONFIRMED, id).await?;
                train(inv, mount, "train-spam", &old).await?;
                format!("Moved inquiry {id} from not yet judged to spam and kept it as an example.")
            }
            Action::ConfirmedNotSpam => confirmed_not_spam(inv, mount, id).await?,
            Action::ConfirmedRemove => confirmed_remove(inv, mount, id).await?,
        };
        Ok(done(message))
    }

    fn name(&self) -> &str {
        match self.action {
            Action::Remove => "inquiry-remove",
            Action::NotSpam => "inquiry-not-spam",
            Action::ConfirmSpam => "inquiry-confirm-spam",
            Action::FlagSpam => "inquiry-flag-spam",
            Action::Block => "inquiry-block",
            Action::Unblock => "inquiry-unblock",
            Action::Respond => "inquiry-respond",
            Action::HeldNotSpam => "inquiry-held-not-spam",
            Action::HeldSpam => "inquiry-held-spam",
            Action::ConfirmedNotSpam => "inquiry-confirmed-not-spam",
            Action::ConfirmedRemove => "inquiry-confirmed-remove",
        }
    }

    fn describe(&self) -> Description {
        Description::new(self.name())
            .title(format!("Inquiry: {}", self.action.name()))
            .summary(self.action.summary())
            .verb(Verb::Sink)
            .input(ArgSpec::new("inquiry").summary("the inquiry's id"))
            .output("text/plain")
    }
}

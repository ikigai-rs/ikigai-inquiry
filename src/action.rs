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
//! No take happens unless a copy of the message is known to be PENDING elsewhere, or a person
//! asked for the message to be removed: a used name says only that a copy was written once, and
//! the host answers a replayed write the same even after its tuple was taken. So the confirm and
//! confirmed-view moves read their copy back as pending first, and write it again under a new
//! name (`…:r{n}`) when the first was taken since.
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
    /// On the confirmed view: take the confirmed copy (and a stopped confirm's own leftover)
    /// from spam. The example stays. The answer says whether another copy of the message is
    /// still pending, and where; the layer host keeps a receipt of what was taken.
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
            Action::Remove => {
                "Takes the inquiry from spam, with no training and no example. The layer host \
                 keeps a receipt of the taken tuple until the spam layer's retain expires it."
            }
            Action::NotSpam => {
                "Moves the inquiry from spam to inquiry (out the copy, then take the old), \
                 writes an intent to train it as ham, and withdraws an example of it that still \
                 counts."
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
                "Moves the inquiry from holding to inquiry (out the copy, then take the old), \
                 writes an intent to train it as ham, and withdraws an example of it that still \
                 counts."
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
                 so; posted again for a message moved back, handled or not, whose example still \
                 counts, it finishes the withdrawal (the view's Withdraw the example)."
            }
            Action::ConfirmedRemove => {
                "Takes confirmed spam's message from spam, so no page shows its sender's name \
                 or reply address; its example stays. The layer host keeps a receipt of the \
                 taken tuple, name and address included, until the spam layer's retain expires \
                 it, and forever without one."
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

/// The first source copy and the others present at the start of an action.
struct Source {
    first: Inquiry,
    extra: std::vec::IntoIter<Inquiry>,
}

impl Source {
    fn new(copies: Vec<Inquiry>) -> Option<Self> {
        let mut copies = copies.into_iter();
        Some(Self {
            first: copies.next()?,
            extra: copies,
        })
    }
}

async fn pending(inv: &Invocation<'_>, layer: &str, id: &str) -> Result<Source> {
    match Source::new(copies(inv, layer, id).await?) {
        Some(source) => Ok(source),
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
async fn unconfirmed(inv: &Invocation<'_>, spam: &str, id: &str) -> Result<Source> {
    let source = pending(inv, spam, id).await?;
    let mut all = std::iter::once(&source.first).chain(source.extra.as_slice());
    if let Some(confirmed) = all.find(|i| is_confirmed(i)) {
        return Err(already_confirmed(inv, spam, confirmed).await);
    }
    Ok(source)
}

/// OUT `tuple`, where a used name is the same tuple already written: a retry, or another
/// person's identical step. Every name this is used for is fixed by the copy it came from.
/// For intents only: a used name for a copy of a message may be one taken since.
async fn out_once(inv: &Invocation<'_>, layer: &str, tuple: &Value) -> Result<()> {
    match layer::out(inv, layer, tuple).await {
        Ok(()) | Err(Error::Conflict(_)) => Ok(()),
        Err(e) => Err(e),
    }
}

/// How many names [`out_pending`] tries for one copy before it gives up.
const AGAIN: u32 = 32;

/// OUT the copy `tuple` of a message so that it is known to be PENDING in `layer` before
/// anything takes its source. A used name whose tuple is still pending is the same copy (a
/// retry); a used name whose tuple was taken since says only that a copy was written once, so
/// the copy is written again under the next name ([`layer::again`]).
async fn out_pending(inv: &Invocation<'_>, layer: &str, tuple: &Value) -> Result<String> {
    let first = tuple["@id"].as_str().unwrap_or_default().to_string();
    let mut tuple = tuple.clone();
    for n in 0..=AGAIN {
        let name = if n == 0 {
            first.clone()
        } else {
            layer::again(&first, n)
        };
        tuple["@id"] = Value::String(name.clone());
        // The host answers a replay of the same tuple as it answered the first write, even
        // when that tuple was taken since: only a pending read says the copy is there.
        match layer::out(inv, layer, &tuple).await {
            Ok(()) | Err(Error::Conflict(_)) => {
                if layer::is_pending(inv, layer, &name).await? {
                    return Ok(name);
                }
            }
            Err(e) => return Err(e),
        }
    }
    Err(Error::Conflict(format!(
        "a copy of this inquiry was written to layer `{layer}` and taken {AGAIN} times; \
         nothing was taken"
    )))
}

/// The unconfirmed copy a stopped Confirm as spam left beside `confirmed`: the one whose place
/// in the feed is the one in the confirmed copy's name. Any other copy, such as one a person
/// flagged since, is not it.
fn leftover<'a>(spam: &str, all: &'a [Inquiry], confirmed: &Inquiry) -> Option<&'a Inquiry> {
    let seq = layer::copied_from(&confirmed.subject, spam, &confirmed.id, "confirmed")?;
    all.iter().find(|i| !is_confirmed(i) && i.seq == seq)
}

/// Take `copy` from `layer`, where a Conflict means someone took it already.
async fn take_if_there(inv: &Invocation<'_>, layer: &str, copy: &Inquiry) -> Result<()> {
    match layer::take(inv, layer, &copy.subject).await {
        Ok(_) | Err(Error::Conflict(_)) => Ok(()),
        Err(e) => Err(e),
    }
}

/// Take only the copies read before the action wrote anything. A later copy belongs to
/// another action. On a move, after taking the first copy, check the exact destination
/// before each extra take and stop if it is gone.
async fn take_copies(
    inv: &Invocation<'_>,
    layer: &str,
    source: Source,
    destination: Option<(&str, &str)>,
) -> Result<Inquiry> {
    layer::take(inv, layer, &source.first.subject).await?;
    for copy in source.extra {
        if let Some((to, name)) = destination {
            if !layer::is_pending(inv, to, name).await? {
                break;
            }
        }
        take_if_there(inv, layer, &copy).await?;
    }
    Ok(source.first)
}

/// What became of a live example when its message was marked not spam.
enum Withdrawn {
    /// No example of the inquiry counts.
    NoExample,
    /// A withdrawal was said.
    Done,
    /// The examples layer refused the withdrawal: its host's copy of the example shapes has
    /// no withdrawal class yet.
    Refused,
    /// The person may not write to the examples layer.
    NotAllowed,
    /// Anything else: the layer could not be reached, or failed.
    Failed,
    /// The examples could not be read, so whether one counts is not known.
    Unchecked,
}

/// Withdraw the example of `id` when one counts. The move and the intent before it stand
/// whatever this answers.
/// It never fails: it runs after a take, and a failure to read the examples is words too.
async fn withdraw(inv: &Invocation<'_>, mount: &Mount, id: &str) -> Withdrawn {
    let examples = &mount.layers.examples;
    match example::is_kept(inv, examples, id).await {
        Ok(true) => {}
        Ok(false) => return Withdrawn::NoExample,
        Err(_) => return Withdrawn::Unchecked,
    }
    match layer::say(inv, examples, &layer::withdrawal(id)).await {
        Ok(()) => Withdrawn::Done,
        Err(Error::InvalidArgument { .. }) => Withdrawn::Refused,
        Err(Error::Denied(_)) => Withdrawn::NotAllowed,
        Err(_) => Withdrawn::Failed,
    }
}

/// Why an example could not be withdrawn, in words.
fn why_not(outcome: &Withdrawn) -> &'static str {
    match outcome {
        Withdrawn::Refused => {
            "the examples layer refused it, because its host does not have this version's \
             example shapes yet"
        }
        Withdrawn::NotAllowed => "you may not write to the examples layer",
        _ => "the examples layer answered an error",
    }
}

/// The words after a move back about its example, `moved` being what was done.
fn withdrawn_words(id: &str, moved: &str, outcome: Withdrawn) -> String {
    match outcome {
        Withdrawn::NoExample => return format!("{moved}."),
        Withdrawn::Done => return format!("{moved} and withdrew its example."),
        Withdrawn::Unchecked => {
            return format!(
                "{moved}. The move stands, but its example could not be checked: the examples \
                 layer could not be read. If inquiry {id} is listed on the confirmed spam page, \
                 Withdraw the example in its row stops it counting."
            )
        }
        _ => {}
    }
    let why = why_not(&outcome);
    format!(
        "{moved}, but its example could not be withdrawn: {why}. The example still counts as \
         confirmed spam. Withdraw the example, on the confirmed spam page in the row of \
         inquiry {id}, finishes it."
    )
}

/// The answer of Withdraw the example: Not spam on the confirmed view posted again for a message
/// moved back earlier, which only finishes the withdrawal.
fn withdrew_words(id: &str, outcome: Withdrawn) -> String {
    let moved = "The message was moved back earlier";
    match outcome {
        Withdrawn::Done => format!("Withdrew the example of inquiry {id}. {moved}."),
        Withdrawn::NoExample => {
            format!("No example of inquiry {id} counts any more, so none was withdrawn. {moved}.")
        }
        Withdrawn::Unchecked => format!(
            "The example of inquiry {id} could not be checked: the examples layer could not be \
             read. Nothing was withdrawn. {moved}."
        ),
        other => format!(
            "The example of inquiry {id} could not be withdrawn: {}. It still counts as \
             confirmed spam. {moved}.",
            why_not(&other)
        ),
    }
}

/// OUT the copy, THEN TAKE the old.
async fn moved(
    inv: &Invocation<'_>,
    from: &str,
    to: &str,
    reason: &str,
    source: Source,
) -> Result<Inquiry> {
    // Known pending before the take: a copy's name is a place in the feed of the layer it came
    // from, so the same name can be used again by a copy from another layer, taken since.
    let name = out_pending(inv, to, &layer::copy(to, &source.first, reason)).await?;
    take_copies(inv, from, source, Some((to, &name))).await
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
/// Written after a take, so a used name (a retry, or another person's same step) is the same
/// intent already written and never turns the answer into an error.
async fn train(inv: &Invocation<'_>, mount: &Mount, intent: &str, about: &Inquiry) -> Result<()> {
    out_once(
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
    let (confirmed, unconfirmed): (Vec<_>, Vec<_>) = all.into_iter().partition(is_confirmed);
    if let Some(source) = Source::new(unconfirmed) {
        keep_example(inv, mount, &source.first).await?;
        let name = out_pending(inv, spam, &layer::confirmed_copy(spam, &source.first)).await?;
        let old = take_copies(inv, spam, source, Some((spam, &name))).await?;
        train(inv, mount, "train-spam", &old).await?;
        return Ok(said);
    }
    let Some(confirmed) = confirmed.into_iter().next() else {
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

/// The copy of `id` that a Not spam moved back to `inquiry` after `since` (when the example
/// that counts was saved), pending or since marked handled, read as the confirmed copy it came
/// from; the newest when there are several. A copy older than the example is an earlier move
/// of the same message, not the undo of this example.
async fn moved_back(
    inv: &Invocation<'_>,
    inquiry: &str,
    id: &str,
    since: &str,
) -> Result<Option<Inquiry>> {
    Ok(layer::made_since(inv, inquiry, id, "move", since)
        .await?
        .iter()
        .rev()
        .find_map(|i| {
            let seq = layer::copied_from(&i.subject, inquiry, id, "move")?;
            (i.reason.as_deref() == Some("not-spam")).then(|| as_of(i, seq))
        }))
}

/// Not spam on the confirmed view: out to inquiry (known pending), take the confirm's own
/// leftover, take the confirmed copy, the intent, then the withdrawal. After a stop part way,
/// or when only the withdrawal is left (the message moved back, handled or not, and its example
/// still counting), the same action finishes the rest; the view offers it as Withdraw the
/// example then.
async fn confirmed_not_spam(inv: &Invocation<'_>, mount: &Mount, id: &str) -> Result<String> {
    let layers = &mount.layers;
    let all = copies(inv, &layers.spam, id).await?;
    let about = match all.iter().find(|i| is_confirmed(i)) {
        Some(confirmed) => {
            out_pending(
                inv,
                &layers.inquiry,
                &layer::copy(&layers.inquiry, confirmed, "not-spam"),
            )
            .await?;
            if let Some(left) = leftover(&layers.spam, &all, confirmed) {
                take_if_there(inv, &layers.spam, left).await?;
            }
            layer::take(inv, &layers.spam, &confirmed.subject).await?;
            confirmed.clone()
        }
        None => {
            if !all.is_empty() {
                return Err(Error::Conflict(format!(
                    "inquiry {id} is not confirmed spam: Not spam on the spam page moves it"
                )));
            }
            // Moved back already, after the example that counts was saved: finish it.
            let live = example::confirmed_in(inv, &layers.examples)
                .await?
                .into_iter()
                .find(|e| e.inquiry == id);
            let back = match &live {
                Some(e) => moved_back(inv, &layers.inquiry, id, &e.created).await?,
                None => None,
            };
            let Some(back) = back else {
                return Err(layer::absent(inv, &layers.spam, id).await);
            };
            out_once(
                inv,
                &layers.intents,
                &train_tuple(mount, "train-ham", &back),
            )
            .await?;
            return Ok(withdrew_words(id, withdraw(inv, mount, id).await));
        }
    };
    out_once(
        inv,
        &layers.intents,
        &train_tuple(mount, "train-ham", &about),
    )
    .await?;
    let outcome = withdraw(inv, mount, id).await;
    Ok(withdrawn_words(
        id,
        &format!("Moved inquiry {id} from confirmed spam to your inquiries"),
        outcome,
    ))
}

/// Remove on the confirmed view: the confirm's own leftover first, then the confirmed copy. A
/// stop between the two leaves the confirmed copy on the confirmed view, where Remove again
/// finishes; no state is left where only an unconfirmed copy stands for a Remove.
async fn confirmed_remove(inv: &Invocation<'_>, mount: &Mount, id: &str) -> Result<String> {
    let spam = &mount.layers.spam;
    let all = copies(inv, spam, id).await?;
    let Some(confirmed) = all.iter().find(|i| is_confirmed(i)) else {
        return Err(if all.is_empty() {
            layer::absent(inv, spam, id).await
        } else {
            Error::Conflict(format!(
                "inquiry {id} is not confirmed spam: Remove on the spam page takes it"
            ))
        });
    };
    if let Some(left) = leftover(spam, &all, confirmed) {
        take_if_there(inv, spam, left).await?;
    }
    layer::take(inv, spam, &confirmed.subject).await?;
    let taken = format!(
        "Took the confirmed copy of inquiry {id} out of spam. The layer host still keeps a \
         receipt of what was taken, name and address included, until the spam layer's retain \
         setting expires it, and forever when the layer has none. Its example is still kept as \
         confirmed spam."
    );
    // Another copy of the message may be pending (a held-spam or a move stopped before its
    // take): say where, and never that the name and address are gone. Read after the take, so a
    // failed read is words too.
    let layers = &mount.layers;
    let mut elsewhere = Vec::new();
    let mut unknown = false;
    for (layer, page) in [
        (&layers.inquiry, "in your inquiries"),
        (
            &layers.holding,
            "under Not yet judged on the inquiries page",
        ),
        (&layers.spam, "on the spam page"),
    ] {
        match layer::find(inv, layer, id).await {
            Ok(Some(_)) => elsewhere.push(page),
            Ok(None) => {}
            Err(_) => unknown = true,
        }
    }
    Ok(if !elsewhere.is_empty() {
        format!(
            "{taken} Another copy of the message, its name and reply address included, is still \
             pending: {}. Act on it there.",
            elsewhere.join(", and ")
        )
    } else if unknown {
        format!(
            "{taken} Whether another copy of the message is pending could not be checked: a \
             layer could not be read."
        )
    } else {
        format!("{taken} No other copy of the message is pending, so no page shows its sender's name or reply address.")
    })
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
                let source = unconfirmed(inv, &layers.spam, id).await?;
                take_copies(inv, &layers.spam, source, None).await?;
                format!("Removed inquiry {id} from spam.")
            }
            Action::NotSpam => {
                let source = unconfirmed(inv, &layers.spam, id).await?;
                let old = moved(inv, &layers.spam, &layers.inquiry, "not-spam", source).await?;
                train(inv, mount, "train-ham", &old).await?;
                // A Confirm as spam that stopped after its example leaves one counting.
                let outcome = withdraw(inv, mount, id).await;
                withdrawn_words(
                    id,
                    &format!("Moved inquiry {id} from spam to your inquiries"),
                    outcome,
                )
            }
            Action::ConfirmSpam => confirm_spam(inv, mount, id).await?,
            Action::FlagSpam => {
                let source = pending(inv, &layers.inquiry, id).await?;
                let old = moved(inv, &layers.inquiry, &layers.spam, "flagged", source).await?;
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
                let source = pending(inv, &layers.inquiry, id).await?;
                take_copies(inv, &layers.inquiry, source, None).await?;
                format!("Marked inquiry {id} handled.")
            }
            Action::HeldNotSpam => {
                let source = pending(inv, &layers.holding, id).await?;
                let old = moved(inv, &layers.holding, &layers.inquiry, "not-spam", source).await?;
                train(inv, mount, "train-ham", &old).await?;
                // A Spam on it that stopped after its example leaves one counting.
                let outcome = withdraw(inv, mount, id).await;
                withdrawn_words(
                    id,
                    &format!("Moved inquiry {id} from not yet judged to your inquiries"),
                    outcome,
                )
            }
            Action::HeldSpam => {
                let source = pending(inv, &layers.holding, id).await?;
                keep_example(inv, mount, &source.first).await?;
                let old = moved(inv, &layers.holding, &layers.spam, CONFIRMED, source).await?;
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

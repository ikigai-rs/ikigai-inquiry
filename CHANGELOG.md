# Changelog

## 0.5.1

Upgrade: nothing to do. No stored shape, name, route or grant changes.

- Show one row per inquiry on each page, even after an interrupted action leaves copies.
  Actions take only the copies they saw at the start. Moves check that the destination copy
  is still pending before taking each extra copy. Confirmed page actions continue to take
  only the confirmed copy and its own leftover.

## 0.5.0

**Breaking for a host.** Confirm as spam now keeps the whole message, so a host must serve the
new confirmed view and route its two actions before it upgrades: see "Upgrade, for this part"
below. The template `spam-row-confirmed` is gone, and `Action::ALL` and `View::ALL` are longer
arrays.

- The spam view lists every UTC day with spam waiting, newest first, under the previous and
  next links: each day a link with its count in words ("2026-12-23: 6 waiting"), at
  `Mount::spam_view_path` like the day links, the day shown marked `aria-current="page"`. The
  list is in a disclosure whose summary is the total ("115 waiting on 34 days"), open when the
  day shown has no spam; with nothing waiting on any day the view says so in one sentence and
  draws no list. The view still reads the spam layer the same number of times per request (3
  with spam on the day shown, 1 without), whatever the number of days.
- A data resource `urn:iki:inquiry:data:spam:date`: one row per UTC day with spam waiting,
  newest first, with `day` and `count`.
- Two templates, `spam-day` and `spam-day-current` (rendered at `…-rendered`).

Upgrade: additive. No persisted shape and no grant changes: the list comes from the same read
of the spam layer the view already makes, so a grant that showed the spam view still does.

### Confirmed spam, readable, with a way to undo (ledger #5296)

- A third view, `urn:iki:inquiry:view:name:confirmed` (`View::Confirmed`,
  `ikigai_inquiry::CONFIRMED_VIEW`): what a person confirmed as spam, read from the examples
  channel (an example without an embedding included), newest first, 50 to a page
  (`before=` / `after=`, with "Newer confirmed spam, 1 to 50" and "Older confirmed spam, 51 to
  100" links), each with its excerpt as the heading, its site, when it was confirmed and its
  full message in a disclosure. No embedding, model name or digest is drawn. While the message
  is kept, the row shows the name and reply address given and offers Not spam, Remove and Block
  sender; an inquiry is one row however many copies or examples it has.
- `Mount::confirmed_view_path`: where the host serves the confirmed view. With it and
  `Mount::spam_view_path` both set, the two views link to each other.
- **Confirm as spam keeps the message.** It saves the example and trains as before, and leaves
  the whole message in the spam layer marked `confirmed` (`action::CONFIRMED`), named
  `…:inquiry:id:{id}:confirmed:{seq}`, the sender's name and reply address included. Every step
  can run again after a stop: no second example, no second intent, and the message is never
  lost.
- The spam view, its list of days, its counts and its data resources leave confirmed spam out:
  it is not waiting. The `spam-row-confirmed` template and its rendered part are gone, and so
  is the "a person confirmed it as spam" row of the reason table.
- Two actions for the confirmed view: `confirmed-not-spam` (`Action::ConfirmedNotSpam`) moves
  the message back to the inquiries with its reply address, trains it as not spam, and then
  withdraws its example; `confirmed-remove` (`Action::ConfirmedRemove`) takes the confirmed copy
  out of spam and keeps the example; its answer says whether another copy of the message is still
  pending, and where, and that the layer host keeps a receipt of what was taken. `not-spam`, `remove` and
  `confirm-spam` on confirmed spam are refused as already handled, naming who confirmed it.
- A withdrawal is a new `inq:ExampleWithdrawal` entry in the examples channel (shape
  `urn:iki:inquiry:shape:name:example-withdrawal`, the inquiry's id and the host's stamps, in
  the vocabulary and the context). `example::load` and the confirmed view leave out a withdrawn
  example; for each inquiry the newest entry wins, so one confirmed again counts again.
- The airlock now trains a confirmed spam from its kept copy (every field it was scored with),
  as it already did for Not spam and Move to spam; it falls back to the intent's text once the
  copy is removed.
- `Action::ALL` is now `[Action; 11]` and `View::ALL` `[View; 3]`.
- No action takes the last pending copy of a message unless a person asked to remove it: a move
  reads its new copy back as pending before it takes the old (the host answers a replayed write
  the same even when its tuple was taken since), and writes the copy again under `…:r{n}` when
  the name was used and taken. Not spam and Remove on the confirmed page take only the stopped
  confirm's own leftover, first. Not spam on the spam page and `held-not-spam` withdraw an
  example that still counts. A moved message whose example still counts keeps its row, handled
  or not, with "Withdraw the example"; a confirmed copy with no example counting is listed with
  its actions. Names, addresses and sites inside a sentence are wrapped in `<bdi>`.
- Every move of a message (`flag-spam`, `not-spam`, `held-not-spam`, `held-spam`) reads its new
  copy back as pending before its take, as the confirmed page's moves already did: a copy is
  named by a place in the feed of the layer it came from, so held-not-spam, flag-spam and
  not-spam could all name a copy `…:move:1`, and the third took the last copy.
- "Moved back" on the confirmed page and in Withdraw the example counts only a copy the host
  stamped at or after the example that counts; an earlier move of the same message is not its
  undo. A message flagged back to spam since says "Waiting on the spam page again, where its
  actions are." and offers no button (template `confirmed-row-waiting`).
- After its take no step turns an answer into an error: a used intent name is the intent
  already written, and examples that cannot be read are words ("The move stands, but its
  example could not be checked").
- Withdraw the example answers in its own words: "Withdrew the example of inquiry s1. The
  message was moved back earlier.", or why it could not.

Upgrade, for this part:

- **Retention.** A confirmed spam's sender name and reply address now stay in the spam layer
  until a person removes them (Remove, or Not spam, on the confirmed page). Nothing removes them
  by age. Remove does not erase them: the layer host keeps a receipt of every taken tuple, name,
  address and text included, until the layer's `retain` expires it, and forever without
  `retain`. Set `retain` on the spam and inquiry layers to erase them. Say so to whoever the
  deployment answers to before upgrading.
- **A host that names its views** must add `View::Confirmed` and route the two new actions,
  `confirmed-not-spam` and `confirmed-remove`. Otherwise confirmed messages are kept, names and
  addresses included, with no page showing them.
- **Deploy with it:** `layers/example.shapes.ttl` (the withdrawal shape),
  `layers/inquiry.context.jsonld` (the `ExampleWithdrawal` term), `layers/inquiry.shapes.ttl`
  (comments only) and the vocabulary at `/ns/inquiry` (`src/vocabulary.ttl`). Until the host has
  the new example shapes it refuses a withdrawal, and Not spam on the confirmed page says so in
  its answer; post it again once the shapes are deployed.
- **Grants:** Confirm as spam needs `out` on spam and `read` on examples (new); the confirmed
  view needs `read` on examples and spam, and `read` on inquiry when a row has no kept message;
  `confirmed-not-spam` needs `out` on inquiry, `take` on spam, `out` on intents, and `read` and
  `say` on examples; `confirmed-remove` needs `take` on spam. Held Spam now reads examples too.
- **Persisted data:** the spam layer may now hold copies named `…:confirmed:{seq}`; the
  examples channel may hold `inq:ExampleWithdrawal` entries, which an older reader of the
  channel skips (it reads `inq:SpamExample` only) and so keeps comparing a withdrawn example.
  Examples confirmed before the upgrade have no kept message: their rows show the text, say no
  reply address was kept, and offer no actions.
- A host that matched `Action` or `View` exhaustively already needed a wildcard arm (both are
  `#[non_exhaustive]`); one that bound `spam-row-confirmed` itself must drop it.

## 0.4.0

**Breaking.** `Action` gained the variants `HeldNotSpam` and `HeldSpam`, and `Action` was an
exhaustive enum, so an exhaustive `match` on it outside this crate no longer compiles. `Action`
and `View` are now `#[non_exhaustive]`: a `match` outside this crate needs a wildcard arm, and
a later action or view is additive (a minor version) instead of breaking.

- The pending view lists held inquiries in a "Not yet judged" section, with the actions
  `held-not-spam` (Not spam) and `held-spam` (Spam), and a data resource
  `urn:iki:inquiry:data:held:site:{key}`.
- Spam on a held inquiry is confirmed spam: its spam copy carries the reason `confirmed`
  (`action::CONFIRMED`), which the spam view labels "a person confirmed it as spam". The view
  offers Not spam, Remove and Block sender on it but not Confirm as spam, and a Confirm as spam
  on it is refused as already handled (`Conflict`), with no second example.
- A spam row carries the full message in a disclosure.
- Builds for wasm32 again on a fresh resolve (getrandom 0.4 with `wasm_js`).
- The spam view links to the previous and next day, at `Mount::spam_view_path` when the host
  sets it (`{path}?day=…`), relative (`?day=…`) when it does not. Set it when the host also
  renders the view at another URL, such as the answer to an action's POST.
- The spam view fills its rows through two new templates, `spam-row` and
  `spam-row-confirmed` (rendered at `…-rendered`); `spam-body` now holds the two tables only.
  The `item` data rows gained a `confirmed` field (`yes` or `no`).

Upgrade: no persisted shape changes, except that a spam tuple may now carry the reason
`confirmed`; an older tuple without it reads as unconfirmed. Grants: the held actions need
`take` on the holding layer. The pending view now READS the holding layer, so a person whose
grant lacks `read` on holding gets an error for the whole pending page, not a page without
the held section: grant it before upgrading.

## 0.3.0

- Moved to ikigai-core 0.5.7 and updated the related ikigai dependencies.

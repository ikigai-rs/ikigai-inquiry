# Changelog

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

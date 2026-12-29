# Accessibility

What `ikigai-inquiry` emits that people read, and how to report a barrier. It is not a
conformance claim. Adapted from the
[ACCESSIBILITY.md template](https://github.com/mgifford/ACCESSIBILITY.md) (MIT).

| Field | Value |
|---|---|
| Target | WCAG 2.2 Level AA, for any page that presents this repository's output: the layers client's three views and its action messages, the holding stage's answer, and the edge's plain-text answers |
| Status | Evaluation in progress. No conformance claim. |
| Owner | the maintainers of this repository |
| Report a barrier | [a GitHub issue](https://github.com/ikigai-rs/ikigai-inquiry/issues/new?labels=accessibility) with the `accessibility` label; anything security-sensitive through [private vulnerability reporting](https://github.com/ikigai-rs/ikigai-inquiry/security/advisories/new) |
| Last reviewed | 2026-12-27 |

## What it emits that people read

Three parts: the layers client (`src/view.rs`, `src/action.rs`), the holding stage
(`src/holding.rs`) and the edge half (`src/endpoints.rs`).

### The layers client

| Output | Where | What a person reads |
|---|---|---|
| The pending inquiries | `urn:iki:inquiry:view:name:pending`, a whole HTML page | a count, then a section per site, each inquiry newest first: an excerpt as its heading, when it arrived, the reply address, the full message behind a disclosure, a reply link, and buttons; then, when any are held, a "Not yet judged" section (its own heading, a sub-section per site) with the same fields and the buttons Not spam and Spam |
| The day's spam | `urn:iki:inquiry:view:name:spam`, a whole HTML page | a count, two tables (arrivals by site, by what sent them to spam), then each arrival: an excerpt as its heading, site, reason in words ("a person confirmed it as spam" for one a person marked Spam while it was not yet judged), time, the full message behind a disclosure, and buttons. Spam a person confirmed is not listed or counted here: it is on the confirmed page. Above them a "Days" navigation with links "Previous day, {day}" and "Next day, {day}" (no Next on today), at the host's spam view path when the mount names one; under it a "Days with spam waiting" navigation: a disclosure whose summary is the total in words ("115 waiting on 34 days"), open when the day shown has no spam and closed otherwise, holding one link per day with spam waiting, newest first, with the date and the count in words ("2026-12-23: 6 waiting"), the day shown marked `aria-current="page"`; with nothing waiting on any day, the sentence "No spam is waiting on any day." and no list; the heading names the day shown |
| Confirmed spam | `urn:iki:inquiry:view:name:confirmed`, a whole HTML page | a count in words ("120 inquiries confirmed as spam. Showing 1 to 50, newest first."), a "Pages" navigation with "Newer confirmed spam, 1 to 50" and "Older confirmed spam, 101 to 120" (only the ones that lead somewhere), then each row, newest first: its excerpt as its heading (`<h2>`), the site, "Confirmed as spam" and when, then one sentence of what is kept: "Name given: … Reply address: …" with the buttons Not spam, Remove and Block sender while the message is kept; "No reply address was kept: only the text of the example is." with no buttons when it was removed or confirmed before this version; "Marked not spam and moved back to your inquiries, but its example could not be withdrawn, so it still counts as confirmed spam. Withdraw the example stops it counting and leaves the message where it is." with the one button "Withdraw the example" when the withdrawal did not happen, whether or not the inquiry was since marked handled (only a move back after the example was saved counts); "Waiting on the spam page again, where its actions are. Its example still counts as confirmed spam; Not spam there withdraws it." with no buttons when the message was flagged back to spam since. Above the rows, when spam holds a confirmed copy whose example no longer counts: "N inquiries kept in spam as confirmed, with no example counting:" then one row each (excerpt heading, "Site: …. Received …. Kept in spam as confirmed, but no example of it counts as confirmed spam.", name and reply address, the full message, and Not spam, Remove and Block sender). Every name, reply address and site inside a sentence is in its own `<bdi>`, so a direction control in it cannot reorder the words around it. The full message is behind a disclosure. The page links repeat after the rows ("Pages, again"). With nothing confirmed: "Nothing is confirmed as spam." When the host sets both view paths, the spam page and this one carry an "Other spam pages" navigation with one link in words ("Spam you confirmed", "Spam waiting, by day") |
| An action's answer | `urn:iki:inquiry:action:name:{action}`, one line of `text/plain` | what was done, for example "Moved inquiry a1 from spam to your inquiries." The confirmed page's actions answer "Moved inquiry s1 from confirmed spam to your inquiries and withdrew its example.", "Took the confirmed copy of inquiry s1 out of spam. The layer host still keeps a receipt of what was taken, name and address included, until the spam layer's retain setting expires it, and forever when the layer has none. Its example is still kept as confirmed spam." followed by one sentence of what is left: "No other copy of the message is pending, so no page shows its sender's name or reply address.", or "Another copy of the message, its name and reply address included, is still pending: under Not yet judged on the inquiries page. Act on it there." (or "in your inquiries", "on the spam page"); Withdraw the example answers "Withdrew the example of inquiry s1. The message was moved back earlier." or "The example of inquiry s1 could not be withdrawn: {why}. It still counts as confirmed spam. The message was moved back earlier."; a move whose examples could not be read answers "… The move stands, but its example could not be checked: the examples layer could not be read. If inquiry s1 is listed on the confirmed spam page, Withdraw the example in its row stops it counting."; or, when the example could not be withdrawn, a sentence that says the move stands, why in words ("the examples layer refused it, because its host does not have this version's example shapes yet" only when the host refused; "you may not write to the examples layer"; "the examples layer answered an error"), that the example still counts, and that "Withdraw the example" on the confirmed spam page finishes it. Not spam on the spam page and on a held inquiry end "and withdrew its example." when they withdrew one. A refusal is the kernel's typed error; an action of the spam page on confirmed spam says it is "already handled", who confirmed it, and that Not spam on the confirmed spam page undoes it. |

The views carry no inline style (a strict CSP refuses one); the host styles
`.inquiry-message` with `white-space: pre-line` so a message keeps its line breaks.
`templates_carry_no_inline_style` in `src/view.rs` checks every template.

Buttons post by default to `/inquiry/action/name/{action}`. The templates and rendered
parts share `urn:iki:inquiry:template:name:{name}`; their data comes from
`urn:iki:inquiry:data:pending:site:{key}` (a hex-encoded site) and
`urn:iki:inquiry:data:spam:date:{day}:part:{part}` (`site`, `reason`, `item`) and
`urn:iki:inquiry:data:spam:date` (`day`, `count`: the days with spam waiting, which carry no
word an inquiry or its sender wrote).
An invalid spam part names these three choices in its error sentence.

Layer names in answers are `inquiry-{owner}`, `inquiry-spam-{owner}`,
`inquiry-hold-{owner}`, `inquiry-example-{owner}` and `inquiry-intent-{owner}`.
Owners of 9–12 characters use the shorter shared prefix `inq-` so every name fits the
host's 24-character limit. Invalid owners are refused with words describing the accepted
length and characters; longer identities need explicit layer names. Inquiry subjects in
answers use `urn:layer:{layer}:inquiry:id:{id}` and moved copies add `:move:{seq}`.
`tests/naming.rs` checks the names and owner length limits; `tests/views.rs` checks the
keyed data resources, named templates, form targets and removal of old aliases.

Copies of the same inquiry are represented by one row per page; the inquiries page gives a
pending copy precedence over a held copy. Counts describe the rows shown.

#### The rules the views follow

- **Meaning in words.** Every button and link says what it does in words ("Mark handled",
  "Move to spam", "Block sender", "Not spam", "Confirm as spam", "Remove", "Write a reply",
  "Older confirmed spam, 51 to 100"). A confirmed row without buttons says why in a sentence,
  so their absence is never the only sign.
  Nothing is carried by color, icon or position alone; the pages ship no styles and no script.
- **Structure to navigate by.** `lang="en"`, a `<title>`, one `<main>` and one `<h1>`; an
  `<h2>` per site (or per summary table) and an `<h3>` per inquiry, never skipping a level (on
  the confirmed page, with no sections, an `<h2>` per row);
  each inquiry an `<article>` labelled by its heading, in an ordered list; the actions of
  one inquiry a labelled group.
- **Repeated controls tell themselves apart.** Every inquiry has the same buttons, so each
  button and the reply link is described by its inquiry's heading (`aria-describedby`):
  "Mark handled" is announced with the excerpt it acts on.
- **Tables.** Column and row headers are `<th>` with `scope`; each table is labelled by
  its section heading.
- **Times.** Shown as `2026-11-14 09:30 UTC` and given machine-readable in `<time datetime>`.
- **A stranger's text stays text.** It reaches a page only through `$h{…}` (HTML-escaped).
  An excerpt is one line the module writes itself, at most 100 characters, with line breaks,
  controls and invisible direction marks removed. The full message keeps its line breaks
  and is a direction isolate (`dir="auto"`), so a right-to-left override in it cannot
  reorder the page around it.
- **A reply link only to a plain address.** An address that is not one plain
  `local@domain` is shown as text, and the link says in words that it cannot be used.
- **Where you are, in words.** In the list of days with spam waiting, the day shown is
  marked `aria-current="page"`, so a screen reader announces it as the current page; its
  state (open or closed) is the native `<details>`, which browsers expose to assistive technology as
  expanded or collapsed, and its summary says the total ("115 waiting on 34 days") either
  way. It is closed when the day shown has spam, so a long list (100 days or more) does not
  stand between the links and the day's arrivals, and open when the day shown has none, so
  the way to a day that has some is in view.
- **Empty states in words**: "No inquiries are waiting.", "No spam arrived on
  2026-11-14 that is still waiting.", "No spam is waiting on any day." and "Nothing is
  confirmed as spam."
- **A long list in pages, said in words.** The confirmed page shows at most 50 rows; the links
  to the other pages say which rows they hold, and repeat after the last row so a keyboard or
  screen reader user at the end of the list does not travel back up to go on. The two
  navigations have different names ("Pages", "Pages, again").
- Every button is a real `<button>` in a `<form method="post">`, so it works from the
  keyboard and without script.

#### How it is tested

`tests/views.rs` renders both views against a real layer host and, on every page, parses it
as XML (well-formedness) and checks: `lang`, a non-empty `<title>`, one `<main>`, one `<h1>`,
no skipped heading level, unique ids, every `aria-labelledby` and `aria-describedby` naming
an element that exists, every button and link having words, every form posting, every
`<th>` having a `scope`. It also checks that hostile text (markup, quotes, a template
marker, a right-to-left override, an address built to break out of an attribute) reaches
the page only escaped. For the spam view's list of days it checks the exact words of the
total and of each link, the singular ("1 waiting on 1 day"), that only the day shown is
`aria-current="page"`, that the disclosure is open exactly when the day shown has no spam,
the sentence when nothing waits, the link path with and without the mount's view path, a
store of 105 arrivals, and that no text, site, address or id of an inquiry reaches the list.
`tests/confirmed.rs` renders the confirmed page against a real layer host and runs the same
structural checks on every page it draws; it checks the exact words of the count, the page
links (with and without the mount's path) and each kind of row, that a row without a kept
message has no buttons and says why, that hostile text is escaped and an excerpt has no
direction override, that no embedding, model name or digest reaches the page, and the links
between the spam and confirmed pages. `tests/actions.rs` and `tests/confirmed.rs` pin each
action's message.

#### Not yet known

No screen reader, magnifier or voice-control user has used these pages, and no automated
WCAG engine (axe, for example) has run on them: the checks above are structural. Contrast
and focus visibility belong to the host's styles, since these pages ship none. Times are in
UTC, not the reader's zone. On the confirmed page, the row numbers a page link names are
counted when the page is drawn: spam confirmed or withdrawn in between shifts them.

### The holding stage

The **holding stage's answer** (`urn:iki:inquiry:stage:name:holding`,
`src/holding.rs`), plain text that a worker's log or a terminal shows after each pass. It binds
no page.

- **What it says.** One line per tuple the pass handled, then one closing sentence of counts:
  how many inquiries were sent on, finished from the worker's receipts, left for a later pass,
  taken first by another worker, and taken but not yet sent on. A line names the tuple's
  subject, the layer it went to and why, in words (`sent to inquiry-spam-b (confirmed example <…>,
  score 0.994)`, `unjudged, the local model failed`), never by a symbol, color or position
  alone. Counts agree in number (`1 inquiry`, `2 inquiries`).
- **What it never says.** An inquiry's text, or anything else a visitor wrote. An answer is
  safe to read aloud or to paste into a public issue.
- **Errors** are the kernel's typed errors with a sentence that names the argument and what to
  give instead (`min-age`: a whole number of seconds).
- **Tested** by `tests/holding.rs`, which reads the answers' words (and that the text is never
  in them). It has not been tried with a screen reader; it is plain text with no layout.

### The edge's answers

No pages. The edge half's doors answer short plain-text lines (`text/plain; charset=utf-8`),
which a person reads in a terminal or a client shows; each also answers the same as JSON
(`as=application/json`) for programs, and a client builds its own page from that.

| Door | Text answer |
|---|---|
| `urn:iki:inquiry:route` | `<class> <layer> <tuple>` (e.g. `ham inquiry-brian urn:layer:inquiry-brian:inquiry:id:…`), or `blocked` |
| `urn:iki:inquiry:sender-key` | the key, 64 hex digits |
| `urn:iki:inquiry:block:key:{key}` | Exists: `blocked`; Source: `key`, `scope`, `label`, `created`, `expires` lines; Delete: `lifted <key>` or `no block on <key>` |
| `urn:iki:inquiry:apply` | one line per intent it took: `trained <ham or spam> (<added, moved or unchanged>) <inquiry>`, `untrained <inquiry>`, `blocked <scope> <key> until <time>`, `lifted <key>`, `no block on <key>`, or `skipped <intent> <inquiry>: <why>`; `no intents pending` when there were none |
| `urn:iki:inquiry:count:date:{date}` | `date <date>`, then `site <site> blocked <n>` and `site <site> layer <layer> <n>` lines |
| `urn:iki:inquiry:count:kind:confusion:date:{date}` | `date <date>`, then `<class> <label> <n>` lines |
| any door | a refusal: the kernel's error kind and one English sentence naming the argument and what it accepts (e.g. `a site is 1 to 64 lowercase letters, …`) |

The rules they follow: meaning is in words, never in color, layout or a symbol alone; each line
starts with the word that says what it is; times are ISO 8601 in UTC
(`2026-12-14T18:23:56.789Z`), dates `YYYY-MM-DD`; no line depends on the one before it to be
understood. Tested: `tests/edge.rs` asserts the exact text of the answers above.

Not yet known: how the answers read through a screen reader (not tested with one); they are
English only; a 64-digit key is long to listen to, and a client should offer to copy it rather
than read it out.

This file grows with the code: each change that adds output people read adds it here, with the
rules it follows, how it is tested, and what is not yet known.

## Contributing

Read this file before adding or changing any output people read: messages, pages, terminal
text. Add that output to this file in the same pull request, keep meaning in words, and say in
the pull request what was tested, with what, and what was not.

## Reporting a barrier

[Open an issue](https://github.com/ikigai-rs/ikigai-inquiry/issues/new?labels=accessibility)
with the `accessibility` label (the link sets it when GitHub lets you add labels; otherwise a
maintainer adds it): what you were doing, what happened, and your tools and any assistive
technology, if you are comfortable sharing them. Anything security-sensitive goes through
[private vulnerability reporting](https://github.com/ikigai-rs/ikigai-inquiry/security/advisories/new).
**We acknowledge a report within 7 days**, and promise nothing further.

## Change history

| Date | Change |
|---|---|
| 2026-11-14 | First version. |
| 2026-11-14 | The layers client: the pending and spam views, and the action messages. |
| 2026-11-14 | The holding stage's text answer. |
| 2026-11-14 | The edge half's text answers. |
| 2026-11-14 | Singular, type-first layer and resource names with named keys. |
| 2026-11-16 | No inline style in the views; the full message's line breaks come from the host's `.inquiry-message` rule. |
| 2026-12-10 | "Not yet judged" section with Not spam and Spam; full message on spam rows; day links on the spam view (at the host's view path when set); confirmed spam reads "a person confirmed it as spam" and offers no second "Confirm as spam"; the refusal of one says "already handled". |
| 2026-12-27 | The spam view's list of days with spam waiting: a disclosure with the total as its summary, a link per day with its count in words, the day shown marked current, and the empty state in a sentence. |
| 2026-12-27 | The confirmed spam page: rows newest first, 50 to a page with links in words, what is kept said in a sentence, buttons only while the message is kept; links between the spam and confirmed pages; the confirmed page's action answers, including the one that says an example could not be withdrawn. Confirmed spam leaves the spam page. Second rework: the "Waiting on the spam page again" row; Remove says what is still pending; Withdraw the example's own answer; "could not be checked" answers. |

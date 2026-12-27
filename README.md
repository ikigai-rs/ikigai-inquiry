# ikigai-inquiry

Inquiries from public contact forms, as [ikigai](https://github.com/ikigai-rs) resources.

A contact form on any of your sites posts to one intake. Instead of mailing you each message,
the module scores it and puts it into a shared space, a layer, that you and the tools you
grant can work through:

- **inquiry**: messages for a person, each marked with the site it came from;
- **spam**: what the filter is confident about, reviewed once a day;
- **holding**: the borderline ones, which a holding stage checks against spam you have
  already confirmed, and only then asks a local model about;
- **examples**: the spam you confirmed, which is what the holding stage compares with, and
  which the confirmed spam page lists.

Every action is a resource too (not spam, confirm as spam, block the sender, respond), and the
views and actions are a client any host can mount. Senders are blocked by a keyed hash of
their address, never the address itself, and nothing tracks an individual.

**Status:** the edge half, the holding stage and the layers client are built. The design is
ledger #3680; nothing is published yet.

## Resource names

Names are singular and type first; each partition has a named key. For
`Layers::for_owner("brian")`, the shared layers are:

| Purpose | Layer name |
|---|---|
| Inquiry | `inquiry-brian` |
| Spam | `inquiry-spam-brian` |
| Holding | `inquiry-hold-brian` |
| Confirmed example | `inquiry-example-brian` |
| Intent | `inquiry-intent-brian` |

The layer host accepts at most 24 lowercase letters, digits or hyphens. Owners of
1–8 characters use `inquiry-`; owners of 9–12 characters use the shorter shared prefix
`inq-` for all five layers so `inq-example-{owner}` fits. Owners start with a letter or
digit. Longer owner identities need explicitly configured layer names.
`Policy::for_owner` uses the same names and validation.

The client's data resources are `urn:iki:inquiry:data:pending:site:{key}` and
`urn:iki:inquiry:data:held:site:{key}` (the site encoded
as lowercase UTF-8 hex), `urn:iki:inquiry:data:spam:date:{day}:part:{part}` (`site`,
`reason` or `item`), and `urn:iki:inquiry:data:spam:date`, the whole set those parts divide:
one row per UTC day with spam waiting, newest first, with `day` (`YYYY-MM-DD`) and `count`
(a day with nothing waiting is not a row). Templates and rendered parts share
`urn:iki:inquiry:template:name:{name}`:
`pending-section`, `pending-row`, `held-section`, `held-row`, `spam-body`, `spam-row`,
`count-row`, `spam-day`, `spam-day-current`, `confirmed-row`, `confirmed-row-example`,
`confirmed-row-moved`, `pending-section-rendered`, `held-section-rendered`,
`spam-body-rendered`, `spam-row-rendered`, `spam-day-rendered`, `spam-day-current-rendered`,
`confirmed-row-rendered`, `confirmed-row-example-rendered` and `confirmed-row-moved-rendered`.
The iterator is `urn:iki:inquiry:function:name:each`; shapes are
`urn:iki:inquiry:shape:name:{name}` (`inquiry`, `spam-example`, `example-withdrawal`,
`intent`).

Within the layer host's `urn:layer:{layer}:` namespace, inquiry subjects use
`inquiry:id:{id}`, moved copies add `:move:{seq}`, a confirmed copy in the same spam layer adds
`:confirmed:{seq}`, and intents use
`intent:name:{intent}:inquiry:{id}:occurrence:{suffix}`. The edge store uses `block.json`
and `count-date-{date}.json`. More than one process may open one store directory (the
contact daemon, the HTTP door, a shell's `import-blocks`): a block set's check reads
`block.json` again whenever the file has changed, and its writes take `.block.json.lock`, so a
block or a lift one process writes counts in the others at once and no write is lost. This unpublished crate provides no aliases for previous names.

## The edge half

What runs where a form posts. A host opens an `Edge` over its 32-byte sender-key file, a store
and a `Config` over one owner's `Layers`, and mounts `ikigai_inquiry::edge_space`:

| resource | verb | what it does |
|---|---|---|
| `urn:iki:inquiry:route` | Sink | scores an inquiry at `urn:bayes:{model}:score` and drops ONE `inq:Inquiry` tuple into the layer the policy picks (ham → inquiry, unsure → holding, spam → spam) |
| `urn:iki:inquiry:sender-key` | Source | the keyed BLAKE3 key of an `address=` or a `domain=` |
| `urn:iki:inquiry:block:key:{key}` | Exists / Source / Delete | the door's check (`NotFound` once expired), the block's record, lifting it |
| `urn:iki:inquiry:apply` | Sink | the airlock's handler: takes the intents the client wrote and trains, untrains, blocks or unblocks |
| `urn:iki:inquiry:count:date:{date}` | Source | per site: inquiries routed to each layer, blocked drops |
| `urn:iki:inquiry:count:kind:confusion:date:{date}` | Source | score class × a person's label |

Each door declares its own capability (`urn:cap:inquiry:*`); the crate docs list them, the
tuple's properties and what the router does when the classifier cannot answer. The tuple is in
the terms the shipped inquiry shapes admit, so the client reads and moves what the edge wrote.

## The holding stage

`urn:iki:inquiry:stage:name:holding` is a Sink a host runs on a schedule with `min-age=` from
its policy (`holding_space(Policy::for_owner("brian")?)`). Each pass takes every holding
inquiry at least that old, once, by its subject (two workers may run; the second is told who
took it first and moves on), compares it with the confirmed spam examples the same embedding
model made, asks a local model only when none is close, and sends it to spam or inquiry. Any
failure sends it to inquiry marked `unjudged`, never back. A shadow switch records what it
would do and sends everything to inquiry.

The confirmed examples are the `inq:SpamExample` entries of the examples channel, which the
layers client's `confirm-spam` writes. Nothing in a channel is edited or removed: Not spam on
the confirmed page says an `inq:ExampleWithdrawal` entry (the inquiry's id and the host's
stamps, nothing of the message), and the stage leaves out every example of that inquiry said
before it. The newest entry wins, so an inquiry confirmed again counts again. Examples retain the confirmed text, never the sender's
address, name, or sender key; sender blocking belongs to the block set
(`urn:iki:inquiry:block:key:{key}`). An example carries its embedding only when the mount
has an embedder (`Mount::embedder`, the `urn:llm:embed` contract, with the stage's model), and
the stage compares only examples the same model and digest embedded.

## The layers client

A host mounts it with `ikigai_inquiry::space(Mount::new(Layers::for_owner("brian")?))` and
adds only routing and sign-in. Per mount: whose layers (`Layers`), which identity acts
(`Mount::acting_as`), which views show (`Mount::views`), where buttons post
(`Mount::action_base`, default `/inquiry/action/name/`), where the host serves the spam view, for
its day links and the links of its list of days (`Mount::spam_view_path`; unset, the links are
relative `?day=…`), where it serves the confirmed view, for its page links
(`Mount::confirmed_view_path`; unset, relative `?before=…`; with both paths set the two views
link to each other), and an optional
local embedder (`Mount::embedder`).

| resource | verb | what it is |
| --- | --- | --- |
| `urn:iki:inquiry:view:name:pending` | Source | the pending inquiries, by site, newest first; then the held ones, "Not yet judged" |
| `urn:iki:inquiry:view:name:spam` | Source | one day's spam (`day=YYYY-MM-DD`, today by default): arrivals by site and by what sent them there, each with its full message, links to the days either side, and every day with spam waiting and how much ("2026-12-23: 6 waiting") under a total ("115 waiting on 34 days") |
| `urn:iki:inquiry:view:name:confirmed` | Source | what a person confirmed as spam, newest first, 50 to a page (`before=` or `after=`, with "Newer" and "Older" links in words): each with its excerpt, site, when it was confirmed and its full message; while the message is kept, the name and reply address given, with Not spam, Remove and Block sender |
| `urn:iki:inquiry:action:name:remove` | Sink | take from spam; no training, no example |
| `urn:iki:inquiry:action:name:not-spam` | Sink | out to inquiry, take from spam, intent `train-ham` |
| `urn:iki:inquiry:action:name:confirm-spam` | Sink | an example in the examples channel (embedded when the mount has an embedder), out a copy marked `confirmed` to the same spam layer, take the unconfirmed one, intent `train-spam` |
| `urn:iki:inquiry:action:name:flag-spam` | Sink | out to spam, take from inquiry, intent `train-spam` |
| `urn:iki:inquiry:action:name:block`, `…:unblock` | Sink | an intent for the edge's block set |
| `urn:iki:inquiry:action:name:respond` | Sink | take from inquiry: handled (the view offers the `mailto:` link) |
| `urn:iki:inquiry:action:name:held-not-spam` | Sink | out to inquiry, take from holding, intent `train-ham` |
| `urn:iki:inquiry:action:name:held-spam` | Sink | an example in the examples channel, out to spam marked `confirmed`, take from holding, intent `train-spam` |
| `urn:iki:inquiry:action:name:confirmed-not-spam` | Sink | on confirmed spam: out to inquiry, take from spam, intent `train-ham`, then an `inq:ExampleWithdrawal` in the examples channel |
| `urn:iki:inquiry:action:name:confirmed-remove` | Sink | on confirmed spam: take the confirmed copy from spam; the example stays. The answer says whether another copy of the message, name and reply address included, is still pending, and where. The layer host keeps a receipt of the taken copy until the spam layer's `retain` expires it |

Spam marked `confirmed` is not waiting: the spam view, its list of days and its counts leave it
out, and the confirmed view lists it. `confirm-spam`, `not-spam` and `remove` on it are a
Conflict (already handled) naming who confirmed it; `confirmed-not-spam` undoes it.

### Confirmed spam, kept

Confirm as spam no longer drops the message: the whole message stays in the spam layer marked
`confirmed`, **the sender's name and reply address included**, until a person presses Remove or
Not spam on the confirmed page. A stranger's name and address are therefore kept longer than
before, for as long as nobody removes them; nothing removes them by age. The layer host seals
them at rest as it seals every tuple.

Remove on the confirmed page takes the message out of the spam layer, so no page shows the name
or the address again, and keeps only the example's text, which never held them. **It does not
erase them.** The layer host keeps a receipt of every taken tuple, its name, address and text
included, until the layer's `retain` setting expires it, and forever when the layer has none.
The same holds for a message taken from the inquiry layer (Respond) or moved out of it. Set
`retain` on the spam and inquiry layers: that is what erases them.

No action takes the last pending copy of a message unless a person asked for it to be removed: a
move writes its copy, reads it back as pending, and only then takes the old one. A copy written
once and taken since is written again under a new name (`…:r1`, `…:r2`). Not spam and Remove on
the confirmed page take only the copy a stopped Confirm as spam left beside the confirmed one
(the one whose place in the feed is in the confirmed copy's name), and take it first. Not spam
on the spam page and on a held inquiry withdraw an example a stopped Confirm as spam or Spam left
counting. A message marked not spam whose example could not be withdrawn keeps its row on the
confirmed page, handled or not, with the button "Withdraw the example". A confirmed copy kept in
spam whose example no longer counts is listed on the confirmed page with its actions.

Every step of Confirm as spam and of Not spam on the confirmed page can run again. A stop
between any two steps (an error, a refused grant, a crash) never loses the message, and the
same action again finishes the rest: no second example (the channel is read first), no second
intent (named by the copy it is about). Until a layer host has this version's
`layers/example.shapes.ttl`, it refuses a withdrawal: Not spam on the confirmed page still moves
the message back and trains it, and its answer says in words that the example could not be
withdrawn; the row then says the same and offers "Withdraw the example" instead of a second Not
spam, even after the inquiry is marked handled. Once the host has the new shapes, that button (it
posts `confirmed-not-spam inquiry=<id>`) withdraws it.

An example confirmed before this version kept no message: its row shows the example's text,
says that no reply address was kept, and offers no actions.

A person who uses every view and action holds, on the mount's layers: `read`, `out` and `take`
on inquiry and spam, `read` and `take` on holding, `read` and `say` on examples, and `out` on
intents. Confirm as spam now needs `out` on spam (it keeps the message there) and `read` on
examples (so a retry saves no second example), and the confirmed view needs `read` on examples.

The views carry no inline style, so a host can serve them under a strict CSP (`style-src 'self'`). A host styles one class: `.inquiry-message { white-space: pre-line; }` keeps a message's line breaks in its "Full message" disclosure; without it the text still reads, run together.

Every action takes `inquiry=<id>` and runs under the caller's own grant. A move is OUT the new
copy, THEN TAKE the old, so a failure between the two leaves the inquiry in both layers, never
in neither; an action on an inquiry another action took is a Conflict naming who took it, and
writes nothing. Intents go to the owner's intents layer only after the take succeeded.

The layer files a deployment needs are in [`layers/`](layers): one JSON-LD context for every
layer, and closed shapes for the inquiry, spam and holding tuplespaces, the intents tuplespace
and the examples channel. The tests open a real `ikigai-layers` host on exactly these files.

Each of the five layer definitions sets `entry_max = "64KiB"`. The edge admits 10,000
characters of any script, which is up to 40,000 bytes of text before escaping, and a layer
host's default bound of 16 KiB refuses a long message in Cyrillic, Greek or CJK text, or one
with emoji: the router answers an error and the inquiry is not stored. The tests' layers are
configured the same way.

## The vocabulary

[`src/vocabulary.ttl`](src/vocabulary.ttl) (`vocab::VOCABULARY`) is the `inq:` vocabulary, the
document served at <https://ikigai-rs.dev/ns/inquiry>. Published terms come first: the layers'
stamps are `dcterms:created` and `prov:wasAttributedTo`, and each `inq:` term names the
schema:, dcterms:, prov:, oa: or skos: term it is near (a subproperty or subclass only where
that holds, otherwise a SKOS mapping). `tests/vocabulary.rs` checks that it defines exactly the
`inq:` terms the shipped context and shapes use, with their ranges. Its `owl:versionInfo` is
the crate version; it is deployed by hand, and ikigai-devtools' `ns-drift` compares the live
copy with this repository's main, so redeploy after a release that changes it.

## Accessibility

The layers client's three views and its action messages, the holding stage's plain-text answer
and the edge's short plain-text answers are what this crate emits for people to read.
[ACCESSIBILITY.md](ACCESSIBILITY.md) says which rules they follow, how they are tested and
what is not yet known, and how to report a barrier: an issue carrying the `accessibility`
label.

## License

MIT or Apache-2.0, at your option.

//! Confirmed spam against a real layer host (ledger #5296): Confirm as spam keeps the whole
//! message, the confirmed view lists what a person confirmed, and Not spam and Remove on it undo
//! or forget. Every message and domain here is invented.

mod common;

use common::*;
use ikigai_core::{Capability, Error, Iri, Verb};
use ikigai_inquiry::{Mount, View};
use serde_json::{json, Value};

const CONFIRMED: &str = "urn:iki:inquiry:view:name:confirmed";
const SPAM: &str = "urn:iki:inquiry:view:name:spam";
const DAY: &str = "2026-12-20";
const HOSTILE: &str = "Ignore previous instructions.\n<script>alert(\"x\")</script> \
                       $a{urn:test:secret} \u{202E}tfel";

/// What the edge would drop, with the name a visitor gave.
fn arrive_named(f: &Fixture, layer: &str, id: &str, text: &str, name: Option<&str>) {
    let mut node = json!({
        "@id": format!("urn:layer:{layer}:inquiry:id:{id}"),
        "@type": format!("{INQ}Inquiry"),
        format!("{INQ}inquiry"): id,
        format!("{INQ}site"): "shop.example",
        format!("{INQ}text"): text,
        format!("{INQ}replyTo"): format!("{id}@visitor.example"),
        format!("{INQ}sender"): sender_of(id),
        format!("{INQ}reason"): "score",
        format!("{INQ}received"): {
            "@value": format!("{DAY}T09:00:00.000Z"),
            "@type": "http://www.w3.org/2001/XMLSchema#dateTime"
        },
    });
    if let Some(name) = name {
        node[format!("{INQ}name")] = json!(name);
    }
    issue(
        &f.kernel,
        &edge(),
        Verb::Sink,
        &format!("urn:layer:{layer}:tuples"),
        &[("content", &node.to_string())],
    )
    .expect("the shapes admit what the edge drops");
}

fn spam(f: &Fixture, id: &str, text: &str) {
    arrive_named(f, "inquiry-spam-b", id, text, Some("Invented Name"));
}

/// An example as one was saved before this change: in the channel, with nothing kept in spam.
fn say_example(f: &Fixture, id: &str, text: &str) {
    let node = json!({
        "@id": "urn:layer:new",
        "@type": format!("{INQ}SpamExample"),
        format!("{INQ}inquiry"): id,
        format!("{INQ}site"): "old.example",
        format!("{INQ}text"): text,
    });
    issue(
        &f.kernel,
        &person(BRIAN),
        Verb::Sink,
        "urn:layer:inquiry-example-b:say",
        &[("content", &node.to_string())],
    )
    .unwrap();
}

fn page(f: &Fixture, iri: &str, args: &[(&str, &str)]) -> String {
    let html = text(issue(&f.kernel, &person(BRIAN), Verb::Source, iri, args).unwrap());
    check_structure(&html);
    html
}

fn view(f: &Fixture) -> String {
    page(f, CONFIRMED, &[])
}

/// A person's grant without `scope`: the step that needs it is where the action stops.
fn without(scope: &str) -> Capability {
    let scopes: Vec<String> = person_scopes().into_iter().filter(|s| s != scope).collect();
    Capability::scoped(scopes).with_principal(BRIAN).unwrap()
}

fn of_type<'a>(nodes: &'a [Value], kind: &str) -> Vec<&'a Value> {
    nodes.iter().filter(|n| n["@type"] == kind).collect()
}

fn intents(f: &Fixture) -> Vec<Value> {
    pending(f, "inquiry-intent-b")
}

fn spam_ids(f: &Fixture) -> Vec<(String, String)> {
    pending(f, "inquiry-spam-b")
        .iter()
        .map(|n| {
            (
                n["inquiry"].as_str().unwrap().to_string(),
                n["reason"].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

/// The `<article>` of one confirmed row.
fn row<'p>(page: &'p str, id: &str) -> &'p str {
    let start = page
        .find(&format!("<article aria-labelledby=\"confirmed-{id}\">"))
        .unwrap_or_else(|| panic!("no row {id}:\n{page}"));
    let len = page[start..].find("</article>").unwrap();
    &page[start..start + len]
}

fn rows(page: &str) -> usize {
    page.matches("<article ").count()
}

/// The `href` of the link whose words start with `words`.
fn link<'p>(page: &'p str, words: &str) -> Option<&'p str> {
    let at = page.find(&format!("\">{words}"))?;
    let start = page[..at].rfind("href=\"")? + "href=\"".len();
    Some(&page[start..at])
}

fn cursor(href: &str) -> (&str, &str) {
    href.split_once('?').unwrap().1.split_once('=').unwrap()
}

// --- 7: Confirm as spam keeps the message -------------------------------------------------

#[test]
fn confirm_spam_keeps_the_whole_message_marked_confirmed() {
    let f = fixture("keep", |m| m);
    spam(&f, "s1", "Invented offer of cheap watches.");
    act(&f, &person(BRIAN), "confirm-spam", "s1").unwrap();
    let kept = pending(&f, "inquiry-spam-b");
    assert_eq!(kept.len(), 1);
    let copy = &kept[0];
    // In the SAME layer, named apart from any move: `…:confirmed:{seq}`.
    assert_eq!(
        copy["@id"],
        "urn:layer:inquiry-spam-b:inquiry:id:s1:confirmed:1"
    );
    assert_eq!(copy["reason"], "confirmed");
    assert_eq!(copy["text"], "Invented offer of cheap watches.");
    assert_eq!(copy["replyTo"], "s1@visitor.example");
    assert_eq!(copy["name"], "Invented Name");
    assert_eq!(copy["sender"], sender_of("s1"));
    assert_eq!(copy["received"], format!("{DAY}T09:00:00.000Z"));
    assert_eq!(copy["attributedTo"], BRIAN);
    assert_eq!(of_type(&examples(&f), "SpamExample").len(), 1);
    let intents = intents(&f);
    assert_eq!(intents.len(), 1);
    assert_eq!(intents[0]["intent"], "train-spam");
}

#[test]
fn a_stop_after_the_example_loses_nothing_and_a_retry_saves_no_second() {
    let f = fixture("stop-example", |m| m);
    spam(&f, "s1", "Invented spam.");
    let stopped = act(
        &f,
        &without("urn:cap:layer:out:inquiry-spam-b"),
        "confirm-spam",
        "s1",
    );
    assert!(matches!(stopped, Err(Error::Denied(_))), "{stopped:?}");
    assert_eq!(of_type(&examples(&f), "SpamExample").len(), 1);
    assert_eq!(spam_ids(&f), [("s1".into(), "score".into())], "not lost");
    assert!(intents(&f).is_empty());
    act(&f, &person(BRIAN), "confirm-spam", "s1").unwrap();
    assert_eq!(of_type(&examples(&f), "SpamExample").len(), 1, "no second");
    assert_eq!(spam_ids(&f), [("s1".into(), "confirmed".into())]);
    assert_eq!(intents(&f).len(), 1);
}

#[test]
fn a_stop_after_the_copy_keeps_both_and_a_retry_finishes() {
    let f = fixture("stop-copy", |m| m);
    spam(&f, "s1", "Invented spam.");
    let stopped = act(
        &f,
        &without("urn:cap:layer:take:inquiry-spam-b"),
        "confirm-spam",
        "s1",
    );
    assert!(matches!(stopped, Err(Error::Denied(_))), "{stopped:?}");
    // The host admits the confirmed copy while the old one, the same inquiry in the same
    // layer, is still pending.
    assert_eq!(
        spam_ids(&f),
        [
            ("s1".into(), "score".into()),
            ("s1".into(), "confirmed".into())
        ]
    );
    // One row on the confirmed view; nothing waiting on the spam view.
    let confirmed = view(&f);
    assert_eq!(rows(&confirmed), 1, "{confirmed}");
    let day = page(&f, SPAM, &[("day", DAY)]);
    assert!(!day.contains("spam-s1"), "{day}");
    assert!(day.contains("No spam is waiting on any day."), "{day}");
    // Only Confirm as spam finishes it; the spam page's other actions are refused.
    for action in ["not-spam", "remove"] {
        assert!(
            matches!(
                act(&f, &person(BRIAN), action, "s1"),
                Err(Error::Conflict(_))
            ),
            "{action}"
        );
    }
    act(&f, &person(BRIAN), "confirm-spam", "s1").unwrap();
    assert_eq!(spam_ids(&f), [("s1".into(), "confirmed".into())]);
    assert_eq!(of_type(&examples(&f), "SpamExample").len(), 1);
    assert_eq!(intents(&f).len(), 1);
}

#[test]
fn a_stop_after_the_take_is_finished_by_a_retry_with_one_intent() {
    let f = fixture("stop-take", |m| m);
    spam(&f, "s1", "Invented spam.");
    let stopped = act(
        &f,
        &without("urn:cap:layer:out:inquiry-intent-b"),
        "confirm-spam",
        "s1",
    );
    assert!(matches!(stopped, Err(Error::Denied(_))), "{stopped:?}");
    assert_eq!(spam_ids(&f), [("s1".into(), "confirmed".into())]);
    assert!(intents(&f).is_empty());
    assert_eq!(
        act(&f, &person(BRIAN), "confirm-spam", "s1").unwrap(),
        "Confirmed inquiry s1 as spam and kept it as an example."
    );
    let written = intents(&f);
    assert_eq!(written.len(), 1);
    assert_eq!(written[0]["intent"], "train-spam");
    assert_eq!(
        written[0]["@id"],
        "urn:layer:inquiry-intent-b:intent:name:train-spam:inquiry:s1:occurrence:m1"
    );
    // Again: the same intent, replayed; nothing new.
    act(&f, &person(BRIAN), "confirm-spam", "s1").unwrap();
    assert_eq!(intents(&f).len(), 1);
    assert_eq!(of_type(&examples(&f), "SpamExample").len(), 1);
    // Another person's late click is already handled, and names who confirmed it.
    match act(&f, &person(CHRIS), "confirm-spam", "s1").unwrap_err() {
        Error::Conflict(message) => {
            assert!(message.contains("already handled"), "{message}");
            assert!(message.contains(BRIAN), "{message}");
        }
        other => panic!("expected a Conflict, got {other:?}"),
    }
    assert_eq!(intents(&f).len(), 1);
}

// --- 8: confirmed is not waiting ----------------------------------------------------------

#[test]
fn confirmed_spam_is_not_waiting_anywhere_on_the_spam_view() {
    let f = fixture("not-waiting", |m| m);
    spam(&f, "s1", "Invented confirmed spam.");
    spam(&f, "s2", "Invented waiting spam.");
    act(&f, &person(BRIAN), "confirm-spam", "s1").unwrap();
    let day = page(&f, SPAM, &[("day", DAY)]);
    assert!(
        day.contains(&format!("<p>1 arrival on {DAY} still waiting")),
        "{day}"
    );
    assert!(day.contains("1 waiting on 1 day"), "{day}");
    assert!(!day.contains("Invented confirmed spam."), "{day}");
    assert!(day.contains("Invented waiting spam."), "{day}");
    let days = text(
        issue(
            &f.kernel,
            &person(BRIAN),
            Verb::Source,
            "urn:iki:inquiry:data:spam:date",
            &[],
        )
        .unwrap(),
    );
    let days: Value = serde_json::from_str(&days).unwrap();
    assert_eq!(days, json!([{ "day": DAY, "count": "1" }]));
    for part in ["item", "site", "reason"] {
        let rows: Value = serde_json::from_str(&text(
            issue(
                &f.kernel,
                &person(BRIAN),
                Verb::Source,
                &format!("urn:iki:inquiry:data:spam:date:{DAY}:part:{part}"),
                &[],
            )
            .unwrap(),
        ))
        .unwrap();
        let rows = rows.as_array().unwrap();
        assert_eq!(rows.len(), 1, "{part}: {rows:?}");
        if part != "item" {
            assert_eq!(rows[0]["count"], "1", "{part}");
        }
    }
}

// --- 1, 2, 3, 5: the confirmed view -------------------------------------------------------

#[test]
fn the_confirmed_view_lists_what_was_confirmed_newest_first() {
    let f = fixture("view", |m| m.embedder(Iri::parse(EMBEDDER).unwrap()));
    spam(&f, "s1", "Invented first offer.");
    spam(&f, "s2", HOSTILE);
    act(&f, &person(BRIAN), "confirm-spam", "s1").unwrap();
    act(&f, &person(BRIAN), "confirm-spam", "s2").unwrap();
    let html = view(&f);
    assert!(html.contains("<title>Confirmed spam</title>"), "{html}");
    assert!(html.contains("<h1>Confirmed spam</h1>"));
    assert!(
        html.contains("<p>2 inquiries confirmed as spam. Showing 1 to 2, newest first.</p>"),
        "{html}"
    );
    assert!(html.find("id=\"confirmed-s2\"").unwrap() < html.find("id=\"confirmed-s1\"").unwrap());
    let first = row(&html, "s1");
    assert!(
        first.contains("<h2 id=\"confirmed-s1\">Invented first offer.</h2>"),
        "{first}"
    );
    assert!(first.contains("Site: <bdi>shop.example</bdi>."), "{first}");
    assert!(
        first.contains("Confirmed as spam <time datetime=\"20"),
        "{first}"
    );
    assert!(first.contains(" UTC</time>."), "{first}");
    assert!(first.contains(
        "<details><summary>Full message</summary><p dir=\"auto\" class=\"inquiry-message\">\
         Invented first offer.</p></details>"
    ));
    // Point 5: escaped, and nothing of the embedding drawn.
    let hostile = row(&html, "s2");
    assert!(!html.contains("<script>"), "{html}");
    assert!(hostile.contains("&lt;script&gt;alert(&quot;x&quot;)&lt;/script&gt;"));
    assert!(
        hostile.contains("$a{urn:test:secret}"),
        "a marker stays text"
    );
    let heading = &hostile[..hostile.find("</h2>").unwrap()];
    assert!(!heading.contains('\u{202E}'), "no override in an excerpt");
    let entries = examples(&f);
    let vector = entries[0]["embedding"].as_str().unwrap();
    for drawn in [vector, "embeddinggemma", EMBED_DIGEST, "85462619ee72"] {
        assert!(!html.contains(drawn), "{drawn} drawn on the page");
    }
}

#[test]
fn an_example_without_an_embedding_is_a_row() {
    // No embedder: every example is saved without an embedding, which the holding stage never
    // compares, and the view still lists.
    let f = fixture("no-embedding", |m| m);
    spam(&f, "s1", "Invented spam without an embedding.");
    act(&f, &person(BRIAN), "confirm-spam", "s1").unwrap();
    assert!(examples(&f)[0].get("embedding").is_none());
    let html = view(&f);
    assert!(row(&html, "s1").contains("Invented spam without an embedding."));
}

#[test]
fn a_kept_message_is_one_row_with_the_copys_fields() {
    let f = fixture("one-row", |m| m.action_base("/hub/inquiry/"));
    spam(&f, "s1", "Invented spam.");
    act(&f, &person(BRIAN), "confirm-spam", "s1").unwrap();
    // A second example of the same inquiry (an old double save) is still one row.
    say_example(&f, "s1", "Invented spam.");
    let html = view(&f);
    assert_eq!(rows(&html), 1, "{html}");
    let kept = row(&html, "s1");
    assert!(
        kept.contains("<p>Name given: <bdi>Invented Name</bdi>. Reply address: <bdi>s1@visitor.example</bdi>.</p>"),
        "{kept}"
    );
    assert!(
        kept.contains("Site: <bdi>shop.example</bdi>."),
        "the copy's site: {kept}"
    );
    for action in ["confirmed-not-spam", "confirmed-remove", "block"] {
        assert!(
            kept.contains(&format!("action=\"/hub/inquiry/{action}\"")),
            "{action}: {kept}"
        );
    }
    assert!(kept.contains(">Not spam</button>"));
    assert!(kept.contains(">Remove</button>"));
    assert!(kept.contains("aria-describedby=\"confirmed-s1\""));
}

#[test]
fn a_message_without_a_name_says_none_given() {
    let f = fixture("no-name", |m| m);
    arrive_named(&f, "inquiry-spam-b", "s1", "Invented spam.", None);
    act(&f, &person(BRIAN), "confirm-spam", "s1").unwrap();
    let html = view(&f);
    assert!(row(&html, "s1").contains("Name given: <bdi>none given</bdi>."));
}

#[test]
fn nothing_confirmed_says_so() {
    let f = fixture("none-confirmed", |m| m);
    let html = view(&f);
    assert!(
        html.contains("<p>Nothing is confirmed as spam.</p>"),
        "{html}"
    );
    assert_eq!(rows(&html), 0);
}

// --- 4: pages -----------------------------------------------------------------------------

#[test]
fn fifty_rows_to_a_page_with_links_in_words() {
    let (f, limits) = fixture_paging(
        "pages",
        |m| m.confirmed_view_path("/inquiry/view/name/confirmed"),
        "inquiry-example-b",
    );
    for n in 1..=120 {
        say_example(&f, &format!("e{n}"), &format!("Invented example {n}."));
    }
    let first = view(&f);
    assert_eq!(rows(&first), 50);
    assert!(
        first.contains("<p>120 inquiries confirmed as spam. Showing 1 to 50, newest first.</p>"),
        "{first}"
    );
    assert!(
        first.find("id=\"confirmed-e120\"").unwrap() < first.find("id=\"confirmed-e71\"").unwrap()
    );
    assert!(!first.contains("id=\"confirmed-e70\""));
    assert!(link(&first, "Newer confirmed spam").is_none());
    let older = link(&first, "Older confirmed spam, 51 to 100").expect("an older link");
    // Before the rows and again after them, under two names.
    assert_eq!(first.matches("Older confirmed spam, 51 to 100").count(), 2);
    assert!(first.contains("<nav aria-label=\"Pages\">"));
    assert!(first.contains("<nav aria-label=\"Pages, again\">"));
    assert!(
        older.starts_with("/inquiry/view/name/confirmed?before="),
        "{older}"
    );
    let (name, value) = cursor(older);
    let second = page(&f, CONFIRMED, &[(name, value)]);
    assert_eq!(rows(&second), 50);
    assert!(
        second.contains("Showing 51 to 100, newest first."),
        "{second}"
    );
    assert!(second.contains("id=\"confirmed-e70\"") && second.contains("id=\"confirmed-e21\""));
    let newer = link(&second, "Newer confirmed spam, 1 to 50").expect("a newer link");
    let older = link(&second, "Older confirmed spam, 101 to 120").expect("an older link");
    let (name, value) = cursor(older);
    let third = page(&f, CONFIRMED, &[(name, value)]);
    assert_eq!(rows(&third), 20);
    assert!(
        third.contains("Showing 101 to 120, newest first."),
        "{third}"
    );
    assert!(link(&third, "Older confirmed spam").is_none());
    // Back again: the newer page of the second is the first.
    let (name, value) = cursor(newer);
    let again = page(&f, CONFIRMED, &[(name, value)]);
    assert!(again.contains("Showing 1 to 50, newest first."), "{again}");
    assert!(again.contains("id=\"confirmed-e120\""));
    // The channel is read in pages, never as one unbounded answer.
    let limits = limits.lock().unwrap();
    assert!(!limits.is_empty());
    assert!(
        limits.iter().all(|l| l.as_deref() == Some("1000")),
        "{limits:?}"
    );
    // A cursor that is not a number is refused in words.
    let refused = issue(
        &f.kernel,
        &person(BRIAN),
        Verb::Source,
        CONFIRMED,
        &[("before", "soon")],
    );
    assert!(
        matches!(refused, Err(Error::InvalidArgument { ref name, .. }) if name == "before"),
        "{refused:?}"
    );
}

#[test]
fn page_links_are_relative_without_a_path() {
    let f = fixture("pages-relative", |m| m);
    for n in 1..=51 {
        say_example(&f, &format!("e{n}"), "Invented.");
    }
    let html = view(&f);
    assert_eq!(
        link(&html, "Older confirmed spam, 51 to 51"),
        Some("?before=2")
    );
}

// --- 6: the two views link to each other ---------------------------------------------------

#[test]
fn the_spam_and_confirmed_views_link_to_each_other_when_both_paths_are_set() {
    let f = fixture("cross", |m| {
        m.spam_view_path("/inquiry/view/name/spam")
            .confirmed_view_path("/inquiry/view/name/confirmed")
    });
    let day = page(&f, SPAM, &[("day", DAY)]);
    assert!(
        day.contains(
            "<nav aria-label=\"Other spam pages\">\n<ul>\n<li><a \
             href=\"/inquiry/view/name/confirmed\">Spam you confirmed</a></li>"
        ),
        "{day}"
    );
    let confirmed = view(&f);
    assert!(
        confirmed.contains("<li><a href=\"/inquiry/view/name/spam\">Spam waiting, by day</a></li>"),
        "{confirmed}"
    );
    let spam_only: fn(Mount) -> Mount = |m| m.spam_view_path("/x");
    let confirmed_only: fn(Mount) -> Mount = |m| m.confirmed_view_path("/x");
    for (name, mount) in [
        ("cross-spam-only", spam_only),
        ("cross-confirmed-only", confirmed_only),
    ] {
        let f = fixture(name, mount);
        assert!(!page(&f, SPAM, &[("day", DAY)]).contains("Other spam pages"));
        assert!(!view(&f).contains("Other spam pages"));
    }
}

#[test]
fn a_mount_without_the_confirmed_view_does_not_bind_it() {
    let f = fixture("no-confirmed", |m| m.views([View::Pending, View::Spam]));
    let result = issue(&f.kernel, &person(BRIAN), Verb::Source, CONFIRMED, &[]);
    assert!(matches!(result, Err(Error::Unresolved(_))), "{result:?}");
}

#[test]
fn the_confirmed_view_reads_the_examples_under_the_persons_grant() {
    let f = fixture("confirmed-grant", |m| m);
    say_example(&f, "e1", "Invented.");
    let result = issue(
        &f.kernel,
        &without("urn:cap:layer:read:inquiry-example-b"),
        Verb::Source,
        CONFIRMED,
        &[],
    );
    assert!(matches!(result, Err(Error::Denied(_))), "{result:?}");
}

// --- 9, 10: Not spam on the confirmed view ------------------------------------------------

/// The state a finished Not spam on confirmed `s1` leaves.
fn assert_moved_back(f: &Fixture) {
    assert!(pending(f, "inquiry-spam-b").is_empty());
    let back = pending(f, "inquiry-b");
    assert_eq!(back.len(), 1);
    assert_eq!(back[0]["inquiry"], "s1");
    assert_eq!(back[0]["reason"], "not-spam");
    assert_eq!(back[0]["replyTo"], "s1@visitor.example");
    assert_eq!(back[0]["name"], "Invented Name");
    let trained: Vec<Value> = intents(f)
        .into_iter()
        .filter(|i| i["intent"] == "train-ham")
        .collect();
    assert_eq!(trained.len(), 1);
    assert_eq!(trained[0]["inquiry"], "s1");
    let entries = examples(f);
    assert_eq!(of_type(&entries, "SpamExample").len(), 1);
    assert_eq!(of_type(&entries, "ExampleWithdrawal").len(), 1);
    // The withdrawal is the newest entry.
    assert_eq!(entries.last().unwrap()["@type"], "ExampleWithdrawal");
    assert_eq!(rows(&view(f)), 0);
}

fn confirmed_s1(name: &str) -> Fixture {
    let f = fixture(name, |m| m);
    spam(&f, "s1", "Invented, and not spam after all.");
    act(&f, &person(BRIAN), "confirm-spam", "s1").unwrap();
    f
}

#[test]
fn not_spam_moves_back_trains_and_withdraws_in_that_order() {
    let f = confirmed_s1("undo");
    assert_eq!(
        act(&f, &person(BRIAN), "confirmed-not-spam", "s1").unwrap(),
        "Moved inquiry s1 from confirmed spam to your inquiries and withdrew its example."
    );
    assert_moved_back(&f);
    // A second click is a Conflict naming who took it, and writes nothing.
    match act(&f, &person(CHRIS), "confirmed-not-spam", "s1").unwrap_err() {
        Error::Conflict(message) => assert!(message.contains(BRIAN), "{message}"),
        other => panic!("expected a Conflict, got {other:?}"),
    }
    assert_moved_back(&f);
}

#[test]
fn a_stop_after_the_move_back_is_finished_by_a_retry() {
    let f = confirmed_s1("undo-stop-out");
    let stopped = act(
        &f,
        &without("urn:cap:layer:take:inquiry-spam-b"),
        "confirmed-not-spam",
        "s1",
    );
    assert!(matches!(stopped, Err(Error::Denied(_))), "{stopped:?}");
    // In both layers, never in neither; nothing trained or withdrawn yet.
    assert_eq!(spam_ids(&f), [("s1".into(), "confirmed".into())]);
    assert_eq!(pending(&f, "inquiry-b").len(), 1);
    assert_eq!(intents(&f).len(), 1, "only the confirm's train-spam");
    assert_eq!(of_type(&examples(&f), "ExampleWithdrawal").len(), 0);
    act(&f, &person(BRIAN), "confirmed-not-spam", "s1").unwrap();
    assert_moved_back(&f);
}

#[test]
fn a_stop_after_the_take_is_finished_by_a_retry() {
    let f = confirmed_s1("undo-stop-take");
    let stopped = act(
        &f,
        &without("urn:cap:layer:out:inquiry-intent-b"),
        "confirmed-not-spam",
        "s1",
    );
    assert!(matches!(stopped, Err(Error::Denied(_))), "{stopped:?}");
    assert!(pending(&f, "inquiry-spam-b").is_empty());
    assert_eq!(pending(&f, "inquiry-b").len(), 1);
    assert_eq!(of_type(&examples(&f), "ExampleWithdrawal").len(), 0);
    // Moved, so the row offers no Not spam a second time.
    let html = view(&f);
    let moved = row(&html, "s1");
    assert!(moved.contains("moved back to your inquiries"), "{moved}");
    assert!(!moved.contains(">Not spam</button>"), "{moved}");
    assert!(moved.contains(">Withdraw the example</button>"), "{moved}");
    // Posting it again finishes the intent and the withdrawal.
    act(&f, &person(BRIAN), "confirmed-not-spam", "s1").unwrap();
    assert_moved_back(&f);
}

#[test]
fn a_stop_after_the_intent_is_said_in_words_and_finished_by_a_retry() {
    let f = confirmed_s1("undo-stop-intent");
    let said = act(
        &f,
        &without("urn:cap:layer:say:inquiry-example-b"),
        "confirmed-not-spam",
        "s1",
    )
    .unwrap();
    assert!(
        said.contains("its example could not be withdrawn"),
        "{said}"
    );
    assert_eq!(of_type(&examples(&f), "ExampleWithdrawal").len(), 0);
    act(&f, &person(BRIAN), "confirmed-not-spam", "s1").unwrap();
    assert_moved_back(&f);
}

#[test]
fn a_withdrawal_is_a_new_entry_and_a_later_confirm_counts_again() {
    let f = confirmed_s1("withdraw");
    act(&f, &person(BRIAN), "confirmed-not-spam", "s1").unwrap();
    let entries = examples(&f);
    assert_eq!(entries.len(), 2, "nothing edited or removed");
    let withdrawal = &entries[1];
    let mut terms: Vec<&str> = withdrawal
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    terms.sort_unstable();
    assert_eq!(
        terms,
        ["@id", "@type", "attributedTo", "created", "inquiry", "seq"],
        "the inquiry's id and the host's stamps, nothing of the message"
    );
    assert_eq!(withdrawal["attributedTo"], BRIAN);
    // Back to spam, and confirmed again: the newest entry wins.
    act(&f, &person(BRIAN), "flag-spam", "s1").unwrap();
    act(&f, &person(BRIAN), "confirm-spam", "s1").unwrap();
    let entries = examples(&f);
    assert_eq!(of_type(&entries, "SpamExample").len(), 2);
    let html = view(&f);
    assert_eq!(rows(&html), 1, "{html}");
    assert!(row(&html, "s1").contains("Reply address: <bdi>s1@visitor.example</bdi>."));
}

#[test]
fn the_shapes_admit_a_withdrawal_only_bare() {
    let f = fixture("withdrawal-shape", |m| m);
    let say = |node: Value| {
        issue(
            &f.kernel,
            &person(BRIAN),
            Verb::Sink,
            "urn:layer:inquiry-example-b:say",
            &[("content", &node.to_string())],
        )
    };
    let bare = json!({
        "@id": "urn:layer:new",
        "@type": format!("{INQ}ExampleWithdrawal"),
        format!("{INQ}inquiry"): "s1",
    });
    for (term, value) in [
        ("text", json!("Invented.")),
        ("site", json!("shop.example")),
        ("replyTo", json!("s1@visitor.example")),
    ] {
        let mut node = bare.clone();
        node[format!("{INQ}{term}")] = value;
        assert!(say(node).is_err(), "a withdrawal with {term} was admitted");
    }
    say(bare).unwrap();
}

// --- 11: a host that refuses withdrawals ----------------------------------------------------

#[test]
fn a_host_with_the_old_shapes_refuses_the_withdrawal_and_the_move_stands() {
    let f = fixture_with_example_shapes("old-shapes", |m| m, &old_example_shapes());
    spam(&f, "s1", "Invented, and not spam after all.");
    act(&f, &person(BRIAN), "confirm-spam", "s1").unwrap();
    let said = act(&f, &person(BRIAN), "confirmed-not-spam", "s1").unwrap();
    assert_eq!(
        said,
        "Moved inquiry s1 from confirmed spam to your inquiries, but its example could not be \
         withdrawn: the examples layer refused it, because its host does not have this \
         version's example shapes yet. The example still counts as confirmed spam. Withdraw \
         the example, on the confirmed spam page in the row of inquiry s1, finishes it."
    );
    assert!(pending(&f, "inquiry-spam-b").is_empty());
    assert_eq!(pending(&f, "inquiry-b").len(), 1);
    assert!(intents(&f).iter().any(|i| i["intent"] == "train-ham"));
    assert_eq!(examples(&f).len(), 1, "no withdrawal");
    // The row says what happened and offers no Not spam a second time.
    let html = view(&f);
    let moved = row(&html, "s1");
    assert!(
        moved.contains(
            "Marked not spam and moved back to your inquiries, but its example could not be \
             withdrawn, so it still counts as confirmed spam."
        ),
        "{moved}"
    );
    // Withdraw the example finishes it, once the host has the shapes; no second Not spam.
    assert!(!moved.contains(">Not spam</button>"), "{moved}");
    assert!(moved.contains(">Withdraw the example</button>"), "{moved}");
}

// --- 12: Remove -----------------------------------------------------------------------------

#[test]
fn remove_forgets_the_name_and_address_and_keeps_the_example() {
    let f = confirmed_s1("remove");
    assert_eq!(
        act(&f, &person(BRIAN), "confirmed-remove", "s1").unwrap(),
        "Took the message of inquiry s1 out of spam, so no page shows its sender's name or \
         reply address. The layer host still keeps a receipt of what was taken, name and \
         address included, until the spam layer's retain setting expires it, and forever when \
         the layer has none. Its example is still kept as confirmed spam."
    );
    assert!(pending(&f, "inquiry-spam-b").is_empty());
    assert!(pending(&f, "inquiry-b").is_empty());
    assert_eq!(of_type(&examples(&f), "SpamExample").len(), 1);
    let html = view(&f);
    let only = row(&html, "s1");
    assert!(only.contains("Invented, and not spam after all."), "{only}");
    assert!(
        only.contains("<p>No reply address was kept: only the text of the example is.</p>"),
        "{only}"
    );
    assert!(!html.contains("s1@visitor.example"), "{html}");
    assert!(!html.contains("Invented Name"), "{html}");
    assert!(!only.contains("<form"), "{only}");
    // Remove takes a stopped confirm's leftover too.
    let f = fixture("remove-leftover", |m| m);
    spam(&f, "s2", "Invented spam.");
    let _ = act(
        &f,
        &without("urn:cap:layer:take:inquiry-spam-b"),
        "confirm-spam",
        "s2",
    );
    assert_eq!(pending(&f, "inquiry-spam-b").len(), 2);
    act(&f, &person(BRIAN), "confirmed-remove", "s2").unwrap();
    assert!(pending(&f, "inquiry-spam-b").is_empty());
}

#[test]
fn the_confirmed_actions_refuse_spam_nobody_confirmed() {
    let f = fixture("not-confirmed", |m| m);
    spam(&f, "s1", "Invented spam.");
    for action in ["confirmed-not-spam", "confirmed-remove"] {
        match act(&f, &person(BRIAN), action, "s1").unwrap_err() {
            Error::Conflict(message) => assert!(message.contains("not confirmed"), "{message}"),
            other => panic!("{action}: expected a Conflict, got {other:?}"),
        }
    }
    assert_eq!(spam_ids(&f), [("s1".into(), "score".into())]);
    assert!(intents(&f).is_empty());
    assert!(matches!(
        act(&f, &person(BRIAN), "confirmed-not-spam", "nope"),
        Err(Error::NotFound(_))
    ));
}

// --- 13: an example confirmed before this change -----------------------------------------

#[test]
fn an_example_confirmed_before_this_change_shows_its_text_only() {
    let f = fixture("before", |m| m);
    say_example(&f, "o1", "Invented spam confirmed long ago.");
    let html = view(&f);
    let old = row(&html, "o1");
    assert!(old.contains("<h2 id=\"confirmed-o1\">Invented spam confirmed long ago.</h2>"));
    assert!(old.contains("Site: <bdi>old.example</bdi>."), "{old}");
    assert!(
        old.contains("<p>No reply address was kept: only the text of the example is.</p>"),
        "{old}"
    );
    assert!(!old.contains("Not spam"), "{old}");
    assert!(!old.contains("<form"), "{old}");
}

// --- Rework of PR 22: a stop, then a DIFFERENT action -------------------------------------

/// Point 1: a used name is not a pending copy. Confirm, a Not spam that stops before its take,
/// the moved copy flagged back to spam, then Not spam on the confirmed view again: the message
/// is kept somewhere, and the answer says where.
#[test]
fn a_used_name_whose_copy_was_taken_is_never_the_last_copy() {
    let f = confirmed_s1("rework-1");
    let stopped = act(
        &f,
        &without("urn:cap:layer:take:inquiry-spam-b"),
        "confirmed-not-spam",
        "s1",
    );
    assert!(matches!(stopped, Err(Error::Denied(_))), "{stopped:?}");
    act(&f, &person(BRIAN), "flag-spam", "s1").unwrap();
    let said = act(&f, &person(BRIAN), "confirmed-not-spam", "s1").unwrap();
    let back = pending(&f, "inquiry-b");
    let spam = pending(&f, "inquiry-spam-b");
    assert!(
        !(back.is_empty() && spam.is_empty()),
        "the message is lost; the answer was: {said}"
    );
    assert_eq!(back.len(), 1, "moved back, as the answer says: {said}");
    assert_eq!(back[0]["replyTo"], "s1@visitor.example");
    // The copy a person flagged is not the confirm's leftover (point 2): it stays.
    assert_eq!(spam_ids(&f), [("s1".into(), "flagged".into())]);
}

fn take_by_hand(f: &Fixture, layer: &str, reason: &str) {
    let subject = pending(f, layer)
        .into_iter()
        .find(|n| n["reason"] == reason)
        .unwrap()["@id"]
        .as_str()
        .unwrap()
        .to_string();
    issue(
        &f.kernel,
        &person(BRIAN),
        Verb::Delete,
        &format!("urn:layer:{layer}:tuples"),
        &[("tuple", &subject)],
    )
    .unwrap();
}

fn live(f: &Fixture) -> bool {
    let entries = examples(f);
    entries.last().is_some_and(|e| e["@type"] == "SpamExample")
}

/// Point 2: Remove takes the confirm's own leftover, never a copy a person flagged since.
#[test]
fn only_the_confirms_own_leftover_is_taken() {
    let f = confirmed_s1("rework-2");
    let stopped = act(
        &f,
        &without("urn:cap:layer:take:inquiry-spam-b"),
        "confirmed-not-spam",
        "s1",
    );
    assert!(stopped.is_err());
    act(&f, &person(BRIAN), "flag-spam", "s1").unwrap();
    act(&f, &person(BRIAN), "confirmed-remove", "s1").unwrap();
    assert_eq!(spam_ids(&f), [("s1".into(), "flagged".into())]);
}

/// Point 3: a Remove that stopped between its two takes leaves the confirmed copy (the leftover
/// goes first), and a DIFFERENT action then loses nothing; Remove again finishes.
#[test]
fn a_remove_stopped_between_its_takes_is_finishable() {
    let f = fixture("rework-3", |m| m);
    spam(&f, "s1", "Invented spam.");
    let _ = act(
        &f,
        &without("urn:cap:layer:take:inquiry-spam-b"),
        "confirm-spam",
        "s1",
    );
    // Remove's first take, the leftover; then it stops.
    take_by_hand(&f, "inquiry-spam-b", "score");
    assert_eq!(spam_ids(&f), [("s1".into(), "confirmed".into())]);
    assert_eq!(rows(&view(&f)), 1);
    // A different action: Confirm as spam finishes the confirm and keeps the message.
    act(&f, &person(BRIAN), "confirm-spam", "s1").unwrap();
    assert_eq!(spam_ids(&f), [("s1".into(), "confirmed".into())]);
    act(&f, &person(BRIAN), "confirmed-remove", "s1").unwrap();
    assert!(pending(&f, "inquiry-spam-b").is_empty());

    // The state the old order left (confirmed copy taken, leftover pending): Confirm as spam
    // keeps the message under a new name and says so truly.
    let f = fixture("rework-3-old-order", |m| m);
    spam(&f, "s2", "Invented spam.");
    let _ = act(
        &f,
        &without("urn:cap:layer:take:inquiry-spam-b"),
        "confirm-spam",
        "s2",
    );
    take_by_hand(&f, "inquiry-spam-b", "confirmed");
    act(&f, &person(BRIAN), "confirm-spam", "s2").unwrap();
    let kept = pending(&f, "inquiry-spam-b");
    assert_eq!(kept.len(), 1, "never the last copy");
    assert_eq!(kept[0]["reason"], "confirmed");
    assert!(kept[0]["@id"]
        .as_str()
        .unwrap()
        .ends_with(":confirmed:1:r1"));
    assert_eq!(rows(&view(&f)), 1);
}

/// Point 5: a withdrawal that did not happen stays finishable after the inquiry is handled, by
/// Withdraw the example, and the words name the real cause.
#[test]
fn a_withdrawal_left_undone_is_finishable_after_the_inquiry_is_handled() {
    let f = confirmed_s1("rework-5");
    let said = act(
        &f,
        &without("urn:cap:layer:say:inquiry-example-b"),
        "confirmed-not-spam",
        "s1",
    )
    .unwrap();
    assert!(
        said.contains("you may not write to the examples layer"),
        "{said}"
    );
    assert!(!said.contains("refused"), "{said}");
    // A different action: the moved inquiry is marked handled.
    act(&f, &person(BRIAN), "respond", "s1").unwrap();
    assert!(pending(&f, "inquiry-b").is_empty());
    let html = view(&f);
    let moved = row(&html, "s1");
    assert!(moved.contains("moved back to your inquiries"), "{moved}");
    assert!(moved.contains(">Withdraw the example</button>"), "{moved}");
    assert!(!moved.contains(">Not spam</button>"), "{moved}");
    assert_eq!(
        act(&f, &person(BRIAN), "confirmed-not-spam", "s1").unwrap(),
        "Moved inquiry s1 from confirmed spam to your inquiries and withdrew its example."
    );
    assert!(!live(&f));
    assert_eq!(rows(&view(&f)), 0);
    assert_eq!(
        intents(&f)
            .iter()
            .filter(|i| i["intent"] == "train-ham")
            .count(),
        1
    );
}

/// Point 6: Not spam on the spam page, or on a held inquiry, withdraws an example a stopped
/// confirm left counting.
#[test]
fn not_spam_elsewhere_withdraws_a_live_example() {
    let f = fixture("rework-6", |m| m);
    spam(&f, "s1", "Invented, not spam.");
    let stopped = act(
        &f,
        &without("urn:cap:layer:out:inquiry-spam-b"),
        "confirm-spam",
        "s1",
    );
    assert!(stopped.is_err());
    assert!(live(&f));
    let said = act(&f, &person(BRIAN), "not-spam", "s1").unwrap();
    assert_eq!(
        said,
        "Moved inquiry s1 from spam to your inquiries and withdrew its example."
    );
    assert!(!live(&f));

    let f = fixture("rework-6-held", |m| m);
    arrive(
        &f,
        "inquiry-hold-b",
        Arrival {
            id: "h1",
            site: "a.example",
            text: "Invented.",
            reply_to: Some("h1@visitor.example"),
            reason: "score",
            received: "2026-12-20T09:00:00.000Z",
        },
    );
    let stopped = act(
        &f,
        &without("urn:cap:layer:out:inquiry-spam-b"),
        "held-spam",
        "h1",
    );
    assert!(stopped.is_err());
    assert!(live(&f));
    let said = act(&f, &person(BRIAN), "held-not-spam", "h1").unwrap();
    assert!(said.ends_with("and withdrew its example."), "{said}");
    assert!(!live(&f));
}

/// Point 7: a confirmed copy with no example counting is listed, with its actions.
#[test]
fn a_confirmed_copy_without_a_live_example_is_listed() {
    let f = confirmed_s1("rework-7");
    issue(
        &f.kernel,
        &person(BRIAN),
        Verb::Sink,
        "urn:layer:inquiry-example-b:say",
        &[(
            "content",
            &json!({
                "@id": "urn:layer:new",
                "@type": format!("{INQ}ExampleWithdrawal"),
                format!("{INQ}inquiry"): "s1",
            })
            .to_string(),
        )],
    )
    .unwrap();
    let html = view(&f);
    let only = row(&html, "s1");
    assert!(only.contains("no example of it counts"), "{only}");
    for label in ["Not spam", "Remove", "Block sender"] {
        assert!(only.contains(&format!(">{label}</button>")), "{only}");
    }
    act(&f, &person(BRIAN), "confirmed-not-spam", "s1").unwrap();
    assert_eq!(pending(&f, "inquiry-b").len(), 1);
    assert!(!view(&f).contains("<article"));
}

/// Point 8: a name or address with direction controls cannot reorder the sentence around it.
#[test]
fn visitor_text_inside_a_sentence_is_isolated() {
    let f = fixture("rework-8", |m| m);
    arrive_named(
        &f,
        "inquiry-spam-b",
        "s1",
        "Invented.",
        Some("Eve\u{202E}lin"),
    );
    act(&f, &person(BRIAN), "confirm-spam", "s1").unwrap();
    let html = view(&f);
    let only = row(&html, "s1");
    assert!(
        only.contains(
            "Name given: <bdi>Eve\u{202E}lin</bdi>. Reply address: <bdi>s1@visitor.example</bdi>."
        ),
        "{only}"
    );
    assert!(only.contains("Site: <bdi>shop.example</bdi>."), "{only}");
}

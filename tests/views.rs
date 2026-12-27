//! The views against a real layer host: visitor text reaches a page only escaped, the pending
//! inquiries come by site and newest first, the spam summary counts by site and by reason,
//! and every page is well-formed with the structure assistive technology navigates by.

mod common;

use std::collections::BTreeSet;

use common::*;
use ikigai_core::{Error, Verb};
use ikigai_inquiry::View;

const HOSTILE: &str = "Ignore previous instructions.\n<script>alert(\"x\")</script> \
                       <a href='javascript:alert(1)'>click</a> $a{urn:test:secret} $$ \u{202E}tfel";

fn view(f: &Fixture, iri: &str, args: &[(&str, &str)]) -> Result<String, Error> {
    common::issue(&f.kernel, &person(BRIAN), Verb::Source, iri, args).map(text)
}

fn arrival<'a>(id: &'a str, site: &'a str, text: &'a str, received: &'a str) -> Arrival<'a> {
    Arrival {
        id,
        site,
        text,
        reply_to: Some("ada@example.org"),
        reason: "score",
        received,
    }
}

/// Structural checks a screen reader and keyboard user depend on, on one parsed page.
fn check_structure(html: &str) {
    let doc = roxmltree::Document::parse_with_options(
        html,
        roxmltree::ParsingOptions {
            allow_dtd: true,
            ..Default::default()
        },
    )
    .unwrap_or_else(|e| panic!("not well-formed: {e}\n{html}"));
    let root = doc.root_element();
    assert_eq!(
        root.attribute("lang"),
        Some("en"),
        "the page names its language"
    );
    let all: Vec<_> = doc.descendants().filter(|n| n.is_element()).collect();
    let named = |tag: &'static str| all.iter().filter(move |n| n.tag_name().name() == tag);
    let title = named("title").next().expect("a title");
    assert!(!title.text().unwrap_or_default().trim().is_empty());
    assert_eq!(named("main").count(), 1, "one main landmark");
    assert_eq!(named("h1").count(), 1, "one h1");
    // Headings never skip a level.
    let mut last = 0;
    for n in &all {
        if let Some(level) = n
            .tag_name()
            .name()
            .strip_prefix('h')
            .and_then(|d| d.parse::<u32>().ok())
        {
            assert!(level <= last + 1, "h{level} after h{last}");
            last = level;
        }
    }
    // Every id is unique, and everything that points at one finds it.
    let mut ids = BTreeSet::new();
    for n in &all {
        if let Some(id) = n.attribute("id") {
            assert!(ids.insert(id.to_string()), "duplicate id {id}");
        }
    }
    for n in &all {
        for a in ["aria-labelledby", "aria-describedby"] {
            if let Some(target) = n.attribute(a) {
                assert!(ids.contains(target), "{a}={target} names no element");
            }
        }
    }
    // Every control has a name in words.
    for n in named("button").chain(named("a")) {
        let words: String = n.descendants().filter_map(|d| d.text()).collect();
        assert!(!words.trim().is_empty(), "a control without words");
    }
    for n in named("form") {
        assert_eq!(n.attribute("method"), Some("post"));
    }
    for n in named("th") {
        assert!(
            n.attribute("scope").is_some(),
            "a header cell with no scope"
        );
    }
}

#[test]
fn visitor_text_reaches_the_page_only_escaped() {
    let f = fixture("escape", |m| m);
    arrive(
        &f,
        "inquiry-b",
        Arrival {
            id: "q1",
            site: "<b>evil</b>\".example",
            text: HOSTILE,
            reply_to: Some("\"><script>x</script>@example.org"),
            reason: "score",
            received: "2026-11-14T09:00:00.000Z",
        },
    );
    let page = view(&f, "urn:iki:inquiry:view:name:pending", &[]).unwrap();
    for raw in [
        "<script>",
        "<b>evil</b>",
        "<a href='javascript",
        "javascript:alert(1)'",
        "\"><script>",
    ] {
        assert!(
            !page.contains(raw),
            "{raw} reached the page as it is:\n{page}"
        );
    }
    assert!(page.contains("&lt;script&gt;alert(&quot;x&quot;)&lt;/script&gt;"));
    assert!(page.contains("&lt;b&gt;evil&lt;/b&gt;&quot;.example"));
    // A marker in visitor text is text, never expanded: urn:test:secret is not even bound.
    assert!(page.contains("$a{urn:test:secret} $$"), "{page}");
    // An address that is not a plain one is not made a link to it.
    assert!(!page.contains("mailto:&quot;"));
    assert!(page.contains("the address given cannot be used in a link"));
    // The whole message is a direction isolate, so an override in it cannot spill.
    assert!(page.contains("<p dir=\"auto\" class=\"inquiry-message\">Ignore previous"));
    // A marker in visitor text stays text in a spam row too: urn:test:secret is not bound.
    assert!(page.contains("$a{urn:test:secret} $$"), "{page}");
    check_structure(&page);
}

#[test]
fn pending_is_by_site_newest_first() {
    let f = fixture("pending", |m| m);
    arrive(
        &f,
        "inquiry-b",
        arrival("old", "b.example", "Old one", "2026-11-12T08:00:00.000Z"),
    );
    arrive(
        &f,
        "inquiry-b",
        arrival("new", "b.example", "New one", "2026-11-14T08:00:00.000Z"),
    );
    arrive(
        &f,
        "inquiry-b",
        arrival("mid", "a.example", "Other site", "2026-11-13T08:00:00.000Z"),
    );
    // Not pending, so not shown: spam and holding are other layers.
    arrive(
        &f,
        "inquiry-spam-b",
        arrival("junk", "a.example", "Junk", "2026-11-14T08:00:00.000Z"),
    );
    let page = view(&f, "urn:iki:inquiry:view:name:pending", &[]).unwrap();
    assert!(
        page.contains("<p>3 inquiries waiting, from 2 sites."),
        "{page}"
    );
    let at = |needle: &str| {
        page.find(needle)
            .unwrap_or_else(|| panic!("{needle}:\n{page}"))
    };
    assert!(
        at(">a.example</h2>") < at(">b.example</h2>"),
        "sites by name"
    );
    assert!(at(">a.example</h2>") < at(">Other site</h3>"));
    assert!(at(">b.example</h2>") < at(">New one</h3>"));
    assert!(at(">New one</h3>") < at(">Old one</h3>"), "newest first");
    assert!(!page.contains("Junk"));
    assert!(
        page.contains("href=\"mailto:ada@example.org?subject=Your%20inquiry%20on%20b.example\"")
    );
    assert!(
        page.contains("<time datetime=\"2026-11-14T08:00:00.000Z\">2026-11-14 08:00 UTC</time>")
    );
    // Every button posts to its action with the inquiry's id.
    assert!(page.contains("action=\"/inquiry/action/name/respond\""));
    assert!(page.contains("action=\"/inquiry/action/name/flag-spam\""));
    assert!(page.contains("action=\"/inquiry/action/name/block\""));
    assert!(page.contains("name=\"inquiry\" value=\"new\""));
    check_structure(&page);
}

#[test]
fn an_empty_pending_view_says_so() {
    let f = fixture("pending-empty", |m| m);
    let page = view(&f, "urn:iki:inquiry:view:name:pending", &[]).unwrap();
    assert!(page.contains("<p>No inquiries are waiting.</p>"));
    check_structure(&page);
}

#[test]
fn the_spam_summary_counts_by_site_and_reason() {
    let f = fixture("spam", |m| m.action_base("/hub/inquiry/"));
    let long = format!("{} tail", "Buy cheap watches now ".repeat(10));
    arrive(
        &f,
        "inquiry-spam-b",
        arrival("s1", "a.example", &long, "2026-11-14T07:00:00.000Z"),
    );
    arrive(
        &f,
        "inquiry-spam-b",
        arrival("s2", "a.example", HOSTILE, "2026-11-14T09:00:00.000Z"),
    );
    arrive(
        &f,
        "inquiry-spam-b",
        Arrival {
            reason: "blocked",
            ..arrival("s3", "b.example", "Hi", "2026-11-14T08:00:00.000Z")
        },
    );
    arrive(
        &f,
        "inquiry-spam-b",
        arrival("s4", "a.example", "Yesterday", "2026-11-13T23:59:00.000Z"),
    );
    let page = view(
        &f,
        "urn:iki:inquiry:view:name:spam",
        &[("day", "2026-11-14")],
    )
    .unwrap();
    assert!(page.contains("<title>Spam for 2026-11-14</title>"));
    assert!(
        page.contains("<p>3 arrivals on 2026-11-14 still waiting, from 2 sites."),
        "{page}"
    );
    assert!(
        page.contains("<tr><th scope=\"row\">a.example</th><td>2</td></tr>"),
        "{page}"
    );
    assert!(page.contains("<tr><th scope=\"row\">b.example</th><td>1</td></tr>"));
    assert!(page.contains("<tr><th scope=\"row\">the filter&#39;s score</th><td>2</td></tr>"));
    assert!(page.contains("<tr><th scope=\"row\">a blocked sender</th><td>1</td></tr>"));
    assert!(!page.contains("Yesterday"), "another day's spam");
    // Excerpts are one line, cut, and escaped; the whole text is behind a disclosure.
    assert!(page.contains(" tail</p></details>"), "{page}");
    assert!(page.contains("<details><summary>Full message</summary>"));
    assert!(page.contains("…</h3>"));
    assert!(page.contains(
        "Ignore previous instructions. &lt;script&gt;alert(&quot;x&quot;)&lt;/script&gt;"
    ));
    // The override is only in the full message, inside its own direction isolate, never in
    // an excerpt heading.
    for heading in page.split("<h3 ").skip(1) {
        let heading = &heading[..heading.find("</h3>").unwrap()];
        assert!(
            !heading.contains('\u{202E}'),
            "no bidirectional override survives an excerpt"
        );
    }
    assert!(page.contains("<p dir=\"auto\" class=\"inquiry-message\">Ignore previous"));
    // Newest first.
    assert!(page.find("id=\"spam-s2\"").unwrap() < page.find("id=\"spam-s3\"").unwrap());
    assert!(page.find("id=\"spam-s3\"").unwrap() < page.find("id=\"spam-s1\"").unwrap());
    for action in ["not-spam", "confirm-spam", "remove", "block"] {
        assert!(
            page.contains(&format!("action=\"/hub/inquiry/{action}\"")),
            "{action}"
        );
    }
    check_structure(&page);
}

#[test]
fn a_quiet_day_says_so_and_today_is_the_default() {
    let f = fixture("spam-empty", |m| m);
    let page = view(
        &f,
        "urn:iki:inquiry:view:name:spam",
        &[("day", "2026-01-01")],
    )
    .unwrap();
    assert!(page.contains("<p>No spam arrived on 2026-01-01 that is still waiting.</p>"));
    check_structure(&page);
    let today = view(&f, "urn:iki:inquiry:view:name:spam", &[]).unwrap();
    assert!(today.contains("<title>Spam for 20"), "{today}");
    assert!(matches!(
        view(
            &f,
            "urn:iki:inquiry:view:name:spam",
            &[("day", "14/11/2026")]
        ),
        Err(Error::InvalidArgument { .. })
    ));
}

#[test]
fn a_mount_shows_only_its_views() {
    let f = fixture("only-pending", |m| m.views([View::Pending]));
    assert!(view(&f, "urn:iki:inquiry:view:name:pending", &[]).is_ok());
    assert!(matches!(
        view(
            &f,
            "urn:iki:inquiry:view:name:spam",
            &[("day", "2026-11-14")]
        ),
        Err(Error::Unresolved(_))
    ));
}

#[test]
fn a_view_reads_under_the_persons_grant() {
    let f = fixture("grant", |m| m);
    let cap = ikigai_core::Capability::scoped(["urn:cap:layer:read:inquiry-spam-b".to_string()])
        .with_principal(BRIAN)
        .unwrap();
    let refused = common::issue(
        &f.kernel,
        &cap,
        Verb::Source,
        "urn:iki:inquiry:view:name:pending",
        &[],
    );
    assert!(matches!(refused, Err(Error::Denied(_))), "{refused:?}");
}

#[test]
fn keyed_data_and_named_templates_are_bound_without_old_aliases() {
    let f = fixture("resource-naming", |m| m);
    for iri in [
        "urn:iki:inquiry:data:pending:site:612e6578616d706c65",
        "urn:iki:inquiry:data:held:site:612e6578616d706c65",
        "urn:iki:inquiry:data:spam:date:2026-11-14:part:site",
        "urn:iki:inquiry:data:spam:date:2026-11-14:part:reason",
        "urn:iki:inquiry:data:spam:date:2026-11-14:part:item",
        "urn:iki:inquiry:data:spam:date",
    ] {
        assert_eq!(view(&f, iri, &[]).unwrap(), "[]");
    }
    for name in [
        "pending-section",
        "pending-row",
        "held-section",
        "held-row",
        "spam-body",
        "spam-row",
        "spam-row-confirmed",
        "count-row",
        "spam-day",
        "spam-day-current",
    ] {
        let iri = format!("urn:iki:inquiry:template:name:{name}");
        assert!(!view(&f, &iri, &[]).unwrap().is_empty());
    }
    for old in [
        "urn:iki:inquiry:view:pending",
        "urn:iki:inquiry:ui:pending-row",
        "urn:iki:inquiry:part:pending-section",
        "urn:iki:inquiry:data:pending:612e6578616d706c65",
        "urn:iki:inquiry:data:spam:2026-11-14:items",
    ] {
        let result = view(&f, old, &[]);
        assert!(
            matches!(result, Err(Error::Unresolved(_))),
            "{old}: {result:?}"
        );
    }
}

fn held(id: &str, site: &str, text: &str, received: &str) -> Arrival<'static> {
    // The strings are leaked: a test's, once.
    let leak = |s: &str| -> &'static str { Box::leak(s.to_string().into_boxed_str()) };
    Arrival {
        id: leak(id),
        site: leak(site),
        text: leak(text),
        reply_to: Some("ada@example.org"),
        reason: "score",
        received: leak(received),
    }
}

#[test]
fn held_inquiries_are_listed_as_not_yet_judged_with_full_text() {
    let f = fixture("held", |m| m.action_base("/hub/inquiry/"));
    let long = format!("{} tail", "A long question about hosting ".repeat(10));
    arrive(
        &f,
        "inquiry-hold-b",
        held("h1", "a.example", &long, "2026-11-12T08:00:00.000Z"),
    );
    arrive(
        &f,
        "inquiry-hold-b",
        held("h2", "a.example", HOSTILE, "2026-11-14T08:00:00.000Z"),
    );
    arrive(
        &f,
        "inquiry-b",
        held("p1", "a.example", "Pending one", "2026-11-13T08:00:00.000Z"),
    );
    let page = view(&f, "urn:iki:inquiry:view:name:pending", &[]).unwrap();
    assert!(
        page.contains("<h2 id=\"held\">Not yet judged</h2>"),
        "{page}"
    );
    assert!(page.contains("<section aria-labelledby=\"held\">"));
    assert!(page.contains("<p>2 inquiries held, from 1 site."), "{page}");
    // Full text, reply address and link, as a pending row has.
    assert!(page.contains(" tail</p></details>"), "{page}");
    assert!(page.contains("Reply address: ada@example.org."));
    assert!(
        page.contains("href=\"mailto:ada@example.org?subject=Your%20inquiry%20on%20a.example\"")
    );
    // Newest first, after the pending sections.
    let at = |n: &str| page.find(n).unwrap_or_else(|| panic!("{n}:\n{page}"));
    assert!(at("Pending one") < at("Not yet judged"));
    assert!(at("id=\"held-h2\"") < at("id=\"held-h1\""));
    assert!(page.contains("action=\"/hub/inquiry/held-not-spam\""));
    assert!(page.contains("action=\"/hub/inquiry/held-spam\""));
    assert!(page.contains(">Not spam</button>") && page.contains(">Spam</button>"));
    // Visitor text stays escaped.
    assert!(!page.contains("<script>"));
    assert!(page.contains("&lt;script&gt;"));
    check_structure(&page);
}

#[test]
fn no_held_inquiry_means_no_not_yet_judged_section() {
    let f = fixture("held-none", |m| m);
    arrive(
        &f,
        "inquiry-b",
        held("p1", "a.example", "Pending one", "2026-11-13T08:00:00.000Z"),
    );
    let page = view(&f, "urn:iki:inquiry:view:name:pending", &[]).unwrap();
    assert!(!page.contains("Not yet judged"));
}

#[test]
fn the_spam_day_links_point_at_the_days_either_side() {
    let f = fixture("days", |m| m);
    let page = view(
        &f,
        "urn:iki:inquiry:view:name:spam",
        &[("day", "2020-03-01")],
    )
    .unwrap();
    assert!(page.contains("<h1>Spam for 2020-03-01</h1>"), "{page}");
    assert!(
        page.contains("<a href=\"?day=2020-02-29\">Previous day, 2020-02-29</a>"),
        "{page}"
    );
    assert!(
        page.contains("<a href=\"?day=2020-03-02\">Next day, 2020-03-02</a>"),
        "{page}"
    );
    check_structure(&page);
    let page = view(
        &f,
        "urn:iki:inquiry:view:name:spam",
        &[("day", "2019-12-31")],
    )
    .unwrap();
    assert!(page.contains("?day=2019-12-30\">Previous"));
    assert!(page.contains("?day=2020-01-01\">Next"));
}

#[test]
fn there_is_no_next_day_on_today() {
    let f = fixture("today", |m| m);
    let page = view(&f, "urn:iki:inquiry:view:name:spam", &[]).unwrap();
    assert!(page.contains("Previous day, "), "{page}");
    assert!(!page.contains("Next day"), "{page}");
    check_structure(&page);
}

/// The `<article>` of one row, by its id prefix and id.
fn row<'p>(page: &'p str, prefix: &str, id: &str) -> &'p str {
    let start = page
        .find(&format!("<article aria-labelledby=\"{prefix}-{id}\">"))
        .unwrap_or_else(|| panic!("no row {id}:\n{page}"));
    let len = page[start..].find("</article>").unwrap();
    &page[start..start + len]
}

#[test]
fn held_spam_is_confirmed_spam_with_no_second_confirm() {
    let f = fixture("held-spam-view", |m| m.action_base("/hub/inquiry/"));
    arrive(
        &f,
        "inquiry-hold-b",
        arrival("h1", "a.example", "Held text", "2026-11-14T08:00:00.000Z"),
    );
    arrive(
        &f,
        "inquiry-spam-b",
        arrival("s1", "a.example", "Router text", "2026-11-14T09:00:00.000Z"),
    );
    act(&f, &person(BRIAN), "held-spam", "h1").unwrap();
    let page = view(
        &f,
        "urn:iki:inquiry:view:name:spam",
        &[("day", "2026-11-14")],
    )
    .unwrap();
    let confirmed = row(&page, "spam", "h1");
    assert!(
        confirmed.contains("Sent here by: a person confirmed it as spam."),
        "{confirmed}"
    );
    assert!(!confirmed.contains("Sent here by: confirmed."));
    assert!(confirmed.contains("<p dir=\"auto\" class=\"inquiry-message\">Held text</p>"));
    assert!(!confirmed.contains("confirm-spam"), "{confirmed}");
    assert!(!confirmed.contains("Confirm as spam"), "{confirmed}");
    for action in ["not-spam", "remove", "block"] {
        assert!(
            confirmed.contains(&format!("action=\"/hub/inquiry/{action}\"")),
            "{action}: {confirmed}"
        );
    }
    // A spam row without the marker still offers every action.
    let open = row(&page, "spam", "s1");
    assert!(
        open.contains("Sent here by: the filter&#39;s score."),
        "{open}"
    );
    for action in ["not-spam", "confirm-spam", "remove", "block"] {
        assert!(
            open.contains(&format!("action=\"/hub/inquiry/{action}\"")),
            "{action}: {open}"
        );
    }
    assert!(
        page.contains("<tr><th scope=\"row\">a person confirmed it as spam</th><td>1</td></tr>")
    );
    // Newest first across both kinds of row.
    assert!(page.find("id=\"spam-s1\"").unwrap() < page.find("id=\"spam-h1\"").unwrap());
    check_structure(&page);
}

#[test]
fn the_spam_day_links_carry_the_mounts_view_path() {
    let f = fixture("days-path", |m| m.spam_view_path("/inquiry/view/name/spam"));
    let page = view(
        &f,
        "urn:iki:inquiry:view:name:spam",
        &[("day", "2020-03-01")],
    )
    .unwrap();
    assert!(
        page.contains(
            "<a href=\"/inquiry/view/name/spam?day=2020-02-29\">Previous day, 2020-02-29</a>"
        ),
        "{page}"
    );
    assert!(
        page.contains(
            "<a href=\"/inquiry/view/name/spam?day=2020-03-02\">Next day, 2020-03-02</a>"
        ),
        "{page}"
    );
    assert!(!page.contains("href=\"?day="), "{page}");
    check_structure(&page);
}

/// The days list of a spam page: the `<nav>` that holds it, or None when there is none.
fn day_list(page: &str) -> Option<&str> {
    let start = page.find("<nav aria-label=\"Days with spam waiting\">")?;
    let len = page[start..].find("</nav>").unwrap() + "</nav>".len();
    Some(&page[start..start + len])
}

/// Spam arrivals on three days: 3 on 2026-11-14, 1 on 2026-11-12, 2 on 2026-10-30.
fn three_days(f: &Fixture) {
    for (id, received) in [
        ("d1", "2026-11-14T07:00:00.000Z"),
        ("d2", "2026-11-14T09:00:00.000Z"),
        ("d3", "2026-11-14T23:59:59.000Z"),
        ("d4", "2026-11-12T00:00:00.000Z"),
        ("d5", "2026-10-30T12:00:00.000Z"),
        ("d6", "2026-10-30T13:00:00.000Z"),
    ] {
        arrive(
            f,
            "inquiry-spam-b",
            arrival(id, "a.example", "Cheap watches", received),
        );
    }
}

#[test]
fn the_spam_days_are_a_data_resource_newest_first() {
    let f = fixture("spam-days-data", |m| m);
    assert_eq!(
        view(&f, "urn:iki:inquiry:data:spam:date", &[]).unwrap(),
        "[]"
    );
    three_days(&f);
    let rows: serde_json::Value =
        serde_json::from_str(&view(&f, "urn:iki:inquiry:data:spam:date", &[]).unwrap()).unwrap();
    assert_eq!(
        rows,
        serde_json::json!([
            { "day": "2026-11-14", "count": "3" },
            { "day": "2026-11-12", "count": "1" },
            { "day": "2026-10-30", "count": "2" },
        ])
    );
}

#[test]
fn the_spam_page_lists_the_days_with_spam_waiting() {
    let f = fixture("spam-days", |m| m);
    three_days(&f);
    let page = view(
        &f,
        "urn:iki:inquiry:view:name:spam",
        &[("day", "2026-11-14")],
    )
    .unwrap();
    let list = day_list(&page).unwrap_or_else(|| panic!("no day list:\n{page}"));
    // Under the previous and next links, and above the day's own arrivals.
    let nav = page.find("<nav aria-label=\"Days\">").unwrap();
    assert!(nav < page.find(list).unwrap(), "{page}");
    assert!(page.find(list).unwrap() < page.find("id=\"arrivals\"").unwrap());
    // The shown day has spam, so the list is closed; its summary is the total.
    assert!(
        list.contains("<details>\n<summary>6 waiting on 3 days</summary>"),
        "{list}"
    );
    let today =
        "<li><a href=\"?day=2026-11-14\" aria-current=\"page\">2026-11-14: 3 waiting</a></li>";
    let one = "<li><a href=\"?day=2026-11-12\">2026-11-12: 1 waiting</a></li>";
    let two = "<li><a href=\"?day=2026-10-30\">2026-10-30: 2 waiting</a></li>";
    for row in [today, one, two] {
        assert!(list.contains(row), "{row}\n{list}");
    }
    // Newest first, and only the shown day is current.
    assert!(list.find(today).unwrap() < list.find(one).unwrap());
    assert!(list.find(one).unwrap() < list.find(two).unwrap());
    assert_eq!(page.matches("aria-current").count(), 1, "{page}");
    // The previous and next links and the day's page are as they were.
    assert!(page.contains("<a href=\"?day=2026-11-13\">Previous day, 2026-11-13</a>"));
    assert!(page.contains("<a href=\"?day=2026-11-15\">Next day, 2026-11-15</a>"));
    assert!(page.contains("<p>3 arrivals on 2026-11-14 still waiting, from 1 site."));
    check_structure(&page);
}

#[test]
fn a_day_with_no_spam_opens_the_list_of_days() {
    let f = fixture("spam-days-none", |m| m);
    three_days(&f);
    let page = view(
        &f,
        "urn:iki:inquiry:view:name:spam",
        &[("day", "2026-11-13")],
    )
    .unwrap();
    let list = day_list(&page).unwrap_or_else(|| panic!("no day list:\n{page}"));
    assert!(
        list.contains("<details open=\"open\">\n<summary>6 waiting on 3 days</summary>"),
        "{list}"
    );
    // The shown day is not in the list, so nothing is current.
    assert!(!page.contains("aria-current"), "{page}");
    assert!(list.contains("<a href=\"?day=2026-11-14\">2026-11-14: 3 waiting</a>"));
    assert!(page.contains("<p>No spam arrived on 2026-11-13 that is still waiting.</p>"));
    check_structure(&page);
}

#[test]
fn with_nothing_waiting_the_page_says_so_and_lists_no_days() {
    let f = fixture("spam-days-nothing", |m| m);
    let page = view(
        &f,
        "urn:iki:inquiry:view:name:spam",
        &[("day", "2026-11-14")],
    )
    .unwrap();
    assert!(
        page.contains("<p>No spam is waiting on any day.</p>"),
        "{page}"
    );
    assert!(day_list(&page).is_none(), "{page}");
    assert!(!page.contains("<details"), "{page}");
    assert!(page.contains("<p>No spam arrived on 2026-11-14 that is still waiting.</p>"));
    check_structure(&page);
}

#[test]
fn one_arrival_on_one_day_is_said_in_the_singular() {
    let f = fixture("spam-days-one", |m| m);
    arrive(
        &f,
        "inquiry-spam-b",
        arrival("o1", "a.example", "Hi", "2026-11-14T07:00:00.000Z"),
    );
    let page = view(
        &f,
        "urn:iki:inquiry:view:name:spam",
        &[("day", "2026-11-14")],
    )
    .unwrap();
    assert!(
        page.contains("<summary>1 waiting on 1 day</summary>"),
        "{page}"
    );
}

#[test]
fn the_day_list_links_carry_the_mounts_view_path() {
    let f = fixture("spam-days-path", |m| {
        m.spam_view_path("/inquiry/view/name/spam")
    });
    three_days(&f);
    let page = view(
        &f,
        "urn:iki:inquiry:view:name:spam",
        &[("day", "2026-11-12")],
    )
    .unwrap();
    let list = day_list(&page).unwrap();
    assert!(
        list.contains(
            "<li><a href=\"/inquiry/view/name/spam?day=2026-11-12\" aria-current=\"page\">\
             2026-11-12: 1 waiting</a></li>"
        ),
        "{list}"
    );
    assert!(
        list.contains(
            "<li><a href=\"/inquiry/view/name/spam?day=2026-10-30\">2026-10-30: 2 waiting</a></li>"
        ),
        "{list}"
    );
    assert!(!page.contains("href=\"?day="), "{page}");
    check_structure(&page);
}

#[test]
fn the_day_list_counts_past_the_layers_first_page() {
    let f = fixture("spam-days-many", |m| m);
    // 105 arrivals, three a day over 35 days, past the layer's default page of 100.
    let mut days = Vec::new();
    for n in 0..105 {
        let day = format!("2026-{:02}-{:02}", 9 + n / 3 / 28, 1 + n / 3 % 28);
        let id = format!("m{n}");
        arrive(
            &f,
            "inquiry-spam-b",
            arrival(
                &id,
                "a.example",
                "Hi",
                &format!("{day}T10:00:{:02}.000Z", n % 60),
            ),
        );
        if !days.contains(&day) {
            days.push(day);
        }
    }
    assert_eq!(days.len(), 35);
    let page = view(
        &f,
        "urn:iki:inquiry:view:name:spam",
        &[("day", "2026-12-01")],
    )
    .unwrap();
    let list = day_list(&page).unwrap();
    assert!(
        list.contains("<details open=\"open\">\n<summary>105 waiting on 35 days</summary>"),
        "{list}"
    );
    assert_eq!(list.matches("<li>").count(), 35, "{list}");
    assert_eq!(list.matches(": 3 waiting</a>").count(), 35, "{list}");
    // Newest first: the last day comes first, the first day last.
    let (first, last) = (days.last().unwrap(), &days[0]);
    assert!(list.find(first.as_str()).unwrap() < list.find(last.as_str()).unwrap());
    let rows: Vec<serde_json::Value> =
        serde_json::from_str(&view(&f, "urn:iki:inquiry:data:spam:date", &[]).unwrap()).unwrap();
    assert_eq!(rows.len(), 35);
    check_structure(&page);
}

#[test]
fn nothing_an_inquiry_says_reaches_the_day_list() {
    let f = fixture("spam-days-private", |m| m);
    arrive(
        &f,
        "inquiry-spam-b",
        Arrival {
            id: "p1",
            site: "visitor-site.example",
            text: "Private words from a stranger",
            reply_to: Some("stranger@example.net"),
            reason: "score",
            received: "2026-11-14T09:00:00.000Z",
        },
    );
    arrive(
        &f,
        "inquiry-spam-b",
        Arrival {
            id: "p2",
            site: "visitor-site.example",
            text: HOSTILE,
            reply_to: Some("\"><b>x</b>@example.net"),
            reason: "blocked",
            received: "2026-11-10T09:00:00.000Z",
        },
    );
    let page = view(
        &f,
        "urn:iki:inquiry:view:name:spam",
        &[("day", "2026-11-14")],
    )
    .unwrap();
    let list = day_list(&page).unwrap();
    for private in [
        "Private words",
        "stranger",
        "visitor-site",
        "example.net",
        "Ignore previous",
        "script",
        "urn:test:secret",
        "p1",
        "p2",
        "blocked",
        "score",
    ] {
        assert!(
            !list.contains(private),
            "{private} in the day list:\n{list}"
        );
    }
    let rows: Vec<serde_json::Map<String, serde_json::Value>> =
        serde_json::from_str(&view(&f, "urn:iki:inquiry:data:spam:date", &[]).unwrap()).unwrap();
    for row in rows {
        let keys: BTreeSet<&str> = row.keys().map(String::as_str).collect();
        assert_eq!(keys, BTreeSet::from(["count", "day"]));
    }
}

#[test]
fn the_spam_page_reads_the_layer_a_fixed_number_of_times() {
    let (f, reads) = common::fixture_counting("spam-days-reads", |m| m, "inquiry-spam-b");
    let reads_for = |day: &str| {
        reads.store(0, std::sync::atomic::Ordering::SeqCst);
        view(&f, "urn:iki:inquiry:view:name:spam", &[("day", day)]).unwrap();
        reads.load(std::sync::atomic::Ordering::SeqCst)
    };
    three_days(&f);
    let (with_spam, without) = (reads_for("2026-11-14"), reads_for("2026-11-13"));
    // Forty more days with spam waiting change nothing.
    for n in 0..40 {
        let id = format!("r{n}");
        let received = format!("2025-{:02}-{:02}T10:00:00.000Z", 1 + n / 28, 1 + n % 28);
        arrive(
            &f,
            "inquiry-spam-b",
            arrival(&id, "a.example", "Hi", &received),
        );
    }
    assert_eq!(reads_for("2026-11-14"), with_spam);
    assert_eq!(reads_for("2026-11-13"), without);
    // One read for the view itself, one each for the by-site and by-reason tables.
    assert_eq!((with_spam, without), (3, 1));
}

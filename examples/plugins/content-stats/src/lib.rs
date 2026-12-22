//! Posts and words by month: a page of components with a table and a form, a page of its own HTML with a chart, and a
//! dashboard card. The numbers follow posts as they're saved (`stats.rs`); posts from before the plugin was turned on
//! are counted with a button.

mod stats;

use anvilpress_plugin::prelude::*;
use serde_json::json;

use stats::Stats;

/// Posts looked at in one go, so a call stays well within its second...
const BATCH: u64 = 100;

const MONTHS_PER_PAGE: u32 = 12;

// Told about every change of a post: published, edited, put in the trash...
action!(post_saved, |post| {
    let mut stats = Stats::load()?;
    stats.update(&post);
    stats.save()
});

action!(post_deleted, |post| {
    let mut stats = Stats::load()?;
    stats.remove(post.id);
    stats.save()
});

// The page of components; the chart is a page with a frame, which only asks for actions...
admin_page!(|request| {
    use admin::{Button, Cell, Component, Form, Link, Page, Stat, Table, Tone};

    let stats = Stats::load()?;
    let goal = goal()?;
    let total = stats.total();
    let months = stats.months();
    let page = request.page_number();

    let mut table = Table::new(["Month", "Posts", "Words", "Words a post", "Goal"])
        .empty("No published posts counted yet.")
        .paginate(page, MONTHS_PER_PAGE, months.len() as u64);
    let skipped = (page - 1).saturating_mul(MONTHS_PER_PAGE.into());
    for (month, total) in months
        .iter()
        .skip(usize::try_from(skipped).unwrap_or(usize::MAX))
        .take(MONTHS_PER_PAGE as usize)
    {
        table = table.row([
            Cell::text(month),
            Cell::text(total.posts),
            Cell::text(total.words),
            Cell::text(total.words / total.posts),
            match goal {
                Some(goal) if total.posts >= goal => Cell::badge("Met", Tone::Success),
                Some(goal) => Cell::badge(format!("{} short", goal - total.posts), Tone::Warning),
                None => Cell::text("—"),
            },
        ]);
    }

    let mut form = Form::new("set_goal").title("Goal").submit("Save the goal");
    if let Some(goal) = goal {
        form = form.value("goal", goal);
    }

    // Counting goes on from where the last batch ended...
    let from: u64 = request
        .query
        .get("from")
        .and_then(|from| from.parse().ok())
        .filter(|from| (1..=u64::from(u32::MAX)).contains(from))
        .unwrap_or(1);

    Ok(Page::new([
        Component::stats([
            Stat::new("Published posts", total.posts),
            Stat::new("Words", total.words),
            Stat::new("Months with posts", months.len()),
        ]),
        table.into(),
        Component::buttons([Button::link("See the chart", Link::page("chart"))]),
        form.into(),
        Component::heading("Older posts"),
        Component::text(
            "Posts are counted when they're saved. Count the ones published before this plugin was turned on by their \
             numbers, a hundred at a time.",
        ),
        Component::buttons([
            Button::action(format!("Count posts {from} to {}", from + BATCH - 1), "count").value("from", from),
        ]),
    ]))
});

admin_action!(|request| {
    use admin::{ActionReply, Link};

    match request.action.as_str() {
        "set_goal" => match number(&request, "goal") {
            Some(goal) => {
                storage::set("goal", &goal)?;
                Ok(ActionReply::done("Goal saved."))
            }
            None if request.data.contains_key("goal") => Err(reject("goal", "The goal is a whole number.")),
            None => {
                storage::delete("goal")?;
                Ok(ActionReply::done("Goal removed."))
            }
        },
        "count" => {
            let Some(from) = number(&request, "from").filter(|from| *from <= u32::MAX.into()) else {
                return Err(reject("from", "Start from a post's number."));
            };
            let mut stats = Stats::load()?;
            let mut counted = 0;
            for id in from..from + BATCH {
                match content::post(id)? {
                    Some(post) => {
                        stats.update(&post);
                        counted += 1;
                    }
                    None => stats.remove(id),
                }
            }
            stats.save()?;
            let next = from + BATCH;

            Ok(
                ActionReply::done(format!("{counted} published among posts {from} to {}.", next - 1))
                    .to(Link::page("months").query("from", next)),
            )
        }
        // The chart's: a year's months, and the years to choose from; the latest when it asks for none...
        "year" => {
            let stats = Stats::load()?;
            let years = stats.years();
            let year = number(&request, "year")
                .and_then(|year| u16::try_from(year).ok())
                .filter(|year| years.contains(year))
                .or_else(|| years.first().copied());
            let months: Vec<_> = year
                .map(|year| stats.year(year))
                .into_iter()
                .flatten()
                .map(|total| json!({ "posts": total.posts, "words": total.words }))
                .collect();

            Ok(ActionReply::data(
                json!({ "year": year, "years": years, "months": months, "goal": goal()? }),
            ))
        }
        other => Err(Error::msg(format!("there is no action {other}"))),
    }
});

dashboard_card!(|_request| {
    use admin::{Button, Card, Component, Link, Stat};

    let stats = Stats::load()?;
    let total = stats.total();
    let mut items = vec![
        Stat::new("Published posts", total.posts),
        Stat::new("Words", total.words),
    ];
    // Plugins have no clock, so this is the latest month with a post rather than the current one...
    if let Some((month, latest)) = stats.months().first() {
        let stat = Stat::new(format!("Posts in {month}"), latest.posts);
        items.push(match goal()? {
            Some(goal) => stat.note(format!("The goal is {goal}")),
            None => stat,
        });
    }

    Ok(Card::new([
        Component::stats(items),
        Component::buttons([
            Button::link("By month", Link::page("months")),
            Button::link("Chart", Link::page("chart")),
        ]),
    ]))
});

/// Posts a month to aim for, if someone set a goal...
fn goal() -> Result<Option<u64>> {
    storage::get("goal")
}

/// A whole number from an action's data...
fn number(request: &admin::ActionRequest, key: &str) -> Option<u64> {
    request.data.get(key).and_then(|value| value.as_u64())
}

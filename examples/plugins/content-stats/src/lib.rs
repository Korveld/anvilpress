//! Posts and words by month: a page of components with a table and a form, a page of its own HTML with a chart, and a
//! dashboard card. The numbers follow posts as they're saved (`stats.rs`); posts from before the plugin was turned on
//! are counted with a button, from the list of what's published.

mod stats;

use anvilpress_plugin::content::ListRequest;
use anvilpress_plugin::prelude::*;
use serde_json::json;

use stats::{Stats, Total, month_of};

/// Posts counted in one go, so a call stays well within its second: a few pages of the list...
const BATCH: u32 = PAGES * PER_PAGE;
const PAGES: u32 = 5;
const PER_PAGE: u32 = 20;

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
    use admin::{Button, Cell, Component, Form, Link, Page, Stat, Table, Tone, Variant};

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

    // Counting everything takes a batch at a time; the action leads back here for the next one...
    let batch: u32 = request
        .query
        .get("batch")
        .and_then(|batch| batch.parse().ok())
        .unwrap_or(1);
    let count = if batch > 1 {
        Button::action("Count the next posts", "count")
            .value("batch", batch)
            .variant(Variant::Primary)
    } else {
        Button::action("Count all posts", "count").value("batch", 1)
    };

    Ok(Page::new([
        Component::stats([
            Stat::new("Published posts", total.posts),
            Stat::new("Words", total.words),
            Stat::new("Months with posts", months.len()),
        ]),
        table.into(),
        Component::buttons([Button::link("See the chart", Link::page("chart"))]),
        form.into(),
        Component::heading("Count again"),
        Component::text(format!(
            "Posts are counted when they're saved. Count them all after turning this plugin on, or after changing the \
             site's time zone, {BATCH} at a time.",
        )),
        Component::buttons([count]),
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
            let batch = request.data["batch"]
                .as_u64()
                .and_then(|batch| u32::try_from(batch).ok());
            let Some(batch) = batch else {
                return Err(reject("batch", "There is no such batch."));
            };
            let mut stats = Stats::load()?;
            if batch == 1 {
                stats = stats.cleared();
            }
            // The oldest first, so a post published in between doesn't move the others to another page...
            let first = (batch - 1) * PAGES + 1;
            let mut total = 0;
            for page in first..first + PAGES {
                let request = ListRequest::new(Kind::Post).page(page).per_page(PER_PAGE);
                let listing = content::list(&request.oldest_first().with_content())?;
                for post in &listing.items {
                    if let Some(content) = &post.content {
                        stats.count(post.id, &post.published_at_local, content);
                    }
                }
                total = listing.total;
                if u64::from(page * PER_PAGE) >= total {
                    break;
                }
            }
            stats.save()?;

            let counted = u64::from(batch * BATCH);
            Ok(if counted < total {
                ActionReply::done(format!("Counted {counted} of {total} posts."))
                    .to(Link::page("months").query("batch", batch + 1))
            } else {
                ActionReply::done(format!("Counted all posts: {total}.")).to(Link::page("months"))
            })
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
    let this_month = match month_of(&time::now()?.local) {
        Some((year, month)) => stats.year(year)[usize::from(month) - 1],
        None => Total::default(),
    };
    let posts = Stat::new("Posts this month", this_month.posts);

    let stats = Component::stats([
        match goal()? {
            Some(goal) => posts.note(format!("The goal is {goal}")),
            None => posts,
        },
        Stat::new("Published posts", total.posts),
        Stat::new("Words", total.words),
    ]);

    Ok(Card::new([
        stats,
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

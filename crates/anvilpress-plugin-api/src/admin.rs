//! A plugin's own pages in the admin. The manifest declares them (`[[page]]`) with their actions and the fields each
//! action takes; the plugin answers with components, which AnvilPress checks and draws with its own templates, so a
//! page never holds the plugin's HTML or JavaScript.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::{Entry, Kind, Meta};

/// The function a plugin exports to describe its admin pages...
pub const ADMIN_PAGE: &str = "admin_page";

/// The function a plugin exports to carry out its pages' actions...
pub const ADMIN_ACTION: &str = "admin_action";

/// The function a plugin exports to fill its cards on the dashboard...
pub const DASHBOARD_CARD: &str = "dashboard_card";

/// The function a plugin exports to fill its columns in the lists of posts and pages...
pub const LIST_COLUMN: &str = "list_column";

/// What a person may do in the admin, from the least to the most...
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Author,
    Editor,
    Admin,
}

/// Who opened the page or sent the action...
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct User {
    pub id: u64,
    pub name: String,
    pub role: Role,
}

/// What `admin_page` gets: which of the plugin's pages, for whom, and the address's query (`?status=new&page=2`)...
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PageRequest {
    pub page: String,
    pub user: User,
    pub query: BTreeMap<String, String>,
}

impl PageRequest {
    /// The number in `?page=`, for a table with pages; 1 without one...
    pub fn page_number(&self) -> u64 {
        self.query
            .get("page")
            .and_then(|page| page.parse().ok())
            .filter(|page| *page > 0)
            .unwrap_or(1)
    }
}

/// What `admin_page` answers: the page's components, from top to bottom...
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Page {
    pub components: Vec<Component>,
}

impl Page {
    pub fn new(components: impl IntoIterator<Item = Component>) -> Self {
        Self {
            components: components.into_iter().collect(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tone {
    #[default]
    Neutral,
    Accent,
    Success,
    Warning,
    Danger,
}

/// A part of a page. Every text in it is shown as text: markup is escaped...
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Component {
    Heading(Heading),
    Text(Text),
    Alert(Alert),
    Stats(Stats),
    Table(Table),
    Form(Form),
    Buttons(Buttons),
    Tabs(Tabs),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Heading {
    pub text: String,
}

/// A paragraph...
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Text {
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Alert {
    pub text: String,
    #[serde(default)]
    pub tone: Tone,
}

/// A row of cards, each with a number...
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stats {
    pub items: Vec<Stat>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stat {
    pub label: String,
    pub value: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

impl Stat {
    pub fn new(label: impl Into<String>, value: impl ToString) -> Self {
        Self {
            label: label.into(),
            value: value.to_string(),
            note: None,
        }
    }

    pub fn note(mut self, note: impl Into<String>) -> Self {
        self.note = Some(note.into());
        self
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Table {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<Cell>>,
    /// What a table without rows says...
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub empty: Option<String>,
    /// Links to the table's other pages, for one table on a page...
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pagination: Option<Pagination>,
}

impl Table {
    pub fn new<C: Into<String>>(columns: impl IntoIterator<Item = C>) -> Self {
        Self {
            columns: columns.into_iter().map(Into::into).collect(),
            ..Self::default()
        }
    }

    pub fn row(mut self, cells: impl IntoIterator<Item = Cell>) -> Self {
        self.rows.push(cells.into_iter().collect());
        self
    }

    pub fn empty(mut self, text: impl Into<String>) -> Self {
        self.empty = Some(text.into());
        self
    }

    /// The rows are page `page` of `total` rows, `per_page` on each...
    pub fn paginate(mut self, page: u64, per_page: u32, total: u64) -> Self {
        self.pagination = Some(Pagination { page, per_page, total });
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pagination {
    pub page: u64,
    pub per_page: u32,
    pub total: u64,
}

/// A table's cell: text alone, or text with a link or as a badge, or buttons...
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Cell {
    Text(String),
    Link(LinkCell),
    Badge(BadgeCell),
    Buttons(ButtonsCell),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinkCell {
    pub text: String,
    pub link: Link,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BadgeCell {
    pub text: String,
    pub badge: Tone,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ButtonsCell {
    pub buttons: Vec<Button>,
}

impl Cell {
    pub fn text(text: impl ToString) -> Self {
        Self::Text(text.to_string())
    }

    pub fn link(text: impl Into<String>, link: Link) -> Self {
        Self::Link(LinkCell {
            text: text.into(),
            link,
        })
    }

    pub fn badge(text: impl Into<String>, tone: Tone) -> Self {
        Self::Badge(BadgeCell {
            text: text.into(),
            badge: tone,
        })
    }

    pub fn buttons(buttons: impl IntoIterator<Item = Button>) -> Self {
        Self::Buttons(ButtonsCell {
            buttons: buttons.into_iter().collect(),
        })
    }
}

/// Where a link goes: one of the plugin's own pages, or a page of the admin. Nowhere else...
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Link {
    Page(PageLink),
    Admin(AdminLink),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PageLink {
    pub page: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub query: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdminLink {
    /// A path that starts with `/admin`, such as `/admin/posts/12/edit`...
    pub admin: String,
}

impl Link {
    pub fn page(page: impl Into<String>) -> Self {
        Self::Page(PageLink {
            page: page.into(),
            query: BTreeMap::new(),
        })
    }

    pub fn admin(path: impl Into<String>) -> Self {
        Self::Admin(AdminLink { admin: path.into() })
    }

    /// Adds `?key=value` to a link to the plugin's own page...
    pub fn query(mut self, key: impl Into<String>, value: impl ToString) -> Self {
        if let Self::Page(link) = &mut self {
            link.query.insert(key.into(), value.to_string());
        }
        self
    }
}

/// The form of one of the page's actions: a control for each field the manifest declares for it...
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Form {
    pub action: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The submit button; "Save" without one...
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub submit: Option<String>,
    /// What the fields show at first, by key; a field without a value shows its default...
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub values: Map<String, Value>,
    /// Fields sent as they are without being shown, such as the id of what's edited. Whoever sends the form can
    /// change them, so check them like any other...
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub hidden: Map<String, Value>,
}

impl Form {
    pub fn new(action: impl Into<String>) -> Self {
        Self {
            action: action.into(),
            title: None,
            submit: None,
            values: Map::new(),
            hidden: Map::new(),
        }
    }

    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn submit(mut self, label: impl Into<String>) -> Self {
        self.submit = Some(label.into());
        self
    }

    pub fn value(mut self, key: impl Into<String>, value: impl Into<Value>) -> Self {
        self.values.insert(key.into(), value.into());
        self
    }

    pub fn hidden(mut self, key: impl Into<String>, value: impl Into<Value>) -> Self {
        self.hidden.insert(key.into(), value.into());
        self
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Buttons {
    pub items: Vec<Button>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Variant {
    Primary,
    #[default]
    Secondary,
    Ghost,
    Danger,
}

/// A button that follows a link, or carries out one of the page's actions with fixed values...
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Button {
    pub label: String,
    #[serde(default)]
    pub variant: Variant,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<Link>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
    /// The action's fields, by key...
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub values: Map<String, Value>,
    /// A dialog to confirm the action in first...
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirm: Option<Confirm>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Confirm {
    pub title: String,
    #[serde(default)]
    pub message: String,
}

impl Button {
    pub fn link(label: impl Into<String>, link: Link) -> Self {
        Self {
            link: Some(link),
            ..Self::labelled(label)
        }
    }

    pub fn action(label: impl Into<String>, action: impl Into<String>) -> Self {
        Self {
            action: Some(action.into()),
            ..Self::labelled(label)
        }
    }

    pub fn value(mut self, key: impl Into<String>, value: impl Into<Value>) -> Self {
        self.values.insert(key.into(), value.into());
        self
    }

    pub fn variant(mut self, variant: Variant) -> Self {
        self.variant = variant;
        self
    }

    pub fn confirm(mut self, title: impl Into<String>, message: impl Into<String>) -> Self {
        self.confirm = Some(Confirm {
            title: title.into(),
            message: message.into(),
        });
        self
    }

    fn labelled(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            variant: Variant::default(),
            link: None,
            action: None,
            values: Map::new(),
            confirm: None,
        }
    }
}

/// Links between views of the same thing, the open one marked...
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tabs {
    /// What the tabs are, for screen readers...
    pub label: String,
    pub items: Vec<Tab>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tab {
    pub label: String,
    pub link: Link,
    #[serde(default)]
    pub active: bool,
}

impl Tab {
    pub fn new(label: impl Into<String>, link: Link, active: bool) -> Self {
        Self {
            label: label.into(),
            link,
            active,
        }
    }
}

impl Component {
    pub fn heading(text: impl Into<String>) -> Self {
        Self::Heading(Heading { text: text.into() })
    }

    pub fn text(text: impl Into<String>) -> Self {
        Self::Text(Text { text: text.into() })
    }

    pub fn alert(text: impl Into<String>, tone: Tone) -> Self {
        Self::Alert(Alert {
            text: text.into(),
            tone,
        })
    }

    pub fn stats(items: impl IntoIterator<Item = Stat>) -> Self {
        Self::Stats(Stats {
            items: items.into_iter().collect(),
        })
    }

    pub fn buttons(items: impl IntoIterator<Item = Button>) -> Self {
        Self::Buttons(Buttons {
            items: items.into_iter().collect(),
        })
    }

    pub fn tabs(label: impl Into<String>, items: impl IntoIterator<Item = Tab>) -> Self {
        Self::Tabs(Tabs {
            label: label.into(),
            items: items.into_iter().collect(),
        })
    }
}

impl From<Table> for Component {
    fn from(table: Table) -> Self {
        Self::Table(table)
    }
}

impl From<Form> for Component {
    fn from(form: Form) -> Self {
        Self::Form(form)
    }
}

/// What `admin_action` gets: a form or a button of one of the plugin's pages was sent. `data` holds the action's
/// fields, already checked against the manifest; fields left empty are missing.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ActionRequest {
    pub page: String,
    pub action: String,
    pub user: User,
    pub data: Map<String, Value>,
}

/// What `admin_action` answers...
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionReply {
    Done(Done),
    /// Messages by field; the form comes back with them and what was typed...
    Errors(BTreeMap<String, String>),
}

/// The action was carried out: what to say, and where to go (back to the page without a link)...
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Done {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<Link>,
    /// What the script of a page with a frame gets from its `call`; other pages have no use for it...
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

impl ActionReply {
    pub fn done(message: impl Into<String>) -> Self {
        Self::Done(Done {
            message: Some(message.into()),
            ..Done::default()
        })
    }

    /// Answers a frame's `call` with data, saying nothing to the person...
    pub fn data(data: impl Into<Value>) -> Self {
        Self::Done(Done::default()).with_data(data)
    }

    pub fn with_data(self, data: impl Into<Value>) -> Self {
        match self {
            Self::Done(done) => Self::Done(Done {
                data: Some(data.into()),
                ..done
            }),
            errors => errors,
        }
    }

    /// Opens `link` after the action...
    pub fn to(self, link: Link) -> Self {
        match self {
            Self::Done(done) => Self::Done(Done { to: Some(link), ..done }),
            errors => errors,
        }
    }
}

/// What `dashboard_card` gets: which of the plugin's cards, and for whom...
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CardRequest {
    pub card: String,
    pub user: User,
}

/// What `dashboard_card` answers: texts, alerts, stats, tables (without pages) and buttons that are links. A card has
/// no actions; it links to a page that does.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Card {
    pub components: Vec<Component>,
}

impl Card {
    pub fn new(components: impl IntoIterator<Item = Component>) -> Self {
        Self {
            components: components.into_iter().collect(),
        }
    }
}

/// What `list_column` gets, once for a whole list (for every 20 rows with `entries = true`): which of the plugin's columns, and the posts or pages listed...
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ColumnRequest {
    pub column: String,
    pub kind: Kind,
    pub user: User,
    pub rows: Vec<ColumnRow>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ColumnRow {
    pub id: u64,
    /// What the plugin's own panels hold for it...
    #[serde(default)]
    pub meta: Meta,
    /// The post or page itself, drafts too, for a column with `entries = true` in the manifest...
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry: Option<Entry>,
}

/// What `list_column` answers: a cell for each id, text alone, a badge or a link; an id without one stays empty...
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Column {
    pub cells: BTreeMap<u64, Cell>,
}

impl ColumnRequest {
    /// Answers with what `cell` makes of each row...
    pub fn fill(&self, cell: impl Fn(&ColumnRow) -> Option<Cell>) -> Column {
        Column {
            cells: self.rows.iter().filter_map(|row| Some((row.id, cell(row)?))).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn components_have_their_documented_shapes() {
        let page = Page::new([
            Component::alert("Careful", Tone::Warning),
            Table::new(["Name", ""])
                .row([
                    Cell::link("One", Link::page("item").query("id", 1)),
                    Cell::buttons([Button::action("Delete", "delete")
                        .value("id", 1)
                        .confirm("Delete it?", "For good.")]),
                ])
                .paginate(1, 20, 45)
                .into(),
        ]);
        let shape = json!({ "components": [
            { "type": "alert", "text": "Careful", "tone": "warning" },
            {
                "type": "table",
                "columns": ["Name", ""],
                "rows": [[
                    { "text": "One", "link": { "page": "item", "query": { "id": "1" } } },
                    { "buttons": [{
                        "label": "Delete",
                        "variant": "secondary",
                        "action": "delete",
                        "values": { "id": 1 },
                        "confirm": { "title": "Delete it?", "message": "For good." },
                    }] },
                ]],
                "pagination": { "page": 1, "per_page": 20, "total": 45 },
            },
        ] });

        assert_eq!(serde_json::to_value(&page).unwrap(), shape);
        assert_eq!(serde_json::from_value::<Page>(shape).unwrap(), page);
        assert_eq!(
            serde_json::to_value(ActionReply::done("Saved.").to(Link::admin("/admin/posts"))).unwrap(),
            json!({ "done": { "message": "Saved.", "to": { "admin": "/admin/posts" } } })
        );
        assert_eq!(
            serde_json::to_value(ActionReply::data(json!([1, 2]))).unwrap(),
            json!({ "done": { "data": [1, 2] } })
        );
    }

    #[test]
    fn what_isnt_a_component_is_refused() {
        for component in [
            json!({ "type": "html", "html": "<b>x</b>" }),
            json!({ "type": "text", "text": "x", "style": "color: red" }),
            json!({ "type": "buttons", "items": [{ "label": "x", "link": { "url": "https://example.com" } }] }),
        ] {
            assert!(
                serde_json::from_value::<Page>(json!({ "components": [component] })).is_err(),
                "{component}"
            );
        }
    }

    #[test]
    fn a_column_is_filled_by_id() {
        let request: ColumnRequest = serde_json::from_value(json!({
            "column": "mood",
            "kind": "post",
            "user": { "id": 1, "name": "Ada", "role": "author" },
            "rows": [{ "id": 4, "meta": { "mood": "calm" } }, { "id": 7 }],
        }))
        .unwrap();
        let column = request.fill(|row| Some(Cell::badge(row.meta.get("mood")?.as_str()?, Tone::Accent)));
        let shape = json!({ "cells": { "4": { "text": "calm", "badge": "accent" } } });

        assert_eq!(serde_json::to_value(&column).unwrap(), shape);
        assert_eq!(serde_json::from_value::<Column>(shape).unwrap(), column);
    }

    #[test]
    fn roles_are_ordered() {
        assert!(Role::Admin > Role::Editor && Role::Editor > Role::Author);
    }
}

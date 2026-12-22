//! Plugins' own pages in the admin: their items in the menu, and what the plugin describes them with. A plugin answers
//! with components (`anvilpress_plugin_api::admin`), never HTML (a page of its own HTML is a sandboxed frame, `Frame`);
//! they're checked here (links stay in the admin, forms
//! and buttons name actions and fields the manifest declares) and drawn by `admin.plugins.page` with the admin's own
//! macros, which escape every text.

use std::collections::{BTreeMap, HashMap};

use anvilpress_plugin_api::admin::{self, Cell, Component, Link, Role, Tone, Variant};
use laravel::pagination::Paginator;
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use serde::Serialize;
use serde_json::{Map, Value};

use super::fields::{self, FormField};
use super::manifest::{AdminPage, MenuPlace, PageAction};
use super::{InstalledPlugin, Plugins};
use crate::models::User;

const MAX_COMPONENTS: usize = 100;
const MAX_ITEMS: usize = 50;
const MAX_COLUMNS: usize = 20;
const MAX_ROWS: usize = 500;
const MAX_CARD_COMPONENTS: usize = 10;
const MAX_CARD_ROWS: usize = 20;

/// The plugins' pages in the admin's menu, by place...
#[derive(Debug, Default, Serialize)]
pub struct Menu {
    pub appearance: Vec<MenuItem>,
    pub settings: Vec<MenuItem>,
    /// Groups under a heading: "Tools", then each plugin's own...
    pub groups: Vec<MenuGroup>,
}

#[derive(Debug, Serialize)]
pub struct MenuGroup {
    pub title: String,
    pub items: Vec<MenuItem>,
}

#[derive(Debug, Serialize)]
pub struct MenuItem {
    pub title: String,
    pub path: String,
    pub icon: String,
}

/// The pages of the plugins that are on, for someone with `role`...
pub fn menu(plugins: &Plugins, role: Role) -> Menu {
    let mut enabled: Vec<_> = plugins
        .installed()
        .into_iter()
        .filter(|plugin| plugin.is_enabled())
        .collect();
    enabled.sort_by_key(|plugin| plugin.manifest.name.to_lowercase());

    let mut menu = Menu::default();
    let mut tools = Vec::new();
    let mut groups = Vec::new();
    for plugin in enabled {
        let mut own = Vec::new();
        for page in plugin.manifest.pages.iter().filter(|page| role >= page.role) {
            let place = match page.menu {
                MenuPlace::Appearance => &mut menu.appearance,
                MenuPlace::Settings => &mut menu.settings,
                MenuPlace::Tools => &mut tools,
                MenuPlace::Plugin => &mut own,
            };
            place.push(MenuItem {
                title: page.title.clone(),
                path: path(&plugin.slug, &page.slug),
                icon: page.icon().to_owned(),
            });
        }
        groups.push(MenuGroup {
            title: plugin.manifest.name.clone(),
            items: own,
        });
    }
    groups.insert(
        0,
        MenuGroup {
            title: "Tools".to_owned(),
            items: tools,
        },
    );
    groups.retain(|group| !group.items.is_empty());
    menu.groups = groups;

    menu
}

fn path(plugin: &str, page: &str) -> String {
    format!("/admin/p/{plugin}/{page}")
}

/// A page of the plugin's own HTML and scripts, for the template's `<iframe sandbox>` and the script beside it
/// (`resources/js/plugins/frame.ts`), which answers the frame's messages...
#[derive(Debug, Serialize)]
pub struct Frame {
    src: String,
    plugin: String,
    page: String,
}

/// A page's components as the template draws them, with every address worked out...
#[derive(Debug, Serialize)]
pub struct View<'a> {
    components: Vec<Part<'a>>,
    /// Names of the controls that show their own errors; the page shows the others at the top...
    shown: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(super) enum Part<'a> {
    Heading {
        text: String,
    },
    Text {
        text: String,
    },
    Alert {
        text: String,
        tone: &'static str,
    },
    Stats {
        items: Vec<admin::Stat>,
    },
    Table {
        columns: Vec<String>,
        rows: Vec<Vec<CellPart>>,
        empty: Option<String>,
        pagination: Option<Paginator<()>>,
    },
    Form {
        title: Option<String>,
        submit: Option<String>,
        action: String,
        url: String,
        fields: Vec<FormField<'a>>,
        hidden: Vec<(String, String)>,
    },
    Buttons {
        items: Vec<ButtonPart>,
    },
    Tabs {
        label: String,
        items: Vec<TabPart>,
    },
}

#[derive(Debug, Default, Serialize)]
pub(super) struct CellPart {
    text: String,
    href: Option<String>,
    badge: Option<Tone>,
    buttons: Vec<ButtonPart>,
}

#[derive(Debug, Serialize)]
pub(super) struct ButtonPart {
    label: String,
    variant: Variant,
    /// Where it goes, for a link; where it posts to, for an action...
    href: Option<String>,
    url: Option<String>,
    hidden: Vec<(String, String)>,
    confirm: Option<admin::Confirm>,
}

#[derive(Debug, Serialize)]
pub(super) struct TabPart {
    label: String,
    href: String,
    active: bool,
}

impl InstalledPlugin {
    pub fn page(&self, slug: &str) -> Option<&AdminPage> {
        self.manifest.pages.iter().find(|page| page.slug == slug)
    }

    /// The frame of a page that has one...
    pub fn frame(&self, page: &AdminPage) -> Option<Frame> {
        page.frame.as_ref().map(|file| Frame {
            src: laravel::url::to(&format!("/plugin-ui/{}/{file}", self.slug)),
            plugin: self.slug.clone(),
            page: page.slug.clone(),
        })
    }

    /// Asks the plugin for one of its pages...
    pub async fn describe_page<'a>(
        &'a self,
        page: &'a AdminPage,
        user: &User,
        query: BTreeMap<String, String>,
    ) -> Result<View<'a>, String> {
        let request = admin::PageRequest {
            page: page.slug.clone(),
            user: person(user),
            query,
        };

        self.ask(admin::ADMIN_PAGE, &request, |answer: admin::Page| {
            Checker {
                plugin: self,
                page: Some(page),
            }
            .view(answer)
        })
        .await
    }

    /// Has the plugin carry out an action of a page with `data`, already checked. An answer's link comes back as an
    /// address...
    pub async fn carry_out(
        &self,
        page: &AdminPage,
        action: &PageAction,
        user: &User,
        data: Map<String, Value>,
    ) -> Result<Outcome, String> {
        let request = admin::ActionRequest {
            page: page.slug.clone(),
            action: action.name.clone(),
            user: person(user),
            data,
        };

        self.ask(admin::ADMIN_ACTION, &request, |answer: admin::ActionReply| {
            Ok(match answer {
                admin::ActionReply::Done(done) => Outcome::Done {
                    message: done.message,
                    to: done
                        .to
                        .map(|link| {
                            Checker {
                                plugin: self,
                                page: Some(page),
                            }
                            .link(&link)
                        })
                        .transpose()?,
                    data: done.data,
                },
                admin::ActionReply::Errors(errors) if errors.is_empty() => {
                    return Err("errors without a message".to_owned());
                }
                admin::ActionReply::Errors(errors) => Outcome::Refused(errors),
            })
        })
        .await
    }
}

#[derive(Debug)]
pub enum Outcome {
    Done {
        message: Option<String>,
        to: Option<String>,
        data: Option<Value>,
    },
    /// Messages by field...
    Refused(BTreeMap<String, String>),
}

pub(super) fn person(user: &User) -> admin::User {
    admin::User {
        id: user.id,
        name: user.name.clone(),
        role: user.role.into(),
    }
}

/// Turns what the plugin answered into what the template draws, or says what's wrong with it...
struct Checker<'a> {
    plugin: &'a InstalledPlugin,
    /// The page whose actions it may name; a card or a column has none...
    page: Option<&'a AdminPage>,
}

impl<'a> Checker<'a> {
    fn view(&self, answer: admin::Page) -> Result<View<'a>, String> {
        at_most(answer.components.len(), MAX_COMPONENTS, "components")?;
        let mut shown = Vec::new();
        let components = answer
            .components
            .into_iter()
            .map(|component| self.part(component, &mut shown))
            .collect::<Result<_, _>>()?;

        Ok(View { components, shown })
    }

    fn part(&self, component: Component, shown: &mut Vec<String>) -> Result<Part<'a>, String> {
        match component {
            Component::Form(form) => self.form(form, shown),
            other => self.plain(other),
        }
    }

    /// Any part but a form, which only pages have...
    fn plain(&self, component: Component) -> Result<Part<'static>, String> {
        Ok(match component {
            Component::Heading(heading) => Part::Heading { text: heading.text },
            Component::Text(text) => Part::Text { text: text.text },
            Component::Alert(alert) => Part::Alert {
                text: alert.text,
                tone: match alert.tone {
                    Tone::Neutral | Tone::Accent => "info",
                    Tone::Success => "success",
                    Tone::Warning => "warning",
                    Tone::Danger => "danger",
                },
            },
            Component::Stats(stats) => {
                at_most(stats.items.len(), MAX_ITEMS, "stats")?;
                Part::Stats { items: stats.items }
            }
            Component::Table(table) => self.table(table)?,
            Component::Form(_) => return Err("only a page has forms".to_owned()),
            Component::Buttons(buttons) => Part::Buttons {
                items: self.buttons(buttons.items)?,
            },
            Component::Tabs(tabs) => {
                at_most(tabs.items.len(), MAX_ITEMS, "tabs")?;
                Part::Tabs {
                    label: tabs.label,
                    items: tabs
                        .items
                        .into_iter()
                        .map(|tab| {
                            Ok(TabPart {
                                href: self.link(&tab.link)?,
                                label: tab.label,
                                active: tab.active,
                            })
                        })
                        .collect::<Result<_, String>>()?,
                }
            }
        })
    }

    fn table(&self, table: admin::Table) -> Result<Part<'static>, String> {
        at_most(table.columns.len(), MAX_COLUMNS, "columns")?;
        at_most(table.rows.len(), MAX_ROWS, "rows")?;
        if let Some(row) = table.rows.iter().find(|row| row.len() != table.columns.len()) {
            return Err(format!(
                "a row of {} cells in a table of {} columns",
                row.len(),
                table.columns.len()
            ));
        }

        Ok(Part::Table {
            rows: table
                .rows
                .into_iter()
                .map(|row| row.into_iter().map(|cell| self.cell(cell)).collect())
                .collect::<Result<_, String>>()?,
            columns: table.columns,
            empty: table.empty,
            pagination: table.pagination.map(|pages| {
                Paginator::new(Vec::new(), pages.total, pages.per_page.into(), pages.page).with_query_string()
            }),
        })
    }

    fn cell(&self, cell: Cell) -> Result<CellPart, String> {
        Ok(match cell {
            Cell::Text(text) => CellPart {
                text,
                ..CellPart::default()
            },
            Cell::Link(cell) => CellPart {
                href: Some(self.link(&cell.link)?),
                text: cell.text,
                ..CellPart::default()
            },
            Cell::Badge(cell) => CellPart {
                text: cell.text,
                badge: Some(cell.badge),
                ..CellPart::default()
            },
            Cell::Buttons(cell) => CellPart {
                buttons: self.buttons(cell.buttons)?,
                ..CellPart::default()
            },
        })
    }

    fn form(&self, form: admin::Form, shown: &mut Vec<String>) -> Result<Part<'a>, String> {
        let action = self.action(&form.action)?;
        for (key, value) in &form.values {
            check_value(action, key, value)?;
        }
        let hidden = hidden_inputs(action, &form.hidden)?;
        let fields: Vec<_> = action
            .fields
            .iter()
            .filter(|field| !form.hidden.contains_key(&field.key))
            .collect();
        // A checkbox has nowhere to show its error...
        shown.extend(
            fields
                .iter()
                .filter(|field| field.kind != fields::FieldType::Boolean)
                .map(|field| format!("{}.{}", action.name, field.key)),
        );

        Ok(Part::Form {
            title: form.title,
            submit: form.submit,
            action: action.name.clone(),
            url: self.action_url(action),
            fields: fields
                .into_iter()
                .map(|field| FormField::new(field, form.values.get(&field.key).filter(|value| !value.is_null())))
                .collect(),
            hidden,
        })
    }

    fn buttons(&self, buttons: Vec<admin::Button>) -> Result<Vec<ButtonPart>, String> {
        at_most(buttons.len(), MAX_ITEMS, "buttons")?;

        buttons
            .into_iter()
            .map(|button| {
                let (href, url, hidden) = match (&button.link, &button.action) {
                    (Some(link), None) if button.confirm.is_none() && button.values.is_empty() => {
                        (Some(self.link(link)?), None, Vec::new())
                    }
                    (None, Some(action)) => {
                        let action = self.action(action)?;
                        (
                            None,
                            Some(self.action_url(action)),
                            hidden_inputs(action, &button.values)?,
                        )
                    }
                    _ => {
                        return Err(format!(
                            "the button {:?} needs either a link alone or an action",
                            button.label
                        ));
                    }
                };

                Ok(ButtonPart {
                    label: button.label,
                    variant: button.variant,
                    href,
                    url,
                    hidden,
                    confirm: button.confirm,
                })
            })
            .collect()
    }

    fn action(&self, name: &str) -> Result<&'a PageAction, String> {
        let page = self.page.ok_or("only a page has actions; link to one")?;

        page.action(name)
            .ok_or_else(|| format!("the page {} declares no action {name:?}", page.slug))
    }

    fn action_url(&self, action: &PageAction) -> String {
        let page = self.page.map(|page| page.slug.as_str()).unwrap_or_default();

        laravel::url::to(&format!("{}/{}", path(&self.plugin.slug, page), action.name))
    }

    /// The address of a link, which stays in the admin...
    fn link(&self, link: &Link) -> Result<String, String> {
        match link {
            Link::Page(link) => {
                if self.plugin.page(&link.page).is_none() {
                    return Err(format!("there is no page {:?} to link to", link.page));
                }
                let encode = |text: &str| utf8_percent_encode(text, NON_ALPHANUMERIC).to_string();
                let query: Vec<String> = link
                    .query
                    .iter()
                    .map(|(key, value)| format!("{}={}", encode(key), encode(value)))
                    .collect();
                let url = laravel::url::to(&path(&self.plugin.slug, &link.page));

                Ok(if query.is_empty() {
                    url
                } else {
                    format!("{url}?{}", query.join("&"))
                })
            }
            Link::Admin(link) if is_admin_address(&link.admin) => Ok(laravel::url::to(&link.admin)),
            Link::Admin(link) => Err(format!("{:?} isn't an address in the admin", link.admin)),
        }
    }
}

/// Checks a plugin's card on the dashboard: parts of its pages, less what needs a page around it...
pub(super) fn card(plugin: &InstalledPlugin, answer: admin::Card) -> Result<Vec<Part<'static>>, String> {
    at_most(answer.components.len(), MAX_CARD_COMPONENTS, "components")?;
    let checker = Checker { plugin, page: None };

    answer
        .components
        .into_iter()
        .map(|component| match &component {
            Component::Text(_) | Component::Alert(_) | Component::Stats(_) | Component::Buttons(_) => {
                checker.plain(component)
            }
            Component::Table(table) if table.pagination.is_none() => {
                at_most(table.rows.len(), MAX_CARD_ROWS, "rows in a card")?;
                checker.plain(component)
            }
            Component::Table(_) => Err("a card's table can't have pages".to_owned()),
            Component::Heading(_) | Component::Form(_) | Component::Tabs(_) => {
                Err("a card holds texts, alerts, stats, tables and buttons".to_owned())
            }
        })
        .collect()
}

/// Checks the cells of a plugin's column in a list, by the id of their row...
pub(super) fn cells(plugin: &InstalledPlugin, answer: admin::Column) -> Result<HashMap<u64, CellPart>, String> {
    let checker = Checker { plugin, page: None };

    answer
        .cells
        .into_iter()
        .map(|(id, cell)| match cell {
            Cell::Buttons(_) => Err("a column's cell is text, a badge or a link".to_owned()),
            cell => Ok((id, checker.cell(cell)?)),
        })
        .collect()
}

/// A path under `/admin`, with nothing a browser would read as a way out of it...
fn is_admin_address(address: &str) -> bool {
    let path = address.split(['?', '#']).next().unwrap_or_default();

    address.len() <= 2_000
        && address.bytes().all(|byte| byte.is_ascii_graphic() && byte != b'\\')
        && (path == "/admin" || path.starts_with("/admin/"))
        && !path.contains("//")
        && !path.to_ascii_lowercase().contains("%2e")
        && !path.split('/').any(|segment| segment == "." || segment == "..")
}

fn check_value(action: &PageAction, key: &str, value: &Value) -> Result<(), String> {
    let field = action
        .field(key)
        .ok_or_else(|| format!("the action {} has no field {key:?}", action.name))?;
    if !value.is_null() && !field.shows(value) {
        return Err(format!(
            "the field {key} of the action {} can't show {value}",
            action.name
        ));
    }

    Ok(())
}

fn hidden_inputs(action: &PageAction, values: &Map<String, Value>) -> Result<Vec<(String, String)>, String> {
    values
        .iter()
        .filter(|(_, value)| !value.is_null())
        .map(|(key, value)| {
            check_value(action, key, value)?;
            Ok((format!("{}[{key}]", action.name), fields::as_input(value)))
        })
        .collect()
}

fn at_most(count: usize, limit: usize, what: &str) -> Result<(), String> {
    if count > limit {
        return Err(format!("{count} {what}, more than {limit}"));
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_stay_in_the_admin() {
        for address in [
            "/admin",
            "/admin/posts",
            "/admin/posts?status=draft",
            "/admin/posts/4/edit#title",
        ] {
            assert!(is_admin_address(address), "{address}");
        }
        for address in [
            "",
            "/",
            "/blog",
            "/administrator",
            "admin/posts",
            "https://example.com/admin/",
            "//example.com/admin/",
            "javascript:alert(1)",
            "/admin/../blog",
            "/admin/%2E%2e/blog",
            "/admin//example.com",
            "/admin/\\example.com",
            "/admin/a b",
            "/admin/\n",
        ] {
            assert!(!is_admin_address(address), "{address}");
        }
    }
}

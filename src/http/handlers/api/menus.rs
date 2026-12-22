use std::collections::BTreeMap;

use laravel::prelude::*;
use serde::Serialize;

use crate::support::menus::{self, MenuLink};
use crate::support::themes;

#[derive(Debug, Serialize)]
pub struct Link {
    label: String,
    url: String,
    children: Vec<Link>,
}

impl From<MenuLink> for Link {
    fn from(link: MenuLink) -> Self {
        Self {
            label: link.label,
            url: link.url,
            children: link.children.into_iter().map(Self::from).collect(),
        }
    }
}

/// The menus as the site shows them, by the active theme's location; one that has no menu is missing...
pub async fn index() -> laravel::Result<Json<BTreeMap<String, Vec<Link>>>> {
    let theme = themes::active().await?;
    let menus = match &theme {
        Some(theme) => menus::for_theme(theme, "").await?,
        None => BTreeMap::new(),
    };

    Ok(Json(
        menus
            .into_iter()
            .map(|(location, links)| (location, links.into_iter().map(Link::from).collect()))
            .collect(),
    ))
}

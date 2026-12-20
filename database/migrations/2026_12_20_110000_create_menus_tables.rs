use laravel::db::Transaction;

/// Menus are lists of links an admin arranges, shown where a theme's `theme.toml` puts a menu location. An item points
/// at a page, a post, a category or a tag by id, so its address follows the target, or holds a link of its own...
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("menus", |table| {
            table.id();
            table.string("name");
            table.string("location").nullable().unique();
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("menu_items", |table| {
            table.id();
            table.foreign_id("menu_id").constrained().cascade_on_delete();
            table.foreign_id("parent_id").nullable().references("menu_items").cascade_on_delete();
            table.integer("position").default(0);
            table.string("kind");
            table.big_integer("target_id").unsigned().nullable();
            table.string("url").nullable();
            table.string("label").default("");
            table.timestamps();

            table.index(["menu_id", "parent_id", "position"]);
        })
        .await
}

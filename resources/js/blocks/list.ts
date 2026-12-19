import type { Inline, ListItem } from '@/blocks/types';

/** An item's place in a list: its index, then its index in each nested list down to it. */
export type Path = number[];

/** As deep as the server accepts (`blocks::MAX_LIST_DEPTH`). */
export const MAX_DEPTH = 5;

export function itemAt(items: ListItem[], path: Path): ListItem {
    let item = items[path[0]];
    for (const index of path.slice(1)) item = (item.items ?? [])[index];

    return item;
}

/** The last item shown, at the bottom of the deepest nesting: where text merged into the list lands. */
export function lastPath(items: ListItem[]): Path {
    const path = [items.length - 1];
    for (let item = items[path[0]]; item.items && item.items.length > 0; item = item.items[item.items.length - 1]) {
        path.push(item.items.length - 1);
    }

    return path;
}

function withChildren(item: ListItem, children: ListItem[]): ListItem {
    return children.length > 0 ? { text: item.text, items: children } : { text: item.text };
}

/** The items with the one at `path` replaced by `replacement`: none, one or several. */
function replaceAt(items: ListItem[], path: Path, replacement: ListItem[]): ListItem[] {
    const [index, ...rest] = path;
    if (rest.length === 0) return [...items.slice(0, index), ...replacement, ...items.slice(index + 1)];

    return items.map((item, position) =>
        position === index ? withChildren(item, replaceAt(item.items ?? [], rest, replacement)) : item,
    );
}

/** How many levels the item and its nested items take. */
function levels(item: ListItem): number {
    return 1 + Math.max(0, ...(item.items ?? []).map(levels));
}

export function setText(items: ListItem[], path: Path, text: Inline): ListItem[] {
    return replaceAt(items, path, [{ ...itemAt(items, path), text }]);
}

export interface Change {
    items: ListItem[];
    focus: Path;
}

/** Enter: a new item right below with the text after the caret; it becomes the first nested item if there are any. */
export function splitItem(items: ListItem[], path: Path, before: Inline, after: Inline): Change {
    const children = itemAt(items, path).items ?? [];

    if (children.length > 0) {
        return {
            items: replaceAt(items, path, [{ text: before, items: [{ text: after }, ...children] }]),
            focus: [...path, 0],
        };
    }

    return {
        items: replaceAt(items, path, [{ text: before }, { text: after }]),
        focus: [...path.slice(0, -1), path[path.length - 1] + 1],
    };
}

/** Tab: the item moves under the one before it, with its own nested items. */
export function indent(items: ListItem[], path: Path): Change | null {
    const index = path[path.length - 1];
    const item = itemAt(items, path);
    if (index === 0 || path.length + levels(item) > MAX_DEPTH) return null;

    const previousPath = [...path.slice(0, -1), index - 1];
    const previous = itemAt(items, previousPath);
    const previousChildren = previous.items ?? [];
    const without = replaceAt(items, path, []);

    return {
        items: replaceAt(without, previousPath, [{ text: previous.text, items: [...previousChildren, item] }]),
        focus: [...previousPath, previousChildren.length],
    };
}

/** Shift+Tab: the item moves out to its parent's level, taking the items after it as its own nested items. */
export function outdent(items: ListItem[], path: Path): Change | null {
    if (path.length < 2) return null;

    const parentPath = path.slice(0, -1);
    const index = path[path.length - 1];
    const parent = itemAt(items, parentPath);
    const siblings = parent.items ?? [];
    const item = itemAt(items, path);
    const moved = withChildren(item, [...(item.items ?? []), ...siblings.slice(index + 1)]);

    return {
        items: replaceAt(items, parentPath, [withChildren(parent, siblings.slice(0, index)), moved]),
        focus: [...parentPath.slice(0, -1), parentPath[parentPath.length - 1] + 1],
    };
}

/**
 * Backspace at the start of a top-level item after the first: its text joins the item shown above it, and its
 * nested items take its place.
 */
export function mergeIntoPrevious(items: ListItem[], path: Path): (Change & { joint: Inline }) | null {
    if (path.length !== 1 || path[0] === 0) return null;

    const item = itemAt(items, path);
    const without = replaceAt(items, path, item.items ?? []);
    const target = lastPath(without.slice(0, path[0]));
    const joint = itemAt(without, target).text;

    return { items: setText(without, target, joint + item.text), focus: target, joint };
}

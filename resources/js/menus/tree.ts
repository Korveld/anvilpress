/**
 * A menu as the editor holds it: items in order, each with its depth, as WordPress keeps them. An item's subtree is the
 * item and the deeper items right after it. Every operation moves whole subtrees and returns a new list, or null when
 * the move would break the nesting: an item may only be one level deeper than the item before it, and menus nest
 * three levels deep (depths 0, 1 and 2), as the server checks.
 */

export const MAX_DEPTH = 3;

export interface Nested {
    depth: number;
}

export type Place = 'before' | 'after' | 'inside';

/** The index just past the item's subtree. */
export function subtreeEnd(items: readonly Nested[], index: number): number {
    let end = index + 1;
    while (end < items.length && items[end].depth > items[index].depth) end++;

    return end;
}

export function isValid(items: readonly Nested[]): boolean {
    return items.every((item, index) => {
        const allowed = index === 0 ? 0 : items[index - 1].depth + 1;

        return item.depth >= 0 && item.depth <= allowed && item.depth < MAX_DEPTH;
    });
}

export function moveUp<T extends Nested>(items: readonly T[], index: number): T[] | null {
    const previous = previousSibling(items, index);
    if (previous === null) return null;

    const end = subtreeEnd(items, index);

    return [
        ...items.slice(0, previous),
        ...items.slice(index, end),
        ...items.slice(previous, index),
        ...items.slice(end),
    ];
}

export function moveDown<T extends Nested>(items: readonly T[], index: number): T[] | null {
    const next = subtreeEnd(items, index);
    if (next >= items.length || items[next].depth !== items[index].depth) return null;

    const nextEnd = subtreeEnd(items, next);

    return [
        ...items.slice(0, index),
        ...items.slice(next, nextEnd),
        ...items.slice(index, next),
        ...items.slice(nextEnd),
    ];
}

/** Puts the item under the sibling before it, as that sibling's last child. */
export function indent<T extends Nested>(items: readonly T[], index: number): T[] | null {
    if (previousSibling(items, index) === null) return null;

    return shifted(items, index, subtreeEnd(items, index), 1);
}

/** Takes the item out from under its parent, to just after the parent and its other children. */
export function outdent<T extends Nested>(items: readonly T[], index: number): T[] | null {
    if (items[index].depth === 0) return null;

    const parent = parentOf(items, index);
    const end = subtreeEnd(items, index);
    const moved = shifted(items, index, end, -1)?.slice(index, end);
    if (!moved) return null;

    const rest = [...items.slice(0, index), ...items.slice(end)];
    const at = subtreeEnd(rest, parent);

    return [...rest.slice(0, at), ...moved, ...rest.slice(at)];
}

/** Removes the item; the items under it move up a level and stay where they were. */
export function remove<T extends Nested>(items: readonly T[], index: number): T[] {
    const end = subtreeEnd(items, index);
    const children = items.slice(index + 1, end).map((item) => ({ ...item, depth: item.depth - 1 }));

    return [...items.slice(0, index), ...children, ...items.slice(end)];
}

/** Moves the item and its subtree before, after or inside (as the last child of) the item at `target`. */
export function moveTo<T extends Nested>(items: readonly T[], from: number, target: number, place: Place): T[] | null {
    const end = subtreeEnd(items, from);
    if (target >= from && target < end) return null;

    const depth = items[target].depth + (place === 'inside' ? 1 : 0);
    const change = depth - items[from].depth;
    const moved = items.slice(from, end).map((item) => ({ ...item, depth: item.depth + change }));
    if (moved.some((item) => item.depth >= MAX_DEPTH)) return null;

    const rest = [...items.slice(0, from), ...items.slice(end)];
    const at = target > from ? target - (end - from) : target;
    const position = place === 'before' ? at : subtreeEnd(rest, at);
    const result = [...rest.slice(0, position), ...moved, ...rest.slice(position)];

    return isValid(result) ? result : null;
}

function previousSibling(items: readonly Nested[], index: number): number | null {
    for (let previous = index - 1; previous >= 0; previous--) {
        if (items[previous].depth === items[index].depth) return previous;
        if (items[previous].depth < items[index].depth) return null;
    }

    return null;
}

function parentOf(items: readonly Nested[], index: number): number {
    let parent = index - 1;
    while (items[parent].depth >= items[index].depth) parent--;

    return parent;
}

/** The list with the depths of `start..end` changed by `change`, or null when that breaks the nesting. */
function shifted<T extends Nested>(items: readonly T[], start: number, end: number, change: number): T[] | null {
    const result = items.map((item, index) =>
        index >= start && index < end ? { ...item, depth: item.depth + change } : item,
    );

    return isValid(result) ? result : null;
}

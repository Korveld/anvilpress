import type { AlpineComponent } from 'alpinejs';

import { indent, moveDown, moveTo, moveUp, outdent, remove, type Place } from './tree';

type Kind = 'page' | 'post' | 'category' | 'tag' | 'custom';

/** An item as the server sends it and takes it back, with the target's title and a note on why it doesn't show. */
export interface MenuItem {
    kind: Kind;
    target_id: number | null;
    url: string | null;
    label: string;
    depth: number;
    title: string;
    note: string | null;
}

interface KeyedItem extends MenuItem {
    key: number;
}

const KINDS: Record<Kind, string> = {
    page: 'Page',
    post: 'Post',
    category: 'Category',
    tag: 'Tag',
    custom: 'Custom link',
};

let nextKey = 1;

function keyed(item: MenuItem): KeyedItem {
    return { ...item, key: nextKey++ };
}

/**
 * The menu editor: the items as a flat list with depths, changed by buttons, keys and drag and drop, and sent back as
 * JSON in the form's `items` field. It starts from the JSON in its element's `data-items`: the saved items, or what the
 * form sent when it came back invalid.
 *
 * The admin runs Alpine's CSP build, so the template only names properties and calls methods: every label, class and
 * style worked out from an item is a method here.
 */
export function menuEditor() {
    return component({
        items: [] as KeyedItem[],
        announcement: '',
        dragged: null as number | null,
        drop: null as { index: number; place: Place } | null,
        customUrl: '',
        customLabel: '',

        init() {
            const items = JSON.parse(this.$root.dataset.items || '[]') as MenuItem[];
            this.items = items.map(keyed);
        },

        get isEmpty(): boolean {
            return this.items.length === 0;
        },

        get json(): string {
            return JSON.stringify(
                this.items.map(({ kind, target_id, url, label, depth, title, note }) => ({
                    kind,
                    target_id,
                    url,
                    label,
                    depth,
                    title,
                    note,
                })),
            );
        },

        name(item: MenuItem): string {
            return item.label || item.title;
        },

        kind(item: MenuItem): string {
            return KINDS[item.kind];
        },

        isCustom(item: MenuItem): boolean {
            return item.kind === 'custom';
        },

        addressOf(item: MenuItem): string {
            return ` · ${item.url ?? ''}`;
        },

        hiddenBecause(item: MenuItem): string {
            return ` · ${item.note ?? ''}, not shown`;
        },

        levelOf(item: MenuItem): string {
            return `, level ${item.depth + 1}`;
        },

        labelFieldName(item: MenuItem): string {
            return `Label for ${this.name(item)}`;
        },

        actionName(action: string, item: MenuItem): string {
            return `${action}: ${this.name(item)}`;
        },

        /** Set through the style object, not the `style` attribute, which the CSP doesn't allow. */
        indentOf(item: MenuItem): Record<string, string> {
            return { marginLeft: `${item.depth * 2}rem` };
        },

        /** The row's border shows where a dragged item would land. */
        rowClasses(index: number): Record<string, boolean> {
            const place = this.drop?.index === index ? this.drop.place : null;

            return {
                'border-line': place !== 'inside',
                'border-accent ring-1 ring-accent': place === 'inside',
                'border-t-accent border-t-2': place === 'before',
                'border-b-accent border-b-2': place === 'after',
                'opacity-50': this.dragged === index,
            };
        },

        up(index: number) {
            this.apply(index, moveUp(this.items, index), 'moved up', 'up');
        },

        down(index: number) {
            this.apply(index, moveDown(this.items, index), 'moved down', 'down');
        },

        indent(index: number) {
            this.apply(index, indent(this.items, index), 'nested under the item above', 'indent');
        },

        outdent(index: number) {
            this.apply(index, outdent(this.items, index), 'moved out a level', 'outdent');
        },

        remove(index: number) {
            const name = this.name(this.items[index]);
            this.items = remove(this.items, index);
            this.announce(`${name} removed.`);
            void this.$nextTick(() => this.focus(this.items[Math.min(index, this.items.length - 1)]?.key, 'remove'));
        },

        /** Adds the checked pages, posts, categories or tags of a list, then clears the checks. */
        addChecked(kind: Kind, list: HTMLElement) {
            const checked = [...list.querySelectorAll<HTMLInputElement>('input[type=checkbox]:checked')];
            for (const input of checked) {
                this.items.push(
                    keyed({
                        kind,
                        target_id: Number(input.value),
                        url: null,
                        label: '',
                        depth: 0,
                        title: input.dataset.title ?? '',
                        note: input.dataset.note || null,
                    }),
                );
                input.checked = false;
            }
            this.announce(
                checked.length ? `${checked.length} added to the end of the menu.` : 'Check something to add first.',
            );
        },

        addCustom() {
            const url = this.customUrl.trim();
            const label = this.customLabel.trim();
            if (!url || !label) {
                this.announce('A custom link needs an address and a label.');
                return;
            }

            this.items.push(keyed({ kind: 'custom', target_id: null, url, label, depth: 0, title: url, note: null }));
            this.customUrl = '';
            this.customLabel = '';
            this.announce(`${label} added to the end of the menu.`);
        },

        dragStart(index: number, event: DragEvent) {
            this.dragged = index;
            event.dataTransfer?.setData('text/plain', this.name(this.items[index]));
            if (event.dataTransfer) event.dataTransfer.effectAllowed = 'move';
        },

        /** The top third of an item drops before it, the bottom third after it and the middle inside it. */
        dragOver(index: number, event: DragEvent) {
            if (this.dragged === null) return;

            const box = (event.currentTarget as HTMLElement).getBoundingClientRect();
            const offset = (event.clientY - box.top) / box.height;
            const place: Place = offset < 1 / 3 ? 'before' : offset > 2 / 3 ? 'after' : 'inside';
            this.drop = moveTo(this.items, this.dragged, index, place) ? { index, place } : null;
        },

        dropOn() {
            if (this.dragged !== null && this.drop) {
                const name = this.name(this.items[this.dragged]);
                const target = this.name(this.items[this.drop.index]);
                const moved = moveTo(this.items, this.dragged, this.drop.index, this.drop.place);
                if (moved) {
                    this.items = moved;
                    this.announce(
                        `${name} moved ${this.drop.place === 'inside' ? 'under' : this.drop.place} ${target}.`,
                    );
                }
            }
            this.dragEnd();
        },

        dragEnd() {
            this.dragged = null;
            this.clearDrop();
        },

        clearDrop() {
            this.drop = null;
        },

        apply(index: number, moved: KeyedItem[] | null, done: string, action: string) {
            const item = this.items[index];
            if (!moved) {
                this.announce(`${this.name(item)} can't move that way.`);
                return;
            }

            this.items = moved;
            this.announce(`${this.name(item)} ${done}.`);
            void this.$nextTick(() => this.focus(item.key, action));
        },

        focus(key: number | undefined, action: string) {
            if (key === undefined) return;
            const row = this.$root.querySelector<HTMLElement>(`[data-key="${key}"]`);
            const button = row?.querySelector<HTMLButtonElement>(`[data-action="${action}"]:not([disabled])`);
            (button ?? row?.querySelector<HTMLInputElement>('input'))?.focus();
        },

        announce(message: string) {
            // Clearing first makes screen readers read the same message twice in a row...
            this.announcement = '';
            void this.$nextTick(() => (this.announcement = message));
        },
    });
}

/** Gives the object Alpine's `this`, with `$nextTick`, `$root` and the component's own fields. */
function component<T>(data: AlpineComponent<T>): AlpineComponent<T> {
    return data;
}

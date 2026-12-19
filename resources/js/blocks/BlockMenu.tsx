import { useEffect, useRef } from 'react';
import type { KeyboardEvent } from 'react';
import { createPortal } from 'react-dom';

import type { InsertItem } from '@/blocks/registry';

export const MENU_ID = 'block-menu';

export function optionId(item: InsertItem) {
    return `${MENU_ID}-${item.name}`;
}

/**
 * The block menu's keys, wherever the typing happens (the paragraph after `/`, or the menu's own search field):
 * arrows move, Enter chooses, Escape closes. Returns whether it handled the key.
 */
export function menuKey(event: KeyboardEvent, { items, active, setActive, choose, close }: MenuControl): boolean {
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
        event.preventDefault();
        if (items.length > 0) {
            const step = event.key === 'ArrowDown' ? 1 : -1;
            setActive((active + step + items.length) % items.length);
        }

        return true;
    }
    if (event.key === 'Enter') {
        event.preventDefault();
        if (items[active]) choose(items[active]);

        return true;
    }
    if (event.key === 'Escape') {
        event.preventDefault();
        close();

        return true;
    }

    return false;
}

export interface MenuControl {
    items: InsertItem[];
    active: number;
    setActive: (index: number) => void;
    choose: (item: InsertItem) => void;
    close: () => void;
}

/**
 * The list of blocks to insert, under the paragraph typed into (`/`) or the `+` button clicked. Opened from a
 * button it has a search field of its own; after `/` the paragraph's text is the search.
 */
export function BlockMenu({
    anchor,
    control,
    search,
    onSearch,
}: {
    anchor: DOMRect;
    control: MenuControl;
    search?: string;
    onSearch?: (query: string) => void;
}) {
    const list = useRef<HTMLDivElement>(null);
    const menu = useRef<HTMLDivElement>(null);
    const { items, active, setActive, choose, close } = control;

    useEffect(() => {
        list.current?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: 'nearest' });
    }, [active, items]);

    useEffect(() => {
        function onPointerDown(event: PointerEvent) {
            if (!menu.current?.contains(event.target as Node)) close();
        }

        document.addEventListener('pointerdown', onPointerDown);

        return () => document.removeEventListener('pointerdown', onPointerDown);
    }, [close]);

    const below = anchor.bottom + 340 < window.innerHeight;
    const style = {
        left: anchor.left,
        top: below ? anchor.bottom + 6 : anchor.top - 6,
        transform: below ? undefined : 'translateY(-100%)',
    };

    // A portal: the editor sits inside the page's form, and the menu's field must not be part of it.
    return createPortal(
        <div
            ref={menu}
            style={style}
            className="fixed z-30 w-64 rounded-lg border border-line bg-surface p-1 shadow-lg"
            onMouseDown={(event) => {
                if (!(event.target instanceof HTMLInputElement)) event.preventDefault();
            }}
        >
            {onSearch && (
                <input
                    autoFocus
                    value={search ?? ''}
                    onChange={(event) => onSearch(event.target.value)}
                    onKeyDown={(event) => menuKey(event, control)}
                    placeholder="Search blocks"
                    aria-label="Search blocks"
                    role="combobox"
                    aria-expanded="true"
                    aria-controls={MENU_ID}
                    aria-activedescendant={items[active] ? optionId(items[active]) : undefined}
                    className="mb-1 w-full rounded-md border border-line bg-transparent px-2 py-1.5 text-sm text-fg placeholder:text-fg-muted focus:border-accent focus:outline-none"
                />
            )}
            <div role="status" className="sr-only">
                {items.length === 1 ? '1 block found.' : `${items.length} blocks found.`}
            </div>
            <div ref={list} id={MENU_ID} role="listbox" aria-label="Blocks" className="max-h-72 overflow-y-auto">
                {items.length === 0 && <p className="px-2 py-1.5 text-sm text-fg-muted">No blocks match.</p>}
                {items.map((item, index) => {
                    const Icon = item.icon;

                    return (
                        <div
                            key={item.name}
                            id={optionId(item)}
                            role="option"
                            aria-selected={index === active}
                            onMouseEnter={() => setActive(index)}
                            onClick={() => choose(item)}
                            className={`flex cursor-pointer items-center gap-2 rounded-md px-2 py-1.5 text-sm ${index === active ? 'bg-elevated text-fg' : 'text-fg-secondary'}`}
                        >
                            <Icon className="size-4 shrink-0" aria-hidden />
                            {item.title}
                        </div>
                    );
                })}
            </div>
        </div>,
        document.body,
    );
}

import { ArrowDown, ArrowUp, Check, Copy, GripVertical, Trash2 } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import type { DragEvent, KeyboardEvent, ReactNode } from 'react';
import { createPortal } from 'react-dom';

import type { LucideIcon } from 'lucide-react';

const mac = typeof navigator !== 'undefined' && /Mac|iPhone|iPad/.test(navigator.platform);

/** The block actions' shortcuts, shown in the menu; `blockShortcut` reads them from a key press. */
export const shortcutLabels = {
    up: mac ? '⇧⌘↑' : 'Ctrl+Shift+↑',
    down: mac ? '⇧⌘↓' : 'Ctrl+Shift+↓',
    duplicate: mac ? '⇧⌘D' : 'Ctrl+Shift+D',
    remove: mac ? '⌃⌥Z' : 'Shift+Alt+Z',
};

export type BlockAction = keyof typeof shortcutLabels;

/** Which block action a key press asks for, with Gutenberg's keys for duplicate and remove. */
export function blockShortcut(event: KeyboardEvent): BlockAction | null {
    const primary = mac ? event.metaKey : event.ctrlKey;
    // Gutenberg's "access" modifier: Ctrl+Alt on a Mac, Shift+Alt elsewhere.
    const access = mac
        ? event.ctrlKey && event.altKey && !event.metaKey
        : event.shiftKey && event.altKey && !event.ctrlKey;

    if (primary && event.shiftKey && !event.altKey) {
        if (event.key === 'ArrowUp') return 'up';
        if (event.key === 'ArrowDown') return 'down';
        if (event.key.toLowerCase() === 'd') return 'duplicate';
    }
    if (access && event.code === 'KeyZ') return 'remove';

    return null;
}

export interface TurnInto {
    name: string;
    title: string;
    icon: LucideIcon;
    active: boolean;
    apply: () => void;
}

/**
 * The handle to the left of a block: drag it to move the block, click it (or Shift+Tab to it and press Enter) for
 * the block's menu: what to turn the block into, and moving, duplicating and removing it.
 */
export function BlockOptions({
    title,
    first,
    last,
    turnInto,
    onAction,
    onDragStart,
    onDragEnd,
}: {
    title: string;
    first: boolean;
    last: boolean;
    turnInto: TurnInto[];
    onAction: (action: BlockAction) => void;
    onDragStart: (event: DragEvent<HTMLButtonElement>) => void;
    onDragEnd: () => void;
}) {
    const [open, setOpen] = useState(false);
    const handle = useRef<HTMLButtonElement>(null);

    return (
        <>
            <button
                ref={handle}
                type="button"
                draggable
                onDragStart={onDragStart}
                onDragEnd={onDragEnd}
                onClick={() => setOpen(!open)}
                aria-label={`${title} block options`}
                aria-haspopup="menu"
                aria-expanded={open}
                title="Drag to move, click for options"
                className={`absolute top-0 -left-9 flex h-7 w-6 cursor-grab items-center justify-center rounded-md text-fg-muted transition-opacity group-focus-within:opacity-100 group-hover:opacity-100 hover:bg-elevated hover:text-fg focus-visible:opacity-100 active:cursor-grabbing ${open ? 'opacity-100' : 'opacity-0'}`}
            >
                <GripVertical className="size-4" aria-hidden />
            </button>
            {open && handle.current && (
                <OptionsMenu
                    anchor={handle.current}
                    first={first}
                    last={last}
                    turnInto={turnInto}
                    onAction={onAction}
                    onClose={(refocus) => {
                        setOpen(false);
                        if (refocus) handle.current?.focus();
                    }}
                />
            )}
        </>
    );
}

function OptionsMenu({
    anchor,
    first,
    last,
    turnInto,
    onAction,
    onClose,
}: {
    anchor: HTMLElement;
    first: boolean;
    last: boolean;
    turnInto: TurnInto[];
    onAction: (action: BlockAction) => void;
    onClose: (refocus: boolean) => void;
}) {
    const menu = useRef<HTMLDivElement>(null);
    const rect = anchor.getBoundingClientRect();

    useEffect(() => {
        items()[0]?.focus();

        function onPointerDown(event: PointerEvent) {
            if (!menu.current?.contains(event.target as Node) && !anchor.contains(event.target as Node)) onClose(false);
        }

        document.addEventListener('pointerdown', onPointerDown);

        return () => document.removeEventListener('pointerdown', onPointerDown);
        // Opening focuses the first item once; `onClose` changes every render.
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, []);

    function items() {
        return Array.from(menu.current?.querySelectorAll<HTMLButtonElement>('[role^="menuitem"]:not(:disabled)') ?? []);
    }

    function onKeyDown(event: KeyboardEvent<HTMLDivElement>) {
        const all = items();
        const index = all.indexOf(document.activeElement as HTMLButtonElement);
        const moves: Record<string, number> = {
            ArrowDown: index + 1,
            ArrowUp: index - 1,
            Home: 0,
            End: all.length - 1,
        };

        if (event.key in moves) {
            event.preventDefault();
            all[(moves[event.key] + all.length) % all.length]?.focus();
        } else if (event.key === 'Escape' || event.key === 'Tab') {
            event.preventDefault();
            onClose(true);
        }
    }

    function act(run: () => void) {
        onClose(false);
        run();
    }

    return createPortal(
        <div
            ref={menu}
            role="menu"
            aria-label="Block options"
            onKeyDown={onKeyDown}
            style={{ top: rect.bottom + 4, left: rect.left }}
            className="fixed z-30 w-60 rounded-lg border border-line bg-surface p-1 shadow-lg"
        >
            {turnInto.length > 1 && (
                <>
                    <p className="px-2 pt-1 pb-0.5 text-xs font-medium text-fg-muted">Turn into</p>
                    {turnInto.map((choice) => (
                        <MenuItem
                            key={choice.name}
                            role="menuitemradio"
                            checked={choice.active}
                            icon={choice.icon}
                            onClick={() => act(choice.apply)}
                            end={choice.active ? <Check className="size-4" aria-hidden /> : null}
                        >
                            {choice.title}
                        </MenuItem>
                    ))}
                    <div role="separator" className="my-1 border-t border-line" />
                </>
            )}
            <MenuItem icon={ArrowUp} disabled={first} onClick={() => act(() => onAction('up'))} end={shortcutLabels.up}>
                Move up
            </MenuItem>
            <MenuItem
                icon={ArrowDown}
                disabled={last}
                onClick={() => act(() => onAction('down'))}
                end={shortcutLabels.down}
            >
                Move down
            </MenuItem>
            <MenuItem icon={Copy} onClick={() => act(() => onAction('duplicate'))} end={shortcutLabels.duplicate}>
                Duplicate
            </MenuItem>
            <div role="separator" className="my-1 border-t border-line" />
            <MenuItem icon={Trash2} danger onClick={() => act(() => onAction('remove'))} end={shortcutLabels.remove}>
                Delete
            </MenuItem>
        </div>,
        document.body,
    );
}

function MenuItem({
    icon: Icon,
    role = 'menuitem',
    checked,
    disabled,
    danger,
    end,
    onClick,
    children,
}: {
    icon: LucideIcon;
    role?: 'menuitem' | 'menuitemradio';
    checked?: boolean;
    disabled?: boolean;
    danger?: boolean;
    end?: ReactNode;
    onClick: () => void;
    children: ReactNode;
}) {
    return (
        <button
            type="button"
            role={role}
            aria-checked={role === 'menuitemradio' ? checked : undefined}
            disabled={disabled}
            tabIndex={-1}
            onClick={onClick}
            className={`flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-left text-sm outline-none focus:bg-elevated disabled:opacity-40 ${danger ? 'text-danger' : 'text-fg-secondary focus:text-fg'}`}
        >
            <Icon className="size-4 shrink-0" aria-hidden />
            <span className="flex-1">{children}</span>
            {end && <span className="text-xs text-fg-muted">{end}</span>}
        </button>
    );
}

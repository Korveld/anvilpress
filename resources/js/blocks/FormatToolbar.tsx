import { Bold, Code, FolderOpen, Italic, Link, Unlink } from 'lucide-react';
import { createContext, useEffect, useImperativeHandle, useRef, useState } from 'react';
import type { KeyboardEvent, ReactNode, Ref, RefObject } from 'react';
import { createPortal } from 'react-dom';

import { isMarkActive, linkAddress, linkAt, removeLink, setLink, textSelection, toggleMark } from '@/blocks/format';
import type { Mark, TextSelection } from '@/blocks/format';
import { originalUrl, useMedia } from '@/blocks/media';

export interface FormatToolbarHandle {
    /** Cmd/Ctrl+K: edit the link the selection is in, or link the selection. */
    editLink: () => void;
    /** Alt+F10, as in Gutenberg and TinyMCE: moves focus onto the toolbar shown for the selection. */
    focusToolbar: () => void;
}

/** Lets a text field's shortcuts reach the toolbar. */
export const FormatContext = createContext<RefObject<FormatToolbarHandle | null> | null>(null);

interface Shown {
    rect: DOMRect;
    marks: Record<Mark, boolean>;
    link: string | null;
    selected: boolean;
}

const marks: { mark: Mark; title: string; shortcut: string; icon: ReactNode }[] = [
    { mark: 'strong', title: 'Bold', shortcut: 'B', icon: <Bold className="size-4" aria-hidden /> },
    { mark: 'em', title: 'Italic', shortcut: 'I', icon: <Italic className="size-4" aria-hidden /> },
    { mark: 'code', title: 'Code', shortcut: 'E', icon: <Code className="size-4" aria-hidden /> },
];

/**
 * Floats above selected text in the editor's blocks: bold, italic, code and link. With the caret inside a link it
 * shows the link's address, to edit or remove it. Clicks keep the selection, so formatting applies to it.
 */
export function FormatToolbar({
    container,
    ref,
}: {
    container: RefObject<HTMLElement | null>;
    ref?: Ref<FormatToolbarHandle>;
}) {
    const [shown, setShown] = useState<Shown | null>(null);
    const [editing, setEditing] = useState<{ selection: TextSelection; value: string; error: string | null } | null>(
        null,
    );
    const editingRef = useRef(editing);
    editingRef.current = editing;

    useEffect(() => {
        function update() {
            if (editingRef.current) return;

            const selection = textSelection(container.current);
            const link = selection && linkAt(selection);
            if (!selection || (selection.range.collapsed && !link)) {
                setShown(null);
                return;
            }

            setShown({
                rect: selection.range.getBoundingClientRect(),
                marks: {
                    strong: isMarkActive('strong', selection),
                    em: isMarkActive('em', selection),
                    code: isMarkActive('code', selection),
                },
                link: link?.getAttribute('href') ?? null,
                selected: !selection.range.collapsed,
            });
        }

        document.addEventListener('selectionchange', update);
        window.addEventListener('scroll', update, true);

        return () => {
            document.removeEventListener('selectionchange', update);
            window.removeEventListener('scroll', update, true);
        };
    }, [container]);

    function startLink() {
        const selection = textSelection(container.current);
        if (!selection) return;

        const range = selection.range.cloneRange();
        setEditing({
            selection: { range, root: selection.root },
            value: linkAt(selection)?.getAttribute('href') ?? '',
            error: null,
        });
    }

    const toolbar = useRef<HTMLDivElement>(null);
    // Where the selection was when the keyboard moved onto the toolbar, to go back to with Escape.
    const returnTo = useRef<TextSelection | null>(null);

    useImperativeHandle(ref, () => ({
        editLink: startLink,
        focusToolbar() {
            const selection = textSelection(container.current);
            const first = toolbar.current?.querySelector<HTMLElement>('button, input');
            if (!selection || !first) return;

            returnTo.current = { root: selection.root, range: selection.range.cloneRange() };
            first.focus();
        },
    }));

    /** Arrow keys move between the toolbar's buttons; Escape goes back to the text. */
    function onToolbarKey(event: KeyboardEvent<HTMLDivElement>) {
        if (event.target instanceof HTMLInputElement) return;

        const buttons = Array.from(toolbar.current?.querySelectorAll<HTMLElement>('button') ?? []);
        const index = buttons.indexOf(document.activeElement as HTMLElement);
        const step = event.key === 'ArrowRight' ? 1 : event.key === 'ArrowLeft' ? -1 : 0;

        if (step !== 0 && index >= 0) {
            event.preventDefault();
            buttons[(index + step + buttons.length) % buttons.length]?.focus();
        } else if (event.key === 'Escape' && returnTo.current) {
            event.preventDefault();
            restore(returnTo.current);
            returnTo.current = null;
        }
    }

    /** Puts the saved selection back in its field, where the toolbar's own field took the focus from it. */
    function restore(selection: TextSelection) {
        selection.root.focus();
        window.getSelection()?.removeAllRanges();
        window.getSelection()?.addRange(selection.range);
    }

    const media = useMedia();

    /** Links to a file from the media library, such as a PDF; with nothing selected the file's name is the text. */
    async function linkFile() {
        if (!editing) return;

        const saved = editing.selection;
        const chosen = await media.chooseFile();
        setEditing(null);
        if (chosen) setLink(saved, originalUrl(chosen.file), chosen.file.filename);

        // The picker hands focus back to the toolbar's button when it closes, and that button is gone by then.
        const selected = window.getSelection()?.rangeCount ? window.getSelection()?.getRangeAt(0).cloneRange() : null;
        setTimeout(() => restore({ root: saved.root, range: selected ?? saved.range }));
    }

    function applyLink() {
        if (!editing) return;

        const href = linkAddress(editing.value);
        if (!href) {
            setEditing({ ...editing, error: 'Use a web or email address, or a path on this site such as /about.' });
            return;
        }

        restore(editing.selection);
        setLink(editing.selection, href);
        setEditing(null);
    }

    function unlink() {
        const selection = editing?.selection ?? textSelection(container.current);
        if (!selection) return;

        restore(selection);
        removeLink(selection);
        setEditing(null);
    }

    function cancel() {
        if (editing) restore(editing.selection);
        setEditing(null);
    }

    function format(mark: Mark) {
        const selection = textSelection(container.current);
        if (selection) toggleMark(mark, selection);
    }

    const rect = editing ? editing.selection.range.getBoundingClientRect() : shown?.rect;
    if (!rect || (!editing && !shown)) return null;

    const above = rect.top > 64;
    const style = {
        top: above ? rect.top - 8 : rect.bottom + 8,
        left: rect.left + rect.width / 2,
        transform: `translate(-50%, ${above ? '-100%' : '0'})`,
    };

    // A portal: the editor sits inside the page's form, and the toolbar must not be part of it.
    return createPortal(
        <div
            ref={toolbar}
            role="toolbar"
            aria-label="Text formatting"
            aria-orientation="horizontal"
            onKeyDown={onToolbarKey}
            style={style}
            className="fixed z-30 flex items-center gap-0.5 rounded-lg border border-line bg-surface p-1 shadow-md"
            onMouseDown={(event) => {
                if (!(event.target instanceof HTMLInputElement)) event.preventDefault();
            }}
        >
            {editing ? (
                <div className="flex items-center gap-1">
                    <label className="sr-only" htmlFor="format-link">
                        Link address
                    </label>
                    <div>
                        <input
                            id="format-link"
                            autoFocus
                            value={editing.value}
                            onChange={(event) => setEditing({ ...editing, value: event.target.value, error: null })}
                            onKeyDown={(event) => {
                                if (event.key === 'Enter') {
                                    event.preventDefault();
                                    applyLink();
                                } else if (event.key === 'Escape') {
                                    event.preventDefault();
                                    cancel();
                                }
                            }}
                            placeholder="https://example.com or /about"
                            aria-invalid={editing.error !== null}
                            aria-describedby={editing.error ? 'format-link-error' : undefined}
                            className="w-72 rounded-md border border-line bg-transparent px-2 py-1 text-sm text-fg placeholder:text-fg-muted focus:border-accent focus:outline-none"
                        />
                        {editing.error && (
                            <p id="format-link-error" className="mt-1 max-w-72 px-1 text-xs text-danger">
                                {editing.error}
                            </p>
                        )}
                    </div>
                    <ToolbarButton title="Link to a file from the media library" onClick={linkFile}>
                        <FolderOpen className="size-4" aria-hidden />
                    </ToolbarButton>
                    <ToolbarButton title="Apply link" onClick={applyLink}>
                        <Link className="size-4" aria-hidden />
                    </ToolbarButton>
                    {linkAt(editing.selection) && (
                        <ToolbarButton title="Remove link" onClick={unlink}>
                            <Unlink className="size-4" aria-hidden />
                        </ToolbarButton>
                    )}
                </div>
            ) : (
                shown && (
                    <>
                        {shown.selected &&
                            marks.map(({ mark, title, shortcut, icon }) => (
                                <ToolbarButton
                                    key={mark}
                                    title={`${title} (${shortcutLabel(shortcut)})`}
                                    pressed={shown.marks[mark]}
                                    onClick={() => format(mark)}
                                >
                                    {icon}
                                </ToolbarButton>
                            ))}
                        {shown.link && (
                            <span className="max-w-56 truncate px-2 text-xs text-fg-secondary" title={shown.link}>
                                {shown.link}
                            </span>
                        )}
                        <ToolbarButton
                            title={`${shown.link ? 'Edit link' : 'Link'} (${shortcutLabel('K')})`}
                            pressed={shown.link !== null}
                            onClick={startLink}
                        >
                            <Link className="size-4" aria-hidden />
                        </ToolbarButton>
                        {shown.link && (
                            <ToolbarButton title="Remove link" onClick={unlink}>
                                <Unlink className="size-4" aria-hidden />
                            </ToolbarButton>
                        )}
                    </>
                )
            )}
        </div>,
        document.body,
    );
}

function ToolbarButton({
    title,
    pressed,
    onClick,
    children,
}: {
    title: string;
    pressed?: boolean;
    onClick: () => void;
    children: ReactNode;
}) {
    return (
        <button
            type="button"
            title={title}
            aria-label={title}
            aria-pressed={pressed}
            onClick={onClick}
            className={`rounded-md p-1.5 ${pressed ? 'bg-accent/15 text-accent-fg' : 'text-fg-secondary hover:bg-elevated hover:text-fg'}`}
        >
            {children}
        </button>
    );
}

function shortcutLabel(key: string) {
    return /Mac|iPhone|iPad/.test(navigator.platform) ? `⌘${key}` : `Ctrl+${key}`;
}

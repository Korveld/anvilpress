import { Plus } from 'lucide-react';
import { useCallback, useEffect, useLayoutEffect, useReducer, useRef, useState } from 'react';
import type { DragEvent, FocusEvent, KeyboardEvent } from 'react';

import '@/blocks/library';
import {
    NAVIGABLE,
    captureCaret,
    caretLines,
    focusElement,
    isCaretAtEnd,
    isCaretAtStart,
    restoreCaret,
    splitAtCaret,
    textLength,
} from '@/blocks/caret';
import type { Caret, CaretTarget } from '@/blocks/caret';
import { duplicate, editorBlocks, makeBlock, toDocument, withId } from '@/blocks/document';
import type { Action, EditorBlock } from '@/blocks/document';
import { historyKey, reduceHistory, startHistory } from '@/blocks/history';
import { normalizeInline } from '@/blocks/inline';
import { clipboardBlocks, convertMarkdown, textToBlocks } from '@/blocks/paste';
import { insertInline, textSelection } from '@/blocks/format';
import { FormatContext, FormatToolbar } from '@/blocks/FormatToolbar';
import type { FormatToolbarHandle } from '@/blocks/FormatToolbar';
import { BlockFrame } from '@/blocks/library/BlockFrame';
import { BlockMenu, MENU_ID, menuKey, optionId } from '@/blocks/BlockMenu';
import { BlockOptions, blockShortcut } from '@/blocks/BlockOptions';
import type { BlockAction, TurnInto } from '@/blocks/BlockOptions';
import type { MenuControl } from '@/blocks/BlockMenu';
import { blockDefinition, blockDefinitions, insertItems } from '@/blocks/registry';
import type { BlockDefinition, BlockEditProps, BlockVariant, InsertItem } from '@/blocks/registry';
import type { Block, BlockData, Document, Inline } from '@/blocks/types';

type AnyData = BlockData[Block['type']];
type Choice = { definition: BlockDefinition; variant: BlockVariant<AnyData> };
type Actions = Omit<BlockEditProps<AnyData>, 'data' | 'setData' | 'editable' | 'menuAria'>;

/** The block menu: after `/` in a paragraph (which it replaces), or from a `+` (inserting before a block, or at the end). */
type Menu =
    | { kind: 'slash'; blockId: string; query: string }
    | { kind: 'button'; before: string | null; anchor: DOMRect; query: string };

/**
 * The content of a post or page as a list of blocks, each with its own small editor. The document is kept here and
 * reported through `onChange`; `value` is read once, so a new entry needs a new key.
 */
export function BlockEditor({
    value,
    onChange,
    conversionUrl,
    error,
}: {
    value: Document;
    onChange: (document: Document) => void;
    /** Where pasted Markdown is turned into blocks. */
    conversionUrl: string;
    /** The server's complaint about the document, such as "Block 2: …", shown at the block it names. */
    error?: string;
}) {
    const [history, record] = useReducer(reduceHistory, value, (document) => startHistory(editorBlocks(document)));
    const blocks = history.blocks;
    const [menu, setMenu] = useState<Menu | null>(null);
    // Where a dragged block would land: a slot from 0 (before the first block) to the count (after the last).
    const [dropIndex, setDropIndex] = useState<number | null>(null);
    const dragging = useRef<string | null>(null);
    // Read out by screen readers after a block moves, is copied or is deleted.
    const [announcement, setAnnouncement] = useState('');
    const [active, setActive] = useState(0);
    const container = useRef<HTMLDivElement>(null);
    const formatToolbar = useRef<FormatToolbarHandle>(null);
    const editables = useRef(new Map<string, HTMLElement>());
    const pendingFocus = useRef<{ id: string; at: CaretTarget } | null>(null);
    const pendingRestore = useRef<{ element: HTMLElement; range: Range | null } | null>(null);
    const pendingCaret = useRef<Caret | null>(null);
    // Edits dispatched in one go (a merge: update one block, remove the other) are one step to undo.
    const inAction = useRef(false);
    const reported = useRef(blocks);
    const onChangeRef = useRef(onChange);
    onChangeRef.current = onChange;

    // In a layout effect, so a keystroke's change reaches the page before the next key (Cmd+S) is handled.
    useLayoutEffect(() => {
        if (blocks === reported.current) return;

        reported.current = blocks;
        onChangeRef.current(toDocument(blocks));
    }, [blocks]);

    /** Moves focus into a block; `false` when it isn't on the page (yet). */
    function enter(id: string, at: CaretTarget) {
        const registered = editables.current.get(id);
        if (!registered) return false;

        // A block's start is its first field (a list's first item); its registered one is where text merges in.
        const first =
            at === 'start'
                ? container.current?.querySelector<HTMLElement>(`[data-block="${id}"] :is(${NAVIGABLE})`)
                : null;
        focusElement(first ?? registered, at);

        return true;
    }

    /** Applies an edit and records it in the history, with where the caret was. */
    function dispatch(action: Action) {
        record({
            type: 'edit',
            action,
            caret: captureCaret(container.current),
            at: Date.now(),
            joined: inAction.current,
        });
        if (!inAction.current) {
            inAction.current = true;
            queueMicrotask(() => {
                inAction.current = false;
            });
        }
    }

    function travel(direction: 'undo' | 'redo') {
        const step = direction === 'undo' ? history.past[history.past.length - 1] : history.future[0];
        if (!step) return;

        setMenu(null);
        pendingCaret.current = step.caret;
        record({ type: direction, caret: captureCaret(container.current) });
        setAnnouncement(direction === 'undo' ? 'Undone.' : 'Redone.');
    }

    // The browser's own undo (its Edit menu, or keys we didn't catch) would change a field behind the document's back.
    const travelRef = useRef(travel);
    travelRef.current = travel;
    useEffect(() => {
        const element = container.current;
        function onBeforeInput(event: InputEvent) {
            if (event.inputType === 'historyUndo' || event.inputType === 'historyRedo') {
                event.preventDefault();
                travelRef.current(event.inputType === 'historyUndo' ? 'undo' : 'redo');
            }
        }

        element?.addEventListener('beforeinput', onBeforeInput);

        return () => element?.removeEventListener('beforeinput', onBeforeInput);
    }, []);

    useLayoutEffect(() => {
        const caret = pendingCaret.current;
        if (caret) {
            pendingCaret.current = null;
            restoreCaret(container.current, caret);
        }
    });

    useLayoutEffect(() => {
        const target = pendingFocus.current;
        if (target && enter(target.id, target.at)) pendingFocus.current = null;

        // Moving a block moves its element, and the browser drops the focus of an element it moves.
        const restore = pendingRestore.current;
        if (restore) {
            pendingRestore.current = null;
            restore.element.focus();
            if (restore.range) {
                window.getSelection()?.removeAllRanges();
                window.getSelection()?.addRange(restore.range);
            }
        }
    });

    /** Focus after the blocks change: the block may only appear with the next render. */
    const focus = (id: string, at: CaretTarget) => {
        pendingFocus.current = { id, at };
    };

    /** One stable callback per block: a new one each render would make React detach and reattach the element. */
    const editableCallbacks = useRef(new Map<string, (element: HTMLElement | null) => void>());
    const editable = (id: string) => {
        let callback = editableCallbacks.current.get(id);
        if (!callback) {
            callback = (element) => {
                if (element) {
                    editables.current.set(id, element);
                } else {
                    editables.current.delete(id);
                }
            };
            editableCallbacks.current.set(id, callback);
        }

        return callback;
    };

    const items = menu ? insertItems(menu.query) : [];
    const closeMenu = useCallback(() => setMenu(null), []);

    /** Puts the chosen block in place of the `/` paragraph, before the `+` clicked, or at the end. */
    function chooseItem(item: InsertItem) {
        if (!menu) return;

        const made = withId(item.make());
        const last = blocks[blocks.length - 1];

        if (menu.kind === 'slash') {
            dispatch({ type: 'replace', id: menu.blockId, blocks: [made] });
        } else if (menu.before !== null) {
            dispatch({ type: 'insert-before', before: menu.before, blocks: [made] });
        } else if (last?.type === 'paragraph' && last.data.text === '') {
            dispatch({ type: 'replace', id: last.id, blocks: [made] });
        } else {
            dispatch({ type: 'insert', after: null, blocks: [made] });
        }
        focus(made.id, 'start');
        setMenu(null);
        setAnnouncement(`${item.title} block added.`);
    }

    const control: MenuControl = { items, active, setActive, choose: chooseItem, close: closeMenu };

    function openMenu(before: string | null, button: HTMLElement) {
        setMenu({ kind: 'button', before, anchor: button.getBoundingClientRect(), query: '' });
        setActive(0);
    }

    function actions(block: EditorBlock, index: number): Actions {
        return {
            onSplit(before: Inline, after: Inline) {
                const text = blockDefinition(block.type)?.text;
                if (!text) return;

                const next = makeBlock('paragraph', { text: after });
                const kept = { ...block, data: text.set(block.data as never, before) } as EditorBlock;
                dispatch({ type: 'replace', id: block.id, blocks: [kept, next] });
                focus(next.id, 'start');
            },
            onMergeBackward() {
                const previous = blocks[index - 1];
                if (!previous) return;

                const text = blockDefinition(block.type)?.text?.get(block.data as never) ?? '';
                const previousDefinition = blockDefinition(previous.type);
                const target = previousDefinition?.mergeTarget ?? previousDefinition?.text;

                if (target) {
                    const start = target.get(previous.data as never);
                    dispatch({
                        type: 'update',
                        id: previous.id,
                        data: target.set(previous.data as never, start + text),
                    });
                    dispatch({ type: 'remove', id: block.id });
                    focus(previous.id, textLength(start));
                } else if (text === '') {
                    dispatch({ type: 'remove', id: block.id });
                    focus(previous.id, 'end');
                } else {
                    enter(previous.id, 'end');
                }
            },
            onMergeForward() {
                const next = blocks[index + 1];
                if (!next) return;

                const definition = blockDefinition(block.type);
                const target = definition?.mergeTarget ?? definition?.text;
                const nextText = blockDefinition(next.type)?.text;

                if (target && nextText) {
                    const start = target.get(block.data as never);
                    const end = nextText.get(next.data as never);
                    dispatch({ type: 'update', id: block.id, data: target.set(block.data as never, start + end) });
                    dispatch({ type: 'remove', id: next.id });
                    focus(block.id, textLength(start));
                } else {
                    enter(next.id, 'start');
                }
            },
            onSlash(query) {
                if (query !== null) {
                    if (menu?.kind !== 'slash' || menu.query !== query) setActive(0);
                    setMenu({ kind: 'slash', blockId: block.id, query });
                } else if (menu?.kind === 'slash' && menu.blockId === block.id) {
                    setMenu(null);
                }
            },
            onMenuKey(event) {
                return menu?.kind === 'slash' && menu.blockId === block.id && menuKey(event, control);
            },
            async onPaste(clipboard, element) {
                // Read now: converting Markdown waits for the server.
                const selection = textSelection(element);
                const [before, after] = splitAtCaret(element).map(normalizeInline);
                const pasted =
                    clipboardBlocks(clipboard) ??
                    (await convertMarkdown(conversionUrl, clipboard.text).catch(() => textToBlocks(clipboard.text)));
                if (pasted.length === 0) return;

                if (pasted.length === 1 && pasted[0].type === 'paragraph') {
                    if (selection) insertInline(selection, pasted[0].data.text);
                    return;
                }

                // Whole blocks go around the caret: the text before it stays in this block, the text after it follows.
                const text = blockDefinition(block.type)?.text;
                if (!text) return;

                const added = pasted.map(withId);
                const kept = before ? [{ ...block, data: text.set(block.data as never, before) } as EditorBlock] : [];
                const rest = after ? [makeBlock('paragraph', { text: after })] : [];
                dispatch({ type: 'replace', id: block.id, blocks: [...kept, ...added, ...rest] });
                focus(added[added.length - 1].id, 'end');
                setAnnouncement(`Pasted ${added.length} blocks.`);
            },
            onReplace(replacement, at) {
                const added = replacement.map(withId);
                dispatch({ type: 'replace', id: block.id, blocks: added });
                if (at && added[at.index]) focus(added[at.index].id, at.at);
            },
            onExit() {
                const next = makeBlock('paragraph', { text: '' });
                dispatch({ type: 'insert', after: block.id, blocks: [next] });
                focus(next.id, 'start');
            },
            onRemove(direction) {
                const before = blocks[index - 1];
                const after = blocks[index + 1];
                const neighbour = direction === 'backward' ? (before ?? after) : (after ?? before);

                dispatch({ type: 'remove', id: block.id });
                if (neighbour) focus(neighbour.id, neighbour === before ? 'end' : 'start');
            },
        };
    }

    /** Text blocks turn into any block made from text; other blocks switch between their own kinds. */
    function choicesFor(block: EditorBlock): Choice[] {
        const definition = blockDefinition(block.type);
        if (!definition) return [];

        if (definition.text) {
            return blockDefinitions().flatMap((candidate) =>
                (candidate.variants ?? [])
                    .filter((variant) => variant.fromText)
                    .map((variant) => ({ definition: candidate, variant })),
            );
        }

        return (definition.variants ?? [])
            .filter((variant) => variant.fromSame)
            .map((variant) => ({ definition, variant }));
    }

    function switchTo(block: EditorBlock, { definition, variant }: Choice) {
        const data =
            definition.type === block.type && variant.fromSame
                ? variant.fromSame(block.data)
                : variant.fromText?.(blockDefinition(block.type)?.text?.get(block.data as never) ?? '');
        if (!data) return;

        const switched = { ...block, type: definition.type, data } as EditorBlock;
        dispatch({ type: 'replace', id: block.id, blocks: [switched] });
        focus(block.id, 'end');
        setAnnouncement(`Turned into ${variant.title}.`);
    }

    // "Block 2: …" belongs to the second block; any other complaint to the document as a whole.
    const blockError = /^Block (\d+): (.+)$/s.exec(error ?? '');
    const errorIndex = blockError ? Number(blockError[1]) - 1 : -1;
    const errorBlock = blocks[errorIndex];
    const errorText = blockError ? blockError[2] : error;

    // A failed save takes the caret to the block it failed on.
    const errorBlockId = errorBlock?.id;
    useEffect(() => {
        if (!errorBlockId) return;
        enter(errorBlockId, 'start');
        container.current?.querySelector(`[data-block="${errorBlockId}"]`)?.scrollIntoView({ block: 'center' });
        // Only when a new error arrives, not on every edit.
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [error]);

    function titleOf(block: EditorBlock) {
        return blockDefinition(block.type)?.title ?? block.type;
    }

    function turnIntoFor(block: EditorBlock): TurnInto[] {
        return choicesFor(block).map((choice) => ({
            name: choice.variant.name,
            title: choice.variant.title,
            icon: choice.variant.icon,
            active: choice.definition.type === block.type && choice.variant.isActive(block.data),
            apply: () => switchTo(block, choice),
        }));
    }

    /** Moves a block to a slot, keeping the focus and selection where they were (in the block, or on its handle). */
    function move(block: EditorBlock, index: number) {
        if (index < 0 || index > blocks.length) return;

        const active = document.activeElement;
        const selection = window.getSelection();
        if (active instanceof HTMLElement && active.closest('[data-block]')?.getAttribute('data-block') === block.id) {
            pendingRestore.current = {
                element: active,
                range: selection?.rangeCount ? selection.getRangeAt(0).cloneRange() : null,
            };
        } else {
            focus(block.id, 'start');
        }
        dispatch({ type: 'move', id: block.id, index });
    }

    function run(action: BlockAction, block: EditorBlock, index: number) {
        const name = titleOf(block);

        if (action === 'up' || action === 'down') {
            const to = action === 'up' ? index - 1 : index + 2;
            if (to < 0 || to > blocks.length) return;
            move(block, to);
            setAnnouncement(`${name} block moved ${action}.`);
        } else if (action === 'duplicate') {
            const copy = duplicate(block);
            dispatch({ type: 'insert', after: block.id, blocks: [copy] });
            focus(copy.id, 'start');
            setAnnouncement(`${name} block duplicated.`);
        } else {
            actions(block, index).onRemove('backward');
            setAnnouncement(`${name} block deleted.`);
        }
    }

    function onKeyDown(event: KeyboardEvent<HTMLDivElement>) {
        const direction = historyKey(event);
        if (direction) {
            event.preventDefault();
            travel(direction);
            return;
        }

        const action = blockShortcut(event);
        const wrapper = (event.target as HTMLElement).closest('[data-block]');
        const index = blocks.findIndex(({ id }) => id === wrapper?.getAttribute('data-block'));

        if (action && index >= 0) {
            event.preventDefault();
            run(action, blocks[index], index);
            return;
        }
        navigate(event);
    }

    function startDrag(event: DragEvent<HTMLButtonElement>, block: EditorBlock) {
        dragging.current = block.id;
        event.dataTransfer.effectAllowed = 'move';
        event.dataTransfer.setData('text/plain', titleOf(block));

        const wrapper = event.currentTarget.closest('[data-block]');
        if (wrapper) event.dataTransfer.setDragImage(wrapper, 0, 0);
    }

    function endDrag() {
        dragging.current = null;
        setDropIndex(null);
    }

    /** The slot under the pointer: before the first block whose middle is below it, or after the last. */
    function onDragOver(event: DragEvent<HTMLDivElement>) {
        if (!dragging.current || !container.current) return;

        event.preventDefault();
        event.dataTransfer.dropEffect = 'move';

        const wrappers = Array.from(container.current.querySelectorAll(':scope > [data-block]'));
        const index = wrappers.findIndex((wrapper) => {
            const rect = wrapper.getBoundingClientRect();
            return event.clientY < rect.top + rect.height / 2;
        });
        const slot = index < 0 ? wrappers.length : index;
        if (slot !== dropIndex) setDropIndex(slot);
    }

    function onDrop(event: DragEvent<HTMLDivElement>) {
        const block = blocks.find(({ id }) => id === dragging.current);
        if (!block || dropIndex === null) return;

        event.preventDefault();
        move(block, dropIndex);
        setAnnouncement(`${titleOf(block)} block moved.`);
        endDrag();
    }

    /** Whether a drop at the slot would move the dragged block at all. */
    function movesAt(slot: number) {
        const from = blocks.findIndex(({ id }) => id === dragging.current);

        return dropIndex === slot && from >= 0 && slot !== from && slot !== from + 1;
    }

    /**
     * Arrow keys at the edge of a field go on to the field before or after it, across blocks and inside them (list
     * items, a quote's citation, an image's caption), as if the document were one text.
     */
    function navigate(event: KeyboardEvent<HTMLDivElement>) {
        const step = arrowSteps[event.key];
        if (!step || event.defaultPrevented || event.shiftKey || event.altKey || event.metaKey || event.ctrlKey) return;

        const field = event.target as HTMLElement;
        if (!atEdge(field, event.key) || !container.current) return;

        const fields = Array.from(container.current.querySelectorAll<HTMLElement>(NAVIGABLE));
        const next = fields[fields.indexOf(field) + step];
        if (!next) return;

        event.preventDefault();
        focusElement(next, step < 0 ? 'end' : 'start');
    }

    function onBlur(event: FocusEvent) {
        if (!event.currentTarget.contains(event.relatedTarget) && menu?.kind === 'slash') setMenu(null);
    }

    return (
        <FormatContext value={formatToolbar}>
            <div
                ref={container}
                className="ap-prose"
                onBlur={onBlur}
                onKeyDown={onKeyDown}
                onDragOver={onDragOver}
                onDrop={onDrop}
                onDragLeave={(event) => {
                    if (!event.currentTarget.contains(event.relatedTarget as Node | null)) setDropIndex(null);
                }}
            >
                {blocks.map((block, index) => {
                    const definition = blockDefinition(block.type);
                    const Edit = definition?.Edit;
                    const blockActions = actions(block, index);
                    const slashHere = menu?.kind === 'slash' && menu.blockId === block.id;

                    return (
                        <div
                            key={block.id}
                            data-block={block.id}
                            role="group"
                            aria-label={`${titleOf(block)} block`}
                            aria-describedby={block === errorBlock ? `block-error-${block.id}` : undefined}
                            className={`group relative before:pointer-events-none before:absolute before:inset-y-0 before:-left-3 before:w-0.5 before:rounded-full focus-within:before:bg-accent/60 ${block === errorBlock ? 'before:bg-danger' : ''}`}
                            onFocus={() => {
                                if (menu?.kind === 'slash' && menu.blockId !== block.id) setMenu(null);
                            }}
                        >
                            {movesAt(index) && <DropLine />}
                            <InsertButton label="Add a block here" onClick={(button) => openMenu(block.id, button)} />
                            <BlockOptions
                                title={titleOf(block)}
                                first={index === 0}
                                last={index === blocks.length - 1}
                                turnInto={turnIntoFor(block)}
                                onAction={(action) => run(action, block, index)}
                                onDragStart={(event) => startDrag(event, block)}
                                onDragEnd={endDrag}
                            />
                            {Edit ? (
                                <Edit
                                    data={block.data as never}
                                    setData={(data) => dispatch({ type: 'update', id: block.id, data })}
                                    editable={editable(block.id)}
                                    {...blockActions}
                                    menuAria={
                                        slashHere
                                            ? {
                                                  'aria-expanded': true,
                                                  'aria-controls': MENU_ID,
                                                  'aria-activedescendant': items[active]
                                                      ? optionId(items[active])
                                                      : undefined,
                                              }
                                            : undefined
                                    }
                                />
                            ) : (
                                <BlockFrame
                                    label={`${block.type} block, not supported`}
                                    editable={editable(block.id)}
                                    onExit={blockActions.onExit}
                                    onRemove={blockActions.onRemove}
                                >
                                    <p className="text-sm text-fg-muted">
                                        This “{block.type}” block can't be edited here; it is kept as it is.
                                    </p>
                                </BlockFrame>
                            )}
                            {block === errorBlock && (
                                <p id={`block-error-${block.id}`} role="alert" className="mt-1 text-sm text-danger">
                                    {errorText}
                                </p>
                            )}
                        </div>
                    );
                })}
                {errorText && !errorBlock && (
                    <p role="alert" className="text-sm text-danger">
                        {errorText}
                    </p>
                )}
                {movesAt(blocks.length) && (
                    <div className="relative h-0">
                        <DropLine />
                    </div>
                )}
                <button
                    type="button"
                    onClick={(event) => openMenu(null, event.currentTarget)}
                    className="flex items-center gap-1.5 rounded-md px-1 py-0.5 text-sm text-fg-muted hover:bg-elevated hover:text-fg"
                >
                    <Plus className="size-4" aria-hidden />
                    Add block
                </button>
                <FormatToolbar container={container} ref={formatToolbar} />
                <div aria-live="polite" className="sr-only">
                    {announcement}
                </div>
                {menu && (
                    <BlockMenu
                        anchor={
                            menu.kind === 'button'
                                ? menu.anchor
                                : (editables.current.get(menu.blockId)?.getBoundingClientRect() ?? new DOMRect())
                        }
                        control={control}
                        search={menu.kind === 'button' ? menu.query : undefined}
                        onSearch={
                            menu.kind === 'button'
                                ? (query) => {
                                      setMenu({ ...menu, query });
                                      setActive(0);
                                  }
                                : undefined
                        }
                    />
                )}
            </div>
        </FormatContext>
    );
}

/** Between blocks, shown on hover: a mouse shortcut, as `/` in a paragraph does the same from the keyboard. */
function InsertButton({ label, onClick }: { label: string; onClick: (button: HTMLElement) => void }) {
    return (
        <button
            type="button"
            tabIndex={-1}
            title={label}
            aria-label={label}
            onMouseDown={(event) => event.preventDefault()}
            onClick={(event) => onClick(event.currentTarget)}
            className="absolute -top-3.5 left-1/2 z-10 flex size-6 -translate-x-1/2 items-center justify-center rounded-full border border-line bg-surface text-fg-muted opacity-0 shadow-sm transition-opacity group-hover:opacity-100 hover:text-fg"
        >
            <Plus className="size-3.5" aria-hidden />
        </button>
    );
}

/** Where a dragged block would land, in the gap above the block it is drawn in. */
function DropLine() {
    return <div aria-hidden className="pointer-events-none absolute inset-x-0 -top-2.5 h-0.5 rounded-full bg-accent" />;
}

const arrowSteps: Record<string, number> = { ArrowUp: -1, ArrowLeft: -1, ArrowDown: 1, ArrowRight: 1 };

/** Whether the arrow key would leave the field: its first or last line, its start or end; a block frame always. */
function atEdge(field: HTMLElement, key: string) {
    if (field.matches('[data-block-frame]')) return true;

    if (field.matches('[data-rich-text]')) {
        if (key === 'ArrowLeft') return isCaretAtStart(field);
        if (key === 'ArrowRight') return isCaretAtEnd(field);

        return key === 'ArrowUp' ? caretLines(field).first : caretLines(field).last;
    }

    if (field instanceof HTMLTextAreaElement) {
        const { selectionStart: start, selectionEnd: end, value } = field;
        if (start !== end) return false;
        if (key === 'ArrowLeft') return start === 0;
        if (key === 'ArrowRight') return start === value.length;

        return key === 'ArrowUp' ? !value.slice(0, start).includes('\n') : !value.slice(start).includes('\n');
    }

    return false;
}

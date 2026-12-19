import { useEffect, useImperativeHandle, useLayoutEffect, useReducer, useRef, useState } from 'react';
import type { FocusEvent, KeyboardEvent, Ref } from 'react';

import '@/blocks/library';
import { caretLines, focusElement, isCaretAtEnd, isCaretAtStart, textLength } from '@/blocks/caret';
import type { CaretTarget } from '@/blocks/caret';
import { editorBlocks, makeBlock, reduce, toDocument, withId } from '@/blocks/document';
import type { EditorBlock } from '@/blocks/document';
import { FormatContext, FormatToolbar } from '@/blocks/FormatToolbar';
import type { FormatToolbarHandle } from '@/blocks/FormatToolbar';
import { BlockFrame } from '@/blocks/library/BlockFrame';
import { blockDefinition, blockDefinitions } from '@/blocks/registry';
import type { BlockDefinition, BlockEditProps, BlockVariant } from '@/blocks/registry';
import type { Block, BlockData, Document, Inline } from '@/blocks/types';

export interface BlockEditorHandle {
    /** Puts blocks after the block being edited (in place of it, if it is an empty paragraph), or at the end. */
    insert: (blocks: Block[]) => void;
}

type AnyData = BlockData[Block['type']];
type Choice = { definition: BlockDefinition; variant: BlockVariant<AnyData> };
type Actions = Omit<BlockEditProps<AnyData>, 'data' | 'setData' | 'editable'>;

/**
 * The content of a post or page as a list of blocks, each with its own small editor. The document is kept here and
 * reported through `onChange`; `value` is read once, so a new entry needs a new key.
 */
export function BlockEditor({
    value,
    onChange,
    ref,
}: {
    value: Document;
    onChange: (document: Document) => void;
    ref?: Ref<BlockEditorHandle>;
}) {
    const [blocks, dispatch] = useReducer(reduce, value, editorBlocks);
    const [focused, setFocused] = useState<string | null>(null);
    // While typing the block toolbar hides, so it never covers the text above; moving the mouse brings it back.
    const [typing, setTyping] = useState(false);
    // Selected text gets the formatting toolbar instead.
    const [formatting, setFormatting] = useState(false);
    const lastFocused = useRef<string | null>(null);
    const container = useRef<HTMLDivElement>(null);
    const formatToolbar = useRef<FormatToolbarHandle>(null);
    const editables = useRef(new Map<string, HTMLElement>());
    const pendingFocus = useRef<{ id: string; at: CaretTarget } | null>(null);
    const reported = useRef(blocks);
    const onChangeRef = useRef(onChange);
    onChangeRef.current = onChange;

    useEffect(() => {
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

    useLayoutEffect(() => {
        const target = pendingFocus.current;
        if (target && enter(target.id, target.at)) pendingFocus.current = null;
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

    useImperativeHandle(ref, () => ({
        insert(inserted) {
            const added = inserted.map(withId);
            const anchor = blocks.find(({ id }) => id === lastFocused.current);
            const emptyParagraph = anchor?.type === 'paragraph' && anchor.data.text === '';

            if (anchor && emptyParagraph) {
                dispatch({ type: 'replace', id: anchor.id, blocks: added });
            } else {
                dispatch({ type: 'insert', after: anchor?.id ?? null, blocks: added });
            }
            if (added.length > 0) focus(added[added.length - 1].id, 'end');
        },
    }));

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
        if (!event.currentTarget.contains(event.relatedTarget)) setFocused(null);
    }

    return (
        <FormatContext value={formatToolbar}>
            <div
                ref={container}
                className="ap-prose"
                onBlur={onBlur}
                onKeyDown={(event) => {
                    if (!event.metaKey && !event.ctrlKey && !event.altKey && !typing) setTyping(true);
                    navigate(event);
                }}
                onMouseMove={() => typing && setTyping(false)}
            >
                {blocks.map((block, index) => {
                    const definition = blockDefinition(block.type);
                    const Edit = definition?.Edit;
                    const choices = focused === block.id && !typing && !formatting ? choicesFor(block) : [];
                    const blockActions = actions(block, index);

                    return (
                        <div
                            key={block.id}
                            data-block={block.id}
                            className="relative"
                            onFocus={() => {
                                setFocused(block.id);
                                lastFocused.current = block.id;
                            }}
                        >
                            {choices.length > 1 && (
                                <BlockToolbar
                                    block={block}
                                    choices={choices}
                                    onSwitch={(choice) => switchTo(block, choice)}
                                />
                            )}
                            {Edit ? (
                                <Edit
                                    data={block.data as never}
                                    setData={(data) => dispatch({ type: 'update', id: block.id, data })}
                                    editable={editable(block.id)}
                                    {...blockActions}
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
                        </div>
                    );
                })}
                <FormatToolbar container={container} onVisible={setFormatting} ref={formatToolbar} />
            </div>
        </FormatContext>
    );
}

const NAVIGABLE = '[data-rich-text], textarea, [data-block-frame]';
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

/** Switches the block between kinds, keeping its content. */
function BlockToolbar({
    block,
    choices,
    onSwitch,
}: {
    block: EditorBlock;
    choices: Choice[];
    onSwitch: (choice: Choice) => void;
}) {
    return (
        <div
            role="toolbar"
            aria-label="Block type"
            className="absolute -top-11 left-0 z-10 flex gap-0.5 rounded-lg border border-line bg-surface p-1 shadow-sm"
            onMouseDown={(event) => event.preventDefault()}
        >
            {choices.map((choice) => {
                const active = choice.definition.type === block.type && choice.variant.isActive(block.data);
                const Icon = choice.variant.icon;

                return (
                    <button
                        key={choice.variant.name}
                        type="button"
                        title={choice.variant.title}
                        aria-label={choice.variant.title}
                        aria-pressed={active}
                        onClick={() => onSwitch(choice)}
                        className={`rounded-md p-1.5 ${active ? 'bg-accent/15 text-accent-fg' : 'text-fg-secondary hover:bg-elevated hover:text-fg'}`}
                    >
                        <Icon className="size-4" aria-hidden />
                    </button>
                );
            })}
        </div>
    );
}

import { useEffect, useImperativeHandle, useLayoutEffect, useReducer, useRef, useState } from 'react';
import type { FocusEvent, KeyboardEvent, ReactNode, Ref } from 'react';

import '@/blocks/library';
import { placeCaret, textLength } from '@/blocks/caret';
import { editorBlocks, makeBlock, reduce, toDocument, withId } from '@/blocks/document';
import type { EditorBlock } from '@/blocks/document';
import { blockDefinition, blockDefinitions } from '@/blocks/registry';
import type { BlockDefinition, BlockVariant } from '@/blocks/registry';
import type { Block, BlockData, Document, Inline, ListItem } from '@/blocks/types';

export interface BlockEditorHandle {
    /** Puts blocks after the block being edited (in place of it, if it is an empty paragraph), or at the end. */
    insert: (blocks: Block[]) => void;
}

type CaretTarget = 'start' | 'end' | number;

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
    const lastFocused = useRef<string | null>(null);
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

    useLayoutEffect(() => {
        const target = pendingFocus.current;
        const element = target && editables.current.get(target.id);
        if (!target || !element) return;

        pendingFocus.current = null;
        if (element.isContentEditable) {
            placeCaret(element, target.at);
        } else {
            element.focus();
        }
    });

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

    function split(block: EditorBlock, before: Inline, after: Inline) {
        const text = blockDefinition(block.type)?.text;
        if (!text) return;

        const next = makeBlock('paragraph', { text: after });
        const kept = { ...block, data: text.set(block.data as never, before) } as EditorBlock;

        dispatch({ type: 'replace', id: block.id, blocks: [kept, next] });
        focus(next.id, 'start');
    }

    function mergeBackward(block: EditorBlock, index: number) {
        const previous = blocks[index - 1];
        if (!previous) return;

        const text = blockDefinition(block.type)?.text?.get(block.data as never) ?? '';
        const previousText = blockDefinition(previous.type)?.text;

        if (previousText) {
            const start = previousText.get(previous.data as never);
            dispatch({ type: 'update', id: previous.id, data: previousText.set(previous.data as never, start + text) });
            dispatch({ type: 'remove', id: block.id });
            focus(previous.id, textLength(start));
        } else {
            if (text === '') dispatch({ type: 'remove', id: block.id });
            focus(previous.id, 'end');
        }
    }

    function switchVariant(
        block: EditorBlock,
        definition: BlockDefinition,
        variant: BlockVariant<BlockData[Block['type']]>,
    ) {
        const text = blockDefinition(block.type)?.text?.get(block.data as never) ?? '';
        const switched = { ...block, type: definition.type, data: variant.fromText(text) } as EditorBlock;

        dispatch({ type: 'replace', id: block.id, blocks: [switched] });
        focus(block.id, 'end');
    }

    /** A block without an editor: Enter adds a paragraph after it, Backspace or Delete removes it. */
    function readOnlyKeys(event: KeyboardEvent, block: EditorBlock, index: number) {
        if (event.target !== event.currentTarget) return;

        if (event.key === 'Enter') {
            event.preventDefault();
            const next = makeBlock('paragraph', { text: '' });
            dispatch({ type: 'insert', after: block.id, blocks: [next] });
            focus(next.id, 'start');
        } else if (event.key === 'Backspace' || event.key === 'Delete') {
            event.preventDefault();
            const neighbour =
                event.key === 'Backspace'
                    ? (blocks[index - 1] ?? blocks[index + 1])
                    : (blocks[index + 1] ?? blocks[index - 1]);
            dispatch({ type: 'remove', id: block.id });
            if (neighbour) focus(neighbour.id, event.key === 'Backspace' ? 'end' : 'start');
        }
    }

    function onBlur(event: FocusEvent) {
        if (!event.currentTarget.contains(event.relatedTarget)) setFocused(null);
    }

    return (
        <div
            className="ap-prose"
            onBlur={onBlur}
            onKeyDown={(event) => {
                if (!event.metaKey && !event.ctrlKey && !event.altKey && !typing) setTyping(true);
            }}
            onMouseMove={() => typing && setTyping(false)}
        >
            {blocks.map((block, index) => {
                const definition = blockDefinition(block.type);
                const Edit = definition?.Edit;

                return (
                    <div
                        key={block.id}
                        className="relative"
                        onFocus={() => {
                            setFocused(block.id);
                            lastFocused.current = block.id;
                        }}
                    >
                        {focused === block.id && !typing && definition?.text && (
                            <TextTypeToolbar block={block} onSwitch={(...args) => switchVariant(block, ...args)} />
                        )}
                        {Edit ? (
                            <Edit
                                data={block.data as never}
                                setData={(data) => dispatch({ type: 'update', id: block.id, data })}
                                editable={editable(block.id)}
                                onSplit={(before, after) => split(block, before, after)}
                                onMergeBackward={() => mergeBackward(block, index)}
                            />
                        ) : (
                            <div
                                ref={editable(block.id)}
                                tabIndex={0}
                                role="group"
                                aria-label={`${definition?.title ?? block.type} block, read-only`}
                                onKeyDown={(event) => readOnlyKeys(event, block, index)}
                                className="rounded-md outline-offset-4 focus-visible:outline-2 focus-visible:outline-accent"
                            >
                                <ReadOnlyBlock block={block} />
                            </div>
                        )}
                    </div>
                );
            })}
        </div>
    );
}

/** Switches a text block between paragraph and heading levels, keeping its text. */
function TextTypeToolbar({
    block,
    onSwitch,
}: {
    block: EditorBlock;
    onSwitch: (definition: BlockDefinition, variant: BlockVariant<BlockData[Block['type']]>) => void;
}) {
    const choices = blockDefinitions().flatMap((definition) =>
        definition.text ? (definition.variants ?? []).map((variant) => ({ definition, variant })) : [],
    );

    return (
        <div
            role="toolbar"
            aria-label="Block type"
            className="absolute -top-11 left-0 z-10 flex gap-0.5 rounded-lg border border-line bg-surface p-1 shadow-sm"
            onMouseDown={(event) => event.preventDefault()}
        >
            {choices.map(({ definition, variant }) => {
                const active = definition.type === block.type && variant.isActive(block.data as never);
                const Icon = variant.icon;

                return (
                    <button
                        key={variant.name}
                        type="button"
                        title={variant.title}
                        aria-label={variant.title}
                        aria-pressed={active}
                        onClick={() => onSwitch(definition, variant)}
                        className={`rounded-md p-1.5 ${active ? 'bg-accent/15 text-accent-fg' : 'text-fg-secondary hover:bg-elevated hover:text-fg'}`}
                    >
                        <Icon className="size-4" aria-hidden />
                    </button>
                );
            })}
        </div>
    );
}

/** How a block without an editor looks; the text in it was cleaned by the server or by the editor. */
function ReadOnlyBlock({ block }: { block: EditorBlock }) {
    switch (block.type) {
        case 'list':
            return <ListPreview ordered={block.data.ordered} items={block.data.items} />;
        case 'quote':
            return (
                <blockquote>
                    <p dangerouslySetInnerHTML={{ __html: block.data.text }} />
                    {block.data.citation && <cite dangerouslySetInnerHTML={{ __html: block.data.citation }} />}
                </blockquote>
            );
        case 'code':
            return (
                <pre>
                    <code>{block.data.code}</code>
                </pre>
            );
        case 'separator':
            return <hr />;
        case 'image':
            return (
                <figure>
                    <img src={block.data.url} alt={block.data.alt ?? ''} />
                    {block.data.caption && <figcaption dangerouslySetInnerHTML={{ __html: block.data.caption }} />}
                </figure>
            );
        case 'classic':
            return (
                <Labelled label="Classic block · Markdown">
                    <pre>
                        <code>{block.data.markdown}</code>
                    </pre>
                </Labelled>
            );
        default:
            return null;
    }
}

function ListPreview({ ordered, items }: { ordered: boolean; items: ListItem[] }) {
    const Tag = ordered ? 'ol' : 'ul';

    return (
        <Tag>
            {items.map((item, index) => (
                <li key={index}>
                    <span dangerouslySetInnerHTML={{ __html: item.text }} />
                    {item.items && item.items.length > 0 && <ListPreview ordered={ordered} items={item.items} />}
                </li>
            ))}
        </Tag>
    );
}

function Labelled({ label, children }: { label: string; children: ReactNode }) {
    return (
        <div>
            <p className="mb-1 text-xs font-medium text-fg-muted">{label}</p>
            {children}
        </div>
    );
}

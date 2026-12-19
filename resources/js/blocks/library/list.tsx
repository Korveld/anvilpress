import { List as ListIcon, ListOrdered } from 'lucide-react';
import { useLayoutEffect, useRef } from 'react';
import type { KeyboardEvent } from 'react';

import { focusElement, textLength } from '@/blocks/caret';
import type { CaretTarget } from '@/blocks/caret';
import { indent, itemAt, lastPath, mergeIntoPrevious, outdent, setText, splitItem } from '@/blocks/list';
import type { Change, Path } from '@/blocks/list';
import { registerBlock } from '@/blocks/registry';
import type { BlockEditProps, BlockVariant } from '@/blocks/registry';
import { RichText } from '@/blocks/RichText';
import type { Block, List, ListItem } from '@/blocks/types';

const key = (path: Path) => path.join('.');

/**
 * A bulleted or numbered list, each item its own text. Enter adds an item, Tab and Shift+Tab nest and un-nest it,
 * Enter on an empty item leaves the list (or un-nests the item), and Backspace at an item's start joins it to the
 * one above; at the first item it turns into a paragraph before the list.
 */
function ListEdit({ data, setData, editable, onReplace, onMergeForward }: BlockEditProps<List>) {
    const elements = useRef(new Map<string, HTMLElement>());
    const pending = useRef<{ path: Path; at: CaretTarget } | null>(null);

    useLayoutEffect(() => {
        editable(elements.current.get(key(lastPath(data.items))) ?? null);

        const target = pending.current;
        const element = target && elements.current.get(key(target.path));
        if (target && element) {
            pending.current = null;
            focusElement(element, target.at);
        }
    });

    function apply(change: Change, at: CaretTarget) {
        pending.current = { path: change.focus, at };
        setData({ ...data, items: change.items });
    }

    function list(items: ListItem[]): Block {
        return { type: 'list', data: { ordered: data.ordered, items } };
    }

    function split(path: Path, before: string, after: string) {
        const item = itemAt(data.items, path);
        const empty = before === '' && after === '' && !(item.items && item.items.length > 0);

        if (!empty) {
            apply(splitItem(data.items, path, before, after), 'start');
        } else if (path.length > 1) {
            const change = outdent(data.items, path);
            if (change) apply(change, 'start');
        } else {
            const index = path[0];
            const above = data.items.slice(0, index);
            const below = data.items.slice(index + 1);
            const blocks = [
                ...(above.length > 0 ? [list(above)] : []),
                { type: 'paragraph', data: { text: '' } } as Block,
                ...(below.length > 0 ? [list(below)] : []),
            ];
            onReplace(blocks, { index: above.length > 0 ? 1 : 0, at: 'start' });
        }
    }

    function mergeBackward(path: Path) {
        if (path.length > 1) {
            const change = outdent(data.items, path);
            if (change) apply(change, 'start');
            return;
        }

        const merged = mergeIntoPrevious(data.items, path);
        if (merged) {
            apply(merged, textLength(merged.joint));
            return;
        }

        const [first, ...rest] = data.items;
        const remaining = [...(first.items ?? []), ...rest];
        onReplace(
            [{ type: 'paragraph', data: { text: first.text } }, ...(remaining.length > 0 ? [list(remaining)] : [])],
            {
                index: 0,
                at: 'start',
            },
        );
    }

    function onKey(path: Path, event: KeyboardEvent<HTMLElement>) {
        if (event.key !== 'Tab') return false;

        const change = event.shiftKey ? outdent(data.items, path) : indent(data.items, path);
        if (!change) return false;

        event.preventDefault();
        apply(change, 'end');

        return true;
    }

    function renderItems(items: ListItem[], parent: Path) {
        const Tag = data.ordered ? 'ol' : 'ul';

        return (
            <Tag>
                {items.map((item, index) => {
                    const path = [...parent, index];

                    return (
                        <li key={index}>
                            <RichText
                                value={item.text}
                                onChange={(text) => setData({ ...data, items: setText(data.items, path, text) })}
                                label={`List item, level ${path.length}`}
                                placeholder="List item"
                                editable={(element) => {
                                    if (element) {
                                        elements.current.set(key(path), element);
                                    } else {
                                        elements.current.delete(key(path));
                                    }
                                }}
                                onSplit={(before, after) => split(path, before, after)}
                                onMergeBackward={() => mergeBackward(path)}
                                // Delete at the end of the last item pulls in the next block; inside the list it is
                                // left to the browser.
                                onMergeForward={key(path) === key(lastPath(data.items)) ? onMergeForward : undefined}
                                onKey={(event) => onKey(path, event)}
                            />
                            {item.items && item.items.length > 0 && renderItems(item.items, path)}
                        </li>
                    );
                })}
            </Tag>
        );
    }

    return renderItems(data.items, []);
}

const lastItem = {
    get: (data: List) => itemAt(data.items, lastPath(data.items)).text,
    set: (data: List, text: string) => ({ ...data, items: setText(data.items, lastPath(data.items), text) }),
};

registerBlock({
    type: 'list',
    title: 'List',
    keywords: ['ul', 'ol', 'bullet', 'number'],
    icon: ListIcon,
    create: () => ({ ordered: false, items: [{ text: '' }] }),
    Edit: ListEdit,
    mergeTarget: lastItem,
    variants: [false, true].map((ordered): BlockVariant<List> => ({
        name: ordered ? 'numbered-list' : 'bulleted-list',
        title: ordered ? 'Numbered list' : 'Bulleted list',
        icon: ordered ? ListOrdered : ListIcon,
        fromText: (text) => ({ ordered, items: [{ text }] }),
        fromSame: (data) => ({ ...data, ordered }),
        isActive: (data) => data.ordered === ordered,
    })),
    shortcuts: (
        [
            ['-', false],
            ['*', false],
            ['1.', true],
            ['1)', true],
        ] as const
    ).map(([prefix, ordered]) => ({ prefix, make: (text: string) => ({ ordered, items: [{ text }] }) })),
});

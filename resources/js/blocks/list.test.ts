import { describe, expect, it } from 'vite-plus/test';

import { indent, itemAt, lastPath, mergeIntoPrevious, outdent, splitItem } from '@/blocks/list';
import type { ListItem } from '@/blocks/types';

const items: ListItem[] = [{ text: 'a' }, { text: 'b', items: [{ text: 'b1' }, { text: 'b2' }] }, { text: 'c' }];

describe('list items', () => {
    it('finds items by path, and the last one shown', () => {
        expect(itemAt(items, [1, 1]).text).toBe('b2');
        expect(lastPath(items)).toEqual([2]);
        expect(lastPath(items.slice(0, 2))).toEqual([1, 1]);
    });

    it('splits an item into the next one, or into its first nested one', () => {
        expect(splitItem(items, [0], 'a', 'new')).toEqual({
            items: [{ text: 'a' }, { text: 'new' }, ...items.slice(1)],
            focus: [1],
        });
        expect(splitItem(items, [1], 'b', 'new').items[1]).toEqual({
            text: 'b',
            items: [{ text: 'new' }, { text: 'b1' }, { text: 'b2' }],
        });
    });

    it('nests an item under the one before it, within the depth limit', () => {
        expect(indent(items, [2])).toEqual({
            items: [{ text: 'a' }, { text: 'b', items: [{ text: 'b1' }, { text: 'b2' }, { text: 'c' }] }],
            focus: [1, 2],
        });
        expect(indent(items, [0])).toBeNull();

        let deep: ListItem = { text: 'deepest' };
        for (let level = 0; level < 4; level++) deep = { text: 'level', items: [deep] };
        expect(indent([{ text: 'top' }, deep], [1])).toBeNull();
    });

    it('takes an item out a level, with the items after it nested under it', () => {
        expect(outdent(items, [1, 0])).toEqual({
            items: [{ text: 'a' }, { text: 'b' }, { text: 'b1', items: [{ text: 'b2' }] }, { text: 'c' }],
            focus: [2],
        });
        expect(outdent(items, [0])).toBeNull();
    });

    it('joins an item to the one shown above it', () => {
        expect(mergeIntoPrevious(items, [2])).toEqual({
            items: [{ text: 'a' }, { text: 'b', items: [{ text: 'b1' }, { text: 'b2c' }] }],
            focus: [1, 1],
            joint: 'b2',
        });
        expect(mergeIntoPrevious(items, [0])).toBeNull();
    });
});

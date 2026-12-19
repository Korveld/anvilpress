import { describe, expect, it } from 'vite-plus/test';

import { makeBlock } from '@/blocks/document';
import type { Action } from '@/blocks/document';
import { historyKey, reduceHistory, startHistory } from '@/blocks/history';
import type { History, HistoryAction } from '@/blocks/history';

const block = makeBlock('paragraph', { text: '' });
const typing = (text: string, at: number, joined = false): HistoryAction => ({
    type: 'edit',
    action: { type: 'update', id: block.id, data: { text } } as Action,
    caret: null,
    at,
    joined,
});
const text = (history: History) => (history.blocks[0].type === 'paragraph' ? history.blocks[0].data.text : '');
const run = (...actions: HistoryAction[]) => actions.reduce(reduceHistory, startHistory([block]));

describe('the undo history', () => {
    it('joins typing in one block without a pause into one step', () => {
        const history = run(typing('a', 0), typing('ab', 300), typing('abc', 600), typing('abcd', 2000));

        expect(history.past).toHaveLength(2);
        expect(text(reduceHistory(history, { type: 'undo', caret: null }))).toBe('abc');
        expect(text(run(typing('a', 0), typing('ab', 300), { type: 'undo', caret: null }))).toBe('');
    });

    it('joins the edits of one action', () => {
        const history = run(typing('a', 0), typing('b', 5000, true));

        expect(history.past).toHaveLength(1);
    });

    it('goes back and forth, and forgets what was undone once there is a new edit', () => {
        const undone = run(typing('a', 0), typing('ab', 5000), { type: 'undo', caret: null });
        expect(text(undone)).toBe('a');
        expect(text(reduceHistory(undone, { type: 'redo', caret: null }))).toBe('ab');

        const edited = reduceHistory(undone, typing('ax', 9000));
        expect(edited.future).toHaveLength(0);
        expect(reduceHistory(edited, { type: 'redo', caret: null })).toBe(edited);
    });

    it('reads undo and redo keys', () => {
        const key = (key: string, extra = {}) =>
            historyKey({ key, metaKey: false, ctrlKey: true, shiftKey: false, altKey: false, ...extra });

        expect(key('z')).toBe('undo');
        expect(key('z', { shiftKey: true })).toBe('redo');
        expect(key('y')).toBe('redo');
        expect(key('z', { altKey: true })).toBeNull();
        expect(historyKey({ key: 'z', metaKey: false, ctrlKey: false, shiftKey: false, altKey: false })).toBeNull();
    });
});

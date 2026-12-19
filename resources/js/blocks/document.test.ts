import { describe, expect, it } from 'vite-plus/test';

import { documentText, duplicate, editorBlocks, makeBlock, reduce, toDocument } from '@/blocks/document';
import type { EditorBlock } from '@/blocks/document';

const paragraph = (text: string) => makeBlock('paragraph', { text });
const texts = (blocks: EditorBlock[]) =>
    blocks.map((block) => (block.type === 'paragraph' ? block.data.text : block.type));

describe('the document model', () => {
    const [a, b, c] = [paragraph('a'), paragraph('b'), paragraph('c')];

    it('updates, replaces and inserts blocks', () => {
        expect(texts(reduce([a, b], { type: 'update', id: a.id, data: { text: 'A' } }))).toEqual(['A', 'b']);
        expect(texts(reduce([a, b], { type: 'replace', id: a.id, blocks: [c, a] }))).toEqual(['c', 'a', 'b']);
        expect(texts(reduce([a, b], { type: 'insert', after: a.id, blocks: [c] }))).toEqual(['a', 'c', 'b']);
        expect(texts(reduce([a, b], { type: 'insert', after: null, blocks: [c] }))).toEqual(['a', 'b', 'c']);
        expect(texts(reduce([a, b], { type: 'insert-before', before: a.id, blocks: [c] }))).toEqual(['c', 'a', 'b']);
    });

    it('never leaves a document without a block to type into', () => {
        expect(texts(reduce([a], { type: 'remove', id: a.id }))).toEqual(['']);
    });

    it('moves a block to a slot among the blocks as they are', () => {
        const blocks = [a, b, c];

        expect(texts(reduce(blocks, { type: 'move', id: a.id, index: 3 }))).toEqual(['b', 'c', 'a']);
        expect(texts(reduce(blocks, { type: 'move', id: c.id, index: 0 }))).toEqual(['c', 'a', 'b']);
        expect(texts(reduce(blocks, { type: 'move', id: a.id, index: 2 }))).toEqual(['b', 'a', 'c']);
        expect(reduce(blocks, { type: 'move', id: b.id, index: 1 })).toBe(blocks);
        expect(reduce(blocks, { type: 'move', id: b.id, index: 2 })).toBe(blocks);
    });

    it('edits an empty document as one empty paragraph, and saves that as empty', () => {
        const blocks = editorBlocks({ version: 1, blocks: [] });

        expect(texts(blocks)).toEqual(['']);
        expect(toDocument(blocks)).toEqual({ version: 1, blocks: [] });
        expect(toDocument([a])).toEqual({ version: 1, blocks: [{ type: 'paragraph', data: { text: 'a' } }] });
    });

    it('copies a duplicated block deeply, under an id of its own', () => {
        const list = makeBlock('list', { ordered: false, items: [{ text: 'one', items: [{ text: 'two' }] }] });
        const copy = duplicate(list);

        expect(copy.id).not.toBe(list.id);
        expect(copy.data).toEqual(list.data);
        expect(copy.data).not.toBe(list.data);
    });

    it('reads the words of a document', () => {
        const document = toDocument([
            makeBlock('heading', { level: 2, text: 'Tom &amp; <em>Jerry</em>' }),
            makeBlock('list', { ordered: true, items: [{ text: 'one', items: [{ text: 'two' }] }] }),
            makeBlock('code', { code: 'let x = 1;' }),
            makeBlock('image', { url: '/media/a.png', alt: 'not words' }),
        ]);

        expect(documentText(document)).toBe('Tom & Jerry one two let x = 1;');
    });
});

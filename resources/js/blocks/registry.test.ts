import { describe, expect, it } from 'vite-plus/test';

import '@/blocks/library';
import { insertItems, typingShortcut } from '@/blocks/registry';

describe('the block registry', () => {
    it('offers blocks in the menu, found by their words', () => {
        expect(insertItems().map((item) => item.name)).toEqual(
            expect.arrayContaining([
                'paragraph',
                'heading-2',
                'bulleted-list',
                'code',
                'separator',
                'image',
                'classic',
            ]),
        );
        expect(insertItems('h3')[0].title).toBe('Heading 3');
        expect(insertItems('photo')[0].name).toBe('image');
        expect(insertItems('table')[0].name).toBe('classic');
        expect(insertItems('zzz')).toEqual([]);
        expect(insertItems('numbered')[0].make()).toEqual({
            type: 'list',
            data: { ordered: true, items: [{ text: '' }] },
        });
    });

    it('turns typed shortcuts into blocks', () => {
        expect(typingShortcut('## ', 'Title', '## Title')).toEqual({
            block: { type: 'heading', data: { level: 2, text: 'Title' } },
            paragraphAfter: false,
        });
        expect(typingShortcut('1. ', '', '1. ')?.block).toEqual({
            type: 'list',
            data: { ordered: true, items: [{ text: '' }] },
        });
        expect(typingShortcut('---', '', '---')).toEqual({
            block: { type: 'separator', data: {} },
            paragraphAfter: true,
        });
        expect(typingShortcut('```', '', '```')?.block.type).toBe('code');
        expect(typingShortcut('##', '', '##')).toBeNull();
        expect(typingShortcut('a ', '', 'a ')).toBeNull();
    });
});

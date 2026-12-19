import { beforeEach, describe, expect, it } from 'vite-plus/test';

import { isMarkActive, linkAddress, linkAt, removeLink, setLink, textSelection, toggleMark } from '@/blocks/format';

let field: HTMLElement;

beforeEach(() => {
    document.body.innerHTML = '<p data-rich-text contenteditable="true"></p>';
    field = document.querySelector('p')!;
});

/** Selects characters `start` to `end` of the field's text. */
function select(start: number, end: number) {
    const range = document.createRange();
    const walker = document.createTreeWalker(field, NodeFilter.SHOW_TEXT);
    let offset = 0;

    for (let node = walker.nextNode() as Text | null; node; node = walker.nextNode() as Text | null) {
        if (start >= offset && start <= offset + node.data.length && range.startContainer === document) {
            range.setStart(node, start - offset);
        }
        if (end >= offset && end <= offset + node.data.length) {
            range.setEnd(node, end - offset);
            break;
        }
        offset += node.data.length;
    }
    window.getSelection()!.removeAllRanges();
    window.getSelection()!.addRange(range);

    return textSelection()!;
}

describe('formatting', () => {
    it('adds a mark to the selection', () => {
        field.innerHTML = 'Hello world';
        toggleMark('strong', select(0, 5));

        expect(field.innerHTML).toBe('<strong>Hello</strong> world');
    });

    it('marks all of a partly marked selection, and unmarks it once all of it is', () => {
        field.innerHTML = '<strong>Hello</strong> world';
        expect(isMarkActive('strong', select(0, 11))).toBe(false);

        toggleMark('strong', select(0, 11));
        expect(field.innerHTML).toBe('<strong>Hello world</strong>');
        expect(isMarkActive('strong', select(0, 11))).toBe(true);
    });

    it('takes a mark off part of the text and keeps the formatting inside it', () => {
        field.innerHTML = '<strong>Saved <em>from</em> the editor</strong>';
        toggleMark('strong', select(6, 14));

        expect(field.innerHTML).toBe('<strong>Saved </strong><em>from</em> the<strong> editor</strong>');
    });

    it('links the selection, edits the link and removes it', () => {
        field.innerHTML = 'Read more here';
        setLink(select(10, 14), 'https://example.com');
        expect(field.innerHTML).toBe('Read more <a href="https://example.com">here</a>');

        const inLink = select(11, 11);
        expect(linkAt(inLink)?.getAttribute('href')).toBe('https://example.com');
        setLink(inLink, '/about');
        expect(field.innerHTML).toBe('Read more <a href="/about">here</a>');

        removeLink(select(11, 11));
        expect(field.innerHTML).toBe('Read more here');
    });

    it('accepts the addresses the server keeps', () => {
        expect(linkAddress('example.com/a')).toBe('https://example.com/a');
        expect(linkAddress('name@example.com')).toBe('mailto:name@example.com');
        expect(linkAddress(' /about ')).toBe('/about');
        expect(linkAddress('#section')).toBe('#section');
        expect(linkAddress('http://example.com')).toBe('http://example.com');
        expect(linkAddress('javascript:alert(1)')).toBeNull();
        expect(linkAddress('//evil.example')).toBeNull();
        expect(linkAddress('two words')).toBeNull();
    });
});

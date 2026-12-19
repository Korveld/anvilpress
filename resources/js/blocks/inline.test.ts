import { describe, expect, it } from 'vite-plus/test';

import { inlineToPlain, normalizeInline } from '@/blocks/inline';

describe('text inside a block', () => {
    it('keeps only what a block stores', () => {
        expect(normalizeInline('<b>b</b> <i>i</i> <u>u</u> <span style="color:red">s</span>')).toBe(
            '<strong>b</strong> <em>i</em> u s',
        );
        expect(normalizeInline('<a href="/x" target="_blank" onclick="x()">link</a>')).toBe('<a href="/x">link</a>');
        expect(normalizeInline('a<!-- note --><div>b</div>')).toBe('ab');
    });

    it('drops emptied tags and joins neighbouring ones', () => {
        expect(normalizeInline('<strong></strong>a<em> </em>')).toBe('a<em> </em>');
        expect(normalizeInline('<strong>a</strong><strong>b</strong> <a href="/1">c</a><a href="/2">d</a>')).toBe(
            '<strong>ab</strong> <a href="/1">c</a><a href="/2">d</a>',
        );
    });

    it('treats the browser’s lone line break as empty', () => {
        expect(normalizeInline('<br>')).toBe('');
    });

    it('reads plain text with line breaks', () => {
        expect(inlineToPlain('one<br>two &amp; <em>three</em>')).toBe('one\ntwo & three');
    });
});

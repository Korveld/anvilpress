import { describe, expect, it } from 'vite-plus/test';

import { blocksToInline, clipboardBlocks, htmlToBlocks, looksLikeMarkdown, textToBlocks } from '@/blocks/paste';

describe('pasting', () => {
    it('reads Google Docs: no bold wrapper, styled spans, nested lists', () => {
        const html =
            '<meta charset="utf-8"><b style="font-weight:normal;" id="docs-internal-guid-1"><h1>Title</h1>' +
            '<p><span style="font-weight:700">Bold</span> and <span style="font-style:italic">italic</span> ' +
            '<a href="https://example.com">link</a></p>' +
            '<ul><li><p>one</p></li><li><p>two</p><ul><li><p>nested</p></li></ul></li></ul></b>';

        expect(htmlToBlocks(html)).toEqual([
            { type: 'heading', data: { level: 2, text: 'Title' } },
            {
                type: 'paragraph',
                data: { text: '<strong>Bold</strong> and <em>italic</em> <a href="https://example.com">link</a>' },
            },
            {
                type: 'list',
                data: { ordered: false, items: [{ text: 'one' }, { text: 'two', items: [{ text: 'nested' }] }] },
            },
        ]);
    });

    it('reads Word and tables, and lets nothing unsafe through', () => {
        const html =
            '<style>p{}</style><!--StartFragment--><p class=MsoNormal><b>Word</b> text<o:p></o:p></p>' +
            '<table><tr><td>a</td><td>b | c</td></tr><tr><td>1</td><td>2</td></tr></table>' +
            '<p onclick="x()">x<script>alert(1)</script><img src=x onerror=alert(1)><a href="javascript:alert(1)">js</a></p>' +
            '<figure><img src="https://example.com/a.png" alt="A"><figcaption>Cap</figcaption></figure>' +
            '<pre><code class="language-rust">fn main() {}\n</code></pre><hr>';

        expect(htmlToBlocks(html)).toEqual([
            { type: 'paragraph', data: { text: '<strong>Word</strong> text' } },
            { type: 'classic', data: { markdown: '| a | b \\| c |\n| - | - |\n| 1 | 2 |' } },
            { type: 'paragraph', data: { text: 'xjs' } },
            { type: 'image', data: { url: 'https://example.com/a.png', alt: 'A', caption: 'Cap' } },
            { type: 'code', data: { code: 'fn main() {}', language: 'rust' } },
            { type: 'separator', data: {} },
        ]);
    });

    it('sends Markdown to the server, including what code editors copy', () => {
        expect(looksLikeMarkdown('## Title')).toBe(true);
        expect(looksLikeMarkdown('Some **bold** text')).toBe(true);
        expect(looksLikeMarkdown('Just a sentence.')).toBe(false);

        expect(clipboardBlocks({ html: '', text: '- item' })).toBeNull();
        expect(clipboardBlocks({ html: '<div><span>## Title</span></div>', text: '## Title' })).toBeNull();
        expect(clipboardBlocks({ html: '<p>Rich</p>', text: '## Rich' })).toEqual([
            { type: 'paragraph', data: { text: 'Rich' } },
        ]);
    });

    it('splits plain text into paragraphs at blank lines', () => {
        expect(textToBlocks('one\ntwo <b>\n\n  \n\nthree')).toEqual([
            { type: 'paragraph', data: { text: 'one<br>two &lt;b&gt;' } },
            { type: 'paragraph', data: { text: 'three' } },
        ]);
    });

    it('runs blocks together for a field of one text', () => {
        expect(
            blocksToInline([
                { type: 'heading', data: { level: 2, text: 'A' } },
                { type: 'list', data: { ordered: false, items: [{ text: 'b', items: [{ text: 'c' }] }] } },
                { type: 'separator', data: {} },
            ]),
        ).toBe('A<br>b<br>c');
    });
});

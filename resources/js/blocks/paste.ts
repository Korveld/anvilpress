/**
 * What pasting puts in a document: HTML (from Word, Google Docs or a site) becomes blocks here, by walking its DOM
 * and keeping only what blocks can hold; Markdown goes to the server's converter (`blocks::from_markdown`); plain
 * text becomes paragraphs. The server checks and cleans every block again when the document is saved.
 */

import { linkAddress } from '@/blocks/format';
import { normalizeInline } from '@/blocks/inline';
import type { Block, Inline, ListItem } from '@/blocks/types';

export interface Clipboard {
    html: string;
    text: string;
}

/** The clipboard's blocks, or `null` when it holds Markdown for the server to convert. */
export function clipboardBlocks({ html, text }: Clipboard): Block[] | null {
    if (html && STRUCTURED.test(html)) return htmlToBlocks(html);
    if (looksLikeMarkdown(text)) return null;

    return textToBlocks(text);
}

/** HTML with structure of its own; code editors copy bare `div`s and `span`s, whose plain text is the better source. */
const STRUCTURED = /<(p|h[1-6]|ul|ol|li|blockquote|table|pre|img|strong|b|em|i|a)\b/i;

export function looksLikeMarkdown(text: string) {
    const block = /^(#{1,6} |[-*+] |\d+[.)] |> |```|\|.+\|\s*$|-{3,}\s*$)/;
    const inline = /(\*\*|__)[^*_\n]+\1|\[[^\]\n]+\]\([^)\s]+\)|`[^`\n]+`/;

    return text.split('\n').some((line) => block.test(line)) || inline.test(text);
}

/** Paragraphs at blank lines; a single line break stays a line break. */
export function textToBlocks(text: string): Block[] {
    return text
        .replace(/\r\n?/g, '\n')
        .split(/\n\s*\n/)
        .map((chunk) => chunk.trim())
        .filter(Boolean)
        .map((chunk) => ({ type: 'paragraph', data: { text: escape(chunk).replace(/\n/g, '<br>') } }));
}

/** The text of blocks run together, for a field that holds one text (a list item, a caption). */
export function blocksToInline(blocks: Block[]): Inline {
    const parts = blocks.flatMap((block): string[] => {
        switch (block.type) {
            case 'paragraph':
            case 'heading':
            case 'quote':
                return [block.data.text];
            case 'list':
                return flattenItems(block.data.items);
            case 'code':
                return [escape(block.data.code).replace(/\n/g, '<br>')];
            default:
                return [];
        }
    });

    return parts.filter(Boolean).join('<br>');
}

function flattenItems(items: ListItem[]): string[] {
    return items.flatMap((item) => [item.text, ...flattenItems(item.items ?? [])]);
}

/** Asks the server to convert Markdown, with the converter that moved the old posts over. */
export async function convertMarkdown(url: string, markdown: string): Promise<Block[]> {
    const response = await fetch(url, {
        method: 'POST',
        headers: {
            'Content-Type': 'application/json',
            Accept: 'application/json',
            'X-CSRF-TOKEN': document.querySelector<HTMLMetaElement>('meta[name="csrf-token"]')?.content ?? '',
        },
        body: JSON.stringify({ content: markdown }),
    });
    if (!response.ok) throw new Error(`Converting Markdown failed with ${response.status}`);

    return ((await response.json()) as { blocks: Block[] }).blocks;
}

const SKIP = new Set([
    'style',
    'script',
    'meta',
    'title',
    'link',
    'head',
    'template',
    'noscript',
    'iframe',
    'object',
    'svg',
    'button',
    'input',
    'select',
    'textarea',
]);

const BLOCKS = new Set([
    'p',
    'div',
    'h1',
    'h2',
    'h3',
    'h4',
    'h5',
    'h6',
    'ul',
    'ol',
    'li',
    'blockquote',
    'pre',
    'hr',
    'img',
    'figure',
    'table',
    'section',
    'article',
    'main',
    'header',
    'footer',
    'aside',
    'nav',
    'address',
    'dl',
]);

const BLOCK_SELECTOR = [...BLOCKS].join(',');

export function htmlToBlocks(html: string): Block[] {
    // A parsed document of its own: nothing in it runs or loads.
    const body = new DOMParser().parseFromString(html, 'text/html').body;
    const blocks: Block[] = [];
    walk(body, blocks);

    return blocks;
}

function tagOf(node: Node) {
    return node instanceof Element ? node.tagName.toLowerCase() : '';
}

/** Block elements become blocks; runs of inline content between them become paragraphs. */
function walk(parent: Node, out: Block[]) {
    let run: Node[] = [];
    const flush = () => {
        pushParagraph(run, out);
        run = [];
    };

    for (const node of Array.from(parent.childNodes)) {
        const tag = tagOf(node);
        if (SKIP.has(tag) || node.nodeType === Node.COMMENT_NODE) continue;

        if (BLOCKS.has(tag)) {
            flush();
            block(node as Element, out);
        } else if (node instanceof Element && node.querySelector(BLOCK_SELECTOR)) {
            // An inline wrapper around blocks, such as the `<b>` Google Docs puts around everything.
            flush();
            walk(node, out);
        } else {
            run.push(node);
        }
    }
    flush();
}

function block(element: Element, out: Block[]) {
    const tag = tagOf(element);

    if (/^h[1-6]$/.test(tag)) {
        const text = inlineOf(element.childNodes);
        const level = tag === 'h1' || tag === 'h2' ? 2 : tag === 'h3' ? 3 : 4;
        if (text) out.push({ type: 'heading', data: { level, text } });
    } else if (tag === 'p' || tag === 'li' || tag === 'address') {
        pushParagraph(Array.from(element.childNodes), out);
    } else if (tag === 'ul' || tag === 'ol') {
        const items = listItems(element, 1);
        if (items.length > 0) out.push({ type: 'list', data: { ordered: tag === 'ol', items } });
    } else if (tag === 'blockquote') {
        const paragraphs = element.querySelector(BLOCK_SELECTOR)
            ? Array.from(element.children).map((child) => inlineOf(child.childNodes))
            : [inlineOf(element.childNodes)];
        const text = paragraphs.filter(Boolean).join('<br><br>');
        if (text) out.push({ type: 'quote', data: { text, citation: '' } });
    } else if (tag === 'pre') {
        const language = /language-([\w+#.-]+)/.exec(
            element.querySelector('code')?.className ?? element.className,
        )?.[1];
        out.push({
            type: 'code',
            data: { code: (element.textContent ?? '').replace(/\n$/, ''), language: language ?? '' },
        });
    } else if (tag === 'hr') {
        out.push({ type: 'separator', data: {} });
    } else if (tag === 'img') {
        pushImage(element as HTMLImageElement, '', out);
    } else if (tag === 'figure') {
        const image = element.querySelector('img');
        const caption = element.querySelector('figcaption');
        if (image) pushImage(image, caption ? inlineOf(caption.childNodes) : '', out);
    } else if (tag === 'table') {
        const markdown = tableMarkdown(element);
        if (markdown) out.push({ type: 'classic', data: { markdown } });
    } else {
        walk(element, out);
    }
}

/** A paragraph of the inline content, and image blocks for the images in it. */
function pushParagraph(nodes: Node[], out: Block[]) {
    const text = inlineOf(nodes);
    if (text) out.push({ type: 'paragraph', data: { text } });

    for (const node of nodes) {
        if (!(node instanceof Element)) continue;
        const images = tagOf(node) === 'img' ? [node] : Array.from(node.querySelectorAll('img'));
        for (const image of images) pushImage(image as HTMLImageElement, '', out);
    }
}

/** Images from this site or the web; pasted files (`data:`, `file:`) can't be kept without an upload. */
function pushImage(image: HTMLImageElement, caption: Inline, out: Block[]) {
    const src = image.getAttribute('src') ?? '';
    const url = src.startsWith(location.origin + '/') ? src.slice(location.origin.length) : src;
    const usable = (url.startsWith('/') && !url.startsWith('//')) || /^https?:\/\//i.test(url);

    if (usable) out.push({ type: 'image', data: { url, alt: image.getAttribute('alt') ?? '', caption } });
}

/** Items with their text and nested lists; nested lists take the outer kind, and nesting stops at the limit. */
function listItems(list: Element, depth: number): ListItem[] {
    return Array.from(list.children)
        .filter((child) => tagOf(child) === 'li')
        .map((li) => {
            const parts: string[] = [];
            const nested: ListItem[] = [];
            let run: Node[] = [];
            const flush = () => {
                const text = inlineOf(run);
                if (text) parts.push(text);
                run = [];
            };

            for (const node of Array.from(li.childNodes)) {
                const tag = tagOf(node);
                if (tag === 'ul' || tag === 'ol') {
                    flush();
                    const items = listItems(node as Element, depth + 1);
                    if (depth < 5) {
                        nested.push(...items);
                    } else {
                        parts.push(...flattenItems(items));
                    }
                } else if (BLOCKS.has(tag)) {
                    flush();
                    const text = inlineOf((node as Element).childNodes);
                    if (text) parts.push(text);
                } else {
                    run.push(node);
                }
            }
            flush();

            return nested.length > 0 ? { text: parts.join('<br>'), items: nested } : { text: parts.join('<br>') };
        })
        .filter((item) => item.text || item.items);
}

/** A table's text as a Markdown table, for a classic block. */
function tableMarkdown(table: Element) {
    const rows = Array.from(table.querySelectorAll('tr')).map((row) =>
        Array.from(row.children)
            .filter((cell) => ['td', 'th'].includes(tagOf(cell)))
            .map((cell) => (cell.textContent ?? '').replace(/\s+/g, ' ').trim().replace(/\|/g, '\\|')),
    );
    const width = Math.max(0, ...rows.map((row) => row.length));
    if (rows.length === 0 || width === 0) return '';

    const line = (cells: string[]) =>
        `| ${Array.from({ length: width }, (_, index) => cells[index] ?? '').join(' | ')} |`;

    return [line(rows[0]), line(Array(width).fill('-')), ...rows.slice(1).map(line)].join('\n');
}

/** Inline content as the HTML a block's text allows: bold, italic, code, links and line breaks. */
function inlineOf(nodes: Iterable<Node> | NodeListOf<ChildNode>): Inline {
    const html = Array.from(nodes).map(inline).join('');

    return normalizeInline(html)
        .replace(/^(\s|&nbsp;|<br>)+/, '')
        .replace(/(\s|&nbsp;|<br>)+$/, '');
}

function inline(node: Node): string {
    if (node.nodeType === Node.TEXT_NODE) return escape((node.textContent ?? '').replace(/[\t\n\r ]+/g, ' '));
    if (!(node instanceof Element)) return '';

    const tag = tagOf(node);
    if (SKIP.has(tag) || tag === 'img') return '';
    if (tag === 'br') return '<br>';

    const inner = Array.from(node.childNodes).map(inline).join('');
    const style = node.getAttribute('style') ?? '';
    const normalWeight = /font-weight:\s*(normal|[1-4]00)\b/.test(style);

    switch (tag) {
        case 'strong':
        case 'b':
            return normalWeight ? inner : wrap('strong', inner);
        case 'em':
        case 'i':
            return wrap('em', inner);
        case 'code':
        case 'kbd':
        case 'samp':
            return wrap('code', inner);
        case 'a': {
            const href = linkAddress(node.getAttribute('href') ?? '');
            return href ? `<a href="${escape(href)}">${inner}</a>` : inner;
        }
        default: {
            // Google Docs marks bold and italic with styles on spans.
            let out = inner;
            if (/font-weight:\s*(bold|[6-9]00)\b/.test(style)) out = wrap('strong', out);
            if (/font-style:\s*italic/.test(style)) out = wrap('em', out);
            return out;
        }
    }
}

function wrap(tag: string, inner: string) {
    return inner.trim() === '' ? inner : `<${tag}>${inner}</${tag}>`;
}

function escape(text: string) {
    return text.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
}

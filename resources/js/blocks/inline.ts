import type { Inline } from '@/blocks/types';

/** What the browser puts in for formatting it does itself, and the tags a block's text may keep. */
const renamed: Record<string, string> = { B: 'strong', I: 'em' };
const allowed = new Set(['STRONG', 'EM', 'CODE', 'A', 'BR']);

/**
 * Turns what `contenteditable` produced into the HTML a block stores: `b` and `i` become `strong` and `em`, other
 * tags give way to their text, and only links keep an attribute. The server cleans it again before saving.
 */
export function normalizeInline(html: string): Inline {
    const template = document.createElement('template');
    template.innerHTML = html;
    clean(template.content);

    const result = template.innerHTML;

    return result === '<br>' ? '' : result;
}

function clean(parent: ParentNode) {
    // Copies, since the loop removes and replaces the nodes and attributes it walks over.
    for (const node of Array.from(parent.childNodes)) {
        if (node.nodeType === Node.COMMENT_NODE) {
            node.remove();
            continue;
        }
        if (!(node instanceof Element)) continue;

        clean(node);

        const name = renamed[node.tagName] ?? node.tagName.toLowerCase();
        if (!allowed.has(name.toUpperCase())) {
            node.replaceWith(...node.childNodes);
            continue;
        }

        const element = name === node.tagName.toLowerCase() ? node : rename(node, name);
        for (const attribute of Array.from(element.attributes)) {
            if (!(element.tagName === 'A' && attribute.name === 'href')) element.removeAttribute(attribute.name);
        }
        if (element.tagName !== 'BR' && element.textContent === '' && !element.querySelector('br')) element.remove();
    }
    mergeNeighbours(parent);
}

/** `<strong>a</strong><strong>b</strong>`, as formatting a word at a time leaves it, becomes `<strong>ab</strong>`. */
function mergeNeighbours(parent: ParentNode) {
    for (const node of Array.from(parent.childNodes)) {
        const next = node.nextSibling;
        if (
            node instanceof Element &&
            next instanceof Element &&
            node.tagName === next.tagName &&
            node.tagName !== 'BR' &&
            node.getAttribute('href') === next.getAttribute('href')
        ) {
            next.prepend(...node.childNodes);
            node.remove();
        }
    }
}

function rename(element: Element, name: string) {
    const renamedElement = document.createElement(name);
    renamedElement.append(...element.childNodes);
    for (const attribute of element.attributes) renamedElement.setAttribute(attribute.name, attribute.value);
    element.replaceWith(renamedElement);

    return renamedElement;
}

/** The text of inline HTML, with line breaks as newlines, for blocks of plain text such as code. */
export function inlineToPlain(html: Inline): string {
    const template = document.createElement('template');
    template.innerHTML = html.replace(/<br\s*\/?>/g, '\n');

    return template.content.textContent ?? '';
}

/**
 * Formatting inside a block's text, done on the DOM of its `contenteditable` (marked `data-rich-text`). After each
 * change the field gets an `input` event, so `RichText` reads and normalizes the result as if it were typed.
 */

export type Mark = 'strong' | 'em' | 'code';

export interface TextSelection {
    range: Range;
    root: HTMLElement;
}

/** The selection, if it lies in one rich text field (inside `container`, when given). */
export function textSelection(container?: HTMLElement | null): TextSelection | null {
    const selection = window.getSelection();
    if (!selection || selection.rangeCount === 0) return null;

    const range = selection.getRangeAt(0);
    const node = range.commonAncestorContainer;
    const element = node instanceof Element ? node : node.parentElement;
    const root = element?.closest<HTMLElement>('[data-rich-text]');
    if (!root || (container && !container.contains(root))) return null;

    return { range, root };
}

function closestIn(node: Node, tag: string, root: HTMLElement): HTMLElement | null {
    for (
        let current = node instanceof HTMLElement ? node : node.parentElement;
        current;
        current = current.parentElement
    ) {
        if (current === root) return null;
        if (current.tagName.toLowerCase() === tag) return current;
    }

    return null;
}

/** The text nodes the range actually covers, leaving out ones it only touches at an edge. */
function coveredText(range: Range, root: HTMLElement): Text[] {
    const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
    const nodes: Text[] = [];

    for (let node = walker.nextNode() as Text | null; node; node = walker.nextNode() as Text | null) {
        if (!node.data || !range.intersectsNode(node)) continue;
        if (node === range.startContainer && range.startOffset === node.data.length) continue;
        if (node === range.endContainer && range.endOffset === 0) continue;
        nodes.push(node);
    }

    return nodes;
}

/** Whether every character selected already has the mark. */
export function isMarkActive(mark: Mark, { range, root }: TextSelection) {
    const nodes = coveredText(range, root);

    return nodes.length > 0 && nodes.every((node) => closestIn(node, mark, root));
}

export function toggleMark(mark: Mark, selection: TextSelection) {
    if (selection.range.collapsed) return;

    if (isMarkActive(mark, selection)) {
        removeMark(mark, selection);
    } else {
        addMark(mark, selection);
    }
    changed(selection.root);
}

function unwrapAll(parent: ParentNode, tag: string) {
    for (const element of Array.from(parent.querySelectorAll(tag))) element.replaceWith(...element.childNodes);
}

function selectNodes(first: Node, last: Node) {
    const range = document.createRange();
    range.setStartBefore(first);
    range.setEndAfter(last);
    window.getSelection()?.removeAllRanges();
    window.getSelection()?.addRange(range);
}

function addMark(tag: string, { range }: TextSelection) {
    const fragment = range.extractContents();
    unwrapAll(fragment, tag);

    const wrapper = document.createElement(tag);
    wrapper.append(fragment);
    range.insertNode(wrapper);
    selectNodes(wrapper, wrapper);
}

/**
 * Takes the selection out of every enclosing `tag`: the outermost one is split around it, and the other formatting
 * that held the selection inside that tag (an `em` within the `strong`) is copied back around it.
 */
function removeMark(tag: string, { range, root }: TextSelection) {
    // The elements holding the whole selection, innermost first.
    const holders: HTMLElement[] = [];
    const common = range.commonAncestorContainer;
    for (
        let node = common instanceof HTMLElement ? common : common.parentElement;
        node && node !== root;
        node = node.parentElement
    ) {
        holders.push(node);
    }

    const fragment = range.extractContents();
    unwrapAll(fragment, tag);
    const marker = document.createTextNode('');
    range.insertNode(marker);

    const outer = [...holders].reverse().find((element) => element.tagName.toLowerCase() === tag);
    let content: Node = fragment;
    const inserted = Array.from(fragment.childNodes);

    if (outer) {
        const tail = document.createRange();
        tail.setStartAfter(marker);
        tail.setEnd(outer, outer.childNodes.length);
        const after = outer.cloneNode(false) as HTMLElement;
        after.append(tail.extractContents());
        outer.after(marker, after);
        dropIfEmpty(after);
        dropIfEmpty(outer);

        for (const holder of holders.slice(0, holders.indexOf(outer))) {
            if (holder.tagName.toLowerCase() === tag) continue;
            const copy = holder.cloneNode(false) as HTMLElement;
            copy.append(content);
            content = copy;
        }
    }

    const nodes = content === fragment ? inserted : [content];
    marker.replaceWith(content);
    if (nodes.length > 0) selectNodes(nodes[0], nodes[nodes.length - 1]);
}

function dropIfEmpty(element: HTMLElement) {
    if (element.textContent === '' && !element.querySelector('br, img')) element.remove();
}

/** The link the selection starts or ends in, or the one holding all the text it selects (a whole link selected). */
export function linkAt({ range, root }: TextSelection): HTMLAnchorElement | null {
    const edge = closestIn(range.startContainer, 'a', root) ?? closestIn(range.endContainer, 'a', root);
    if (edge) return edge as HTMLAnchorElement;

    const links = new Set(coveredText(range, root).map((node) => closestIn(node, 'a', root)));

    return links.size === 1 ? ([...links][0] as HTMLAnchorElement | null) : null;
}

/**
 * Changes the link the selection is in, or links the selected text, or inserts a link where the caret is: its text
 * is `text` (a file's name), or the address.
 */
export function setLink(selection: TextSelection, href: string, text?: string) {
    const { range, root } = selection;
    const existing = linkAt(selection);

    if (existing) {
        existing.setAttribute('href', href);
    } else {
        const link = document.createElement('a');
        link.setAttribute('href', href);

        if (range.collapsed) {
            link.textContent = text ?? href.replace(/^mailto:/, '');
        } else {
            const fragment = range.extractContents();
            unwrapAll(fragment, 'a');
            link.append(fragment);
        }
        range.insertNode(link);
        selectNodes(link, link);
    }
    changed(root);
}

export function removeLink(selection: TextSelection) {
    const link = linkAt(selection);
    if (!link) return;

    const nodes = Array.from(link.childNodes);
    link.replaceWith(...nodes);
    if (nodes.length > 0) selectNodes(nodes[0], nodes[nodes.length - 1]);
    changed(selection.root);
}

/** Puts formatted text in place of the selection, with the caret after it, as typing it would. */
export function insertInline(selection: TextSelection, html: string) {
    const { range, root } = selection;
    const template = document.createElement('template');
    template.innerHTML = html;
    const nodes = Array.from(template.content.childNodes);

    range.deleteContents();
    range.insertNode(template.content);

    const last = nodes[nodes.length - 1];
    if (last) {
        const caret = document.createRange();
        caret.setStartAfter(last);
        caret.collapse(true);
        window.getSelection()?.removeAllRanges();
        window.getSelection()?.addRange(caret);
    }
    changed(root);
}

/** Clears the formatting elements an operation emptied, then lets the field read its new text. */
function changed(root: HTMLElement) {
    for (const element of Array.from(root.querySelectorAll('strong, em, code, a'))) {
        if (element instanceof HTMLElement) dropIfEmpty(element);
    }
    root.dispatchEvent(new Event('input', { bubbles: true }));
}

/**
 * What a typed address becomes, or `null` when the server would drop it: web and mail addresses, and paths on this
 * site. `example.com` gets `https://`, and `name@example.com` gets `mailto:`.
 */
export function linkAddress(input: string): string | null {
    const value = input.trim();
    if (value === '' || /\s/.test(value)) return null;

    if (/^(https?:\/\/|mailto:)/i.test(value)) return value;
    if (value.startsWith('//')) return null;
    if (/^[/#?]/.test(value)) return value;
    if (/^[^@/]+@[^@/]+\.[^@/]+$/.test(value)) return `mailto:${value}`;
    if (/^[a-z][a-z0-9+.-]*:/i.test(value)) return null;
    if (/^[^/.]+(\.[^/.]+)+(\/.*)?$/.test(value)) return `https://${value}`;

    return null;
}

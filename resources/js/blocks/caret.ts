/** Where the caret goes in a block: its start, its end, or after this many characters of its text. */
export type CaretTarget = 'start' | 'end' | number;

/** The selection, if it is inside `element`. */
function rangeIn(element: HTMLElement): Range | null {
    const selection = window.getSelection();
    if (!selection || selection.rangeCount === 0) return null;

    const range = selection.getRangeAt(0);

    return element.contains(range.startContainer) && element.contains(range.endContainer) ? range : null;
}

function html(fragment: DocumentFragment) {
    const container = document.createElement('div');
    container.append(fragment);

    return container.innerHTML;
}

/** Whether the caret sits before every character and line break of `element`, with nothing selected. */
export function isCaretAtStart(element: HTMLElement) {
    const range = rangeIn(element);
    if (!range?.collapsed) return false;

    const before = document.createRange();
    before.selectNodeContents(element);
    before.setEnd(range.startContainer, range.startOffset);
    const fragment = before.cloneContents();

    return fragment.textContent === '' && !fragment.querySelector('br, img');
}

/** The HTML before and after the selection; selected content is dropped, as typing over it would. */
export function splitAtCaret(element: HTMLElement): [string, string] {
    const range = rangeIn(element);
    if (!range) return [element.innerHTML, ''];

    const before = document.createRange();
    before.selectNodeContents(element);
    before.setEnd(range.startContainer, range.startOffset);

    const after = document.createRange();
    after.selectNodeContents(element);
    after.setStart(range.endContainer, range.endOffset);

    return [html(before.cloneContents()), html(after.cloneContents())];
}

/** The number of characters `html` shows, to put the caret where two merged texts meet. */
export function textLength(html: string) {
    const container = document.createElement('div');
    container.innerHTML = html;

    return container.textContent?.length ?? 0;
}

/** Focuses `element` and puts the caret at its start, its end or after `at` characters. */
export function placeCaret(element: HTMLElement, at: CaretTarget) {
    element.focus({ preventScroll: false });

    const selection = window.getSelection();
    if (!selection) return;

    const range = document.createRange();
    range.selectNodeContents(element);
    range.collapse(at !== 'end');

    if (typeof at === 'number') {
        const walker = document.createTreeWalker(element, NodeFilter.SHOW_TEXT);
        let remaining = at;

        for (let node = walker.nextNode(); node; node = walker.nextNode()) {
            const length = node.textContent?.length ?? 0;
            if (remaining <= length) {
                range.setStart(node, remaining);
                range.collapse(true);
                break;
            }
            remaining -= length;
            range.setStartAfter(node);
            range.collapse(true);
        }
    }

    selection.removeAllRanges();
    selection.addRange(range);
}

/** Whether the caret sits after every character and line break of `element`, with nothing selected. */
export function isCaretAtEnd(element: HTMLElement) {
    const range = rangeIn(element);
    if (!range?.collapsed) return false;

    const after = document.createRange();
    after.selectNodeContents(element);
    after.setStart(range.endContainer, range.endOffset);
    const fragment = after.cloneContents();

    return fragment.textContent === '' && !fragment.querySelector('br, img');
}

/**
 * Whether the caret is on the first and on the last line of `element`, so ArrowUp or ArrowDown would leave it. An
 * empty field, or a caret the browser gives no position, counts as both.
 */
export function caretLines(element: HTMLElement): { first: boolean; last: boolean } {
    const range = rangeIn(element);
    if (!range) return { first: false, last: false };

    const caret = range.getClientRects()[0] ?? range.getBoundingClientRect();
    if (!caret || caret.height === 0) return { first: true, last: true };

    const box = element.getBoundingClientRect();
    const line = parseFloat(getComputedStyle(element).lineHeight) || caret.height;

    return { first: caret.top - box.top < line * 0.75, last: box.bottom - caret.bottom < line * 0.75 };
}

/** Moves focus into any block's element: a caret for text, the selection's end for a field, focus otherwise. */
export function focusElement(element: HTMLElement, at: CaretTarget) {
    if (element.isContentEditable) {
        placeCaret(element, at);
    } else if (element instanceof HTMLTextAreaElement || element instanceof HTMLInputElement) {
        element.focus();
        const position = at === 'start' ? 0 : at === 'end' ? element.value.length : at;
        element.setSelectionRange(position, position);
    } else {
        element.focus();
    }
}

/** The fields the caret moves through, in document order: block texts, plain text fields and block frames. */
export const NAVIGABLE = '[data-rich-text], textarea, [data-block-frame]';

/** Where the caret is in the editor: the block, which of its fields, and how many characters into that field. */
export interface Caret {
    blockId: string;
    field: number;
    offset: number;
}

export function captureCaret(container: HTMLElement | null): Caret | null {
    const active = document.activeElement;
    if (!container || !(active instanceof HTMLElement) || !container.contains(active)) return null;

    const block = active.closest<HTMLElement>('[data-block]');
    const blockId = block?.getAttribute('data-block');
    if (!block || !blockId) return null;

    const field = Array.from(block.querySelectorAll(NAVIGABLE)).indexOf(active);
    let offset = 0;

    if (active instanceof HTMLTextAreaElement || active instanceof HTMLInputElement) {
        offset = active.selectionStart ?? 0;
    } else if (active.isContentEditable) {
        const range = rangeIn(active);
        if (range) {
            const before = document.createRange();
            before.selectNodeContents(active);
            before.setEnd(range.startContainer, range.startOffset);
            offset = before.toString().length;
        }
    }

    return { blockId, field: Math.max(field, 0), offset };
}

/** Puts the caret back where `captureCaret` found it, as near as the block's fields now allow. */
export function restoreCaret(container: HTMLElement | null, caret: Caret) {
    const block = container?.querySelector(`[data-block="${caret.blockId}"]`);
    const fields = Array.from(block?.querySelectorAll<HTMLElement>(NAVIGABLE) ?? []);
    const field = fields[Math.min(caret.field, fields.length - 1)];

    if (field) focusElement(field, caret.offset);
}

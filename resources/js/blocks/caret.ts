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

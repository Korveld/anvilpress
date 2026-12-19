import { useCallback, useContext, useLayoutEffect, useRef } from 'react';
import type { AriaAttributes, ClipboardEvent, FormEvent, KeyboardEvent } from 'react';

import { isCaretAtEnd, isCaretAtStart, splitAtCaret } from '@/blocks/caret';
import { insertInline, textSelection, toggleMark } from '@/blocks/format';
import type { Mark } from '@/blocks/format';
import { FormatContext } from '@/blocks/FormatToolbar';
import { normalizeInline } from '@/blocks/inline';
import { blocksToInline, clipboardBlocks, textToBlocks } from '@/blocks/paste';
import type { Clipboard } from '@/blocks/paste';
import type { Inline } from '@/blocks/types';

export interface RichTextProps {
    value: Inline;
    onChange: (value: Inline) => void;
    as?: 'p' | 'h2' | 'h3' | 'h4';
    /** What a screen reader announces for the field, such as "Paragraph". */
    label: string;
    placeholder?: string;
    className?: string;
    /** Registers the editable element, so the editor can move the caret into it. */
    editable?: (element: HTMLElement | null) => void;
    /** Enter: the text before and after the caret. */
    onSplit?: (before: Inline, after: Inline) => void;
    /** Backspace with the caret at the very start. */
    onMergeBackward?: () => void;
    /** Delete with the caret at the very end. */
    onMergeForward?: () => void;
    /** After typed input (`inputType` as the browser reports it), such as a paragraph checking for `## `. */
    onTyped?: (element: HTMLElement, inputType: string) => void;
    /** Pasting into a block's main text, which may bring whole blocks; without it, the field takes the text only. */
    onPasteContent?: (clipboard: Clipboard, element: HTMLElement) => void;
    /** More ARIA for the field, such as the block menu it controls. */
    aria?: AriaAttributes;
    /** Sees each key first; returning `true` means the block handled it, such as Tab in a list. */
    onKey?: (event: KeyboardEvent<HTMLElement>, element: HTMLElement) => boolean;
}

const shortcuts: Record<string, Mark> = { b: 'strong', i: 'em', e: 'code' };

/**
 * One block's formatted text, edited in place with `contenteditable`. React doesn't render its content: the element
 * keeps what the browser typed, and only a new value from outside (a merge, an undo) replaces it.
 */
export function RichText({
    value,
    onChange,
    as: Tag = 'p',
    label,
    placeholder,
    className = '',
    editable,
    onSplit,
    onMergeBackward,
    onMergeForward,
    onTyped,
    onKey,
    onPasteContent,
    aria,
}: RichTextProps) {
    const element = useRef<HTMLElement | null>(null);
    const shown = useRef(value);
    const formatToolbar = useContext(FormatContext);
    const editableRef = useRef(editable);
    editableRef.current = editable;

    // Stable, so React attaches it only to a new element (a heading's level changes its tag), never on re-render.
    const attach = useCallback((node: HTMLElement | null) => {
        element.current = node;
        if (node) node.innerHTML = shown.current;
        editableRef.current?.(node);
    }, []);

    useLayoutEffect(() => {
        if (element.current && value !== shown.current) {
            element.current.innerHTML = value;
            shown.current = value;
        }
    }, [value]);

    function onInput(event: FormEvent<HTMLElement>) {
        const node = element.current;
        if (!node) return;

        const html = normalizeInline(node.innerHTML);
        if (html === '' && node.innerHTML !== '') node.innerHTML = '';

        shown.current = html;
        onChange(html);

        const inputType = (event.nativeEvent as InputEvent).inputType;
        if (inputType) onTyped?.(node, inputType);
    }

    function onKeyDown(event: KeyboardEvent<HTMLElement>) {
        const node = element.current;
        if (!node || event.nativeEvent.isComposing) return;
        if (onKey?.(event, node)) return;

        if (event.altKey && event.key === 'F10') {
            event.preventDefault();
            formatToolbar?.current?.focusToolbar();
            return;
        }

        if (event.metaKey || event.ctrlKey) {
            const key = event.key.toLowerCase();
            const mark = shortcuts[key];
            if (mark) {
                event.preventDefault();
                const selection = textSelection(node);
                if (selection) toggleMark(mark, selection);
                return;
            }
            if (key === 'k') {
                event.preventDefault();
                formatToolbar?.current?.editLink();
                return;
            }
            // Underline has no place in a block's text; the browser would add a `u` the server drops.
            if (key === 'u') {
                event.preventDefault();
                return;
            }
        }

        if (event.key === 'Enter' && event.shiftKey) {
            event.preventDefault();
            document.execCommand('insertLineBreak');
        } else if (event.key === 'Enter' && onSplit) {
            event.preventDefault();
            const [before, after] = splitAtCaret(node);
            onSplit(normalizeInline(before), normalizeInline(after));
        } else if (event.key === 'Backspace' && onMergeBackward && isCaretAtStart(node)) {
            event.preventDefault();
            onMergeBackward();
        } else if (event.key === 'Delete' && onMergeForward && isCaretAtEnd(node)) {
            event.preventDefault();
            onMergeForward();
        }
    }

    /** Foreign markup never reaches the field: the clipboard is turned into blocks first (`paste.ts`). */
    function onPaste(event: ClipboardEvent<HTMLElement>) {
        event.preventDefault();
        const node = element.current;
        if (!node) return;

        const clipboard = {
            html: event.clipboardData.getData('text/html'),
            text: event.clipboardData.getData('text/plain'),
        };
        if (onPasteContent) {
            onPasteContent(clipboard, node);
            return;
        }

        const selection = textSelection(node);
        const blocks = clipboardBlocks(clipboard) ?? textToBlocks(clipboard.text);
        if (selection) insertInline(selection, blocksToInline(blocks));
    }

    return (
        <Tag
            ref={attach}
            contentEditable
            role="textbox"
            aria-multiline="true"
            aria-label={label}
            {...aria}
            data-placeholder={placeholder}
            aria-placeholder={placeholder}
            data-rich-text=""
            onInput={onInput}
            onKeyDown={onKeyDown}
            onPaste={onPaste}
            className={`min-h-[1lh] whitespace-pre-wrap break-words outline-none empty:before:pointer-events-none empty:before:text-fg-muted empty:before:content-[attr(data-placeholder)] ${className}`}
        />
    );
}

import type { KeyboardEvent, ReactNode } from 'react';

import type { BlockEditProps } from '@/blocks/registry';

/**
 * A block that isn't text, such as an image or a separator: it takes focus as a whole, Enter adds a paragraph after
 * it, and Backspace or Delete removes it. Keys pressed in fields inside it (a caption, alt text) stay theirs.
 */
export function BlockFrame({
    label,
    editable,
    onExit,
    onRemove,
    children,
}: Pick<BlockEditProps<unknown>, 'editable' | 'onExit' | 'onRemove'> & { label: string; children: ReactNode }) {
    function onKeyDown(event: KeyboardEvent<HTMLDivElement>) {
        if (event.target !== event.currentTarget) return;

        if (event.key === 'Enter') {
            event.preventDefault();
            onExit();
        } else if (event.key === 'Backspace' || event.key === 'Delete') {
            event.preventDefault();
            onRemove(event.key === 'Backspace' ? 'backward' : 'forward');
        }
    }

    return (
        <div
            ref={editable}
            tabIndex={0}
            role="group"
            data-block-frame=""
            aria-label={label}
            onKeyDown={onKeyDown}
            className="rounded-md outline-offset-4 focus-visible:outline-2 focus-visible:outline-accent"
        >
            {children}
        </div>
    );
}

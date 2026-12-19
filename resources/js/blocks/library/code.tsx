import { Code as CodeIcon, FileCode } from 'lucide-react';
import type { KeyboardEvent } from 'react';

import { inlineToPlain } from '@/blocks/inline';
import { registerBlock } from '@/blocks/registry';
import type { BlockEditProps } from '@/blocks/registry';
import type { Classic, Code } from '@/blocks/types';

const fieldClasses =
    'field-sizing-content block w-full resize-none rounded-lg border border-line bg-canvas p-4 font-mono text-sm leading-relaxed text-fg placeholder:text-fg-muted focus:border-accent focus:outline-none';

/** Backspace in an empty field removes the block, as it would an empty paragraph. */
function removeWhenEmpty(event: KeyboardEvent<HTMLTextAreaElement>, onMergeBackward: () => void) {
    const field = event.currentTarget;
    if (event.key === 'Backspace' && field.value === '' && field.selectionStart === 0) {
        event.preventDefault();
        onMergeBackward();
    }
}

/** Plain text in a monospace field; Enter at the end of two empty lines leaves the block, as in Gutenberg. */
function CodeEdit({ data, setData, editable, onMergeBackward, onExit }: BlockEditProps<Code>) {
    function onKeyDown(event: KeyboardEvent<HTMLTextAreaElement>) {
        const field = event.currentTarget;
        const atEnd = field.selectionStart === field.value.length && field.selectionEnd === field.value.length;

        if (event.key === 'Enter' && !event.shiftKey && atEnd && field.value.endsWith('\n\n')) {
            event.preventDefault();
            setData({ ...data, code: field.value.replace(/\n\n$/, '') });
            onExit();
            return;
        }
        removeWhenEmpty(event, onMergeBackward);
    }

    return (
        <div className="space-y-2">
            <textarea
                ref={editable}
                value={data.code}
                onChange={(event) => setData({ ...data, code: event.target.value })}
                onKeyDown={onKeyDown}
                aria-label="Code"
                placeholder="Write code…"
                spellCheck={false}
                rows={3}
                className={fieldClasses}
            />
            <input
                value={data.language ?? ''}
                onChange={(event) =>
                    setData({ ...data, language: event.target.value.replace(/[^A-Za-z0-9+#._-]/g, '').slice(0, 32) })
                }
                aria-label="Language"
                placeholder="Language, such as rust or js (optional)"
                className="w-64 max-w-full rounded-md border border-line bg-transparent px-2 py-1 font-mono text-xs text-fg-secondary placeholder:text-fg-muted focus:border-accent focus:outline-none"
            />
        </div>
    );
}

/** Markdown kept from posts written before blocks (tables, raw HTML); it renders as before. */
function ClassicEdit({ data, setData, editable, onMergeBackward }: BlockEditProps<Classic>) {
    return (
        <div>
            <p className="mb-1 text-xs font-medium text-fg-muted">Classic block · Markdown, rendered as before</p>
            <textarea
                ref={editable}
                value={data.markdown}
                onChange={(event) => setData({ markdown: event.target.value })}
                onKeyDown={(event) => removeWhenEmpty(event, onMergeBackward)}
                aria-label="Classic block, Markdown"
                spellCheck={false}
                rows={3}
                className={fieldClasses}
            />
        </div>
    );
}

registerBlock({
    type: 'code',
    title: 'Code',
    keywords: ['pre', 'snippet'],
    icon: CodeIcon,
    create: () => ({ code: '', language: '' }),
    Edit: CodeEdit,
    variants: [
        {
            name: 'code',
            title: 'Code',
            icon: CodeIcon,
            fromText: (text) => ({ code: inlineToPlain(text), language: '' }),
            isActive: () => true,
        },
    ],
    shortcuts: [{ whole: /^```$/, make: () => ({ code: '', language: '' }) }],
});

registerBlock({
    type: 'classic',
    title: 'Markdown (classic)',
    keywords: ['markdown', 'table', 'html', 'classic'],
    icon: FileCode,
    create: () => ({ markdown: '' }),
    Edit: ClassicEdit,
});

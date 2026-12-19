import { Heading2, Heading3, Heading4, Pilcrow, Quote as QuoteIcon } from 'lucide-react';
import { useRef } from 'react';

import { placeCaret, splitAtCaret } from '@/blocks/caret';
import { inlineToPlain, normalizeInline } from '@/blocks/inline';
import { registerBlock, typingShortcut } from '@/blocks/registry';
import type { BlockEditProps, BlockVariant } from '@/blocks/registry';
import { RichText } from '@/blocks/RichText';
import type { Heading, Paragraph, Quote } from '@/blocks/types';

/** A paragraph also turns into another block when a shortcut is typed into it, such as `## ` or `---`. */
function ParagraphEdit({
    data,
    setData,
    editable,
    onSplit,
    onMergeBackward,
    onMergeForward,
    onReplace,
}: BlockEditProps<Paragraph>) {
    function typed(element: HTMLElement, inputType: string) {
        if (inputType !== 'insertText') return;

        // contenteditable types a space at the end of text as a no-break space.
        const plain = (html: string) => inlineToPlain(html).replace(/\u00a0/g, ' ');
        const [before, after] = splitAtCaret(element);
        const found = typingShortcut(plain(before), normalizeInline(after), plain(element.innerHTML));
        if (!found) return;

        onReplace(found.paragraphAfter ? [found.block, { type: 'paragraph', data: { text: '' } }] : [found.block], {
            index: found.paragraphAfter ? 1 : 0,
            at: 'start',
        });
    }

    return (
        <RichText
            value={data.text}
            onChange={(text) => setData({ text })}
            label="Paragraph"
            placeholder="Start writing…"
            editable={editable}
            onSplit={onSplit}
            onMergeBackward={onMergeBackward}
            onMergeForward={onMergeForward}
            onTyped={typed}
        />
    );
}

function HeadingEdit({ data, setData, editable, onSplit, onMergeBackward, onMergeForward }: BlockEditProps<Heading>) {
    return (
        <RichText
            as={`h${data.level}`}
            value={data.text}
            onChange={(text) => setData({ ...data, text })}
            label={`Heading ${data.level}`}
            placeholder="Heading"
            editable={editable}
            onSplit={onSplit}
            onMergeBackward={onMergeBackward}
            onMergeForward={onMergeForward}
        />
    );
}

/** Enter in the quote leaves it for a paragraph with the text after the caret; Shift+Enter breaks the line. */
function QuoteEdit({ data, setData, editable, onSplit, onMergeBackward, onExit }: BlockEditProps<Quote>) {
    const text = useRef<HTMLElement | null>(null);

    return (
        <blockquote>
            <RichText
                value={data.text}
                onChange={(value) => setData({ ...data, text: value })}
                label="Quote"
                placeholder="Quote"
                editable={(element) => {
                    text.current = element;
                    editable(element);
                }}
                onSplit={onSplit}
                onMergeBackward={onMergeBackward}
            />
            <RichText
                value={data.citation ?? ''}
                onChange={(citation) => setData({ ...data, citation })}
                label="Citation"
                placeholder="Add a citation (optional)"
                className="mt-2 text-sm text-fg-muted"
                onSplit={() => onExit()}
                onMergeBackward={() => text.current && placeCaret(text.current, 'end')}
            />
        </blockquote>
    );
}

const headingIcons = { 2: Heading2, 3: Heading3, 4: Heading4 } as const;

registerBlock({
    type: 'paragraph',
    title: 'Paragraph',
    icon: Pilcrow,
    create: () => ({ text: '' }),
    Edit: ParagraphEdit,
    text: { get: (data) => data.text, set: (_, text) => ({ text }) },
    variants: [
        { name: 'paragraph', title: 'Paragraph', icon: Pilcrow, fromText: (text) => ({ text }), isActive: () => true },
    ],
});

registerBlock({
    type: 'heading',
    title: 'Heading',
    icon: Heading2,
    create: () => ({ level: 2, text: '' }),
    Edit: HeadingEdit,
    text: { get: (data) => data.text, set: (data, text) => ({ ...data, text }) },
    variants: ([2, 3, 4] as const).map((level): BlockVariant<Heading> => ({
        name: `heading-${level}`,
        title: `Heading ${level}`,
        icon: headingIcons[level],
        fromText: (text) => ({ level, text }),
        isActive: (data) => data.level === level,
    })),
    // `#` is the post's title, so it starts a level 2 heading too.
    shortcuts: (
        [
            ['#', 2],
            ['##', 2],
            ['###', 3],
            ['####', 4],
        ] as const
    ).map(([prefix, level]) => ({ prefix, make: (text: string) => ({ level, text }) })),
});

registerBlock({
    type: 'quote',
    title: 'Quote',
    icon: QuoteIcon,
    create: () => ({ text: '', citation: '' }),
    Edit: QuoteEdit,
    text: { get: (data) => data.text, set: (data, text) => ({ ...data, text }) },
    variants: [
        {
            name: 'quote',
            title: 'Quote',
            icon: QuoteIcon,
            fromText: (text) => ({ text, citation: '' }),
            isActive: () => true,
        },
    ],
    shortcuts: [{ prefix: '>', make: (text) => ({ text, citation: '' }) }],
});

import { Heading2, Heading3, Heading4, Pilcrow, Quote as QuoteIcon } from 'lucide-react';
import { useRef } from 'react';

import { placeCaret } from '@/blocks/caret';
import { registerBlock } from '@/blocks/registry';
import type { BlockEditProps, BlockVariant } from '@/blocks/registry';
import { RichText } from '@/blocks/RichText';
import type { Heading, Paragraph, Quote } from '@/blocks/types';

function ParagraphEdit({ data, setData, editable, onSplit, onMergeBackward }: BlockEditProps<Paragraph>) {
    return (
        <RichText
            value={data.text}
            onChange={(text) => setData({ text })}
            label="Paragraph"
            placeholder="Start writing…"
            editable={editable}
            onSplit={onSplit}
            onMergeBackward={onMergeBackward}
        />
    );
}

function HeadingEdit({ data, setData, editable, onSplit, onMergeBackward }: BlockEditProps<Heading>) {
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
});

import { Code, FileCode, Heading2, Heading3, Heading4, Image, List, Minus, Pilcrow, Quote } from 'lucide-react';

import { registerBlock } from '@/blocks/registry';
import type { BlockEditProps, BlockVariant } from '@/blocks/registry';
import { RichText } from '@/blocks/RichText';
import type { Heading, Paragraph } from '@/blocks/types';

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

// Shown read-only until their editors arrive; the editor keeps their data as it is.
registerBlock({ type: 'list', title: 'List', icon: List, create: () => ({ ordered: false, items: [{ text: '' }] }) });
registerBlock({ type: 'quote', title: 'Quote', icon: Quote, create: () => ({ text: '', citation: '' }) });
registerBlock({ type: 'code', title: 'Code', icon: Code, create: () => ({ code: '', language: '' }) });
registerBlock({ type: 'separator', title: 'Separator', icon: Minus, create: () => ({}) });
registerBlock({ type: 'image', title: 'Image', icon: Image, create: () => ({ url: '', alt: '', caption: '' }) });
registerBlock({ type: 'classic', title: 'Classic', icon: FileCode, create: () => ({ markdown: '' }) });

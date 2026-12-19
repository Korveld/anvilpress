import { Image as ImageIcon, ImagePlus, Minus, Replace } from 'lucide-react';
import { useRef } from 'react';

import { BlockFrame } from '@/blocks/library/BlockFrame';
import { imageFromFile, otherSize, useMedia } from '@/blocks/media';
import { registerBlock } from '@/blocks/registry';
import type { BlockEditProps } from '@/blocks/registry';
import { RichText } from '@/blocks/RichText';
import type { Image, Separator } from '@/blocks/types';
import { Button } from '@/components/ui';

function SeparatorEdit({ editable, onExit, onRemove }: BlockEditProps<Separator>) {
    return (
        <BlockFrame label="Separator" editable={editable} onExit={onExit} onRemove={onRemove}>
            <hr className="my-3" />
        </BlockFrame>
    );
}

/**
 * An image from the media library: alt text, an optional caption, and for large images the choice between the
 * medium copy and the original. A new block starts by asking for the file.
 */
function ImageEdit({ data, setData, editable, onExit, onRemove }: BlockEditProps<Image>) {
    const media = useMedia();
    const frame = useRef<HTMLElement | null>(null);
    const other = otherSize(data);

    async function choose() {
        const chosen = await media.chooseImage();
        if (chosen) setData({ ...imageFromFile(chosen.file, chosen.alt), caption: data.caption ?? '' });
    }

    return (
        <BlockFrame
            label={data.url ? `Image: ${data.alt || 'no alt text'}` : 'Image, none chosen'}
            editable={(element) => {
                frame.current = element;
                editable(element);
            }}
            onExit={onExit}
            onRemove={onRemove}
        >
            {data.url ? (
                <figure>
                    <img src={data.url} alt={data.alt ?? ''} className="h-auto" />
                    <RichText
                        value={data.caption ?? ''}
                        onChange={(caption) => setData({ ...data, caption })}
                        label="Caption"
                        placeholder="Add a caption (optional)"
                        className="mt-2 text-center text-sm text-fg-muted"
                        onSplit={() => onExit()}
                        onMergeBackward={() => frame.current?.focus()}
                    />
                    <div className="mt-3 flex flex-wrap items-center gap-2 text-sm">
                        <label className="flex min-w-60 flex-1 items-center gap-2">
                            <span className="text-fg-secondary">Alt text</span>
                            <input
                                value={data.alt ?? ''}
                                onChange={(event) => setData({ ...data, alt: event.target.value })}
                                placeholder="What the image shows"
                                maxLength={1000}
                                className="min-w-0 flex-1 rounded-md border border-line bg-transparent px-2 py-1 text-fg placeholder:text-fg-muted focus:border-accent focus:outline-none"
                            />
                        </label>
                        {other && (
                            <Button variant="ghost" onClick={() => setData({ ...data, url: other.url })}>
                                {other.size === 'full' ? 'Use the original size' : 'Use the medium size'}
                            </Button>
                        )}
                        <Button variant="ghost" onClick={choose}>
                            <Replace className="size-4" aria-hidden />
                            Replace
                        </Button>
                    </div>
                </figure>
            ) : (
                <div className="flex flex-col items-center gap-3 rounded-lg border border-dashed border-line-strong px-6 py-8 text-center">
                    <ImageIcon className="size-6 text-fg-muted" aria-hidden />
                    <Button variant="secondary" onClick={choose}>
                        <ImagePlus className="size-4" aria-hidden />
                        Choose an image
                    </Button>
                </div>
            )}
        </BlockFrame>
    );
}

registerBlock({
    type: 'separator',
    title: 'Separator',
    keywords: ['hr', 'line', 'divider'],
    icon: Minus,
    create: () => ({}),
    Edit: SeparatorEdit,
    shortcuts: [{ whole: /^-{3,}$/, make: () => ({}), paragraphAfter: true }],
});

registerBlock({
    type: 'image',
    title: 'Image',
    keywords: ['picture', 'photo', 'media', 'img'],
    icon: ImageIcon,
    create: () => ({ url: '', alt: '', caption: '' }),
    Edit: ImageEdit,
});

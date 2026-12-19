import { createContext, useContext } from 'react';

import type { Image } from '@/blocks/types';
import type { FileEntry } from '@/components/MediaPicker';

export interface ChosenImage {
    file: FileEntry;
    alt: string;
}

/** Lets a block ask for a file from the media library without knowing how the page shows the picker. */
export const MediaContext = createContext<{
    chooseImage: () => Promise<ChosenImage | null>;
    /** Any file in the library, such as a PDF to link to; `alt` is empty. */
    chooseFile: () => Promise<ChosenImage | null>;
} | null>(null);

export function useMedia() {
    const media = useContext(MediaContext);
    if (!media) throw new Error('Blocks that use media need a MediaContext provider.');

    return media;
}

/** An image block for a library file: its insert address (the medium copy for large images) and its own size. */
export function imageFromFile(file: FileEntry, alt: string): Image {
    return { media_id: file.id, url: file.src, alt, caption: '', width: file.width, height: file.height };
}

const ORIGINAL = '/media/';

/** The library file itself, never a resized copy: what a link to the file should open. */
export function originalUrl(file: FileEntry) {
    return ORIGINAL + file.path;
}
const MEDIUM = '/media-sizes/medium/';
/** `MediaSize::Medium`: the queue makes a medium copy only of images larger than this. */
const MEDIUM_BOUND = 1024;

/** The other size of a library image, if it has one: the original for the medium copy, and the other way round. */
export function otherSize(image: Image): { url: string; size: 'medium' | 'full' } | null {
    const large = Math.max(image.width ?? 0, image.height ?? 0) > MEDIUM_BOUND;
    if (!image.media_id || !large) return null;

    if (image.url.startsWith(MEDIUM)) return { url: ORIGINAL + image.url.slice(MEDIUM.length), size: 'full' };
    if (image.url.startsWith(ORIGINAL)) return { url: MEDIUM + image.url.slice(ORIGINAL.length), size: 'medium' };

    return null;
}

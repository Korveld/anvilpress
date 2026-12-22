import {
    Blocks,
    BookOpen,
    Calendar,
    ChartBar,
    Clock,
    Code,
    FileText,
    GalleryHorizontal,
    Globe,
    Heart,
    Info,
    Link,
    List,
    ListOrdered,
    MapPin,
    Megaphone,
    MessageSquare,
    Music,
    Puzzle,
    Quote,
    Rss,
    Share2,
    Star,
    Table,
    Tag,
    User,
    Video,
} from 'lucide-react';
import type { LucideIcon } from 'lucide-react';
import { createContext, useContext } from 'react';

import { setExtraInsertItems } from '@/blocks/registry';
import type { Block, FieldValue } from '@/blocks/types';

/** A field of a plugin's block, as its manifest declares it (`support::plugins::fields::Field`). */
export interface PluginField {
    key: string;
    label: string;
    type: 'string' | 'text' | 'number' | 'boolean' | 'select';
    description: string;
    default: FieldValue;
    required: boolean;
    max_length: number | null;
    min: number | null;
    max: number | null;
    options: { value: string; label: string }[];
}

/** A block of a plugin that's on, as the server describes it (`admin::editor::PluginBlockType`). */
export interface PluginBlockType {
    plugin: string;
    plugin_name: string;
    name: string;
    title: string;
    description: string;
    icon: string | null;
    keywords: string[];
    fields: PluginField[];
}

export interface PluginBlocks {
    available: PluginBlockType[];
    /** Every installed plugin's name by slug, for blocks whose plugin is off. */
    plugins: Record<string, string>;
}

/** The icons a plugin's block may name (the server's `BLOCK_ICONS`); any other is a puzzle piece. */
const icons: Record<string, LucideIcon> = {
    blocks: Blocks,
    'book-open': BookOpen,
    calendar: Calendar,
    'chart-bar': ChartBar,
    clock: Clock,
    code: Code,
    'file-text': FileText,
    'gallery-horizontal': GalleryHorizontal,
    globe: Globe,
    heart: Heart,
    info: Info,
    link: Link,
    list: List,
    'list-ordered': ListOrdered,
    'map-pin': MapPin,
    megaphone: Megaphone,
    'message-square': MessageSquare,
    music: Music,
    puzzle: Puzzle,
    quote: Quote,
    rss: Rss,
    'share-2': Share2,
    star: Star,
    table: Table,
    tag: Tag,
    user: User,
    video: Video,
};

export function pluginIcon(name: string | null | undefined): LucideIcon {
    return (name && icons[name]) || Puzzle;
}

/** A field's value for a new block: its default, or nothing. */
export function defaultAttrs(type: PluginBlockType): Record<string, FieldValue> {
    return Object.fromEntries(
        type.fields
            .filter((field) => field.default !== null && field.default !== undefined)
            .map((field) => [field.key, field.default]),
    );
}

/** Offers the plugins' blocks in the block menu (`/` and `+`). */
export function registerPluginBlocks(blocks: PluginBlocks) {
    setExtraInsertItems(
        blocks.available.map((type) => ({
            name: `${type.plugin}/${type.name}`,
            title: type.title,
            icon: pluginIcon(type.icon),
            keywords: [...type.keywords, type.plugin_name.toLowerCase(), 'plugin'],
            make: () =>
                ({
                    type: 'plugin',
                    data: { plugin: type.plugin, name: type.name, attrs: defaultAttrs(type) },
                }) as Block,
        })),
    );
}

export const PluginBlocksContext = createContext<(PluginBlocks & { previewUrl: string }) | null>(null);

export function usePluginBlocks() {
    const blocks = useContext(PluginBlocksContext);
    if (!blocks) throw new Error('Plugin blocks need a PluginBlocksContext provider.');
    return blocks;
}

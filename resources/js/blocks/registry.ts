import type { LucideIcon } from 'lucide-react';
import type { AriaAttributes, ComponentType, KeyboardEvent } from 'react';

import type { CaretTarget } from '@/blocks/caret';
import type { Clipboard } from '@/blocks/paste';
import type { Block, BlockData, BlockType, Inline } from '@/blocks/types';

/** What every block's editor gets from the block editor. */
export interface BlockEditProps<Data> {
    data: Data;
    setData: (data: Data) => void;
    /** Registers the element the caret goes into when the editor moves focus to this block. */
    editable: (element: HTMLElement | null) => void;
    /** Enter in the text: this block keeps `before`, a new paragraph gets `after`. */
    onSplit: (before: Inline, after: Inline) => void;
    /** Backspace at the start: join the previous block, or remove this one when it is empty. */
    onMergeBackward: () => void;
    /** Delete at the end: pull the next block's text in, or move to the next block when it isn't text. */
    onMergeForward: () => void;
    /** Puts other blocks in this one's place, such as a list split around an emptied item. */
    onReplace: (blocks: Block[], focus?: { index: number; at: CaretTarget }) => void;
    /** Leaves the block for a new empty paragraph after it. */
    onExit: () => void;
    /** Removes the block, moving focus to the one before it (or after it, for Delete). */
    onRemove: (direction: 'backward' | 'forward') => void;
    /** A paragraph's text is `/query`: open (or filter) the block menu; `null` closes it. */
    onSlash: (query: string | null) => void;
    /** Keys for the block menu while it is open from this block; `true` when the menu took the key. */
    onMenuKey: (event: KeyboardEvent<HTMLElement>) => boolean;
    /** Pasting into the block's text: inline into it, or whole blocks around it, split at the caret. */
    onPaste: (clipboard: Clipboard, element: HTMLElement) => void;
    /** For the text field the menu belongs to: `aria-expanded` and the active option. */
    menuAria?: AriaAttributes;
}

/** One way to make or switch a block, such as "Heading 3" or "Numbered list"; the block toolbar lists them. */
export interface BlockVariant<Data> {
    name: string;
    title: string;
    icon: LucideIcon;
    /** Makes the block from another block's text (a paragraph becoming a quote). */
    fromText?: (text: Inline) => Data;
    /** Switches a block of the same type while keeping its content (a bulleted list becoming numbered). */
    fromSame?: (data: Data) => Data;
    isActive: (data: Data) => boolean;
    /** More words the block menu finds it by, such as `h2`. */
    keywords?: string[];
}

export interface BlockDefinition<Type extends BlockType = BlockType> {
    type: Type;
    title: string;
    icon: LucideIcon;
    create: () => BlockData[Type];
    /** Without one the block is shown read-only, and kept as it is. */
    Edit?: ComponentType<BlockEditProps<BlockData[Type]>>;
    /** For blocks that are one formatted text: what Enter splits, Backspace merges and a type switch carries over. */
    text?: TextAccess<BlockData[Type]>;
    /** Where the text of a block merged into this one lands, when that isn't its `text` (a list's last item). */
    mergeTarget?: TextAccess<BlockData[Type]>;
    variants?: BlockVariant<BlockData[Type]>[];
    /** Markdown-like shortcuts typed into a paragraph, such as `## ` or `---`. */
    shortcuts?: TypingShortcut<BlockData[Type]>[];
    /** More words the block menu finds the block by, such as `photo` for an image. */
    keywords?: string[];
    /** Left out of the block menu: its entries come from elsewhere (plugin blocks, one entry per plugin's block). */
    hidden?: boolean;
}

/** One entry of the block menu (`/` and `+`): a variant made from text, or a block that has none. */
export interface InsertItem {
    name: string;
    title: string;
    icon: LucideIcon;
    keywords: string[];
    make: () => Block;
}

/** As in Gutenberg: a prefix turns a paragraph over on the space after it, whole text as soon as it is typed. */
export interface TypingShortcut<Data> {
    /** Typed at the start of a paragraph and followed by a space, such as `##`; the text after it is kept. */
    prefix?: string;
    /** The paragraph's whole text, such as `---`. */
    whole?: RegExp;
    make: (text: Inline) => Data;
    /** A block that isn't text gets a paragraph after it to go on typing in. */
    paragraphAfter?: boolean;
}

export interface TextAccess<Data> {
    get: (data: Data) => Inline;
    set: (data: Data, text: Inline) => Data;
}

const definitions = new Map<BlockType, BlockDefinition>();
let extraItems: InsertItem[] = [];

/** Adds a block type to the editor. */
export function registerBlock<Type extends BlockType>(definition: BlockDefinition<Type>) {
    definitions.set(definition.type, definition as unknown as BlockDefinition);
}

export function blockDefinition<Type extends BlockType>(type: Type): BlockDefinition<Type> | undefined {
    return definitions.get(type) as BlockDefinition<Type> | undefined;
}

export function blockDefinitions(): BlockDefinition[] {
    return [...definitions.values()];
}

/** Entries the block menu offers besides the block types': the blocks of the plugins that are on. */
export function setExtraInsertItems(items: InsertItem[]) {
    extraItems = items;
}

/**
 * The block a paragraph turns into: `before` is its text before the caret (for prefixes), `rest` the formatted text
 * after the caret, which a prefix's block keeps, and `whole` the paragraph's whole text.
 */
export function typingShortcut(
    before: string,
    rest: Inline,
    whole: string,
): { block: Block; paragraphAfter: boolean } | null {
    const prefix = before.endsWith(' ') ? before.trim() : null;

    for (const definition of definitions.values()) {
        for (const shortcut of definition.shortcuts ?? []) {
            const byPrefix = shortcut.prefix !== undefined && shortcut.prefix === prefix;
            if (byPrefix || shortcut.whole?.test(whole)) {
                return {
                    block: { type: definition.type, data: shortcut.make(byPrefix ? rest : '') } as Block,
                    paragraphAfter: shortcut.paragraphAfter ?? false,
                };
            }
        }
    }

    return null;
}

/** What the block menu offers for `query`: words starting with it first, then words containing it. */
export function insertItems(query = ''): InsertItem[] {
    const builtIn = [...definitions.values()].filter((definition) => !definition.hidden);
    const items = builtIn.flatMap((definition): InsertItem[] => {
        const variants = (definition.variants ?? []).filter((variant) => variant.fromText);
        if (variants.length === 0) {
            return [
                {
                    name: definition.type,
                    title: definition.title,
                    icon: definition.icon,
                    keywords: definition.keywords ?? [],
                    make: () => ({ type: definition.type, data: definition.create() }) as Block,
                },
            ];
        }

        return variants.map((variant) => ({
            name: variant.name,
            title: variant.title,
            icon: variant.icon,
            keywords: [...(definition.keywords ?? []), ...(variant.keywords ?? [])],
            make: () => ({ type: definition.type, data: variant.fromText?.('') }) as Block,
        }));
    });
    items.push(...extraItems);

    const wanted = query.trim().toLowerCase();
    if (wanted === '') return items;

    const rank = (item: InsertItem) => {
        const words = [item.title, item.name, ...item.keywords].flatMap((word) => word.toLowerCase().split(/[\s-]+/));
        if (words.some((word) => word.startsWith(wanted))) return 0;
        if ([item.title, ...item.keywords].some((word) => word.toLowerCase().includes(wanted))) return 1;

        return -1;
    };

    return items
        .map((item) => ({ item, rank: rank(item) }))
        .filter(({ rank }) => rank >= 0)
        .sort((a, b) => a.rank - b.rank)
        .map(({ item }) => item);
}

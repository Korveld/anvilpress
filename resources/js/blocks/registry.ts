import type { LucideIcon } from 'lucide-react';
import type { ComponentType } from 'react';

import type { BlockData, BlockType, Inline } from '@/blocks/types';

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
}

/** One way to make a block of this type from text, such as "Heading 3"; type switches and menus list them. */
export interface BlockVariant<Data> {
    name: string;
    title: string;
    icon: LucideIcon;
    fromText: (text: Inline) => Data;
    isActive: (data: Data) => boolean;
}

export interface BlockDefinition<Type extends BlockType = BlockType> {
    type: Type;
    title: string;
    icon: LucideIcon;
    create: () => BlockData[Type];
    /** Without one the block is shown read-only, and kept as it is. */
    Edit?: ComponentType<BlockEditProps<BlockData[Type]>>;
    /** For blocks that are formatted text: what Enter splits, Backspace merges and a type switch carries over. */
    text?: {
        get: (data: BlockData[Type]) => Inline;
        set: (data: BlockData[Type], text: Inline) => BlockData[Type];
    };
    variants?: BlockVariant<BlockData[Type]>[];
}

const definitions = new Map<BlockType, BlockDefinition>();

/** Adds a block type to the editor; plugins will register theirs the same way. */
export function registerBlock<Type extends BlockType>(definition: BlockDefinition<Type>) {
    definitions.set(definition.type, definition as unknown as BlockDefinition);
}

export function blockDefinition<Type extends BlockType>(type: Type): BlockDefinition<Type> | undefined {
    return definitions.get(type) as BlockDefinition<Type> | undefined;
}

export function blockDefinitions(): BlockDefinition[] {
    return [...definitions.values()];
}

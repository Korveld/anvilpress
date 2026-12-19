import type { LucideIcon } from 'lucide-react';
import type { ComponentType } from 'react';

import type { CaretTarget } from '@/blocks/caret';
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
    /** Puts other blocks in this one's place, such as a list split around an emptied item. */
    onReplace: (blocks: Block[], focus?: { index: number; at: CaretTarget }) => void;
    /** Leaves the block for a new empty paragraph after it. */
    onExit: () => void;
    /** Removes the block, moving focus to the one before it (or after it, for Delete). */
    onRemove: (direction: 'backward' | 'forward') => void;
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
}

export interface TextAccess<Data> {
    get: (data: Data) => Inline;
    set: (data: Data, text: Inline) => Data;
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

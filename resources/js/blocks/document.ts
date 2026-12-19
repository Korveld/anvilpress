import type { Block, BlockData, BlockType, Document } from '@/blocks/types';
import { VERSION } from '@/blocks/types';

/** A block while it is being edited: the id keeps React's keys and the focus stable and is never saved. */
export type EditorBlock = Block & { id: string };

let lastId = 0;

export function withId(block: Block): EditorBlock {
    lastId += 1;

    return { ...block, id: `block-${lastId}` } as EditorBlock;
}

export function makeBlock<Type extends BlockType>(type: Type, data: BlockData[Type]): EditorBlock {
    return withId({ type, data } as Block);
}

/** The blocks to edit; an empty document starts with one empty paragraph to type into. */
export function editorBlocks(document: Document): EditorBlock[] {
    return document.blocks.length > 0 ? document.blocks.map(withId) : [makeBlock('paragraph', { text: '' })];
}

/** The document to save; the lone empty paragraph an empty document is edited with is no content. */
export function toDocument(blocks: EditorBlock[]): Document {
    const empty = blocks.length === 1 && blocks[0].type === 'paragraph' && blocks[0].data.text === '';

    return { version: VERSION, blocks: empty ? [] : blocks.map(({ type, data }) => ({ type, data }) as Block) };
}

export type Action =
    | { type: 'update'; id: string; data: Block['data'] }
    | { type: 'replace'; id: string; blocks: EditorBlock[] }
    | { type: 'insert'; after: string | null; blocks: EditorBlock[] }
    | { type: 'insert-before'; before: string; blocks: EditorBlock[] }
    | { type: 'remove'; id: string }
    /** `index` is the slot among the blocks as they are, from 0 (before the first) to their count (after the last). */
    | { type: 'move'; id: string; index: number };

export function reduce(blocks: EditorBlock[], action: Action): EditorBlock[] {
    switch (action.type) {
        case 'update':
            return blocks.map((block) =>
                block.id === action.id ? ({ ...block, data: action.data } as EditorBlock) : block,
            );
        case 'replace':
            return blocks.flatMap((block) => (block.id === action.id ? action.blocks : [block]));
        case 'insert': {
            const index = action.after === null ? blocks.length : blocks.findIndex(({ id }) => id === action.after) + 1;

            return [...blocks.slice(0, index), ...action.blocks, ...blocks.slice(index)];
        }
        case 'insert-before': {
            const index = blocks.findIndex(({ id }) => id === action.before);

            return [...blocks.slice(0, index), ...action.blocks, ...blocks.slice(index)];
        }
        case 'move': {
            const from = blocks.findIndex(({ id }) => id === action.id);
            if (from < 0 || action.index === from || action.index === from + 1) return blocks;

            const rest = blocks.filter(({ id }) => id !== action.id);
            const to = action.index > from ? action.index - 1 : action.index;

            return [...rest.slice(0, to), blocks[from], ...rest.slice(to)];
        }
        case 'remove': {
            const rest = blocks.filter(({ id }) => id !== action.id);

            return rest.length > 0 ? rest : [makeBlock('paragraph', { text: '' })];
        }
    }
}

/** The words of a document, roughly, for the reading time and the search preview; the server builds the real text. */
export function documentText(document: Document): string {
    const parts: string[] = [];
    const html = (text: string | undefined) =>
        text && parts.push(text.replace(/<br\s*\/?>/g, ' ').replace(/<[^>]*>/g, ''));

    const items = (list: { text: string; items?: { text: string }[] }[]) => {
        for (const item of list) {
            html(item.text);
            items(item.items ?? []);
        }
    };

    for (const block of document.blocks) {
        switch (block.type) {
            case 'paragraph':
            case 'heading':
                html(block.data.text);
                break;
            case 'list':
                items(block.data.items);
                break;
            case 'quote':
                html(block.data.text);
                html(block.data.citation);
                break;
            case 'code':
                parts.push(block.data.code);
                break;
            case 'classic':
                parts.push(block.data.markdown.replace(/[*_`#>~|[\]()!-]/g, ' '));
                break;
        }
    }

    return decode(parts.join(' ')).split(/\s+/).filter(Boolean).join(' ');
}

function decode(text: string) {
    return text
        .replace(/&nbsp;/g, ' ')
        .replace(/&lt;/g, '<')
        .replace(/&gt;/g, '>')
        .replace(/&quot;/g, '"')
        .replace(/&#39;/g, "'")
        .replace(/&amp;/g, '&');
}

/** A copy of the block with an id of its own; its data is copied too, so editing one never changes the other. */
export function duplicate(block: EditorBlock): EditorBlock {
    return withId(structuredClone({ type: block.type, data: block.data }) as Block);
}

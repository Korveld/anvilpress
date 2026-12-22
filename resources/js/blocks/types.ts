/**
 * The content of posts and pages: a document of blocks, the same shape as `support::blocks` in Rust, which checks
 * and cleans every document before it is saved.
 */

export const VERSION = 1;

/** Formatted text inside a block: only `strong`, `em`, `code`, `a href` and `br`. */
export type Inline = string;

export interface Paragraph {
    text: Inline;
}

export interface Heading {
    /** 2 to 4: the post's title is the page's only `h1`. */
    level: 2 | 3 | 4;
    text: Inline;
}

export interface ListItem {
    text: Inline;
    /** A nested list of the same kind under this item. */
    items?: ListItem[];
}

export interface List {
    ordered: boolean;
    items: ListItem[];
}

export interface Quote {
    text: Inline;
    citation?: Inline;
}

export interface Code {
    /** Plain text, not HTML. */
    code: string;
    language?: string;
}

export type Separator = Record<string, never>;

export interface Image {
    media_id?: number | null;
    /** Without the domain for files of this site (`/media-sizes/medium/…`). */
    url: string;
    alt?: string;
    caption?: Inline;
    /** The library file's own size in pixels; a medium copy exists only for images larger than 1024 px. */
    width?: number | null;
    height?: number | null;
}

/** Markdown that has no block of its own (tables, raw HTML), kept from posts written before blocks. */
export interface Classic {
    markdown: string;
}

/** A value of a plugin's field: text, a number or a checkbox, or nothing. */
export type FieldValue = string | number | boolean | null;

/** A block a plugin renders on the server; its attributes are its fields' values. */
export interface PluginBlock {
    plugin: string;
    name: string;
    attrs: Record<string, FieldValue>;
}

export interface BlockData {
    paragraph: Paragraph;
    heading: Heading;
    list: List;
    quote: Quote;
    code: Code;
    separator: Separator;
    image: Image;
    classic: Classic;
    plugin: PluginBlock;
}

export type BlockType = keyof BlockData;

export type Block = { [Type in BlockType]: { type: Type; data: BlockData[Type] } }[BlockType];

export interface Document {
    version: typeof VERSION;
    blocks: Block[];
}

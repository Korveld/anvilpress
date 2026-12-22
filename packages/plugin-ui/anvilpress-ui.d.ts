// SPDX-License-Identifier: MIT OR Apache-2.0

export type Json = string | number | boolean | null | Json[] | { [key: string]: Json };

/** One of the plugin's own pages, or a page of the admin (`/admin/posts/12/edit`). */
export type Link = { page: string; query?: Record<string, string | number> } | { admin: string };

export type Tone = 'info' | 'success' | 'warning' | 'danger';

export interface Theme {
    scheme: 'light' | 'dark';
    /** The admin's palette by custom property, such as `--ap-bg-surface`, as colours a canvas takes too. */
    tokens: Record<string, string>;
}

/** An action that was refused or failed. */
export class CallError extends Error {
    /** Messages by field, when the action's fields were at fault. */
    readonly errors: Record<string, string>;
    constructor(message: string, errors?: Record<string, string>);
}

export interface Admin {
    /** The slug of the page the frame shows. */
    readonly page: string;
    /** The query of the page's address. */
    readonly query: Record<string, string>;
    /** The admin's theme now. */
    readonly theme: Theme;
    /** Has the plugin carry out one of the page's actions; resolves with the `data` it answers. */
    call<T = Json>(action: string, data?: Record<string, Json>): Promise<T>;
    navigate(link: Link): void;
    /** Shows a short message over the admin, under the plugin's name. */
    notify(message: string, tone?: Tone): void;
    /** Sets the frame's height, in pixels; only needed with `autoResize: false`. */
    resize(height: number): void;
    /** Runs `listener` whenever the admin's theme changes; the function it returns stops that. */
    onTheme(listener: (theme: Theme) => void): () => void;
}

export interface Options {
    /** Keeps the frame as tall as the page (the default). */
    autoResize?: boolean;
    /** Puts the admin's palette and colour scheme on the page's root element (the default). */
    applyTheme?: boolean;
}

/** Connects to the admin around the frame; rejects when there is none, as in a tab of its own. */
export function connect(options?: Options): Promise<Admin>;

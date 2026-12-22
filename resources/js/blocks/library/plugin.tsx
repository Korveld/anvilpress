import { Puzzle } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';

import { BlockFrame } from '@/blocks/library/BlockFrame';
import { pluginIcon, usePluginBlocks } from '@/blocks/plugins';
import { registerBlock } from '@/blocks/registry';
import type { BlockEditProps } from '@/blocks/registry';
import type { PluginBlock } from '@/blocks/types';
import { PluginFieldInput } from '@/components/PluginFieldInput';

/**
 * A plugin's block: a form of its fields, and how it looks, rendered by the plugin on the server as the preview
 * renders the post. No plugin code runs in the admin. A block whose plugin is off or gone is kept as it is.
 */
function PluginBlockEdit({ data, setData, editable, onExit, onRemove }: BlockEditProps<PluginBlock>) {
    const blocks = usePluginBlocks();
    const type = blocks.available.find((candidate) => candidate.plugin === data.plugin && candidate.name === data.name);
    const pluginName = type?.plugin_name ?? blocks.plugins[data.plugin] ?? data.plugin;
    const Icon = type ? pluginIcon(type.icon) : Puzzle;
    const title = type?.title ?? data.name;

    return (
        <BlockFrame label={`${title} block from ${pluginName}`} editable={editable} onExit={onExit} onRemove={onRemove}>
            <div className="space-y-3 rounded-lg border border-line bg-canvas p-4">
                <p className="flex items-center gap-2 text-xs font-medium text-fg-muted">
                    <Icon className="size-4" aria-hidden />
                    <span className="text-fg">{title}</span>
                    <span aria-hidden>·</span>
                    <span>{pluginName}</span>
                </p>
                {type ? (
                    <>
                        {type.description && <p className="text-sm text-fg-secondary">{type.description}</p>}
                        {type.fields.length > 0 && (
                            <div className="grid gap-3 sm:grid-cols-2">
                                {type.fields.map((field) => (
                                    <PluginFieldInput
                                        key={field.key}
                                        field={field}
                                        value={data.attrs[field.key]}
                                        onChange={(value) =>
                                            setData({ ...data, attrs: { ...data.attrs, [field.key]: value } })
                                        }
                                    />
                                ))}
                            </div>
                        )}
                        <Preview block={data} url={blocks.previewUrl} />
                    </>
                ) : (
                    <p className="text-sm text-fg-secondary">
                        {pluginName} is off or no longer installed, so this block shows nothing on the site. It's kept
                        as it is and comes back with the plugin.
                    </p>
                )}
            </div>
        </BlockFrame>
    );
}

/** The block as the site shows it, from the server's preview of a document holding only this block. */
function Preview({ block, url }: { block: PluginBlock; url: string }) {
    const [html, setHtml] = useState<string | null>(null);
    const [failed, setFailed] = useState(false);
    const latest = useRef(0);

    useEffect(() => {
        const request = ++latest.current;
        const timer = setTimeout(async () => {
            try {
                const response = await fetch(url, {
                    method: 'POST',
                    headers: {
                        'Content-Type': 'application/json',
                        Accept: 'application/json',
                        'X-CSRF-TOKEN':
                            document.querySelector<HTMLMetaElement>('meta[name="csrf-token"]')?.content ?? '',
                    },
                    body: JSON.stringify({ content: { version: 1, blocks: [{ type: 'plugin', data: block }] } }),
                });
                if (!response.ok) throw new Error(`Preview failed with ${response.status}`);
                const body = (await response.json()) as { html: string };
                if (request === latest.current) {
                    setHtml(body.html);
                    setFailed(false);
                }
            } catch {
                if (request === latest.current) setFailed(true);
            }
        }, 400);

        return () => clearTimeout(timer);
    }, [block, url]);

    return (
        <div aria-live="polite" className="rounded-md border border-dashed border-line bg-surface p-3">
            {failed ? (
                <p className="text-sm text-danger">The block could not be shown. Check its fields.</p>
            ) : html === null ? (
                <p className="text-sm text-fg-muted">Rendering…</p>
            ) : html.trim() === '' ? (
                <p className="text-sm text-fg-muted">The plugin shows nothing for this block yet.</p>
            ) : (
                <div className="ap-prose" dangerouslySetInnerHTML={{ __html: html }} />
            )}
        </div>
    );
}

registerBlock({
    type: 'plugin',
    title: 'Plugin block',
    icon: Puzzle,
    hidden: true,
    create: () => ({ plugin: '', name: '', attrs: {} }),
    Edit: PluginBlockEdit,
});

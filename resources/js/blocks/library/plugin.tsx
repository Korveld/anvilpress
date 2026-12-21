import { Puzzle } from 'lucide-react';
import { useEffect, useId, useRef, useState } from 'react';

import { BlockFrame } from '@/blocks/library/BlockFrame';
import { pluginIcon, usePluginBlocks } from '@/blocks/plugins';
import type { PluginField } from '@/blocks/plugins';
import { registerBlock } from '@/blocks/registry';
import type { BlockEditProps } from '@/blocks/registry';
import type { FieldValue, PluginBlock } from '@/blocks/types';
import { controlClasses } from '@/components/ui';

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
                                    <FieldInput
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

function FieldInput({
    field,
    value,
    onChange,
}: {
    field: PluginField;
    value: FieldValue | undefined;
    onChange: (value: FieldValue) => void;
}) {
    const id = useId();
    const hint = field.description ? <p className="mt-1 text-xs text-fg-muted">{field.description}</p> : null;

    if (field.type === 'boolean') {
        return (
            <div className="flex items-start gap-2 sm:col-span-2">
                <input
                    id={id}
                    type="checkbox"
                    checked={value === true}
                    onChange={(event) => onChange(event.target.checked)}
                    className="mt-0.5 size-4 accent-accent"
                />
                <div>
                    <label htmlFor={id} className="text-sm font-medium text-fg">
                        {field.label}
                    </label>
                    {hint}
                </div>
            </div>
        );
    }

    let control;
    if (field.type === 'select') {
        control = (
            <select
                id={id}
                value={String(value ?? '')}
                onChange={(event) => onChange(event.target.value)}
                className={controlClasses}
            >
                {!field.required && <option value="">—</option>}
                {field.options.map((option) => (
                    <option key={option.value} value={option.value}>
                        {option.label}
                    </option>
                ))}
            </select>
        );
    } else if (field.type === 'text') {
        control = (
            <textarea
                id={id}
                value={String(value ?? '')}
                maxLength={field.max_length ?? 10000}
                rows={3}
                onChange={(event) => onChange(event.target.value)}
                className={controlClasses}
            />
        );
    } else if (field.type === 'number') {
        control = (
            <input
                id={id}
                type="number"
                step="any"
                min={field.min ?? undefined}
                max={field.max ?? undefined}
                value={typeof value === 'number' ? value : ''}
                onChange={(event) => onChange(event.target.value === '' ? null : Number(event.target.value))}
                className={controlClasses}
            />
        );
    } else {
        control = (
            <input
                id={id}
                type="text"
                value={String(value ?? '')}
                maxLength={field.max_length ?? 255}
                onChange={(event) => onChange(event.target.value)}
                className={controlClasses}
            />
        );
    }

    return (
        <div className={field.type === 'text' ? 'sm:col-span-2' : undefined}>
            <label htmlFor={id} className="mb-1 block text-sm font-medium text-fg">
                {field.label}
                {field.required && <span className="text-fg-muted"> (required)</span>}
            </label>
            {control}
            {hint}
        </div>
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

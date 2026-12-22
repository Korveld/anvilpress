import { Head, router, useForm, usePage } from '@inertiajs/react';
import { ArrowLeft, Check, Columns2, Copy, ExternalLink, Eye, ImagePlus, PenLine, Trash2 } from 'lucide-react';
import { useEffect, useMemo, useRef, useState } from 'react';
import type { FormEvent, ReactNode, RefObject } from 'react';

import { BlockEditor } from '@/blocks/BlockEditor';
import { documentText } from '@/blocks/document';
import { MediaContext } from '@/blocks/media';
import type { ChosenImage } from '@/blocks/media';
import { PluginBlocksContext, registerPluginBlocks } from '@/blocks/plugins';
import type { PluginBlocks } from '@/blocks/plugins';
import type { Document as BlockDocument } from '@/blocks/types';
import { VERSION } from '@/blocks/types';
import { Logo } from '@/components/Logo';
import { MediaPicker } from '@/components/MediaPicker';
import type { FileEntry } from '@/components/MediaPicker';
import { PluginFieldInput } from '@/components/PluginFieldInput';
import { Badge, Button, FieldError, NativeForm, StatusBadge, controlClasses } from '@/components/ui';
import type { Status } from '@/components/ui';
import { panelValues, setPanelValue } from '@/plugins/panels';
import type { PanelValues, PluginPanel } from '@/plugins/panels';

interface Term {
    id: number;
    name: string;
}

type Kind = 'post' | 'page';

/** A post or a page: posts carry an excerpt and terms, pages a parent... */
interface Entry {
    id: number;
    title: string;
    slug: string;
    content: BlockDocument;
    status: Status;
    published_at: string | null;
    deleted_at: string | null;
    /** The dates as the site's settings format them... */
    published_label: string | null;
    deleted_label: string | null;
    updated_at: string;
    author: string;
    excerpt?: string;
    category_ids?: number[];
    tag_ids?: number[];
    featured_media?: FileEntry | null;
    parent_id?: number | null;
}

interface ParentOption {
    id: number;
    title: string;
    path: string;
    depth: number;
}

interface Urls {
    index: string;
    save: string;
    preview: string;
    block_conversions: string;
    media_library: string;
    publication: string | null;
    restoration: string | null;
    trash: string | null;
    delete_forever: string | null;
    public: string | null;
}

interface Props {
    kind: Kind;
    entry: Entry | null;
    author: string;
    categories?: Term[];
    tags?: Term[];
    parents?: ParentOption[];
    urls: Urls;
    plugin_blocks: PluginBlocks;
    plugin_panels: PluginPanel[];
    trash_days: number;
    status?: string | null;
    error?: string | null;
}

type Mode = 'write' | 'split' | 'preview';

const pickerTitles = {
    file: { title: 'Link to a file', confirm: 'Link' },
    featured: { title: 'Choose a featured image', confirm: 'Set featured image' },
    block: { title: 'Choose an image', confirm: 'Use image' },
};

const nouns: Record<Kind, { one: string; many: string }> = {
    post: { one: 'post', many: 'Posts' },
    page: { one: 'page', many: 'Pages' },
};

export default function Editor(props: Props) {
    // A new entry becomes an existing one after its first save; remounting resets the form to the saved values...
    return <EntryEditor key={`${props.kind}-${props.entry?.id ?? 'new'}`} {...props} />;
}

function EntryEditor({
    kind,
    entry: post,
    author,
    categories = [],
    tags = [],
    parents = [],
    urls,
    plugin_blocks,
    plugin_panels,
    trash_days,
    status,
    error,
}: Props) {
    registerPluginBlocks(plugin_blocks);
    const pluginBlocks = useMemo(() => ({ ...plugin_blocks, previewUrl: urls.preview }), [plugin_blocks, urls.preview]);
    const form = useForm<FormData>({
        title: post?.title ?? '',
        slug: post?.slug ?? '',
        content: post?.content ?? { version: VERSION, blocks: [] },
        excerpt: post?.excerpt ?? '',
        category_ids: post?.category_ids ?? [],
        tag_ids: post?.tag_ids ?? [],
        new_tags: '',
        featured_media_id: post?.featured_media?.id ?? null,
        parent_id: post?.parent_id ?? null,
        meta: panelValues(plugin_panels),
    });
    const [mode, setMode] = useState<Mode>('write');
    const [picker, setPicker] = useState<'featured' | 'block' | 'file' | null>(null);
    const blockChoice = useRef<((chosen: ChosenImage | null) => void) | null>(null);
    const [featured, setFeatured] = useState<FileEntry | null>(post?.featured_media ?? null);
    const trashed = post?.deleted_at != null;
    const noun = nouns[kind];

    // The document as the block editor last reported it: the form's own copy only updates with its next render, and
    // Cmd+S right after a keystroke can come first.
    const latestContent = useRef(form.data.content);

    form.transform(({ title, slug, excerpt, category_ids, tag_ids, new_tags, featured_media_id, parent_id, meta }) => {
        const content = latestContent.current;

        return kind === 'post'
            ? { title, slug, content, excerpt, category_ids, tag_ids, new_tags, featured_media_id, meta }
            : { title, slug, content, parent_id, meta };
    });

    /** A block asking for a file (an image, or any file to link to): the picker answers, closing it answers nothing. */
    const media = useMemo(() => {
        const ask = (mode: 'block' | 'file') =>
            new Promise<ChosenImage | null>((resolve) => {
                blockChoice.current = resolve;
                setPicker(mode);
            });

        return { chooseImage: () => ask('block'), chooseFile: () => ask('file') };
    }, []);

    function closePicker(chosen: ChosenImage | null = null) {
        blockChoice.current?.(chosen);
        blockChoice.current = null;
        setPicker(null);
    }

    function chooseFeatured(file: FileEntry | null) {
        setFeatured(file);
        form.setData('featured_media_id', file?.id ?? null);
        setPicker(null);
    }

    function save(event?: FormEvent) {
        event?.preventDefault();

        if (trashed || form.processing) return;

        const options = { preserveScroll: true, onSuccess: () => form.setDefaults() };

        if (post) {
            form.put(urls.save, options);
        } else {
            form.post(urls.save, options);
        }
    }

    useSaveShortcut(save);
    useLeaveWarning(form.isDirty);

    return (
        <MediaContext.Provider value={media}>
            <PluginBlocksContext.Provider value={pluginBlocks}>
                <Head title={post ? `Edit: ${post.title}` : `New ${noun.one}`} />

                <form onSubmit={save} className="flex h-screen flex-col">
                    <TopBar
                        kind={kind}
                        post={post}
                        form={form}
                        mode={mode}
                        setMode={setMode}
                        urls={urls}
                        trashed={trashed}
                    />
                    <Flash status={status} error={error} />

                    <div className="flex min-h-0 flex-1">
                        <main className="min-w-0 flex-1 overflow-y-auto bg-canvas px-4 py-8 sm:px-8">
                            {trashed && post && <TrashedBanner kind={kind} post={post} urls={urls} days={trash_days} />}
                            <fieldset disabled={trashed} className={trashed ? 'opacity-60' : ''}>
                                <Document
                                    kind={kind}
                                    post={post}
                                    author={author}
                                    form={form}
                                    mode={mode}
                                    previewUrl={urls.preview}
                                    latestContent={latestContent}
                                    conversionUrl={urls.block_conversions}
                                />
                            </fieldset>
                        </main>

                        <aside className="hidden w-80 shrink-0 overflow-y-auto border-l border-line bg-surface lg:block">
                            <fieldset disabled={trashed} className="contents">
                                <DocumentPanel
                                    kind={kind}
                                    post={post}
                                    form={form}
                                    categories={categories}
                                    tags={tags}
                                    parents={parents}
                                    panels={plugin_panels}
                                    urls={urls}
                                    trashed={trashed}
                                    featured={featured}
                                    onChooseFeatured={() => setPicker('featured')}
                                    onRemoveFeatured={() => chooseFeatured(null)}
                                />
                            </fieldset>
                        </aside>
                    </div>
                </form>

                <MediaPicker
                    url={urls.media_library}
                    open={picker !== null}
                    title={pickerTitles[picker ?? 'block'].title}
                    confirmLabel={pickerTitles[picker ?? 'block'].confirm}
                    imagesOnly={picker !== 'file'}
                    askAlt={picker === 'block'}
                    onChoose={(file, alt) => {
                        if (picker === 'featured') chooseFeatured(file);
                        else closePicker({ file, alt });
                    }}
                    onClose={() => closePicker()}
                />
            </PluginBlocksContext.Provider>
        </MediaContext.Provider>
    );
}

interface FormData {
    title: string;
    slug: string;
    content: BlockDocument;
    excerpt: string;
    category_ids: number[];
    tag_ids: number[];
    new_tags: string;
    featured_media_id: number | null;
    parent_id: number | null;
    meta: PanelValues;
}

type Form = ReturnType<typeof useForm<FormData>>;

function TopBar({
    kind,
    post,
    form,
    mode,
    setMode,
    urls,
    trashed,
}: {
    kind: Kind;
    post: Entry | null;
    form: Form;
    mode: Mode;
    setMode: (mode: Mode) => void;
    urls: Urls;
    trashed: boolean;
}) {
    return (
        <header className="flex h-16 shrink-0 items-center gap-4 border-b border-line bg-surface px-4">
            <a
                href={urls.index}
                className="inline-flex items-center gap-1.5 rounded-md border border-line-strong px-3 py-1.5 text-sm text-fg hover:bg-elevated"
            >
                <ArrowLeft className="size-4" aria-hidden />
                {nouns[kind].many}
            </a>
            <span className="hidden h-6 w-px bg-line sm:block" />
            <span className="hidden items-center gap-2 text-sm font-bold tracking-tight text-fg sm:inline-flex">
                <Logo className="h-4 w-auto" />
                <span>
                    Anvil<span className="text-brand">Press</span>
                </span>
            </span>
            {post ? <StatusBadge status={post.status} /> : <Badge>New</Badge>}

            <p className="hidden min-w-0 flex-1 truncate text-center text-sm text-fg-secondary md:block">
                {post ? 'Editing: ' : `New ${nouns[kind].one}: `}
                <span className="font-medium text-fg">{form.data.title || 'Untitled'}</span>
            </p>

            <div className="ml-auto flex items-center gap-2">
                <SaveState post={post} form={form} />
                <ModeSwitch mode={mode} setMode={setMode} />
                {post?.status === 'published' && urls.public && (
                    <a
                        href={urls.public}
                        target="_blank"
                        rel="noreferrer"
                        className="hidden rounded-md p-2 text-fg-secondary hover:bg-elevated hover:text-fg sm:inline-flex"
                        title="View on site"
                        aria-label="View on site"
                    >
                        <ExternalLink className="size-4" aria-hidden />
                    </a>
                )}
                <Button type="submit" disabled={trashed || form.processing || (post !== null && !form.isDirty)}>
                    {post ? 'Save' : 'Save draft'}
                </Button>
            </div>
        </header>
    );
}

function SaveState({ post, form }: { post: Entry | null; form: Form }) {
    const savedAgo = useRelativeTime(post?.updated_at ?? null);

    let text = savedAgo ? `Saved ${savedAgo}` : 'Not saved yet';
    if (form.processing) text = 'Saving…';
    else if (form.isDirty) text = 'Unsaved changes';

    return (
        <span className="hidden items-center gap-1.5 text-sm text-fg-muted xl:inline-flex" aria-live="polite">
            {form.recentlySuccessful && <Check className="size-4 text-success" aria-hidden />}
            {text}
        </span>
    );
}

function ModeSwitch({ mode, setMode }: { mode: Mode; setMode: (mode: Mode) => void }) {
    const modes: { value: Mode; label: string; icon: ReactNode }[] = [
        { value: 'write', label: 'Write', icon: <PenLine className="size-4" aria-hidden /> },
        { value: 'split', label: 'Split', icon: <Columns2 className="size-4" aria-hidden /> },
        { value: 'preview', label: 'Preview', icon: <Eye className="size-4" aria-hidden /> },
    ];

    return (
        <div role="group" aria-label="Editor view" className="flex rounded-md border border-line-strong p-0.5">
            {modes.map(({ value, label, icon }) => (
                <button
                    key={value}
                    type="button"
                    title={label}
                    aria-label={label}
                    aria-pressed={mode === value}
                    onClick={() => setMode(value)}
                    className="rounded p-1.5 text-fg-muted hover:text-fg aria-pressed:bg-elevated aria-pressed:text-fg"
                >
                    {icon}
                </button>
            ))}
        </div>
    );
}

function Flash({ status, error }: { status?: string | null; error?: string | null }) {
    if (!status && !error) return null;

    return (
        <div
            role={error ? 'alert' : 'status'}
            className={`border-b px-4 py-2 text-center text-sm ${error ? 'border-danger/30 bg-danger/10 text-danger' : 'border-success/30 bg-success/10 text-success'}`}
        >
            {error ?? status}
        </div>
    );
}

function TrashedBanner({ kind, post, urls, days }: { kind: Kind; post: Entry; urls: Urls; days: number }) {
    return (
        <div className="mx-auto mb-6 flex max-w-3xl flex-wrap items-center justify-between gap-4 rounded-xl border border-warning/30 bg-warning/10 px-5 py-4">
            <p className="text-sm text-fg">
                This {nouns[kind].one} is in the trash and will be deleted for good {days} days after{' '}
                {post.deleted_label}. Restore it to edit or publish it again.
            </p>
            <div className="flex gap-2">
                {urls.restoration && (
                    <Button onClick={() => router.post(urls.restoration!, {}, { preserveScroll: true })}>
                        Restore as draft
                    </Button>
                )}
                {urls.delete_forever && (
                    <NativeForm action={urls.delete_forever} method="DELETE">
                        <Button
                            type="submit"
                            variant="danger"
                            onClick={(event) => {
                                if (!window.confirm(`Delete “${post.title}” for good? This can't be undone.`))
                                    event.preventDefault();
                            }}
                        >
                            Delete forever
                        </Button>
                    </NativeForm>
                )}
            </div>
        </div>
    );
}

function Document({
    kind,
    post,
    author,
    form,
    mode,
    previewUrl,
    conversionUrl,
    latestContent,
}: {
    kind: Kind;
    post: Entry | null;
    author: string;
    form: Form;
    mode: Mode;
    previewUrl: string;
    conversionUrl: string;
    latestContent: RefObject<BlockDocument>;
}) {
    const preview = usePreview(form.data.content, previewUrl, mode !== 'write');
    const words = useMemo(() => documentText(form.data.content).split(' ').filter(Boolean).length, [form.data.content]);
    const minutes = Math.max(1, Math.round(words / 200));
    const updatedAgo = useRelativeTime(post?.updated_at ?? null);

    return (
        <article
            className={`mx-auto rounded-xl border border-line bg-surface px-6 py-8 sm:px-12 ${mode === 'split' ? 'max-w-6xl' : 'max-w-3xl'}`}
        >
            <label htmlFor="post-title" className="sr-only">
                Title
            </label>
            <textarea
                id="post-title"
                rows={1}
                value={form.data.title}
                onChange={(event) => form.setData('title', event.target.value.replace(/\n/g, ' '))}
                placeholder={kind === 'post' ? 'Post title' : 'Page title'}
                maxLength={255}
                className="field-sizing-content w-full resize-none bg-transparent text-3xl font-bold tracking-tight text-fg placeholder:text-fg-muted focus:outline-none"
            />
            <FieldError message={form.errors.title} />

            <p className="mt-2 text-sm text-fg-muted">
                {post?.author ?? author} · {minutes} min read{updatedAgo ? ` · Updated ${updatedAgo}` : ''}
            </p>

            <div className={`mt-8 ${mode === 'split' ? 'grid gap-8 lg:grid-cols-2' : ''}`}>
                {mode !== 'preview' && (
                    <div>
                        <BlockEditor
                            conversionUrl={conversionUrl}
                            value={form.data.content}
                            onChange={(content) => {
                                latestContent.current = content;
                                form.setData('content', content);
                                // Its block number may no longer point at the same block.
                                if (form.errors.content) form.clearErrors('content');
                            }}
                            error={form.errors.content}
                        />
                    </div>
                )}
                {mode !== 'write' && (
                    <div
                        className={
                            mode === 'split'
                                ? 'border-t border-line pt-8 lg:border-t-0 lg:border-l lg:pt-0 lg:pl-8'
                                : ''
                        }
                    >
                        {preview.html === null ? (
                            <p className="text-sm text-fg-muted">Rendering preview…</p>
                        ) : (
                            // The server sanitizes this HTML with the same renderer as the public site...
                            <div className="ap-prose" dangerouslySetInnerHTML={{ __html: preview.html }} />
                        )}
                        {preview.failed && (
                            <p className="mt-2 text-sm text-danger">The preview could not be updated.</p>
                        )}
                    </div>
                )}
            </div>
        </article>
    );
}

function DocumentPanel({
    kind,
    post,
    form,
    categories,
    tags,
    parents,
    panels,
    urls,
    trashed,
    featured,
    onChooseFeatured,
    onRemoveFeatured,
}: {
    kind: Kind;
    post: Entry | null;
    form: Form;
    categories: Term[];
    tags: Term[];
    parents: ParentOption[];
    panels: PluginPanel[];
    urls: Urls;
    trashed: boolean;
    featured: FileEntry | null;
    onChooseFeatured: () => void;
    onRemoveFeatured: () => void;
}) {
    const parent = parents.find((option) => option.id === form.data.parent_id);
    const prefix = kind === 'post' ? '/blog/' : `${parent?.path ?? ''}/`;

    return (
        <div className="divide-y divide-line">
            <Section title="Publishing">
                <div className="space-y-4">
                    {kind === 'page' && (
                        <div>
                            <label htmlFor="page-parent" className="mb-1.5 block text-sm text-fg-secondary">
                                Parent page
                            </label>
                            <select
                                id="page-parent"
                                value={form.data.parent_id ?? ''}
                                onChange={(event) =>
                                    form.setData('parent_id', event.target.value ? Number(event.target.value) : null)
                                }
                                className={controlClasses}
                            >
                                <option value="">None (top level)</option>
                                {parents.map((option) => (
                                    <option key={option.id} value={option.id}>
                                        {'— '.repeat(option.depth)}
                                        {option.title}
                                    </option>
                                ))}
                            </select>
                            <FieldError message={form.errors.parent_id} />
                        </div>
                    )}

                    <div>
                        <label htmlFor="post-slug" className="mb-1.5 block text-sm text-fg-secondary">
                            URL slug
                        </label>
                        <div className="flex items-center gap-1 rounded-md border border-line-strong bg-surface pr-1 focus-within:border-accent focus-within:ring-2 focus-within:ring-accent/30">
                            <span className="max-w-32 truncate pl-3 text-sm text-fg-muted" title={prefix}>
                                {prefix}
                            </span>
                            <input
                                id="post-slug"
                                value={form.data.slug}
                                onChange={(event) => form.setData('slug', event.target.value)}
                                placeholder="from-the-title"
                                className="min-w-0 flex-1 bg-transparent py-2 text-sm text-fg placeholder:text-fg-muted focus:outline-none"
                            />
                            {post && urls.public && <CopyButton text={urls.public} />}
                        </div>
                        <FieldError message={form.errors.slug} />
                    </div>

                    {post ? (
                        <Publication post={post} urls={urls} dirty={form.isDirty} trashed={trashed} />
                    ) : (
                        <p className="text-sm text-fg-secondary">
                            Save the draft first, then publish or schedule it here.
                        </p>
                    )}
                </div>
            </Section>

            {kind === 'post' && (
                <Section title="Featured image">
                    {featured ? (
                        <div className="space-y-3">
                            <img
                                src={featured.src}
                                alt=""
                                className="aspect-video w-full rounded-md border border-line object-cover"
                            />
                            <p className="truncate text-xs text-fg-muted" title={featured.src}>
                                {featured.filename}
                            </p>
                            <div className="flex gap-2">
                                <Button variant="secondary" onClick={onChooseFeatured}>
                                    Replace
                                </Button>
                                <Button variant="ghost" onClick={onRemoveFeatured}>
                                    Remove
                                </Button>
                            </div>
                        </div>
                    ) : (
                        <button
                            type="button"
                            onClick={onChooseFeatured}
                            className="flex aspect-video w-full flex-col items-center justify-center gap-2 rounded-md border border-dashed border-line-strong text-sm text-fg-secondary hover:border-accent hover:text-fg"
                        >
                            <ImagePlus className="size-5" aria-hidden />
                            Choose an image
                        </button>
                    )}
                    <p className="mt-2 text-xs text-fg-muted">Shown above the post and in link previews.</p>
                    <FieldError message={form.errors.featured_media_id} />
                </Section>
            )}

            {kind === 'post' ? (
                <PostMetadata form={form} categories={categories} tags={tags} prefix={prefix} />
            ) : (
                <Section title="Search preview">
                    <SearchPreview form={form} prefix={prefix} />
                </Section>
            )}

            {panels.map((panel) => (
                <PanelSection key={`${panel.plugin}/${panel.name}`} panel={panel} form={form} />
            ))}

            {post && urls.trash && !trashed && (
                <Section>
                    <NativeForm action={urls.trash} method="DELETE">
                        <button
                            type="submit"
                            className="inline-flex items-center gap-2 text-sm font-medium text-danger hover:underline"
                        >
                            <Trash2 className="size-4" aria-hidden />
                            Move to trash
                        </button>
                    </NativeForm>
                </Section>
            )}
        </div>
    );
}

/** A plugin's panel: its fields, saved with the post. The server checks them, and an error names its field. */
function PanelSection({ panel, form }: { panel: PluginPanel; form: Form }) {
    const errors = form.errors as Record<string, string | undefined>;

    return (
        <Section title={panel.title}>
            <p className="-mt-2 mb-3 text-xs text-fg-muted">{panel.plugin_name}</p>
            {panel.description && <p className="mb-3 text-sm text-fg-secondary">{panel.description}</p>}
            <div className="space-y-4">
                {panel.fields.map((field) => (
                    <PluginFieldInput
                        key={field.key}
                        field={field}
                        value={form.data.meta[panel.plugin]?.[field.key]}
                        error={errors[`meta.${panel.plugin}.${field.key}`]}
                        onChange={(value) =>
                            form.setData('meta', setPanelValue(form.data.meta, panel.plugin, field.key, value))
                        }
                    />
                ))}
            </div>
        </Section>
    );
}

function PostMetadata({
    form,
    categories,
    tags,
    prefix,
}: {
    form: Form;
    categories: Term[];
    tags: Term[];
    prefix: string;
}) {
    return (
        <>
            <Section title="Metadata & SEO">
                <label htmlFor="post-excerpt" className="mb-1.5 block text-sm text-fg-secondary">
                    Excerpt
                </label>
                <textarea
                    id="post-excerpt"
                    rows={4}
                    maxLength={1000}
                    value={form.data.excerpt}
                    onChange={(event) => form.setData('excerpt', event.target.value)}
                    placeholder="A short summary for search results"
                    className={controlClasses}
                />
                <FieldError message={form.errors.excerpt} />

                <p className="mt-4 mb-1.5 text-sm text-fg-secondary">Search preview</p>
                <SearchPreview form={form} prefix={prefix} />
            </Section>

            <Section title="Categories">
                <Chips
                    options={categories}
                    selected={form.data.category_ids}
                    onChange={(ids) => form.setData('category_ids', ids)}
                    empty="No categories yet."
                />
                <FieldError message={form.errors.category_ids} />
            </Section>

            <Section title="Tags">
                <Chips
                    options={tags}
                    selected={form.data.tag_ids}
                    onChange={(ids) => form.setData('tag_ids', ids)}
                    empty="No tags yet."
                />
                <label htmlFor="post-new-tags" className="mt-3 mb-1.5 block text-sm text-fg-secondary">
                    Add tags
                </label>
                <input
                    id="post-new-tags"
                    value={form.data.new_tags}
                    onChange={(event) => form.setData('new_tags', event.target.value)}
                    placeholder="rust, release notes"
                    className={controlClasses}
                />
                <p className="mt-1.5 text-xs text-fg-muted">Separate new tags with commas.</p>
                <FieldError message={form.errors.new_tags ?? form.errors.tag_ids} />
            </Section>
        </>
    );
}

function SearchPreview({ form, prefix }: { form: Form; prefix: string }) {
    return (
        <div className="space-y-0.5 rounded-md border border-line bg-canvas p-3">
            <p className="truncate text-sm font-medium text-success">{form.data.title || 'Untitled'}</p>
            <p className="truncate text-xs text-fg-muted">
                {prefix}
                {form.data.slug || 'from-the-title'}
            </p>
            <p className="line-clamp-3 text-xs text-fg-secondary">{summary(form.data.excerpt, form.data.content)}</p>
        </div>
    );
}

function Publication({ post, urls, dirty, trashed }: { post: Entry; urls: Urls; dirty: boolean; trashed: boolean }) {
    const errors = usePage<{ errors: Record<string, string> }>().props.errors;
    const timezone = useSiteTimezone();
    const [publishAt, setPublishAt] = useState('');

    if (!urls.publication || trashed) return null;

    const publication = urls.publication;

    if (post.status !== 'draft') {
        return (
            <div className="space-y-3">
                <p className="text-sm text-fg-secondary">
                    {post.status === 'scheduled' ? 'Goes live on ' : 'Published on '}
                    <time dateTime={post.published_at ?? undefined} className="text-fg">
                        {post.published_label}
                    </time>
                    .
                </p>
                <Button
                    variant="secondary"
                    className="w-full"
                    onClick={() => router.delete(publication, { preserveScroll: true })}
                >
                    {post.status === 'scheduled' ? 'Cancel schedule' : 'Unpublish'}
                </Button>
            </div>
        );
    }

    return (
        <div className="space-y-3">
            <div>
                <label htmlFor="post-publish-at" className="mb-1.5 block text-sm text-fg-secondary">
                    Schedule / publish date
                </label>
                <input
                    id="post-publish-at"
                    type="datetime-local"
                    value={publishAt}
                    onChange={(event) => setPublishAt(event.target.value)}
                    className={controlClasses}
                />
                <p className="mt-1.5 text-xs text-fg-muted">
                    Leave empty to publish now. Times are in {timezone.replace(/_/g, ' ')}.
                </p>
                <FieldError message={errors.publish_at} />
            </div>
            <Button
                className="w-full"
                disabled={dirty}
                title={dirty ? 'Save your changes first' : undefined}
                onClick={() => router.post(publication, { publish_at: publishAt || null }, { preserveScroll: true })}
            >
                {publishAt ? 'Schedule' : 'Publish now'}
            </Button>
            {dirty && <p className="text-xs text-fg-muted">Save your changes before publishing.</p>}
        </div>
    );
}

function Section({ title, children }: { title?: string; children: ReactNode }) {
    return (
        <section className="px-5 py-5">
            {title && <h2 className="mb-3 text-sm font-semibold text-fg">{title}</h2>}
            {children}
        </section>
    );
}

function Chips({
    options,
    selected,
    onChange,
    empty,
}: {
    options: Term[];
    selected: number[];
    onChange: (ids: number[]) => void;
    empty: string;
}) {
    if (options.length === 0) return <p className="text-sm text-fg-muted">{empty}</p>;

    return (
        <div className="flex flex-wrap gap-1.5">
            {options.map((option) => {
                const active = selected.includes(option.id);

                return (
                    <button
                        key={option.id}
                        type="button"
                        aria-pressed={active}
                        onClick={() =>
                            onChange(active ? selected.filter((id) => id !== option.id) : [...selected, option.id])
                        }
                        className="rounded-md border border-line-strong px-2 py-1 text-xs text-fg-secondary hover:bg-elevated aria-pressed:border-accent-fg/40 aria-pressed:bg-accent-subtle aria-pressed:text-accent-fg"
                    >
                        {option.name}
                    </button>
                );
            })}
        </div>
    );
}

function CopyButton({ text }: { text: string }) {
    const [copied, setCopied] = useState(false);

    return (
        <button
            type="button"
            title="Copy the address"
            aria-label="Copy the address"
            onClick={() => {
                void navigator.clipboard.writeText(text).then(() => {
                    setCopied(true);
                    setTimeout(() => setCopied(false), 1500);
                });
            }}
            className="rounded p-1.5 text-fg-muted hover:bg-elevated hover:text-fg"
        >
            {copied ? <Check className="size-4 text-success" aria-hidden /> : <Copy className="size-4" aria-hidden />}
        </button>
    );
}

/** Renders the Markdown on the server, debounced, whenever the preview is visible... */
function usePreview(content: BlockDocument, url: string, enabled: boolean) {
    const [html, setHtml] = useState<string | null>(null);
    const [failed, setFailed] = useState(false);
    const latest = useRef(0);

    useEffect(() => {
        if (!enabled) return;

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
                    body: JSON.stringify({ content }),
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
        }, 300);

        return () => clearTimeout(timer);
    }, [content, url, enabled]);

    return { html, failed };
}

function useSaveShortcut(save: () => void) {
    const saveRef = useRef(save);
    saveRef.current = save;

    useEffect(() => {
        function onKeyDown(event: KeyboardEvent) {
            if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 's') {
                event.preventDefault();
                saveRef.current();
            }
        }

        window.addEventListener('keydown', onKeyDown);

        return () => window.removeEventListener('keydown', onKeyDown);
    }, []);
}

function useLeaveWarning(dirty: boolean) {
    useEffect(() => {
        if (!dirty) return;

        function onBeforeUnload(event: BeforeUnloadEvent) {
            event.preventDefault();
        }

        window.addEventListener('beforeunload', onBeforeUnload);

        return () => window.removeEventListener('beforeunload', onBeforeUnload);
    }, [dirty]);
}

function useRelativeTime(iso: string | null) {
    const [now, setNow] = useState(() => Date.now());

    useEffect(() => {
        const timer = setInterval(() => setNow(Date.now()), 30_000);

        return () => clearInterval(timer);
    }, []);

    return useMemo(() => {
        if (!iso) return null;

        const seconds = Math.round((new Date(iso).getTime() - now) / 1000);
        const format = new Intl.RelativeTimeFormat('en', { numeric: 'auto' });
        const units: [Intl.RelativeTimeFormatUnit, number][] = [
            ['day', 86_400],
            ['hour', 3_600],
            ['minute', 60],
        ];

        for (const [unit, size] of units) {
            if (Math.abs(seconds) >= size) return format.format(Math.round(seconds / size), unit);
        }

        return 'just now';
    }, [iso, now]);
}

/** The site's time zone from the settings, which the publish date field is read in... */
function useSiteTimezone() {
    return usePage<{ timezone: string }>().props.timezone;
}

/** A rough plain-text version for the search preview; the site builds the real one on the server... */
function summary(excerpt: string, content: BlockDocument) {
    const text = excerpt.trim().split(/\s+/).filter(Boolean).join(' ') || documentText(content);

    return text.length > 160 ? `${text.slice(0, 160).trimEnd()}…` : text || 'The start of the text appears here.';
}

import { ChevronRight, FileText, Folder, Upload, X } from 'lucide-react';
import { useCallback, useEffect, useRef, useState } from 'react';
import type { ChangeEvent } from 'react';

import { Button, controlClasses } from '@/components/ui';

interface FolderEntry {
    id: number;
    name: string;
}

/** A library file as the server describes it; `src` is the address to put into content, without the site's origin... */
export interface FileEntry {
    id: number;
    filename: string;
    path: string;
    mime_type: string;
    is_image: boolean;
    width: number | null;
    height: number | null;
    thumb_url: string;
    src: string;
}

interface Library {
    folder: FolderEntry | null;
    breadcrumbs: FolderEntry[];
    folders: FolderEntry[];
    files: FileEntry[];
    next_page: number | null;
}

interface Props {
    /** The library's JSON address; uploads go to the same address... */
    url: string;
    open: boolean;
    title: string;
    confirmLabel: string;
    /** Offer only images, as for a featured image... */
    imagesOnly?: boolean;
    /** Ask for the alternative text that goes with an inserted image... */
    askAlt?: boolean;
    onChoose: (file: FileEntry, alt: string) => void;
    onClose: () => void;
}

function csrfToken() {
    return document.querySelector<HTMLMetaElement>('meta[name="csrf-token"]')?.content ?? '';
}

export function MediaPicker({
    url,
    open,
    title,
    confirmLabel,
    imagesOnly = false,
    askAlt = false,
    onChoose,
    onClose,
}: Props) {
    const dialog = useRef<HTMLDialogElement>(null);
    const [folder, setFolder] = useState<number | null>(null);
    const [search, setSearch] = useState('');
    const [library, setLibrary] = useState<Library | null>(null);
    const [loading, setLoading] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const [selected, setSelected] = useState<FileEntry | null>(null);
    const [alt, setAlt] = useState('');
    const [uploading, setUploading] = useState(false);
    const latest = useRef(0);

    const load = useCallback(
        async (page: number) => {
            const request = ++latest.current;
            const query = new URLSearchParams({ page: String(page) });
            if (folder !== null) query.set('folder', String(folder));
            if (search.trim()) query.set('search', search.trim());
            if (imagesOnly) query.set('images', 'true');

            setLoading(true);
            try {
                const response = await fetch(`${url}?${query}`, { headers: { Accept: 'application/json' } });
                if (!response.ok) throw new Error(`The library answered ${response.status}`);

                const next = (await response.json()) as Library;
                if (request !== latest.current) return;

                setLibrary((current) =>
                    page > 1 && current ? { ...next, files: [...current.files, ...next.files] } : next,
                );
                setError(null);
            } catch {
                if (request === latest.current) setError('The media library could not be loaded.');
            } finally {
                if (request === latest.current) setLoading(false);
            }
        },
        [url, folder, search, imagesOnly],
    );

    useEffect(() => {
        const element = dialog.current;
        if (!element) return;

        if (open && !element.open) element.showModal();
        if (!open && element.open) element.close();
    }, [open]);

    useEffect(() => {
        if (!open) return;

        const timer = setTimeout(() => void load(1), search ? 300 : 0);

        return () => clearTimeout(timer);
    }, [open, load, search]);

    useEffect(() => {
        if (!open) {
            setSelected(null);
            setAlt('');
        }
    }, [open]);

    async function upload(event: ChangeEvent<HTMLInputElement>) {
        const files = Array.from(event.target.files ?? []);
        event.target.value = '';
        if (files.length === 0) return;

        const body = new FormData();
        files.forEach((file) => body.append('files[]', file));
        if (folder !== null) body.append('folder_id', String(folder));

        setUploading(true);
        try {
            const response = await fetch(url, {
                method: 'POST',
                headers: { Accept: 'application/json', 'X-CSRF-TOKEN': csrfToken() },
                body,
            });

            if (response.status === 422) {
                const answer = (await response.json()) as { errors?: Record<string, string[] | string> };
                const message = Object.values(answer.errors ?? {}).flat()[0];
                setError(message ?? 'These files could not be uploaded.');
                return;
            }
            if (!response.ok) throw new Error(`The upload answered ${response.status}`);

            const uploaded = (await response.json()) as FileEntry[];
            setSearch('');
            await load(1);
            const first = uploaded.find((file) => !imagesOnly || file.is_image);
            if (first) setSelected(first);
            setError(null);
        } catch {
            setError('The upload failed. Try again, or use the media library.');
        } finally {
            setUploading(false);
        }
    }

    function openFolder(id: number | null) {
        setSearch('');
        setSelected(null);
        setFolder(id);
    }

    return (
        <dialog
            ref={dialog}
            onClose={onClose}
            aria-label={title}
            className="m-auto h-[85vh] w-full max-w-5xl rounded-xl border border-line bg-surface p-0 text-fg shadow-xl backdrop:bg-black/50"
        >
            <div className="flex h-full flex-col">
                <header className="flex items-center gap-3 border-b border-line px-5 py-3.5">
                    <h2 className="text-base font-semibold">{title}</h2>
                    <button
                        type="button"
                        onClick={onClose}
                        aria-label="Close"
                        className="ml-auto rounded-md p-1.5 text-fg-muted hover:bg-elevated hover:text-fg"
                    >
                        <X className="size-4" aria-hidden />
                    </button>
                </header>

                <div className="flex flex-wrap items-center gap-3 border-b border-line px-5 py-3">
                    <nav aria-label="Folders" className="flex min-w-0 flex-1 flex-wrap items-center gap-1 text-sm">
                        <button
                            type="button"
                            onClick={() => openFolder(null)}
                            className="text-fg-secondary hover:text-fg"
                        >
                            Media
                        </button>
                        {library?.breadcrumbs.map((crumb) => (
                            <span key={crumb.id} className="inline-flex items-center gap-1">
                                <ChevronRight className="size-3.5 text-fg-muted" aria-hidden />
                                <button
                                    type="button"
                                    onClick={() => openFolder(crumb.id)}
                                    className="text-fg-secondary hover:text-fg"
                                >
                                    {crumb.name}
                                </button>
                            </span>
                        ))}
                    </nav>
                    <input
                        type="search"
                        value={search}
                        onChange={(event) => setSearch(event.target.value)}
                        placeholder="Search all files"
                        aria-label="Search all files"
                        className={`${controlClasses} max-w-60`}
                    />
                    <label className="inline-flex cursor-pointer items-center gap-2 rounded-md border border-line-strong px-3 py-2 text-sm font-medium hover:bg-elevated">
                        <Upload className="size-4" aria-hidden />
                        {uploading ? 'Uploading…' : 'Upload'}
                        <input
                            type="file"
                            multiple
                            className="sr-only"
                            disabled={uploading}
                            accept={
                                imagesOnly
                                    ? 'image/jpeg,image/png,image/gif,image/webp,image/svg+xml'
                                    : 'image/jpeg,image/png,image/gif,image/webp,image/svg+xml,application/pdf'
                            }
                            onChange={(event) => void upload(event)}
                        />
                    </label>
                </div>

                {error && (
                    <p role="alert" className="border-b border-danger/30 bg-danger/10 px-5 py-2 text-sm text-danger">
                        {error}
                    </p>
                )}

                <div className="min-h-0 flex-1 overflow-y-auto px-5 py-4">
                    {library && library.folders.length > 0 && (
                        <ul className="mb-4 grid grid-cols-2 gap-2 sm:grid-cols-4 lg:grid-cols-6">
                            {library.folders.map((child) => (
                                <li key={child.id}>
                                    <button
                                        type="button"
                                        onClick={() => openFolder(child.id)}
                                        className="flex w-full items-center gap-2 rounded-lg border border-line px-3 py-2.5 text-left text-sm font-medium hover:border-line-strong hover:bg-elevated"
                                    >
                                        <Folder className="size-4 shrink-0 text-accent-fg" aria-hidden />
                                        <span className="truncate">{child.name}</span>
                                    </button>
                                </li>
                            ))}
                        </ul>
                    )}

                    {library && library.files.length === 0 && !loading && (
                        <p className="py-12 text-center text-sm text-fg-secondary">
                            {search ? 'No files match this search.' : 'No files here yet. Upload some.'}
                        </p>
                    )}

                    <ul className="grid grid-cols-3 gap-3 sm:grid-cols-4 lg:grid-cols-6">
                        {library?.files.map((file) => (
                            <li key={file.id}>
                                <button
                                    type="button"
                                    aria-pressed={selected?.id === file.id}
                                    onClick={() => setSelected(file)}
                                    onDoubleClick={() => onChoose(file, alt)}
                                    title={search ? `/media/${file.path}` : file.filename}
                                    className="group block w-full overflow-hidden rounded-lg border border-line text-left hover:border-line-strong aria-pressed:border-accent aria-pressed:ring-2 aria-pressed:ring-accent/40"
                                >
                                    <span className="flex aspect-square items-center justify-center bg-canvas">
                                        {file.is_image ? (
                                            <img
                                                src={file.thumb_url}
                                                alt=""
                                                loading="lazy"
                                                className="size-full object-cover"
                                            />
                                        ) : (
                                            <FileText className="size-6 text-fg-muted" aria-hidden />
                                        )}
                                    </span>
                                    <span className="block truncate px-2 py-1.5 text-xs text-fg-secondary">
                                        {file.filename}
                                    </span>
                                </button>
                            </li>
                        ))}
                    </ul>

                    {library?.next_page && (
                        <div className="mt-4 text-center">
                            <Button
                                variant="secondary"
                                disabled={loading}
                                onClick={() => void load(library.next_page!)}
                            >
                                {loading ? 'Loading…' : 'Load more'}
                            </Button>
                        </div>
                    )}
                    {!library && loading && <p className="py-12 text-center text-sm text-fg-muted">Loading…</p>}
                </div>

                <footer className="flex flex-wrap items-end gap-4 border-t border-line px-5 py-3.5">
                    <div className="min-w-0 flex-1 text-sm">
                        {selected ? (
                            <>
                                <p className="truncate font-medium">{selected.filename}</p>
                                <p className="truncate text-xs text-fg-muted">
                                    {selected.src}
                                    {selected.width ? ` · ${selected.width}×${selected.height}` : ''}
                                </p>
                            </>
                        ) : (
                            <p className="text-fg-muted">Choose a file, or upload one.</p>
                        )}
                    </div>
                    {askAlt && selected?.is_image && (
                        <div className="w-full max-w-xs">
                            <label htmlFor="media-alt" className="mb-1 block text-xs text-fg-secondary">
                                Alternative text
                            </label>
                            <input
                                id="media-alt"
                                value={alt}
                                onChange={(event) => setAlt(event.target.value)}
                                placeholder="What the image shows"
                                className={controlClasses}
                            />
                        </div>
                    )}
                    <Button variant="secondary" onClick={onClose}>
                        Cancel
                    </Button>
                    <Button disabled={!selected} onClick={() => selected && onChoose(selected, alt)}>
                        {confirmLabel}
                    </Button>
                </footer>
            </div>
        </dialog>
    );
}

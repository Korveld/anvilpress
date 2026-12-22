import { useId } from 'react';

import type { PluginField } from '@/blocks/plugins';
import type { FieldValue } from '@/blocks/types';
import { FieldError, controlClasses } from '@/components/ui';

/** The control for a field a plugin's manifest declares, in its blocks' forms and its panels. */
export function PluginFieldInput({
    field,
    value,
    error,
    onChange,
}: {
    field: PluginField;
    value: FieldValue | undefined;
    /** What the server said is wrong with the value... */
    error?: string;
    onChange: (value: FieldValue) => void;
}) {
    const id = useId();
    const hint = field.description ? <p className="mt-1 text-xs text-fg-muted">{field.description}</p> : null;
    const message = error ? (
        <div id={`${id}-error`}>
            <FieldError message={error} />
        </div>
    ) : null;
    const described = error ? { 'aria-invalid': true, 'aria-describedby': `${id}-error` } : {};

    if (field.type === 'boolean') {
        return (
            <div className="flex items-start gap-2 sm:col-span-2">
                <input
                    id={id}
                    {...described}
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
                    {message}
                </div>
            </div>
        );
    }

    let control;
    if (field.type === 'select') {
        control = (
            <select
                id={id}
                {...described}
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
                {...described}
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
                {...described}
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
                {...described}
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
            {message}
        </div>
    );
}

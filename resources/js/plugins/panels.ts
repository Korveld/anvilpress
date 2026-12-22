import type { PluginField } from '@/blocks/plugins';
import type { FieldValue } from '@/blocks/types';

/** A plugin's panel beside a post or a page, as the server describes it (`plugins::meta::EditorPanel`). */
export interface PluginPanel {
    plugin: string;
    plugin_name: string;
    name: string;
    title: string;
    description: string;
    fields: PluginField[];
    values: Record<string, FieldValue>;
}

/** What the panels hold, by plugin and field, as the form sends it. */
export type PanelValues = Record<string, Record<string, FieldValue>>;

/** Every field of every panel with its value; an empty one is `null`, which the server reads as "forget it". */
export function panelValues(panels: PluginPanel[]): PanelValues {
    const values: PanelValues = {};
    for (const panel of panels) {
        const own = (values[panel.plugin] ??= {});
        for (const field of panel.fields) own[field.key] = panel.values[field.key] ?? null;
    }

    return values;
}

export function setPanelValue(values: PanelValues, plugin: string, key: string, value: FieldValue): PanelValues {
    return { ...values, [plugin]: { ...values[plugin], [key]: value } };
}

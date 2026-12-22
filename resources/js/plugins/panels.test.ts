import { describe, expect, it } from 'vite-plus/test';

import type { PluginField } from '@/blocks/plugins';
import { panelValues, setPanelValue } from '@/plugins/panels';
import type { PluginPanel } from '@/plugins/panels';

const panel = (plugin: string, keys: string[], values: PluginPanel['values']): PluginPanel => ({
    plugin,
    plugin_name: plugin,
    name: keys.join('_'),
    title: 'Panel',
    description: '',
    fields: keys.map((key) => ({ key }) as PluginField),
    values,
});

describe('plugin panels', () => {
    it('gather the values of a plugin from all of its panels', () => {
        const panels = [
            panel('seo', ['title', 'hidden'], { title: 'Hi' }),
            panel('mood', ['title'], { title: 'Calm' }),
            panel('seo', ['score'], { score: 0 }),
        ];

        expect(panelValues(panels)).toEqual({
            seo: { title: 'Hi', hidden: null, score: 0 },
            mood: { title: 'Calm' },
        });
    });

    it('change one value and leave the rest as they were', () => {
        const before = { seo: { title: 'Hi', score: 1 }, mood: { title: 'Calm' } };
        const after = setPanelValue(before, 'seo', 'title', 'Hello');

        expect(after).toEqual({ seo: { title: 'Hello', score: 1 }, mood: { title: 'Calm' } });
        expect(before.seo.title).toBe('Hi');
        expect(after.mood).toBe(before.mood);
    });
});

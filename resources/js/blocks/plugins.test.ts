import { describe, expect, it } from 'vite-plus/test';

import '@/blocks/library';
import { registerPluginBlocks } from '@/blocks/plugins';
import { insertItems } from '@/blocks/registry';

describe("plugins' blocks", () => {
    it('are offered in the block menu, one entry per block, with their defaults', () => {
        expect(insertItems().map((item) => item.name)).not.toContain('plugin');

        registerPluginBlocks({
            plugins: { toc: 'Table of contents' },
            available: [
                {
                    plugin: 'toc',
                    plugin_name: 'Table of contents',
                    name: 'contents',
                    title: 'Contents',
                    description: '',
                    icon: 'list',
                    keywords: ['headings'],
                    fields: [
                        {
                            key: 'depth',
                            label: 'Depth',
                            type: 'number',
                            description: '',
                            default: 3,
                            required: false,
                            max_length: null,
                            min: 2,
                            max: 4,
                            options: [],
                        },
                        {
                            key: 'title',
                            label: 'Title',
                            type: 'string',
                            description: '',
                            default: null,
                            required: false,
                            max_length: null,
                            min: null,
                            max: null,
                            options: [],
                        },
                    ],
                },
            ],
        });

        const [item] = insertItems('headings');
        expect(item.name).toBe('toc/contents');
        expect(item.make()).toEqual({ type: 'plugin', data: { plugin: 'toc', name: 'contents', attrs: { depth: 3 } } });
        expect(insertItems('table of')[0].name).toBe('toc/contents');

        registerPluginBlocks({ plugins: {}, available: [] });
        expect(insertItems('headings')).toEqual([]);
    });
});

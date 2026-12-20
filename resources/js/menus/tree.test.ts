import { describe, expect, it } from 'vitest';

import { indent, isValid, moveDown, moveTo, moveUp, outdent, remove } from './tree';

type Item = { name: string; depth: number };

/** Items from `"A", " B", "  C"`: the leading spaces are the depth. */
function menu(...lines: string[]): Item[] {
    return lines.map((line) => ({ name: line.trim(), depth: line.length - line.trimStart().length }));
}

function lines(items: Item[] | null): string[] | null {
    return items && items.map((item) => ' '.repeat(item.depth) + item.name);
}

describe('menu trees', () => {
    it('checks the nesting', () => {
        expect(isValid(menu('A', ' B', '  C', 'D'))).toBe(true);
        expect(isValid(menu(' A'))).toBe(false);
        expect(isValid(menu('A', '  B'))).toBe(false);
        expect(isValid(menu('A', ' B', '  C', '   D'))).toBe(false);
    });

    it('moves an item with its subtree past its siblings', () => {
        const items = menu('A', ' A1', 'B', 'C');

        expect(lines(moveUp(items, 2))).toEqual(['B', 'A', ' A1', 'C']);
        expect(lines(moveDown(items, 0))).toEqual(['B', 'A', ' A1', 'C']);
        expect(moveUp(items, 0)).toBeNull();
        expect(moveUp(items, 1)).toBeNull();
        expect(moveDown(items, 3)).toBeNull();
        expect(moveDown(items, 1)).toBeNull();
    });

    it('nests an item under the sibling before it, three levels deep at most', () => {
        expect(lines(indent(menu('A', 'B', ' B1'), 1))).toEqual(['A', ' B', '  B1']);
        expect(lines(indent(menu('A', ' A1', 'B'), 2))).toEqual(['A', ' A1', ' B']);
        expect(indent(menu('A', 'B'), 0)).toBeNull();
        expect(indent(menu('A', ' B', ' C', '  C1'), 2)).toBeNull();
    });

    it('takes an item out to just after its parent', () => {
        expect(lines(outdent(menu('A', ' A1', '  X', ' A2', 'B'), 1))).toEqual(['A', ' A2', 'A1', ' X', 'B']);
        expect(outdent(menu('A'), 0)).toBeNull();
    });

    it('keeps the items under a removed one', () => {
        expect(lines(remove(menu('A', ' B', '  C', 'D'), 1))).toEqual(['A', ' C', 'D']);
        expect(lines(remove(menu('A', ' B'), 0))).toEqual(['B']);
    });

    it('drops an item before, after or inside another', () => {
        const items = menu('A', ' A1', 'B', 'C');

        expect(lines(moveTo(items, 3, 0, 'before'))).toEqual(['C', 'A', ' A1', 'B']);
        expect(lines(moveTo(items, 0, 3, 'after'))).toEqual(['B', 'C', 'A', ' A1']);
        expect(lines(moveTo(items, 3, 0, 'inside'))).toEqual(['A', ' A1', ' C', 'B']);
        expect(lines(moveTo(items, 0, 2, 'inside'))).toEqual(['B', ' A', '  A1', 'C']);
        expect(moveTo(items, 0, 1, 'after')).toBeNull();
        expect(moveTo(menu('A', ' A1', '  A2', 'B', ' B1'), 3, 2, 'inside')).toBeNull();
    });
});

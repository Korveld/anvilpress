// The numbers come from the plugin's own `year` action, over the bridge: a page in a frame has no network...
import { connect } from './anvilpress-ui.js';

const find = (id) => document.getElementById(id);
const numbers = new Intl.NumberFormat('en');
const monthName = (index, style) =>
    new Intl.DateTimeFormat('en', { month: style, timeZone: 'UTC' }).format(new Date(Date.UTC(2000, index)));
const counted = (count, noun) => `${numbers.format(count)} ${noun}${count === 1 ? '' : 's'}`;

function element(tag, properties = {}, ...children) {
    const created = Object.assign(document.createElement(tag), properties);
    created.append(...children);
    return created;
}

/** The axis: whole numbers in up to five even steps that hold `highest`. */
function scale(highest) {
    const rough = Math.max(highest, 1) / 4;
    const magnitude = 10 ** Math.floor(Math.log10(rough));
    const step = Math.max(1, [1, 2, 5, 10].find((factor) => factor * magnitude >= rough) * magnitude);
    const steps = Math.ceil(Math.max(highest, 1) / step);
    return Array.from({ length: steps + 1 }, (_, index) => index * step);
}

function draw({ year, months, goal }) {
    const ticks = scale(Math.max(goal ?? 0, ...months.map(({ posts }) => posts)));
    const height = (value) => `${(value / ticks.at(-1)) * 100}%`;

    find('title').textContent = `Posts by month, ${year}`;
    find('grid').replaceChildren(
        ...ticks.map((tick) => {
            const line = element('div', { className: 'tick' }, element('span', {}, numbers.format(tick)));
            line.style.bottom = height(tick);
            return line;
        }),
    );
    find('columns').replaceChildren(
        ...months.map(({ posts, words }, index) => {
            const label = `${monthName(index, 'long')}: ${counted(posts, 'post')}, ${counted(words, 'word')}`;
            const bar = element('span', { className: 'bar' });
            bar.style.height = height(posts);
            const name = element('span', { className: 'name' }, monthName(index, 'narrow'));
            const button = element('button', { type: 'button', ariaLabel: label }, bar, name);
            const show = () => showTooltip(button, label, height(posts));
            button.addEventListener('pointerenter', show);
            button.addEventListener('focus', show);
            button.addEventListener('pointerleave', hideTooltip);
            button.addEventListener('blur', hideTooltip);
            return element('li', {}, button);
        }),
    );
    find('goal').hidden = !goal;
    if (goal) {
        find('goal').style.bottom = height(goal);
        find('goal').replaceChildren(element('span', {}, `Goal: ${numbers.format(goal)}`));
    }
    find('rows').replaceChildren(
        ...months.map(({ posts, words }, index) =>
            element(
                'tr',
                {},
                element('th', { scope: 'row' }, monthName(index, 'long')),
                element('td', {}, numbers.format(posts)),
                element('td', {}, numbers.format(words)),
            ),
        ),
    );
}

/** Above the bar, and inside the plot at both ends. */
function showTooltip(button, text, bottom) {
    const tooltip = find('tooltip');
    tooltip.textContent = text;
    tooltip.hidden = false;
    const middle = button.parentElement.offsetLeft + button.offsetWidth / 2 - tooltip.offsetWidth / 2;
    const last = find('plot').clientWidth - tooltip.offsetWidth;
    tooltip.style.left = `${Math.max(0, Math.min(middle, last))}px`;
    tooltip.style.bottom = `calc(${bottom} + 0.5rem)`;
}

function hideTooltip() {
    find('tooltip').hidden = true;
}

async function load(admin, year) {
    try {
        const answer = await admin.call('year', year ? { year } : {});
        const empty = answer.year === null;
        find('message').textContent = empty ? 'No published posts counted yet.' : '';
        find('message').hidden = !empty;
        find('chart').hidden = empty;
        find('years').hidden = empty;
        if (empty) return;
        find('year').replaceChildren(
            ...answer.years.map((value) =>
                element('option', { value, selected: value === answer.year }, String(value)),
            ),
        );
        draw(answer);
    } catch (error) {
        find('message').textContent = error.message;
        find('message').hidden = false;
    }
}

const admin = await connect();
find('year').addEventListener('change', ({ target }) => load(admin, Number(target.value)));
await load(admin);

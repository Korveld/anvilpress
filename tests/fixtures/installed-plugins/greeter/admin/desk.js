import { connect } from './anvilpress-ui.js';

const admin = await connect();
const $ = (selector) => document.querySelector(selector);

$('#count').textContent = (await admin.call('count')).greetings.join(', ');

$('form').addEventListener('submit', async (event) => {
    event.preventDefault();
    $('#error').textContent = '';
    try {
        await admin.call('greet', { name: event.target.elements.name.value });
    } catch (error) {
        $('#error').textContent = error.errors.name ?? error.message;
    }
});
$('#wave').addEventListener('click', () => admin.notify('Hello, <b>admin</b>.'));
$('#grow').addEventListener('click', () => ($('#more').hidden = false));
$('#leave').addEventListener('click', () => admin.navigate({ admin: '/admin/../blog' }));
$('#posts').addEventListener('click', () => admin.navigate({ admin: '/admin/posts?status=draft' }));

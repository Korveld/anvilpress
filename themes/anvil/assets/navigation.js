// The main menu on narrow screens: a button shows and hides it. Without this script the menu stays open, so the
// links work everywhere.
for (const nav of document.querySelectorAll('.site-nav')) {
    const button = nav.querySelector('.site-nav-toggle');
    if (!button) continue;

    const toggle = (open) => {
        button.setAttribute('aria-expanded', String(open));
        nav.classList.toggle('is-open', open);
    };

    nav.classList.add('has-toggle');
    button.hidden = false;
    button.addEventListener('click', () => toggle(button.getAttribute('aria-expanded') !== 'true'));
    nav.addEventListener('keydown', (event) => {
        if (event.key === 'Escape' && nav.classList.contains('is-open')) {
            toggle(false);
            button.focus();
        }
    });
}

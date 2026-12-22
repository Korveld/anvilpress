# @anvilpress/plugin-ui

What a plugin's own page in the AnvilPress admin talks to the admin with. The page runs in a sandboxed frame, without
cookies, network or a way into the admin; this file sends its messages.

Copy `anvilpress-ui.js` into the plugin's `admin/` folder (with `anvilpress-ui.d.ts` for TypeScript), or let a bundler
take it from here. It has no dependencies.

```js
import { connect } from './anvilpress-ui.js';

const admin = await connect();
const months = await admin.call('months', { year: 2026 });
```

"Pages with your own scripts" in `docs/plugins.md` describes the rest.

MIT OR Apache-2.0, so a plugin that includes it may be under any license.

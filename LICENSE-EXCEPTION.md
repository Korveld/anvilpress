# AnvilPress Plugin and Theme Exception

AnvilPress is licensed under the GNU Affero General Public License, version 3
or (at your option) any later version (see [LICENSE](LICENSE)). This file
grants an additional permission under section 7 of that license.

## Additional permission under GNU AGPL version 3 section 7

As a special exception, the copyright holders of AnvilPress give you
permission to create, use, modify, distribute and convey Plugins and Themes
under terms of your choice, including proprietary terms, without those
Plugins and Themes becoming subject to the GNU AGPL, provided that they
interact with AnvilPress only through its Public Extension Interfaces.

For the purposes of this exception:

- **Plugin** means a separate work, such as a WebAssembly module, that is
  loaded by AnvilPress through its plugin host and declares itself in a plugin
  manifest.
- **Theme** means a separate set of templates, styles, scripts, images and
  other assets that AnvilPress renders or serves to present a site.
- **Public Extension Interfaces** means the interfaces that AnvilPress
  documents for use by Plugins and Themes: the plugin manifest format, the
  functions that Plugins export, the host functions, hooks and events exposed
  to Plugins, the user interface components that Plugins describe and
  AnvilPress draws, the message bridge between AnvilPress and a Plugin's own
  pages shown in a frame, the data exchanged through any of these, the
  template context, functions and filters exposed to Themes, and the public
  HTTP API.

This exception does not cover:

- AnvilPress itself or any modified version of it. Such versions remain
  subject to the GNU AGPL in full, including section 13 (Remote Network
  Interaction).
- Code copied from AnvilPress into a Plugin or Theme, other than interface
  definitions that are necessary to use the Public Extension Interfaces.

If you modify AnvilPress, you may extend this exception to your version, but
you are not obligated to do so. If you do not wish to do so, delete this
exception from your version.

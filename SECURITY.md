# Security policy

## Supported versions

AnvilPress is in early development (0.0.x) and isn't ready for production use yet. Security fixes go into the
version under development and ship with its next release; older 0.0.x releases don't get backports.

| Version | Supported |
| --- | --- |
| The development branch (`0.0.x`, newest) | ✅ |
| The latest release on `main` | ✅ until the next release |
| Older releases | ❌ |

Once AnvilPress reaches 0.1.0, this table will say how long each minor version gets fixes.

## Reporting a vulnerability

Please don't open a public issue, pull request or discussion for a vulnerability.

Report it privately through GitHub instead: on the repository's **Security** tab, choose **Report a vulnerability**
([direct link](https://github.com/Korveld/anvilpress/security/advisories/new)). Only the maintainers see the report.

A useful report says:

- which version or commit you tested,
- what an attacker can do, and what they need first (an account? which role?),
- the steps or a request that shows it, and
- anything you know about a fix.

## What happens next

- **Within 7 days**: a reply that the report arrived, and whether we can reproduce it.
- **Within 30 days**: an assessment of its severity, and a plan for the fix.
- **Within 90 days** of the report: a fixed release, published together with a GitHub security advisory. If a fix
  needs longer, we'll say why and agree on a new date with you.

We credit reporters in the advisory unless you'd rather stay anonymous. Please give us the time above before you
disclose the issue publicly.

## Scope

In scope: AnvilPress itself, this repository's code, and the base theme `anvil`.

Out of scope: themes and plugins from other authors, vulnerabilities in a dependency that AnvilPress doesn't make
reachable (report those to the dependency; we'll update once a fix is out), and attacks that need an admin account,
since admins are trusted to manage the site, its users and its themes.

What AnvilPress does by default, and what to set up on a production server, is in
[docs/security.md](docs/security.md).

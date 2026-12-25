# Security policy

## Reporting a vulnerability

Please report security problems privately, not in a public issue: open the repository's **Security** tab and choose **Report a vulnerability**. Reports in English or Chinese are both fine.

Useful details: the Tidyclick version (Settings shows it), your Windows version, what an attacker could do, and the steps to reproduce it.

## What counts

Tidyclick changes the registry and can run with administrator rights, so these are in scope:

- Tidyclick writing registry keys or files it shouldn't, or failing to record a change so that it can't be undone
- A way to make Tidyclick run code, open a file or open a URL that the user didn't choose
- Problems with administrator rights, including editing another account's menus
- The update check: it only asks `api.github.com` for the latest release and only opens release pages of this repository

## Supported versions

Only the latest release gets security fixes.

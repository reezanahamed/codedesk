# Security

## Report a problem

Please **don't** open a public issue for a security problem. Report it privately on GitHub:
the repository's **Security** tab → **Report a vulnerability**. Only the maintainer can read it.

Helpful to include: what can go wrong, the steps to show it, and the CodeDesk version
(at the bottom of the Settings list, or in the name of the file you installed).

You get an answer within a week. When it is fixed, the release notes thank you, unless you
prefer not to be named.

## Supported versions

Only the newest release gets security fixes. CodeDesk updates itself, so most people have it.

## What CodeDesk does to stay safe

- Updates are signed; the app installs only files signed with the project's key.
- SSH checks the server's key (`known_hosts`) and stops when it changed. Passwords and
  passphrases are saved only if you ask, and only in the system keychain.
- The helper on servers runs as your user and needs no root.
- The app sends no data about you or your work anywhere.

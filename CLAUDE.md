# Working on Ream

## Documentation is part of every change

- A PR that changes what users see or can do also updates, in the same PR, everything it affects: `README.md`, `docs/guide.md`, the guides in `docs/how-to/`, and `docs/security.md`. A PR without such a change says "No documentation needed" in its description, with the reason.
- A new feature that people have to learn gets its own how-to guide, or a section in an existing one, linked from `docs/how-to/README.md`.
- The README stays short: what Ream is, its main features, installing, and links. Details belong in the docs.
- Documentation describes only what works. Every step is checked against the app or the code. Limits are stated openly.
- Names of menus, buttons and settings match the interface text exactly, as in the `tr!` strings.
- Pictures are real screenshots of the current app, never mock-ups, and are replaced when the interface changes.
- Never commit, quote or link to `PLAN.md` or `PROGRESS.md`. They are kept out of Git on purpose.

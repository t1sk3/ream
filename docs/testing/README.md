# Testing by hand

The automatic tests cover most of Ream. These plans are for what only a person can see: real windows, real printers, two computers, other programs. Each check says what to do, what must happen, and which issues it belongs to.

| Plan | Try it | You need |
| --- | --- | --- |
| [Release check](release.md) | for each release, on Linux, macOS and Windows | one computer per system |
| [Working together](working-together.md) | when sharing changed, and before 1.0 | two computers, for some checks a third person, a sync program or a server |
| [Creators and slides](creators-and-slides.md) | when a creator or the player changed, and before 1.0 | one computer, for the slides a second screen |
| [Writing and keys](writing-and-keys.md) | when shortcuts, lists, short codes, notes, Vim keys or themes changed, and before 1.0 | one computer, with your own keyboard; for some checks a lecture |
| [Systems and other programs](systems-and-programs.md) | when one of these parts changed, and before 1.0 | what each check names, such as a printer, Zotero or a screen reader |

## Do a test run

A test run is one plan, tried with one version on one system. It is an issue with every check in it, to tick off.

1. On GitHub, open [Actions → Manual test run](https://github.com/t1sk3/ream/actions/workflows/manual-test-run.yml) and click *Run workflow*. Choose the plan and the system, and type the version, such as `0.10.4`. Only people who can write to the repository can do this.
2. After a moment there is a new issue, such as "Test run: Release check, Ream 0.10.4 on Windows". Checks for other systems are left out of it. If there is an open milestone with the name of the version, such as `0.10.4`, or `0.11` for `0.11.0`, the issue is in it.
3. Do the checks from top to bottom, and tick each one that went as described.
4. If one goes wrong, leave it open and make an issue for the problem, with the name of the check, such as `REL-05`, the version and the system. Write the number of that issue behind the check. *Help → Report a Problem…* in Ream fills in the details of the computer.
5. Write "skipped" and why behind a check that you could not do. Do not tick it.
6. Close the issue when every check is ticked, has an issue, or says why it was skipped.

To try a version that is not in `master` yet, choose its branch, such as `v0.11`, under *Use workflow from*: the issue then has the checks of that branch.

For a release, try the files of the draft before you publish it. Updating can only be tried after that, as Ream looks for published versions; those checks are at the end of the plan.

## The issues at each check

- **Settles** names an issue that waits for this to be tried. When the check went well, tick the matching line there. Close that issue once all its lines are done, on every system it names.
- **Known** names an open problem that can make the check fail. Do not report it again. Once it is fixed, the check shows whether the fix works.

GitHub also shows each test run in the issues that it names.

## Change a plan

- A pull request with something that only a person can judge adds a check for it, or changes one. One that solves an issue under **Known** takes that issue out.
- Keep the number of a check, and do not use the number of a removed one again: older test runs and issues refer to it.
- A check for certain systems ends its first line with `*(only Windows)*` or `*(only Linux, macOS)*`. `scripts/manual-test-run.sh` leaves it out for the others.
- Test runs that are open already do not change with the plan.

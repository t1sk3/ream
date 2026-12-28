#!/usr/bin/env bash
# Prints the text of the issue for a manual test run: a plan of docs/testing,
# without the checks for other systems.
#
#   scripts/manual-test-run.sh release 0.10.4 Windows
set -euo pipefail
cd "$(dirname "$0")/.."

plan=$1 version=$2 system=$3
file=docs/testing/$plan.md
page=https://github.com/t1sk3/ream/blob/master/docs/testing

cat <<TEXT
**Version:** $version
**System:** $system, version …
**Installed from:** …

Tick what went as described. Behind a check that did not, write the number of a new issue for it; behind one that you left out, "skipped" and why. [How a test run works]($page/README.md)

TEXT

# The title is that of the issue. A check runs until the next one or a heading.
# In an issue, a bare #84 becomes a link with its title, and #84 lists the run.
awk -v sys="$system" '
    NR == 1 && /^# / { next }
    /^- \[ \] / { skip = /\*\(only [^)]*\)\*/ && !index($0, sys) }
    /^## / { skip = 0 }
    !skip
' "$file" | sed -E 's|\[(#[0-9]+)\]\([^)]*\)|\1|g'

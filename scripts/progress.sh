#!/bin/sh
# Redraws the progress bar at the top of PROGRESS.md. Milestones that have a
# checklist there are counted from it, later ones from the steps in PLAN.md.
set -eu
cd "$(dirname "$0")/.."
new=$(mktemp)
trap 'rm -f "$new"' EXIT
awk '
function bar(done, all, width,   i, text, filled) {
    filled = int(done * width / all)
    for (i = 0; i < width; i++) text = text (i < filled ? "█" : "░")
    return text
}
/^## / { milestone = "" }
/^## Milestone [0-9]+:/ {
    milestone = $3 + 0
    name[milestone] = substr($0, index($0, ":") + 2)
    if (milestone > last) last = milestone
}
FNR == NR {
    lines[++count] = $0
    if (milestone != "" && /^- \[[ x]\]/) { listed[milestone] = 1; all[milestone]++ }
    if (milestone != "" && /^- \[x\]/) done[milestone]++
    next
}
milestone != "" && !(milestone in listed) && /^- / && !/Done when/ {
    all[milestone]++
    if (/^- \(done\)/) done[milestone]++
}
END {
    for (i = 0; i <= last; i++) { total += all[i]; finished += done[i] }
    skipping = 0
    for (i = 1; i <= count; i++) {
        if (lines[i] == "<!-- progress -->") {
            print lines[i]
            print "```text"
            printf "Everything   %s %3d%%  %d of %d steps\n\n", bar(finished, total, 30), int(finished * 100 / total), finished, total
            for (m = 0; m <= last; m++)
                printf "%d %s %2d/%-2d %s\n", m, bar(done[m], all[m], 20), done[m], all[m], name[m]
            print "```"
            skipping = 1
        }
        if (lines[i] == "<!-- /progress -->") skipping = 0
        if (!skipping) print lines[i]
    }
}' PROGRESS.md PLAN.md > "$new"
cat "$new" > PROGRESS.md

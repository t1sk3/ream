#!/bin/bash
# Says on GitHub that publishing failed: report.sh VERSION JOBS RUN
# One issue for each version; when it is still open, a comment is added.
set -euo pipefail
version=$1
jobs=$2
run=$3
[[ $version =~ ^[0-9A-Za-z.-]{1,64}$ ]] || version=unknown
title="Ream $version did not reach every package manager"
text="These parts failed: $jobs. What went wrong is in the run: $run

After solving it, start the workflow *Package managers* again for this version, with *Run workflow*. Doing so twice does no harm. See \`docs/releasing.md\`."
# Only an issue of the workflow itself: anyone can open one with this title.
number=$(gh issue list -R "$GITHUB_REPOSITORY" --state open --app github-actions --limit 200 --json number,title \
    | jq -r --arg title "$title" '[.[] | select(.title == $title)][0].number // ""')
if [ -n "$number" ]; then
    gh issue comment "$number" -R "$GITHUB_REPOSITORY" --body "It failed again: $jobs. The run: $run"
else
    gh issue create -R "$GITHUB_REPOSITORY" --title "$title" --body "$text"
fi

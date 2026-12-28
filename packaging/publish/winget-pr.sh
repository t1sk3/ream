#!/bin/bash
# Opens the pull request for a version at microsoft/winget-pkgs:
#   winget-pr.sh VERSION MANIFESTS
# GH_TOKEN is a token of an account that has a fork of winget-pkgs. Does
# nothing when the version is there already or was offered before.
set -euo pipefail
version=$1
manifests=$2
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "Not a version: $version" >&2; exit 1; }
theirs=microsoft/winget-pkgs
folder=manifests/t/t1sk3/Ream

# Whether something is there. Anything else than yes or no is a failure.
exists() {
    local said
    if said=$(gh api "$1" --silent 2>&1); then return 0; fi
    if grep -q "HTTP 404" <<<"$said"; then return 1; fi
    echo "$said" >&2
    exit 1
}

if ! exists "repos/$theirs/contents/$folder"; then
    echo "::warning::Ream is not in winget yet. The first version is offered by hand, see docs/releasing.md"
    exit 0
fi
if exists "repos/$theirs/contents/$folder/$version"; then
    echo "winget has $version already"
    exit 0
fi

login=$(gh api user --jq .login)
fork=$login/winget-pkgs
parent=$(gh api "repos/$fork" --jq '.parent.full_name // ""')
[ "$parent" = "$theirs" ] || { echo "$fork is not a fork of $theirs" >&2; exit 1; }
branch=ream-$version
# Also one that was closed: that was somebody's decision.
offered=$(gh api "repos/$theirs/pulls?state=all&head=$login:$branch" --jq '.[0].html_url // ""')
if [ -n "$offered" ]; then
    echo "$version was offered before: $offered"
    exit 0
fi

# Left behind by a run that stopped halfway.
if exists "repos/$fork/git/ref/heads/$branch"; then
    gh api -X DELETE "repos/$fork/git/refs/heads/$branch" --silent
fi
# From where the fork is, which may be behind: the change only adds files.
main=$(gh api "repos/$fork" --jq .default_branch)
base=$(gh api "repos/$fork/git/ref/heads/$main" --jq .object.sha)
gh api "repos/$fork/git/refs" -f ref="refs/heads/$branch" -f sha="$base" --silent

title="New version: t1sk3.Ream version $version"
additions=$(for file in "$manifests"/*.yaml; do
    jq -n --arg path "$folder/$version/$(basename "$file")" --arg contents "$(base64 -w0 "$file")" \
        '{path: $path, contents: $contents}'
done | jq -s .)
jq -n --arg repo "$fork" --arg branch "$branch" --arg base "$base" --arg title "$title" --argjson additions "$additions" '{
    query: "mutation($input: CreateCommitOnBranchInput!) { createCommitOnBranch(input: $input) { commit { oid } } }",
    variables: {input: {
        branch: {repositoryNameWithOwner: $repo, branchName: $branch},
        expectedHeadOid: $base,
        message: {headline: $title},
        fileChanges: {additions: $additions}
    }}
}' | gh api graphql --input - --jq '.data.createCommitOnBranch.commit.oid'
gh api "repos/$theirs/pulls" -f title="$title" -f head="$login:$branch" -f base=master \
    -f body="Ream $version, from the people who make it. This pull request was made by the workflow that publishes its releases: https://github.com/t1sk3/ream/releases/tag/v$version" \
    --jq .html_url

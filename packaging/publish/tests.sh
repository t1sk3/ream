#!/bin/bash
# Tests what the scripts here refuse, and what they decide:
#   tests.sh [RELEASES]
# With RELEASES, a folder with a folder for each version, from fetch.sh, also
# the checks of real files. Needs jq for the first part, minisign for the second.
set -euo pipefail
here=$(realpath "$(dirname "$0")")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
fail() {
    echo "FAILED: $1" >&2
    exit 1
}
same() { [ "$2" = "$3" ] || fail "$1: expected '$3', found '$2'"; }
refuses() {
    what=$1
    said=$2
    shift 2
    if "$@" >"$work/said" 2>&1; then fail "$what was accepted"; fi
    grep -qF "$said" "$work/said" || fail "$what: expected '$said', found '$(cat "$work/said")'"
}

if command -v jq >/dev/null; then
    release() {
        jq -n --arg v "$1" --argjson draft "$2" --argjson pre "$3" --argjson signed "$4" \
            '{tag_name: "v\($v)", draft: $draft, prerelease: $pre, assets:
              ([{name: "SHA256SUMS"}] + if $signed then [{name: "ream_\($v)_amd64.deb.minisig"}] else [] end)}'
    }
    {
        release 0.9.0 false false false
        release 0.10.2 false false true
        release 0.10.10 false false true
        release 0.9.9 false false true
        release 0.11.0 true false true
        release 0.10.11 false true true
        release 0.12.0-rc.1 false true true
        release 0.10.3 false false true
    } | jq -s . >"$work/releases.json"
    plan() { "$here/plan.sh" "$1" <"$work/releases.json" | xargs; }
    refuses_plan() { refuses "$1" "$2" bash -c '"$1" "$2" <"$3"' _ "$here/plan.sh" "$1" "$work/releases.json"; }
    rest="stable=true newest=0.10.10 previous=0.10.3 keep=0.10.10 0.10.3 0.10.2"
    same "the newest" "$(plan v0.10.10)" "version=0.10.10 $rest"
    same "an old one again" "$(plan 0.9.9)" "version=0.9.9 $rest"
    same "marked for testing" "$(plan 0.10.11)" "version=0.10.11 stable=false"
    same "named for testing" "$(plan 0.12.0-rc.1)" "version=0.12.0-rc.1 stable=false"
    same "in pages" "$(jq '[.[:3], .[3:]]' "$work/releases.json" | "$here/plan.sh" 0.10.2 | xargs)" "version=0.10.2 $rest"
    refuses_plan 0.11.0 "not published"
    refuses_plan 1.0.0 "not published"
    refuses_plan 0.9.0 "no signed files"
    refuses_plan '0.10.2; id' "Not a version"
    refuses_plan $'0.10.2\nid' "Not a version"
    refuses_plan '$(id)' "Not a version"
    refuses_plan '' "Not a version"
    echo "The plan is right"

    # A tap, with git but without GitHub.
    one=$(printf 1 | sha256sum | cut -d ' ' -f 1)
    two=$(printf 2 | sha256sum | cut -d ' ' -f 1)
    git init -q -b main "$work/tap"
    for step in "0.10.9 $one 1" "0.10.9 $one 1" "0.10.10 $two 2" "0.10.9 $one 2" "0.10.10 $one 3"; do
        read -r version sum commits <<<"$step"
        "$here/tap.sh" "$version" "$sum" "$work/tap" >/dev/null
        same "commits after $version" "$(git -C "$work/tap" rev-list --count HEAD)" "$commits"
    done
    grep -qF 'version "0.10.10"' "$work/tap/Casks/ream.rb" || fail "the tap went back"
    refuses "a checksum that is none" "Not a SHA-256" "$here/cask.sh" 0.10.9 '"; system "id'
    echo "The tap is right"

    # A gh that answers from files, and writes down what it was asked.
    mkdir "$work/bin" "$work/answers" "$work/manifests"
    cat >"$work/bin/gh" <<'EOF'
#!/bin/bash
echo "$*" | head -n 1 >>"$ANSWERS/../asked"
case "$1 $2" in
"issue list") cat "$ANSWERS/issues"; exit ;;
issue*) exit ;;
"api graphql") cat >"$ANSWERS/../commit"; echo abc; exit ;;
esac
shift
while [[ $1 == -* ]]; do shift 2; done
file=$ANSWERS/$(tr '/?&=:' '_____' <<<"$1")
if [ -f "$file" ]; then cat "$file"; else echo "gh: Not Found (HTTP ${MISSING:-404})" >&2; exit 1; fi
EOF
    chmod +x "$work/bin/gh"
    echo "a: 1" >"$work/manifests/t1sk3.Ream.yaml"
    answer() { echo "$2" >"$work/answers/$(tr '/?&=:' '_____' <<<"$1")"; }
    offer() {
        : >"$work/asked"
        PATH=$work/bin:$PATH ANSWERS=$work/answers "$here/winget-pr.sh" 0.11.1 "$work/manifests"
    }
    asked() { grep -c "$1" "$work/asked" || true; }
    there=repos/microsoft/winget-pkgs
    grep -q "not in winget yet" <<<"$(offer)" || fail "a first version was offered"
    MISSING=500 refuses "a GitHub that is down" "HTTP 500" offer
    answer "$there/contents/manifests/t/t1sk3/Ream" "[]"
    answer user someone
    answer repos/someone/winget-pkgs microsoft/winget-pkgs
    answer "$there/pulls?state=all&head=someone:ream-0.11.1" ""
    # The fork answers with its parent, and then with its default branch.
    answer repos/someone/winget-pkgs/git/ref/heads/microsoft/winget-pkgs 123
    answer repos/someone/winget-pkgs/git/refs ""
    answer "$there/pulls" "https://example.com/1"
    same "the pull request" "$(offer | tail -n 1)" "https://example.com/1"
    same "the branch" "$(asked 'git/refs -f ref=refs/heads/ream-0.11.1 -f sha=123')" 1
    same "the file" "$(jq -r '.variables.input.fileChanges.additions[] | .path, (.contents | @base64d)' "$work/commit" | xargs)" \
        "manifests/t/t1sk3/Ream/0.11.1/t1sk3.Ream.yaml a: 1"
    answer "$there/pulls?state=all&head=someone:ream-0.11.1" "https://example.com/1"
    grep -q "offered before" <<<"$(offer)" || fail "a version was offered twice"
    same "no second pull request" "$(asked 'pulls -f title')" 0
    answer "$there/contents/manifests/t/t1sk3/Ream/0.11.1" "[]"
    grep -q "has 0.11.1 already" <<<"$(offer)" || fail "a version that is there was offered"
    echo "Offering to winget is right"

    say() {
        : >"$work/asked"
        PATH=$work/bin:$PATH ANSWERS=$work/answers GITHUB_REPOSITORY=t1sk3/ream "$here/report.sh" 0.11.1 homebrew https://example.com
    }
    echo '[{"number": 5, "title": "Ream 0.11.0 did not reach every package manager"}]' >"$work/answers/issues"
    say
    same "a new issue" "$(asked 'issue create')" 1
    echo '[{"number": 6, "title": "Ream 0.11.1 did not reach every package manager"}]' >"$work/answers/issues"
    say
    same "no second issue" "$(asked 'issue create') $(asked 'issue comment 6')" "0 1"
    echo "Reporting is right"
fi

if [ $# -gt 0 ]; then
    real=$(realpath "$1")
    version=$(ls "$real" | sort -V | tail -n 1)
    older=$(ls "$real" | sort -V | head -n 1)
    for one in "$older" "$version"; do "$here/check.sh" "$one" "$real/$one"; done
    name=ream-node_${version}_amd64.deb
    fresh() {
        rm -rf "$work/files"
        mkdir "$work/files"
        cp "$real/$version/$name" "$real/$version/$name.minisig" "$real/$version/SHA256SUMS" "$work/files/"
    }
    sum() { (cd "$work/files" && sha256sum "$name" >SHA256SUMS); }
    check() { refuses "$1" "$2" "$here/check.sh" "$version" "$work/files"; }
    fresh
    "$here/check.sh" "$version" "$work/files" >/dev/null
    echo >>"$work/files/$name"
    check "a changed file" "its checksum differs"
    sum
    check "a changed file with its own checksum" "its signature does not match"
    fresh
    rm "$work/files/$name.minisig"
    check "a file without a signature" "its signature does not match"
    fresh
    : >"$work/files/SHA256SUMS"
    check "a file without a checksum" "not once in SHA256SUMS"
    if [ "$older" != "$version" ]; then
        # An older file under the name of the new one, with its true signature.
        fresh
        cp "$real/$older/ream-node_${older}_amd64.deb" "$work/files/$name"
        cp "$real/$older/ream-node_${older}_amd64.deb.minisig" "$work/files/$name.minisig"
        sum
        check "an older file" "its signature is for another file"
    fi
    fresh
    rm "$work/files/$name"
    check "an empty folder" "No files to check"
    echo "The checks refuse what they should"
fi

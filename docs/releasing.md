# Releasing Ream

This page is for the maintainer: how a version gets out, and how to set up the package managers once.

## A new version

1. Raise the version in `Cargo.toml`, merge it, and push a tag such as `v0.11.0`.
2. [CI](../.github/workflows/ci.yml) builds everything, signs each file with minisign, and makes a draft release.
3. Look the draft over and publish it on GitHub.

Publishing starts the workflow [Package managers](../.github/workflows/package-managers.yml). Each part is a job of its own, so one that fails stops neither the others nor the release:

| Job | What it does |
| --- | --- |
| `repositories`, `repositories-online` | Makes the apt and dnf repositories from the newest three versions, signs them, and puts them on GitHub Pages. |
| `homebrew` | Writes the cask of the new version into the tap. |
| `winget` | Writes the manifests of the new version, and opens a pull request at [winget-pkgs](https://github.com/microsoft/winget-pkgs). Microsoft checks it, so it comes later, or is refused. |
| `try-linux`, `try-macos` | Install Ream from there on clean systems, x86-64 and ARM, and upgrade it from the version before. |
| `report` | Opens an issue when a part failed. |

- Before anything is used, each file is checked against `SHA256SUMS` and its minisign signature.
- A part that is not set up yet ends with a warning, and the others go on.
- A version marked as a pre-release, or named like `0.12.0-rc.1`, goes nowhere. If you turn it into a normal release later, start the workflow by hand.
- To do it again, use *Run workflow* on the page of the workflow, or `gh workflow run package-managers.yml -f version=0.11.0`. This does no harm: what is there already stays, and an older version never replaces a newer one.

The scripts are in `packaging/publish`, and also run on your own computer. This makes both repositories with a throwaway key and installs from them in containers, with podman or docker:

```sh
for version in 0.10.3 0.10.2; do
  packaging/publish/fetch.sh $version target/releases/$version '*.deb' '*.rpm'
done
packaging/publish/try-repositories.sh target/releases target/tried
```

## Setting it up once

You need [gh](https://cli.github.com), signed in as the owner of the repository. The workflow has to be on the default branch before *Run workflow* appears.

| Secret of the repository | For | What it can do |
| --- | --- | --- |
| `PACKAGES_GPG_KEY` | apt and dnf | Sign packages that every computer with the repository accepts. **Keep a backup.** |
| `HOMEBREW_TAP_KEY` | Homebrew | Write to `homebrew-tap`, and nowhere else. |
| `WINGET_TOKEN` | winget | Write to every public repository of its account. |

### GitHub Pages

```sh
gh api -X POST repos/t1sk3/ream/pages -f build_type=workflow
```

The workflow runs on the tag of the release, but GitHub only lets the default branch write to Pages. Allow the version tags too:

```sh
gh api -X PUT repos/t1sk3/ream/environments/github-pages --input - <<'EOF'
{"deployment_branch_policy": {"protected_branches": false, "custom_branch_policies": true}}
EOF
gh api -X POST repos/t1sk3/ream/environments/github-pages/deployment-branch-policies -f name=master -f type=branch
gh api -X POST repos/t1sk3/ream/environments/github-pages/deployment-branch-policies -f name='v*' -f type=tag
```

If one of them is there already, GitHub says so, and that is fine. The result is under *Settings → Environments → github-pages*.

Pages allows 1 GB, which holds three versions of about 240 MB, and asks to stay under 100 GB of downloads a month, about 1,900 times the package of Ream.

### The GPG key for apt and dnf

It is not the minisign key, which apt and dnf cannot use. Make it on your own computer, in a folder of its own, with RSA, which also the oldest supported systems know:

```sh
export GNUPGHOME=$(mktemp -d)
gpg --batch --passphrase '' --quick-generate-key 'Ream packages' rsa4096 sign never
gpg --armor --export-secret-keys | gh secret set PACKAGES_GPG_KEY -R t1sk3/ream
gpg --armor --export-secret-keys > ream-packages-secret.asc
cp "$GNUPGHOME"/openpgp-revocs.d/*.rev ream-packages-revoke.rev
gpg --fingerprint
```

Keep `ream-packages-secret.asc` and `ream-packages-revoke.rev` outside GitHub, such as in a password manager and on a USB stick, and not on this computer. GitHub never shows a secret again, so this is the only copy. Check it before you remove the rest; this should show the same fingerprint:

```sh
gpg --show-keys ream-packages-secret.asc
rm -rf "$GNUPGHOME"; unset GNUPGHOME
```

The key does not expire, because an expired one stops the updates of everyone. If it is lost or stolen, make a new one and replace the secret. Everyone then has to add the apt repository again, and dnf asks to accept the new key, so say it in the notes of the release.

### The Homebrew tap

```sh
gh repo create t1sk3/homebrew-tap --public --add-readme --description "Homebrew tap for Ream"
folder=$(mktemp -d)
ssh-keygen -q -t ed25519 -N '' -C 'Releases of Ream' -f "$folder/key"
gh repo deploy-key add "$folder/key.pub" -R t1sk3/homebrew-tap --title 'Releases of Ream' --allow-write
gh secret set HOMEBREW_TAP_KEY -R t1sk3/ream < "$folder/key"
rm -rf "$folder"
```

This key needs no backup. To replace it, do the last four steps again and remove the old one under *Settings → Deploy keys* of the tap.

### winget

The first version is offered by hand, because people at Microsoft look at a new package. Each run of the workflow keeps the manifests, also without a token:

```sh
gh run list -R t1sk3/ream --workflow package-managers.yml
gh run download RUN -R t1sk3/ream -n winget-0.11.0-1 -D winget-0.11.0
```

The `1` at the end is the attempt. Then, on Windows, in a terminal as administrator:

```powershell
winget settings --enable LocalManifestFiles
winget validate --manifest winget-0.11.0
winget install --manifest winget-0.11.0
```

While installing, Windows may ask whether to run a file from an unknown publisher, because the installer is not signed with a paid certificate. People who install Ream with winget can get that question too.

Fork [winget-pkgs](https://github.com/microsoft/winget-pkgs), put the three files in `manifests/t/t1sk3/Ream/0.11.0/` in a new branch, and open a pull request with the title `New package: t1sk3.Ream version 0.11.0`. Tick its list, and follow the bot that asks you to sign Microsoft's agreement for contributors.

Once it is merged, the workflow offers later versions by itself. It needs a token for that. GitHub's fine-grained tokens cannot open pull requests in repositories of others, so it has to be a [classic token](https://github.com/settings/tokens), which can write to all public repositories of its account. Therefore:

1. Best make a separate account for it, which owns nothing else, and fork `winget-pkgs` there. It has to sign Microsoft's agreement too, on its first pull request.
2. Make a classic token there with only the scope `public_repo`, and an end date.
3. `gh secret set WINGET_TOKEN -R t1sk3/ream` asks for it.

Once the token has expired, the job fails and opens an issue; make a new one then.

## Trying it before a release

With Pages, the GPG key and the tap in place, start the workflow by hand for the newest version that is out. It puts that version in the repositories and in the tap, and installs it from there. Publishing the next version is then a real upgrade.

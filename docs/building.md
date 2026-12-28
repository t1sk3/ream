# Building Ream yourself

This page is for people who work on Ream. To use it, download it from the [latest release](https://github.com/t1sk3/ream/releases/latest) and see the [user guide](guide.md).

## Build and run

Install Rust with [rustup](https://rustup.rs). It fetches the version pinned in `rust-toolchain.toml` by itself. On Linux, also install these libraries:

```sh
# Fedora, RHEL
sudo dnf install gcc fontconfig-devel libxcb-devel libxkbcommon-devel libxkbcommon-x11-devel wayland-devel
# Ubuntu, Debian
sudo apt install build-essential libfontconfig-dev libwayland-dev libxcb1-dev libxkbcommon-dev libxkbcommon-x11-dev
# Arch
sudo pacman -S base-devel fontconfig libxcb libxkbcommon libxkbcommon-x11 wayland
```

Then:

```sh
cargo run                                                       # the start page
cargo run -- crates/typeset/tests/fixtures/sample.typ           # opens a file
cargo run -- path/to/project                                    # opens a folder
cargo test --workspace
scripts/check-ignoring-case.sh                                  # sharing, on a disk like those of macOS and Windows
cargo test --workspace --test latex -- --ignored                 # needs latexmk
cargo test -p ream-typeset --test dock -- --ignored              # macOS, needs MacTeX or BasicTeX
cargo test --workspace --test download -- --ignored              # downloads 120 MB
cargo test -p ream-collab --test session -- --ignored           # needs internet
cargo test -p ream downloaded_agents -- --ignored              # downloads real agents and says hello
```

The first build compiles several hundred crates and takes a while. In RustRover, open the folder and use the shared run configurations: Ream, Ream (Typst sample), Tests and Clippy.

## Builds

Every push to GitHub that changes more than documents runs the tests and builds Ream and `ream-node` for Linux (x86-64, from RHEL 9, Ubuntu 22.04 and Debian 12 on), macOS (Intel and Apple chips) and Windows (x86-64). The programs and the Linux packages are under "Artifacts" on the page of the run, for 14 days. The Linux packages are installed on clean Fedora, Rocky Linux 9, Ubuntu 22.04, Debian 12 and Arch Linux systems first, to see that they start. They are not signed, so macOS and Windows warn before opening them.

[Releasing Ream](releasing.md) tells how a version gets out and reaches the package managers.

## Testing by hand

What only a person can see, such as real windows, two computers or paper, is in the [test plans](testing/README.md): step by step, with the issues that belong to each check. A test run is an issue with the checks of one plan, for one version on one system.

## Code layout

| Crate | Contents |
| --- | --- |
| `crates/app` | The window, editor and preview. The only crate that knows about the interface toolkit, GPUI. |
| `crates/project` | Files on disk and the `TextEdit` type that every change is expressed in. |
| `crates/typeset` | Typst compiler, LaTeX builds through latexmk or Tectonic, and PDF rendering. |
| `crates/language` | Language server client for completion and hover. |
| `crates/agents` | Client for AI agents that speak the Agent Client Protocol. |
| `crates/toolchain` | Finds, downloads and removes the programs Ream uses. |
| `crates/collab` | Mergeable documents (Loro) and peer-to-peer sync (iroh). |
| `crates/node` | `ream-node`, the server that keeps projects available. |
| `crates/creators` | Visual editors that write Typst or LaTeX, such as tables: their models, the code in both languages, and the packages they need, kept in one place. |
| `crates/i18n` | Translations of the interface: the `tr!` macros and the `.po` files. |

The example documents of the how-to guides, in `docs/how-to/examples`, are built by the tests too: Typst always (`crates/typeset/tests/examples.rs`), LaTeX with the LaTeX tests above (`latex_examples_build`).

## Documentation

A change that users can see updates the documentation in the same pull request: this page's neighbours [guide.md](guide.md), [security.md](security.md) and the [how-to guides](how-to/README.md), and the README. `CLAUDE.md` in the root of the repository lists the rules.

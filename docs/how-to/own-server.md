# Running your own server

A server of your own keeps shared projects available when nobody else is online, so that people can work at any time without a host. Any computer that is always on will do: a Raspberry Pi, a NAS, an old laptop, or a small rented server. It needs no open ports: it reaches others the same way Rustex does.

There are two kinds of projects on a server:

- **Kept**: the server hosts a live session at all times. People come in with an invite to edit or to view, see each other type, and are recognized next time. Whoever runs the server can read these projects.
- **Sealed**: the server only stores encrypted changes that it cannot read. Changes arrive within seconds, but you do not see each other type. For servers you do not fully trust.

## Install it

**Fedora, RHEL, Debian, Ubuntu**: install the `rustex-node` package that comes with each release, then start it:

```sh
sudo dnf install ./rustex-node-*.rpm      # or: sudo apt install ./rustex-node_*.deb
sudo systemctl enable --now rustex-node
sudo cat /var/lib/rustex-node/code.txt
```

**Elsewhere, with a container** (Podman or Docker), from the source of Rustex:

```sh
podman build -f packaging/node/Containerfile -t rustex-node .
podman run -d --name rustex-node --network host -v rustex-node:/data rustex-node
podman exec rustex-node rustex-node code
```

**By hand**: put the `rustex-node` program from the release tarball in `/usr/local/bin`, and use `packaging/node/rustex-node.service` as the systemd service.

The last command of each prints the server's code. Keep it to yourself: whoever has it can put projects on the server.

Packages for ARM, such as a Raspberry Pi, come once Rustex is published; until then, build `rustex-node` on the Pi with `cargo build --release -p rustex-node`.

## Use it

1. In Rustex, open the project and choose *Work Together… → Use your own server…*, and paste the code.
2. Choose *Keep “…” on your server*, or *Keep it sealed*.
3. Copy the invites and send them privately: one to edit and one to view for a kept project, one for a sealed project.

Opening the folder again later connects to the server again. If it cannot be reached, keep working; Rustex merges what you did once it can.

## Look after it

- Everything the server keeps is in `/var/lib/rustex-node`, or in the container's volume. Back that folder up.
- `rustex-node --help` lists the options: `--data` for another folder, `--relay` for your own relay, `--local` to only work in the same network.
- *Take it off the server* in Rustex deletes the server's copy; everyone keeps theirs.

# Running your own server

A server of your own keeps shared projects available when nobody else is online, so that people can work at any time without a host. Any computer that is always on will do: a Raspberry Pi, a NAS, an old laptop, or a small rented server. It needs no open ports: it reaches others the same way Ream does.

There are two kinds of projects on a server:

- **Kept**: the server hosts a live session at all times. People come in with an invite to edit or to view, see each other type, and are recognized next time. Whoever runs the server can read these projects.
- **Sealed**: the server only stores encrypted changes that it cannot read. Changes arrive within seconds, but you do not see each other type. For servers you do not fully trust.

## Install it

**Fedora, RHEL, Debian, Ubuntu**: install the `ream-node` package that comes with each release, then start it:

```sh
sudo dnf install ./ream-node-*.rpm      # or: sudo apt install ./ream-node_*.deb
sudo systemctl enable --now ream-node
sudo cat /var/lib/ream-node/code.txt
```

**Elsewhere, with a container** (Podman or Docker), from the source of Ream:

```sh
podman build -f packaging/node/Containerfile -t ream-node .
podman run -d --name ream-node --network host -v ream-node:/data ream-node
podman exec ream-node ream-node code
```

**By hand**: put the `ream-node` program from the release tarball in `/usr/local/bin`, and use `packaging/node/ream-node.service` as the systemd service.

The last command of each prints the server's code. Keep it to yourself: whoever has it can put projects on the server.

The `.rpm`, `.deb` and tarball are also made for ARM (aarch64), such as a Raspberry Pi with a 64-bit system. On a 32-bit system, build `ream-node` on the Pi itself with `cargo build --release -p ream-node`.

## Use it

1. In Ream, open the project and choose *Work Together… → Use your own server…*, and paste the code.
2. Choose *Keep “…” on your server*, or *Keep it sealed*.
3. Copy the invites and send them privately: one to edit and one to view for a kept project, one for a sealed project.

Opening the folder again later connects to the server again. If it cannot be reached, keep working; Ream merges what you did once it can.

In a sealed project, Ream before 0.11 could lose a change when the server did not answer, so that copies stayed different. [Working together through synced folders](shared-folders.md#when-it-does-not-work) says how they become the same again. On a server, only the one who put the project there can change the key.

## Look after it

- Everything the server keeps is in `/var/lib/ream-node`, or in the container's volume. Back that folder up.
- `ream-node --help` lists the options: `--data` for another folder, `--relay` for your own relay, `--local` to only work in the same network.
- *Take it off the server* in Ream deletes the server's copy; everyone keeps theirs.

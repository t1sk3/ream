# Working together

With two computers, A and B, that have the same version of Ream, unless a check says otherwise. The test run names the system of A; write the system of B in the issue. Use a project made for this, with some text files, a picture and a folder.

## A live session

- [ ] **TOG-01 · Share and join**
  1. On A, *Tools → Work Together…*, share the folder, and copy the invite.
  2. On B, paste it in the same place and click *Join*. On A, let B in to edit.
  3. Type in the same paragraph on both at once.

  **Good when** both see each letter and the other's caret, and the text ends the same on both.
- [ ] **TOG-02 · Across two networks**
  1. Do TOG-01 with B on another network, such as the hotspot of a phone.

  **Good when** B comes in, and typing arrives without long waits. Note how long joining took.
  **Settles:** [#127](https://github.com/t1sk3/ream/issues/127)
- [ ] **TOG-03 · Files and folders**
  1. On B, make, rename and delete a file and a folder. Do the same on A.

  **Good when** the other side follows each time, and nothing comes back. What the other deleted is in the trash.
  **Settles:** [#84](https://github.com/t1sk3/ream/issues/84)
  **Known:** [#101](https://github.com/t1sk3/ream/issues/101) (a folder with hidden files stays behind)
- [ ] **TOG-04 · Who is where**
  1. Open another file on B. On A, hold the mouse on B's circle in the status bar, then click it.

  **Good when** the tooltip names the file, and the click goes to B's place in it.
  **Settles:** [#84](https://github.com/t1sk3/ream/issues/84)
- [ ] **TOG-05 · Only view**
  1. Let B in with *Only view*. On B, try to type, and write a comment and a chat message.

  **Good when** B cannot change the text, and A gets the comment and the message.
- [ ] **TOG-06 · The connection drops**
  1. Turn off the network of B. Change different lines of one file on both.
  2. Turn it on again. If B does not come back, share again and join with the new invite.

  **Good when** both have all changes, and none twice.
  **Settles:** a part of [#129](https://github.com/t1sk3/ream/issues/129), merging what was changed offline.
  **Known:** [#98](https://github.com/t1sk3/ream/issues/98) (guests do not come back by themselves)
- [ ] **TOG-07 · An invite in the wrong hands**
  1. On A, click *New invite*. On another computer, or on B after it left, try the old one.

  **Good when** the old invite is refused, and those already in stay.
- [ ] **TOG-08 · Three people for an hour**
  1. Write a real text with three people for an hour. One leaves and comes back.
  2. The host clicks *Hand over* for someone who may edit, and leaves.
  3. Afterwards, compare the three folders with another program.

  **Good when** the session goes on with the new host, and the files are the same on all three. Hidden files are not shared.
  **Settles:** [#126](https://github.com/t1sk3/ream/issues/126)
- [ ] **TOG-09 · Two versions**
  1. Give B the version before this one, and let it join A. The published versions from 0.8.0 to 0.10.3 use the same protocol, so refusing can only be tried once a version changes it.

  **Good when** B comes in and TOG-01 works, or both are told which version is needed.
  **Settles:** [#100](https://github.com/t1sk3/ream/issues/100), once two versions cannot share

## Without being online together

Do TOG-10 to TOG-12 for each sync program: Dropbox, Google Drive and Syncthing.

- [ ] **TOG-10 · Share through a folder**
  1. Follow [the guide on synced folders](https://github.com/t1sk3/ream/blob/master/docs/how-to/shared-folders.md#step-by-step).
  2. Save changes on A, then on B, with a new file and a picture among them.

  **Good when** everything arrives on the other side after the sync. Write down the sync program and how long it took.
  **Settles:** [#128](https://github.com/t1sk3/ream/issues/128)
- [ ] **TOG-11 · Offline and back**
  1. Pause the sync program on both. Change the same file in different places, and save.
  2. Close Ream on A and start it again. Let both sync.
  3. Save one more change to that file on each side.

  **Good when** both files are the same in the end, with all four changes.
  **Settles:** [#128](https://github.com/t1sk3/ream/issues/128), and a part of [#129](https://github.com/t1sk3/ream/issues/129)
  **Known:** [#176](https://github.com/t1sk3/ream/issues/176) (changes are lost after a send that failed)
- [ ] **TOG-12 · Change the key**
  1. On A, click *Change the key…*, and save a change before B has the new invite. Wait until B has synced.
  2. Paste the new invite on B.

  **Good when** B gets that change too. Someone who keeps the old invite gets nothing new.
  **Known:** [#181](https://github.com/t1sk3/ream/issues/181) (B may never get it)

## Your own server

- [ ] **TOG-13 · A project on a server**
  1. Set up `ream-node` with [the guide](https://github.com/t1sk3/ream/blob/master/docs/how-to/own-server.md), and choose *Keep “…” on your server*.
  2. Close Ream on A. Join on B with the invite to edit, and change a file. Then open the project on A.

  **Good when** B comes in without A, and A gets the change.
- [ ] **TOG-14 · The server is away**
  1. Take the project off the server, and put it there with *Keep it sealed*. Let B join.
  2. Stop the server. Change a file on A and save, twice. Start the server again.

  **Good when** Ream lets you go on without the server, and both changes reach B afterwards.
  **Known:** [#176](https://github.com/t1sk3/ream/issues/176) (changes are lost after a send that failed)

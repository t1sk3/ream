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
- [ ] **TOG-04 · Who is where**
  1. Open another file on B. On A, hold the mouse on B's circle in the status bar, then click it.

  **Good when** the tooltip names the file, and the click goes to B's place in it.
  **Settles:** [#84](https://github.com/t1sk3/ream/issues/84)
- [ ] **TOG-05 · Only view**
  1. Let B in with *Only view*. On B, try to type, and write a comment and a chat message.

  **Good when** B cannot change the text, and A gets the comment and the message.
- [ ] **TOG-06 · The connection drops**
  1. Turn off the network of B. Change different lines of one file on both.
  2. Turn it on again, and wait. *Look now* in the status bar of B looks at once.

  **Good when** B comes back by itself, your caret and tabs stay where they were, and both have all changes, none twice.
  **Settles:** a part of [#129](https://github.com/t1sk3/ream/issues/129), merging what was changed offline.
  **Settles:** [#98](https://github.com/t1sk3/ream/issues/98)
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

- [ ] **TOG-15 · A folder with hidden files**
  1. Make a folder with a text file, and on each computer a hidden file of its own in it, such as `.gitignore`.
  2. On B, rename the folder. Then move it into another one.
  3. Close the project on B, rename the folder on A, and open the project on B again.

  **Good when** the hidden files are in the renamed folder on both, each with its own text, and the old folder is gone.
  **Settles:** [#101](https://github.com/t1sk3/ream/issues/101)

## Going on by itself

With two computers on two networks, if you can. The guide [Working together live](https://github.com/t1sk3/ream/blob/master/docs/how-to/working-live.md) says how it is meant to work.

- [ ] **TOG-16 · Several days without a new invite**
  1. Share a project from A once, and let B in. Then use it for several days: close and open the project, Ream and the computers in any order.
  2. Change files on both sides, also while the other one is away.

  **Good when** nobody shares or joins again, B comes in without a question, and both have the same files in the end.
  **Settles:** [#94](https://github.com/t1sk3/ream/issues/94), [#95](https://github.com/t1sk3/ream/issues/95), [#96](https://github.com/t1sk3/ream/issues/96), [#98](https://github.com/t1sk3/ream/issues/98)
- [ ] **TOG-17 · It is clear that a project is shared**
  1. Open the project on A again, and look at the status bar without knowing what to look for. Ask someone else too.
  2. Click *Stop sharing* there. Close Ream, start it again, and open the project.

  **Good when** you see at once that others can join, and after *Stop sharing* the project is not shared any more, also after the restart.
  **Settles:** [#95](https://github.com/t1sk3/ream/issues/95)
- [ ] **TOG-18 · Who can come back**
  1. In the session window on A, try the three choices under *Who can come back later*, each with B leaving and coming back.
  2. Click *Remove* for B while B is not there. Open the project on B.
  3. Make a *New invite* on A, and join with it on B.

  **Good when** each choice does what the text below it says, B is refused after *Remove* and told so, and with the new invite A is asked about B.
  **Settles:** [#96](https://github.com/t1sk3/ream/issues/96), [#97](https://github.com/t1sk3/ream/issues/97)
- [ ] **TOG-19 · While the host is away**
  1. Close Ream on A. On B, open the project, read the status bar, and write for ten minutes.
  2. Open the project on A.

  **Good when** B says that it waits for the host and how old the last changes are, nothing disturbs the writing, and the changes are merged within five minutes, or at once with *Look now*.
  **Settles:** [#98](https://github.com/t1sk3/ream/issues/98)

- [ ] **TOG-21 · An older LaTeX file**
  1. Share a project with a `.tex` file in Latin-1. Open it on A and B, type an ü on one, and save.
  2. On A, click *Windows-1252: convert to UTF-8…* in the status bar and *Convert*. Then type on both, in different lines.
  3. Do the same with another such file in a sealed project, and wait each time until both have the changes.
  4. Share a project with a third such file, and close it on both. On A, turn off sharing again for this project and open it. Convert the file, share the project, and join on B. Type on both at the same time.

  **Good when** the letters are right on both, the change arrives after saving, you see each other type after converting, and no second copy of the file appears.
  **Settles:** [#178](https://github.com/t1sk3/ream/issues/178), [#95](https://github.com/t1sk3/ream/issues/95)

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
  **Settles:** [#128](https://github.com/t1sk3/ream/issues/128), [#176](https://github.com/t1sk3/ream/issues/176), and a part of [#129](https://github.com/t1sk3/ream/issues/129)
- [ ] **TOG-12 · Change the key**
  1. On A, click *Change the key…*, and save a change before B has the new invite. Wait until B has synced.
  2. Paste the new invite on B.

  **Good when** B gets that change too. Someone who keeps the old invite gets nothing new.
  **Settles:** [#181](https://github.com/t1sk3/ream/issues/181)
- [ ] **TOG-20 · Copies that differ, after the update**
  1. Take a project in a synced folder that you used with 0.10.4 on both. Install the new version on both, and open the project on each, with the sync program running.
  2. Compare the two folders with another program, and look through a text that you both changed.

  **Good when** both have the same files in the end, nothing that someone wrote is gone, and no line is there twice.
  **Settles:** [#176](https://github.com/t1sk3/ream/issues/176)

## Your own server

- [ ] **TOG-13 · A project on a server**
  1. Set up `ream-node` with [the guide](https://github.com/t1sk3/ream/blob/master/docs/how-to/own-server.md), and choose *Keep “…” on your server*.
  2. Close Ream on A. Join on B with the invite to edit, and change a file. Then open the project on A.

  **Good when** B comes in without A, and A gets the change.
- [ ] **TOG-14 · The server is away**
  1. Take the project off the server, and put it there with *Keep it sealed*. Let B join.
  2. Stop the server. Change a file on A and save, twice. Start the server again.

  **Good when** Ream lets you go on without the server, and both changes reach B afterwards.
  **Settles:** [#176](https://github.com/t1sk3/ream/issues/176)

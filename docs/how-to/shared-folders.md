# Working together through Dropbox, Google Drive and other synced folders

With *Share through a folder…*, a project reaches the others through a folder that a sync service keeps the same on everyone's computer. Nobody needs to be online at the same time, and the service sees only encrypted files.

## What you get, and what you do not

- What you save, and your comments, reach the others once the folder has synced. Ream looks every 20 seconds while the project is open. Changes made by two people at once are merged, never overwritten.
- You see each other's carets, and can chat, only while you are connected straight to each other (see below). Otherwise one of you can start a live session (*Work Together…*) while you work at the same time; the folder keeps everyone's copy up to date the rest of the time.
- Hidden files, such as `.gitignore`, are not shared. When someone renames or moves a folder, those in your copy of it go along, unless the new folder has a file of that name already. This needs Ream 0.11 or newer on both sides; otherwise they stay in the old folder.

## Faster while you both have it open

Tick *Connect to others who have it open* under *Work Together…*. Ream then leaves a small note in the shared folder, sealed so that only people with the invite can read it, that says how to reach your computer. Others who have the project open and ticked it too find the note once the sync program brings it, connect straight to you, and from then on what either of you saves reaches the other within a few seconds. You also see each other's carets, and "Chat" in the status bar writes to those connected; it is not saved. The note goes away when you close the project.

It is off by default. Each person turns it on for their own copy, and Ream remembers it per project. The sync program and whoever runs it can see that someone has the project open, and when, but not who or where. Pictures and other files that are not text still come through the folder.

## Step by step

1. Everyone installs the sync program and has the same shared folder on their computer, for example `Dropbox/Thesis-share`. Share that folder with the others in the sync program itself.
2. One person opens the project in Ream, chooses *Work Together… → Share through a folder…* and picks the shared folder. Ream shows an invite.
3. Send the invite privately, for example in a chat message. Whoever has it can read the project.
4. The others wait until the sync program has brought the shared folder to their computer, then paste the invite under *Work Together…* and choose their copy of the shared folder. Ream puts their copy of the project in `Documents/Ream`.

Keep the project folder itself outside of the synced folder. Only the encrypted files belong there; syncing the project folder as well makes the sync program and Ream both change the same files.

## Which service

Any program that keeps an ordinary folder the same on every computer works. Ream has been tried with plain folders, not yet with each of these services.

- **Dropbox, Nextcloud, Syncthing**: programs for Linux, macOS and Windows. Syncthing needs no account at all.
- **Google Drive**: on Windows and macOS, install Google Drive for desktop and choose its folder (the `G:` drive, or *Google Drive* in the Finder). In its settings, "Mirror files" brings changes faster than "Stream files". Google has no program for Linux: use [rclone](https://rclone.org) (`rclone bisync`) or Insync there. The Google Drive in GNOME's online accounts does not work for this, as it is not an ordinary folder.
- **OneDrive**: Windows and macOS; on Linux the community program [onedrive](https://github.com/abraunegg/onedrive).
- **iCloud Drive**: macOS, and Windows with the iCloud program. Turn off "Optimise Mac Storage" for the shared folder, or files may be held back.

## When it does not work

- *"The project is not in this folder"*: the sync program has not brought it yet, or you chose another folder. Wait, then try again.
- Changes arrive late: the sync program decides when it syncs. Check that it runs and is not paused.
- *"Not synced"* in the status bar: hold the mouse on it to see why. If someone has a newer Ream whose changes yours cannot read, it says which version to install. What you save still reaches the others, and after the update you get what was waiting. Ream says this since 0.11; an older one says nothing.
- *"Someone with Ream … has the project open too, but cannot connect"*: the two versions cannot connect straight to each other. The message says who needs which version. What you both save still goes through the folder.
- The disk with the shared folder was full or away: what you saved is not lost. Ream tries again until the folder has it, also after you start Ream again.
- Your copies differ, although everyone's Ream says *Shared through a folder*: Ream before 0.11 could lose a change this way after an error. Install 0.11 or newer on every computer and open the project there once, with the shared folder synced. Each Ream then sends everything it has once more and reads everything again, and the copies become the same. Nothing that someone wrote goes away; if Ream took one edit for two, a line can be there twice, which you remove by hand. If someone cannot update yet, *Change the key…* on the computer that has the missing text sends all of it again as well; then everyone needs the new invite.
- Someone should no longer get changes: *Change the key…* makes a new invite. Send it to everyone except them.

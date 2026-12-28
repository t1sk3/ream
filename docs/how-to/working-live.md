# Working together live

In a live session everyone types in the same files at the same time, sees each other's carets, and can chat. One person shares; the others join with an invite. There is no company server in between: the computers connect directly.

## Step by step

1. The one who has the project opens its folder and chooses *Tools → Work Together…* (or the button with two people), types the name others see, and chooses *Share*.
2. After a few seconds an invite appears, starting with `ream-`. *Copy invite* and send it privately, for example in a chat message. It contains the network address of your computer, so do not post it in public.
3. The others choose *Work Together…*, paste the invite, and *Join*. You decide for each person whether they may edit, only view, or not come in.
4. They get a copy of the project in `Documents/Ream`, unless they had one from before, and from then on everyone sees every keystroke.

The session lasts as long as the person who shares keeps it open. The invite stays valid after that: when they share the project again, the others join with the same invite, and whoever was let in before comes in at once. See [Who can come back](#who-can-come-back).

To leave without ending it for the others, they choose *Hand over* next to someone who may edit: that person goes on as the host, and everyone moves there with their copy, the one who shared too. Everyone keeps their copy afterwards; the next session merges what each changed in the meantime.

## Who can come back

The person who shares chooses this in the session window, under *Who can come back later*, for each project:

- *Everyone with the invite*: the invite stays valid the next time. Whoever you let in before comes in without asking you, and may do what they could do before. You are asked about everyone else.
- *Only friends*: the invite ends with the session. Friends whom you let in before come in without asking you.
- *Nobody*: the invite ends with the session, and you are asked about everyone who joins.

People who can come back but are not here are in the list too, with "not here, may come back to edit" or "to view". *Remove* stops someone from coming back, also when they are not here. To let them in after all, make a *New invite* and send it to them.

Ream knows people by a key on their computer, not by their name. On another computer they are asked about again. If you have two sessions at the same time, only the first one has your own key; invites from before do not work in the second. A project that you move, rename or copy to another folder needs a new invite.

## Tips

- **Different versions of Ream** can share as long as they do it in the same way, which has been so since 0.8.0. The same version for everyone is still best. When two versions cannot share, the one who joins is told which version the host has and who needs to install which, such as "The host has Ream 0.9.0, which cannot share with this Ream 0.8.1. Install Ream 0.9.0 to join."; the host sees who tried to join with which version, and which one of the two needs an update. Ream 0.8.0 and older say only that the versions differ.
- **The coloured circles** in the status bar are the others. Hold the mouse on one to see which file they are in, and click it to go there.
- **New, renamed and deleted files and folders** are the same for everyone who can edit. What someone else deletes goes to your trash. If you had just typed in it, it stays open, and only saving it brings it back.
- **Hidden files**, such as `.gitignore`, are not shared, and nobody hears which ones you have. When someone renames or moves a folder, those in your copy of it go along. One stays in the old folder if the new one has a file of that name already, and all of them do while someone still has a shared file in the old folder, or when the host or the one who renames has a Ream from before 0.11. When someone else deletes a folder, your hidden files in it stay.
- **LaTeX files that are not in UTF-8** are shared as a whole each time they are saved, without seeing each other type. [Convert them](latex.md#older-files-that-are-not-in-utf-8) first.
- **Follow** jumps to wherever someone else is in the project, until you type or scroll yourself.
- **Friends**: during a session, add each other as friends. Next time you can join each other without a new invite, though the one sharing still lets you in the first time.
- **New invite** replaces the invite you sent, if it reached someone it should not have. Those already in stay, but need the new one to come back, unless they are friends.
- To work together **without being online at the same time**, see [synced folders](shared-folders.md) or [your own server](own-server.md).

## When it does not work

- **"The host cannot be reached"**: the project is not shared at the moment, or the person who shares it has another session open. Try again when they share it.
- **"The invite is no longer valid"**: the person who shares made a new one, or chose that invites end with the session. Ask for the new one.
- **It takes long to connect, or is slow**: when the computers cannot reach each other directly, as on some school, company or hotel networks, the connection goes through a public relay. That relay passes on encrypted data it cannot read; it is slower, but works in most places. A relay of your own is possible too: see *Use your own relay…*.
- **"They do not have you as a friend yet"**: ask for an invite instead.

# Working together live

In a live session everyone types in the same files at the same time, sees each other's carets, and can chat. One person shares; the others join with an invite. There is no company server in between: the computers connect directly.

## Step by step

1. The one who has the project opens its folder and chooses *Tools → Work Together…* (or the button with two people), types the name others see, and chooses *Share*.
2. After a few seconds an invite appears, starting with `ream-`. *Copy invite* and send it privately, for example in a chat message. It contains the network address of your computer, so do not post it in public.
3. The others choose *Work Together…*, paste the invite, and *Join*. You decide for each person whether they may edit, only view, or not come in.
4. They get a copy of the project in `Documents/Ream`, unless they had one from before, and from then on everyone sees every keystroke.

The session lasts as long as the person who shares keeps the project open. Closing the project or Ream only pauses it: opening the project shares it again, with the same invite, and whoever was let in before comes in at once. See [Opening a shared project](#opening-a-shared-project) and [Who can come back](#who-can-come-back).

To leave without ending it for the others, they choose *Hand over* next to someone who may edit: that person goes on as the host, and everyone moves there with their copy, the one who shared too. Everyone keeps their copy afterwards; the next session merges what each changed in the meantime.

## Opening a shared project

When you open a project that you shared before, Ream shares it again, in the same way as last time: with the same relay, or with the public ones. The status bar says so. As long as the project is shared, *Stop sharing* is next to the names in the status bar.

- **To end it**, choose *Stop sharing*, in the status bar or the session window. Nobody can join then, also after a restart, until you choose *Share* again. The invite still works after that; make a *New invite* if it should not.
- **To share this project only by hand**, clear *Share this project again when I open it* in the session window.
- **To turn it off for all projects**, clear *Settings → Working together → Share projects again when they are opened*.

Ream only does this for projects that you shared with 0.11 or later, and not for a copy of the folder. A project on a server or shared through a folder keeps its own way. After you hand a project over to someone, it is not shared by itself any more: whoever is to host it next time chooses *Share* once. If the network or your relay does not work, Ream tries again after a while, and the status bar says "Not shared at the moment". If you have the project open in two copies of Ream, only the first one shares it. The same goes for two different projects at the same time: the second one waits until the first is closed.

## Opening a project that you joined

A copy of a project that someone else shares goes on by itself too. While you have it open, Ream looks now and then whether the host has it open. When they do, both copies are brought up to date: what each of you changed apart is merged, and a file that one deleted while the other changed it is kept. Your caret, tabs and windows stay as they are.

While the host is not there, the status bar says "Waiting for the host", and how long ago the last changes of the others came. You can go on working. *Look now* next to it looks at once. Ream itself looks again after some seconds, then less and less often, up to about every five minutes, and also when your computer gets on another network or back on one. One look can take 40 seconds.

- **To leave the project**, choose *Leave* during a session, or *Leave the project* in the window while the host is not there. You keep your copy.
- **To go on with this project only by hand**, clear *Go on with this project when I open it* in the same window. *Look now* in the window still works.

Ream stops looking when the host did not let you in, removed you, stopped sharing or made a new invite, and says so in the status bar. If the host is to let you in again, join again with their invite. It can only hear this from a host it reaches: if the host stopped sharing while you were away, that looks the same as a host who is not there, and Ream keeps waiting until you leave the project.

This works for projects that you joined with 0.11 or later, for as long as the copy stays in its folder. With two projects of others open at the same time, only the first has your own key, so the second one waits. After a project was handed over, it only goes on by itself once the new host has shared it with *Share* and you joined with that invite.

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

- **"The host cannot be reached"**: the person who shares does not have the project open, stopped sharing it, or has another session open. Try again when they have it open.
- **"The invite is no longer valid"**: the person who shares made a new one, or chose that invites end with the session. Ask for the new one.
- **It takes long to connect, or is slow**: when the computers cannot reach each other directly, as on some school, company or hotel networks, the connection goes through a public relay. That relay passes on encrypted data it cannot read; it is slower, but works in most places. A relay of your own is possible too: see *Use your own relay…*.
- **"They do not have you as a friend yet"**: ask for an invite instead.

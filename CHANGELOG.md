# Changelog

## 1.0.0

**The first full version, after two previews.** Client and server are both 1.0.0. It works together with 0.9.0 and newer, so everybody can update when they like. Where everybody needs this version, it says so below.

**What changes without a click of yours:** in a squad, only the leader and officers can invite strangers, and a soft sound tells you when a friend or somebody in your squad goes down. What you send stays as you have set it.

- **The panel comes with Verseband, and has a button beside the uplink.** A click shows it, another one hides it, also while the window is docked. Hidden, it goes on, and so does the overlay.
  *Download*, *Update* and *Start* under *Settings > Apps* are gone: an update of Verseband brings the panel, too.
- The panel was in the folder `apps` before. You can delete that folder. If you have changed the panel's look, copy `apps/examples/panel/page` next to `verseband-panel.exe` first.
- **Inviting a stranger to your squad is one step for each of you.** *Form a squad* is now *Invite to squad*. You hold, they hold, and they are in: there are no six digits to compare any more.
  A picture shows who goes where. What it costs: a dishonest server could take the squad code on the way and join, so invite strangers only on servers whose owner you trust. Friends still compare a number.
- **The news say who joined the squad and who invited them,** such as *Bob joined the squad, invited by Ada*. Who came with a code only *joined the squad*. Everybody needs this version for it.
- **A page for the whole operation.** *Operation*, beside *Home*, is there as soon as your squad is split up. Your own squad stays on top, with everybody's state. Below it, *Overview* shows each squad and who needs help, *Arrivals* who is at the rally point,
  on the way or elsewhere, and *Manage* assigns people. A click on a squad opens it. This replaces the wing manager.
- **A rally point for everybody.** The leader or an officer picks one of the 1,000 known places: where people are comes first, and typing searches. Everybody in the squad sees the same one, and how far each of them is.
- **Officers.** *Promote* on the page *Manage* makes somebody an officer, who can invite strangers, assign people to squads and set the rally point. This is what was called *Can assign*. Only the leader and officers can invite strangers now. Every member still has the squad code and can pass it on.
- **A squad can require its members to share something:** ship, condition, place, status. Whoever starts the squad chooses that before it starts, shares it too, and nobody can change it later. Whoever joins sees it first and holds to agree. What you share otherwise is as before once you leave.
  Everybody needs this version for such a squad. Older ones cannot show it, so they do not get in. Squads that require nothing work with older versions as before.
- **The leader can close a squad or wing for everybody:** *Abandon squad*, behind *Squad code*. *Leave squad* is still for going alone.
- **The window speaks German, too.** The two letters beside *Settings* change the language at once. At the first start it is that of Windows, or English. More languages can be added as one file each, see `CONTRIBUTING.md`.
- **Who needs help is in order now:** the most urgent first, then the nearest. These lines pulse, and if not everybody fits, the last one says how many more there are. Who is down and under fire shows as *Down*.
- **A soft sound when a friend or somebody in your squad goes down.** The mute silences it.
- **A short API guide in the window,** under *Settings > API guide*: strangers, squad, wing, friends and app control, with examples to copy.
- In the settings, *Apps* is now *API*, and *For developers* is *Demo mode*. It and the guide belong to *API*. The file with the address of the API is in the guide, and the licences are under *You*.
- `Verseband-examples.zip` is no longer part of a release. The code is in `examples`, as before.

## 0.10.2

- **The panel and the overlay show who can still be helped up.** Whoever is down gets a flat line with a blinking *AID*, comes first, and lights up three times when it happens.
  Whoever is dead gets a skull for 15 seconds, and then no longer counts as needing help.
- Fixed: the panel's map stayed empty with real players, and *By place* put everybody in a system into one group. The simulated players now name their places as the game does.
- Fixed: in the panel, a side of a shield below 35 % was missing instead of red.
- **Servers look for updates every 15 minutes,** no longer every six hours. A version that does not start with a server's settings is tried again only after six hours.

The server goes from 0.10.0 to 0.10.2, so that both have the same number again. Both still work with 0.9.0 and 0.10.0.

## 0.10.1

- **You can update right at the start.** The bar with *Update now* was covered while Verseband asked *As last time?*, so you had to answer first. Now it stays free, also above every
  other sheet. After the update, you are asked again.

The server stays at 0.10.0.

## 0.10.0

**The second preview of 1.0.** It works together with 0.9.0, on servers of both versions, so everybody can update when they like. What needs this version
on both sides says so below. A server takes its new version by itself.

**What changes without a click of yours:** your friends stay connected while the game is closed, you are in one squad at a time on all servers together, and on
servers that are new to you, strangers see your status.

**Squads**

- **A wing: split up into squads.** Everybody with one squad code, up to 100 people, can go into squads with fixed names, Alpha to Juliett. Everybody picks
  their own with *Split up*, below the squad's list, and the leader can assign others. Your own squad is open with everything they send. The others are one line each:
  how many are there, who needs help, and what they do. Opened, they show who and where, without hull and shields. *Show what they send* still has all of it.
  An invite can lead right into a squad. Nobody has to use it, and nothing is hidden from anybody. Players with 0.9.0 can stay in it, under *No squad*.
- **The wing manager** puts one person or many at once into a squad: tick them, click the squad. The leader can let up to 10 others do that, too, and take it back.
  Everybody can be assigned, also the leader. Who was just assigned stays there for 3 seconds before they can change it.
- **The lead can be handed over:** tick somebody in the wing manager, then *Make leader*. If the leader leaves or loses the connection, it goes to whoever has been there the longest
  of those who can assign, and only without any of them to whoever has been there the longest. Both need a server with this version. On an older one, it is always who has been there
  the longest.
- **Icons for squads:** light fighters, bombers, on foot, mining, medical and 19 more, from a round menu like the one for the status. Who leads can set all of them,
  everybody else that of their own squad.
- **One squad at a time, on all servers together.** Before, each server could have one. If you join or start one on another server, you leave the first, and the window says so before you
  hold. That happens only once you are in the new one, so a wrong code costs you nothing.
- **A squad with a stranger needs a number now,** as with friends. After the yes you both see six digits. Compare them by voice or in the game's chat, and both click *It is the same*. Only then the
  squad code goes out. Without it, a dishonest server could have put itself between the two of you and joined your squad. Both need this version. If somebody with an older one asks you, a message says so.
- **Nobody can throw you out of your squad from its door any more.** Somebody who knew only the five public letters of a code could make a member's connection break again and again.

**Friends**

- **Friends stay connected without the game.** Start the uplink before the game, or close the game while it runs: your friends see your callsign, your
  status and *Not in game*. When the game is there, they get the rest again. Friends with 0.9.0 see it, too. Squad and strangers wait 2 minutes as before.
- **A friend in your squad sees everything you give them.** Until now, the values of the squad could hide those for friends. And for friends with values
  of their own, one part of the condition that you had not given kept back hull, shields and health as well.
- **Add a friend from the strangers** as from the squad: ask, accept, compare a number. They see your in-game name when you ask, you see theirs
  when they accept, and both hold a button for it. Both need this version.
- **No more friend codes in the window.** *Add friend* lists everybody whom you can ask right now, from your squad and from the strangers. Your friends stay.
  The terminal still uses codes, because it cannot ask anybody.
- **You see who your friends are now.** Under the name from your list stand their callsign, if they have changed it, and their in-game name. A new one arrives within a second or two.
- **Another in-game name makes you somebody else.** Verseband then stops all uplinks, gives you a new ID, and your friends list is empty. So nobody can tell that the
  two names belong together. Nothing goes out under the new name before that. Your callsign stays until you change it.
- **Another callsign of a friend is a line in the news.** The names are not kept on your disk, only marks by which a change shows.
- **Nobody is added without an in-game name.** Both must be known.
- **Friends can see whether your helmet is on,** if you give it to them: *Advanced*, a friend, *Body and suit*. It says on, off or unknown. It comes from
  the game's log, which misses some changes. Until you give it to somebody, nothing about helmets is read there.
- **Fixed with friends:**
  - *Custom values* did not always lead to the setting.
  - Adding somebody by code under a name that was taken replaced the other friend. The terminal asks for another name now.
  - Who asked right after joining a squad got *They did not accept*, and the other one saw nothing. Squad requests between strangers could get lost in the same way.
  - A friend whom you removed was missing in the squad for up to 15 seconds.
  - If the uplink ended at the wrong moment, only one of you kept the new friend.
  - Friends added in the terminal while the window was open were lost. The terminal asks you to close it first now.
  - A power cut while saving could empty your settings.

**The window**

- **The keys of the servers show more.** The squad sign is on the one where your squad is. A heart with a number, such as +2, means that so many friends are online there who are not on the
  server you look at. Point at it for their names.
- **Friends, squad and strangers are easy to tell apart.** Each has a colour, a sign and an edge of its own, in the lists, the news and under *Advanced*, with
  every ship's colours. A friend in your squad has the friends' sign behind the name.
- **The left of *Incoming* is no longer empty.** Requests with a key to answer them, who needs help, and what has just changed among your friends and in the
  squad: who came or left, another ship, a new status, trouble. It is only in the window, and gone when the uplink ends.
- **Your callsign and status** are under *Outgoing* now.
- **Tidier headings.** *Less detail* stands next to *Incoming*, and the key next to *Outgoing* is called *Show* and *Hide*. What strangers get is under *All* there.
  *Stop all* is now *Cut all*, to the right of the servers, and needs a hold of one second.
- **You see when news are old.** If somebody's messages come 10 seconds later than before or more, *Delayed by 20 s* stands below the name, and from 35 seconds on *No signal*. Before, a server that held
  them back could make somebody look healthy who had died two minutes ago. In the API, that is `late_s`.
- ***Near* means less than 1 Mm (1,000 km) now,** not 1 Gm. From there on you see the distance, such as *69 Mm* for a moon and its planet. In the API, `near` follows, and
  `distance_gm` has three places below 1 Gm.
- **Your status goes to strangers as well,** once you have set one and hold to start. On servers that you already use, your choice stays as it was: switch it
  on under *All* there. Nothing else goes to strangers by default, apart from your callsign.
- **Mute a stranger from the menu of their name.** It replaces *Hide callsigns*, which hid the very names that you click to ask somebody. If you had them
  hidden, they are shown again.
- **The taskbar icon blinks** when somebody asks for a friendship or a squad and you are in another window, also with the sound off. It stops when you open Verseband.
  It also blinks a few times when Star Citizen starts to send its telemetry and no uplink is on.
  In the window, the request has a soft shine now and then, and so has the button of another server if it came from there.
- **Verseband can open with Windows,** if you switch that on: *Start with Windows*, in the menu of the settings. It waits minimized and sends nothing until you hold to start.
- **An update is hard to miss now.** It has a large bar of its own, on every page.
- **What you have to hold looks different.** These keys are a dark frame with pointed ends that fills up. All others are clicked.
- **Advanced has a way back.** *Back* stands at the bottom left, where *Advanced* was. Esc does the same.
- **Connected servers pulse softly** at the top: a ring goes out from the sign of each one, together with the logo.
- **Who is in the game's menu** has *No data from the game* if it says nothing. Until now that read *No signal*, as if they had gone.
- **Fixed:** *Copy code* in the squad's sheet did nothing, and *For Claude Code* beside a new API key was grey without a squad.

**For apps, and for those who run a server**

- **For apps: `/v1/access`** says for each value whether it is `allow` or `not_set`, for what you give and for what your friends give you.
- **The real ships in the example panel.** Everybody flies the ship that they are in: 224 of them, as a turning picture for your own and from above for the others.
  A ship that has no drawing yet stays the plain one. Get it with *Update* under *Settings > Apps*. The download is about 5 MB now.
- **For those who run a server: harder to overload.** Connections that take nothing no longer push out others, one customer with IPv6 can no longer take all places, and key changes
  of a squad have a limit of their own.

## 0.9.0

**This is a preview of 1.0.** Tell us what does not work or is hard to understand.

**VerseSquawk is now called Verseband.** Friends, squads and settings are kept: at the first start, the folder `%LOCALAPPDATA%\VerseSquawk` becomes
`%LOCALAPPDATA%\Verseband`, and a server's in the same way. Close the old program first.

- **You can update from 0.7.0 as always.** The program then keeps its old file name, so that your shortcuts still work. In a new download it is `verseband.exe`.
- **Your own programs** find `control.json` and `api.json` in the new folder.

**One window, much less in it.** The first testers did not know where to look. So the window was built anew.

- **Friends, Squad and Strangers** take the place of IFF, Tacnet and All stations. All three are in one window, and one button starts
  and stops them.
- **One table, *Outgoing*, says what they get.** *Ready*, *Sending*, *Waits*, *Off* or *never*. Ship and condition can now be switched off for the squad too,
  and friends can get condition, flight and weapons, and money without a choice for each one.
- **Change it while it runs.** Less counts at once. More waits for one click on *Refresh uplink*, without a break.
- **Your callsign always goes along,** to strangers too. The program needs one now.
- ***Incoming* shows who is there,** in three columns. Who needs help is red and comes first. *Less detail* makes it shorter, *Advanced* shows everything,
  and what one friend gets is there as well.
- **Your in-game name always goes to friends and squad.** There is no switch for it any more. Strangers never get it.
- **Click a name** for its menu: form a squad, add a friend, see everything they send, or choose what this friend alone gets from you.
- **A squad with a stranger.** They see your in-game name first, you see theirs once they accept, and they get the code
  automatically. Both hold a button for it. If somebody declines, the other is not notified. Whoever
  is asked and has a squad already can keep it and invite the other one instead.
- **Strangers from every shard.** You see everybody on the server, and who is on another shard is greyed and marked *Different shard*, friends and squad
  too. Up to now only strangers on your own shard were there. The others learn whether you are on their shard, but not which one. The room for
  strangers has 100 places for each server now. Changing the shard no longer interrupts anything. The API has it as `shard`.
- **How far others are from you,** such as *31.9 Gm*, or *Near* below 1 Gm (1 million km). For who shares the place, is on your shard and in the same
  system. It is from place to place, so not exact, and nothing is sent for it. The API has it as `near` and `distance_gm`.
- **Up to 100 people in a squad.** It was 32. The server needs this version for it. 0.7.0 can still join.
- **The telemetry mirror is on by default,** and passes on everything: all of your telemetry and the game's actions. The switch for actions is gone. What
  counts is "Game Telemetry Actions" in the game. The API key opens the mirror too, so an app with your key can now use actions if they are on in the game.
  It has no port of its own any more: 2943 is gone, and it is at the API's address, `127.0.0.1:2952`. With the game's passphrase, an app gets only the
  mirror there and nothing of the API. `--mirror-port` is gone, too.
  *Settings > Apps* switches the mirror off, and it stays off.
- **Shorter, simpler texts** everywhere, and switching the server keeps you in the settings.
- **A start takes 1.2 seconds,** and Stop is one click.
- **The sound starts at a quarter of its volume,** and has a slider.
- **Your status.** Say how you want to play and what: *Looking for group: Mining*, *Can help: Medical*. You pick it from a list and a wheel,
  so nobody can send texts with it. Friends and squad get it, strangers only if you switch that on. If you made your choices with 0.7.0, it is
  off until you switch it on. The API has it as `intent`, and an app can set it.
- **Full screen,** which shows more people and more about each of them, with the table always beside them. *Dock* leaves only the big button. In between, the window has a smallest size now.
- **What to do next** stands out: a checklist while the uplink is off, and a frame around what is missing or waits for you.
- ***Home* and *Settings*** are side by side at the top, and small signs show how each connection is.
- **Apps** can restart what you started with the mouse, if you have switched that on. There is no second hold for it any more.
- **The API is always open** while the window is, also without the uplink, and has its place on the main page, with its key. *New key*
  ends the old one at once. The switch for it is gone: if you had it off, it opens again, but only with a key. The passphrase from
  0.7.0 is called *API key* now and goes on working.
- **The API's port is 2952 now,** ten more than the game's own telemetry. It was 8480. A program that reads the address from `api.json` finds it by
  itself. In others, change the port, or set 8480 under *Settings > Apps*. A port you chose yourself stays.
- **No sound any more** when you get into a ship or change it. The colours still follow.
- **For an AI:** a program such as Claude can ask who is there and who needs help, through a built-in MCP server. It only reads. An AI
  usually sends what it reads to its provider, so what you agree to now says that apps of others can do that too.
- **A panel for your second screen,** as an example of what the API can do: who is online, in 16 colour themes or the colours of your ship,
  with your ship on a turning table and a map. It can snap to Spooner Systems, and has a small see-through overlay for the game. Get it
  with a click under *Settings > Apps* and start it there. It then needs no key: it gets one of its own that can only read, and that ends with it.
  You can change its look. It is also a download of its own, *Verseband-examples.zip*.
- **Several servers at once,** up to 5. Give each a name that only you see, such as *Steven's Org Server*. A list at the top chooses which one you
  look at, and what is on always stands beside it. Each has its own squad and its own choices. A friend who is on two of them is one contact in
  the API. An invite to another server does not end your squad any more. In the API, `servers` is new, and all the rest is as it was.
- **The server updates itself.** It gets new signed versions and starts again with them, and squads go on. `--no-auto-update` switches that off. A
  server with 0.7.0 needs `versesquawk-server update` one last time, and has to be started again after that.
- **Client and server compare their versions.** If one is too old for the other, you read which one, and nothing is sent. The settings
  show the version of each server.
- **A port that is taken** does not keep you off air any more. The main page says so.
- **Gone:** the monitor, the wall of instruments, the scope, the log and the Board. If you updated, `versesquawk-board.exe` is still in
  your folder. You can delete it. The demo now shows its made-up players in the window.

It understands 0.7.0, and 0.7.0 understands it. Friends with 0.7.0 do not see the condition, flight and money that they get without a
choice of their own. Nobody with 0.7.0 sees your status. Strangers
with 0.7.0 and with this version do not see each other, because the older one still has a room for each shard.

## 0.7.0

**Everybody has to update together, the server too.** This version does not understand older ones, and says so. 0.6.0 was
never released, so its changes are in here as well.

**If you use the API, you have to do something:** the password in `api.json` is gone, only the address is there. Make a
passphrase, as described below, and paste it into your program. Until there is one, the API stays closed. Your nets do not
need it.

**On the nets**

- **Decide for each friend what they see** on IFF: 158 values, from your ship's hull to your money. *What friends may see* is on
  the page of IFF. More needs your hold, less counts at once. Without a choice of your own, friends get what they got before. A
  friend's values show next to yours when you point at one.
- **All stations has real keys.** Until now, one key made from the shard's ID opened everything that was said there, also in
  old recordings. Now everybody who listens has a key of their own for each visit, and you seal your messages for those who
  listen now. Who comes later can open only your last message and what follows. It is still a public call: any stranger on
  your shard can listen.
- **You see how many listen** on All stations, also those who say nothing.
- **Mute strangers** on All stations, or hide all their callsigns. Only you know about it. The API leaves them out as well.
- **Copied callsigns are marked.** If somebody has the same callsign as your friend, your squad member or you, or one that
  looks almost the same, a note at the contact says so. Nobody is blocked. The API has it as `note`.
- **Nobody can pass for somebody else on another net.** That a contact on All stations is a member of your squad now needs a
  proof from both.
- **Only one can take others out of the squad:** whoever has been in it the longest. When they leave, the role passes on. Until
  now, every member could do it. Letting others in and making a new code is still open to all.
- **Cleaner callsigns.** Every script is welcome. Signs that nobody can see, letters under a heap of marks, and names like
  *You* or *Server* are not. If two contacts have the same name, one shows as *Ada 2*.
- **Friends see each other at once** after they have added each other. Until now it took up to 15 seconds.

**In the window**

- **Restore your last state.** At the next start, the window offers once to bring back the nets you were last on air with. It
  lists what each would send and to whom, and one full hold does it all, with a start-up of its own. *No* forgets it.
- **Back by itself.** If the game's telemetry is back within 2 minutes, your transmissions go on, and you hear it. The terms
  say so. All stations goes on only on the same shard.
- **Connect without the game.** It has to run only to transmit.
- **A switch for each net.** Connecting has a switch of its own now, with another look and sound than the big button, which
  only transmits. Hold the switch for a second to disconnect.
- **The monitor has a place of its own** beside the console. It repeats your ship's instruments as your squad, your friends or
  strangers get them: hull, a ring for the shields, fuel, location. Green goes out now. It also says who gets it, what they do
  not get, and when the next message goes out. *Advanced* is a wall with all instruments, each with who gets it. A dark one
  stays on your computer, and money, CrimeStat and contract are covered. *All values* has the full list. *Hide* and *Monitor*
  close and open it, also for the next start. The tab beside the terms is now *Log*.
- **Friends on the IFF page.** Add and remove them there.
- **All stations is on the left now,** then IFF, then Tacnet. The first page no longer asks for the squad code.
- **VerseSquawk runs once.** If you start it again, the window that is already open comes to the front.
- **An icon** for all programs, and new sounds for clicks.
- **A smaller folder.** The licences are inside the programs now instead of in files beside them.
  `versesquawk-terminal licences` shows them. If you update from 0.5.2, you can delete the old licence files.
- **Fixed:** the first click on the pin, which keeps the window above the game, could do nothing.
- **Fixed:** a telemetry passphrase that you typed counts for the mirror too, also if the game's settings have another one.

**For other programs and developers**

- **One passphrase of VerseSquawk's own for all of your programs.** It opens the API, the control and the mirror. You make it
  under *Settings > For developers*, or with `versesquawk-terminal passphrase`. It is shown once, and a new one ends the old one
  everywhere. The page in the browser and the Board ask for it too. The mirror goes on taking the game's passphrase as well.
- **Control from other programs**, such as one for a Stream Deck: connect, transmit, cut and disconnect from a key. It is off by
  default, needs VerseSquawk's own passphrase, and answers this computer only. After each start, you allow it in the window with
  one hold, for each net or together with *Hold to restore*. The window always shows what is on, whoever switched it, and a cut
  always wins over a transmission that is on its way. See the manual.
- **The Board has a new view, *Everything*:** each value that the API has of everybody, sorted into friends, squad and strangers,
  with what has just changed. Point at a value to see where your own program finds it. If you turn on control from other
  programs, the Board can have buttons for your nets as well.
- **The demo** lets you choose how many made-up friends, squad members and strangers it has and what happens to them, and can
  open the Board with it.
- **New in the API:** contacts have `name`, a name to show that nobody else has, and `lead`. The nets have `muted` and `lead`.

**If you run a server**

- **Update it to 0.7.0 with `versesquawk-server update`,** at the same time as the players. The server has releases of its own
  from now on, because it changes less often than the client. 0.7.0 finds them, older servers cannot.
- **Private servers.** With `--private`, a server lets in only who has its code. `versesquawk-server new-code` makes the old
  code worthless.
- **Squads outlive a restart of the server.** They go on by themselves, with the same code and the same key. The server still
  keeps nothing on its disk, and gets no key by it.
- **Harder to crowd out.** If the server is full, connections that do nothing make way, and squad members who have lost the
  connection still get back in. Too many new connections from one address are slowed down.
- **Fixed:** who gave up a kept place in a squad could stay in it as "away" for some minutes.
- **Fixed:** programs on the server's own computer are now recognised as such over IPv6 too.

## 0.5.2

It works together with 0.5.0, so not everybody has to update at the same time.

**If you have 0.5.0, download this version once by hand.** Its *Update now* looks for single files that are not there any
more. From 0.5.2 on, *Update now* works again.

- **Join and leave your squad on the Tacnet page.** Type or paste a code or an invite there, or leave it empty for a new
  squad. *Leave squad* is there as well. You no longer have to go back to the first page for it.
- **Disconnect** is right beside the big button now, also in the dock. Hold it for one second, so that a slip does not cost
  you your squad.
- **All stations without a setting in the game.** Your shard comes from the game's log now. In the menu, the window says
  *Comm array disconnected*, and it connects by itself when you enter the game world.
- **For developers:** the settings have the API's switch, port and documentation, and a demo that fills the API with made-up
  friends, squad members and strangers. So you can test an overlay without a squad or the game.
- **One download for the client.** All its programs are in one .zip, and updates take them from there. The server is a
  separate file.
- **Licence.** VerseSquawk is under the MIT licence now. The file `LICENSE` is in the download.
- The manual says how to run the server behind Cloudflare and another proxy, and what has been tested by now.

## 0.5.0

All programs have to be updated together: this version does not talk to older ones.

- **All stations.** Everybody on your shard can see you, if you want: only your callsign and your location. It has its own terms.
- **Far less traffic.** A message goes out when something changes, and otherwise every 15 seconds. Alerts go out at once.
- **Mirror.** Your own telemetry for other programs on this computer, exactly as the game sends it.
- **Board.** A second window that shows everybody at once, for up to 100 people.
- **Updates.** The client and the server say when there is a new version, and install it if you want. Only releases signed with our security key are installed.
- **Take somebody out of the squad.** And whenever somebody goes, the squad gets a new code by itself.
- The squad code is covered until you click it.
- Another choice of what you share no longer costs you your place in the squad.
- Many fixes from our security audit: nobody can throw you off the net with the first half of a code, fill the server, or keep listening after they left.

## 0.4.0

- Tacnet and IFF at the same time, squads with a short code, friends, the window, and the API on your own computer.

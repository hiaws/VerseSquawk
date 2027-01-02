# Manual

What is not in the [README](../README.md): friends, squad and strangers in detail, several servers at once, a server for others, the mirror and the API.

## Try it

```powershell
powershell -ExecutionPolicy Bypass -File build.ps1
dist\verseband-server.exe
```

The server shows a *server code*. Start the client and paste it. That works without the game. Friends can also see you without it. For the squad and strangers, it has to run:

```powershell
dist\Verseband\verseband.exe
```

The same client without a window, in the terminal:

```powershell
dist\Verseband\verseband-terminal.exe
```

The terminal client asks what to share, shows everything once more, and starts only when you type `SHARE`. Ctrl+C stops.

Your squad then needs two things from you: the server code once, and the *squad code* that the window shows, such as
`K7M2Q-83TF`. Or send them the invite, which has both in it.

For several clients on one computer, give each its own `--home FOLDER` and `--api-port PORT`. Without the game:

```powershell
python tools\fake_game.py --passphrase test --recording RECORDING.jsonl
dist\Verseband\verseband.exe --game-port 2950
```

With `--game-port` alone the client asks for the passphrase (here `test`), so that the real one goes to the real game
only. Otherwise it reads it from the game's settings. The stand-in for the game needs Python with `grpcio`, the SDK's
generated Python files and a recording, which are not in this repository.

Both take the same options, and share the id, the friends and the trusted servers. The terminal client runs one
of the three connections.

## Friends, squad and strangers

The uplink is three connections, one for each group of people. In the window you start and stop them together. Each has its
own keys and its own temporary id.

| In the window | In the terminal and the API | Who gets it | Always sent | You choose |
|---|---|---|---|---|
| **Friends** | IFF, `iff` | Only people who added you and whom you added | Callsign, name | Ship, condition, place, status, flight and weapons, money and record. For each friend also something else, see "What friends may see" |
| **Squad** | Tacnet, `tacnet` | Everyone who was let in with the squad code or the invite, up to 100 people | Callsign, name | Ship, condition, place, status |
| **Strangers** | All stations, `stations` | Everyone on the same server, on any shard, up to 100 people | Callsign | Place, status |

- **Name** is your in-game handle. Friends and squad always get it, so there is no switch for it. Strangers never do, unless you invite one to a squad
  or become friends with one of them, see "A squad with a stranger" and "Friends". Names can be spoofed. A friend is one because
  of the code, not the name. Nobody else in the squad can see who your friends are.
- **Ship** is its name, and what you do with it, such as flying or landed.
- **Condition** is your health, downed or dead, and alerts for missiles, incoming fire and damage. With the ship also your
  seat, hull, shields, fuel, mode, countermeasures and warning lights. If it is off, nobody there sees that you need help. The
  game has no value for "in combat", so the alerts are what it does show.
- **Place** is where you are, as the star map names it, and with ship and condition also where a quantum jump goes.
- **Status** is what you set yourself: how you want to play, and what. See "Your status".
- **Flight and weapons** and **Money and record** are for friends only. The first is all values of these two groups, the
  second your balance and your CrimeStat.
- Somebody whom you hear in several ways is one contact. Between squad and friends this works for friends only. Your squad and
  your friends also learn which of the callsigns among the strangers is you. The terms say so.

- **Each group has a colour and a sign,** the same in every ship's colours: friends blue with a heart, squad pink with three triangles, strangers grey with
  a globe and a dashed edge. A small sign behind a name says that this one is in the other group, too. Red stays for who needs help, green for what is sent.
- ***No data from the game*** means that somebody is connected but their game says nothing, such as in its menu. *No signal* means that they are gone.
- ***Delayed by 20 s*** means that their messages come that much later than before, so what you see is that old. Their connection is slow, or the server holds them back. From 35 seconds
  on it counts as *No signal*. A server that holds back everything from the first message on is not noticed, because that looks like a clock that is wrong. That works for 2 minutes at most.

### Your status

The status has its own row under *Outgoing*. Click it to say one or both of these:

- **How you want to play:** Solo, Looking for group, Looking for more, Can help, Needs help, Busy.
- **What you do,** on a wheel. Four groups are inside, and what belongs to the chosen one is around them. A group alone is enough, too.

| Group | In it |
|---|---|
| **Missions** | Bounties, Mercenary, Heavy mission, Contested zone, PvP |
| **Industry** | Mining, Salvage, Hauling, Trading, Crafting |
| **Support** | Medical, Escort, Transport, Refuel and repair, Ship crew |
| **Free time** | Exploring, Racing, Event, Learning, Roleplay |

- What you choose counts at once, and *None* in the middle takes it away. A click elsewhere or Esc closes the menu.
- *Goes to* chooses who gets it. That is the same as the buttons beside it in the table. At first, all three do. If you had
  made your choices with an earlier version, they stay: up to 0.9.0, strangers did not get it until you switched it on.
- **It goes out at once,** without another agreement, to those who get it. It is the same on all your servers.
- **There are only these words.** Nobody can write a text of their own to you with it.
- *Needs help* here is only a word. It raises no alarm. That comes from the game, when you are down or under attack.
- It is not saved: it is gone when you close Verseband. Without the game, only your friends get it.

## Distance

- **How far others are from you** stands beside their place, such as *31.9 Gm* or *69 Mm*. 1 Gm is 1 million km, 1 Mm is 1,000 km, and less than that is
  *Near*. The planets of Stanton are 23 to 60 Gm apart. If only the planet is known, its middle counts.
- **It is from place to place, not exact.** The game says at which place somebody is, and not where exactly. The distance is a straight line between
  the two places.
- **You see it only for who shares the place,** is on your shard and in the same system as you. In open space, during a quantum jump and
  at places that Verseband does not know, there is none.
- **Nothing is sent for it.** Your program works it out by itself, from a table of places. Whether you share your own place makes no difference to what
  you see.

## Strangers

- **Everybody on the server is there,** whatever shard they are on. Who is on another one is greyed and marked *Different shard*, and stands
  below the others. That also goes for friends and squad. A stranger who is in the menu has *Not on a shard*.
- **Which shard.** The game writes it into its log, `Game.log`, whenever you enter the game world. Your program looks only
  for that in there, and for your helmet while a friend gets that, see "What friends may see". If it cannot find the
  log, *Game Telemetry Debug Info* helps, under *Options > Comms, FOIP, VR & Head Tracking*: then the telemetry says the shard too.
- **On no shard,** such as in the menu of the game, everything runs, but nobody can be compared with you, so nobody is marked.
- **What the others learn.** Your program makes a mark from the shard's ID, the server's certificate and your temporary id (Argon2id, on
  purpose slowly), and sends it sealed with the rest. Only a program that has the same ID gets the same mark. Others see that you are on another
  shard, but not which one. Whoever tries out all IDs can find it out.
- **Your messages are sealed for those who listen now.** Everybody who listens has a key of their own, new for every
  transmission. You make a key for what you say and seal it for each listener. It changes with every message, and is
  replaced when somebody has left and every three minutes. So who comes later can open your last message and what follows,
  but nothing before. A recording opens nothing.
- **Strangers can write what they want** into their callsign and location. *Mute* in the menu of their name hides one of them until
  they start again, *Show muted* below the strangers brings all back. The terminal can show everybody as *Stranger*: `--hide-callsigns`. Your friends and your squad always stay visible. It happens only on your
  computer: nobody is told, and who is muted can still read what you say.
- **You see how many listen.** Who gets your key has to say that they are there. The window says how many of them
  say nothing.
- **The server never gets the ID,** and neither the window nor the API shows it. The server's owner can listen like everybody
  else, but only from then on and as one of the listeners that you see.
- **Treat it as public.** That is why only the callsign and, if you want, the place can be sent there.
- **If you change the shard,** everything goes on, and the marks change.
- **Strangers with 0.7.0** are not heard here, and do not hear you: they still have a room for each shard. Friends and squad are not affected.

### A squad with a stranger

Click a name for its menu: *Invite to squad*, *Add friend*, *Show what they send* or, for a stranger, *Mute*. For a friend, *Custom values* leads to what this friend alone gets from you. *Invite to squad* opens a sheet with a picture of who goes where. It says what they see, and what the squad gets.

1. **You hold *Hold to invite*.** They see your in-game name now, whether they accept or not. If you are in no squad, a new one starts.
2. **They see *Answer invitation*** under your callsign, with a sound. The taskbar icon blinks until they open Verseband. No window jumps up. A click shows them your in-game name, and says that you and
   your squad see theirs if they join.
3. **They hold *Hold to join*.** You see their in-game name, and they join by themselves. Nobody has to send a code or compare a number.

**If they have a squad already,** they choose. *Bring them into yours* keeps their squad and invites you: you see their in-game name, and get *Answer
invitation*. It asks you first, because everybody in their squad sees your in-game name then. *Join theirs* takes them out of their squad and into yours. If you leave
a squad with others in it, the sheet says so.

**If the squad requires something,** both sheets say what, and what the squad gets then includes it. See *What a squad requires* below.

**Who can invite:** in a squad, the leader and the officers, see below. It is about this button. Every member still
has the squad code and can pass it on, so for a closed squad, give it only to people you trust, or make a new code.

**The news on the left say who came:** *Bob joined the squad, invited by Ada*. Everybody in the squad sees that, if they have 1.0.0 or newer. It comes from the program of whoever invited them. Who
joined with a code that somebody passed on only *joined the squad*: no program knows who gave it to them.

- **You are not told if they decline.** You only get no answer. After 2 minutes the question is over. You can call it off before.
- **Who has said no to you** is not asked again until one of you starts the uplink anew. You can ask one stranger at a time, and the same one
  again after 40 seconds. Who is muted cannot ask.
- **Names can be spoofed.** Somebody can use another player's name.
- **If you change what the squad gets** after you have accepted and before you are in, you join only with *Refresh uplink*.
- **What you trust here.** A dishonest server could stand between the two of you, read both in-game names, take the squad code and join as the other one. Until 0.10.2, a number that you both compared
  ruled that out. So with strangers, invite only on servers whose owner you trust. Friends still compare a number.
- **For everybody else** it is sealed, and looks like the keys that all programs among strangers exchange. The server sees who writes to whom, by their temporary ids, but not what. So it can guess that two people form a squad or become friends.
- **Both need 0.10.0 or newer.** Older ones get no code. With 0.10.0 to 0.10.2, the other one still gets a number to confirm. They may ask you for it: your window shows yours after some seconds. If one of them asks you, a message says that they have to update first. If you ask one of them, they do not
  notice. In the terminal it does not work.

## Squads

- **Joining and leaving** happens in the column *Squad*. Type or paste a code or an invite there and click *Join*, or click *New
  squad*. It counts with the next start, or while the uplink is on, with *Refresh uplink*. *Leave squad* is behind the key *Squad
  code*. An invite also works where the first page asks for the server.
- **What a squad requires.** Before a new squad starts, you can choose what everybody in it has to share: ship, condition, place, status. Callsign and in-game name always go out. You share it too. Once the squad has started, nobody can
  change it, also not you or a later leader: it is part of the squad's key. In the table it says *Required*, later *Sending, required*, and you cannot switch it off while you are in the squad. When you leave, your own choice is back.
  - **Whoever joins sees it first.** An invite or an invitation from a stranger says it at once. With the short code, the squad says it at the door: nothing has been sent to it by then, and a sheet asks you. You hold *Hold to join*, or click *No*.
  - **It is about sharing, not about truth.** It makes sure that their Verseband sends these values if the game gives them. Somebody can have no status set, or a changed program.
  - **It needs 1.0.0 or newer.** Programs up to 0.10.2 get *Invalid answer from the squad* and stay out. The server can see what a squad requires, but not what you send. In the terminal, a squad may require whatever you share there.
- **The code.** The first five characters are the squad's name, given by the server. The last four are a secret that
  the server never gets. Your program proves that it knows them without showing them (SPAKE2).
- **Guessing.** After 5 wrong tries the short code is closed, and everybody in the squad is told about each. The invite
  still works, because its secret is long. Anybody in the squad can make a new code, and then the old code and the old
  invite open nothing.
- **Coming and going.** Whenever somebody comes in or is out, the squad gets a new key (MLS, RFC 9420). Who comes in
  cannot read what was sent before, and who is out cannot read what is sent later.
- **A new code whenever somebody goes.** Who left knows the old code, so it dies with their place, and so does the old
  invite. All members see the new one. Nobody has to do anything.
- **Taking somebody out.** Only who leads can, at first the one who started the squad. *Squad
  code* shows who that is. *Remove* is there, also for those who say nothing. The others are told who did it. Whoever is out needs the new code.
  Everybody else gets it by itself, and the old one lets nobody in. They are not barred: with the new code they can come back.
- **When the one who leads goes,** the role passes to whoever has been in the squad the longest of the officers, see below. If there are none, it is who has been
  there the longest of all. They are told. It passes on at once when the leader leaves, and after 5 minutes when they stop the uplink or lose the connection.
- **Handing over the lead.** Open *Operation*, it is also behind *Split up*, *Assign others*. Under *Manage*, click one person, then *Make leader* twice. It works at once and only with somebody who is connected. You can
  not take it back, only get it back. The server needs 0.10.0 or newer. On an older one, the lead always passes to who has been there the longest.
- **Lost signal.** A contact turns grey as soon as the server says that the connection is gone, or after 35 seconds
  without a word. After 5 minutes it is gone. Stopping removes it at once. With nothing new to say, a
  program is silent for 15 seconds, so up to that is normal: see [MESSAGES.md](MESSAGES.md).
- **Lost connection.** Your place is kept for 5 minutes (`--seat SECONDS` at the server), and your program comes back by
  itself. Your place is also kept when you stop the uplink, so you can start again without the code.
  *Leave squad* gives it up at once.
- **The end.** A squad with nobody in it is deleted. The leader can also close it for everybody, with *Abandon squad* behind *Squad code*. It asks once more. All members are out at once and told who did it, and the code opens nothing any more. Older versions say that the leader removed them.
- **If the server is restarted,** your squad goes on by itself, with the same code, and the window says so. The server has
  forgotten it, but every member's program has a note from the server that says who is in it, and shows it. That works within
  15 minutes after the start. In the first minute, nobody new can join. Somebody who was taken out has only an old note, and is
  out again as soon as one of you is back. There is no key in the note: your programs go on with the one they have. New notes
  come only when more than half of you are back. If the server is restarted again before that, a squad can be lost.

### A wing: several squads with one code

A big squad can be split up. It is then a *wing*, and still has one code, one leader and room for 100 people.

- **Pick your squad:** *Split up*, below the list, opens all ten: Alpha, Bravo, Charlie, Delta, Echo, Foxtrot, Golf, Hotel, India and Juliett. Click one to
  go into it, or *No squad* to be in none. It counts at once. As soon as somebody is in one, *Squad* is called *Wing* everywhere, and the key has your squad's name.
- **Your own squad comes first,** with everything they send. If you are in none, that is everybody without a squad.
- **The others are one line each:** how many are there without you, and who needs help. If nobody does, it says what at least half of them have set as their status, or else
  what the icon means. A click opens the squad: who, where, how far, and their status. Hull, shields and health are not in it, and neither are missiles and hits. Only
  who is down or dead shows as needing help, also while the squad is closed. That also goes for a friend in another squad. *Show what they send*, in the menu of a name, has everything.
- **It hides nothing.** All of the wing can still read what you give to the squad, and nothing more goes out than before. It only decides what is in front.
- **The page *Operation*** has the whole wing. It is at the top beside *Home* as soon as you are in a wing. Your own squad is always on top: everybody in it with hull or health, in full or *Compact*.
  - **Overview:** who needs help, the most urgent first, and a card for each other squad: where most of them are, who is on the way, and who is in trouble. A click opens the squad.
  - **Arrivals:** who is near the rally point, who is on the way and how long it takes, who is elsewhere and how far, and who is out.
  - **Manage** is for the leader and the officers, see below. Everybody else has *Change squad* there.
- **The rally point** is at the top right of that page. The leader and the officers set it, and everybody sees it. It is one of the known places: first come those where people are or are heading, and typing searches all of them. There are no points or texts of your own, on purpose. *Near* is less
  than 1 Mm. Who is on another shard, or does not share their place, has no distance. It is gone with the squad, and needs 1.0.0 or newer.
- **Manage:**
  - **To assign people,** click one, several or *Select all* of a squad, and then where they go. For one person, there is also *Move to squad* in the menu of the name. They
    are told who did it. If somebody does not move, the window says so. Their version may be older.
  - **Officers:** the leader can make up to 10 people officers with *Promote*, and take it back with *Demote*. An officer can invite strangers, assign everybody to squads, also the leader, and set the rally point. They cannot take anybody out or promote others.
    If the leader goes, the officers stay, and the next leader can change them.
  - **3 seconds:** who was just assigned cannot pick another squad before that. They can be assigned again, though.
- **An icon for each squad** says what it does, such as light fighters, on foot, mining or medical. Click the sign beside a name in the same menu, and choose from the round one.
  Who leads can set all of them, also of squads that are still empty, everybody else only that of their own. There are no texts or pictures of your own, on purpose.
- **An invite right into a squad:** the sheet with the code has *The invite leads into*. It then needs 0.10.0 or newer. The short code always leads into none.
- **Players with 0.9.0** can be in it and see everybody as before. For you they are under *No squad*, and nobody can move them.
- If you leave the wing, you leave your squad. A stopped uplink or a restarted server changes nothing. After a restart of Verseband, you pick again.

## Friends

**In the squad:** click somebody's name and *Add friend*. The other person accepts, and both windows show a six-digit number.
Read it out to each other, for example over voice chat. Only if both of you say that it is the same, the two programs
exchange the permanent ids.

If the server or somebody else swapped the keys on the way, the numbers differ. Each attempt has a chance of one in a
million to go unnoticed. The number protects you only if you really compare it, and over a channel where you know the
other's voice.

**From the strangers:** it is the same, but they do not know your in-game name yet. So you hold *Hold to ask*, and they see it then, even if
they decline. They get *Answer friend request* under your callsign, and hold too, because you see theirs with the yes. Then both compare the number, by
voice or in the game's chat. You are not told if they decline, and what else is under "A squad with a stranger" about asking again counts here too.
Both need 0.10.0 or newer. Older ones do not notice the question.

***Add friend*** below the friends lists everybody whom you can ask right now, from your squad and from the strangers. Codes are gone from the window.

- **Both in-game names must be known.** Until the game has said yours, nobody can be added. In the squad and with strangers, the other one's is checked
  too.
- **A friend stays a friend** if either of you gets another in-game name or callsign, or starts anew. The name in your list stays as well. Under it stand
  their callsign, if it is another one now, and their in-game name.
- **Another in-game name makes you somebody else.** If the game says another name than before, all uplinks stop, you get a new ID, and your friends list is empty.
  So nobody can tell that the two names belong together. Nothing goes out under the new name before that. This also happens if you play with a second account.
  - Your callsign stays, so change it if nobody should know you by it.
  - Add your friends again if you like. For them, you are a stranger until then.
  - If you have a backup of your ID and friends, you can restore it. Then your friends see the new name.
- **Another callsign of a friend** is a line in the news. It works also after a restart. Your computer does not keep the name for that, only a mark of it.
- **No name twice in your list.** The second one gets a number.
- **Remove a friend** and they stay in your squad. They are not told. To be friends again, add each other again.
- In the terminal, close the window first. It would write over what you change.

Your contact book is only on your computer, encrypted for your Windows user. For another computer or a new Windows, make a
backup in the window's settings or with `verseband-terminal friends backup FILE`. It is encrypted with a password of at least
10 characters. Whoever has the file and the password can pretend to be you towards your friends.

Once both of you have added each other while on air, you see each other as friends within a second or two.

### What friends may see

All friends get what the table says for *Friends*. For each one you can choose differently: *Advanced*, then *More* at a friend.

- There are 159 values in eight groups: everything the game's telemetry says about you, and your helmet. *All* and *None* switch a group, and *Pick* opens it.
- **More needs your agreement.** While the uplink is on, it waits until you click *Give it*. **Less counts at once.** While
  the uplink is off, you agree with the next start.
- Point at a value to see what it says now. What your friend gives you stands above.
- **Helmet, last reported** is under *Body and suit*: on, off or unknown. It is not in the telemetry, so it comes from the game's log. The log
  misses some changes, so do not rely on it. Nobody gets it until you give it, also not who has all other values. Your program looks for it only
  while a friend gets it. The same lines name other players near you: only yours count, and the others are not kept, shown or sent.
- *Same as all friends* gives them again what the table says. For friends with a choice of their own, the table does not count.
- **Money, CrimeStat and contracts can be given too.** The terms name them for each friend who gets them. Think of the shard
  and the location as well: they say where to find you.
- **Each value is either allowed or not set.** *Not set* means that it is not sent this way. It takes nothing away from what the same person gets in
  another way: a friend in your squad sees everything that they get as a friend and everything that the squad gets.
- **What the program makes of the values,** such as flying, the seat or an alert, goes along with the value that it is about. *Taking damage* needs
  health, hull and shields. The callsign always goes along.
- Your in-game name goes to every friend, whatever you choose here.
- To keep something from a friend who is in your squad, do not give it to the squad either.
- Your friend sees the values under *Advanced*. The API says which ones they are, but not what is in them, and nobody else gets them.
- One friend at a time gets a message, every 2 seconds. So with five friends of their own choice, each one gets new values
  about every 10 seconds, and those who are not heard more rarely. Who has just come is first.
- The choice is kept with your friends, encrypted for your Windows user, and is in their backup. In the terminal,
  `verseband-terminal friends` shows how many values somebody gets. To change it, use the window.

## Names

- **Every script is welcome,** and simple emoji. A name needs at least one letter or number.
- **What is taken out:** signs that nobody can see, more marks on a letter than any language needs, emoji that are put together
  from several, and signs that are as long as a sentence.
- **Not for callsigns:** *You*, *Friend* and *Server*, or what looks like them, because the window says these itself.
- **Two of the same name:** the second one shows as *Ada 2*. Your friends keep the name that you gave them.

## Copied callsigns

Anybody can take any callsign. If a contact has the same one as your friend, somebody in your squad, another contact or you,
or one that looks almost the same (`Rook` and `R00k`), a note at the contact says so. Only your own program compares, nothing
is sent for it, and nobody is blocked. A friend is still marked as a friend, and somebody who copies the name is not.

## A server for others

The server speaks HTTP and HTTPS (WebSocket) on one port. In your own network:

```powershell
dist\verseband-server.exe --listen 0.0.0.0:8470 --address http://192.168.1.20:8470
```

Behind Cloudflare, with a tunnel that points to `http://127.0.0.1:8470`:

```powershell
dist\verseband-server.exe --cloudflare --address https://verseband.example.org
```

- `--address` is what the codes tell the clients. `--cloudflare` accepts only requests that came through Cloudflare, and
  counts connections by the visitor's address instead of Cloudflare's. It refuses every connection that comes neither from
  this computer (the tunnel) nor from one of Cloudflare's own addresses, so that nobody can claim another address.
- With the normal proxy instead of a tunnel, use a port that Cloudflare supports (such as 443 or 8443 for HTTPS) and the
  mode "Full". "Full (strict)" does not accept the self-signed certificate.
- With another proxy between Cloudflare and the server, such as Caddy or nginx, that proxy has to run on the same computer
  or in the same container network namespace, pass on `CF-Connecting-IP`, and let only Cloudflare's addresses in itself.
- **Cloudflare cannot read along.** Inside the WebSocket runs the server's own TLS, and clients check its self-signed
  certificate as before. Cloudflare sees internet addresses, times and amounts of data.

**A private server** lets in only who has its code:

```powershell
dist\verseband-server.exe --private --address https://verseband.example.org
```

- The code then has a secret in it, and so has every invite. Without it, a client is turned away before it can do anything.
  Without `--private`, the address and the certificate are enough, and those are no secret.
- To shut somebody out, stop the server, run `verseband-server new-code` and start it again. Everybody who is to stay needs
  the new code. They paste it on the first page, and keep their friends and settings.
- Everybody who has the code can pass it on. The server cannot tell who did.
- The secret is in the file `pass` in the server's folder, beside the certificate. Keep both when you move the server.

**Limits:** 1,024 connections, 40 of them for each address, and 4 squads for each address, 256 squads, 100 people on IFF and
100 strangers, of whom at most 4 from one address. 0.7.0 has a room of strangers for each shard: 256 of them, and at most 8 where nobody is from another address. Too
many knocks at a squad or too much data are refused as well.

**With IPv6,** an address is a /64 network. One customer often gets 256 of these or more, so the /56 around it has twice these limits, and the /48 four times.

**When it gets crowded:**

- 256 more connections are kept free for squad members who have lost theirs. They get back in even if the server is full.
- If all places are taken, a connection makes way that is on no net: connected, but not transmitting on IFF or All stations.
  Its program tries again by itself, after 16 seconds and then every 32, or at once if you start the uplink, and is back when there is room. It sends
  nothing about the player by that.
- An address can open 40 connections at once, and then one each second. So a household gets back in after a restart, but
  nobody can open them again and again.
- If more than 256 MB wait for connections that do not take them, the address with the most of it loses connections. Who keeps up is not affected.

**Updates:** The server keeps itself up to date. It asks GitHub at the start and every 15 minutes. If there is a newer server, it
downloads it, puts it in its own place and starts again with the same settings. Players lose the connection for some seconds and
come back by themselves, and squads go on.

- It takes only versions that are signed with one of the project's own keys as a server. Before that it tries whether the new one starts with
  your settings. If anything is wrong, the old one goes on, says why and tries it again after six hours. The version
  before stays in the folder `old-version`.
- `--no-auto-update` only tells you. `verseband-server update` then gets the new version for the next start. With
  `--no-update-check` it does not even ask GitHub.
- It has to be allowed to write to the folder that it is in. In a container, mount that folder so that the server's user can write to it. If it
  may not, it says so and goes on as it is.
- On Linux the process stays the same, so a service or container goes on. On Windows the first process stays and waits for the new one.
- The server has versions and releases of its own, and not every new client needs a new server. The server 0.7.0 does not update itself
  yet: run `versesquawk-server update` once, as it was called then, and start it again.

**Do client and server fit?** Each tells the other its version and the oldest one that it still works with, inside the encrypted connection.
If one is too old, they do not connect, nothing is sent, and the client says which of the two needs the update. If it is the client, it asks GitHub at once,
unless you switched that off, and *Update now* gets a frame. The update has a bar of its own on every page. Docked, there is *Update* at the top, which opens the whole window. The settings show the version of each server. The server keeps nothing of that.
Anybody who can reach a server can ask for its version, also that of a private one. 0.7.0 does not say its version yet, but works with this one.

## The window

1. **Type your callsign and the server's code** on the first page. The game does not have to run.
2. **Choose what they get** in the table *Outgoing*: *Ready* goes out with the next start, *Off* does not. *Never* cannot be sent there.
3. **Hold *Hold to start uplink*.** That is your agreement to all that says *Ready*, and that strangers on this server see
   your callsign. *Read all* says it in full, with the exact list of values. Let go early, and nothing happens. This
   needs the game.
4. **Click *Stop uplink*** to end everything. One click is enough, also in the settings and under *Advanced*. While
   something else is open in front, the key is at the top.

- **Green means that somebody can see you.** *Sending* is said only when a message with it has really gone out.
- **Change your choice while the uplink is on:** *Show* next to *Outgoing* opens the table, and it stays open until you click *Hide*. What you switch off stops at once. What you switch
  on *waits* and turns the big button into *Refresh uplink*. One click sends it, without a break. *Undo* takes it back. A
  squad that you join later and your first friend wait for the same click. If you have friends already, a new one
  gets what you give to friends as soon as both of you have added each other.
- **Incoming** has everybody who is there, in three columns. Who needs help is red and comes first, and is named on the left too. Grey
  has lost the connection. A friend in your squad stands in both columns.
- ***Less detail*** next to *Incoming* leaves only names and bars. ***Advanced*** (with *Back* at the bottom left, or Esc) shows everything about everybody: shields on each side, fuel,
  warning lights. There you also mute strangers, take somebody out of the squad, or choose what one friend gets.
- **The bottom** always says how it is and what is missing: no game, no server, a wrong squad code.
- **If the squad code is wrong,** the uplink runs for the others. *Type it again* leads to the field.
- **The squad code is covered** until you click it, so that it does not show in a stream. *Copy code* works without showing it.
- **On the left of *Incoming*** are open requests, who needs help, and below that what has just changed among your friends and in the squad, the newest
  first. Up to 40 entries, for each server by itself. They are nowhere else, and gone when the uplink ends. Strangers are not in it.
- **Who needs help there is in order:** missile incoming, under fire, taking damage, down, dead. Within each, the nearest comes first, and another shard last. These lines pulse, only *Dead* does not. If not
  everybody fits, the last line says how many more there are.
- **When a friend or somebody in your squad goes down,** you hear two soft, falling notes. Several within 3 seconds are one sound. In a wing it is only for your own squad and your friends. The mute silences it.
- **The taskbar icon blinks** when somebody asks for a friendship or a squad, or has answered you, and you are in another window. It does that without the sound, too.
- **It also blinks a few times when Star Citizen starts to send its telemetry** and no uplink is on. Nothing starts by itself.
- **The sound** starts at a quarter of its volume. Its key at the top changes that, or mutes it. Alarms can be made quieter, but
  not muted.
- **The checklist** on the left says what is still missing before you can start. What you should do next has a yellow frame or glows: the
  start itself, *Refresh uplink*, a wrong squad code, a passphrase that the game asks for.
- **The signs** beside *Friends*, *Squad* and *All* (which is what strangers get), and on each server: waves are on, an hourglass is connecting or waiting, crossed
  waves are a server that does not answer. On a server there is also a triangle if somebody needs help, and a person if somebody wants to be friends.
- ***Home* and *Settings*** at the top change the page. The one you are on is lit.
- **The two letters beside *Settings*** are the language: *EN* is English, *DE* is German. It changes at once, also while you transmit, and Verseband remembers it. At the first start it is the language of Windows, or English if there is
  none for it. What is in the news already stays as it was. The panel, the API and this manual are in English.
- **Full screen** is at the top right, or double-click the title. Text and keys keep their size. A wide window has the table on the left, always open, and
  beside it more people, each with ship, hull, shields, fuel and seat, as far as they share it.
- **Dock,** beside it, leaves only the title, the servers and the big button, to put beside the game. The same key brings the rest back.

### Several servers at once

Your org can have a server, and a friend's org another one. You can be on up to 5 at the same time.

- **Add one:** choose *Add a server* in the list at the top, and paste its code, or an invite to a squad there. Give it a name if you like, such as
  *Steven's Org Server*. Only you see the name. *Name* beside the list changes it, and removes a server whose uplink is off.
- **The list chooses which one you look at.** The table, the people and the big button are all for that one. What runs on
  the others goes on.
- **All that is on stands beside the list,** whatever you look at. One click there shows it. With more than one, *Cut all* to the right of them (hold it for a second) ends
  everything at once. *Stop uplink* at the bottom is only for the server you see. The sign of each one shows how it is.
  The program's own sign at the top left sends out a wave now and then while somebody can see you on any of them.
- **Where friends and your squad are.** The squad sign on one of these means that your squad is on that server. A heart with a number, such as +2, counts friends who are online there and
  not on the server you look at. Point at it to read their names.
- **One squad at a time, on all servers together.** If you start or join one on another server, you leave the first. The window says so before you hold, and you leave only once you are in
  the new one. The rest of the uplink there goes on.
- **Each has its own choices.** A new one begins with the choices that a first start has, and what you had switched off on the
  server before stays off. You hold once for each, because each is an agreement of its own.
- **Your callsign and your friends are the same everywhere.** Another callsign stops every uplink. A friend sees you on every server
  where you both are. What you give one friend counts on all of them.
- **An invite to another server** asks you whether you trust it, and shows it then. Your squad here goes on until you are in the other one.
- **At the next start** the window lists what was on, server by server. One hold starts all of it again, after you have read it.

Someone who runs one server learns nothing about the others from Verseband. But each sees your internet address, so two who
compare notes can tell that it is you. The terminal client is on one server at a time.

### With Windows

**Verseband can open with Windows.** *Settings > Start with Windows*, below *Demo mode*. It is off at first. Verseband then waits minimized in the taskbar and
sends nothing: the uplink still needs your hold. If you move the program to another folder, switch it on again. The Task Manager lists it under *Startup apps*, too.

### If the game goes away

**Your friends stay connected.** They see your callsign, your status and *Not in game*, and nothing else. It goes on until you stop the uplink or close
Verseband. You can also start it like that, without the game. When the game is back, they get again what you gave them. Nobody can use your controls without it.

**For the squad and strangers, the uplink pauses,** and they see that your signal is lost. If the telemetry is back within 2 minutes, it goes on by
itself, and you hear it. After that it takes one click on *Refresh uplink* once the game runs, or a new hold if you have no friends connected. You keep
your place in the squad. *Stop uplink* ends all of it. *Read all* says this before you agree. If the game is still there and only says nothing for a moment, such as in
a loading screen, the others see your callsign and nothing else.

### The last state at the next start

The program remembers who got what when you were last on air. At the next start the window offers this once:

- It lists what each group would get. Nothing is connected or sent yet. Friends can be left out. For the squad, type its
  code to join it. Otherwise it is a new one, because the code from last time opens nothing any more.
- **Hold to go on air like this** counts as your agreement. Friends see you at once. If the game is not there yet, the others wait for it, for up to 2 minutes.
- **No, start normally** forgets it. It is not offered again until you have been on air again.

### Good to know

- **The colours follow your ship.** The game names the vehicle by class, such as `DRAK_Cutlass_Black`, and the part
  before the first `_` is the maker. On foot it is neutral. The class stays on your computer. The colours are guesses,
  not official ones.
- **It runs once.** If you start Verseband again, the window that is already open comes to the front. Only a start with
  another folder for its settings (`--home`) opens a second one. Builds for development are not limited.
- **A message goes out** when something changes, and every 15 seconds otherwise.
- *Keep above other windows* in the settings keeps it above the game.

The window uses Windows' WebView2. Its page is part of the program: it opens no port, may load nothing from the network,
and gets the API key only when you make a new one, to show it once. The program decides what is sent, with the same code as the terminal client.

## What it promises

| Promise | How |
|---|---|
| The server cannot read anything | The squad's key is made among its members with MLS, and the server never has it. It also never gets the secret half of the code. On IFF, what you share is sealed with a key that only your friends can work out. |
| Your squad cannot read what is for friends | That part is sealed again, with a key that only your friends can work out. |
| Who comes later cannot read what was before, and who is out cannot read on | The key changes every time (MLS). |
| Nobody sits between you and a new friend | Both compare a six-digit number that any swapped key changes. Without two yeses to it, nobody is added. This is not so for a stranger who joins your squad: there you trust the server. |
| Others learn whether you are on their shard, not which one | A mark made slowly from the shard's ID (Argon2id), another one for each transmission, and sealed like the rest. It does not hold against somebody who tries out all IDs. |
| A recording opens nothing on All stations | Every listener has a key pair of their own for each transmission (X25519). What is said is sealed for those who listen now. |
| Members cannot pretend to be each other | Every message is signed with the sender's temporary key (Ed25519). |
| Nobody can say that they are you on another net | Both temporary ids sign that they belong together. Without that, they stay two contacts. |
| Old messages cannot be played again | Each has a number and a time. The clocks may differ by 2 minutes. |
| Old news do not look new | The program remembers how long the fastest message of each person took. If one takes 10 seconds longer, it says so. |
| The size gives nothing away | Every state has the same length, whatever is in it. So has what goes to a friend with a choice of their own. |
| A friend gets only what you chose for them | Who has a choice of their own gets a message that only they can open, and cannot open the one for the other friends. If you take something away, it is in no message from then on. |
| Only the server that you trust | Each has its own certificate. You are asked once. With another one, the client stops before it says anything. |
| The passphrase goes to the game only | Before it is sent, the program checks that it is StarCitizen.exe in the game's folder that listens there. Not if you type the passphrase or the port yourself. |
| Strangers cannot follow you | The temporary id is new for every connection on the Tacnet, and for every transmission on IFF and All stations. The permanent id goes only to people whom you add as friends, sealed for them. |
| Friends recognise you | Both must have added each other. Everybody else sees random bytes. |
| You notice silent readers | The window counts who is connected to the squad without saying who they are, as far as the server is honest. |
| You decide every time | No uplink starts with Windows or with the program. Every start needs a full hold, and giving more while it runs needs a click. The terminal needs a keyboard. There are three exceptions, and you agree to each: friends stay connected without the game and get your values again when it is back, the others only if that is within 2 minutes, and, only if you have switched it on, your apps, which can start again what you have started, until you stop it or close Verseband. |
| Nothing is stored about the squad | The server has no log and no files but its certificate and, if it is private, its secret. Squads are in its memory only. The client keeps your id, friends, what each of them gets, marks of your in-game name and their callsigns to notice a change, trusted servers, your callsign and what you chose to send, encrypted for your Windows user. No values from the game are among them. |

## The two ids

- **Permanent:** `verseband-terminal id` shows your friend code. `verseband-terminal id --reroll` makes a new one and deletes your
  friends, who no longer recognise you either.
- **Temporary:** made for every connection or transmission, and the only id that the server and the squad see. The callsign comes with
  it, encrypted.

In the window, see "Friends" above. The terminal cannot ask anybody, so it still adds friends by code: `verseband-terminal friends add NAME CODE`, on both
sides. Send the codes over a channel that you trust, because nothing is compared there.

## The mirror

Your own telemetry and the game's actions, for apps on this computer, exactly as the game offers them. An app that is made for the
game's telemetry only needs another port. It is that of [the API](#the-api-on-this-computer):

| | The game | The mirror |
|---|---|---|
| Address | `127.0.0.1:2942` | `127.0.0.1:2952`, or the port that you have chosen for the API |
| Service | `sc.game.telemetry.v1.GameTelemetryService` (gRPC, HTTP/2 without TLS) | the same |
| Passphrase | `authorization: Bearer …` | the same as the game's, or the API key |
| `TelemetryStream` | every frame | the same frames, byte by byte |
| `ListTriggerableActions` | yes | passed on to the game |
| `TriggerGameAction` | yes | passed on to the game |

- **It is on while the window is open.** *Settings > API > Telemetry mirror* switches it off, and it stays off. Without the window, run `verseband-terminal mirror`.
- **It has everything in it,** also your money and CrimeStat, which Verseband sends to nobody, unless you choose it for a friend. That is why it asks
  for a passphrase, and why it is open to this computer only.
- **The game's passphrase opens nothing else here.** The API, with your friends and squad in it, answers it with `401`. So an app that is made for the game sees only your own telemetry.
- **[The API key](#the-api-key)** works here too. When the game makes a new passphrase, ours
  stays the same: the streams end with `UNAVAILABLE`, and the next try works. A new one of ours ends the streams that came with
  the old one with `UNAUTHENTICATED`. Whoever has it can read all of your telemetry and use the actions while the mirror is on.
- Up to 32 apps share one connection to the game. If the game ends, they get `UNAVAILABLE`, as from the game.
- **Actions,** such as the landing gear, work only if "Game Telemetry Actions" is switched on in the game. The mirror adds no question of its own: an app with the
  key or the passphrase presses, and it happens. Verseband itself presses nothing.
- It needs no server and no net. Nothing leaves your computer.

## The API key

One key for all of your apps on this computer. It opens the API, the way in for an AI, remote start and stop, and the mirror with the game's actions. The
game's own passphrase opens the mirror only.

- Make it on the main page of the window, under *API*, or with `verseband-terminal key` while the window is closed.
- **It is shown once,** covered, until you click *Done*, leave the page, or two minutes are over. *Copy key* works without
  showing it. Verseband keeps only its hash, encrypted for your Windows user. If you have lost it, make a new one.
- ***New key* ends the old one at once,** everywhere: all apps that use it need the new one, and what they may do on your
  uplink ends. Apps with the game's passphrase stay on the mirror. What runs in a terminal keeps the old one until you
  start it again.
- **Whoever has it** can see who is online. While the mirror is on, they can also read all of your telemetry, including your money, and use the game's actions.
  While remote start and stop is on, they can stop your uplink. To start it, they still need your yes in the window.
- Without a key, the API and the control answer nobody, except for the panel that you have opened with its button. The uplink and the mirror do not need one.
- A backup of your friends does not contain it.

## The API on this computer

**A short start, with examples to copy,** is in the window under *Settings > API guide*: strangers, squad, wing, friends and app control.

It is always open while the window is, and answers as soon as there is [a key](#the-api-key).
`%LOCALAPPDATA%\Verseband\api.json` holds the address as `url`, and no secret. Read only, and every request needs
`Authorization: Bearer <key>`. Without a transmission there is nobody in it, not even you.

**Send the key only while the file is there, and only to `127.0.0.1`.** At any other time, something else could listen
on that port. A `401` means that there is no key yet, or a new one.

The address without a path is a simple page for your browser. It asks for the key, and forgets it when you close or
reload it. If the browser offers to save it, decline.

The main page of the window says whether it is open. Its port is 2952, ten more than the game's own, and the mirror has the same one. You can change it under *Settings > API*. *Demo mode* has *Simulate players*. If another app has the port, the uplink works all the same. `--api-port` and `--no-api` count
for that start only. The terminal client has the API open while its uplink runs.

**The panel and the overlay** are a program of their own, `verseband-panel.exe`, which comes with Verseband and has to stay in the same folder. Opened with
*Panel*, it gets a key of its own that only reads the API and ends with the panel. That key opens neither the mirror nor remote start and stop, is in no file, and works without a key of yours.

**To start your own app from,** the panel's code is in [examples](https://github.com/hiaws/VerseSquawk/blob/main/examples/README.md). Its look is a web page that you can change.

### For an AI

An AI app on your computer, such as Claude, can ask Verseband who is there: "Who in my squad needs help?", "Where is
Rook?", "Which of my friends are at Crusader?" It does that over the Model Context Protocol (MCP).

**AI apps usually send what they read to their provider.** That is then also what your friends, your squad and strangers
share with you. They read in their terms that this can happen. Connect one only if that is fine for all of you.

1. Click *Make a key* or *New key* on the main page.
2. Click *For Claude Code* and paste it into a terminal. Or click *For Claude Desktop* and paste it into the file that
   *Settings > Developer > Edit config* opens there. If there is something in the file already, add only the part `verseband`.
   Then quit Claude Desktop completely and start it again.

The key is then in the settings of that program. For a new key, take the old entry out first, in Claude Code with
`claude mcp remove --scope user verseband`. Other apps need one of these:

- **An address:** `http://127.0.0.1:2952/mcp` (Streamable HTTP), with the header `Authorization: Bearer <key>`.
- **A command:** `verseband-terminal mcp`, with the key in the variable `VERSEBAND_KEY`. It asks the window that runs.

| Tool | What it says |
|---|---|
| `uplink_status` | Whether you are connected to friends, squad and strangers, how many are there, and what they see of you. With several servers, how it is on each |
| `list_people` | Who is there, in short, all or one group. Who needs help comes first |
| `get_person` | Everything that one person shares |
| `who_needs_help` | Who is down, dead or under attack |

- **It only reads.** It cannot start or stop the uplink, and presses nothing in the game.
- It keeps nothing. Every question gets what is so right now, and never your money or your own telemetry from the mirror.
- What friends give to you alone, such as their money, is only in the window.
- Callsigns are written by other people. The AI is told to take them as data. That helps, but it is no guarantee that nobody
  can talk it into something with a callsign. So be careful with an AI that may do a lot on your computer without asking.
- It speaks the versions 2026-07-28, 2025-11-25 and 2025-06-18. A request from a web page is refused.

**The demo** fills the API with made-up players, so that you can test your app without a squad, a server or the game:
in the window under *Settings > Demo mode*, or without a window with `verseband-terminal demo`. It never starts by itself.

- In the window you choose how many friends, squad members and strangers there are, up to 30 each. *Calm* means that
  everybody is well, *Battle* that everybody fights, and *Everything* is a bit of all.
- Nothing of it is sent. While it is on, the API and the window have only made-up players, and your real ones are hidden. A yellow
  line in the window says so. Your own uplink goes on as it is.
- `demo` is `true` in `/v1/contacts`, and in every `transponder` in `/v1/telemetry`. All callsigns begin with *Demo*.
- With *Everything* and the numbers that are set at first, they show every case within three and a half minutes:

| Who | What they show |
|---|---|
| Demo Falcon, Demo Raven | Pilot, who is a friend, and gunner in one ship: a missile, fire, damage, falling shields and hull, warnings, repairs |
| Demo Comet | On foot, EVA, hurt, downed, dead, and back |
| Demo Granite | Flying, quantum travel with destination and countdown, landed |
| Demo Nomad | A friend on all three nets, and still one entry |
| Demo Lantern | A friend on IFF only |
| Demo Ember | In the squad, but shares only the callsign |
| Demo Harbor | Loses the connection, is gone, and comes back with another id |
| Demo Onyx, and one without a name | Strangers on All stations |
| `nets` | Silent and away members, and an IFF server that cannot be reached for a moment |

**`GET http://127.0.0.1:2952/v1/telemetry`** has everybody by their temporary id, in the shape of the game's own telemetry
(`TelemetryStreamResponse` of the Star Citizen SDK 5.0.4). So `<id>.vehicle.state.name` is that player's ship:

```json
{
  "q3Vx…": {
    "transponder": { "name": "Bobby", "callsign": "Bob", "handle": "Bob_L", "me": false, "demo": false,
                     "friend": true, "friend_name": "Bobby", "group": true, "nets": ["tacnet", "iff"],
                     "age_s": 1, "late_s": 0, "lost": false, "status": "flying", "alert": null, "warnings": [] },
    "actor": { "vitals": { "health": { "current": 87, "max": 100 }, "oxygen": { "current": null, "max": null } } },
    "vehicle": { "state": { "name": "Drake Cutlass Black", "class_name": null, "health": 0.9 } },
    "turret": null
  }
}
```

(Shortened: every field of the game's is there.)

- What was not sent is `null`, and `…_UNSPECIFIED` where the game has named states, such as
  `ACTOR_CREW_ROLE_UNSPECIFIED`. So `false` and `0` always mean what they say.
- A part of which nothing was sent is `null` as a whole, such as `turret`. The game leaves it out in that case.
- Health is in percent, so `max` is 100. `shields.level` is the mean of the sides. `eta_seconds` comes in steps of ten.
- `transponder` is ours. It has what the game's telemetry has no place for. See below for `friend`, `group` and `nets`.
- It is JSON to be fetched, with new values as they arrive. For your own telemetry as the game's gRPC stream, there is the
  mirror.

**`GET http://127.0.0.1:2952/v1/contacts`** has the same people in short, and how each net is:

```json
{
  "version": 5,
  "demo": false,
  "nets": {
    "tacnet": { "server": "http://127.0.0.1:8470", "connected": true, "on_air": true, "silent": 0, "away": 0,
                "muted": 0, "lead": true, "assigns": true, "icons": { "alpha": "light_fighters" },
                "rally": { "system": "stanton", "name": "Seraphim Station" }, "requires": ["ship", "place"] },
    "iff": null,
    "stations": null
  },
  "servers": [{ "name": "Steven's Org Server", "address": "http://127.0.0.1:8470", "nets": { "…": "as above" } }],
  "me": { "id": "…", "name": "Ada", "callsign": "Ada", "nets": ["tacnet"], "group": true, "friend": false, "…": "as below" },
  "contacts": [
    { "id": "…", "name": "Bobby", "callsign": "Bob", "handle": "Bob_L", "ship": "…", "place": "…", "status": "flying",
      "condition": { "hp": 87, "role": "pilot", "craft": { "hull": 90, "shields": [100, 50], "mode": "SCM" } },
      "intent": { "call": "lfg", "activity": "mining" },
      "shard": "same", "near": false, "distance_gm": 31.9, "friend": true, "friend_name": "Bobby", "note": null, "group": true, "squad": "alpha", "lead": false, "assigns": false, "nets": ["tacnet"], "age_s": 1, "late_s": 0, "lost": false }
  ]
}
```

**Who is who**

| Field | What it says |
|---|---|
| `name` | What to show. No two contacts have the same. Your name for a friend, or else the callsign, with a number if it is taken |
| `lead` | They lead the squad, and can take others out. At `nets.tacnet`: whether that is you |
| `shard` | `same` or `different`: whether they are on your shard. `null` if you or they are on none, or if their version does not say it. The ID is never here |
| `near` | `true` if they are less than 1 Mm (1,000 km) from you, `false` if they are further. `null` if it cannot be said, see "Distance" |
| `distance_gm` | How far they are in Gm, if `near` is `false`. Else `null`. Below 1 Gm to three places: `0.069` is 69 Mm. From place to place, so it is not exact. It is also there if you do not share your own place |
| `friend` | You added each other. `friend_name` is the name you gave them, and the only one here that nobody can fake |
| `note` | Their callsign is the same as somebody else's or looks like it, such as *Same callsign as your friend Rook*. Else `null`. It is a text to show, and may change |
| `group` | They came in with the same squad code as you |
| `squad` | Their squad in the wing: `alpha`, `bravo`, `charlie`, `delta`, `echo`, `foxtrot`, `golf`, `hotel`, `india` or `juliett`. `null` if they are in none, or if nobody has split it up. `me` has it, too. So all of Alpha are those with `alpha` |
| `assigns` | They can invite strangers, assign others to squads and set the rally point: the leader and the officers. At `nets.tacnet`: whether you can |
| `rally` | At `nets.tacnet`: where everybody is to meet, or `null` |
| `requires` | At `nets.tacnet`: what everybody in the squad has to share, of `ship`, `condition`, `place` and `intent`, which is the status. Empty if nothing |
| `icons` | At `nets.tacnet`: what each squad does, if it has an icon. `mixed`, `light_fighters`, `heavy_fighters`, `bombers`, `gunships`, `capital`, `on_foot`, `vehicles`, `boarding`, `snipers`, `dropships`, `turrets`, `industry`, `mining`, `salvage`, `cargo`, `trading`, `exploring`, `support`, `medical`, `repair`, `scouts`, `escort` or `command`. More can come later |
| `nets` | On which nets they are heard now, or were heard last if `lost` is true |
| `servers` | On which of your servers, by the names you gave them |
| `intent` | The status they set themselves, or `null`. One of the two can be `null`. It is also in `transponder` of `/v1/telemetry`. `status` is something else: what the game says, such as flying |

- `call` is `solo`, `lfg`, `lfm`, `can_help`, `needs_help` or `busy`.
- `activity` is `missions`, `bounties`, `mercenary`, `heavy_mission`, `contested_zone`, `pvp`, `industry`, `mining`, `salvage`, `hauling`,
  `trading`, `crafting`, `support`, `medical`, `escort`, `transport`, `refuel`, `crew`, `free_time`, `exploring`, `racing`, `event`, `learning` or
  `roleplay`. More can come later.

- **Treat every text as text.** `name`, `callsign`, `handle`, `place` and all others come from other people's computers. We
  take out signs that cannot be seen, but `<`, `&` and quotes are allowed. In a web page, use `textContent` and never
  `innerHTML`. An overlay that does otherwise lets a stranger run code in it.
- **Muted strangers are not in the API.** `nets.stations.muted` says how many there are. If the terminal hides callsigns, a stranger's
  `callsign` is empty and `name` is *Stranger*, *Stranger 2* and so on.
- `friend` and `group` do not depend on each other, or on a net: both, one or none can be true. A program that asks these
  two goes on working when another net comes. Strangers on All stations have both `false`.
- **One person, one entry.** If somebody is known on several nets, the values are put together, each by itself. What the squad does not get comes from
  what they give you as a friend. The id is then the one of
  the Tacnet, or else of IFF.
- **With several servers,** `nets` puts them together: whether a net is on for one of them, and how many are there on all. `servers` has
  each by itself. A friend who is on two of them is one contact. Others are not put together, because nobody can know whether two with the
  same callsign are one person. The second then has the server's name behind their own, such as *Bob (Steven's Org Server)*.
- Temporary ids change. To know a friend again, use `friend_name`. Strangers cannot be known again, on purpose.
- `lost` is true when the connection is gone or nothing was heard for 35 seconds, and `age_s` says for how long. Up to 15 is
  normal. `late_s` says how much later than usual their messages come, and what they say is that much older than it looks. It is 0 below 10 seconds, and from 35 on they are `lost`. `silent` are connected to the squad
  without transmitting, or listen on All stations and say nothing. `away` have lost the connection and still have their place.
- A net is `null` while it is off. `me` is `null` while you do not transmit on any.

**`GET http://127.0.0.1:2952/v1/access`** says which values go to whom. With it, your app can tell a value that somebody does not share from one that
the game does not say right now:

```json
{
  "version": 1,
  "demo": false,
  "to_others": [
    { "name": "Steven's Org Server", "address": "http://127.0.0.1:8470",
      "nets": { "iff": { "callsign": "allow", "handle": "allow", "ship": "allow", "condition": "allow", "place": "not_set",
                         "intent": "allow", "flight": "not_set", "money": "not_set" }, "tacnet": { "…": "as above" }, "stations": null },
      "friends": [{ "friend_name": "Bobby", "values": { "vehicle.state.health": "allow", "actor.state.uec_balance": "not_set", "…": "all 159" } }] }
  ],
  "from_friends": [{ "friend_name": "Bobby", "values": { "vehicle.state.health": "allow", "…": "all 159" } }]
}
```

| Word | What it means |
|---|---|
| `allow` | It is sent |
| `not_set` | It is not sent this way. An `allow` in another place still counts |
| `deny` | Reserved for later. Nothing has it yet. Treat it like `not_set` |

- `to_others` is what you give, for each of your servers. A net is `null` while its uplink is off. `friends` has only those for whom you chose something
  of your own. For them, `nets.iff` does not count.
- `from_friends` has the friends who are there. The names of the values are those of the game's telemetry. `Game.log` is the helmet.
- It only reads. What you give is changed in the window.

## Remote start and stop

For a Stream Deck and the like: apps on this computer can start and stop the uplink, or parts of it. It is off by default, and never presses
anything in the game. Not tested yet with the Stream Deck software itself.

1. *Settings > API > Remote start and stop*: switch it on. If there is no
   [API key](#the-api-key) yet, the window makes one and shows it once, on its main page. Paste it into the settings of the
   app.
2. Start the uplink once with the mouse. *Read all* then also says that apps may start it again. That is for what you
   started, with these terms, until you close Verseband. A start with the keyboard allows nothing.
3. From then on, the app can stop it and start it again as often as you press its keys.

- **After every start you allow it again.** The switch, the port and the key are kept, but never what apps
  may do. It also ends when you give more than you agreed to then, and with another callsign, server or certificate, a restored backup, a
  new key, and when you switch the control off.
- **If you stop in the window,** apps have to wait until you have started again there. A stop by them does not do that.
- **You hear it whenever an app starts your uplink**, also if Verseband is muted, and the window says what they
  did.
- **The player at the window comes first.** Their hold ends one from outside, and a cut from anywhere ends every hold.
- Only one Verseband at a time has the control. A second one says so.

| They can | It needs |
|---|---|
| Read how each net is, cut, bring up the window, dock it, keep it above others, set your status, pick your squad in the wing | the key |
| Disconnect | a hold of 1 second |
| Connect, transmit | your yes in the window, and a hold of 2.6 seconds for each |

The status goes only to those to whom you give it. They can do nothing else: no choices, callsign, server, squad codes, friends, updates or settings. A squad whose code you typed
has to be joined in the window. They cannot switch off the sound either.

**What it does not protect against:** a program that runs as you. That one can read the key where the app
keeps it. It protects you from websites, other users of the computer, and mistakes. The hold stops a slip, not a script that waits.

### For whoever writes such an app

*Settings > API guide > App control* has examples to copy.

`%LOCALAPPDATA%\Verseband\control.json` holds `url`, and not the key. It is there only while the control is open, so
**send the key only while the file is there**. Every request needs `Authorization: Bearer <key>`, and every `POST`
needs `Content-Type: application/json` and a body. It is the same key as for the API.

```
GET  /v1/control                    how each net is
GET  /v1/control/events             the same as a stream (SSE), at once and at every change
POST /v1/control/cut                {"net":"tacnet"}, or {} for all, on every server
POST /v1/control/hold               {"net":"tacnet","do":"connect"}, or "transmit" or "disconnect"
POST /v1/control/hold/<id>/finish   {}
POST /v1/control/window             {"do":"show"}, {"do":"dock","on":true} or {"do":"pin","on":true}
POST /v1/control/status             {"call":"lfg","activity":"mining"}, one of them, or {} for none
POST /v1/control/squad              {"squad":"bravo"}, or {"squad":null} for none
```

- **The nets** are `tacnet`, `iff` and `stations`. To disconnect, there is also `all`. Each has:
  - `state`: `off`, `connecting`, `connected`, `on_air`, `paused` (the game is gone, never for `iff`), `waiting` (restored, waits for the
    game) or `link_lost`.
  - `grant`: `none`, `given` or `paused`.
  - `heard_by`: how many can read you now, or `null` if you are not on air.
- **With several servers,** `server` and `nets` are for the one that the window shows, and `servers` has all of them. `cut` and `hold` take a
  `"server"`, its name or its address. Without one, a cut is for all servers, and a hold for the one that the window shows.
- **Versions:** `app_version` is this program. For each server, `server_version` is what it said the last time, and `fits` whether the two work
  together. Both are `null` before the first connection, and with a server that does not say it.
- **The status** is in `intent`, with the words from "Who is who". The window says that an app has set it.
- **The squad in the wing** is in `squad`. It takes a `"server"` as well. It moves only you, and does not join or leave the wing.
  In the 3 seconds after somebody else has assigned you, the answer is `assigned`.
- **A hold has two requests.** Send `hold` when the key goes down. The answer has the hold's `hold`, `ready_ms` and `until_ms`. Send
  `finish` when the key goes up. It counts between those two times, only once. Whoever can send only one request per press
  needs two presses.
- **What is refused** answers with a word in `error` and a sentence in `text`: `not_granted`, `suspended`, `terms_changed`,
  `not_connected`, `assigned`, `already`, `too_early`, `too_late`, `called_off`, `busy`, `no_game`, `too_many`, `unauthorized`,
  `forbidden`, `bad_request`, `not_found`.
- 10 requests per second and 4 streams at the same time. A cut is never limited.
- For a Stream Deck plugin: send from its Node part, because requests from a web page are refused. Keep the key in the
  global settings. The settings of a single key are part of profiles that people pass on.

An example for PowerShell, which cuts everything:

```powershell
$url = (Get-Content "$env:LOCALAPPDATA\Verseband\control.json" | ConvertFrom-Json).url
Invoke-RestMethod "$url/cut" -Method Post -ContentType 'application/json' -Body '{}' -Headers @{ Authorization = "Bearer $pass" }
```

## If Cloud Imperium wants less

Two parts can be left out of the program entirely. Leave out both, or name the one to keep:

```powershell
cargo build --release --no-default-features
cargo build --release --no-default-features --features friends
```

- `friends`: the permanent id and the friends list
- `remote-servers`: servers on other computers

These builds have no window. Add it with `--features window`.

## Not solved

- **Every member of a squad can let others in** and pass the code on. Only taking out is for the one who leads. That one
  can hand it over, to one other at a time.
- **A member with a changed program** can throw another one out by a broken key change. They can come back with the code.
- **The server says who leads.** A dishonest one could name somebody else. It can shut members out anyway. It cannot let
  anybody in or read anything.
- **Traffic between friends has no forward secrecy.** Somebody who records it and later steals a permanent id can read
  everything that went out on IFF. A new id does not help for old recordings.
- **All stations stays a public call.** Every stranger on the server can listen, and so can whoever runs it. You see how many listen, but not who the silent ones are.
- **The shard is no secret from who tries.** There are not many IDs, so somebody who sees you can try them all. A changed program can also
  claim another shard. So *same* and *different* help you to find each other, and prove nothing.
- **A dishonest server** could also put its own keys in the place of the listeners', and read
  along without being counted as one more. No program can notice that by itself. A signed note from Cloud Imperium that a
  key belongs to a player would close most of this gap. The game offers no such thing today.
- **Enough computers can always crowd out a public server.** 25 addresses with 4 places each fill IFF, or the
  room of the strangers. There are no accounts and no captchas, on purpose. A private server avoids it.
- **A copied callsign is only marked.** Nobody can check who somebody is, except for your friends.
- **IFF has room for 100 people per server,** and so has All stations. On IFF the server cannot tell friends from strangers, so all are in one room.
- **A dishonest server** can hide that somebody has gone, or ignore that you take them out, so that they go on reading. Who
  shows no sign of life for about 8 minutes is named in the window. Then start a new squad. It can also hide wrong tries at the code from the
  squad. With the help of all others in a full squad, that makes about 1 in 6,800 instead of 1 in 210,000.
- If Verseband crashes or is killed, `api.json` and `control.json` stay until its next start. A program that then sends the
  key to that address could give it to whatever listens there now, such as a program of another user of this computer.
- One key opens everything. An app or an AI that should only show contacts gets a key that can also read all of your telemetry and, if you allow actions in the game, use them.
- The alerts for missiles, fire and damage were checked against recordings without a fight only.
- If you use two nets on one server, it can tell from the address and the times that both are you. People who run two servers
  can tell the same if they compare notes.
- The server sees *when* something changes. Many messages in a short time look like a fight.
- The server can tell that you chose something of your own for some friend, because then a second kind of message goes out on
  IFF. It cannot tell for whom, for how many, or what.
- **What a friend got, they have.** You can stop giving, but not take back. A changed program could also save it.
- The server sees internet addresses, times, the version of each client, and who is in a squad together. It could also hold back messages,
  and close the short code by trying wrong ones.
- Nobody outside has reviewed the encryption. OpenMLS had an outside audit, the `spake2` library
  did not. The combination is ours.
- The consent text names no contact for support and privacy yet, which the SDK's licence asks for.
- Not tested: between clients on two computers, the clients on Linux, sharing from the real game, and through its long
  loading screens.

## Tests

`cargo test` runs the unit tests, the attacks on the server in `tests/attacks.rs`, and the real client against the real
server in `tests/clients.rs`. `src/http2.rs`, `src/hpack.rs` and part of
`src/game.rs` come from The Star Parable (MIT, `../LICENSE-star-parable`).

`src/telemetry.json`, the empty frame of the local API, comes from the SDK with `tools/shape.py`, and `src/fields.json`, the
names of all values, with `tools/fields.py`. The icon is drawn by `tools/icon.py`.

The window's sounds were made with ElevenLabs sound effects and mixed with synthesized tones. Its font is Oxanium
(SIL Open Font License, `src/window/oxanium-licence.txt`).

All these licences and those of the libraries are built into the programs: `verseband-terminal licences` shows them.
`tools/licences.py` collects them in `src/licences.txt`.

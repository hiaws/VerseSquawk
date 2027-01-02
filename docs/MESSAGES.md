# Lean messages

What the client sends, when, and how large it may be. Built in version 0.5, with keys for All stations in 0.7, and with drawers for friends after that. What friends get besides the state is new after 0.7.0.

## Principles

1. **Silence is normal.** Send when something changed, not because time has passed.
2. **Urgent at once, the rest can wait.** A missile matters now. A shield that recharges does not.
3. **Always the whole state.** Never only the changed fields: one lost message must not leave the others with wrong data.
4. **One size.** Every state looks alike to the server, whatever is in it.
5. **Facts, not countdowns.** Say once when somebody arrives, not every second how long it still takes.
6. **The client decides.** The server cannot read anything. It only limits how much somebody may send.

## When to send

The client compares what it would say with what it last sent, every 0.25 s.

| What changed | When it is sent |
|---|---|
| Alert, status (such as downed, dead, quantum travel), seat | at once, but at least 0.5 s after the last message |
| Everything else | at least 2 s after the last message |
| Nothing for 15 s | the same state again, as a sign of life |
| Somebody else starts transmitting, a friend has just added us, or the link is back | after a random 0 to 1 s, so that they need not wait for a change |
| The player stops | a goodbye, at once |

A message always carries the newest state. Changes that came up while waiting go out together.

## What counts as a change

| Value | Step |
|---|---|
| Health, hull | 1 % |
| Shields, hydrogen, quantum fuel | 5 % |
| Time of arrival | only if it moves by more than 10 s. The message has the seconds that are left, and the receiver counts down |
| All others | any change |

- 0 % and 100 % are always exact, and more than nothing never shows as 0 %.
- A 5 % value moves only when it is at least 3 points away from what was sent. Else it would flip back and forth at an edge.

## How large

| Message | Content | With encryption |
|---|---|---|
| **State** | 576 bytes, always filled up | about 720 bytes in a squad, 689 on All stations |
| **Friend marks** | the 64 places by which friends recognise the player, about 2 KB | about 2.2 KB |
| **Drawer**, on IFF | what the player chose for one friend, or a press for a friend: 2572 bytes, always filled up | about 2.7 KB |
| **More**, on IFF | what all friends get and the state has no room for. Looks like a drawer | about 2.7 KB |
| **Hello**, on All stations | the public half of the listener's key | 136 bytes |
| **Key**, on All stations | the sender's key, sealed for each listener who needs it | 24 bytes, and 88 for each listener. Everybody gets only their own, 80 bytes |

- Two strangers who form a squad write to each other in the place of a **key**: 40 bytes, sealed with the key that only the two of them have. They
  begin with 255, which no key does, then the kind, a number of 6 bytes that is higher with every question, and 32 bytes. The kinds: 17 ask, with the in-game name, 18 a promise of a key and a
  number that nobody can guess, 19 yes, with the other name, 20 yes, but into my squad, 21 and 23 the other one's key and number, 22 what was promised, 24 the proof that the number of six digits is the same,
  25 the squad code, sealed with the key behind those digits, 4 over. Newer programs than 0.10.2 send 24 by themselves. From 0.10.0 to 0.10.2 it waits until the player has compared the number. The server and programs up to 0.9.0 drop these or take them for a broken key. 0.9.0 asks with 1 and sends the code without
  any number: 1 is only read to say that they are too old, 2, 3 and 5 not at all. See `src/overture.rs`.
- To become friends they do the same, with the kinds 6 (ask, with the in-game name), 7 (yes, with the other one) and 8 to 16: the steps that two in a squad take, too,
  in pieces of 32 bytes. Programs up to 0.9.0 drop these. See `src/bond.rs`.
- The state is binary, not JSON. Texts are cut to: callsign 48 bytes, ship 64, location 128, destination 64, handle 32. All of it together, with the proof that two nets belong to one player, fits into the 576.
- At the end of what the state says are two bytes for the status that the player has set: how they want to play, and what. 0 is nothing, else it is the place in the list `Call` or
  `Activity` in `src/model.rs`, from 1. A number that a program does not know counts as nothing. So no text can be sent with it. 0.7.0 ignores both.
- After them come 8 bytes for the shard, or zeros if there is none: a value made from the shard's ID, the server's certificate and the sender's temporary id. A program on the
  same shard gets the same value, all others see only that it is another one. On IFF it is in the part for friends, and drawers have it too. It is remade when the player changes the shard,
  and that counts as something new. 0.7.0 ignores it. See `src/shard.rs`.
- **In a wing,** the last 9 bytes of a state on the Tacnet are used. The very last one is the squad of the sender, 1 for Alpha to 10 for Juliett, or 0. The 8 before it are one table for the
  whole wing: a number that goes up with every change, and then the icons of the ten squads with 5 bits each, by their place in the list `Kind` in `src/wing.rs`. Everybody sends the
  newest table they know with their next state, so nobody sends one only for that. The state without them is never longer than 565 of the 576 bytes. 0.9.0 ignores all nine.
- The rally point is one line of `src/places.csv`, such as `stanton,Seraphim Station`, with a number that goes up with every change. It comes from who leads or an officer, and every member checks both. Who leads says it again when somebody comes. That they close the squad they say right before
  they take everybody out. Both are messages like the ones for the door, so the server sees neither. Programs up to 0.10.2 drop them.
- **What a squad requires** is one byte: 1 ship, 2 condition, 4 place, 8 status. It is in the group's context (MLS, an extension with the number 0xf5a1) from the first key on, so all members have the same, and every program refuses a change to it. A program says in its key package that it
  knows this extension. Without that it cannot get in. Before, at the door, the member adds the byte to their first answer, but only if it is not 0. The server can read it there, and could change it. Then the newcomer finds out with the first key, before they have sent anything, and goes.
- Long invites for such a squad begin with `tpi7` or `tpi8` and have the byte inside. Between strangers it is in the kind: 32 to 47 instead of 18, and 48 to 63 instead of 21.
- Who has invited a stranger says so once, when they are in, with their id. It is a message like the ones for the door, and only counts about somebody who came in the last 5 minutes. Programs up to 0.10.2 drop it.
- Who assigns people sends a message like the ones for the door. It names up to 24 of them by the first 12 bytes of their ids, so 99 people need five. Each one's program checks
  that it is from the leader or from somebody whom the leader lets do it, and its next state says where they are. For that, the leader sends the list of these, up to 10 whole ids: at
  every change, and a second after somebody begins to transmit. A list from anybody else is ignored. 0.9.0 drops both.
- All strangers of a server are in one room. Its name is made from the server's certificate. Up to 0.7.0 it was made from the shard's ID.
- The friend marks go out when a transmission starts, when somebody else starts one, when the link is back, and when the friends change. Never with every state, and at most every 3 s.
- On IFF and All stations the server keeps the last state and marks of everybody, still sealed, and gives them to who comes later.
- All stations has no friend marks.
- The last byte of the friends' part of the state on IFF says what all friends get, one bit each: 1 handle, 2 place, 4 ship, 8 condition,
  16 flight and weapons, 32 money and record, 64 the status that they have set. Up to 0.7.0, programs know only the first three, and ignore the rest.
- If that is condition, flight or money, a message with the values follows each state, in the shape of a drawer, but sealed for all friends
  who have no choice of their own. If only its own values are new, such as the speed, it goes out every 4 s. Nobody gets it if every
  friend has a choice of their own.
- A drawer and that message also carry the status and the condition as the squad gets them, as far as the friend gets what they are about. The condition
  alone gives health, downed or dead, and alerts.
  In a drawer, each part of them needs its own value in the choice: the seat, the lights, the decoys, the destination.
  If the texts are so long that there is no room, the condition is left out.
- Without the game, a player stays on IFF. The friends' part of the state then has only the callsign, *not in game* or *no signal*, and the status that they have set. Drawers
  have the same, and nobody may press anything. The size and the pace stay as they are.
- On the Tacnet, ship, status and condition can be left out of the state. It keeps its size.
- A drawer goes out only if some friend has a choice of their own. Then it is one every 2 s, to one friend at a time, whether they
  are there or not and whether anything is new or not. So the server learns that such friends exist, but not who or how many, and
  sees no fight in it. Who is heard takes turns, and every fourth one goes to somebody who is not. Whose choice has
  changed or who has just come is first.
- Such a friend gets a wrong key in the friend marks, so they cannot open the friends' part of the state. Everything for them is in the drawer.
- The drawer begins with 12 bytes: a 0, what the friend may press in the player's game (2 bits for each of the first seven actions: 0 no, 1 ask, 2 yes, and a 3 in the eighth place if there are more),
  and the number and the outcome of their last press. The other actions are in the last 8 bytes, where programs up to 0.9.0 do not look. Then it has the choice as 256 bits, and the values in the order of `drawers::ITEMS`: one byte for the length, or for a usual
  word, and the text. **New values and words only ever come at the end of their lists.**
- A press looks like a drawer to the server and to everybody but that friend. It begins with a 1, then: the temporary id of the
  player whose game it is, the number of the drawer from which the friend knows that they may, how many ms ago that came, and
  the number of the press in the list, see `src/hands.rs`. It is refused if the number of the message is not new, if it is for another transmission, if both
  were on the way for more than 5 s together, or if the player does not allow it (any more).
- A press does not wait for the 2 s of the drawers, so the server can tell that it was one, but not which or for whom. The answer
  is in the next drawer for that friend, at the usual pace.
- Whether a press is done is decided only by the program of the player whose game it is. Without their consent, given on their
  own computer, it drops all of them. No path leads there from the telemetry, the API, the control or the mirror.
- The server passes a drawer on, but does not keep it for who comes later. If an address has used half of what it may make the
  server send, its drawers are left out first. With 100 people on IFF who all have such friends, the server sends about
  14 MB/s for them (calculated, not measured).
- The hello goes out once, when a transmission starts there or the link is back. The server keeps it for who comes later.
- The key goes out only right before a state: to newcomers after a second, so that several get it together, and to everybody
  5 seconds after somebody has left, or when it is 3 minutes old. Many who leave cause one new key.
- In a squad, the server says who leads and gives everybody a new note for the time after a restart: 112 bytes, and 32 for each
  member. Both go out whenever somebody comes, goes or is back, or the key changes.
- Who leads tells the server who does from now on and who comes next: the ids of those who may assign others, up to 10. With no change of the leader, it is their own id. It goes out with
  the list for the members. The server puts the members in that order, and by when they came, and the note has it, too. So the server knows who may assign, but not who is in which
  squad of the wing. A server says whether it can do this in the byte after its version, and one that does not say so never gets it.
- What members' programs tell each other (door, tries, adding friends, goodbye) has the size of a state.

## When a signal counts as lost

- **At once**, if the server says that the connection is gone.
- **After 35 s** without a message otherwise. That is two signs of life missed, and some spare time.
- **After 5 minutes** the contact is dropped.

Up to 15 s since the last message is normal, and must not look like a problem on the screen.

## Limits on the server

- On average 4 messages a second for each connection, and 10 in a burst. The rules above stay below 2, with the keys of All stations too, and below 3 with drawers.
- A new kind of message needs a reason why it does not fit into the state.

## What it costs

Measured in the recordings of 19 and 20 December 2026: 11 minutes, without a real fight. The rules gave one message in about 10 s. The fight is calculated with one message every 2 s, for everybody at the same time.

| Squads of 8 | Before | Calm | Everybody fights |
|---|---|---|---|
| 300 players | 49 Mbit/s | 1.2 Mbit/s | 6 Mbit/s |
| 10,000 players | 1.6 Gbit/s | 40 Mbit/s | 200 Mbit/s |

These are calculated from the sizes, without the overhead of the network. Not tested under load. They are for squads only: on IFF and All stations everybody gets everything, so these stop at 100 players for each server until they have a design of their own.

A full room of strangers was tested in the program itself, without a network: 100 players who all say something every 2 s, while every second one goes and another comes. Each of them received 38 KB/s and sent 1.5 messages a second.

## The price

The server cannot read more than before, but it sees *when* something changes. Many messages in a short time look like a fight. The terms say that.

If that is ever too much: a fixed message every 2 s hides it, and costs as much as the fight above, all the time.

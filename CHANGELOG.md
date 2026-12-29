# Changelog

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

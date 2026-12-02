# LAN Boost

When one of your computers has a file, or is downloading it, DDM on another computer at home gets
it from that computer at the speed of your local network, often ten to a hundred times faster than
the internet, and checks it piece by piece. Two computers downloading the same file fetch it from
the internet only once between them, and give each other their parts.

LAN Boost is **off until you turn it on**, it works **only between DDMs you paired**, and it stays
on your local network.

## Turn it on

On each computer:

1. **Options → Remote**.
2. Tick **LAN Boost: share downloads with your other DDMs**.
3. Click **OK**.

LAN Boost uses the remote control's address and port (**Listen on**, **Port**), its connection and
its certificate. The first time, Windows may ask whether to let DDM communicate on networks: allow
it on private networks.

## Pair two computers

1. On one computer: **Options → Remote → Pair with DDM...** It lists the other computers whose
   DDM has LAN Boost on, by their names. Click the one to pair with.
2. On the other computer, DDM asks: **WORK-PC asks to pair with this DDM**, with a six-digit
   code. The window on the first computer shows a code too.
3. Check that the code is the same on both, and click **Pair** on both. If they differ, click
   **Codes differ**: something on the network may be in between. **Not now** on the other
   computer says no (it isn't asked again from there for ten minutes).

A computer whose **Pair with DDM** window is open is listed too, as before (its DDM may be older,
or not found by its name on this network). Nothing pairs without a click on each computer and
the same code on both.

After three tries that end without pairing once a code was shown (codes that differ, a code left
without its clicks), pairing is locked for ten minutes, and the window says so. What another device
sends before any code is shown never counts, nor a request you say **Not now** to or leave
unanswered: no one on the network can lock you out. The two DDMs are paired for good; **Remove**
in the Paired devices list unpairs one at once.

## How they find each other, and stay connected

Each DDM finds the others by itself, whichever way the network lets it:

- by its name on the local network (mDNS, as `_ddm._tcp`, over IPv4 and IPv6), which also
  follows a computer whose address changed;
- by a short announcement only your paired DDMs can read (broadcast on each network, and sent
  straight to where each paired DDM was last);
- and, when a router drops both (some keep Wi-Fi devices apart), by asking each paired DDM
  directly at its last address, every minute.

It looks again at once after the computer wakes from sleep, when it joins another network, and
when a cable is plugged in. Every network adapter counts: Wi-Fi, Ethernet, a cable straight to
the other computer, a VPN.

**Options → Remote → Paired devices** says how each one is now: **Online (cable)**, **Online
(Wi-Fi)** (the adapter it is reached over), or why not; select it for the details and the fix:

- **Not found**: not on any network this computer is on now (it is off, asleep, or away).
- **Not answering**: found, but its connection is refused. On that computer, Windows Defender
  Firewall keeps DDM out: allow Dannex Download Manager there (**Windows Security → Firewall &
  network protection → Allow an app through firewall**), on **Private** networks, and **Public**
  ones too for a cable straight between two computers (Windows counts it as public). A router
  that keeps its Wi-Fi devices apart (often a guest network) does the same: use the main network.
- **Unpaired there**: the other DDM removed this one; pair again.
- **Clock off by 12 min** (for example): set the clock right on either computer.

When a paired computer's clock is more than five minutes off this one's, the two find each other
more slowly until it is set right.

## What happens then

There is nothing to do: a download of a file that a paired DDM has, or is downloading, takes it
from that computer as well as from the internet. In the progress window, its connections say
**From LIVING-ROOM-PC** (the other computer's name).

- **A finished file** comes whole from the other computer, as fast as the network allows.
- **A file the other computer is still downloading**: what it already has comes over the network
  at once, and its new parts as they arrive; meanwhile this computer's own connections fetch the
  parts the other one isn't fetching, and give them back. A computer that goes away midway is left
  out, and the rest comes from the internet.
- **Torrents**: a torrent you add on one computer asks your paired DDMs whether they share it
  now (finished and still shared, or downloading), and takes each one that does as its first
  peer, at home-network speed, over the cable too. They also find each other the usual way
  (BitTorrent's local peer discovery is on while LAN Boost is), which some routers block between
  Wi-Fi devices. A torrent the first computer stopped sharing (stopped, removed, or a sharing
  limit reached in Torrent settings) can't come from it.

## A cable between two computers

A network cable plugged straight from one computer into the other works too, with or without
your home network beside it: each computer takes an address of its own on the cable
(`169.254.x.x`), and LAN Boost finds the other one there. When the two are on both, the cable is
used first while it answers, and the home network when it doesn't (unplugged). Windows counts a
cable with no router at its end as an unidentified, public network: unless DDM is allowed on
public networks in Windows Defender Firewall, the other computer can't reach this one over the
cable, and LAN Boost uses your home network between them instead.

## Checked piece by piece

Another computer's bytes are trusted no more than another server's (see
[Connections and speed](connections-and-speed.md)): before it is used, its copy is compared with
the file's own server at random places; when the file's hash or a Metalink's piece hashes are
known, every byte is checked against them; otherwise the finished file is compared with its server
again at random places, and with the other computer's own SHA-256 of its copy. A computer that
sends wrong bytes is left out and its parts come again from the internet.

## Privacy and security

- **Paired DDMs only.** An unpaired device gets nothing, not even the list of your files. A paired
  one can get only files that are in your download list, matched by their address and size (or
  their SHA-256), never another file on your computer.
- **Pairing is approved on both computers.** The code covers everything the two computers sent
  (their keys, certificates and names), and each committed to its own before it saw the other's:
  a device that tried to sit between them shows another code, except by a one-in-a-million
  chance on each of its three tries.
- **Encrypted and signed.** Every request goes over HTTPS with the other DDM's own certificate,
  the only one trusted for it, and carries a key only your two DDMs know; none is in an address
  or a log. The keys are kept in the system's keychain (Windows Credential Manager, the Secret
  Service on Linux, the macOS keychain), or in DDM's own data folder where there is none (a
  portable copy). While the keychain is locked, a DDM whose key is there isn't used.
- **Quiet.** Nothing is sent before you turn LAN Boost (or the remote control) on. Then DDM says
  "is anyone of mine there?" on the local network now and then, in a form only your paired DDMs
  can read; it answers by its computer's name to whoever asks for DDMs there (mDNS: the name, the
  port, its version and its certificate's fingerprint, nothing of your downloads); and while a
  **Pair with DDM** window is open, it says its computer's name.
- **Asked, never paired by itself.** A request to pair shows on the screen with its code; it
  pairs only once someone clicks **Pair** on both computers. Requests are held back (one every
  few seconds from a network, none for ten minutes after **Not now**).
- **Local only.** DDM listens on your local network's addresses only (or on this computer alone,
  if **Listen on** says so; then no other computer finds it), and LAN Boost answers devices with
  a local network address only, whichever address it listens on. A computer that says it moved
  is believed once it answered at its new address.
- **Not slowed by the Speed Limiter.** Bytes from your other computers don't cross the internet
  line, so the limits leave them alone.

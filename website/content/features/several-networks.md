---
name: Several connections at once
title: Download one file over Wi-Fi, cable and a phone together
headline: Two ways online? Use both for one file.
line: One download over Wi-Fi, a cable and a phone's data together, each bringing its own parts.
lede: If your computer reaches the internet in more than one way, DDM can download one file over all of them at once. Each connection brings its own parts, and their speeds add up.
description: Dannex Download Manager can download one file over several internet connections at once, such as Wi-Fi, a cable and a phone's mobile data, with a speed limit and a data allowance for each.
group: network
order: 205
since: 2.5.0
where: Options → Connection → Internet connections...
help: connections-and-speed.md#several-internet-connections-at-once
shot: images/help/progress-networks.webp
shot_alt: A download's progress window over three networks, with how much faster they are together and the network of each connection
---

## Turn it on once

It is off until you ask for it. Open **Options → Connection → Internet connections...** and tick
**Download over several internet connections at once**. The list shows every connection this
computer has, its address, and whether it is ready.

Wi-Fi and cable are ticked by themselves. A phone, mobile data, a VPN and any connection marked
as metered stay off until you tick them, because their data may cost money.

![Internet connections: Wi-Fi, a cable and a phone ticked, each with what it brought this month, and the name, colour, speed limit and data allowance of the one selected](images/help/networks.webp)
*Each connection, what it brought this month, and its own limits.*

## Your phone's data stays yours

Give each connection a limit of its own: a speed, or so many MB a day, a week or a month. When an
allowance is used up, the download goes on over the others and that one rests until the next
period. **Downloads → Statistics** shows what each brought this month.

## See what each one brings

The progress window says how much faster they are together, or says plainly that they are no
faster than one alone. Its **Networks** tab has a row for each, with its speed and its share of
the file. Untick one to take it off this download; its parts go to the others.

When a connection drops, the others take over its parts. DDM tries the lost one again every few
seconds and uses it as soon as it answers.

## From the command line too

`get --networks` downloads over the connections you name, such as
`--networks "Wi-Fi,Ethernet"`, or, alone, over those ticked in Options. See
[the command line](/features/command-line.html).

## When it doesn't help

- **Wi-Fi and a cable to the same router share one line**, so together they are no faster. DDM
  says so when it sees it.
- **Some servers are the limit themselves.** If one connection already gets all a server gives,
  another adds nothing.
- **A chosen [network adapter](/features/network-adapter.html) or a VPN always wins**: downloads
  stay inside it, over one connection.
- Torrents, video pages and image galleries use the main connection.

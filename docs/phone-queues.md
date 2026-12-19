# Queues and the Downloads page on your Android phone

A queue runs its downloads when you want them to run: at night, on weekdays, only on Wi-Fi, only
while the phone charges. This page is about queues in
[DDM for Android](https://dannex.kavangi.co.ke/android.html), and about what its Downloads page can
do with your list. What keeps a download running with the screen off is in
[Downloads on your Android phone](phone-downloads.md). Queues on the computer are in
[Queues and the Scheduler](queues-and-scheduler.md).

## Queues

Open **Queues** from the side panel, from the Downloads page's **⋮** menu, or in **Settings → Downloads**. Each
queue has its card: its name, when it runs, the days as seven circles, and what is in it.

There is always one, **Main**. New downloads go there unless you choose another queue when you add
them, or another one for good in **Settings → Downloads → New downloads go to**. A download can also be in **No
queue**: it starts as soon as it can.

### Make one for the night

1. **Add a queue**, and give it a name: "Night".
2. Turn on **Start by itself**. Choose the days, and the hour it **Starts**: 01:00.
3. Turn on **Stop at an hour** if it should be done by the morning: 07:00. What is left then goes on
   at the next start. A queue can run over midnight: from 23:00 to 06:00 is one night, and it counts
   as the day it began.
4. Put downloads in it: choose the queue when you add one, or tap a download and then **Choose a queue**.

Without **Stop at an hour**, a queue runs until everything in it is downloaded.

### What else a queue decides

| | |
|---|---|
| **Files at once** | Its own number, or shared with the other downloads. With its own number it never waits for the others. DDM never runs more than twelve files at once in all |
| **Speed limit** | For all its files together, within the limit in Settings |
| **Tries** | How often a download that fails is tried again |
| **Network** | Wi-Fi only, any network, or as in Settings |
| **Only while charging** | Unplugged, it waits and goes on by itself later |
| **After the last download** | Nothing, tell me, or pause everything else and tell me |

### Start now and Stop

**Start now** runs a queue before its hour. **Stop** holds it, also within its hours. Either lasts
until the queue's next start by the clock; from then on the timetable counts again. A queue without
hours stays stopped until you start it.

To download one file now and leave the rest for the night, tap it and then **Download now**: that takes it
out of its queue.

### The order

Drag a queue's card up or down to say which one goes first, and a download up or down within its
queue's page. With TalkBack, each has **Move up** and **Move down** among its actions.

### Starting on the minute

Android lets an app start on the minute only when you allow it. On Android 12 and later, DDM asks
for that with a card on the Queues page, **Queues may start some minutes late**: tap it, and turn on
**Alarms & reminders** for DDM. DDM uses it for nothing else. Without it queues start all the same,
some minutes after their hour, or later when the phone has lain still for long.

The hours are the phone's own: restart it, travel to another time zone or set its clock, and
the next start is worked out again.

### You used "Download only at certain hours"?

Those hours are now the main queue's. Nothing needs setting again: the days and hours are the ones you
had, and the downloads that waited for them are in the main queue.

## The Downloads page

The band at the top shows what runs, how much is left and for how long, and when the next queue
starts. It says so when the phone is nearly full.

- **The chips** show only some of the list, each with its count: what isn't finished, what failed,
  videos, music, torrents and so on.
- **Search** finds words from a download's name or site. **Sort** orders the list by date, name, size
  or speed, either way round; DDM keeps the order you choose.
- **A finished row** says when it finished, and has a button to open or play the file.
- **Tap a row** for its menu: rename, move to a folder, copy its link, share, download again, another queue,
  its checksum, remove. **Press and hold** to tick several.
- **Removed something by mistake?** **Undo** brings it back as it was, with what was downloaded already.

### A download's own page

**Details** in the menu shows the file's connections, each filling its part of the bar, and the
speed over the last minute. Below are where it is saved, whether it goes on where it was after a
stop, and its queue.

**Use a new address** is for a link that has expired: copy a fresh link to the same file, and the
download goes on with what it has.

**Checksum** tells whether a file is exactly the one its site offers: paste the code from the site
(MD5, SHA-1 or SHA-256), and DDM compares them.

### Add several

Paste links, or any text with links in it. DDM asks each server once what its link is, and shows the
names and sizes. Links to web pages and links that no longer work are shown, but not ticked.
Choose a queue and a folder for all of them, and download the ones that are ticked.

## The widget and the notification

Both have one button that pauses everything, or goes on with everything, and both say which queue starts next.

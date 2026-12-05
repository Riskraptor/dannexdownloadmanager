# Security

Please report security problems privately, not in a public issue: use GitHub's
**[Report a vulnerability](https://github.com/Riskraptor/dannexdownloadmanager/security/advisories/new)**
form on this repository. Say what you found, how to reproduce it, and which version you used
(**Help → About** shows it).

You'll get an answer as soon as possible, and a fix is released before the details are made
public.

What matters most here:

- **The browser host and the command channel.** Downloads handed over by the browser extension
  go through the native messaging host (`crates/nmhost`), which only answers DDM's own extension,
  and the running app listens only on `127.0.0.1` with a random token (`crates/ipc`).
- **Helpers downloaded at run time.** Each helper program is checked against its publisher's
  signing key or published checksums before it runs (`crates/tools`).
- **Files written to disk.** Downloaded names are sanitised before they become paths
  (`crates/engine/src/naming.rs`).

Only the latest release gets security fixes during the preview (0.x).

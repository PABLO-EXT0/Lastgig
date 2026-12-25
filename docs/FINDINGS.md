# Quota watcher: what each system allows (researched 2026-12-23; nothing tested on a device)

"Doc" = read in documentation. "To test" = my expectation, needs a prototype first.

| Need | Linux | Windows | Android |
|---|---|---|---|
| Usage per app | eBPF per connection, needs root (doc: picosnitch does this with remote addresses) | ETW kernel TcpIp events carry PID, size, source and destination address (doc: TcpIp_TypeGroup1); admin service needed (to test) | NetworkStatsManager totals per app with the user-granted Usage access. To test: how late totals arrive |
| Local vs internet | Yes, from the remote address | Yes, from the remote address | Not per app: the statistics carry no addresses. The PC can measure its own traffic with the phone's address and subtract it |
| Pause an app | nftables cgroup match, or a cgroup eBPF filter; allow private addresses (to test) | Windows Filtering Platform filter by app path and remote address (doc: both conditions exist); no own driver expected (to test) | Only through VpnService, as NetGuard does. One VPN app at a time (doc: NetGuard FAQ) |
| Mark connection as metered | NetworkManager `connection.metered` | User flips it in Settings; Ethernet and Wi-Fi both have it (doc) | User sets "Treat as metered" on the Wi-Fi network |

- Pausing means cutting an app's internet. Only Grabbit can truly pause and resume, and it needs a new command: its local socket has none today (grabbit/app/ipc_server.py).
- Other devices (TV, guests) are invisible to both apps. Provider's number minus PC minus phone gives that total. Some routers share a counter over UPnP; many don't, and it can wrap at 4 GB. Never promise it.
- No provider login or scraping. The person types in what the provider says is left.
- Plain home-network traffic doesn't pass through the provider. Likely suspects when a transfer "uses quota": the sending tool goes through a server, or the phone backs the new file up. Unconfirmed. File check exists to find out.
- File check can say an app uploaded during the transfer. It cannot prove it was the same file; the wording respects that.
- Android 17: apps targeting API 37 need ACCESS_LOCAL_NETWORK to talk to the PC (doc).

Mockup source: /mnt/project-files/mockup/apps/quota/ (open index.html through a small web server or directly). Every number is a sample; "Lastgig" is a placeholder name.

## Tested on PABLO's phone

vivo V2318, Android 16, on Wi-Fi with a VPN app running.

- A 10 MB download was measured 2.44% over its size.
- Android's totals were complete 5.1 s after the download ended.

One run on one phone: mobile data and larger files are not tested.

## Phone pausing (built, not yet tried on a phone)

- Only the paused apps are put into Lastgig's VPN, and nothing they send is forwarded. Other apps are outside it.
- Private, link-local and multicast addresses are not routed into it, so the home network should keep working. A home device reached by a public IPv6 address is cut off too.
- When the Underpass VPN app (checked by package and signing certificate) is connected, Lastgig asks it to do the blocking instead: the VPN stays on and Android asks nothing. Underpass drops the list when it disconnects or Lastgig's process ends, so a small foreground service keeps that process alive and asks Underpass every few seconds whether the pause still holds.
- Otherwise it takes the one VPN slot. With another VPN app on (PABLO's phone has one), pausing disconnects it, so the app asks first. Resuming frees the slot but does not switch the other VPN back on.
- Nothing is saved: if the service or app stops, or the phone restarts, nothing is paused. Always-on VPN is turned down.
- Traffic another app carries for a paused one (Android's download manager, push messages) is not blocked. Apps that share a user ID pause together.

To check on the phone: a paused app has no internet and others do; it still reaches a device at home; "Resume all" and switching the VPN off in Settings both lift it; with the other VPN on, nothing changes until confirmed. With Underpass connected: no question, the VPN stays on, disconnecting it (or restarting it) shows the apps as not paused, and swiping Lastgig away keeps the pause.

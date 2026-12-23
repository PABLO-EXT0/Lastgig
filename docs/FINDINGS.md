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

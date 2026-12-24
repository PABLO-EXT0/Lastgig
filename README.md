# Lastgig

Shows how much of your monthly internet quota each app uses on a computer (Linux, Windows) and an Android phone,
warns you as it runs low, and can pause an app's internet. Home network traffic keeps working.

The plan is in [docs/PLAN.md](docs/PLAN.md), and what each system allows in [docs/FINDINGS.md](docs/FINDINGS.md).

## Download

[Latest release](https://github.com/PABLO-EXT0/Lastgig/releases/latest)

## What it does on Windows, and uninstalling

The installer needs administrator rights. It installs a service, the Lastgig helper, which measures traffic per app
and pauses the apps you choose. If the service stops or is removed, every pause is lifted. To uninstall, use
Settings > Apps > Installed apps > Lastgig > Uninstall; it removes the service too.

## Code signing policy

Windows releases are not signed yet. This project is applying to SignPath Foundation. Once accepted: free code
signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org).

Author, reviewer and approver: [PABLO-EXT0](https://github.com/PABLO-EXT0)

## Privacy

Lastgig has no telemetry, no analytics, no server and no account. Usage figures stay on your devices. A paired phone
and computer talk to each other, encrypted, on your home network only. The only internet use is checking GitHub for
updates when you press Check for updates, and downloading them.

## License

GPL-3.0-only, see [LICENSE](LICENSE).

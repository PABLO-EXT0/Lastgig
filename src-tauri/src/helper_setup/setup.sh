# Installs the helper for an AppImage. Run as root by pkexec or sudo, with the
# helper on standard input and its SHA-256 as $1. Root cannot read the
# AppImage's mount, and a file the user can write must never be run as root: so
# the bytes go into a folder only root can write, are checked there, and only
# that copy runs.
#
# The lines are joined with ";" into one command (see linux.rs): each line is a
# whole statement, with no single quote and no backslash.
set -u
PATH=/usr/sbin:/usr/bin:/sbin:/bin
umask 077
mkdir -p -m 755 /usr/local/lib/lastgig || exit 1
d=$(mktemp -d /usr/local/lib/lastgig/setup.XXXXXX) || exit 1
trap "rm -rf $d" EXIT
cat >"$d/lastgig-helper" || exit 1
echo "$1  $d/lastgig-helper" | sha256sum -c --status || { echo "The helper arrived damaged, so nothing was installed." >&2; exit 1; }
chmod 700 "$d/lastgig-helper" || exit 1
"$d/lastgig-helper" install --any-app || exit 1

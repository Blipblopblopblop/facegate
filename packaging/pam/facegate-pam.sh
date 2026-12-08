#!/bin/sh
# Enable or disable Facegate for a PAM service.
#
#   facegate-pam.sh enable  <service>    e.g. sddm, plasmalogin, kde, sudo, polkit-1
#   facegate-pam.sh disable <service>
#   facegate-pam.sh status
#
# Adds "-auth sufficient pam_facegate.so" as the first auth rule. "sufficient"
# means a recognised face logs you in and anything else falls through to the
# password; the leading "-" makes PAM skip the line if the module is missing.
# If the service only has a vendor file (/usr/lib/pam.d), an override copy is
# created in /etc/pam.d; "disable" removes the line (and the copy it created).
set -eu

LINE='-auth      sufficient  pam_facegate.so   # added by facegate'
MARK='# added by facegate'
CREATED='# facegate: override of vendor file, safe to delete'

usage() { echo "usage: $0 enable|disable <service> | status" >&2; exit 2; }
need_root() { [ "$(id -u)" -eq 0 ] || { echo "run as root" >&2; exit 1; }; }
# Service names are plain file names in /etc/pam.d (no paths, no hidden files).
valid() {
    case "$1" in
        ''|.*|*[!A-Za-z0-9._-]*) echo "invalid PAM service name: '$1'" >&2; exit 2 ;;
    esac
}

enable() {
    svc=$1; etc=/etc/pam.d/$svc; vendor=/usr/lib/pam.d/$svc
    if [ ! -e "$etc" ]; then
        [ -e "$vendor" ] || { echo "no PAM service '$svc'" >&2; exit 1; }
        { echo "$CREATED"; cat "$vendor"; } > "$etc"
    elif ! grep -qF "$MARK" "$etc"; then
        cp -p "$etc" "$etc.facegate-backup"
    fi
    if grep -qF "$MARK" "$etc"; then echo "$svc: already enabled"; return; fi
    tmp=$(mktemp)
    # Insert before the first auth rule (keeps a leading #%PAM-1.0 header in place).
    awk -v line="$LINE" '!done && /^[[:space:]]*-?auth[[:space:]]/ { print line; done=1 } { print }
        END { if (!done) print line }' "$etc" > "$tmp"
    chmod 644 "$tmp"; mv "$tmp" "$etc"
    echo "$svc: enabled ($etc)"
}

disable() {
    svc=$1; etc=/etc/pam.d/$svc
    [ -e "$etc" ] || { echo "$svc: not configured"; return; }
    if head -n1 "$etc" | grep -qF "$CREATED"; then rm -f "$etc"; echo "$svc: override removed"; return; fi
    tmp=$(mktemp); grep -vF "$MARK" "$etc" > "$tmp"; chmod 644 "$tmp"; mv "$tmp" "$etc"
    rm -f "$etc.facegate-backup"
    echo "$svc: disabled"
}

status() {
    found=0
    for f in /etc/pam.d/*; do
        if grep -qF "$MARK" "$f" 2>/dev/null; then echo "enabled: $(basename "$f")"; found=1; fi
    done
    [ "$found" -eq 1 ] || echo "Facegate is not enabled for any PAM service"
}

case "${1:-}" in
    enable) [ $# -eq 2 ] || usage; valid "$2"; need_root; enable "$2" ;;
    disable) [ $# -eq 2 ] || usage; valid "$2"; need_root; disable "$2" ;;
    status) status ;;
    *) usage ;;
esac

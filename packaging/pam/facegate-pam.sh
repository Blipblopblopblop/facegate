#!/bin/sh
# Enable or disable Facegate for PAM services.
#
#   facegate-pam enable  <service>...   e.g. kde kde-face plasmalogin sddm sudo polkit-1
#   facegate-pam disable <service>...
#   facegate-pam status
#
# Adds "-auth sufficient pam_facegate.so" as the first auth rule. "sufficient"
# means a recognised face logs you in and anything else falls through to the
# password; the leading "-" makes PAM skip the line if the module is missing.
# If the service only has a vendor file (/usr/lib/pam.d), an override copy is
# created in /etc/pam.d; "disable" removes the line (and the copy it created).
#
# kde-face is the KDE lock screen's hands-free "Face" method: a stack of its own
# that only checks the face, retried by the lock screen without pressing Enter.
#
# While any service uses the face, login-screen stacks (plasmalogin, sddm,
# login, ...) that do not get an "optional ... report_only" line. It never
# authenticates; it tells the daemon when the password was used, which turns
# face unlock on after a restart (see security.password_after_boot).
set -eu

LINE='-auth      sufficient  pam_facegate.so   # added by facegate'
REPORT='-auth      optional    pam_facegate.so report_only   # added by facegate (password report)'
MARK='# added by facegate'
CREATED='# facegate: override of vendor file, safe to delete'
ETC=${FACEGATE_PAM_ETC:-/etc/pam.d}      # overridable for tests
VENDOR=${FACEGATE_PAM_VENDOR:-/usr/lib/pam.d}
LOGIN_STACKS='plasmalogin sddm login gdm-password lightdm'

usage() { echo "usage: $0 enable|disable <service>... | status" >&2; exit 2; }
need_root() { [ -n "${FACEGATE_PAM_ETC:-}" ] || [ "$(id -u)" -eq 0 ] || { echo "run as root" >&2; exit 1; }; }
# Service names are plain file names in /etc/pam.d (no paths, no hidden files).
valid() {
    case "$1" in
        ''|.*|*[!A-Za-z0-9._-]*) echo "invalid PAM service name: '$1'" >&2; exit 2 ;;
    esac
}
exists() { [ -e "$ETC/$1" ] || [ -e "$VENDOR/$1" ]; }
# A face line (not a report line) is in the file.
uses_face() { grep -F "$MARK" "$1" 2>/dev/null | grep -vqF 'report_only'; }
has_report() { grep -F "$MARK" "$1" 2>/dev/null | grep -qF 'report_only'; }

# Make $ETC/$1 editable: copy the vendor file if needed, back up ours once.
prepare() {
    etc=$ETC/$1; vendor=$VENDOR/$1
    if [ ! -e "$etc" ]; then
        [ -e "$vendor" ] || { echo "no PAM service '$1'" >&2; exit 1; }
        { echo "$CREATED"; cat "$vendor"; } > "$etc"
        chmod 644 "$etc"
    elif ! grep -qF "$MARK" "$etc" && [ ! -e "$etc.facegate-backup" ]; then
        cp -p "$etc" "$etc.facegate-backup"
    fi
}

# Insert line $2 before the first auth rule of file $1.
insert() {
    tmp=$(mktemp)
    awk -v line="$2" '!done && /^[[:space:]]*-?auth[[:space:]]/ { print line; done=1 } { print }
        END { if (!done) print line }' "$1" > "$tmp"
    chmod 644 "$tmp"; mv "$tmp" "$1"
}

# Remove our lines matching $2 from file $1; drop the file if we created it and nothing of ours is left.
strip() {
    tmp=$(mktemp)
    awk -v mark="$MARK" -v pat="$2" '!(index($0, mark) && index($0, pat))' "$1" > "$tmp"
    chmod 644 "$tmp"; mv "$tmp" "$1"
    if ! grep -qF "$MARK" "$1"; then
        if head -n1 "$1" | grep -qF "$CREATED"; then rm -f "$1"; else rm -f "$1.facegate-backup"; fi
    fi
}

enable_face() {
    svc=$1; etc=$ETC/$svc
    if [ "$svc" = kde-face ]; then
        if [ -e "$etc" ] && ! head -n1 "$etc" | grep -qF "$CREATED"; then
            echo "kde-face: $etc exists and was not made by facegate; leaving it" >&2; exit 1
        fi
        printf '%s\n#%%PAM-1.0\n# KDE lock screen "Face" method: face only, retried by the lock screen.\n%s\n' \
            "$CREATED" 'auth       required    pam_facegate.so noninteractive   # added by facegate' > "$etc"
        chmod 644 "$etc"
        echo "kde-face: enabled ($etc)"
        return
    fi
    prepare "$svc"
    if uses_face "$etc"; then echo "$svc: already enabled"; return; fi
    if has_report "$etc"; then strip "$etc" report_only; prepare "$svc"; fi
    insert "$etc" "$LINE"
    echo "$svc: enabled ($etc)"
}

disable_face() {
    svc=$1; etc=$ETC/$svc
    [ -e "$etc" ] && uses_face "$etc" || { echo "$svc: not enabled"; return; }
    strip "$etc" 'pam_facegate.so'
    echo "$svc: disabled"
}

# Keep report lines in login stacks exactly while some service uses the face.
sync_reports() {
    any=0
    for f in $ETC/*; do uses_face "$f" && any=1 && break; done
    for svc in $LOGIN_STACKS; do
        etc=$ETC/$svc
        exists "$svc" || continue
        if [ "$any" -eq 1 ]; then
            if ! uses_face "$etc" && ! has_report "$etc"; then prepare "$svc"; insert "$etc" "$REPORT"; fi
        elif has_report "$etc"; then
            strip "$etc" report_only
        fi
    done
}

status() {
    found=0
    for f in $ETC/*; do
        if uses_face "$f"; then echo "enabled: $(basename "$f")"; found=1; fi
    done
    for f in $ETC/*; do
        if has_report "$f"; then echo "password report: $(basename "$f")"; fi
    done
    [ "$found" -eq 1 ] || echo "Facegate is not enabled for any PAM service"
}

cmd=${1:-}
[ $# -ge 1 ] && shift
case "$cmd" in
    enable|disable)
        [ $# -ge 1 ] || usage
        for s in "$@"; do valid "$s"; done
        need_root
        for s in "$@"; do "${cmd}_face" "$s"; done
        sync_reports
        ;;
    status) status ;;
    *) usage ;;
esac

#!/bin/sh
# Enable or disable Facegate for PAM services.
#
#   facegate-pam enable  <service>...   e.g. kde kde-face plasmalogin sddm sudo polkit-1
#   facegate-pam disable <service>...
#   facegate-pam wallet-enable | wallet-disable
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
#
# wallet-enable adds "-session optional pam_facegate.so kwallet" before
# pam_kwallet5 in login stacks, so KWallet opens with its Facegate secret after
# face and password logins alike. Run by `facegate wallet-setup` only after the
# wallet's password has been changed to that secret.
set -eu

LINE='-auth      sufficient  pam_facegate.so   # added by facegate'
REPORT='-auth      optional    pam_facegate.so report_only   # added by facegate (password report)'
WALLET='-session   optional    pam_facegate.so kwallet   # added by facegate (wallet)'
MARK='# added by facegate'
CREATED='# facegate: override of vendor file, safe to delete'
ETC=${FACEGATE_PAM_ETC:-/etc/pam.d}      # overridable for tests
VENDOR=${FACEGATE_PAM_VENDOR:-/usr/lib/pam.d}
LOGIN_STACKS='plasmalogin sddm login gdm-password lightdm'

usage() { echo "usage: $0 enable|disable <service>... | wallet-enable | wallet-disable | status" >&2; exit 2; }
need_root() { [ -n "${FACEGATE_PAM_ETC:-}" ] || [ "$(id -u)" -eq 0 ] || { echo "run as root" >&2; exit 1; }; }
# Service names are plain file names in /etc/pam.d (no paths, no hidden files).
valid() {
    case "$1" in
        ''|.*|*[!A-Za-z0-9._-]*) echo "invalid PAM service name: '$1'" >&2; exit 2 ;;
    esac
}
exists() { [ -e "$ETC/$1" ] || [ -e "$VENDOR/$1" ]; }
# Our lines: face lines carry the bare mark, the others "(password report)" or "(wallet)".
uses_face() { grep -F "$MARK" "$1" 2>/dev/null | grep -vqF "$MARK ("; }
has_report() { grep -qF "$MARK (password report)" "$1" 2>/dev/null; }
has_wallet() { grep -qF "$MARK (wallet)" "$1" 2>/dev/null; }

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

# Insert line $2 before the first line of file $1 matching regex $3 (default: the first auth rule).
insert() {
    tmp=$(mktemp)
    awk -v line="$2" -v re="${3:-^[[:space:]]*-?auth[[:space:]]}" \
        '!done && $0 ~ re { print line; done=1 } { print } END { if (!done) print line }' "$1" > "$tmp"
    chmod 644 "$tmp"; mv "$tmp" "$1"
}

# Remove our lines of one kind (face | report | wallet) from file $1; drop the
# file if we created it and nothing of ours is left.
strip() {
    tmp=$(mktemp)
    awk -v mark="$MARK" -v kind="$2" '
        { ours = index($0, mark) > 0
          k = index($0, mark " (password report)") ? "report" : index($0, mark " (wallet)") ? "wallet" : "face" }
        !(ours && k == kind)' "$1" > "$tmp"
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
    if has_report "$etc"; then strip "$etc" report; prepare "$svc"; fi
    insert "$etc" "$LINE"
    echo "$svc: enabled ($etc)"
}

disable_face() {
    svc=$1; etc=$ETC/$svc
    [ -e "$etc" ] && uses_face "$etc" || { echo "$svc: not enabled"; return; }
    strip "$etc" face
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
            strip "$etc" report
        fi
    done
}

wallet_enable() {
    done_any=0
    for svc in $LOGIN_STACKS; do
        exists "$svc" || continue
        f=$ETC/$svc; [ -e "$f" ] || f=$VENDOR/$svc
        grep -Eq '^[[:space:]]*-?session[[:space:]].*pam_kwallet5' "$f" || continue
        prepare "$svc"
        if ! has_wallet "$ETC/$svc"; then
            insert "$ETC/$svc" "$WALLET" '^[[:space:]]*-?session[[:space:]].*pam_kwallet5'
        fi
        echo "$svc: wallet opens with its Facegate key"; done_any=1
    done
    [ "$done_any" -eq 1 ] || { echo "no login service uses pam_kwallet5" >&2; exit 1; }
}

wallet_disable() {
    for f in "$ETC"/*; do
        if has_wallet "$f"; then strip "$f" wallet; echo "$(basename "$f"): wallet line removed"; fi
    done
}

status() {
    found=0
    for f in $ETC/*; do
        if uses_face "$f"; then echo "enabled: $(basename "$f")"; found=1; fi
    done
    for f in $ETC/*; do
        if has_report "$f"; then echo "password report: $(basename "$f")"; fi
        if has_wallet "$f"; then echo "wallet key: $(basename "$f")"; fi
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
    wallet-enable) [ $# -eq 0 ] || usage; need_root; wallet_enable ;;
    wallet-disable) [ $# -eq 0 ] || usage; need_root; wallet_disable ;;
    status) status ;;
    *) usage ;;
esac

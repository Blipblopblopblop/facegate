#!/bin/sh
# Create the key that encrypts Facegate's face templates at rest.
#
# The key is 32 random bytes stored as a systemd credential, encrypted with
# the TPM2 chip when there is one (and the host key), so the templates on a
# copied disk cannot be read on another machine. systemd decrypts it when
# facegated starts (ImportCredential= in facegated.service); the daemon then
# encrypts existing template files on its own.
#
# Losing the key (TPM cleared, new machine) only means enrolling again.
set -eu
CRED=/etc/credstore.encrypted/facegate.template-key

[ "$(id -u)" -eq 0 ] || { echo "run as root" >&2; exit 1; }
if [ -e "$CRED" ]; then
    echo "template key already exists: $CRED"
    exit 0
fi
install -d -m 0700 /etc/credstore.encrypted
umask 077
head -c 32 /dev/urandom |
    systemd-creds encrypt --name=facegate.template-key --with-key=auto - "$CRED"
echo "created $CRED ($(systemd-analyze has-tpm2 -q && echo 'sealed to the TPM' || echo 'no TPM: host key only'))"
systemctl try-restart facegated.service 2>/dev/null || true

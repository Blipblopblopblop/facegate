//! KWallet's key and wallet file, so Facegate can hand KWallet its key at
//! login and change a wallet's password without KWallet's dialog.
//!
//! A PAM-unlocked wallet (`~/.local/share/kwalletd/kdewallet.kwl`) is
//! encrypted with Blowfish-CBC (zero IV) under a 56-byte key, which is
//! PBKDF2-HMAC-SHA512 of the password, 50 000 rounds, salted with
//! `kdewallet.salt`. `pam_kwallet5` derives the same key at login. The file
//! (kwallet `Backend::sync`, `BlowfishPersistHandler`):
//!
//! ```text
//! "KWALLET\n\r\0\r\n" | 00 01 03 02 (version 0.1, Blowfish-CBC, PBKDF2-SHA512)
//! | u32 n, n × (md5 folder, u32 m, m × md5 key)           (plain lookup hashes)
//! | Blowfish-CBC( 8 random bytes | u32 len | data | padding | kwsha1(data) )
//! ```
//!
//! Changing the password re-encrypts the last part only; nothing else in the
//! file depends on the key.
//!
//! kwallet's own Blowfish and SHA-1 are compiled with a forced "big endian"
//! define. For Blowfish that gives the standard cipher; for SHA-1 on
//! little-endian machines (x86, ARM) it reads every 32-bit word of the input
//! and writes every word of the digest byte-reversed ([`kw_sha1`]).

mod tables;

use std::path::{Path, PathBuf};

/// `KWALLET_PAM_KEYSIZE`, `KWALLET_PAM_SALTSIZE`, `KWALLET_PAM_ITERATIONS`.
pub const KEY_LEN: usize = 56;
pub const SALT_LEN: usize = 56;
pub const ROUNDS: u32 = 50_000;

/// The wallet that PAM opens.
pub const WALLET: &str = "kdewallet";

const MAGIC: &[u8; 12] = b"KWALLET\n\r\0\r\n";
/// Version 0.1, Blowfish-CBC, PBKDF2-SHA512: the only kind we re-encrypt.
const VERSION: [u8; 4] = [0, 1, 3, 2];
const BLOCK: usize = 8;
const SHA1_LEN: usize = 20;

/// A wallet key.
pub type Key = [u8; KEY_LEN];

/// The key KWallet (and pam_kwallet5) derive from `password`.
pub fn derive(password: &[u8], salt: &[u8]) -> Key {
    let mut key = [0u8; KEY_LEN];
    pbkdf2::pbkdf2_hmac::<sha2::Sha512>(password, salt, ROUNDS, &mut key);
    key
}

/// `~/.local/share/kwalletd` for a home directory.
pub fn dir(home: &Path) -> PathBuf {
    home.join(".local/share/kwalletd")
}

/// `~/.local/share/kwalletd/kdewallet.salt` for a home directory.
pub fn salt_path(home: &Path) -> PathBuf {
    dir(home).join(format!("{WALLET}.salt"))
}

/// `~/.local/share/kwalletd/kdewallet.kwl` for a home directory.
pub fn wallet_path(home: &Path) -> PathBuf {
    dir(home).join(format!("{WALLET}.kwl"))
}

/// The salt, if the user has a wallet that pam_kwallet5 already salted.
pub fn read_salt(home: &Path) -> Option<Vec<u8>> {
    std::fs::read(salt_path(home)).ok().filter(|s| s.len() == SALT_LEN)
}

/// Why a wallet file could not be re-encrypted.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum Error {
    #[error("not a KWallet file")]
    NotAWallet,
    #[error(
        "this wallet is not a password (Blowfish, PBKDF2) wallet; GPG and very old wallets are not supported"
    )]
    Unsupported,
    #[error("the wallet file is damaged")]
    Damaged,
    #[error("wrong wallet password")]
    WrongKey,
    #[error("KWallet would refuse this key (weak Blowfish key)")]
    WeakKey,
}

/// Blowfish (Schneier, 16 rounds), as kwallet's `BlowFish` class: big-endian
/// words, cyclic key schedule.
struct Blowfish {
    p: [u32; 18],
    s: [[u32; 256]; 4],
}

impl Blowfish {
    fn new(key: &[u8]) -> Self {
        let mut bf = Self { p: tables::P, s: tables::S };
        let mut at = 0;
        for p in &mut bf.p {
            let mut word = 0u32;
            for _ in 0..4 {
                word = (word << 8) | u32::from(key[at]);
                at = (at + 1) % key.len();
            }
            *p ^= word;
        }
        let mut lr = (0, 0);
        for i in (0..18).step_by(2) {
            lr = bf.encrypt(lr);
            (bf.p[i], bf.p[i + 1]) = lr;
        }
        for b in 0..4 {
            for i in (0..256).step_by(2) {
                lr = bf.encrypt(lr);
                (bf.s[b][i], bf.s[b][i + 1]) = lr;
            }
        }
        bf
    }

    /// kwallet's `BlowFish::init` refuses keys whose S-boxes repeat a value
    /// (about 1 in 30 000); such a wallet can then neither be read nor saved.
    fn is_weak(&self) -> bool {
        self.s.iter().any(|sbox| {
            let mut sorted = *sbox;
            sorted.sort_unstable();
            sorted.windows(2).any(|w| w[0] == w[1])
        })
    }

    fn f(&self, x: u32) -> u32 {
        let [a, b, c, d] = x.to_be_bytes().map(usize::from);
        (self.s[0][a].wrapping_add(self.s[1][b]) ^ self.s[2][c]).wrapping_add(self.s[3][d])
    }

    fn encrypt(&self, (mut l, mut r): (u32, u32)) -> (u32, u32) {
        for i in 0..16 {
            l ^= self.p[i];
            r ^= self.f(l);
            std::mem::swap(&mut l, &mut r);
        }
        std::mem::swap(&mut l, &mut r);
        (l ^ self.p[17], r ^ self.p[16])
    }

    fn decrypt(&self, (mut l, mut r): (u32, u32)) -> (u32, u32) {
        for i in (2..18).rev() {
            l ^= self.p[i];
            r ^= self.f(l);
            std::mem::swap(&mut l, &mut r);
        }
        std::mem::swap(&mut l, &mut r);
        (l ^ self.p[0], r ^ self.p[1])
    }
}

fn words(block: &[u8]) -> (u32, u32) {
    let w = |i: usize| u32::from_be_bytes([block[i], block[i + 1], block[i + 2], block[i + 3]]);
    (w(0), w(4))
}

fn put(block: &mut [u8], (l, r): (u32, u32)) {
    block[..4].copy_from_slice(&l.to_be_bytes());
    block[4..8].copy_from_slice(&r.to_be_bytes());
}

/// CBC with a zero IV over whole blocks.
fn cbc_encrypt(bf: &Blowfish, data: &mut [u8]) {
    let mut prev = [0u8; BLOCK];
    for block in data.as_chunks_mut::<BLOCK>().0 {
        for (b, p) in block.iter_mut().zip(prev) {
            *b ^= p;
        }
        let out = bf.encrypt(words(block));
        put(block, out);
        prev = *block;
    }
}

fn cbc_decrypt(bf: &Blowfish, data: &mut [u8]) {
    let mut prev = [0u8; BLOCK];
    for block in data.as_chunks_mut::<BLOCK>().0 {
        let cipher = *block;
        let out = bf.decrypt(words(block));
        put(block, out);
        for (b, p) in block.iter_mut().zip(prev) {
            *b ^= p;
        }
        prev = cipher;
    }
}

/// Offset where the encrypted part starts, after the header and the hashes.
fn body_offset(file: &[u8]) -> Result<usize, Error> {
    if file.len() < MAGIC.len() + 4 || &file[..MAGIC.len()] != MAGIC {
        return Err(Error::NotAWallet);
    }
    if file[MAGIC.len()..MAGIC.len() + 4] != VERSION {
        return Err(Error::Unsupported);
    }
    let mut at = MAGIC.len() + 4;
    let u32_at = |at: &mut usize| -> Result<usize, Error> {
        let bytes = file.get(*at..*at + 4).ok_or(Error::Damaged)?;
        *at += 4;
        Ok(u32::from_be_bytes(bytes.try_into().expect("4 bytes")) as usize)
    };
    let folders = u32_at(&mut at)?;
    if folders > 0xffff {
        return Err(Error::Damaged);
    }
    for _ in 0..folders {
        at += 16;
        let keys = u32_at(&mut at)?;
        at = keys.checked_mul(16).and_then(|n| n.checked_add(at)).ok_or(Error::Damaged)?;
    }
    if at > file.len() {
        return Err(Error::Damaged);
    }
    Ok(at)
}

/// Whether `body` (decrypted) is intact: length field in range and SHA-1 matching.
fn intact(body: &[u8]) -> bool {
    if body.len() < BLOCK + 4 + SHA1_LEN {
        return false;
    }
    let len = u32::from_be_bytes(body[BLOCK..BLOCK + 4].try_into().expect("4 bytes")) as usize;
    let Some(data) = body.get(BLOCK + 4..BLOCK + 4 + len) else { return false };
    if BLOCK + 4 + len + SHA1_LEN > body.len() {
        return false;
    }
    kw_sha1(data) == body[body.len() - SHA1_LEN..]
}

/// kwallet's SHA-1 (`sha1.cc`) as it runs on a little-endian machine: SHA-1
/// with each 32-bit word of the padded input, and of the digest, byte-reversed.
fn kw_sha1(data: &[u8]) -> [u8; SHA1_LEN] {
    let mut padded = data.to_vec();
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&(data.len() as u64 * 8).to_be_bytes());
    for word in padded.as_chunks_mut::<4>().0 {
        word.reverse();
    }
    let mut state = [0x6745_2301, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476, 0xc3d2_e1f0];
    for block in padded.as_chunks::<64>().0 {
        sha1::compress(&mut state, &[(*block).into()]);
    }
    let mut out = [0u8; SHA1_LEN];
    for (chunk, word) in out.as_chunks_mut::<4>().0.iter_mut().zip(state) {
        *chunk = word.to_le_bytes();
    }
    padded.fill(0);
    out
}

/// Whether KWallet can use `key`.
pub fn usable(key: &Key) -> bool {
    !Blowfish::new(key).is_weak()
}

/// Whether `key` opens the wallet file.
pub fn opens(file: &[u8], key: &Key) -> Result<bool, Error> {
    let at = body_offset(file)?;
    let mut body = file[at..].to_vec();
    if !body.len().is_multiple_of(BLOCK) {
        return Err(Error::Damaged);
    }
    cbc_decrypt(&Blowfish::new(key), &mut body);
    let ok = intact(&body);
    body.fill(0);
    Ok(ok)
}

/// The wallet file re-encrypted from `old` to `new`, checked to open with `new`.
pub fn rekey(file: &[u8], old: &Key, new: &Key) -> Result<Vec<u8>, Error> {
    let at = body_offset(file)?;
    let new_bf = Blowfish::new(new);
    if new_bf.is_weak() {
        return Err(Error::WeakKey);
    }
    let mut body = file[at..].to_vec();
    if !body.len().is_multiple_of(BLOCK) {
        return Err(Error::Damaged);
    }
    cbc_decrypt(&Blowfish::new(old), &mut body);
    if !intact(&body) {
        body.fill(0);
        return Err(Error::WrongKey);
    }
    cbc_encrypt(&new_bf, &mut body);
    let mut out = file[..at].to_vec();
    out.extend_from_slice(&body);
    if !opens(&out, new)? {
        return Err(Error::Damaged);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Eric Young's Blowfish test vectors (key, plain, cipher).
    #[test]
    fn blowfish_known_answers() {
        for (key, plain, cipher) in [
            ("0000000000000000", "0000000000000000", "4ef997456198dd78"),
            ("ffffffffffffffff", "ffffffffffffffff", "51866fd5b85ecb8a"),
            ("3000000000000000", "1000000000000001", "7d856f9a613063f2"),
            ("0123456789abcdef", "1111111111111111", "61f9c3802281b096"),
            ("fedcba9876543210", "0123456789abcdef", "0aceab0fc6a0a28d"),
        ] {
            let bf = Blowfish::new(&hex(key));
            let mut block = hex(plain);
            let out = bf.encrypt(words(&block));
            put(&mut block, out);
            assert_eq!(block, hex(cipher), "key {key}");
            let out = bf.decrypt(words(&block));
            put(&mut block, out);
            assert_eq!(block, hex(plain));
        }
    }

    /// A wallet file laid out like kwallet's `BlowfishPersistHandler::write`.
    fn wallet(key: &Key, data: &[u8]) -> Vec<u8> {
        let mut file = MAGIC.to_vec();
        file.extend_from_slice(&VERSION);
        // One folder with two keys.
        file.extend_from_slice(&1u32.to_be_bytes());
        file.extend_from_slice(&[7; 16]);
        file.extend_from_slice(&2u32.to_be_bytes());
        file.extend_from_slice(&[8; 32]);
        let mut body = vec![9u8; BLOCK];
        body.extend_from_slice(&(data.len() as u32).to_be_bytes());
        body.extend_from_slice(data);
        let size = body.len() + SHA1_LEN;
        body.resize(size + (BLOCK - size % BLOCK), 3);
        let n = body.len();
        body[n - SHA1_LEN..].copy_from_slice(&kw_sha1(data));
        cbc_encrypt(&Blowfish::new(key), &mut body);
        file.extend_from_slice(&body);
        file
    }

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
    }

    /// An empty wallet written by ksecretd 6.32 (`pamOpen`) with the key of
    /// the password "loginpw", and its salt.
    const REAL_SALT: &str = "33f578dda9a7207be8427ed6cfe3863fd422ee2adb35272797cbb150925083879568851e76a6e627476a3f9d0a09e7c5118cea1606ee092e";
    const REAL_WALLET: &str = "4b57414c4c45540a0d000d0a0001030200000000290314ef470e739f61c66659636752ca685b7c05b7984db7cdc9a402cc800832ed42a6f6d483b31b";

    #[test]
    fn reads_and_rekeys_a_wallet_written_by_kwallet() {
        let (salt, file) = (hex(REAL_SALT), hex(REAL_WALLET));
        let key = derive(b"loginpw", &salt);
        assert_eq!(opens(&file, &key), Ok(true));
        assert_eq!(opens(&file, &derive(b"loginpW", &salt)), Ok(false));
        let new = derive(b"other", &salt);
        let moved = rekey(&file, &key, &new).unwrap();
        assert_eq!(rekey(&moved, &new, &key).unwrap(), file);
    }

    #[test]
    fn kwallet_sha1_quirk() {
        // The digest at the end of REAL_WALLET (empty data).
        assert_eq!(kw_sha1(b"").to_vec(), hex("1ef84498ecf608147d1332b9cfd7be33a318f5dc"));
        assert_eq!(kw_sha1(&[7; 100]).len(), SHA1_LEN);
    }

    #[test]
    fn rekey_moves_the_wallet_to_the_new_key() {
        let salt = [5u8; SALT_LEN];
        let (old, new) = (derive(b"login password", &salt), derive(b"facegate secret", &salt));
        let file = wallet(&old, b"folders and entries");
        assert_eq!(opens(&file, &old), Ok(true));
        assert_eq!(opens(&file, &new), Ok(false));

        let moved = rekey(&file, &old, &new).unwrap();
        assert_eq!(moved.len(), file.len());
        assert_eq!(moved[..60], file[..60], "header and hashes stay");
        assert_eq!(opens(&moved, &new), Ok(true));
        assert_eq!(opens(&moved, &old), Ok(false));
        assert_eq!(rekey(&moved, &new, &old).unwrap(), file, "and back");

        assert_eq!(rekey(&file, &new, &old), Err(Error::WrongKey));
        assert_eq!(rekey(b"nope", &old, &new), Err(Error::NotAWallet));
        let mut gpg = file.clone();
        gpg[14] = 2;
        assert_eq!(rekey(&gpg, &old, &new), Err(Error::Unsupported));
        assert_eq!(rekey(&file[..file.len() - 3], &old, &new), Err(Error::Damaged));
    }

    #[test]
    fn derived_keys_are_usable() {
        assert!(usable(&derive(b"secret", &[1; SALT_LEN])));
        assert!(Blowfish { p: tables::P, s: [[1; 256]; 4] }.is_weak());
    }

    #[test]
    fn key_derivation_is_pbkdf2_sha512() {
        // Known answer for PBKDF2-HMAC-SHA512 ("password", "salt", 1 round).
        let mut one = [0u8; 64];
        pbkdf2::pbkdf2_hmac::<sha2::Sha512>(b"password", b"salt", 1, &mut one);
        assert_eq!(one[..8], [0x86, 0x7f, 0x70, 0xcf, 0x1a, 0xde, 0x02, 0xcf]);
        assert_ne!(derive(b"secret", &[1; SALT_LEN]), derive(b"secret", &[2; SALT_LEN]));
        assert_eq!(
            salt_path(Path::new("/home/x")),
            Path::new("/home/x/.local/share/kwalletd/kdewallet.salt")
        );
    }
}

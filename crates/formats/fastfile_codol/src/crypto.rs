//! The zone key (RSA, PKCS#1 DER), OAEP-SHA256 unwrap and AES-192-CTR.

use aes::Aes192;
use aes::cipher::{BlockEncrypt, KeyInit, generic_array::GenericArray};
use num_bigint::BigUint;
use sha2::{Digest, Sha256};

use crate::ZoneFileError;

pub(crate) type Aes192Key = [u8; 24];

/// The RSA private key that wraps each zone's AES key.
#[derive(Clone)]
pub struct ZoneKey {
    n: BigUint,
    p: BigUint,
    q: BigUint,
    dp: BigUint,
    dq: BigUint,
    qinv: BigUint,
    len: usize,
    /// Where the key's DER was found in the exe (other key material sits near it).
    pub(crate) found_at: usize,
}

impl core::fmt::Debug for ZoneKey {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "ZoneKey({} bits)", self.len * 8)
    }
}

/// `SEQUENCE (len 0x4A3) { INTEGER 0, INTEGER (257 bytes: a 2048-bit n) …`:
/// how a 2048-bit PKCS#1 private key in DER begins.
const DER_PREFIX: &[u8] = &[
    0x30, 0x82, 0x04, 0xA3, 0x02, 0x01, 0x00, 0x02, 0x82, 0x01, 0x01, 0x00,
];
const DER_LEN: usize = 4 + 0x4A3;

impl ZoneKey {
    /// Finds the zone key in the bytes of `codoMP_client_shipRetail.exe`
    /// (stock or offline-patched): the one 2048-bit PKCS#1 private key in it
    /// whose primes multiply to its modulus.
    pub fn find_in_exe(exe: &[u8]) -> Option<Self> {
        let mut from = 0;
        while let Some(at) = find(&exe[from..], DER_PREFIX) {
            let start = from + at;
            if let Some(der) = exe.get(start..start + DER_LEN)
                && let Some(mut key) = Self::from_pkcs1_der(der)
            {
                key.found_at = start;
                return Some(key);
            }
            from = start + 1;
        }
        None
    }

    /// Parses an RSA private key in PKCS#1 DER and checks `p * q == n`.
    pub fn from_pkcs1_der(der: &[u8]) -> Option<Self> {
        let mut outer = Der(der);
        let mut seq = Der(outer.take(0x30)?);
        let version = seq.take(0x02)?;
        if version != [0] {
            return None;
        }
        let n = seq.uint()?;
        let _e = seq.uint()?;
        let _d = seq.uint()?;
        let p = seq.uint()?;
        let q = seq.uint()?;
        let dp = seq.uint()?;
        let dq = seq.uint()?;
        let qinv = seq.uint()?;
        if &p * &q != n {
            return None;
        }
        let len = n.bits().div_ceil(8) as usize;
        Some(Self {
            n,
            p,
            q,
            dp,
            dq,
            qinv,
            len,
            found_at: 0,
        })
    }

    /// Opens a zone's 256-byte RSA-OAEP(SHA-256) blob into its AES key and IV.
    /// RSA private operation with the CRT (about 4× a plain `c^d mod n`).
    fn private_op(&self, c: &BigUint) -> BigUint {
        let m1 = c.modpow(&self.dp, &self.p);
        let m2 = c.modpow(&self.dq, &self.q);
        let diff = if m1 >= m2 {
            m1 - &m2
        } else {
            &self.p - ((&m2 - m1) % &self.p)
        };
        let h = (&self.qinv * diff) % &self.p;
        m2 + h * &self.q
    }

    pub(crate) fn unwrap(&self, blob: &[u8]) -> Result<(Aes192Key, [u8; 16]), ZoneFileError> {
        let message = self.oaep_decrypt(blob).ok_or(ZoneFileError::KeyUnwrap)?;
        if message.len() < 40 {
            return Err(ZoneFileError::KeyUnwrap);
        }
        Ok((
            message[..24].try_into().unwrap(),
            message[24..40].try_into().unwrap(),
        ))
    }

    pub(crate) fn oaep_decrypt(&self, blob: &[u8]) -> Option<Vec<u8>> {
        const H: usize = 32;
        let k = self.len;
        if blob.len() != k || k < 2 * H + 2 {
            return None;
        }
        let c = BigUint::from_bytes_be(blob);
        if c >= self.n {
            return None;
        }
        let m = self.private_op(&c).to_bytes_be();
        let mut em = vec![0u8; k - m.len()];
        em.extend_from_slice(&m);
        if em[0] != 0 {
            return None;
        }
        let (masked_seed, masked_db) = em[1..].split_at(H);
        let mut seed = masked_seed.to_vec();
        xor_mgf1(&mut seed, masked_db);
        let mut db = masked_db.to_vec();
        xor_mgf1(&mut db, &seed);
        let label_hash = Sha256::digest([]);
        if db[..H] != label_hash[..] {
            return None;
        }
        let rest = &db[H..];
        let one = rest.iter().position(|&b| b != 0)?;
        (rest[one] == 1).then(|| rest[one + 1..].to_vec())
    }
}

/// `out ^= MGF1-SHA256(seed, out.len())`.
fn xor_mgf1(out: &mut [u8], seed: &[u8]) {
    for (counter, chunk) in out.chunks_mut(32).enumerate() {
        let mask = Sha256::new()
            .chain_update(seed)
            .chain_update((counter as u32).to_be_bytes())
            .finalize();
        for (b, m) in chunk.iter_mut().zip(mask) {
            *b ^= m;
        }
    }
}

/// AES-192-CTR as the game runs it: the first keystream block is E(IV) and
/// the 128-bit counter is incremented as a little-endian integer.
pub(crate) fn ctr_in_place(key: &Aes192Key, iv: [u8; 16], data: &mut [u8]) {
    let cipher = Aes192::new(GenericArray::from_slice(key));
    let mut counter = u128::from_le_bytes(iv);
    for chunk in data.chunks_mut(16) {
        let mut block = GenericArray::from(counter.to_le_bytes());
        cipher.encrypt_block(&mut block);
        for (b, k) in chunk.iter_mut().zip(block) {
            *b ^= k;
        }
        counter = counter.wrapping_add(1);
    }
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// A minimal DER reader: enough for the integers of a PKCS#1 key.
struct Der<'a>(&'a [u8]);

impl<'a> Der<'a> {
    fn take(&mut self, tag: u8) -> Option<&'a [u8]> {
        let (&t, rest) = self.0.split_first()?;
        if t != tag {
            return None;
        }
        let (&first, mut rest) = rest.split_first()?;
        let len = if first < 0x80 {
            first as usize
        } else {
            let n = (first & 0x7F) as usize;
            if n == 0 || n > 4 || rest.len() < n {
                return None;
            }
            let len = rest[..n].iter().fold(0usize, |a, &b| (a << 8) | b as usize);
            rest = &rest[n..];
            len
        };
        let body = rest.get(..len)?;
        self.0 = &rest[len..];
        Some(body)
    }

    fn uint(&mut self) -> Option<BigUint> {
        self.take(0x02).map(BigUint::from_bytes_be)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ctr_counter_is_little_endian() {
        let key = [7u8; 24];
        let mut iv = [0u8; 16];
        iv[0] = 0xFF;
        let mut a = [0u8; 32];
        ctr_in_place(&key, iv, &mut a);
        // The second keystream block is E(IV + 1): the carry goes into byte 1.
        let mut next = [0u8; 16];
        next[1] = 1;
        let mut b = [0u8; 16];
        ctr_in_place(&key, next, &mut b);
        assert_eq!(a[16..], b);
    }

    #[test]
    fn der_reader_rejects_garbage() {
        assert!(ZoneKey::from_pkcs1_der(&[0x30, 0x03, 0x02, 0x01, 0x01]).is_none());
        assert!(ZoneKey::find_in_exe(b"no key here").is_none());
    }
}

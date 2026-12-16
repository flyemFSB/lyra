use std::fmt;
use std::sync::OnceLock;

use aes::cipher::block_padding::{Pkcs7, RawPadding};
use aes::cipher::{BlockDecryptMut, BlockEncryptMut, KeyIvInit, block_padding::NoPadding};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use md5::{Digest as _, Md5};
use rsa::BigUint;
use rsa::RsaPublicKey;
use rsa::pkcs8::DecodePublicKey as _;
use rsa::traits::PublicKeyParts as _;
use zeroize::Zeroize as _;

use crate::consts::{CHARSET_UPPER, FP_IV, FP_RSA_PUBLIC, KRC_KEY, RSA_PUBLIC};
use crate::error::{CryptoError, Error, Result};
use crate::rng::JsRng;

#[must_use]
pub fn md5_hex(data: &[u8]) -> String {
    hex::encode(Md5::digest(data))
}

pub(crate) fn md5_hex_parts(parts: &[&[u8]]) -> String {
    let mut hasher = Md5::new();
    for part in parts {
        hasher.update(part);
    }
    hex::encode(hasher.finalize())
}

fn md5_hex_bytes(data: &[u8]) -> [u8; 32] {
    let digest = Md5::digest(data);
    let mut out = [0_u8; 32];
    let _ = hex::encode_to_slice(&digest[..], &mut out);
    out
}

fn secret_key_iv(secret: &str) -> ([u8; 16], [u8; 16]) {
    let hex = md5_hex_bytes(secret.as_bytes());
    let mut key = [0_u8; 16];
    let mut iv = [0_u8; 16];
    key.copy_from_slice(&hex[..16]);
    iv.copy_from_slice(&hex[16..]);
    (key, iv)
}

fn derived_key_iv(temp_key: &str) -> ([u8; 32], [u8; 16]) {
    let hex = md5_hex_bytes(temp_key.as_bytes());
    let mut iv = [0_u8; 16];
    iv.copy_from_slice(&hex[16..]);
    (hex, iv)
}

#[must_use]
pub fn sha256_hex(data: &[u8]) -> String {
    use sha2::Digest as _;
    hex::encode(sha2::Sha256::digest(data))
}

#[must_use]
pub fn base64_encode(data: &[u8]) -> String {
    B64.encode(data)
}

pub fn base64_decode(s: &str) -> Result<Vec<u8>> {
    Ok(B64.decode(s)?)
}

fn length_err(_: aes::cipher::InvalidLength) -> Error {
    Error::Crypto(CryptoError::Length("invalid AES key or iv length".to_owned()))
}

fn cbc_encrypt(key: &[u8], iv: &[u8], plain: &[u8]) -> Result<Vec<u8>> {
    let mut buf = vec![0_u8; plain.len() + 16];
    buf[..plain.len()].copy_from_slice(plain);
    let ct_len = match key.len() {
        16 => cbc::Encryptor::<aes::Aes128>::new_from_slices(key, iv)
            .map_err(length_err)?
            .encrypt_padded_mut::<Pkcs7>(&mut buf, plain.len())
            .map_err(|_| Error::Crypto(CryptoError::PadBuffer))?
            .len(),
        32 => cbc::Encryptor::<aes::Aes256>::new_from_slices(key, iv)
            .map_err(length_err)?
            .encrypt_padded_mut::<Pkcs7>(&mut buf, plain.len())
            .map_err(|_| Error::Crypto(CryptoError::PadBuffer))?
            .len(),
        n => {
            return Err(Error::Crypto(CryptoError::Length(format!(
                "unsupported AES key length {n}"
            ))));
        }
    };
    buf.truncate(ct_len);
    Ok(buf)
}

fn cbc_decrypt(key: &[u8], iv: &[u8], data: &[u8]) -> Result<Vec<u8>> {
    if data.is_empty() {
        return Ok(Vec::new());
    }
    let mut buf = data.to_vec();
    let n = match key.len() {
        16 => cbc::Decryptor::<aes::Aes128>::new_from_slices(key, iv)
            .map_err(length_err)?
            .decrypt_padded_mut::<NoPadding>(&mut buf)
            .map_err(|_| Error::Crypto(CryptoError::BlockSize))?
            .len(),
        32 => cbc::Decryptor::<aes::Aes256>::new_from_slices(key, iv)
            .map_err(length_err)?
            .decrypt_padded_mut::<NoPadding>(&mut buf)
            .map_err(|_| Error::Crypto(CryptoError::BlockSize))?
            .len(),
        n => {
            return Err(Error::Crypto(CryptoError::Length(format!(
                "unsupported AES key length {n}"
            ))));
        }
    };
    buf.truncate(n);
    unpad_pkcs7(buf)
}

fn unpad_pkcs7(mut data: Vec<u8>) -> Result<Vec<u8>> {
    let Some(&last) = data.last() else {
        return Ok(data);
    };
    let n = usize::from(last);
    if !(1..=16).contains(&n) || n > data.len() || !data.len().is_multiple_of(16) {
        return Err(Error::Crypto(CryptoError::Padding));
    }
    let block_start = data.len() - 16;
    let plain = Pkcs7::raw_unpad(&data[block_start..]).map_err(|_| Error::Crypto(CryptoError::Padding))?;
    let len = block_start + plain.len();
    data.truncate(len);
    Ok(data)
}

pub fn random_string_with(rng: &mut impl JsRng, len: usize) -> String {
    let alphabet = CHARSET_UPPER;
    let max = (alphabet.len() - 1) as f64;
    (0..len)
        .map(|_| {
            let idx = (max * rng.next_f64()).ceil() as usize;
            char::from(alphabet[idx.min(alphabet.len() - 1)])
        })
        .collect()
}

#[must_use]
pub fn random_string(len: usize) -> String {
    random_string_with(&mut crate::rng::OsRng, len)
}

#[derive(Clone, PartialEq, Eq)]
pub struct AesBox {
    pub hex: String,
    pub key: String,
}

impl fmt::Debug for AesBox {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AesBox")
            .field("hex", &self.hex)
            .field("key", &"<redacted>")
            .finish()
    }
}

impl Drop for AesBox {
    fn drop(&mut self) {
        self.key.zeroize();
    }
}

pub fn aes_encrypt_derived(plaintext: &str) -> Result<AesBox> {
    let mut temp_key = random_string(16);
    temp_key.make_ascii_lowercase();
    aes_encrypt_derived_with(plaintext, &temp_key)
}

pub fn aes_encrypt_derived_with(plaintext: &str, temp_key: &str) -> Result<AesBox> {
    let (key, iv) = derived_key_iv(temp_key);
    let ct = cbc_encrypt(&key, &iv, plaintext.as_bytes())?;
    Ok(AesBox {
        hex: hex::encode(ct),
        key: temp_key.to_owned(),
    })
}

pub fn aes_encrypt_with_key_iv(plaintext: &str, key: &str, iv: &str) -> Result<String> {
    Ok(hex::encode(cbc_encrypt(
        key.as_bytes(),
        iv.as_bytes(),
        plaintext.as_bytes(),
    )?))
}

pub fn aes_decrypt_derived(data_hex: &str, temp_key: &str) -> Result<Vec<u8>> {
    let (key, iv) = derived_key_iv(temp_key);
    cbc_decrypt(&key, &iv, &hex::decode(data_hex)?)
}

#[derive(Clone, PartialEq, Eq)]
pub struct SecretBox {
    pub key: String,
    pub base64: String,
}

impl fmt::Debug for SecretBox {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SecretBox")
            .field("key", &"<redacted>")
            .field("base64", &self.base64)
            .finish()
    }
}

impl Drop for SecretBox {
    fn drop(&mut self) {
        self.key.zeroize();
    }
}

pub fn secret_encrypt(plaintext: &str) -> Result<SecretBox> {
    let mut key = random_string(6);
    key.make_ascii_lowercase();
    secret_encrypt_with(plaintext, &key)
}

pub fn secret_encrypt_with(plaintext: &str, secret: &str) -> Result<SecretBox> {
    let (key, iv) = secret_key_iv(secret);
    let ct = cbc_encrypt(&key, &iv, plaintext.as_bytes())?;
    Ok(SecretBox {
        key: secret.to_owned(),
        base64: base64_encode(&ct),
    })
}

pub fn secret_decrypt_base64(cipher_b64: &str, secret: &str) -> Result<Vec<u8>> {
    let (key, iv) = secret_key_iv(secret);
    cbc_decrypt(&key, &iv, &base64_decode(cipher_b64)?)
}

pub fn secret_decrypt_bytes(cipher: &[u8], secret: &str) -> Result<Vec<u8>> {
    let (key, iv) = secret_key_iv(secret);
    cbc_decrypt(&key, &iv, cipher)
}

static RSA_KEY_CACHE: OnceLock<RsaPublicKey> = OnceLock::new();
static FP_RSA_KEY_CACHE: OnceLock<RsaPublicKey> = OnceLock::new();

fn cached_key(cache: &'static OnceLock<RsaPublicKey>, pem: &'static str) -> Result<&'static RsaPublicKey> {
    if let Some(key) = cache.get() {
        return Ok(key);
    }
    let key = RsaPublicKey::from_public_key_pem(pem).map_err(CryptoError::Pem)?;
    let _ = cache.set(key);
    match cache.get() {
        Some(key) => Ok(key),
        None => Err(Error::Crypto(CryptoError::Other(
            "rsa public key cache is unavailable".to_owned(),
        ))),
    }
}

fn with_public_key<T>(pem: &str, f: impl FnOnce(&RsaPublicKey) -> Result<T>) -> Result<T> {
    if pem == RSA_PUBLIC {
        return f(cached_key(&RSA_KEY_CACHE, RSA_PUBLIC)?);
    }
    if pem == FP_RSA_PUBLIC {
        return f(cached_key(&FP_RSA_KEY_CACHE, FP_RSA_PUBLIC)?);
    }
    let key = RsaPublicKey::from_public_key_pem(pem).map_err(CryptoError::Pem)?;
    f(&key)
}

pub fn rsa_raw_encrypt_hex(data: &[u8], pem: &str) -> Result<String> {
    with_public_key(pem, |key| {
        let key_bytes = key.size();
        if data.len() > key_bytes {
            return Err(Error::PayloadTooLong {
                len: data.len(),
                key_bytes,
            });
        }
        let mut padded = vec![0_u8; key_bytes];
        padded[..data.len()].copy_from_slice(data);
        let c = BigUint::from_bytes_be(&padded).modpow(key.e(), key.n());
        let mut out = vec![0_u8; key_bytes];
        let raw = c.to_bytes_be();
        out[key_bytes - raw.len()..].copy_from_slice(&raw);
        Ok(hex::encode(out))
    })
}

pub fn rsa_pkcs1_encrypt_hex(data: &[u8], pem: &str) -> Result<String> {
    with_public_key(pem, |key| {
        let mut rng = rand::thread_rng();
        let ct = key
            .encrypt(&mut rng, rsa::Pkcs1v15Encrypt, data)
            .map_err(CryptoError::Rsa)?;
        Ok(hex::encode_upper(ct))
    })
}

pub fn rsa_oaep_sha256_base64(data: &[u8], pem: &str) -> Result<String> {
    with_public_key(pem, |key| {
        let mut rng = rand::thread_rng();
        let ct = key
            .encrypt(&mut rng, rsa::Oaep::new::<sha2::Sha256>(), data)
            .map_err(CryptoError::Rsa)?;
        Ok(base64_encode(&ct))
    })
}

pub fn fingerprint_edt(plaintext: &str, key16: &str) -> Result<String> {
    if key16.len() != 16 {
        return Err(Error::Invalid(format!(
            "fingerprint_edt 需要 16 字节密钥，收到 {} 字节",
            key16.len()
        )));
    }
    if !key16.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Error::Invalid(
            "fingerprint_edt 密钥必须是 16 位 ASCII 十六进制".to_owned(),
        ));
    }
    Ok(base64_encode(&cbc_encrypt(
        key16.as_bytes(),
        FP_IV,
        plaintext.as_bytes(),
    )?))
}

pub fn krc_decode(data: &[u8]) -> Result<String> {
    const MAX_KRC_BYTES: u64 = 8 * 1024 * 1024;
    use std::io::Read as _;

    if data.len() < 4 {
        return Err(Error::Crypto(CryptoError::Other(
            "krc payload shorter than 4 bytes".to_owned(),
        )));
    }
    let mut buf = data[4..].to_vec();
    for (i, byte) in buf.iter_mut().enumerate() {
        *byte ^= KRC_KEY[i % KRC_KEY.len()];
    }
    let mut out = Vec::new();
    flate2::read::ZlibDecoder::new(&buf[..])
        .take(MAX_KRC_BYTES)
        .read_to_end(&mut out)
        .map_err(Error::Inflate)?;
    if out.len() as u64 >= MAX_KRC_BYTES {
        return Err(Error::Inflate(std::io::Error::other(format!(
            "krc 解压结果超过 {MAX_KRC_BYTES} 字节上限"
        ))));
    }
    match String::from_utf8(out) {
        Ok(text) => Ok(text),
        Err(error) => {
            let bytes = error.into_bytes();
            Ok(String::from_utf8_lossy(&bytes).into_owned())
        }
    }
}

pub fn krc_decode_base64(b64: &str) -> Result<String> {
    krc_decode(&base64_decode(b64)?)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    #[test]
    fn md5_matches_known_vector() {
        assert_eq!(md5_hex(b""), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(md5_hex(b"abc"), "900150983cd24fb0d6963f7d28e17f72");
    }

    #[test]
    fn aes_derived_key_is_256_bit() {
        let boxed = aes_encrypt_derived_with("hello", "abcdefghijklmnop").unwrap();
        let key = &md5_hex(b"abcdefghijklmnop")[0..32];
        assert_eq!(key.len(), 32);
        let back = cbc_decrypt(
            key.as_bytes(),
            &key.as_bytes()[16..32],
            &hex::decode(&boxed.hex).unwrap(),
        )
        .unwrap();
        assert_eq!(back, b"hello");
    }

    #[test]
    fn aes_with_explicit_key_iv_round_trips() {
        const KEY: &str = "5e4ef500e9597fe004bd09a46d8add98";
        const IV: &str = "04bd09a46d8add98";
        let ct = aes_encrypt_with_key_iv("|1750000000000", KEY, IV).unwrap();
        let pt = cbc_decrypt(KEY.as_bytes(), IV.as_bytes(), &hex::decode(&ct).unwrap()).unwrap();
        assert_eq!(pt, b"|1750000000000");
    }

    #[test]
    fn secret_box_round_trips() {
        let boxed = secret_encrypt_with(r#"{"aes":"x","uid":1}"#, "123456").unwrap();
        let pt = secret_decrypt_base64(&boxed.base64, "123456").unwrap();
        assert_eq!(pt, br#"{"aes":"x","uid":1}"#);
    }

    #[test]
    fn secret_material_is_redacted_in_debug_output() {
        let boxed = secret_encrypt_with("x", "123456").unwrap();
        let text = format!("{boxed:?}");
        assert!(!text.contains("123456"), "{text}");
        assert!(text.contains("<redacted>"), "{text}");

        let aes = aes_encrypt_derived_with("x", "abcdefghijklmnop").unwrap();
        let text = format!("{aes:?}");
        assert!(!text.contains("abcdefghijklmnop"), "{text}");
    }

    #[test]
    fn rsa_raw_output_is_modulus_sized() {
        let hex = rsa_raw_encrypt_hex(b"{}", crate::consts::RSA_PUBLIC).unwrap();
        assert_eq!(hex.len(), 128 * 2, "1024-bit key → 128 bytes → 256 hex chars");
    }

    #[test]
    fn rsa_raw_rejects_oversized_payload() {
        let err = rsa_raw_encrypt_hex(&[0_u8; 200], crate::consts::RSA_PUBLIC).unwrap_err();
        assert!(matches!(err, Error::PayloadTooLong { .. }));
    }

    #[test]
    fn rsa_pkcs1_output_is_uppercase_hex() {
        let hex = rsa_pkcs1_encrypt_hex(b"{}", crate::consts::RSA_PUBLIC).unwrap();
        assert_eq!(hex.len(), 256);
        assert!(
            hex.bytes().all(|b| b.is_ascii_digit() || b.is_ascii_uppercase()),
            "p 字段必须是大写十六进制：{hex}"
        );
    }

    #[test]
    fn krc_decode_skips_header_and_inflates() {
        let plain = "<krc>hello</krc>";
        let mut deflated = Vec::new();
        {
            use std::io::Write as _;
            let mut enc = flate2::write::ZlibEncoder::new(&mut deflated, flate2::Compression::default());
            enc.write_all(plain.as_bytes()).unwrap();
            enc.finish().unwrap();
        }
        for (i, byte) in deflated.iter_mut().enumerate() {
            *byte ^= KRC_KEY[i % KRC_KEY.len()];
        }
        let mut blob = vec![0x6b, 0x72, 0x63, 0x31];
        blob.extend_from_slice(&deflated);
        assert_eq!(krc_decode(&blob).unwrap(), plain);
    }

    #[test]
    fn krc_decode_rejects_a_decompression_bomb() {
        let mut deflated = Vec::new();
        {
            use std::io::Write as _;
            let mut enc = flate2::write::ZlibEncoder::new(&mut deflated, flate2::Compression::fast());
            enc.write_all(&vec![b'x'; 9 * 1024 * 1024]).unwrap();
            enc.finish().unwrap();
        }
        let mut blob = vec![0x6b, 0x72, 0x63, 0x31];
        blob.extend_from_slice(&deflated);
        assert!(krc_decode(&blob).is_err());
    }

    #[test]
    fn pkcs7_padding_must_be_well_formed() {
        assert!(unpad_pkcs7(b"0123456789abcde\x05".to_vec()).is_err());
        assert_eq!(
            unpad_pkcs7(b"0123456789a\x05\x05\x05\x05\x05".to_vec()).unwrap(),
            b"0123456789a"
        );
        assert!(unpad_pkcs7(b"{\"status\":1}\x00\x00\x00".to_vec()).is_err());
        assert!(unpad_pkcs7(b"0123456789abcde\x11".to_vec()).is_err());
    }

    #[test]
    fn fingerprint_edt_requires_a_16_byte_key() {
        assert!(fingerprint_edt("x", "0123456789abcdef").is_ok());
        assert!(
            fingerprint_edt("x", &"a".repeat(32)).is_err(),
            "32 字节不得静默升级成 AES-256"
        );
        assert!(fingerprint_edt("x", "zzzzzzzzzzzzzzzz").is_err());
    }
}

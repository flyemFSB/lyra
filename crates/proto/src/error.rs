use thiserror::Error;

#[derive(Debug, Error)]
#[non_exhaustive]
pub enum Error {
    #[error("hex decode failed: {0}")]
    Hex(#[from] hex::FromHexError),
    #[error("base64 decode failed: {0}")]
    Base64(#[from] base64::DecodeError),
    #[error("crypto failed: {0}")]
    Crypto(#[from] CryptoError),
    #[error("plaintext of {len} bytes exceeds the {key_bytes}-byte RSA modulus")]
    PayloadTooLong { len: usize, key_bytes: usize },
    #[error("inflate failed: {0}")]
    Inflate(#[from] std::io::Error),
    #[error("invalid argument: {0}")]
    Invalid(String),
}

#[derive(Debug, Error)]
#[non_exhaustive]
pub enum CryptoError {
    #[error("rsa failed: {0}")]
    Rsa(#[from] rsa::Error),
    #[error("pem parse failed: {0}")]
    Pem(#[from] rsa::pkcs8::spki::Error),
    #[error("invalid key or iv length: {0}")]
    Length(String),
    #[error("invalid PKCS7 padding")]
    Padding,
    #[error("padding buffer too small")]
    PadBuffer,
    #[error("ciphertext length is not a multiple of the block size")]
    BlockSize,
    #[error("{0}")]
    Other(String),
}

pub type Result<T, E = Error> = core::result::Result<T, E>;

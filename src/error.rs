use thiserror::Error;

#[derive(Debug, Error)]
pub enum IcldError {
    #[error("{0}")]
    Msg(String),
    #[error("invalid address: {0}")]
    InvalidAddress(String),
    #[error("invalid public key")]
    InvalidPublicKey,
    #[error("invalid signature encoding")]
    InvalidSignature,
    #[error("signature verification failed")]
    BadSignature,
    #[error("address does not match public key")]
    AddressMismatch,
    #[error("insufficient funds")]
    InsufficientFunds,
    #[error("bad nonce: expected {expected}, got {got}")]
    BadNonce { expected: u64, got: u64 },
    #[error("fee {fee} is below minimum {min}")]
    FeeTooLow { fee: u128, min: u128 },
    #[error("invalid proof of work")]
    InvalidPow,
    #[error("invalid block: {0}")]
    InvalidBlock(String),
    #[error("unknown parent block")]
    UnknownParent,
    #[error("codec error: {0}")]
    Codec(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

impl IcldError {
    pub fn msg(s: impl Into<String>) -> Self {
        Self::Msg(s.into())
    }
}

pub type Result<T> = std::result::Result<T, IcldError>;

//! ML-DSA-65 account keys, addresses, and hashing helpers.
//!
//! User-facing authentication uses NIST ML-DSA-65 (FIPS 204) only.
//! Addresses are `icld1` + hex(SHA3-256(domain || public_key)) + checksum.

use ml_dsa::{
    EncodedSignature, EncodedVerifyingKey, Keypair, MlDsa65, Seed, Signature, Signer, SigningKey,
    Verifier, VerifyingKey,
};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, ZeroizeOnDrop};

use crate::error::{IcldError, Result};
use crate::hash::{sha3_256, Hash256};
use crate::params::{ML_DSA_65_PK_LEN, ML_DSA_65_SIG_LEN};

const ADDR_DOMAIN: &[u8] = b"ICLD-ADDR-v1";
const ADDR_PREFIX: &str = "icld1";

#[derive(Clone, Zeroize, ZeroizeOnDrop)]
pub struct WalletKeys {
    seed: [u8; 32],
}

impl WalletKeys {
    pub fn generate() -> Self {
        let mut seed = [0u8; 32];
        rand::thread_rng().fill_bytes(&mut seed);
        Self { seed }
    }

    pub fn from_seed(seed: [u8; 32]) -> Self {
        Self { seed }
    }

    pub fn from_seed_hex(hex_seed: &str) -> Result<Self> {
        let bytes = hex::decode(hex_seed).map_err(|_| IcldError::msg("invalid seed hex"))?;
        let seed: [u8; 32] = bytes
            .try_into()
            .map_err(|_| IcldError::msg("seed must be 32 bytes"))?;
        Ok(Self { seed })
    }

    pub fn seed_hex(&self) -> String {
        hex::encode(self.seed)
    }

    fn signing_key(&self) -> SigningKey<MlDsa65> {
        let seed = Seed::try_from(self.seed.as_slice()).expect("32-byte seed");
        SigningKey::<MlDsa65>::from_seed(&seed)
    }

    pub fn public_key_bytes(&self) -> Vec<u8> {
        self.signing_key()
            .verifying_key()
            .encode()
            .as_slice()
            .to_vec()
    }

    pub fn address(&self) -> Address {
        Address::from_public_key(&self.public_key_bytes()).expect("valid ml-dsa pk")
    }

    pub fn sign(&self, message: &[u8]) -> Vec<u8> {
        let sig = self.signing_key().sign(message);
        sig.encode().as_slice().to_vec()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Address(pub Hash256);

impl Address {
    pub fn zero() -> Self {
        Self([0u8; 32])
    }

    pub fn from_public_key(pk: &[u8]) -> Result<Self> {
        if pk.len() != ML_DSA_65_PK_LEN {
            return Err(IcldError::InvalidPublicKey);
        }
        // Reject undecodable keys so addresses always correspond to a real ML-DSA-65 key.
        decode_verifying_key(pk)?;
        let mut buf = Vec::with_capacity(ADDR_DOMAIN.len() + pk.len());
        buf.extend_from_slice(ADDR_DOMAIN);
        buf.extend_from_slice(pk);
        Ok(Self(sha3_256(&buf)))
    }

    pub fn from_bytes(bytes: Hash256) -> Self {
        Self(bytes)
    }

    pub fn as_bytes(&self) -> &Hash256 {
        &self.0
    }

    pub fn to_bech_like(&self) -> String {
        let checksum = address_checksum(&self.0);
        format!(
            "{ADDR_PREFIX}{}{}",
            hex::encode(self.0),
            hex::encode(checksum)
        )
    }

    pub fn parse(s: &str) -> Result<Self> {
        let s = s.trim();
        let rest = s
            .strip_prefix(ADDR_PREFIX)
            .ok_or_else(|| IcldError::InvalidAddress(s.to_string()))?;
        if rest.len() != 72 {
            return Err(IcldError::InvalidAddress(s.to_string()));
        }
        let body =
            hex::decode(&rest[..64]).map_err(|_| IcldError::InvalidAddress(s.to_string()))?;
        let sum = hex::decode(&rest[64..]).map_err(|_| IcldError::InvalidAddress(s.to_string()))?;
        let bytes: Hash256 = body
            .try_into()
            .map_err(|_| IcldError::InvalidAddress(s.to_string()))?;
        if address_checksum(&bytes).as_slice() != sum.as_slice() {
            return Err(IcldError::InvalidAddress(s.to_string()));
        }
        Ok(Self(bytes))
    }
}

impl std::fmt::Display for Address {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.to_bech_like())
    }
}

impl std::fmt::Debug for Address {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Address({})", self.to_bech_like())
    }
}

impl Serialize for Address {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_bech_like())
    }
}

impl<'de> Deserialize<'de> for Address {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        Address::parse(&s).map_err(serde::de::Error::custom)
    }
}

fn address_checksum(bytes: &Hash256) -> [u8; 4] {
    let h = sha3_256(bytes);
    [h[0], h[1], h[2], h[3]]
}

pub fn decode_verifying_key(pk: &[u8]) -> Result<VerifyingKey<MlDsa65>> {
    if pk.len() != ML_DSA_65_PK_LEN {
        return Err(IcldError::InvalidPublicKey);
    }
    let encoded =
        EncodedVerifyingKey::<MlDsa65>::try_from(pk).map_err(|_| IcldError::InvalidPublicKey)?;
    Ok(VerifyingKey::<MlDsa65>::decode(&encoded))
}

pub fn verify_ml_dsa(pk: &[u8], message: &[u8], signature: &[u8]) -> Result<()> {
    if signature.len() != ML_DSA_65_SIG_LEN {
        return Err(IcldError::InvalidSignature);
    }
    let vk = decode_verifying_key(pk)?;
    let encoded = EncodedSignature::<MlDsa65>::try_from(signature)
        .map_err(|_| IcldError::InvalidSignature)?;
    let sig = Signature::<MlDsa65>::decode(&encoded).ok_or(IcldError::InvalidSignature)?;
    vk.verify(message, &sig)
        .map_err(|_| IcldError::BadSignature)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WalletFile {
    pub version: u32,
    pub algorithm: String,
    pub seed_hex: String,
    pub public_key_hex: String,
    pub address: String,
}

impl WalletFile {
    pub fn from_keys(keys: &WalletKeys) -> Self {
        Self {
            version: 1,
            algorithm: "ML-DSA-65".into(),
            seed_hex: keys.seed_hex(),
            public_key_hex: hex::encode(keys.public_key_bytes()),
            address: keys.address().to_string(),
        }
    }

    pub fn keys(&self) -> Result<WalletKeys> {
        if self.algorithm != "ML-DSA-65" {
            return Err(IcldError::msg("wallet algorithm must be ML-DSA-65"));
        }
        WalletKeys::from_seed_hex(&self.seed_hex)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keygen_sign_verify_roundtrip() {
        let keys = WalletKeys::generate();
        let msg = b"ironclad";
        let sig = keys.sign(msg);
        verify_ml_dsa(&keys.public_key_bytes(), msg, &sig).unwrap();
        assert_eq!(keys.public_key_bytes().len(), ML_DSA_65_PK_LEN);
        assert_eq!(sig.len(), ML_DSA_65_SIG_LEN);
        Address::parse(&keys.address().to_string()).unwrap();
    }

    #[test]
    fn tampered_signature_rejected() {
        let keys = WalletKeys::generate();
        let mut sig = keys.sign(b"hello");
        sig[0] ^= 0xff;
        assert!(verify_ml_dsa(&keys.public_key_bytes(), b"hello", &sig).is_err());
    }
}

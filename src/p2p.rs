//! Hybrid ML-KEM-768 + X25519 transport for node-to-node traffic.
//!
//! Handshake:
//! 1. Initiator sends ML-KEM-768 encapsulation key || X25519 public key
//! 2. Responder sends ML-KEM-768 ciphertext || X25519 public key
//! 3. Both derive ChaCha20-Poly1305 keys from SHA3-256(domain || pq_ss || cl_ss)
//!
//! X25519 is used only as the classical half of the hybrid KEM. Account and
//! transaction authentication remain ML-DSA-65.

use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{ChaCha20Poly1305, Nonce};
use ml_kem::kem::{Decapsulate, Encapsulate, Kem};
use ml_kem::{Ciphertext, EncapsulationKey, KeyExport, MlKem768};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use x25519_dalek::{PublicKey as XPublic, StaticSecret};

use crate::error::{IcldError, Result};
use crate::hash::sha3_256;
use crate::types::{Block, Transaction};

const MAGIC: &[u8; 12] = b"ICLD-KEM-v1\n";
const MAX_FRAME: usize = 8 * 1024 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum P2pMsg {
    Hello {
        chain_id: String,
        genesis: [u8; 32],
        height: u64,
        tip: [u8; 32],
        node_id: [u8; 32],
    },
    GetBlocks {
        from_height: u64,
        max: u32,
    },
    Blocks(Vec<Block>),
    NewBlock(Block),
    NewTx(Transaction),
    Ping,
    Pong,
}

pub struct SecureConn {
    stream: TcpStream,
    send_cipher: ChaCha20Poly1305,
    recv_cipher: ChaCha20Poly1305,
    send_ctr: u64,
    recv_ctr: u64,
    /// Bytes already read from the socket. Kept across cancelled `recv` calls
    /// so `tokio::select!` cannot desynchronize the frame parser.
    read_buf: Vec<u8>,
}

impl SecureConn {
    pub async fn initiator(mut stream: TcpStream) -> Result<Self> {
        stream.write_all(MAGIC).await?;
        let dk_ek = MlKem768::generate_keypair();
        let (dk, ek) = dk_ek;
        let mut x_bytes = [0u8; 32];
        rand::RngCore::fill_bytes(&mut rand::thread_rng(), &mut x_bytes);
        let x_secret = StaticSecret::from(x_bytes);
        let x_public = XPublic::from(&x_secret);

        let mut share = Vec::with_capacity(1184 + 32);
        share.extend_from_slice(ek.to_bytes().as_slice());
        share.extend_from_slice(x_public.as_bytes());
        stream.write_all(&share).await?;

        let mut resp = vec![0u8; 1088 + 32];
        stream.read_exact(&mut resp).await?;
        let ct = Ciphertext::<MlKem768>::try_from(&resp[..1088])
            .map_err(|_| IcldError::msg("bad ml-kem ciphertext"))?;
        let pq = dk.decapsulate(&ct);
        let mut peer_x = [0u8; 32];
        peer_x.copy_from_slice(&resp[1088..]);
        let cl = x_secret.diffie_hellman(&XPublic::from(peer_x));
        if cl.as_bytes() == &[0u8; 32] {
            return Err(IcldError::msg("low-order x25519 public key"));
        }
        let (c2s, s2c) = derive_keys(pq.as_slice(), cl.as_bytes());
        Ok(Self {
            stream,
            send_cipher: ChaCha20Poly1305::new((&c2s).into()),
            recv_cipher: ChaCha20Poly1305::new((&s2c).into()),
            send_ctr: 0,
            recv_ctr: 0,
            read_buf: Vec::new(),
        })
    }

    pub async fn responder(mut stream: TcpStream) -> Result<Self> {
        let mut magic = [0u8; 12];
        stream.read_exact(&mut magic).await?;
        if &magic != MAGIC {
            return Err(IcldError::msg("bad p2p magic"));
        }
        let mut share = vec![0u8; 1184 + 32];
        stream.read_exact(&mut share).await?;
        let ek_bytes = ml_kem::Key::<EncapsulationKey<MlKem768>>::try_from(&share[..1184])
            .map_err(|_| IcldError::msg("bad ml-kem encapsulation key length"))?;
        let ek = EncapsulationKey::<MlKem768>::new(&ek_bytes)
            .map_err(|_| IcldError::msg("invalid ml-kem encapsulation key"))?;
        let (ct, pq) = ek.encapsulate();
        let mut x_bytes = [0u8; 32];
        rand::RngCore::fill_bytes(&mut rand::thread_rng(), &mut x_bytes);
        let x_secret = StaticSecret::from(x_bytes);
        let x_public = XPublic::from(&x_secret);
        let mut peer_x = [0u8; 32];
        peer_x.copy_from_slice(&share[1184..]);
        let cl = x_secret.diffie_hellman(&XPublic::from(peer_x));
        if cl.as_bytes() == &[0u8; 32] {
            return Err(IcldError::msg("low-order x25519 public key"));
        }
        let mut resp = Vec::with_capacity(1088 + 32);
        resp.extend_from_slice(ct.as_slice());
        resp.extend_from_slice(x_public.as_bytes());
        stream.write_all(&resp).await?;

        let (c2s, s2c) = derive_keys(pq.as_slice(), cl.as_bytes());
        Ok(Self {
            stream,
            send_cipher: ChaCha20Poly1305::new((&s2c).into()),
            recv_cipher: ChaCha20Poly1305::new((&c2s).into()),
            send_ctr: 0,
            recv_ctr: 0,
            read_buf: Vec::new(),
        })
    }

    pub async fn send(&mut self, msg: &P2pMsg) -> Result<()> {
        let plain = bincode::serialize(msg).map_err(|e| IcldError::Codec(e.to_string()))?;
        let mut nonce_bytes = [0u8; 12];
        nonce_bytes[4..].copy_from_slice(&self.send_ctr.to_le_bytes());
        self.send_ctr = self.send_ctr.wrapping_add(1);
        let nonce = Nonce::from_slice(&nonce_bytes);
        let ct = self
            .send_cipher
            .encrypt(nonce, plain.as_ref())
            .map_err(|_| IcldError::msg("aead encrypt failed"))?;
        let mut frame = Vec::with_capacity(12 + ct.len());
        frame.extend_from_slice(&nonce_bytes);
        frame.extend_from_slice(&ct);
        let len = (frame.len() as u32).to_be_bytes();
        self.stream.write_all(&len).await?;
        self.stream.write_all(&frame).await?;
        Ok(())
    }

    pub async fn recv(&mut self) -> Result<P2pMsg> {
        loop {
            if self.read_buf.len() >= 4 {
                let len = u32::from_be_bytes(self.read_buf[..4].try_into().unwrap()) as usize;
                if !(12 + 16..=MAX_FRAME).contains(&len) {
                    return Err(IcldError::msg("invalid p2p frame length"));
                }
                if self.read_buf.len() >= 4 + len {
                    let frame = self.read_buf[4..4 + len].to_vec();
                    self.read_buf.drain(..4 + len);
                    return self.decode_frame(&frame);
                }
            }
            let mut tmp = [0u8; 8192];
            let n = self.stream.read(&mut tmp).await?;
            if n == 0 {
                return Err(IcldError::msg("peer closed connection"));
            }
            self.read_buf.extend_from_slice(&tmp[..n]);
        }
    }

    fn decode_frame(&mut self, frame: &[u8]) -> Result<P2pMsg> {
        let nonce_bytes = &frame[..12];
        let mut expected = [0u8; 12];
        expected[4..].copy_from_slice(&self.recv_ctr.to_le_bytes());
        if nonce_bytes != expected {
            return Err(IcldError::msg("unexpected aead nonce"));
        }
        self.recv_ctr = self.recv_ctr.wrapping_add(1);
        let nonce = Nonce::from_slice(nonce_bytes);
        let plain = self
            .recv_cipher
            .decrypt(nonce, &frame[12..])
            .map_err(|_| IcldError::msg("aead decrypt failed"))?;
        bincode::deserialize(&plain).map_err(|e| IcldError::Codec(e.to_string()))
    }
}

fn derive_keys(pq: &[u8], cl: &[u8]) -> ([u8; 32], [u8; 32]) {
    let mut buf = Vec::with_capacity(32 + pq.len() + cl.len());
    buf.extend_from_slice(b"ICLD-P2P-HYBRID-v1");
    buf.extend_from_slice(pq);
    buf.extend_from_slice(cl);
    let master = sha3_256(&buf);
    let mut c2s_in = master.to_vec();
    c2s_in.extend_from_slice(b"c2s");
    let mut s2c_in = master.to_vec();
    s2c_in.extend_from_slice(b"s2c");
    (sha3_256(&c2s_in), sha3_256(&s2c_in))
}

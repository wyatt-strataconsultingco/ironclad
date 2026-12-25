use ironclad::crypto::{verify_ml_dsa, Address, WalletKeys};
use ironclad::params::{ChainParams, MIN_FEE};
use ironclad::state::ChainState;
use ironclad::types::Transaction;

fn signed_tx(keys: &WalletKeys, to: Address, amount: u128, nonce: u64) -> Transaction {
    let mut tx = Transaction {
        chain_id: "ironclad-dev".into(),
        to,
        amount,
        fee: MIN_FEE,
        nonce,
        public_key: keys.public_key_bytes(),
        signature: vec![],
    };
    tx.signature = keys.sign(&tx.signing_bytes());
    tx
}

#[test]
fn valid_ml_dsa_transaction_accepted() {
    let sender = WalletKeys::generate();
    let recv = WalletKeys::generate();
    let tx = signed_tx(&sender, recv.address(), 1_000, 0);
    tx.verify_signature().expect("valid signature");

    let mut state = ChainState::new();
    state.accounts.insert(
        sender.address(),
        ironclad::types::Account {
            balance: 1_000_000,
            nonce: 0,
        },
    );
    state.apply_tx(&tx).expect("valid tx applied");
    assert_eq!(state.balance(&recv.address()), 1_000);
}

#[test]
fn tampered_transaction_rejected() {
    let sender = WalletKeys::generate();
    let recv = WalletKeys::generate();
    let mut tx = signed_tx(&sender, recv.address(), 1_000, 0);
    tx.amount = 9_999;
    assert!(tx.verify_signature().is_err());
}

#[test]
fn wrongly_signed_transaction_rejected() {
    let sender = WalletKeys::generate();
    let attacker = WalletKeys::generate();
    let recv = WalletKeys::generate();
    let mut tx = signed_tx(&sender, recv.address(), 1_000, 0);
    // Keep sender public key, replace signature with another key's signature.
    tx.signature = attacker.sign(&tx.signing_bytes());
    assert!(tx.verify_signature().is_err());
    assert!(verify_ml_dsa(
        &sender.public_key_bytes(),
        &tx.signing_bytes(),
        &tx.signature
    )
    .is_err());
}

#[test]
fn address_must_match_public_key_hash() {
    let keys = WalletKeys::generate();
    let addr = Address::from_public_key(&keys.public_key_bytes()).unwrap();
    assert_eq!(addr, keys.address());
    let parsed = Address::parse(&addr.to_string()).unwrap();
    assert_eq!(parsed, addr);
}

#[test]
fn chain_params_exist() {
    assert_eq!(ChainParams::dev().chain_id, "ironclad-dev");
}

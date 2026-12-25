use ironclad::chain::Blockchain;
use ironclad::consensus::target_from_zero_bits;
use ironclad::params::{ChainParams, GENESIS_TIMESTAMP, TESTNET_CHAIN_ID, TESTNET_GENESIS_MESSAGE};
use ironclad::types::Block;

#[test]
fn public_testnet_genesis_is_fixed_and_reproducible() {
    let params = ChainParams::testnet();
    assert_eq!(params.chain_id, TESTNET_CHAIN_ID);
    let genesis = Block::genesis(&params, target_from_zero_bits(params.initial_zero_bits));
    assert_eq!(genesis.header.timestamp, GENESIS_TIMESTAMP);
    assert_eq!(genesis.header.height, 0);
    assert!(genesis.transactions.is_empty());

    let chain = Blockchain::open(params.clone(), None).unwrap();
    assert_eq!(chain.genesis_hash(), genesis.hash());
    assert_eq!(chain.params.genesis_message, TESTNET_GENESIS_MESSAGE);

    let again = Blockchain::open(ChainParams::testnet(), None).unwrap();
    assert_eq!(again.genesis_hash(), chain.genesis_hash());
}

#[test]
fn testnet_and_dev_genesis_differ() {
    let testnet = Blockchain::open(ChainParams::testnet(), None).unwrap();
    let dev = Blockchain::open(ChainParams::dev(), None).unwrap();
    assert_ne!(testnet.genesis_hash(), dev.genesis_hash());
    assert_ne!(testnet.params.chain_id, dev.params.chain_id);
}

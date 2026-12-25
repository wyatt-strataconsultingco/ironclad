use ironclad::chain::Blockchain;
use ironclad::consensus::check_pow;
use ironclad::crypto::WalletKeys;
use ironclad::params::{block_reward, ChainParams};

#[test]
fn mining_produces_valid_pow_blocks_and_rewards_miner() {
    let mut params = ChainParams::dev();
    params.initial_zero_bits = 8;
    let mut chain = Blockchain::open(params, None).unwrap();
    assert_eq!(chain.height(), 0);
    assert_eq!(
        chain.state().issued,
        0,
        "fair launch: genesis issues nothing"
    );

    let miner = WalletKeys::generate();
    for i in 1..=3 {
        let block = chain
            .mine_block(miner.address(), vec![], 2_000_000)
            .expect("mine");
        assert!(check_pow(&block.header), "block must satisfy PoW");
        chain.add_block(block).unwrap();
        assert_eq!(chain.height(), i);
        assert_eq!(
            chain.state().balance(&miner.address()),
            block_reward(1) * i as u128
        );
    }
    assert_eq!(chain.state().issued, block_reward(1) * 3);
}

#[test]
fn tampered_block_nonce_fails_pow() {
    let mut params = ChainParams::dev();
    params.initial_zero_bits = 8;
    let mut chain = Blockchain::open(params, None).unwrap();
    let miner = WalletKeys::generate();
    let mut block = chain
        .mine_block(miner.address(), vec![], 2_000_000)
        .unwrap();
    block.header.nonce = block.header.nonce.wrapping_add(1);
    // Overwhelmingly likely to miss the target; if it still hits, bump again.
    if check_pow(&block.header) {
        block.header.nonce = block.header.nonce.wrapping_add(1);
    }
    assert!(chain.add_block(block).is_err());
}

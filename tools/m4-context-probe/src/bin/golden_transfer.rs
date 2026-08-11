//! Emit a golden encoding vector for the confidential `Transfer` instruction,
//! built with the dependency family that was **actually accepted by devnet's
//! Token-2022** (`spl-token-2022-interface 3.0.0`, `solana-zk-sdk 7.0.1`) in
//! `scripts/run-m4-cpi-spike.sh`.
//!
//! `settle_confidential` must build this instruction *on chain*, where the
//! programs are pinned to the Anchor 1.1.2 family (`2.1.0` / `4.0.0`). If those
//! two encoders disagree by one byte the on-chain path is dead. The workspace
//! test `tests/confidential/encoding_parity.rs` pins its own output against
//! whatever this prints.
//!
//! Inputs are fixed, public byte patterns. Nothing secret is involved: this
//! builds an instruction, it does not touch a key or a balance.

use solana_address::Address;
use solana_zk_sdk_pod::encryption::{
    auth_encryption::PodAeCiphertext, elgamal::PodElGamalCiphertext,
};
use spl_token_2022_interface::extension::confidential_transfer::instruction as ct;
use spl_token_confidential_transfer_proof_extraction::instruction::ProofLocation;

fn main() {
    let source = Address::new_from_array([1u8; 32]);
    let mint = Address::new_from_array([2u8; 32]);
    let dest = Address::new_from_array([3u8; 32]);
    let authority = Address::new_from_array([4u8; 32]);
    let eq = Address::new_from_array([5u8; 32]);
    let val = Address::new_from_array([6u8; 32]);
    let range = Address::new_from_array([7u8; 32]);

    let decryptable = PodAeCiphertext([0xA1u8; 36]);
    let ct_lo = PodElGamalCiphertext([0xB2u8; 64]);
    let ct_hi = PodElGamalCiphertext([0xC3u8; 64]);

    let ix = ct::inner_transfer(
        &spl_token_2022_interface::id(),
        &source,
        &mint,
        &dest,
        &decryptable,
        &ct_lo,
        &ct_hi,
        &authority,
        &[],
        ProofLocation::ContextStateAccount(&eq),
        ProofLocation::ContextStateAccount(&val),
        ProofLocation::ContextStateAccount(&range),
    )
    .expect("build inner_transfer");

    println!("program_id = {}", ix.program_id);
    println!("accounts   = {}", ix.accounts.len());
    for (i, m) in ix.accounts.iter().enumerate() {
        println!("  [{i}] {} w={} s={}", m.pubkey, m.is_writable, m.is_signer);
    }
    println!("data_len   = {}", ix.data.len());
    println!(
        "data       = {}",
        ix.data
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    );
}

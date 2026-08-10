//! The hook re-derives settlement escrow vault addresses, which means it has to
//! know the settlement program's vault seed. That constant is **duplicated**
//! rather than imported, so the hook does not take a build dependency on the
//! settlement program and stays independently deployable and auditable.
//!
//! Duplication is only safe if it cannot drift. This test is the guard.

#[test]
fn hook_and_settlement_agree_on_the_vault_seed() {
    assert_eq!(
        eligibility_hook::constants::SETTLEMENT_VAULT_SEED,
        veil_settlement::constants::VAULT_SEED,
        "the hook's mirrored vault seed has drifted from veil-settlement's. \
         Escrow recognition would silently stop working and every settlement \
         would be rejected by the hook."
    );
}

/// The hook derives participant PDAs from the `owner` field of a token account
/// using a hardcoded byte offset. If the SPL token account layout ever moved
/// that field, the hook would silently derive participant records for garbage
/// keys — which fails closed, but confusingly.
#[test]
fn token_account_owner_offset_matches_the_spl_layout() {
    use anchor_lang::solana_program::program_pack::Pack;

    // Layout: mint (0..32), owner (32..64), amount (64..72), …
    let mut packed = [0u8; spl_token_2022_interface::state::Account::LEN];
    let mint = anchor_lang::prelude::Pubkey::new_unique();
    let owner = anchor_lang::prelude::Pubkey::new_unique();

    let account = spl_token_2022_interface::state::Account {
        mint,
        owner,
        amount: 42,
        state: spl_token_2022_interface::state::AccountState::Initialized,
        ..Default::default()
    };
    spl_token_2022_interface::state::Account::pack(account, &mut packed).unwrap();

    let offset = eligibility_hook::constants::TOKEN_ACCOUNT_OWNER_OFFSET as usize;
    let len = eligibility_hook::constants::PUBKEY_LEN as usize;

    assert_eq!(
        &packed[offset..offset + len],
        owner.as_ref(),
        "TOKEN_ACCOUNT_OWNER_OFFSET no longer points at the owner field"
    );
}

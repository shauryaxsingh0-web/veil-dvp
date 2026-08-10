//! Test-side support for the Token-2022 Transfer Hook extension.
//!
//! Everything here builds **real** Token-2022 instructions. There is no
//! simulation of the hook: the mints created by `create_mint_with_hook` carry
//! the actual `TransferHook` extension, so Token-2022 CPIs into
//! `eligibility_hook` on every transfer, exactly as it would on devnet.

use anchor_lang::{
    prelude::Pubkey,
    solana_program::{instruction::AccountMeta, instruction::Instruction, system_instruction},
    system_program, InstructionData, ToAccountMetas,
};
use solana_keypair::Keypair;
use solana_signer::Signer;
use spl_token_2022_interface::{
    extension::ExtensionType, instruction::initialize_mint2, state::Mint as MintState,
};

use eligibility_hook::constants::{EXTRA_ACCOUNT_METAS_SEED, PARTICIPANT_SEED, REGISTRY_SEED};

use crate::{token_2022_id, TestEnv};

// -- PDA derivations ---------------------------------------------------------

pub fn registry_pda(mint: &Pubkey) -> Pubkey {
    Pubkey::find_program_address(&[REGISTRY_SEED, mint.as_ref()], &eligibility_hook::ID).0
}

pub fn participant_pda(registry: &Pubkey, owner: &Pubkey) -> Pubkey {
    Pubkey::find_program_address(
        &[PARTICIPANT_SEED, registry.as_ref(), owner.as_ref()],
        &eligibility_hook::ID,
    )
    .0
}

/// The validation account. These seeds are mandated by
/// `spl-transfer-hook-interface`, not chosen by us.
pub fn extra_account_meta_list_pda(mint: &Pubkey) -> Pubkey {
    Pubkey::find_program_address(
        &[EXTRA_ACCOUNT_METAS_SEED, mint.as_ref()],
        &eligibility_hook::ID,
    )
    .0
}

// -- Instruction builders ----------------------------------------------------

pub fn initialize_registry_ix(
    admin: &Pubkey,
    mint: &Pubkey,
    settlement_program: Pubkey,
) -> Instruction {
    Instruction::new_with_bytes(
        eligibility_hook::ID,
        &eligibility_hook::instruction::InitializeRegistry { settlement_program }.data(),
        eligibility_hook::accounts::InitializeRegistry {
            admin: *admin,
            mint: *mint,
            registry: registry_pda(mint),
            system_program: system_program::ID,
        }
        .to_account_metas(None),
    )
}

pub fn initialize_elam_ix(admin: &Pubkey, mint: &Pubkey) -> Instruction {
    Instruction::new_with_bytes(
        eligibility_hook::ID,
        &eligibility_hook::instruction::InitializeExtraAccountMetaList {}.data(),
        eligibility_hook::accounts::InitializeExtraAccountMetaList {
            admin: *admin,
            mint: *mint,
            registry: registry_pda(mint),
            extra_account_meta_list: extra_account_meta_list_pda(mint),
            system_program: system_program::ID,
        }
        .to_account_metas(None),
    )
}

pub fn approve_participant_ix(
    admin: &Pubkey,
    mint: &Pubkey,
    owner: &Pubkey,
    expiry: i64,
    jurisdiction: [u8; 2],
) -> Instruction {
    let registry = registry_pda(mint);
    Instruction::new_with_bytes(
        eligibility_hook::ID,
        &eligibility_hook::instruction::ApproveParticipant {
            owner: *owner,
            expiry,
            jurisdiction,
        }
        .data(),
        eligibility_hook::accounts::ApproveParticipant {
            admin: *admin,
            registry,
            participant: participant_pda(&registry, owner),
            system_program: system_program::ID,
        }
        .to_account_metas(None),
    )
}

pub fn revoke_participant_ix(admin: &Pubkey, mint: &Pubkey, owner: &Pubkey) -> Instruction {
    let registry = registry_pda(mint);
    Instruction::new_with_bytes(
        eligibility_hook::ID,
        &eligibility_hook::instruction::RevokeParticipant {}.data(),
        eligibility_hook::accounts::RevokeParticipant {
            admin: *admin,
            registry,
            participant: participant_pda(&registry, owner),
        }
        .to_account_metas(None),
    )
}

pub fn set_registry_paused_ix(admin: &Pubkey, mint: &Pubkey, paused: bool) -> Instruction {
    Instruction::new_with_bytes(
        eligibility_hook::ID,
        &eligibility_hook::instruction::SetRegistryPaused { paused }.data(),
        eligibility_hook::accounts::SetRegistryPaused {
            admin: *admin,
            registry: registry_pda(mint),
        }
        .to_account_metas(None),
    )
}

// -- Extra-account resolution ------------------------------------------------

/// The accounts a transfer of a hook-enabled mint must carry, in the order
/// `spl_transfer_hook_interface` appends them:
///
/// 1. the ELAM-resolved extras — registry, source participant, destination
///    participant;
/// 2. the validation (ELAM) account;
/// 3. the hook program itself.
///
/// This mirrors what an offchain client would compute by reading the ELAM
/// account. It is written out explicitly here so adversarial tests can build
/// *deliberately wrong* variants — a swapped participant, a missing account, a
/// spoofed registry — which a resolver helper would not let us express.
pub fn transfer_extra_accounts(
    mint: &Pubkey,
    source_owner: &Pubkey,
    destination_owner: &Pubkey,
) -> Vec<AccountMeta> {
    let registry = registry_pda(mint);
    vec![
        AccountMeta::new_readonly(registry, false),
        AccountMeta::new_readonly(participant_pda(&registry, source_owner), false),
        AccountMeta::new_readonly(participant_pda(&registry, destination_owner), false),
        AccountMeta::new_readonly(extra_account_meta_list_pda(mint), false),
        AccountMeta::new_readonly(eligibility_hook::ID, false),
    ]
}

/// A direct Token-2022 `transfer_checked`, bypassing the settlement program
/// entirely.
///
/// This is the instruction that proves the security property that matters:
/// the policy is enforced by the *asset*, not by our UI or our program. If this
/// succeeds for an unauthorised wallet, the whole milestone is worthless.
/// `owners` is `(source_owner, destination_owner)` — the *owners of the token
/// accounts*, which is what the participant PDAs are derived from. They are
/// grouped into a tuple because they are always supplied together and always
/// describe the same pair of accounts.
pub fn direct_transfer_ix(
    mint: &Pubkey,
    source: &Pubkey,
    destination: &Pubkey,
    authority: &Pubkey,
    owners: (&Pubkey, &Pubkey),
    amount: u64,
    decimals: u8,
) -> Instruction {
    let (source_owner, destination_owner) = owners;
    let mut ix = spl_token_2022_interface::instruction::transfer_checked(
        &token_2022_id(),
        source,
        mint,
        destination,
        authority,
        &[],
        amount,
        decimals,
    )
    .expect("transfer_checked");
    ix.accounts.extend(transfer_extra_accounts(
        mint,
        source_owner,
        destination_owner,
    ));
    ix
}

/// Same, but with a caller-supplied extra-account list, so a test can omit,
/// reorder or spoof entries.
pub fn direct_transfer_ix_with_extras(
    mint: &Pubkey,
    source: &Pubkey,
    destination: &Pubkey,
    authority: &Pubkey,
    amount: u64,
    decimals: u8,
    extras: Vec<AccountMeta>,
) -> Instruction {
    let mut ix = spl_token_2022_interface::instruction::transfer_checked(
        &token_2022_id(),
        source,
        mint,
        destination,
        authority,
        &[],
        amount,
        decimals,
    )
    .expect("transfer_checked");
    ix.accounts.extend(extras);
    ix
}

impl TestEnv {
    /// Create a Token-2022 mint carrying the **real** `TransferHook` extension
    /// pointing at `eligibility_hook`.
    ///
    /// The extension-initialisation instruction must precede `initialize_mint2`;
    /// Token-2022 rejects extension setup on an already-initialised mint.
    pub fn create_mint_with_hook(
        &mut self,
        payer: &Keypair,
        authority: &Pubkey,
        decimals: u8,
        hook_program: &Pubkey,
    ) -> Pubkey {
        let mint = Keypair::new();
        let space =
            ExtensionType::try_calculate_account_len::<MintState>(&[ExtensionType::TransferHook])
                .expect("mint size with TransferHook");
        let lamports = self.svm.minimum_balance_for_rent_exemption(space);

        let create = system_instruction::create_account(
            &payer.pubkey(),
            &mint.pubkey(),
            lamports,
            space as u64,
            &token_2022_id(),
        );

        let init_hook =
            spl_token_2022_interface::extension::transfer_hook::instruction::initialize(
                &token_2022_id(),
                &mint.pubkey(),
                Some(*authority),
                Some(*hook_program),
            )
            .expect("initialize transfer hook extension");

        let init_mint =
            initialize_mint2(&token_2022_id(), &mint.pubkey(), authority, None, decimals)
                .expect("initialize_mint2");

        self.send(&[create, init_hook, init_mint], payer, &[&mint])
            .expect("create_mint_with_hook failed");
        mint.pubkey()
    }
}

/// A bare `Execute` instruction, built exactly as Token-2022 would build it.
///
/// Used to prove the hook refuses to run outside a real transfer: the accounts
/// are all correct and the discriminator is the genuine interface
/// discriminator, so the *only* thing missing is Token-2022 having set the
/// `transferring` flag.
pub fn direct_execute_ix(
    mint: &Pubkey,
    source: &Pubkey,
    destination: &Pubkey,
    authority: &Pubkey,
    source_owner: &Pubkey,
    destination_owner: &Pubkey,
    amount: u64,
) -> Instruction {
    let mut ix = spl_transfer_hook_interface::instruction::execute(
        &eligibility_hook::ID,
        source,
        mint,
        destination,
        authority,
        amount,
    );
    // `execute` builds the four fixed accounts; append the validation account
    // and the ELAM-resolved extras in the order the hook expects them.
    ix.accounts.push(AccountMeta::new_readonly(
        extra_account_meta_list_pda(mint),
        false,
    ));
    let registry = registry_pda(mint);
    ix.accounts.push(AccountMeta::new_readonly(registry, false));
    ix.accounts.push(AccountMeta::new_readonly(
        participant_pda(&registry, source_owner),
        false,
    ));
    ix.accounts.push(AccountMeta::new_readonly(
        participant_pda(&registry, destination_owner),
        false,
    ));
    ix
}

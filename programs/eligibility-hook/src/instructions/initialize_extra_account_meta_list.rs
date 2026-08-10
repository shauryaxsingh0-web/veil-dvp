//! Create the `ExtraAccountMetaList` (ELAM) account for the bond mint.
//!
//! ## What this account is for
//!
//! Token-2022 passes a transfer hook five fixed accounts — source, mint,
//! destination, authority, and this validation account. Anything else the hook
//! needs must be supplied by whoever builds the transfer.
//!
//! That is a discovery problem: a wallet that has never heard of Veil DvP still
//! has to construct a valid transfer of this bond. The ELAM account solves it.
//! It lives at a **well-known address** — `["extra-account-metas", mint]` on the
//! hook program — and contains a machine-readable recipe for deriving each
//! extra account. Clients read it, resolve the recipe, and append the results.
//!
//! ## The recipe we write
//!
//! | # | Account | Derivation |
//! |---|---|---|
//! | 5 | `registry` | PDA(hook, `["registry", mint]`) |
//! | 6 | `source_participant` | PDA(hook, `["participant", registry, source.owner]`) |
//! | 7 | `destination_participant` | PDA(hook, `["participant", registry, destination.owner]`) |
//!
//! Entries 6 and 7 use `Seed::AccountData` to read the 32-byte `owner` field at
//! offset 32 of a token account. This is the important detail: the policy keys
//! on the **owner of the token account**, not on the signing authority. A
//! delegate moving someone else's tokens is checked against the *owner's*
//! eligibility, which is the rule a transfer agent would actually want.
//!
//! Entries 6 and 7 also reference account index 5 — the registry resolved by
//! the previous entry. Resolution is ordered, so later entries may depend on
//! earlier ones.

use anchor_lang::prelude::*;
use anchor_spl::token_interface::Mint;
use spl_tlv_account_resolution::{
    account::ExtraAccountMeta, seeds::Seed, state::ExtraAccountMetaList,
};
use spl_transfer_hook_interface::instruction::ExecuteInstruction;

use crate::{constants::*, error::HookError, state::Registry};

/// Build the three `ExtraAccountMeta` recipes.
///
/// Split out so a unit test can assert the shape without spinning up a VM.
pub fn extra_account_metas() -> Result<Vec<ExtraAccountMeta>> {
    let metas = vec![
        // 5: registry — PDA(["registry", mint])
        ExtraAccountMeta::new_with_seeds(
            &[
                Seed::Literal {
                    bytes: REGISTRY_SEED.to_vec(),
                },
                Seed::AccountKey {
                    index: IX_MINT_INDEX,
                },
            ],
            false, // is_signer
            false, // is_writable — the hook only reads policy state
        )
        .map_err(|_| error!(HookError::ExtraAccountResolutionFailed))?,
        // 6: source participant — PDA(["participant", registry, source.owner])
        ExtraAccountMeta::new_with_seeds(
            &[
                Seed::Literal {
                    bytes: PARTICIPANT_SEED.to_vec(),
                },
                Seed::AccountKey {
                    index: IX_REGISTRY_INDEX,
                },
                Seed::AccountData {
                    account_index: IX_SOURCE_INDEX,
                    data_index: TOKEN_ACCOUNT_OWNER_OFFSET,
                    length: PUBKEY_LEN,
                },
            ],
            false,
            false,
        )
        .map_err(|_| error!(HookError::ExtraAccountResolutionFailed))?,
        // 7: destination participant — PDA(["participant", registry, destination.owner])
        ExtraAccountMeta::new_with_seeds(
            &[
                Seed::Literal {
                    bytes: PARTICIPANT_SEED.to_vec(),
                },
                Seed::AccountKey {
                    index: IX_REGISTRY_INDEX,
                },
                Seed::AccountData {
                    account_index: IX_DESTINATION_INDEX,
                    data_index: TOKEN_ACCOUNT_OWNER_OFFSET,
                    length: PUBKEY_LEN,
                },
            ],
            false,
            false,
        )
        .map_err(|_| error!(HookError::ExtraAccountResolutionFailed))?,
    ];

    debug_assert_eq!(metas.len(), EXTRA_ACCOUNT_COUNT);
    Ok(metas)
}

/// Byte size of the ELAM account for our three entries.
pub fn extra_account_metas_size() -> Result<usize> {
    ExtraAccountMetaList::size_of(EXTRA_ACCOUNT_COUNT)
        .map_err(|_| error!(HookError::ExtraAccountResolutionFailed))
}

#[derive(Accounts)]
pub struct InitializeExtraAccountMetaList<'info> {
    #[account(mut)]
    pub admin: Signer<'info>,

    #[account(
        constraint = mint.key() == registry.mint @ HookError::MintMismatch,
    )]
    pub mint: InterfaceAccount<'info, Mint>,

    #[account(
        seeds = [REGISTRY_SEED, mint.key().as_ref()],
        bump = registry.bump,                                       // INV-11
        constraint = registry.admin == admin.key() @ HookError::NotRegistryAdmin, // INV-04
    )]
    pub registry: Account<'info, Registry>,

    /// The canonical validation account.
    ///
    /// The seeds here are **mandated by `spl-transfer-hook-interface`** — they
    /// are what `get_extra_account_metas_address` computes, and therefore what
    /// Token-2022 and every third-party client will look for. They are not our
    /// choice to make.
    #[account(
        init,
        payer = admin,
        space = extra_account_metas_size()?,
        seeds = [EXTRA_ACCOUNT_METAS_SEED, mint.key().as_ref()],
        bump
    )]
    /// CHECK: raw TLV data, written by `ExtraAccountMetaList::init` below. It
    /// deliberately has no Anchor discriminator because Token-2022 and generic
    /// clients parse it as SPL TLV, not as an Anchor account.
    pub extra_account_meta_list: UncheckedAccount<'info>,

    pub system_program: Program<'info, System>,
}

pub fn handle_initialize_extra_account_meta_list(
    ctx: Context<InitializeExtraAccountMetaList>,
) -> Result<()> {
    let metas = extra_account_metas()?;

    let mut data = ctx.accounts.extra_account_meta_list.try_borrow_mut_data()?;
    ExtraAccountMetaList::init::<ExecuteInstruction>(&mut data, &metas)
        .map_err(|_| error!(HookError::ExtraAccountResolutionFailed))?;

    msg!(
        "ExtraAccountMetaList initialised with {} extra accounts",
        metas.len()
    );
    Ok(())
}

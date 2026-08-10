//! Hook-aware Token-2022 transfer CPI.
//!
//! ## Why this module exists — a real trap
//!
//! `anchor_spl::token_interface::transfer_checked` builds a **fixed four-account**
//! instruction (source, mint, destination, authority) and invokes it with
//! exactly those four `AccountInfo`s. It ignores `CpiContext::remaining_accounts`
//! entirely.
//!
//! For a mint with the Transfer Hook extension that is not enough. Token-2022
//! resolves the hook's extra accounts from the accounts *it was given*; if they
//! are absent the transfer fails deep inside the token program with an opaque
//! error. So every bond transfer has to build the instruction by hand and let
//! `spl_transfer_hook_interface` append the extra accounts.
//!
//! This is the one place Milestone 1 code had to change for Milestone 2, and it
//! is a mechanical substitution: same two `transfer_checked` calls, same
//! amounts, same signer seeds. No settlement logic moved.
//!
//! ## Behaviour with a plain mint
//!
//! If the mint carries no Transfer Hook extension — which is the case for the
//! cash mint, and for the bond mint in the pre-M2 fixtures — this degrades to
//! an ordinary `transfer_checked`. That is why the M1 test suite still passes
//! untouched against non-hook mints.

use anchor_lang::prelude::*;
use anchor_lang::solana_program::program::invoke_signed;
use spl_token_2022_interface::{
    extension::{transfer_hook::TransferHook, BaseStateWithExtensions, StateWithExtensions},
    state::Mint as MintState,
};

use crate::error::VeilError;

/// Read the transfer-hook program id out of a mint, if it has one.
///
/// Returns `Ok(None)` for a mint with no Transfer Hook extension, and for a
/// legacy SPL-Token mint that cannot be parsed as a Token-2022 mint at all.
/// Both mean the same thing here: no hook to invoke.
fn transfer_hook_program_id(mint: &AccountInfo) -> Option<Pubkey> {
    let data = mint.try_borrow_data().ok()?;
    let state = StateWithExtensions::<MintState>::unpack(&data).ok()?;
    let extension = state.get_extension::<TransferHook>().ok()?;
    Option::<Pubkey>::from(extension.program_id)
}

/// `transfer_checked`, with the transfer hook's extra accounts attached when
/// the mint requires them.
///
/// `extra_accounts` is the caller's `ctx.remaining_accounts`. For a hook-enabled
/// mint it must contain, in any order: the hook program account, the mint's
/// `ExtraAccountMetaList` account, and every account the ELAM recipe resolves
/// to. For a plain mint it is ignored.
#[allow(clippy::too_many_arguments)]
pub fn transfer_checked_with_hook<'info>(
    token_program: &AccountInfo<'info>,
    source: &AccountInfo<'info>,
    mint: &AccountInfo<'info>,
    destination: &AccountInfo<'info>,
    authority: &AccountInfo<'info>,
    amount: u64,
    decimals: u8,
    extra_accounts: &[AccountInfo<'info>],
    signer_seeds: &[&[&[u8]]],
) -> Result<()> {
    let mut instruction = spl_token_2022_interface::instruction::transfer_checked(
        token_program.key,
        source.key,
        mint.key,
        destination.key,
        authority.key,
        &[],
        amount,
        decimals,
    )
    .map_err(|_| error!(VeilError::TokenCpiFailed))?;

    let mut account_infos = vec![
        source.clone(),
        mint.clone(),
        destination.clone(),
        authority.clone(),
    ];

    if let Some(hook_program_id) = transfer_hook_program_id(mint) {
        // Appends, in this order: the resolved extra accounts, the validation
        // account, and the hook program itself. Token-2022 then re-assembles
        // them into the layout the hook expects.
        //
        // This fails if `extra_accounts` is missing the hook program or the
        // validation account — which is the correct outcome. A settlement that
        // "forgot" the compliance accounts must not silently succeed.
        spl_transfer_hook_interface::onchain::add_extra_accounts_for_execute_cpi(
            &mut instruction,
            &mut account_infos,
            &hook_program_id,
            source.clone(),
            mint.clone(),
            destination.clone(),
            authority.clone(),
            amount,
            extra_accounts,
        )
        .map_err(|_| error!(VeilError::TransferHookAccountsMissing))?;
    }

    invoke_signed(&instruction, &account_infos, signer_seeds).map_err(Into::into)
}

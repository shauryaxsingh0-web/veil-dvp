//! Get the buyer's unspent confidential cash back out of the vault.
//!
//! ## The gap this closes
//!
//! `prepare_confidential_escrow` converts a public escrow into a confidential
//! balance, and `settle_confidential` spends part of it. Whatever is left — the
//! difference between the envelope and the price — is a **confidential balance
//! owned by the quote PDA**. Nothing could move it. A settled confidential quote
//! was *settleable but not terminable*: the residual was stranded, and
//! `close_quote` could never run because a Token-2022 account will not close
//! while it holds one.
//!
//! ## Why this cannot be `reclaim_escrow`
//!
//! `reclaim_escrow` moves `vault.amount`, a public `u64`. After
//! `prepare_confidential_escrow` that field is **zero** — the tokens are in the
//! confidential balance, which is a ciphertext. Reclaiming would have closed the
//! vault while it still held value, or failed. Pretending a confidential balance
//! is a public `u64` is precisely the mistake this instruction exists to avoid.
//!
//! ## The three steps, and why all three are needed
//!
//! 1. **`Withdraw`** moves the confidential balance back to the account's public
//!    balance. Needs an equality proof (the prover knows the remaining balance)
//!    and a range proof (the remaining balance is non-negative — i.e. solvency).
//! 2. **`EmptyAccount`** sets the available-balance ciphertext to the *zeroed*
//!    byte pattern. This step is easy to miss and non-optional:
//!    `ConfidentialTransferAccount::closable()` compares against
//!    `EncryptedBalance::zeroed()`, and an honest *encryption of zero* is not
//!    that. Without it the vault can never be closed.
//! 3. **`transfer_checked`** moves the now-public balance to the buyer.
//!
//! After this the vault holds nothing in either form, so `reclaim_escrow` closes
//! it and returns its rent, and `close_quote` can finish the quote.
//!
//! ## Why the withdrawal must be total
//!
//! The zero-ciphertext proof in step 2 is only satisfiable if the post-withdraw
//! available balance encrypts zero. So **the proof itself is the guarantee that
//! `amount` was the entire remaining balance.** That is deliberate: it removes
//! partial-withdrawal state from the design entirely, and with it the question
//! of what a half-emptied vault means. A second call has nothing to withdraw and
//! a stale equality proof, so double withdrawal is impossible twice over.
//!
//! ## What is public afterwards, and why that is not a leak
//!
//! `amount` is an instruction argument in the clear, and it must be: `Withdraw`
//! takes a plaintext `u64`, because the whole point is to leave the confidential
//! domain. It reveals the **residual**, not the price. An observer already knew
//! the envelope (`Deposit` was public), so learning the residual would let them
//! derive the price by subtraction — which is exactly why
//! `docs/PRIVACY_MODEL.md` §5 tells buyers to fund vaults with amounts unrelated
//! to any single trade and to reuse them. This instruction does not weaken that
//! model; it is the model's stated cost, now stated at the call site.

use anchor_lang::prelude::*;
use anchor_spl::token_interface::{Mint, TokenAccount, TokenInterface};
use spl_token_2022_interface::extension::{
    confidential_transfer::{instruction as ct_instruction, ConfidentialTransferAccount},
    BaseStateWithExtensions, StateWithExtensions,
};
use spl_token_2022_interface::state::Account as TokenAccountState;
use spl_token_confidential_transfer_proof_extraction::instruction::ProofLocation;

use crate::constants::*;
use crate::error::VeilError;
use crate::events::ConfidentialEscrowWithdrawn;
use crate::instructions::settle_confidential::{
    read_proof_context, EQUALITY_CONTEXT_LEN, PROOF_TYPE_BATCHED_RANGE_PROOF_U64,
    PROOF_TYPE_CIPHERTEXT_COMMITMENT_EQUALITY, PROOF_TYPE_ZERO_CIPHERTEXT, RANGE_CONTEXT_LEN,
    ZERO_CIPHERTEXT_CONTEXT_LEN,
};
use crate::state::{Quote, SettlementMode};

/// What the buyer computed off chain. Neither field is secret: `amount` becomes
/// a public token balance a moment later, and the ciphertext is a ciphertext.
#[derive(AnchorSerialize, AnchorDeserialize, Clone, Debug)]
pub struct ConfidentialWithdrawArgs {
    /// The entire remaining confidential balance. Forced to be the entire
    /// balance by the zero-ciphertext proof — see the module docs.
    pub amount: u64,
    /// AES encryption of the balance left behind, which is zero. Token-2022
    /// writes it verbatim; this program cannot compute it, having no key.
    pub new_decryptable_available_balance: [u8; 36],
}

#[derive(Accounts)]
pub struct WithdrawConfidentialEscrow<'info> {
    /// The buyer. They funded the envelope, they hold the vault's confidential
    /// keys, and they are the only party who could have produced these proofs.
    #[account(mut)]
    pub buyer: Signer<'info>,

    /// Deliberately **no `config` account and no pause check**, matching
    /// `reclaim_escrow`. INV-19: getting your own money out of a finished trade
    /// must not depend on the compliance policy or on an administrator being
    /// available. A pause that stranded the buyer's residual would be a
    /// liveness failure wearing a safety label.
    #[account(
        seeds = [QUOTE_SEED, quote.seller.as_ref(), quote.quote_id.as_ref()],
        bump = quote.bump,                                          // INV-11
        // INV-06: only a finished quote releases its escrow. While the quote is
        // live the escrow is the seller's assurance that the cash is real.
        constraint = quote.status.is_terminal() @ VeilError::QuoteNotTerminal,
        // INV-04
        constraint = quote.buyer == buyer.key() @ VeilError::NotBuyer,
        // The two settlement paths do not share plumbing. A public quote's vault
        // has no confidential balance and must go through `reclaim_escrow`.
        constraint = quote.settlement_mode == SettlementMode::ConfidentialCash
            @ VeilError::WrongSettlementMode,
    )]
    pub quote: Box<Account<'info, Quote>>,

    #[account(constraint = cash_mint.key() == quote.cash_mint @ VeilError::MintMismatch)]
    pub cash_mint: Box<InterfaceAccount<'info, Mint>>,

    /// INV-08: re-derived from `(quote, cash_mint)`, so a substituted vault —
    /// including one belonging to a different quote or a different mint — does
    /// not match and nothing moves.
    #[account(
        mut,
        seeds = [VAULT_SEED, quote.key().as_ref(), cash_mint.key().as_ref()],
        bump,
    )]
    pub cash_vault: Box<InterfaceAccount<'info, TokenAccount>>,

    /// INV-09: the payout can only land in an account the **buyer** owns. This
    /// is what stops a redirected withdrawal.
    #[account(
        mut,
        constraint = destination.mint == quote.cash_mint @ VeilError::MintMismatch,
        constraint = destination.owner == quote.buyer @ VeilError::TokenAccountOwnerMismatch,
    )]
    pub destination: Box<InterfaceAccount<'info, TokenAccount>>,

    /// CHECK: validated in the handler — owner, proof type, length, and that the
    /// proof is stated under THIS vault's ElGamal key.
    pub equality_proof_context: UncheckedAccount<'info>,
    /// CHECK: validated in the handler — owner, proof type, length. Carries no
    /// key to bind to; Token-2022 ties it to the equality proof's commitment.
    pub range_proof_context: UncheckedAccount<'info>,
    /// CHECK: validated in the handler — owner, proof type, length, and vault
    /// ElGamal key. This is the proof that the withdrawal was total.
    pub zero_balance_proof_context: UncheckedAccount<'info>,

    pub token_program: Interface<'info, TokenInterface>,
}

/// Does this token account still hold value in confidential form?
///
/// `false` for a plain token account that was never configured, and for a
/// configured one whose balances are all the **zeroed** byte pattern — which is
/// the same test `ConfidentialTransferAccount::closable()` applies, and the only
/// state in which Token-2022 will close the account.
///
/// Shared with `reclaim_escrow`, so that closing a vault and refusing to close a
/// vault are decided by one piece of code rather than two that could drift.
pub(crate) fn holds_confidential_balance(account: &AccountInfo) -> Result<bool> {
    let data = account.try_borrow_data()?;
    let Ok(state) = StateWithExtensions::<TokenAccountState>::unpack(&data) else {
        // Not extended state at all: a base-sized account holds nothing
        // confidentially, which is the ordinary public-quote case.
        return Ok(false);
    };
    let Ok(ext) = state.get_extension::<ConfidentialTransferAccount>() else {
        return Ok(false);
    };
    // `zeroed()` comes from `bytemuck::Zeroable`, and it is the all-zero byte
    // pattern rather than an encryption of zero — which is the whole point.
    let zeroed = <spl_token_2022_interface::extension::confidential_transfer::EncryptedBalance
        as bytemuck::Zeroable>::zeroed();
    Ok(ext.pending_balance_lo != zeroed
        || ext.pending_balance_hi != zeroed
        || ext.available_balance != zeroed)
}

/// The ElGamal key and pending-credit counter a confidential token account
/// records.
fn confidential_state(account: &AccountInfo) -> Result<([u8; 32], u64)> {
    let data = account.try_borrow_data()?;
    let state = StateWithExtensions::<TokenAccountState>::unpack(&data)
        .map_err(|_| error!(VeilError::NotAConfidentialAccount))?;
    let ext = state
        .get_extension::<ConfidentialTransferAccount>()
        .map_err(|_| error!(VeilError::NotAConfidentialAccount))?;
    Ok((
        bytemuck::cast(ext.elgamal_pubkey),
        ext.pending_balance_credit_counter.into(),
    ))
}

pub fn handle_withdraw_confidential_escrow<'info>(
    ctx: Context<'info, WithdrawConfidentialEscrow<'info>>,
    args: ConfidentialWithdrawArgs,
) -> Result<()> {
    require!(args.amount > 0, VeilError::ZeroCashAmount);

    let (vault_elgamal_pubkey, pending_credits) =
        confidential_state(&ctx.accounts.cash_vault.to_account_info())?;

    // A stray confidential transfer into the vault would sit in the *pending*
    // balance, and `Withdraw` only spends the *available* one. Proceeding would
    // withdraw the available balance, empty it, close the vault, and destroy
    // whatever was pending.
    //
    // Refusing with a named error is the honest move: the pending balance has to
    // be applied first, and applying it changes the available-balance ciphertext
    // the caller's proofs were built against, so it cannot be folded in here
    // without those proofs being stale by construction.
    require!(
        pending_credits == 0,
        VeilError::ConfidentialPendingBalanceNotApplied
    );

    // ---- Bind every proof to THIS vault ---------------------------------
    //
    // Token-2022 re-checks the arithmetic itself — that the equality proof's
    // ciphertext really is the available balance minus `amount`, and that the
    // range proof covers the equality proof's commitment. What it does *not*
    // do is tell you which Veil vault failed. Checking the ElGamal key here
    // means a proof built for a different vault, quote, mint or owner is
    // rejected with an error that names the reason.
    {
        let body = read_proof_context(
            &ctx.accounts.equality_proof_context,
            PROOF_TYPE_CIPHERTEXT_COMMITMENT_EQUALITY,
            EQUALITY_CONTEXT_LEN,
        )?;
        require!(
            body[0..32] == vault_elgamal_pubkey,
            VeilError::ProofContextSourceMismatch
        );
    }
    {
        let _ = read_proof_context(
            &ctx.accounts.range_proof_context,
            PROOF_TYPE_BATCHED_RANGE_PROOF_U64,
            RANGE_CONTEXT_LEN,
        )?;
    }
    {
        // `ZeroCiphertextProofContext` is `pubkey(32) ‖ ciphertext(64)`.
        let body = read_proof_context(
            &ctx.accounts.zero_balance_proof_context,
            PROOF_TYPE_ZERO_CIPHERTEXT,
            ZERO_CIPHERTEXT_CONTEXT_LEN,
        )?;
        require!(
            body[0..32] == vault_elgamal_pubkey,
            VeilError::ProofContextSourceMismatch
        );
    }

    let seller = ctx.accounts.quote.seller;
    let quote_id = ctx.accounts.quote.quote_id;
    let bump = ctx.accounts.quote.bump;
    let quote_key = ctx.accounts.quote.key();
    let decimals = ctx.accounts.cash_mint.decimals;
    let token_program = ctx.accounts.token_program.key();
    let vault_key = ctx.accounts.cash_vault.key();
    let mint_key = ctx.accounts.cash_mint.key();

    // The vault's authority is this exact quote — never a global authority and
    // never a delegate (INV-14).
    let signer_seeds: &[&[&[u8]]] = &[&[QUOTE_SEED, seller.as_ref(), quote_id.as_ref(), &[bump]]];

    // ---- 1. Confidential balance -> public balance, in place -------------
    let withdraw_ix = ct_instruction::inner_withdraw(
        &token_program,
        &vault_key,
        &mint_key,
        args.amount,
        decimals,
        &bytemuck::cast(args.new_decryptable_available_balance),
        &quote_key,
        &[],
        ProofLocation::ContextStateAccount(&ctx.accounts.equality_proof_context.key()),
        ProofLocation::ContextStateAccount(&ctx.accounts.range_proof_context.key()),
    )
    .map_err(|_| error!(VeilError::TokenCpiFailed))?;
    anchor_lang::solana_program::program::invoke_signed(
        &withdraw_ix,
        &[
            ctx.accounts.cash_vault.to_account_info(),
            ctx.accounts.cash_mint.to_account_info(),
            ctx.accounts.equality_proof_context.to_account_info(),
            ctx.accounts.range_proof_context.to_account_info(),
            ctx.accounts.quote.to_account_info(),
            ctx.accounts.token_program.to_account_info(),
        ],
        signer_seeds,
    )
    .map_err(|_| error!(VeilError::ConfidentialWithdrawFailed))?;

    // ---- 2. Zero the ciphertext so the account can ever be closed --------
    let empty_ix = ct_instruction::inner_empty_account(
        &token_program,
        &vault_key,
        &quote_key,
        &[],
        ProofLocation::ContextStateAccount(&ctx.accounts.zero_balance_proof_context.key()),
    )
    .map_err(|_| error!(VeilError::TokenCpiFailed))?;
    anchor_lang::solana_program::program::invoke_signed(
        &empty_ix,
        &[
            ctx.accounts.cash_vault.to_account_info(),
            ctx.accounts.zero_balance_proof_context.to_account_info(),
            ctx.accounts.quote.to_account_info(),
            ctx.accounts.token_program.to_account_info(),
        ],
        signer_seeds,
    )
    .map_err(|_| error!(VeilError::ConfidentialWithdrawFailed))?;

    // ---- 3. Public balance -> the buyer ----------------------------------
    //
    // Hook-aware for the same reason `reclaim_escrow` is: the cash mint carries
    // no transfer hook in this design, but routing through the shared helper
    // means it would still be honoured if one were ever added, rather than
    // silently bypassed (INV-16).
    crate::token_cpi::transfer_checked_with_hook(
        &ctx.accounts.token_program.to_account_info(),
        &ctx.accounts.cash_vault.to_account_info(),
        &ctx.accounts.cash_mint.to_account_info(),
        &ctx.accounts.destination.to_account_info(),
        &ctx.accounts.quote.to_account_info(),
        args.amount,
        decimals,
        ctx.remaining_accounts,
        signer_seeds,
    )?;

    // `amount` is in the event because it is already public — `Withdraw` put it
    // in the transaction in the clear. It is the residual, never the price.
    emit!(ConfidentialEscrowWithdrawn {
        quote: quote_key,
        buyer: ctx.accounts.buyer.key(),
        cash_mint: mint_key,
        cash_vault: vault_key,
        destination: ctx.accounts.destination.key(),
        amount: args.amount,
        withdrawn_at: Clock::get()?.unix_timestamp,
    });

    Ok(())
}

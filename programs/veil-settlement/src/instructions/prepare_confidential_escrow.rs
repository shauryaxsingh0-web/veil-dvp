//! Turn the cash vault into a confidential account, and fund it.
//!
//! ## Why this instruction has to exist
//!
//! A Token-2022 account cannot receive a confidential transfer, and cannot send
//! one, until it carries the `ConfidentialTransferAccount` extension and has an
//! ElGamal key bound to it. Getting there takes four Token-2022 instructions —
//! `Reallocate`, `ConfigureAccount`, `Deposit`, `ApplyPendingBalance` — and
//! **every one of them is authorised by the account's owner**.
//!
//! The cash vault's owner is the quote PDA. No wallet can sign for it. So either
//! `veil-settlement` emits these four as program-signed CPIs, or the
//! confidential cash leg is unreachable. There is no third option, and no CLI
//! can stand in.
//!
//! ## The custody split is set up here, not at settlement
//!
//! `ConfigureAccount` is the moment the split from `docs/PRIVACY_MODEL.md` §2 is
//! actually created:
//!
//! * the **quote PDA** becomes and stays the token authority (INV-14), and
//! * the **buyer's** ElGamal key — which this program never sees the secret half
//!   of — becomes the key the vault's balance is encrypted under.
//!
//! From that point the program can move the cash but cannot read it, and the
//! buyer can read it but cannot move it alone. Both halves were demonstrated
//! against a real validator before this instruction was written
//! (`artifacts/m4-split-authority.json`, claims 4 and 5).
//!
//! ## Why the escrowed amount is public, and why that is not a leak of the price
//!
//! `Deposit` moves a **public** `u64` into the confidential balance, so the
//! amount escrowed here is visible forever. That is inherent to Token-2022, not
//! a shortcut: only *transfers* are confidential.
//!
//! It does not reveal the trade price, because it is not the trade price. It is
//! an envelope the buyer chooses, and the payment is some amount inside it. The
//! honest caveat — that an envelope equal to the payment reveals the payment —
//! is stated in `docs/PRIVACY_MODEL.md` §5 and is behavioural, not something
//! this instruction can enforce.
//!
//! ## What binds this to the quote
//!
//! Nothing here checks *which* ElGamal key the buyer supplies, and nothing here
//! can: the program has no way to know which key is the buyer's. It does not
//! need to. `quote.cash_commitment` was created under the buyer's vault key at
//! quote time, and INV-22 makes `settle_confidential` verify that the amount
//! equality proof is stated under *this vault's* key. A vault configured with
//! the wrong key therefore cannot settle its own quote — the mistake is caught,
//! it just surfaces one step later.

use anchor_lang::prelude::*;
use anchor_spl::token_interface::{self, Mint, TokenAccount, TokenInterface, TransferChecked};
use spl_token_2022_interface::extension::{
    confidential_transfer::{instruction as ct_instruction, ConfidentialTransferAccount},
    BaseStateWithExtensions, ExtensionType, StateWithExtensions,
};
use spl_token_2022_interface::state::Account as TokenAccountState;
use spl_token_confidential_transfer_proof_extraction::instruction::ProofLocation;

use crate::constants::*;
use crate::error::VeilError;
use crate::events::ConfidentialEscrowPrepared;
use crate::instructions::settle_confidential::{
    read_proof_context, PROOF_TYPE_PUBKEY_VALIDITY, PUBKEY_VALIDITY_CONTEXT_LEN,
};
use crate::state::{Config, Quote, QuoteStatus, SettlementMode};

/// Ciphertexts the buyer computed off chain with their own AES key.
///
/// Not secret — they are ciphertexts, and they become public the moment the
/// transaction is broadcast. The program cannot decrypt either one.
#[derive(AnchorSerialize, AnchorDeserialize, Clone, Debug)]
pub struct ConfidentialEscrowArgs {
    /// How much of the buyer's cash to escrow and make confidential. Public.
    pub escrow_amount: u64,
    /// AES encryption of zero, written by `ConfigureAccount` as the account's
    /// initial decryptable balance.
    pub decryptable_zero_balance: [u8; 36],
    /// Cap on pending credits before an `ApplyPendingBalance` is required.
    pub maximum_pending_balance_credit_counter: u64,
    /// AES encryption of `escrow_amount` — the vault's available balance once
    /// the deposit has been applied.
    pub new_decryptable_available_balance: [u8; 36],
}

/// The pending-credit counter this instruction expects when it applies.
///
/// `ConfigureAccount` initialises the counter to zero and the single `Deposit`
/// below raises it to one, both inside this instruction, so the value is not a
/// guess about the account's history — it is a statement about what this
/// instruction just did. Passing it as an argument would let a caller assert
/// something untrue about a sequence they did not control.
const EXPECTED_PENDING_BALANCE_CREDIT_COUNTER: u64 = 1;

#[derive(Accounts)]
pub struct PrepareConfidentialEscrow<'info> {
    /// The buyer: they own the cash, they hold the vault's confidential keys,
    /// and they pay the rent for the enlarged account.
    #[account(mut)]
    pub buyer: Signer<'info>,

    #[account(
        seeds = [CONFIG_SEED],
        bump = config.bump,                                          // INV-11
        constraint = !config.paused @ VeilError::ProtocolPaused,
    )]
    pub config: Box<Account<'info, Config>>,

    #[account(
        seeds = [QUOTE_SEED, quote.seller.as_ref(), quote.quote_id.as_ref()],
        bump = quote.bump,                                           // INV-11
        // INV-06: the vault only exists once the quote is accepted, and a
        // terminal quote must not have cash poured into it.
        constraint = quote.status == QuoteStatus::Accepted @ VeilError::InvalidQuoteStatus,
        // INV-04
        constraint = quote.buyer == buyer.key() @ VeilError::NotBuyer,
        constraint = quote.settlement_mode == SettlementMode::ConfidentialCash
            @ VeilError::WrongSettlementMode,
    )]
    pub quote: Box<Account<'info, Quote>>,

    #[account(constraint = cash_mint.key() == quote.cash_mint @ VeilError::MintMismatch)]
    pub cash_mint: Box<InterfaceAccount<'info, Mint>>,

    /// INV-08: the buyer funds the escrow out of their own account, not
    /// somebody else's.
    #[account(
        mut,
        constraint = buyer_cash_account.mint == quote.cash_mint @ VeilError::MintMismatch,
        constraint = buyer_cash_account.owner == buyer.key()
            @ VeilError::TokenAccountOwnerMismatch,
    )]
    pub buyer_cash_account: Box<InterfaceAccount<'info, TokenAccount>>,

    /// INV-08: re-derived, so a substituted vault does not match.
    #[account(
        mut,
        seeds = [VAULT_SEED, quote.key().as_ref(), cash_mint.key().as_ref()],
        bump,
    )]
    pub cash_vault: Box<InterfaceAccount<'info, TokenAccount>>,

    /// The buyer's `PubkeyValidity` proof, already verified by the ZK ElGamal
    /// Proof program. Read-only and non-signer, like every proof context.
    ///
    /// CHECK: validated in the handler — owner, proof type and length.
    pub pubkey_validity_proof_context: UncheckedAccount<'info>,

    pub token_program: Interface<'info, TokenInterface>,
    /// Required by `Reallocate`, which moves rent lamports for the extra space.
    pub system_program: Program<'info, System>,
}

/// Does this token account already carry the confidential-transfer extension?
///
/// Used to refuse a second preparation. Token-2022 would refuse the second
/// `ConfigureAccount` too, but a caller deserves to be told *which* step was
/// redundant, and this program should not need to reason about whether a
/// re-configure would reset a balance that already holds real tokens.
fn is_already_confidential(account: &AccountInfo) -> Result<bool> {
    let data = account.try_borrow_data()?;
    let Ok(state) = StateWithExtensions::<TokenAccountState>::unpack(&data) else {
        // A base-sized account does not unpack as extended state. That is the
        // expected shape here, and it is emphatically not "already configured".
        return Ok(false);
    };
    Ok(state.get_extension::<ConfidentialTransferAccount>().is_ok())
}

// One lifetime, not two: `read_proof_context` borrows the account for as long
// as the accounts struct lives, and Anchor 1.1.2's `Context` has exactly one
// lifetime parameter to tie those together with.
pub fn handle_prepare_confidential_escrow<'info>(
    ctx: Context<'info, PrepareConfidentialEscrow<'info>>,
    args: ConfidentialEscrowArgs,
) -> Result<()> {
    let now = Clock::get()?.unix_timestamp;

    // INV-07: never move the buyer's cash into a quote that can no longer
    // settle. Without this, a buyer could fund an escrow one second before
    // expiry and then be unable to do anything but reclaim it.
    require!(now < ctx.accounts.quote.expiry, VeilError::QuoteExpired);
    require!(args.escrow_amount > 0, VeilError::ZeroCashAmount);
    require!(
        !is_already_confidential(&ctx.accounts.cash_vault.to_account_info())?,
        VeilError::ConfidentialEscrowAlreadyPrepared
    );

    // The proof context must be vouched for by the ZK program. An account of
    // the right size that the ZK program does not own is just attacker bytes.
    {
        let _ = read_proof_context(
            &ctx.accounts.pubkey_validity_proof_context,
            PROOF_TYPE_PUBKEY_VALIDITY,
            PUBKEY_VALIDITY_CONTEXT_LEN,
        )?;
    }

    let quote_key = ctx.accounts.quote.key();
    let seller = ctx.accounts.quote.seller;
    let quote_id = ctx.accounts.quote.quote_id;
    let bump = ctx.accounts.quote.bump;
    let decimals = ctx.accounts.cash_mint.decimals;
    let token_program = ctx.accounts.token_program.key();
    let vault_key = ctx.accounts.cash_vault.key();
    let mint_key = ctx.accounts.cash_mint.key();

    // The vault's authority is this exact quote — never a global authority and
    // never a delegate (INV-14).
    let signer_seeds: &[&[&[u8]]] = &[&[QUOTE_SEED, seller.as_ref(), quote_id.as_ref(), &[bump]]];

    // ---- 1. Escrow the cash, publicly ------------------------------------
    //
    // The buyer signs for this leg themselves; it is an ordinary transfer out
    // of their own account. The cash mint carries no transfer hook by design —
    // the hook lives on the bond, confidentiality on the cash, and the two
    // never apply to the same mint (docs/ARCHITECTURE.md).
    token_interface::transfer_checked(
        CpiContext::new(
            token_program,
            TransferChecked {
                from: ctx.accounts.buyer_cash_account.to_account_info(),
                mint: ctx.accounts.cash_mint.to_account_info(),
                to: ctx.accounts.cash_vault.to_account_info(),
                authority: ctx.accounts.buyer.to_account_info(),
            },
        ),
        args.escrow_amount,
        decimals,
    )?;

    // ---- 2. Make room for the extension ----------------------------------
    //
    // Skipping this is the classic failure: `ConfigureAccount` returns
    // `InvalidAccountData` against a base-sized account, with nothing to say
    // that the cause is a missing 286 bytes.
    let realloc_ix = spl_token_2022_interface::instruction::reallocate(
        &token_program,
        &vault_key,
        &ctx.accounts.buyer.key(),
        &quote_key,
        &[],
        &[ExtensionType::ConfidentialTransferAccount],
    )
    .map_err(|_| error!(VeilError::TokenCpiFailed))?;
    anchor_lang::solana_program::program::invoke_signed(
        &realloc_ix,
        &[
            ctx.accounts.cash_vault.to_account_info(),
            ctx.accounts.buyer.to_account_info(),
            ctx.accounts.system_program.to_account_info(),
            ctx.accounts.quote.to_account_info(),
            ctx.accounts.token_program.to_account_info(),
        ],
        signer_seeds,
    )
    .map_err(|_| error!(VeilError::ConfidentialEscrowFailed))?;

    // ---- 3. Bind the buyer's ElGamal key ---------------------------------
    let configure_ix = ct_instruction::inner_configure_account(
        &token_program,
        &vault_key,
        &mint_key,
        &bytemuck::cast(args.decryptable_zero_balance),
        args.maximum_pending_balance_credit_counter,
        &quote_key,
        &[],
        ProofLocation::ContextStateAccount(&ctx.accounts.pubkey_validity_proof_context.key()),
    )
    .map_err(|_| error!(VeilError::TokenCpiFailed))?;
    anchor_lang::solana_program::program::invoke_signed(
        &configure_ix,
        &[
            ctx.accounts.cash_vault.to_account_info(),
            ctx.accounts.cash_mint.to_account_info(),
            ctx.accounts.pubkey_validity_proof_context.to_account_info(),
            ctx.accounts.quote.to_account_info(),
            ctx.accounts.token_program.to_account_info(),
        ],
        signer_seeds,
    )
    .map_err(|_| error!(VeilError::ConfidentialEscrowFailed))?;

    // ---- 4. Public balance -> pending confidential balance ---------------
    let deposit_ix = ct_instruction::deposit(
        &token_program,
        &vault_key,
        &mint_key,
        args.escrow_amount,
        decimals,
        &quote_key,
        &[],
    )
    .map_err(|_| error!(VeilError::TokenCpiFailed))?;
    anchor_lang::solana_program::program::invoke_signed(
        &deposit_ix,
        &[
            ctx.accounts.cash_vault.to_account_info(),
            ctx.accounts.cash_mint.to_account_info(),
            ctx.accounts.quote.to_account_info(),
            ctx.accounts.token_program.to_account_info(),
        ],
        signer_seeds,
    )
    .map_err(|_| error!(VeilError::ConfidentialEscrowFailed))?;

    // ---- 5. Pending -> available -----------------------------------------
    //
    // Until this runs the balance is not spendable, so a vault left at step 4
    // would fail settlement with a range-proof error rather than anything that
    // names the real cause.
    let apply_ix = ct_instruction::inner_apply_pending_balance(
        &token_program,
        &vault_key,
        EXPECTED_PENDING_BALANCE_CREDIT_COUNTER,
        &bytemuck::cast(args.new_decryptable_available_balance),
        &quote_key,
        &[],
    )
    .map_err(|_| error!(VeilError::TokenCpiFailed))?;
    anchor_lang::solana_program::program::invoke_signed(
        &apply_ix,
        &[
            ctx.accounts.cash_vault.to_account_info(),
            ctx.accounts.quote.to_account_info(),
            ctx.accounts.token_program.to_account_info(),
        ],
        signer_seeds,
    )
    .map_err(|_| error!(VeilError::ConfidentialEscrowFailed))?;

    // `escrow_amount` is in the event because it is already public — `Deposit`
    // put it in the transaction in the clear. The *price* is not here, and must
    // never be: it lives only in `quote.cash_commitment`.
    emit!(ConfidentialEscrowPrepared {
        quote: quote_key,
        buyer: ctx.accounts.buyer.key(),
        cash_mint: mint_key,
        cash_vault: vault_key,
        escrow_amount: args.escrow_amount,
        prepared_at: now,
    });

    Ok(())
}

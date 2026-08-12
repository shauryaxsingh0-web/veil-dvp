//! Confidential settlement: public bond leg, confidential cash leg, one
//! instruction, one atomic outcome.
//!
//! ## How this differs from `settle_public`
//!
//! Leg 1 (the bond) is byte-for-byte the same path, hook and all. Leg 2 (the
//! cash) is a Token-2022 **confidential transfer** that consumes three
//! pre-verified proof-context accounts instead of moving a public `u64`.
//!
//! ## The custody split this implements
//!
//! Decided and proven in `docs/PRIVACY_MODEL.md`:
//!
//! * the **quote PDA** is the cash vault's token authority — this program signs
//!   for it, and no delegate is ever granted (INV-14);
//! * the **buyer** holds the vault's ElGamal and AES keys and generates the
//!   proofs — this program never sees, holds or stores secret key material;
//! * the **seller** holds the destination account's keys.
//!
//! So the program can *move* the cash without being able to *read* it, and the
//! buyer can *read* it without being able to move it alone. Both halves were
//! demonstrated against a real validator before this instruction was written.
//!
//! ## Exact payment binding (INV-22)
//!
//! The three standard transfer proofs establish that the transfer is *well
//! formed* — the sender owns the balance, the ciphertexts are valid under all
//! three keys, no value is created — but **none of them says how much was
//! sent**. A fourth, `CiphertextCiphertextEquality`, closes that: it ties
//! `quote.cash_commitment` (immutable, inside the signed terms hash) to the
//! destination ciphertext of the transfer actually being submitted. See
//! `crate::confidential_binding` and `docs/INV22_DESIGN.md`.
//!
//! Without it a buyer could settle a confidential quote by underpaying, and only
//! the seller's own later decryption would reveal it.

use anchor_lang::prelude::*;
use anchor_spl::token_interface::{Mint, TokenAccount, TokenInterface};
use spl_token_2022_interface::extension::{
    confidential_transfer::{instruction as ct_instruction, ConfidentialTransferAccount},
    BaseStateWithExtensions, StateWithExtensions,
};
use spl_token_2022_interface::state::Account as TokenAccountState;
use spl_token_confidential_transfer_proof_extraction::instruction::ProofLocation;

use crate::confidential_binding::{verify_amount_binding, AmountBinding};
use crate::constants::*;
use crate::error::VeilError;
use crate::events::ConfidentialSettlementExecuted;
use crate::math;
use crate::state::{compute_terms_hash, Config, Quote, QuoteStatus, SettlementMode, TermsInput};

/// Ciphertexts the buyer computed off chain and must hand to Token-2022.
///
/// None of this is secret: they are ciphertexts, and they are already public the
/// moment the transaction is broadcast. The *plaintext* never appears.
#[derive(AnchorSerialize, AnchorDeserialize, Clone, Debug)]
pub struct ConfidentialTransferArgs {
    /// The vault's new AES-encrypted available balance after the transfer.
    pub new_source_decryptable_available_balance: [u8; 36],
    /// Low 16 bits of the transfer amount, encrypted under the auditor key.
    pub transfer_amount_auditor_ciphertext_lo: [u8; 64],
    /// High 32 bits, likewise.
    pub transfer_amount_auditor_ciphertext_hi: [u8; 64],
}

/// The ZK ElGamal Proof program. Proof contexts must be owned by it, or they
/// are just attacker-controlled bytes. Taken from `solana-sdk-ids` rather than
/// written out here, for the same reason the Ed25519 program id is in `rfq.rs`.
pub use solana_sdk_ids::zk_elgamal_proof_program::ID as ZK_ELGAMAL_PROOF_PROGRAM_ID;

/// `ProofContextState` layout: authority (32) ‖ proof_type (1) ‖ context.
const CONTEXT_AUTHORITY_LEN: usize = 32;
const PROOF_TYPE_OFFSET: usize = CONTEXT_AUTHORITY_LEN;
pub(crate) const CONTEXT_BODY_OFFSET: usize = CONTEXT_AUTHORITY_LEN + 1;

/// `ProofType` discriminants, from `solana_zk_sdk`. Named rather than inlined so
/// a reader can check them against the SDK without decoding a magic number.
pub(crate) const PROOF_TYPE_ZERO_CIPHERTEXT: u8 = 1;
pub(crate) const PROOF_TYPE_CIPHERTEXT_COMMITMENT_EQUALITY: u8 = 3;
pub(crate) const PROOF_TYPE_PUBKEY_VALIDITY: u8 = 4;
pub(crate) const PROOF_TYPE_BATCHED_RANGE_PROOF_U64: u8 = 6;
const PROOF_TYPE_BATCHED_RANGE_PROOF_U128: u8 = 7;
const PROOF_TYPE_BATCHED_GROUPED_CIPHERTEXT_3_HANDLES_VALIDITY: u8 = 12;

/// Byte lengths, checked so a truncated account cannot be read past its end.
pub(crate) const EQUALITY_CONTEXT_LEN: usize = CONTEXT_BODY_OFFSET + 32 + 64 + 32; // 161
const VALIDITY_CONTEXT_LEN: usize = CONTEXT_BODY_OFFSET + 32 * 3 + 128 * 2; // 385
/// `BatchedRangeProofContext` is shared by the U64, U128 and U256 variants —
/// eight commitments and eight bit lengths — so one constant covers all three.
pub(crate) const RANGE_CONTEXT_LEN: usize = CONTEXT_BODY_OFFSET + 32 * 8 + 8; // 297
/// `PubkeyValidityProofContext` is a single ElGamal public key.
pub(crate) const PUBKEY_VALIDITY_CONTEXT_LEN: usize = CONTEXT_BODY_OFFSET + 32; // 65
/// `ZeroCiphertextProofContext` is `pubkey(32) ‖ ciphertext(64)`.
pub(crate) const ZERO_CIPHERTEXT_CONTEXT_LEN: usize = CONTEXT_BODY_OFFSET + 32 + 64; // 129

#[derive(Accounts)]
pub struct SettleConfidential<'info> {
    /// The buyer. Settlement is the buyer taking delivery, so the buyer
    /// authorises it — and the buyer is also the only party who could have
    /// produced the proofs.
    #[account(mut)]
    pub settler: Signer<'info>,

    #[account(
        mut,
        seeds = [CONFIG_SEED],
        bump = config.bump,
        constraint = !config.paused @ VeilError::ProtocolPaused,
    )]
    pub config: Box<Account<'info, Config>>,

    #[account(
        mut,
        seeds = [QUOTE_SEED, quote.seller.as_ref(), quote.quote_id.as_ref()],
        bump = quote.bump,                                          // INV-11
        // INV-06: only an accepted quote settles, and settlement sets a
        // terminal status, so a replay finds the wrong status and fails.
        constraint = quote.status == QuoteStatus::Accepted @ VeilError::InvalidQuoteStatus,
        // INV-04
        constraint = quote.buyer == settler.key() @ VeilError::NotBuyer,
        constraint = quote.settlement_mode == SettlementMode::ConfidentialCash
            @ VeilError::WrongSettlementMode,
    )]
    pub quote: Box<Account<'info, Quote>>,

    #[account(constraint = bond_mint.key() == quote.bond_mint @ VeilError::MintMismatch)]
    pub bond_mint: Box<InterfaceAccount<'info, Mint>>,
    #[account(constraint = cash_mint.key() == quote.cash_mint @ VeilError::MintMismatch)]
    pub cash_mint: Box<InterfaceAccount<'info, Mint>>,

    /// INV-08: a substituted vault does not match the derivation.
    #[account(
        mut,
        seeds = [VAULT_SEED, quote.key().as_ref(), bond_mint.key().as_ref()],
        bump,
        constraint = bond_vault.amount >= quote.bond_amount @ VeilError::VaultUnderfunded,
    )]
    pub bond_vault: Box<InterfaceAccount<'info, TokenAccount>>,

    /// The confidential source. Its *public* balance says nothing about what it
    /// can pay, so there is deliberately no `amount` constraint here — the range
    /// proof is what establishes sufficiency, and Token-2022 checks it.
    #[account(
        mut,
        seeds = [VAULT_SEED, quote.key().as_ref(), cash_mint.key().as_ref()],
        bump,
    )]
    pub cash_vault: Box<InterfaceAccount<'info, TokenAccount>>,

    /// INV-09: delivery can only land in an account owned by the buyer.
    #[account(
        mut,
        constraint = buyer_bond_account.mint == quote.bond_mint @ VeilError::MintMismatch,
        constraint = buyer_bond_account.owner == quote.buyer
            @ VeilError::TokenAccountOwnerMismatch,
    )]
    pub buyer_bond_account: Box<InterfaceAccount<'info, TokenAccount>>,

    /// INV-09: payment can only land in an account owned by the seller.
    #[account(
        mut,
        constraint = seller_cash_account.mint == quote.cash_mint @ VeilError::MintMismatch,
        constraint = seller_cash_account.owner == quote.seller
            @ VeilError::TokenAccountOwnerMismatch,
    )]
    pub seller_cash_account: Box<InterfaceAccount<'info, TokenAccount>>,

    pub token_program: Interface<'info, TokenInterface>,

    /// CHECK: validated in the handler — owner, proof type, length, and that the
    /// proof is bound to THIS source account's ElGamal key.
    pub equality_proof_context: UncheckedAccount<'info>,
    /// CHECK: as above, plus bound to this destination's ElGamal key.
    pub ciphertext_validity_proof_context: UncheckedAccount<'info>,
    /// CHECK: as above.
    pub range_proof_context: UncheckedAccount<'info>,

    /// INV-22. Read-only and non-signer, like every other proof context.
    ///
    /// CHECK: validated in the handler — owner, proof type, length, both
    /// ElGamal keys, that its first ciphertext is THIS quote's immutable
    /// `cash_commitment`, and that its second ciphertext is the destination
    /// ciphertext of the transfer actually being submitted.
    pub amount_equality_proof_context: UncheckedAccount<'info>,
}

/// Read a proof-context account after checking it is what it claims to be.
///
/// Returns the context body (everything after authority ‖ proof_type).
///
/// Without this, any account of the right size could be passed: the whole point
/// of a context account is that the ZK program vouched for it, and that is only
/// true if the ZK program *owns* it.
pub(crate) fn read_proof_context<'a>(
    account: &'a UncheckedAccount<'a>,
    expected_type: u8,
    expected_len: usize,
) -> Result<std::cell::Ref<'a, [u8]>> {
    require_keys_eq!(
        *account.owner,
        ZK_ELGAMAL_PROOF_PROGRAM_ID,
        VeilError::InvalidProofContextOwner
    );
    let data = account.try_borrow_data()?;
    require!(
        data.len() >= expected_len,
        VeilError::InvalidProofContextLength
    );
    require!(
        data[PROOF_TYPE_OFFSET] == expected_type,
        VeilError::InvalidProofContextType
    );
    Ok(std::cell::Ref::map(data, |d| &d[CONTEXT_BODY_OFFSET..]))
}

/// The ElGamal public key a confidential token account records.
fn elgamal_pubkey_of(account: &AccountInfo) -> Result<[u8; 32]> {
    let data = account.try_borrow_data()?;
    let state = StateWithExtensions::<TokenAccountState>::unpack(&data)
        .map_err(|_| error!(VeilError::NotAConfidentialAccount))?;
    let ext = state
        .get_extension::<ConfidentialTransferAccount>()
        .map_err(|_| error!(VeilError::NotAConfidentialAccount))?;
    Ok(bytemuck::cast(ext.elgamal_pubkey))
}

pub fn handle_settle_confidential<'info>(
    ctx: Context<'info, SettleConfidential<'info>>,
    args: ConfidentialTransferArgs,
) -> Result<()> {
    let now = Clock::get()?.unix_timestamp;
    let quote = &ctx.accounts.quote;

    // INV-07: expired quotes never settle. Exclusive boundary.
    require!(now < quote.expiry, VeilError::QuoteExpired);

    // ---- INV-03: re-derive the terms from the accounts actually supplied ---
    let recomputed = compute_terms_hash(&TermsInput {
        program_id: &crate::ID,
        cluster_domain: &ctx.accounts.config.cluster_domain,
        quote_id: &quote.quote_id,
        seller: &quote.seller,
        buyer: &quote.buyer,
        bond_mint: &ctx.accounts.bond_mint.key(),
        cash_mint: &ctx.accounts.cash_mint.key(),
        bond_amount: quote.bond_amount,
        cash_amount: quote.cash_amount,
        cash_commitment: &quote.cash_commitment,
        expiry: quote.expiry,
        settlement_mode: quote.settlement_mode,
    });
    require!(recomputed == quote.terms_hash, VeilError::TermsHashMismatch);

    // ================= INV-12: bind every proof to THIS transfer =============
    //
    // Token-2022 re-checks all of this itself. Doing it here as well is not
    // redundant ceremony: it means a mismatch fails with a Veil error that names
    // which proof was wrong, and it keeps the binding explicit at the one place
    // a reader looks to understand what a Veil settlement guarantees.
    let source_key = elgamal_pubkey_of(&ctx.accounts.cash_vault.to_account_info())?;
    let destination_key = elgamal_pubkey_of(&ctx.accounts.seller_cash_account.to_account_info())?;

    {
        // Equality proof context: pubkey ‖ ciphertext ‖ commitment.
        // Its `pubkey` must be the SOURCE's ElGamal key, or the proof is about
        // somebody else's balance.
        let body = read_proof_context(
            &ctx.accounts.equality_proof_context,
            PROOF_TYPE_CIPHERTEXT_COMMITMENT_EQUALITY,
            EQUALITY_CONTEXT_LEN,
        )?;
        require!(
            body[0..32] == source_key,
            VeilError::ProofContextSourceMismatch
        );
    }
    {
        // Validity proof context: first ‖ second ‖ third pubkey, then the two
        // grouped ciphertexts. First is the source, second the destination.
        // Checking `second` is what stops a proof built for a different
        // recipient from being replayed into this settlement.
        let body = read_proof_context(
            &ctx.accounts.ciphertext_validity_proof_context,
            PROOF_TYPE_BATCHED_GROUPED_CIPHERTEXT_3_HANDLES_VALIDITY,
            VALIDITY_CONTEXT_LEN,
        )?;
        require!(
            body[0..32] == source_key,
            VeilError::ProofContextSourceMismatch
        );
        require!(
            body[32..64] == destination_key,
            VeilError::ProofContextDestinationMismatch
        );

        // ---- INV-22: the amount actually transferred is the amount agreed ---
        //
        // The three proofs above establish the transfer is WELL FORMED. None of
        // them says how much was sent. This is the check that makes the
        // confidential leg delivery-versus-payment rather than
        // delivery-versus-something.
        let equality_data = ctx
            .accounts
            .amount_equality_proof_context
            .try_borrow_data()?;
        verify_amount_binding(&AmountBinding {
            equality_owner: ctx.accounts.amount_equality_proof_context.owner,
            equality_data: &equality_data,
            validity_body: &body,
            vault_elgamal_pubkey: &source_key,
            destination_elgamal_pubkey: &destination_key,
            cash_commitment: &ctx.accounts.quote.cash_commitment,
            proof_program: &ZK_ELGAMAL_PROOF_PROGRAM_ID,
        })?;
    }
    {
        // Range proof: bounds the amounts. It carries no key to bind to, so
        // ownership, type and length are all Veil can check. Token-2022 ties it
        // to the other two.
        let _ = read_proof_context(
            &ctx.accounts.range_proof_context,
            PROOF_TYPE_BATCHED_RANGE_PROOF_U128,
            RANGE_CONTEXT_LEN,
        )?;
    }
    // ========================================================================

    let seller = quote.seller;
    let quote_id = quote.quote_id;
    let bump = quote.bump;
    let bond_amount = quote.bond_amount;
    let cash_commitment = quote.cash_commitment;
    let quote_key = quote.key();

    // The vaults' authority is the `Quote` PDA, so the program signs as that
    // exact quote — not as a global authority, and never as a delegate.
    let signer_seeds: &[&[&[u8]]] = &[&[QUOTE_SEED, seller.as_ref(), quote_id.as_ref(), &[bump]]];

    // ======================================================================
    // BOTH LEGS. ONE INSTRUCTION. (INV-01, INV-13)
    //
    // Leg 1 — delivery. Identical to the public path, hook included. If the
    // eligibility hook vetoes, this errors and the cash leg below never runs.
    // ======================================================================
    crate::token_cpi::transfer_checked_with_hook(
        &ctx.accounts.token_program.to_account_info(),
        &ctx.accounts.bond_vault.to_account_info(),
        &ctx.accounts.bond_mint.to_account_info(),
        &ctx.accounts.buyer_bond_account.to_account_info(),
        &ctx.accounts.quote.to_account_info(),
        bond_amount,
        ctx.accounts.bond_mint.decimals,
        ctx.remaining_accounts,
        signer_seeds,
    )?;

    // Leg 2 — payment, confidentially. If this returns Err for any reason —
    // a bad proof, an insufficient confidential balance, a closed context —
    // leg 1 is never committed. Not reversed: never committed.
    let transfer_ix = ct_instruction::inner_transfer(
        &ctx.accounts.token_program.key(),
        &ctx.accounts.cash_vault.key(),
        &ctx.accounts.cash_mint.key(),
        &ctx.accounts.seller_cash_account.key(),
        &bytemuck::cast(args.new_source_decryptable_available_balance),
        &bytemuck::cast(args.transfer_amount_auditor_ciphertext_lo),
        &bytemuck::cast(args.transfer_amount_auditor_ciphertext_hi),
        &ctx.accounts.quote.key(),
        &[],
        ProofLocation::ContextStateAccount(&ctx.accounts.equality_proof_context.key()),
        ProofLocation::ContextStateAccount(&ctx.accounts.ciphertext_validity_proof_context.key()),
        ProofLocation::ContextStateAccount(&ctx.accounts.range_proof_context.key()),
    )
    .map_err(|_| error!(VeilError::TokenCpiFailed))?;

    anchor_lang::solana_program::program::invoke_signed(
        &transfer_ix,
        &[
            ctx.accounts.cash_vault.to_account_info(),
            ctx.accounts.cash_mint.to_account_info(),
            ctx.accounts.seller_cash_account.to_account_info(),
            ctx.accounts.equality_proof_context.to_account_info(),
            ctx.accounts
                .ciphertext_validity_proof_context
                .to_account_info(),
            ctx.accounts.range_proof_context.to_account_info(),
            ctx.accounts.quote.to_account_info(),
            ctx.accounts.token_program.to_account_info(),
        ],
        signer_seeds,
    )
    .map_err(|_| error!(VeilError::ConfidentialTransferFailed))?;
    // ======================================================================

    let quote = &mut ctx.accounts.quote;
    quote.status = QuoteStatus::Settled; // INV-06: terminal

    let config = &mut ctx.accounts.config;
    config.quotes_settled = math::add(config.quotes_settled, 1)?; // INV-10

    // The event carries the COMMITMENT, never the amount. Emitting the cash
    // amount here would hand back exactly what the confidential leg exists to
    // hide — and events are as public as any other transaction data.
    emit!(ConfidentialSettlementExecuted {
        quote: quote_key,
        seller,
        buyer: ctx.accounts.settler.key(),
        bond_mint: ctx.accounts.bond_mint.key(),
        cash_mint: ctx.accounts.cash_mint.key(),
        bond_amount,
        cash_commitment,
        settled_at: now,
        terms_hash: recomputed,
    });

    Ok(())
}

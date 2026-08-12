//! The standard demo scenario, as a reusable fixture.
//!
//! Mirrors the demo story from the specification:
//!
//! - the dealer (seller) holds **100 mock bonds**
//! - the investor (buyer) holds **100,000 mock dollars**
//! - the quote is **100 bonds for 95,000 mock dollars**
//!
//! Every test in the suite starts from this state, so a failure is always about
//! the behaviour under test rather than about setup drift.

use anchor_lang::{
    prelude::Pubkey,
    solana_program::instruction::{AccountMeta, Instruction},
    system_program, InstructionData, ToAccountMetas,
};
use litesvm::types::FailedTransactionMetadata;
use solana_keypair::Keypair;
use solana_signer::Signer;

use veil_settlement::{
    constants::{CONFIG_SEED, QUARANTINE_SEED, QUOTE_SEED, VAULT_SEED},
    state::{Config, Quarantine, Quote, SettlementMode},
};

use crate::{token_2022_id, TestEnv, TEST_CLUSTER_DOMAIN};

/// Bond mint decimals — whole certificates only.
pub const BOND_DECIMALS: u8 = 0;
/// Cash mint decimals — the convention dollar stablecoins use.
pub const CASH_DECIMALS: u8 = 6;

/// The dealer's starting inventory: 100 bonds.
pub const SELLER_BONDS: u64 = 100;
/// The investor's starting cash: 100,000 mock dollars.
pub const BUYER_CASH: u64 = 100_000 * 1_000_000;

/// The quoted trade: 100 bonds for 95,000 mock dollars.
pub const QUOTE_BONDS: u64 = 100;
pub const QUOTE_CASH: u64 = 95_000 * 1_000_000;

/// Stand-in for the buyer's ElGamal commitment to the cash amount.
///
/// A real commitment is produced by the buyer's client from their vault ElGamal
/// key (see `docs/INV22_DESIGN.md`); `create_quote_confidential` only requires
/// it to be non-zero, and nothing in LiteSVM interprets it, so a fixed
/// recognisable pattern keeps these tests about the quote lifecycle rather than
/// about cryptography. The parts that *do* interpret it are tested against a
/// real validator.
pub const DEMO_CASH_COMMITMENT: [u8; 64] = [0x5Au8; 64];

/// One hour, comfortably inside the protocol's TTL bounds.
pub const DEFAULT_TTL: i64 = 3_600;

pub type TxResult = Result<(), Box<FailedTransactionMetadata>>;

pub fn config_pda() -> Pubkey {
    Pubkey::find_program_address(&[CONFIG_SEED], &veil_settlement::ID).0
}

pub fn quote_pda(seller: &Pubkey, quote_id: &[u8; 32]) -> Pubkey {
    Pubkey::find_program_address(
        &[QUOTE_SEED, seller.as_ref(), quote_id.as_ref()],
        &veil_settlement::ID,
    )
    .0
}

pub fn vault_pda(quote: &Pubkey, mint: &Pubkey) -> Pubkey {
    Pubkey::find_program_address(
        &[VAULT_SEED, quote.as_ref(), mint.as_ref()],
        &veil_settlement::ID,
    )
    .0
}

pub fn quarantine_pda(mint: &Pubkey, beneficiary: &Pubkey) -> Pubkey {
    Pubkey::find_program_address(
        &[QUARANTINE_SEED, mint.as_ref(), beneficiary.as_ref()],
        &veil_settlement::ID,
    )
    .0
}

/// The quarantine's token account. Seeded with `VAULT_SEED` so the eligibility
/// hook recognises it as a settlement escrow.
pub fn quarantine_vault_pda(quarantine: &Pubkey, mint: &Pubkey) -> Pubkey {
    vault_pda(quarantine, mint)
}

/// A fully seeded delivery-versus-payment scenario.
pub struct Dvp {
    pub env: TestEnv,
    pub admin: Keypair,
    pub issuer: Keypair,
    pub seller: Keypair,
    pub buyer: Keypair,
    pub bond_mint: Pubkey,
    pub cash_mint: Pubkey,
    pub seller_bond: Pubkey,
    pub seller_cash: Pubkey,
    pub buyer_bond: Pubkey,
    pub buyer_cash: Pubkey,
    /// True when `bond_mint` carries the Token-2022 Transfer Hook extension.
    /// Drives whether the compliance accounts are appended to bond transfers.
    pub hook_enabled: bool,
}

impl Dvp {
    pub fn new() -> Self {
        Self::build(false)
    }

    /// The Milestone 2 fixture: identical to [`Dvp::new`] except the bond mint
    /// carries a real Transfer Hook extension, the registry and
    /// ExtraAccountMetaList exist, and seller and buyer are both approved.
    pub fn new_hooked() -> Self {
        Self::build(true)
    }

    fn build(hooked: bool) -> Self {
        let mut env = TestEnv::new();

        let admin = env.actor(100);
        let issuer = env.actor(100);
        let seller = env.actor(100);
        let buyer = env.actor(100);

        // Protocol config.
        env.send(&[initialize_config_ix(&admin.pubkey())], &admin, &[])
            .expect("initialize_config failed");

        // Mock assets. The bond either carries the transfer hook or does not;
        // everything downstream is identical, which is what makes the M1 suite
        // a genuine regression test for the M2 changes.
        let bond_mint = if hooked {
            env.create_mint_with_hook(
                &issuer,
                &issuer.pubkey(),
                BOND_DECIMALS,
                &eligibility_hook::ID,
            )
        } else {
            env.create_mint(&issuer, &issuer.pubkey(), BOND_DECIMALS)
        };
        let cash_mint = env.create_mint(&issuer, &issuer.pubkey(), CASH_DECIMALS);

        // Every party gets an account for both assets, so a test can always
        // assert that the *wrong* leg did not move.
        let seller_bond = env.create_ata(&seller, &seller.pubkey(), &bond_mint);
        let seller_cash = env.create_ata(&seller, &seller.pubkey(), &cash_mint);
        let buyer_bond = env.create_ata(&buyer, &buyer.pubkey(), &bond_mint);
        let buyer_cash = env.create_ata(&buyer, &buyer.pubkey(), &cash_mint);

        // The registry must exist before the first bond transfer, because
        // `mint_to` also invokes the hook.
        if hooked {
            env.send(
                &[
                    crate::hook::initialize_registry_ix(
                        &admin.pubkey(),
                        &bond_mint,
                        veil_settlement::ID,
                    ),
                    crate::hook::initialize_elam_ix(&admin.pubkey(), &bond_mint),
                ],
                &admin,
                &[],
            )
            .expect("registry / ELAM setup failed");

            for owner in [seller.pubkey(), buyer.pubkey()] {
                env.send(
                    &[crate::hook::approve_participant_ix(
                        &admin.pubkey(),
                        &bond_mint,
                        &owner,
                        eligibility_hook::constants::NO_EXPIRY,
                        *b"GB",
                    )],
                    &admin,
                    &[],
                )
                .expect("approve_participant failed");
            }
        }

        // NB: `mint_to` is not a transfer, so it does not invoke the hook.
        env.mint_to(&issuer, &bond_mint, &issuer, &seller_bond, SELLER_BONDS);
        env.mint_to(&issuer, &cash_mint, &issuer, &buyer_cash, BUYER_CASH);

        Self {
            env,
            admin,
            issuer,
            seller,
            buyer,
            bond_mint,
            cash_mint,
            seller_bond,
            seller_cash,
            buyer_bond,
            buyer_cash,
            hook_enabled: hooked,
        }
    }

    /// Compliance accounts for a bond transfer between two owners, or an empty
    /// list when the bond mint has no hook.
    pub fn bond_extras(
        &self,
        source_owner: &Pubkey,
        destination_owner: &Pubkey,
    ) -> Vec<AccountMeta> {
        if self.hook_enabled {
            crate::hook::transfer_extra_accounts(&self.bond_mint, source_owner, destination_owner)
        } else {
            Vec::new()
        }
    }

    pub fn quote_key(&self, quote_id: &[u8; 32]) -> Pubkey {
        quote_pda(&self.seller.pubkey(), quote_id)
    }

    pub fn bond_vault(&self, quote_id: &[u8; 32]) -> Pubkey {
        vault_pda(&self.quote_key(quote_id), &self.bond_mint)
    }

    pub fn cash_vault(&self, quote_id: &[u8; 32]) -> Pubkey {
        vault_pda(&self.quote_key(quote_id), &self.cash_mint)
    }

    /// Snapshot of every balance that settlement is allowed to touch.
    ///
    /// Tests compare whole snapshots rather than individual balances, which is
    /// how a rollback test can assert "*nothing* moved" instead of "the two
    /// things I remembered to check did not move" (INV-13).
    pub fn snapshot(&self, quote_id: &[u8; 32]) -> Balances {
        Balances {
            seller_bond: self.env.balance(&self.seller_bond),
            seller_cash: self.env.balance(&self.seller_cash),
            buyer_bond: self.env.balance(&self.buyer_bond),
            buyer_cash: self.env.balance(&self.buyer_cash),
            bond_vault: self.env.balance_opt(&self.bond_vault(quote_id)),
            cash_vault: self.env.balance_opt(&self.cash_vault(quote_id)),
        }
    }

    pub fn read_quote(&self, quote_id: &[u8; 32]) -> Quote {
        use anchor_lang::AccountDeserialize;
        let key = self.quote_key(quote_id);
        let acct = self
            .env
            .svm
            .get_account(&key)
            .unwrap_or_else(|| panic!("quote {key} does not exist"));
        let mut data: &[u8] = &acct.data;
        Quote::try_deserialize(&mut data).expect("quote failed to deserialize")
    }

    /// Read the hook's registry for the bond mint.
    pub fn read_registry(&self) -> eligibility_hook::state::Registry {
        use anchor_lang::AccountDeserialize;
        let key = crate::hook::registry_pda(&self.bond_mint);
        let acct = self
            .env
            .svm
            .get_account(&key)
            .expect("registry does not exist — fixture is not hook-enabled");
        let mut data: &[u8] = &acct.data;
        eligibility_hook::state::Registry::try_deserialize(&mut data).expect("registry decode")
    }

    /// Read a participant record, or `None` if it was never created.
    pub fn read_participant(&self, owner: &Pubkey) -> Option<eligibility_hook::state::Participant> {
        use anchor_lang::AccountDeserialize;
        let registry = crate::hook::registry_pda(&self.bond_mint);
        let key = crate::hook::participant_pda(&registry, owner);
        let acct = self.env.svm.get_account(&key)?;
        if acct.owner != eligibility_hook::ID {
            return None;
        }
        let mut data: &[u8] = &acct.data;
        eligibility_hook::state::Participant::try_deserialize(&mut data).ok()
    }

    /// Admin approves a wallet for the bond mint.
    pub fn approve(&mut self, owner: &Pubkey, expiry: i64) -> TxResult {
        let ix = crate::hook::approve_participant_ix(
            &self.admin.pubkey(),
            &self.bond_mint,
            owner,
            expiry,
            *b"GB",
        );
        let admin = self.admin.insecure_clone();
        self.env.send(&[ix], &admin, &[])
    }

    /// Admin revokes a wallet for the bond mint.
    pub fn revoke(&mut self, owner: &Pubkey) -> TxResult {
        let ix = crate::hook::revoke_participant_ix(&self.admin.pubkey(), &self.bond_mint, owner);
        let admin = self.admin.insecure_clone();
        self.env.send(&[ix], &admin, &[])
    }

    pub fn read_quarantine(&self, mint: &Pubkey, beneficiary: &Pubkey) -> Option<Quarantine> {
        use anchor_lang::AccountDeserialize;
        let key = quarantine_pda(mint, beneficiary);
        let acct = self.env.svm.get_account(&key)?;
        if acct.owner != veil_settlement::ID {
            return None;
        }
        let mut data: &[u8] = &acct.data;
        Quarantine::try_deserialize(&mut data).ok()
    }

    /// Balance held in quarantine for `(mint, beneficiary)`, if any.
    pub fn quarantined_balance(&self, mint: &Pubkey, beneficiary: &Pubkey) -> Option<u64> {
        let q = quarantine_pda(mint, beneficiary);
        self.env.balance_opt(&quarantine_vault_pda(&q, mint))
    }

    pub fn expire(&mut self, quote_id: [u8; 32]) -> TxResult {
        let cranker = self.env.actor(1);
        let ix = expire_quote_ix(&cranker.pubkey(), &self.quote_key(&quote_id));
        self.env.send(&[ix], &cranker, &[])
    }

    /// Seller reclaims the bond vault.
    pub fn reclaim_bond(&mut self, quote_id: [u8; 32]) -> TxResult {
        let ix = reclaim_escrow_ix(
            &self.seller.pubkey(),
            &self.quote_key(&quote_id),
            &self.bond_mint,
            &self.seller_bond,
            self.bond_extras(&self.quote_key(&quote_id), &self.seller.pubkey()),
        );
        let seller = self.seller.insecure_clone();
        self.env.send(&[ix], &seller, &[])
    }

    /// Buyer reclaims the cash vault. The cash mint has no hook.
    pub fn reclaim_cash(&mut self, quote_id: [u8; 32]) -> TxResult {
        let ix = reclaim_escrow_ix(
            &self.buyer.pubkey(),
            &self.quote_key(&quote_id),
            &self.cash_mint,
            &self.buyer_cash,
            Vec::new(),
        );
        let buyer = self.buyer.insecure_clone();
        self.env.send(&[ix], &buyer, &[])
    }

    /// Admin quarantines the bond vault for the seller.
    pub fn quarantine_bond(&mut self, quote_id: [u8; 32]) -> TxResult {
        let quote = self.quote_key(&quote_id);
        let beneficiary = self.seller.pubkey();
        let q = quarantine_pda(&self.bond_mint, &beneficiary);
        let ix = quarantine_escrow_ix(
            &self.admin.pubkey(),
            &quote,
            &self.bond_mint,
            &beneficiary,
            self.bond_extras(&quote, &q),
        );
        let admin = self.admin.insecure_clone();
        self.env.send(&[ix], &admin, &[])
    }

    /// Seller releases their quarantined bonds.
    pub fn release_bond_quarantine(&mut self) -> TxResult {
        let beneficiary = self.seller.pubkey();
        let q = quarantine_pda(&self.bond_mint, &beneficiary);
        let ix = release_quarantine_ix(
            &beneficiary,
            &self.bond_mint,
            &self.seller_bond,
            self.bond_extras(&q, &beneficiary),
        );
        let seller = self.seller.insecure_clone();
        self.env.send(&[ix], &seller, &[])
    }

    pub fn close(&mut self, quote_id: [u8; 32]) -> TxResult {
        let ix = close_quote_ix(
            &self.seller.pubkey(),
            &self.quote_key(&quote_id),
            &self.bond_mint,
            &self.cash_mint,
        );
        let seller = self.seller.insecure_clone();
        self.env.send(&[ix], &seller, &[])
    }

    pub fn quote_exists(&self, quote_id: [u8; 32]) -> bool {
        self.env
            .svm
            .get_account(&self.quote_key(&quote_id))
            .is_some_and(|a| !a.data.is_empty())
    }

    /// The terms hash for the standard demo quote.
    pub fn demo_terms_hash(&self, quote_id: &[u8; 32], expiry: i64) -> [u8; 32] {
        crate::rfq::terms_hash(
            quote_id,
            &self.seller.pubkey(),
            &self.buyer.pubkey(),
            &self.bond_mint,
            &self.cash_mint,
            QUOTE_BONDS,
            QUOTE_CASH,
            expiry,
            &TEST_CLUSTER_DOMAIN,
        )
    }

    /// Create a quote via the signed-RFQ path with a canonical signature.
    pub fn create_quote_signed(&mut self, quote_id: [u8; 32]) -> TxResult {
        let expiry = self.env.now() + DEFAULT_TTL;
        let hash = self.demo_terms_hash(&quote_id, expiry);
        let seller = self.seller.insecure_clone();
        let verify = crate::rfq::ed25519_verify_ix(&seller, &hash);
        let create = crate::rfq::create_quote_signed_ix(
            &seller.pubkey(),
            &self.bond_mint,
            &self.cash_mint,
            &self.seller_bond,
            quote_id,
            self.buyer.pubkey(),
            QUOTE_BONDS,
            QUOTE_CASH,
            expiry,
            self.bond_extras(&seller.pubkey(), &quote_pda(&seller.pubkey(), &quote_id)),
        );
        self.env.send(&[verify, create], &seller, &[])
    }

    pub fn read_config(&self) -> Config {
        use anchor_lang::AccountDeserialize;
        let acct = self.env.svm.get_account(&config_pda()).expect("no config");
        let mut data: &[u8] = &acct.data;
        Config::try_deserialize(&mut data).expect("config failed to deserialize")
    }

    // -- High-level actions ------------------------------------------------

    pub fn create_quote(&mut self, quote_id: [u8; 32]) -> TxResult {
        let expiry = self.env.now() + DEFAULT_TTL;
        self.create_quote_with(
            quote_id,
            self.buyer.pubkey(),
            QUOTE_BONDS,
            QUOTE_CASH,
            expiry,
        )
    }

    pub fn create_quote_with(
        &mut self,
        quote_id: [u8; 32],
        buyer: Pubkey,
        bond_amount: u64,
        cash_amount: u64,
        expiry: i64,
    ) -> TxResult {
        let ix = create_quote_ix(
            &self.seller.pubkey(),
            &self.bond_mint,
            &self.cash_mint,
            &self.seller_bond,
            quote_id,
            buyer,
            bond_amount,
            cash_amount,
            expiry,
            self.bond_extras(
                &self.seller.pubkey(),
                &quote_pda(&self.seller.pubkey(), &quote_id),
            ),
        );
        let seller = self.seller.insecure_clone();
        self.env.send(&[ix], &seller, &[])
    }

    /// Create a **confidential-cash** quote on the standard demo terms.
    pub fn create_quote_confidential(&mut self, quote_id: [u8; 32]) -> TxResult {
        let expiry = self.env.now() + DEFAULT_TTL;
        self.create_quote_confidential_with(
            quote_id,
            self.buyer.pubkey(),
            QUOTE_BONDS,
            DEMO_CASH_COMMITMENT,
            expiry,
        )
    }

    pub fn create_quote_confidential_with(
        &mut self,
        quote_id: [u8; 32],
        buyer: Pubkey,
        bond_amount: u64,
        cash_commitment: [u8; 64],
        expiry: i64,
    ) -> TxResult {
        let ix = create_quote_confidential_ix(
            &self.seller.pubkey(),
            &self.bond_mint,
            &self.cash_mint,
            &self.seller_bond,
            quote_id,
            buyer,
            bond_amount,
            cash_commitment,
            expiry,
            self.bond_extras(
                &self.seller.pubkey(),
                &quote_pda(&self.seller.pubkey(), &quote_id),
            ),
        );
        let seller = self.seller.insecure_clone();
        self.env.send(&[ix], &seller, &[])
    }

    /// The terms hash for a confidential quote, recomputed independently of the
    /// program's own stored value.
    pub fn confidential_terms_hash(
        &self,
        quote_id: &[u8; 32],
        expiry: i64,
        cash_commitment: &[u8; 64],
    ) -> [u8; 32] {
        use veil_settlement::state::{compute_terms_hash, TermsInput};
        compute_terms_hash(&TermsInput {
            program_id: &veil_settlement::ID,
            cluster_domain: &TEST_CLUSTER_DOMAIN,
            quote_id,
            seller: &self.seller.pubkey(),
            buyer: &self.buyer.pubkey(),
            bond_mint: &self.bond_mint,
            cash_mint: &self.cash_mint,
            bond_amount: QUOTE_BONDS,
            // Zero: a confidential quote carries no plaintext amount at all.
            cash_amount: 0,
            cash_commitment,
            expiry,
            settlement_mode: SettlementMode::ConfidentialCash,
        })
    }

    pub fn accept_quote(&mut self, quote_id: [u8; 32]) -> TxResult {
        let ix = accept_quote_ix(
            &self.buyer.pubkey(),
            &self.quote_key(&quote_id),
            &self.cash_mint,
            &self.buyer_cash,
        );
        let buyer = self.buyer.insecure_clone();
        self.env.send(&[ix], &buyer, &[])
    }

    pub fn settle(&mut self, quote_id: [u8; 32]) -> TxResult {
        let ix = settle_public_ix(
            &self.buyer.pubkey(),
            &self.quote_key(&quote_id),
            &self.bond_mint,
            &self.cash_mint,
            &self.buyer_bond,
            &self.seller_cash,
            self.bond_extras(&self.quote_key(&quote_id), &self.buyer.pubkey()),
        );
        let buyer = self.buyer.insecure_clone();
        self.env.send(&[ix], &buyer, &[])
    }

    pub fn cancel(&mut self, quote_id: [u8; 32]) -> TxResult {
        let ix = cancel_quote_ix(
            &self.seller.pubkey(),
            &self.quote_key(&quote_id),
            &self.bond_mint,
            &self.seller_bond,
            self.bond_extras(&self.quote_key(&quote_id), &self.seller.pubkey()),
        );
        let seller = self.seller.insecure_clone();
        self.env.send(&[ix], &seller, &[])
    }
}

impl Default for Dvp {
    fn default() -> Self {
        Self::new()
    }
}

/// Every balance a settlement could legitimately move.
///
/// Vault balances are `Option` because a closed vault has no account at all —
/// which is itself the assertion for INV-14.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct Balances {
    pub seller_bond: u64,
    pub seller_cash: u64,
    pub buyer_bond: u64,
    pub buyer_cash: u64,
    pub bond_vault: Option<u64>,
    pub cash_vault: Option<u64>,
}

// -- Instruction builders --------------------------------------------------

pub fn initialize_config_ix(admin: &Pubkey) -> Instruction {
    Instruction::new_with_bytes(
        veil_settlement::ID,
        &veil_settlement::instruction::InitializeConfig {
            cluster_domain: TEST_CLUSTER_DOMAIN,
        }
        .data(),
        veil_settlement::accounts::InitializeConfig {
            admin: *admin,
            config: config_pda(),
            system_program: system_program::ID,
        }
        .to_account_metas(None),
    )
}

pub fn set_paused_ix(admin: &Pubkey, paused: bool) -> Instruction {
    Instruction::new_with_bytes(
        veil_settlement::ID,
        &veil_settlement::instruction::SetPaused { paused }.data(),
        veil_settlement::accounts::SetPaused {
            admin: *admin,
            config: config_pda(),
        }
        .to_account_metas(None),
    )
}

#[allow(clippy::too_many_arguments)]
pub fn create_quote_ix(
    seller: &Pubkey,
    bond_mint: &Pubkey,
    cash_mint: &Pubkey,
    seller_bond_account: &Pubkey,
    quote_id: [u8; 32],
    buyer: Pubkey,
    bond_amount: u64,
    cash_amount: u64,
    expiry: i64,
    extras: Vec<AccountMeta>,
) -> Instruction {
    let quote = quote_pda(seller, &quote_id);
    Instruction::new_with_bytes(
        veil_settlement::ID,
        &veil_settlement::instruction::CreateQuote {
            quote_id,
            buyer,
            bond_amount,
            cash_amount,
            expiry,
            settlement_mode: SettlementMode::Public,
        }
        .data(),
        veil_settlement::accounts::CreateQuote {
            seller: *seller,
            config: config_pda(),
            bond_mint: *bond_mint,
            cash_mint: *cash_mint,
            quote,
            seller_bond_account: *seller_bond_account,
            bond_vault: vault_pda(&quote, bond_mint),
            token_program: token_2022_id(),
            system_program: system_program::ID,
        }
        .to_account_metas(None)
        .into_iter()
        .chain(extras)
        .collect::<Vec<_>>(),
    )
}

/// The pending-credit cap Veil configures every cash vault with. Matches what
/// `spl-token-cli` uses, so a vault Veil made looks ordinary to other tooling.
pub const MAX_PENDING_BALANCE_CREDIT_COUNTER: u64 = 65_536;

/// `prepare_confidential_escrow`.
///
/// `pubkey_validity_proof_context` is a plain address here: whether it is a
/// genuine ZK-verified context is exactly what the program checks, so the
/// builder must be able to pass one that is not. The two AES ciphertexts are
/// likewise caller-supplied — the program cannot compute them, having no key.
#[allow(clippy::too_many_arguments)]
pub fn prepare_confidential_escrow_ix(
    buyer: &Pubkey,
    quote: &Pubkey,
    cash_mint: &Pubkey,
    buyer_cash_account: &Pubkey,
    pubkey_validity_proof_context: &Pubkey,
    escrow_amount: u64,
    decryptable_zero_balance: [u8; 36],
    new_decryptable_available_balance: [u8; 36],
) -> Instruction {
    Instruction::new_with_bytes(
        veil_settlement::ID,
        &veil_settlement::instruction::PrepareConfidentialEscrow {
            args: veil_settlement::instructions::ConfidentialEscrowArgs {
                escrow_amount,
                decryptable_zero_balance,
                maximum_pending_balance_credit_counter: MAX_PENDING_BALANCE_CREDIT_COUNTER,
                new_decryptable_available_balance,
            },
        }
        .data(),
        veil_settlement::accounts::PrepareConfidentialEscrow {
            buyer: *buyer,
            config: config_pda(),
            quote: *quote,
            cash_mint: *cash_mint,
            buyer_cash_account: *buyer_cash_account,
            cash_vault: vault_pda(quote, cash_mint),
            pubkey_validity_proof_context: *pubkey_validity_proof_context,
            token_program: token_2022_id(),
            system_program: system_program::ID,
        }
        .to_account_metas(None),
    )
}

/// `create_quote_confidential`. Same accounts as `create_quote` — it is the
/// same `CreateQuote` context — but the cash amount is replaced by a
/// commitment, and there is no `settlement_mode` argument because the
/// entrypoint fixes it.
#[allow(clippy::too_many_arguments)]
pub fn create_quote_confidential_ix(
    seller: &Pubkey,
    bond_mint: &Pubkey,
    cash_mint: &Pubkey,
    seller_bond_account: &Pubkey,
    quote_id: [u8; 32],
    buyer: Pubkey,
    bond_amount: u64,
    cash_commitment: [u8; 64],
    expiry: i64,
    extras: Vec<AccountMeta>,
) -> Instruction {
    let quote = quote_pda(seller, &quote_id);
    Instruction::new_with_bytes(
        veil_settlement::ID,
        &veil_settlement::instruction::CreateQuoteConfidential {
            quote_id,
            buyer,
            bond_amount,
            cash_commitment,
            expiry,
        }
        .data(),
        veil_settlement::accounts::CreateQuote {
            seller: *seller,
            config: config_pda(),
            bond_mint: *bond_mint,
            cash_mint: *cash_mint,
            quote,
            seller_bond_account: *seller_bond_account,
            bond_vault: vault_pda(&quote, bond_mint),
            token_program: token_2022_id(),
            system_program: system_program::ID,
        }
        .to_account_metas(None)
        .into_iter()
        .chain(extras)
        .collect::<Vec<_>>(),
    )
}

pub fn accept_quote_ix(
    buyer: &Pubkey,
    quote: &Pubkey,
    cash_mint: &Pubkey,
    buyer_cash_account: &Pubkey,
) -> Instruction {
    Instruction::new_with_bytes(
        veil_settlement::ID,
        &veil_settlement::instruction::AcceptQuote {}.data(),
        veil_settlement::accounts::AcceptQuote {
            buyer: *buyer,
            config: config_pda(),
            quote: *quote,
            cash_mint: *cash_mint,
            buyer_cash_account: *buyer_cash_account,
            cash_vault: vault_pda(quote, cash_mint),
            token_program: token_2022_id(),
            system_program: system_program::ID,
        }
        .to_account_metas(None),
    )
}

pub fn settle_public_ix(
    settler: &Pubkey,
    quote: &Pubkey,
    bond_mint: &Pubkey,
    cash_mint: &Pubkey,
    buyer_bond_account: &Pubkey,
    seller_cash_account: &Pubkey,
    extras: Vec<AccountMeta>,
) -> Instruction {
    Instruction::new_with_bytes(
        veil_settlement::ID,
        &veil_settlement::instruction::SettlePublic {}.data(),
        veil_settlement::accounts::SettlePublic {
            settler: *settler,
            config: config_pda(),
            quote: *quote,
            bond_mint: *bond_mint,
            cash_mint: *cash_mint,
            bond_vault: vault_pda(quote, bond_mint),
            cash_vault: vault_pda(quote, cash_mint),
            buyer_bond_account: *buyer_bond_account,
            seller_cash_account: *seller_cash_account,
            token_program: token_2022_id(),
        }
        .to_account_metas(None)
        .into_iter()
        .chain(extras)
        .collect::<Vec<_>>(),
    )
}

/// `settle_confidential`: the public bond leg and the confidential cash leg in
/// one instruction.
///
/// The four proof contexts are read-only and non-signer — measured, not
/// assumed, in `artifacts/m4-context-replay.json`. `extras` carries the bond
/// mint's transfer-hook accounts, exactly as `settle_public` does.
#[allow(clippy::too_many_arguments)]
pub fn settle_confidential_ix(
    settler: &Pubkey,
    quote: &Pubkey,
    bond_mint: &Pubkey,
    cash_mint: &Pubkey,
    buyer_bond_account: &Pubkey,
    seller_cash_account: &Pubkey,
    contexts: ProofContexts,
    args: veil_settlement::instructions::ConfidentialTransferArgs,
    extras: Vec<AccountMeta>,
) -> Instruction {
    Instruction::new_with_bytes(
        veil_settlement::ID,
        &veil_settlement::instruction::SettleConfidential { args }.data(),
        veil_settlement::accounts::SettleConfidential {
            settler: *settler,
            config: config_pda(),
            quote: *quote,
            bond_mint: *bond_mint,
            cash_mint: *cash_mint,
            bond_vault: vault_pda(quote, bond_mint),
            cash_vault: vault_pda(quote, cash_mint),
            buyer_bond_account: *buyer_bond_account,
            seller_cash_account: *seller_cash_account,
            token_program: token_2022_id(),
            equality_proof_context: contexts.equality,
            ciphertext_validity_proof_context: contexts.validity,
            range_proof_context: contexts.range,
            amount_equality_proof_context: contexts.amount_equality,
        }
        .to_account_metas(None)
        .into_iter()
        .chain(extras)
        .collect::<Vec<_>>(),
    )
}

/// `withdraw_confidential_escrow`: recover the buyer's unspent confidential
/// cash from a terminal quote, and leave the vault closable.
#[allow(clippy::too_many_arguments)]
pub fn withdraw_confidential_escrow_ix(
    buyer: &Pubkey,
    quote: &Pubkey,
    cash_mint: &Pubkey,
    destination: &Pubkey,
    contexts: WithdrawContexts,
    amount: u64,
    new_decryptable_available_balance: [u8; 36],
) -> Instruction {
    Instruction::new_with_bytes(
        veil_settlement::ID,
        &veil_settlement::instruction::WithdrawConfidentialEscrow {
            args: veil_settlement::instructions::ConfidentialWithdrawArgs {
                amount,
                new_decryptable_available_balance,
            },
        }
        .data(),
        veil_settlement::accounts::WithdrawConfidentialEscrow {
            buyer: *buyer,
            quote: *quote,
            cash_mint: *cash_mint,
            cash_vault: vault_pda(quote, cash_mint),
            destination: *destination,
            equality_proof_context: contexts.equality,
            range_proof_context: contexts.range,
            zero_balance_proof_context: contexts.zero_balance,
            token_program: token_2022_id(),
        }
        .to_account_metas(None),
    )
}

/// The three proof contexts a confidential withdrawal consumes.
#[derive(Clone, Copy, Debug)]
pub struct WithdrawContexts {
    /// `CiphertextCommitmentEquality` over the balance left behind.
    pub equality: Pubkey,
    /// `BatchedRangeProofU64` — solvency: the remainder is non-negative.
    pub range: Pubkey,
    /// `ZeroCiphertext` — the remainder is exactly zero, which is what makes
    /// the withdrawal total and the account closable.
    pub zero_balance: Pubkey,
}

/// The four proof-context accounts a confidential settlement consumes.
///
/// Grouped so a caller cannot transpose two of them by accident — they are all
/// the same type and three of the four are structurally interchangeable at the
/// call site.
#[derive(Clone, Copy, Debug)]
pub struct ProofContexts {
    /// `CiphertextCommitmentEquality` over the source's new balance.
    pub equality: Pubkey,
    /// `BatchedGroupedCiphertext3HandlesValidity` over the transfer amount.
    pub validity: Pubkey,
    /// `BatchedRangeProofU128` bounding the amounts.
    pub range: Pubkey,
    /// INV-22: `CiphertextCiphertextEquality` binding the quote's commitment to
    /// this transfer's destination ciphertext.
    pub amount_equality: Pubkey,
}

pub fn cancel_quote_ix(
    seller: &Pubkey,
    quote: &Pubkey,
    bond_mint: &Pubkey,
    seller_bond_account: &Pubkey,
    extras: Vec<AccountMeta>,
) -> Instruction {
    Instruction::new_with_bytes(
        veil_settlement::ID,
        &veil_settlement::instruction::CancelQuote {}.data(),
        veil_settlement::accounts::CancelQuote {
            seller: *seller,
            config: config_pda(),
            quote: *quote,
            bond_mint: *bond_mint,
            bond_vault: vault_pda(quote, bond_mint),
            seller_bond_account: *seller_bond_account,
            token_program: token_2022_id(),
        }
        .to_account_metas(None)
        .into_iter()
        .chain(extras)
        .collect::<Vec<_>>(),
    )
}

pub fn expire_quote_ix(cranker: &Pubkey, quote: &Pubkey) -> Instruction {
    Instruction::new_with_bytes(
        veil_settlement::ID,
        &veil_settlement::instruction::ExpireQuote {}.data(),
        veil_settlement::accounts::ExpireQuote {
            cranker: *cranker,
            quote: *quote,
        }
        .to_account_metas(None),
    )
}

pub fn reclaim_escrow_ix(
    claimant: &Pubkey,
    quote: &Pubkey,
    mint: &Pubkey,
    destination: &Pubkey,
    extras: Vec<AccountMeta>,
) -> Instruction {
    Instruction::new_with_bytes(
        veil_settlement::ID,
        &veil_settlement::instruction::ReclaimEscrow {}.data(),
        veil_settlement::accounts::ReclaimEscrow {
            claimant: *claimant,
            quote: *quote,
            mint: *mint,
            vault: vault_pda(quote, mint),
            destination: *destination,
            token_program: token_2022_id(),
        }
        .to_account_metas(None)
        .into_iter()
        .chain(extras)
        .collect::<Vec<_>>(),
    )
}

pub fn quarantine_escrow_ix(
    admin: &Pubkey,
    quote: &Pubkey,
    mint: &Pubkey,
    beneficiary: &Pubkey,
    extras: Vec<AccountMeta>,
) -> Instruction {
    let quarantine = quarantine_pda(mint, beneficiary);
    Instruction::new_with_bytes(
        veil_settlement::ID,
        &veil_settlement::instruction::QuarantineEscrow {
            beneficiary: *beneficiary,
        }
        .data(),
        veil_settlement::accounts::QuarantineEscrow {
            admin: *admin,
            config: config_pda(),
            quote: *quote,
            mint: *mint,
            vault: vault_pda(quote, mint),
            quarantine,
            quarantine_vault: quarantine_vault_pda(&quarantine, mint),
            token_program: token_2022_id(),
            system_program: system_program::ID,
        }
        .to_account_metas(None)
        .into_iter()
        .chain(extras)
        .collect::<Vec<_>>(),
    )
}

pub fn release_quarantine_ix(
    beneficiary: &Pubkey,
    mint: &Pubkey,
    destination: &Pubkey,
    extras: Vec<AccountMeta>,
) -> Instruction {
    let quarantine = quarantine_pda(mint, beneficiary);
    Instruction::new_with_bytes(
        veil_settlement::ID,
        &veil_settlement::instruction::ReleaseQuarantine {}.data(),
        veil_settlement::accounts::ReleaseQuarantine {
            beneficiary: *beneficiary,
            mint: *mint,
            quarantine,
            quarantine_vault: quarantine_vault_pda(&quarantine, mint),
            destination: *destination,
            token_program: token_2022_id(),
        }
        .to_account_metas(None)
        .into_iter()
        .chain(extras)
        .collect::<Vec<_>>(),
    )
}

pub fn close_quote_ix(
    seller: &Pubkey,
    quote: &Pubkey,
    bond_mint: &Pubkey,
    cash_mint: &Pubkey,
) -> Instruction {
    Instruction::new_with_bytes(
        veil_settlement::ID,
        &veil_settlement::instruction::CloseQuote {}.data(),
        veil_settlement::accounts::CloseQuote {
            seller: *seller,
            config: config_pda(),
            quote: *quote,
            bond_vault: vault_pda(quote, bond_mint),
            cash_vault: vault_pda(quote, cash_mint),
        }
        .to_account_metas(None),
    )
}

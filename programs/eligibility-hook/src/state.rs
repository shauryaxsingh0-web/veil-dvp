use anchor_lang::prelude::*;

use crate::constants::NO_EXPIRY;

/// Per-mint eligibility registry. PDA: `["registry", mint]`.
///
/// Scoped to a mint rather than global, so a second restricted asset gets its
/// own participant set. Eligibility for one security should never imply
/// eligibility for another.
#[account]
#[derive(InitSpace, Debug)]
pub struct Registry {
    pub version: u8,
    /// The mint whose transfers this registry governs.
    pub mint: Pubkey,
    /// The only key permitted to approve or revoke participants (INV-04).
    pub admin: Pubkey,
    /// The settlement program whose escrow vaults are recognised as legitimate
    /// intermediaries for this mint (INV-16).
    ///
    /// This is **not** a blanket permission for that program to move bonds
    /// anywhere. It only lets the hook recognise a token account as a vault
    /// when the account address equals
    /// `PDA(["vault", token_account.owner, mint], settlement_program)`. The
    /// counterparty on the other side of the transfer must still be an approved
    /// participant, so an escrow can never deliver to an unauthorised wallet.
    pub settlement_program: Pubkey,
    /// When true, every transfer of the mint is refused.
    pub paused: bool,
    pub approved_count: u64,
    pub revoked_count: u64,
    /// Canonical bump, stored at init (INV-11).
    pub bump: u8,
}

impl Registry {
    pub const SPACE: usize = 8 + Self::INIT_SPACE;
}

/// Eligibility status of a single demo wallet.
#[derive(AnchorSerialize, AnchorDeserialize, Clone, Copy, PartialEq, Eq, Debug, InitSpace)]
pub enum ParticipantStatus {
    /// Record exists but was never approved. Distinct from "no record at all"
    /// so that the registry can show a pending applicant.
    Pending,
    Approved,
    Revoked,
}

/// Per-wallet eligibility record. PDA: `["participant", registry, owner]`.
///
/// Revocation sets `status = Revoked` rather than closing the account. Deleting
/// the record would make a revoked wallet indistinguishable from one that was
/// never registered, and would destroy the audit trail.
#[account]
#[derive(InitSpace, Debug)]
pub struct Participant {
    pub version: u8,
    pub registry: Pubkey,
    pub owner: Pubkey,
    pub status: ParticipantStatus,
    /// Unix seconds, or `NO_EXPIRY` (0) for no expiry. Exclusive:
    /// `now >= expiry` is already expired.
    pub expiry: i64,
    /// Two-letter demo jurisdiction tag, e.g. `b"GB"`. Cosmetic — it is shown
    /// in the UI to make the registry look like something a real transfer agent
    /// would keep. It is **not** used in any eligibility decision.
    pub jurisdiction: [u8; 2],
    pub approved_at: i64,
    pub updated_at: i64,
    pub bump: u8,
}

impl Participant {
    pub const SPACE: usize = 8 + Self::INIT_SPACE;

    /// The single source of truth for "may this wallet hold the asset?".
    ///
    /// INV-05. Both the transfer hook and any read-only client check must go
    /// through this function, so the UI can never disagree with the chain about
    /// who is eligible.
    pub fn is_eligible_at(&self, now: i64) -> bool {
        if self.status != ParticipantStatus::Approved {
            return false;
        }
        if self.expiry != NO_EXPIRY && now >= self.expiry {
            return false;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn participant(status: ParticipantStatus, expiry: i64) -> Participant {
        Participant {
            version: 1,
            registry: Pubkey::new_unique(),
            owner: Pubkey::new_unique(),
            status,
            expiry,
            jurisdiction: *b"GB",
            approved_at: 1_000,
            updated_at: 1_000,
            bump: 255,
        }
    }

    #[test]
    fn approved_without_expiry_is_always_eligible() {
        let p = participant(ParticipantStatus::Approved, NO_EXPIRY);
        assert!(p.is_eligible_at(0));
        assert!(p.is_eligible_at(i64::MAX));
    }

    #[test]
    fn pending_and_revoked_are_never_eligible() {
        assert!(!participant(ParticipantStatus::Pending, NO_EXPIRY).is_eligible_at(1_000));
        assert!(!participant(ParticipantStatus::Revoked, NO_EXPIRY).is_eligible_at(1_000));
    }

    /// Expiry is *exclusive*: at exactly the expiry second the participant is
    /// already ineligible. Picking the safe side of the boundary is deliberate.
    #[test]
    fn expiry_boundary_is_exclusive() {
        let p = participant(ParticipantStatus::Approved, 2_000);
        assert!(p.is_eligible_at(1_999));
        assert!(!p.is_eligible_at(2_000));
        assert!(!p.is_eligible_at(2_001));
    }
}

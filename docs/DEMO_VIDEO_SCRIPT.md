# 90–120 second Veil walkthrough

Keep a visible label throughout: **Simulated product walkthrough** for the web
application, and **Real protocol proof · isolated validator** for terminal and
artifact evidence.

## 0–14 seconds · the problem

Show Overview.

> Selling a tokenised bond creates a simple risk. If the buyer pays first, the
> seller may not deliver. If the seller delivers first, the buyer may not pay.
> Delivery versus payment means both sides move together or neither moves.

## 14–32 seconds · the exact private payment

Show How it works.

> Solana can make the exchange atomic, but a confidential transfer creates
> another problem: standard proofs can approve a well-formed payment without
> proving it matches the negotiated price. Veil adds an exact-payment binding to
> the seller-signed agreement.

## 32–51 seconds · the simple interface

Show Create settlement and enter mock fields.

> This screen is a simulated product walkthrough, not blockchain activity. The
> seller selects the asset, buyer and private agreed payment. The public cash
> reserve is not a second price. It is the visible cash envelope; the seller
> receives only the private payment and the unused balance returns.

## 51–67 seconds · the buyer flow

Advance through eligibility, buyer confirmation and cash reservation.

> The parties do not have to act simultaneously. The asset and cash wait in
> trade-specific locked accounts. Eligibility is checked before the asset can
> move.

## 67–83 seconds · underpayment refusal

Run the refusal step.

> Here the buyer submits a cheaper payment with otherwise valid confidential-
> transfer proofs. Veil refuses it because the payment does not match the
> immutable price commitment. Neither side moves.

## 83–98 seconds · correct completion

Show exchange, receipt, residual return and closure.

> With the correct proof, the buyer receives the asset and the seller receives
> the exact private payment in one atomic settlement. The residual returns, the
> receipt is created and the temporary accounts close.

## 98–110 seconds · real evidence and Solana

Switch to the fresh terminal summary and validator artifact.

> This is separate, real protocol evidence: both programs deployed to an
> isolated Solana validator, three underpayment attacks rejected, correct
> settlement completed and all twenty recorded claims passed. Solana supplies
> atomic execution, Token-2022 eligibility hooks and confidential-transfer
> proof verification.

## 110–118 seconds · honest close

Show limitations or the application goal.

> Veil is experimental, unaudited and not publicly deployed. At Hacker House I
> want Solana experts to challenge the security model and help complete the
> browser proof boundary.

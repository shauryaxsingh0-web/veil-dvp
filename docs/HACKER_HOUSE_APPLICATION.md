# Solana London Hacker House Application

## Project

Veil DvP

## Description

Veil is an experimental Solana DvP protocol for tokenised assets. It atomically
delivers an eligibility-controlled asset against an exact confidential
Token-2022 payment, rejecting valid-looking underpayments without revealing the
negotiated price publicly.

## The problem

A tokenised-asset trade has two legs: the seller delivers the asset and the
buyer delivers payment. If either party moves first, they risk losing value.
Public blockchains can make the exchange atomic, but publishing the exact
negotiated price can expose commercially sensitive information.

## What is built

Veil contains two Solana programs. The settlement program escrows both sides and
exchanges them atomically. A Token-2022 transfer hook controls who may receive
the asset. The cash leg uses Token-2022 confidential transfers.

Veil adds an exact-payment binding that standard confidential-transfer proofs
do not provide. Three valid-looking underpayment variants are rejected against
the same live quote that later settles correctly.

The programs have executed end to end on an isolated Solana validator. The
residual cash returns to the buyer, both vaults close and all twenty recorded
settlement claims pass.

The web application is a clearly labelled simulated product walkthrough. It is
separate from the validator evidence and does not claim to send blockchain
transactions.

## Why Solana

Solana provides three properties Veil uses together: atomic transactions across
programs, Token-2022 transfer hooks for asset eligibility and native
confidential-transfer proof verification.

## Founder

Shaurya is a solo founder with a finance background. He directed the product
specification, threat model, adversarial test plan, validation criteria and
release evidence. He does not present himself as a cryptographer or an audited
protocol engineer. Veil is experimental and unaudited.

## Onsite goal

Validate the protocol with Solana security and Token-2022 experts, complete the
client-side confidential-proof boundary, and meet builders working on
institutional payments and tokenised assets.

## Current limitations

Veil has not been deployed to a public cluster, has not been professionally
audited and must not handle real money or real securities. Browser proof
generation, production identity and KYC systems, custody integration and
institutional operations remain future work.

## Links

Public repository: add after publication

90–120 second walkthrough: add after recording

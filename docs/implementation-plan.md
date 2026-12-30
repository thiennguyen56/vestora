# Vestora Implementation Plan

## Summary and decisions

Build Vestora in milestones, with PostgreSQL as the source of truth and Rust Decimal for financial calculations. The workspace currently contains only a README and no Git metadata. The inspected workbook has five visible sheets, 259 formula cells with cached values, and 109 transactions, all marked Buy. Its snapshot has no year; TCBF appears in the holdings summary without a transaction; and transaction rows lack accounts and fee fields.

Locked decisions:
- Portfolio reporting currency: USD.
- Authentication: multi-user OIDC; portfolio access is restricted to its owner.
- New-trade fees: capitalize buy fees into basis and deduct sell fees from proceeds. Missing historical fees remain unknown until reviewed.
- Workbook rows and the snapshot/TCBF position: stage for mapping and reconciliation; do not post unresolved data.
- FX: preserve original VND values, use sourced historical reference rates for USD reporting, retain the rate and observation date, and flag carried-forward or missing rates.

Use Frankfurter v2 as the initial VND/USD reference-rate adapter. Its documentation lists VND, daily history, provider attribution, and no API key; it also notes that blended rates may change and are reference rates rather than execution quotes. [Frankfurter API](https://frankfurter.dev/), [methodology and traceability](https://frankfurter.dev/methodology/)

## Architecture overview

Vestora is a private, multi-user web application. A user works in the Next.js interface; the browser sends authenticated requests to the Rust API; and the API validates ownership and applies portfolio rules before reading or writing PostgreSQL. PostgreSQL is the authoritative record for posted transactions, ledger history, valuations, and import decisions.

```mermaid
flowchart LR
    U[Portfolio owner] -->|browser| W[Next.js web app]
    W -->|authenticated HTTPS requests| A[Axum API<br/>Rust and Tokio]
    I[OIDC identity provider] <-->|sign in and identity| W
    A -->|verify identity and portfolio ownership| D[Domain and application rules]
    D -->|SQLx queries and transactions| P[(PostgreSQL<br/>authoritative financial records)]
    X[Existing Excel workbook] -->|upload and parse| M[Import staging and reconciliation]
    M -->|reviewed and approved records| D
    Q[Manual price and FX inputs] -->|source and observation details| D
    F[Verified price and FX providers] -->|observed data with provenance| D
    D -->|valuations, holdings, summaries| A
    A --> W
```

The normal read path is browser → web app → API → domain rules → PostgreSQL, then back to the dashboard. A write follows the same path, but the API records the transaction and its balanced ledger entries atomically. Portfolio positions are derived from posted transaction activity; the ledger and source observations remain auditable.

Workbook data takes a separate review path: parse into staging, preserve source cells and formulas, map accounts and assets, show reconciliation differences, and only then commit approved transactions. Price and FX observations enter with provider/source and observation dates so the valuation view can distinguish sourced, manual, stale, and missing data. External market data is optional to the core transaction ledger; the app must not imply provider coverage until verified.

This is the target deployment boundary for the first release, not a claim that these components already exist in the repository. Docker Compose will run the web app, API, and PostgreSQL locally; OIDC and external data providers are integrations configured for the environment.

## Application architecture, schema, and interfaces

Create a Rust workspace with api, domain, and persistence crates; SQLx migrations; a Next.js App Router web app; and Docker Compose for PostgreSQL, API, and web. Use Axum/Tokio, PostgreSQL 18, Next.js 16, TypeScript, Tailwind CSS 4, shadcn/ui, and Recharts. Pin dependencies and commit lockfiles. SQLx 0.9.1 requires Rust 1.94; use that toolchain. [SQLx 0.9.1](https://docs.rs/crate/sqlx/0.9.1), [PostgreSQL support policy](https://www.postgresql.org/support/versioning/), [Next.js support policy](https://nextjs.org/support-policy)

Core tables: users, OIDC identities, portfolios, accounts, assets, asset identifiers, transactions, transaction revisions, ledger entries, ledger lines, price observations, FX rates, valuation snapshots, snapshot lines, allocation targets, import batches, import rows, import mappings, and reconciliations. Store monetary values, rates, prices, and quantities as PostgreSQL NUMERIC mapped to Rust Decimal. Serialize financial values to the frontend as decimal strings; do not calculate financial totals with JavaScript floating point.

Each transaction posts atomically with its balanced journal. Ledger lines retain currency, reporting-currency amount, source FX rate, and asset quantity movement. Holdings and weighted-average basis derive from posted activity; any cached projections must be rebuildable. Reversals preserve audit history. Import rows retain workbook hash, sheet/row identity, raw values, formulas, cached values, and mapping decisions.

Provide authenticated APIs for portfolio/account/asset management and transaction posting. Require an idempotency key for transaction creation. Workbook import is staged through an upload endpoint, preview, mapping updates, reconciliation report, and a separate commit endpoint. Commit is rejected while required mappings or reconciliation decisions remain unresolved. Summary endpoints return account and portfolio values as of a requested timestamp.

Use Calamine for workbook parsing; its XLSX cell API exposes both cached/literal values and expanded formula text. [Calamine formula and cached-value API](https://docs.rs/calamine/0.40.0/calamine/struct.XlsxCellFormula.html)

## Milestones and acceptance

**Current status:** Milestones 1 and 2 are implemented. Workbook import includes staging, an authenticated review screen, account/asset setup and mapping, sourced FX, append-only review audit events, financial completeness gates, and idempotent ledger commit. The supplied workbook check confirms 5 sheets, 259 formulas, and 109 trade rows, with all source amounts within 0.01 VND of decimal quantity × price. Actual trades have not been posted: account mapping and explicit fee/cash/snapshot/FX review decisions remain. The overview now reads real accounts, positions, and cash balances from the API and states clearly that net worth is not valued until verified prices exist. Manual price entry, P&L, allocation, and transaction history remain future work.

1. Foundation: create the workspace, API health/readiness routes, initial migrations, OIDC boundary, frontend shell, and Compose stack. Verify migrations and local services start.
2. Financial engine: implement accounts, assets, transactions, journals, fees, currency conversion, holdings, weighted-average cost, and reversals. Test buys, partial sells, fee treatment, splits, transfers, FX, idempotency, and journal balance.
3. Workbook import: backend and authenticated review screen implemented. The parser stages all five sheets, 109 trade rows and workbook data with raw/cached cell values and formulas; deduplicates identical workbooks; supports account/asset mapping and fetched or manual dated FX; and requires explicit fee, cash, snapshot, allocation, and carried-FX decisions before idempotent ledger posting. TCBF remains workbook data because it has no dated transaction. Remaining: run the migration against the local database, map workbook symbols to the user's real accounts/assets, reconcile post-import holdings/cash, and obtain the explicit decisions before posting this actual workbook.
4. Valuation inputs: add manual price/FX inputs and the sourced FX adapter. Preserve observation timestamps and provider details; mark stale, carried-forward, and missing values. Add automatic price adapters only for assets whose provider coverage and behavior have been verified.
5. Dashboard and first meaningful release: holdings, account metadata, and cash balances now come from PostgreSQL through the API. Consolidated USD net worth, market values, P&L, and allocation await sourced valuation inputs. Release acceptance requires mapped accounts, reviewed historical FX, resolved or explicitly excluded TCBF/snapshot items, and reconciled quantities and cash. The overview marks net worth as not valued while prices are absent.
6. Planning and analytics: add DCA and rebalancing previews, historical snapshots, XIRR, TWR, and drawdown. Define external cash flows and valuation boundaries before calculating returns.

Run relevant tests after every milestone. Foundation checks cover migrations, OIDC ownership isolation, API health, and web build. Financial tests cover Decimal arithmetic and ledger invariants. Import tests cover cached formulas, duplicate handling, unresolved data, and source reconciliation. The end-to-end release test stages the workbook, reviews mappings, commits approved rows, and verifies consolidated net worth.

### Milestone 2 design and implementation order

1. Implement pure Decimal domain rules for trades, weighted-average basis, cash movements, splits, transfers, FX conversions, and reversal journals. Keep these rules independent of HTTP and SQLx.
2. Add PostgreSQL accounts, assets, immutable transaction records, ledger entries, and ledger lines. Each posting writes the activity and its journal atomically. A portfolio-scoped idempotency key returns the original result on retry and rejects a retry whose payload differs.
3. Add owner-scoped API operations for creating/listing accounts and assets, posting supported activities, and reading derived positions and account cash balances.
4. Verify database balance constraints and representative workflows through the public persistence/API seams, then run workspace formatting and build checks.

Domain rules for this milestone:
- Quantities, prices, fees, FX rates, balances, and ledger amounts use Decimal. Quantities are positive in requests; direction is represented by transaction type.
- Reporting currency is USD. Reporting amounts are rounded to cents at journal posting using midpoint-away-from-zero rounding; source-currency amounts are retained as entered. Each non-USD activity must include a positive rate, source label, and observation date; no provider rate is inferred.
- A buy adds gross consideration plus fees to cost basis. A sell removes weighted-average basis and realizes net proceeds (gross less fees) minus the removed basis.
- Same-portfolio cash and asset transfers have two account legs and do not change consolidated ownership. Asset transfers carry the source position's weighted-average basis to the destination.
- A split changes quantity while preserving total basis. Reversals append an inverse journal and retain the original transaction; for this milestone, an operation can be reversed only when no later posted activity affects the same account and asset (or the same account for cash-only activity).
- Asset activity is posted in nondecreasing activity-date order per account and asset. This keeps the stored weighted-average basis reproducible without rewriting later posted journals; backdated activity must be corrected before it is posted.
- Position quantity and cost basis are projections derived from posted ledger lines. The ledger is the durable source of truth.

## Assumptions and gates

- Workbook Price/Amount values are retained as source evidence; formula caches are not treated as freshly recalculated or live market data.
- The static 30/6 snapshot is not assigned a year or exact date without confirmation. TCBF is not synthesized into a dated purchase.
- Cash categories are not assumed to be custody accounts. Map them during import review.
- Historical FX reference rates are for reporting valuation, not proof of executed trade FX. Keep embedded workbook FX formulas as evidence and prefer actual broker rates when provided.
- Missing historical fee data is not silently set to zero. The import preview must flag it and require review before claiming full reconciliation.
- Frankfurter’s blended daily VND/USD rates are reporting reference data only. Imported rows retain the observation date and provider attribution; carried-forward observations are counted and require an explicit review decision.
- For OIDC, use standard issuer/client configuration and owner-scoped data access; provider credentials are deployment configuration, not committed source.

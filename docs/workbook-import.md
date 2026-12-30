# Workbook import review

The workbook importer stages source data first. It does not create ledger records until every required mapping and review decision is supplied. The original values, formula text, and cached workbook values stay attached to their sheet and row.

## Local workflow

1. Start the services with `docker compose -f compose.yaml -f compose.dev.yaml up --build -d` and sign in. Open `/imports` and select a destination portfolio from the sidebar. Use **Create portfolio** in that selector if needed.
2. Use **Manage accounts and assets** to create or select the real custody account. The supplied setup uses `My brokerage`, type `brokerage`, default currency VND. Create the missing workbook assets from the listed symbols: BTC and BNB as crypto, and E1VFVN30, FUEVFVND, VCBFFIF, and SPY as funds, all quoted in VND to match the workbook's source trade amounts. Return to import and refresh records. The workbook does not identify which account held each position; confirm the mappings before proceeding.
3. Upload the `.xlsx` bytes to `POST /api/portfolios/{portfolio_id}/imports/` with `Content-Type: application/vnd.openxmlformats-officedocument.spreadsheetml.sheet` and `X-Filename: Net Asset Tracking.xlsx`. The API enforces a 10 MiB limit. An identical file for the same portfolio returns its existing staged batch instead of duplicating rows.
4. Inspect `GET /api/portfolios/{portfolio_id}/imports/{batch_id}`. It returns all five sheets' staged rows, source cell values, formula text, cached values, warnings, and import summary. Check the 109 trade rows and the non-trade data, including cash categories, target allocation, TCBF, and the undated snapshot. The importer allows at most 0.01 VND difference between cached amount and decimal quantity × price to account for Excel binary-float cache precision; it retains the cached source amount and posts Decimal quantity × price.
5. For each of the six `source_assets`, map a source symbol to a real account and asset using `PATCH .../{batch_id}/mappings` with `{"source_asset":"BTC","account_id":"...","asset_id":"..."}`. Create the corresponding assets as `crypto`, `fund`, or `equity`, with VND quote currency, as appropriate. Do not create a dated TCBF purchase based only on the holdings summary.
6. Fetch historical VND/USD reference FX with `POST .../{batch_id}/fx/fetch`, or set reviewed rates manually with `PATCH .../{batch_id}/fx` (`activity_date`, decimal-string `rate`, `source`, and `observed_at`). Fetched rates retain the actual observation date and provider attribution. A carried-forward daily rate is a reference rate, not the broker's executed rate, and must be accepted explicitly.
7. After reviewing the source, record decisions with `PATCH .../{batch_id}/review`:

   ```json
   {
     "confirm_missing_fees_are_zero": true,
     "exclude_cash_layer_from_ledger": true,
     "exclude_undated_snapshot_from_ledger": true,
     "preserve_allocation_policy_for_later": true,
     "accept_carried_forward_fx": true
   }
   ```

   Confirm the fee decision only if treating absent historical fee fields as zero is acceptable. The cash and snapshot decisions exclude those source sections from ledger posting while the workbook evidence remains staged. Allocation policy remains available for a later feature.
8. Re-read the batch and confirm the unresolved account/asset, fee, and FX counts are all zero. Then call `POST .../{batch_id}/commit`. Each source row is posted with a stable idempotency key. If posting is interrupted, already posted rows are linked to their source rows and a retry resumes safely. Once any row has posted, mapping and review edits are rejected so a retry cannot silently change its basis.

## API routes

- `POST /api/portfolios/{portfolio_id}/imports/` — stage a raw XLSX upload.
- `GET /api/portfolios/{portfolio_id}/imports/` — list staged and committed imports.
- `GET /api/portfolios/{portfolio_id}/imports/{batch_id}` — inspect all staged sheet rows and decisions.
- `PATCH /api/portfolios/{portfolio_id}/imports/{batch_id}/mappings` — map all rows for one source asset.
- `PATCH /api/portfolios/{portfolio_id}/imports/{batch_id}/fx` — set a sourced rate on a date's VND trade rows.
- `POST /api/portfolios/{portfolio_id}/imports/{batch_id}/fx/fetch` — fetch Frankfurter v2 daily reference rates.
- `PATCH /api/portfolios/{portfolio_id}/imports/{batch_id}/review` — persist explicit import review decisions.
- `POST /api/portfolios/{portfolio_id}/imports/{batch_id}/commit` — post approved trade rows into the financial ledger.

The supplied workbook is not yet reconciled or committed. Missing account information, absent fees, undocumented cash custody, the yearless `30/6` snapshot, and TCBF's absent purchase history require user review. Do not treat the displayed formula caches as recalculated or live prices.

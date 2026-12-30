"use client";

import { useEffect, useRef, useState, type ChangeEvent } from "react";
import Link from "next/link";
import { ArrowUpRight, RefreshCw } from "lucide-react";
import WorkspaceShell from "@/components/workspace-shell";
import { useWorkspacePortfolio } from "@/components/workspace-portfolio";

type Account = { id: string; name: string; account_type: string; default_currency: string };
type Asset = { id: string; symbol: string; name: string; asset_type: string; quote_currency: string };

function workbookMatch(assets: Asset[], symbol: string) {
  if (symbol.toUpperCase() === "SPY") return undefined;
  const matches = assets.filter(asset => asset.symbol.toUpperCase() === symbol.toUpperCase());
  return matches.length === 1 ? matches[0] : undefined;
}

type ImportSummary = {
  id: string;
  filename: string;
  status: string;
  sheet_count: number;
  formula_count: number;
  transaction_count: number;
  unresolved_trade_rows: number;
  missing_fee_rows: number;
  missing_fx_rows: number;
  carried_fx_rows: number;
  missing_required_data_rows: number;
  amount_mismatch_rows: number;
};
type ImportRow = {
  id: string;
  sheet_name: string;
  source_row: number;
  row_kind: string;
  source_asset: string | null;
  activity_date: string | null;
  source_currency: string | null;
  quantity: string | null;
  unit_price: string | null;
  amount: string | null;
  fx_rate: string | null;
  fx_rate_vnd_per_usd: string | null;
  fx_source: string | null;
  fx_observed_at: string | null;
  account_id: string | null;
  asset_id: string | null;
  warnings: string[];
  transaction_id: string | null;
};
type ImportDetail = {
  summary: ImportSummary;
  decisions: Record<string, boolean>;
  rows: ImportRow[];
  source_assets: string[];
};
type Mapping = { account_id: string; asset_id: string };

const workbookAssets = [
  { symbol: "BTC", asset_type: "crypto" },
  { symbol: "BNB", asset_type: "crypto" },
  { symbol: "E1VFVN30", asset_type: "fund" },
  { symbol: "FUEVFVND", asset_type: "fund" },
  { symbol: "VCBFFIF", asset_type: "fund" },
  { symbol: "SPY", asset_type: "fund" },
];

async function api<T>(path: string, init?: RequestInit): Promise<T> {
  const response = await fetch(`/api/backend/${path}`, { ...init, cache: "no-store" });
  if (!response.ok) {
    const data = await response.json().catch(() => ({}));
    throw new Error(data.error ?? `Request failed (${response.status})`);
  }
  return response.json() as Promise<T>;
}

function formatDecimalForDisplay(value: string): string {
  const [whole, fraction] = value.split(".");
  const groupedWhole = whole.replace(/\B(?=(\d{3})+(?!\d))/g, ",");
  return fraction ? `${groupedWhole}.${fraction}` : groupedWhole;
}

export default function ImportReview({ authenticated }: { authenticated: boolean }) {
  const { selectedPortfolioId: portfolioId, loadingPortfolios, openPortfolioForm } = useWorkspacePortfolio();
  const [accounts, setAccounts] = useState<Account[]>([]);
  const [setupAccountId, setSetupAccountId] = useState("");
  const [assets, setAssets] = useState<Asset[]>([]);
  const [resourcesLoading, setResourcesLoading] = useState(false);
  const [detail, setDetail] = useState<ImportDetail | null>(null);
  const [mappings, setMappings] = useState<Record<string, Mapping>>({});
  const [decisions, setDecisions] = useState({
    confirm_missing_fees_are_zero: false,
    exclude_cash_layer_from_ledger: false,
    exclude_undated_snapshot_from_ledger: false,
    preserve_allocation_policy_for_later: false,
    accept_carried_forward_fx: false,
  });
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");
  const previousPortfolioId = useRef(portfolioId);

  useEffect(() => {
    if (previousPortfolioId.current && previousPortfolioId.current !== portfolioId) {
      setDetail(null);
      setMappings({});
      setNotice("Portfolio changed. The staged import remains saved under its original portfolio.");
    }
    previousPortfolioId.current = portfolioId;
    if (!portfolioId) return;
    void refreshRecords(false);
  }, [portfolioId]);

  async function refreshRecords(showNotice = true) {
    if (!portfolioId) return;
    setResourcesLoading(true);
    setError("");
    try {
      const [nextAccounts, nextAssets] = await Promise.all([
        api<Account[]>(`portfolios/${portfolioId}/accounts`),
        api<Asset[]>(`portfolios/${portfolioId}/assets`),
      ]);
      setAccounts(nextAccounts);
      setAssets(nextAssets);
      const selectedStillExists = nextAccounts.some((account) => account.id === setupAccountId);
      const preferredAccount = nextAccounts.find((account) => account.name === "My brokerage" && account.account_type === "brokerage" && account.default_currency === "VND");
      const nextAccountId = selectedStillExists ? setupAccountId : preferredAccount?.id ?? "";
      setSetupAccountId(nextAccountId);
      setMappings((current) => {
        const next = { ...current };
        for (const definition of workbookAssets) {
          const matchingAsset = workbookMatch(nextAssets, definition.symbol);
          next[definition.symbol] = {
            account_id: next[definition.symbol]?.account_id && nextAccounts.some((account) => account.id === next[definition.symbol].account_id)
              ? next[definition.symbol].account_id
              : nextAccountId,
            asset_id: next[definition.symbol]?.asset_id && nextAssets.some((asset) => asset.id === next[definition.symbol].asset_id)
              ? next[definition.symbol].asset_id
              : matchingAsset?.id ?? "",
          };
        }
        return next;
      });
      if (showNotice) setNotice("Portfolio accounts and assets refreshed.");
    } catch (reason) {
      setError((reason as Error).message);
    } finally {
      setResourcesLoading(false);
    }
  }

  async function refresh(batchId: string) {
    const updated = await api<ImportDetail>(`portfolios/${portfolioId}/imports/${batchId}`);
    setDetail(updated);
    setDecisions((previous) => ({
      confirm_missing_fees_are_zero: updated.decisions.missing_fees_confirmed_zero ?? previous.confirm_missing_fees_are_zero,
      exclude_cash_layer_from_ledger: updated.decisions.cash_layer_excluded_from_ledger ?? previous.exclude_cash_layer_from_ledger,
      exclude_undated_snapshot_from_ledger: updated.decisions.undated_snapshot_excluded_from_ledger ?? previous.exclude_undated_snapshot_from_ledger,
      preserve_allocation_policy_for_later: updated.decisions.allocation_policy_preserved_for_later ?? previous.preserve_allocation_policy_for_later,
      accept_carried_forward_fx: updated.decisions.carried_forward_fx_accepted ?? previous.accept_carried_forward_fx,
    }));
    const defaultAccountId = setupAccountId || accounts.find((account) => account.name === "My brokerage" && account.account_type === "brokerage" && account.default_currency === "VND")?.id || "";
    const nextMappings: Record<string, Mapping> = {};
    for (const row of updated.rows) {
      if (row.source_asset && !nextMappings[row.source_asset]) {
        const matchingAsset = workbookMatch(assets, row.source_asset);
        nextMappings[row.source_asset] = {
          account_id: row.account_id ?? defaultAccountId,
          asset_id: row.asset_id ?? matchingAsset?.id ?? "",
        };
      }
    }
    setMappings(nextMappings);
  }

  async function upload(event: ChangeEvent<HTMLInputElement>) {
    const file = event.target.files?.[0];
    if (!file || !portfolioId) return;
    setBusy(true);
    setError("");
    setNotice("");
    try {
      const result = await api<ImportSummary>(`portfolios/${portfolioId}/imports/`, {
        method: "POST",
        headers: {
          "content-type": "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
          "x-filename": file.name,
        },
        body: file,
      });
      await refresh(result.id);
      setNotice(`Staged ${result.filename}: ${result.transaction_count} trade rows across ${result.sheet_count} sheets.`);
    } catch (reason) {
      setError((reason as Error).message);
    } finally {
      setBusy(false);
      event.target.value = "";
    }
  }

  async function runAction(action: () => Promise<void>, message: string) {
    setBusy(true);
    setError("");
    setNotice("");
    try {
      await action();
      setNotice(message);
    } catch (reason) {
      setError((reason as Error).message);
    } finally {
      setBusy(false);
    }
  }

  async function saveMappings() {
    if (!detail) return;
    for (const sourceAsset of detail.source_assets) {
      const mapping = mappings[sourceAsset];
      if (!mapping?.account_id || !mapping.asset_id) throw new Error(`Choose an account and asset for ${sourceAsset}.`);
      await api(`portfolios/${portfolioId}/imports/${detail.summary.id}/mappings`, {
        method: "PATCH",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({ source_asset: sourceAsset, ...mapping }),
      });
    }
    await refresh(detail.summary.id);
  }

  async function saveDecisions() {
    if (!detail) return;
    await api(`portfolios/${portfolioId}/imports/${detail.summary.id}/review`, {
      method: "PATCH",
      headers: { "content-type": "application/json" },
      body: JSON.stringify(decisions),
    });
    await refresh(detail.summary.id);
  }

  async function fetchRates() {
    if (!detail) return;
    const result = await api<{ updated_dates: number; missing_dates: string[]; carried_dates: string[] }>(
      `portfolios/${portfolioId}/imports/${detail.summary.id}/fx/fetch`, { method: "POST" },
    );
    await refresh(detail.summary.id);
    setNotice(`Updated ${result.updated_dates} trade dates; ${result.missing_dates.length} missing and ${result.carried_dates.length} carried forward.`);
  }

  async function commit() {
    if (!detail) return;
    const result = await api<{ posted_transactions: number }>(
      `portfolios/${portfolioId}/imports/${detail.summary.id}/commit`, { method: "POST" },
    );
    await refresh(detail.summary.id);
    setNotice(`Committed ${result.posted_transactions} transactions to the ledger.`);
  }

  const summary = detail?.summary;
  const fxByDate = new Map<string, ImportRow>();
  for (const row of detail?.rows ?? []) {
    if (row.row_kind === "trade" && row.source_currency === "VND" && row.activity_date && !fxByDate.has(row.activity_date)) {
      fxByDate.set(row.activity_date, row);
    }
  }
  const fxRows = [...fxByDate.values()].sort((a, b) => (a.activity_date ?? "").localeCompare(b.activity_date ?? ""));
  const unresolved = summary && (
    summary.unresolved_trade_rows > 0 || summary.missing_fee_rows > 0 || summary.missing_fx_rows > 0 ||
    summary.missing_required_data_rows > 0 || summary.amount_mismatch_rows > 0 ||
    !decisions.confirm_missing_fees_are_zero || !decisions.exclude_cash_layer_from_ledger ||
    !decisions.exclude_undated_snapshot_from_ledger || !decisions.preserve_allocation_policy_for_later ||
    (summary.carried_fx_rows > 0 && !decisions.accept_carried_forward_fx)
  );

  return (
    <WorkspaceShell activePage="Workbook import" authenticated={authenticated}>
      <div className="space-y-5">
        <header className="pb-1">
          <p className="eyebrow text-forest">IMPORT WORKFLOW</p>
          <h1 className="mt-2 font-display text-[32px] tracking-[-0.035em] text-ink sm:text-[38px]">Import a workbook</h1>
          <p className="mt-2 max-w-2xl text-sm leading-6 text-secondary">Stage the workbook and review every unresolved item before anything reaches the ledger.</p>
        </header>

        {error && <p role="alert" className="rounded-lg border border-[#e4c8c0] bg-[#fff8f5] p-3 text-sm text-[#754838]">{error}</p>}
        {notice && <p role="status" className="rounded-lg border border-[#d7e4d8] bg-[#f2f7f1] p-3 text-sm text-[#385d43]">{notice}</p>}
        {!authenticated && <section className="surface-card p-5"><h2 className="text-sm font-semibold">Sign in to use workbook import</h2><p className="mt-1 text-sm text-secondary">Portfolio records are private and are only available through your authenticated account.</p></section>}

        {authenticated && !loadingPortfolios && !portfolioId && <section className="surface-card p-5 sm:p-6">
          <div className="mb-5 flex items-start gap-3">
            <span className="grid size-8 shrink-0 place-items-center rounded-full bg-forest text-xs font-semibold text-white">1</span>
            <div><h2 className="text-base font-semibold">Create a portfolio to get started</h2><p className="mt-1 text-xs leading-5 text-secondary">Vestora needs a portfolio before it can stage this workbook.</p></div>
          </div>
          <button type="button" onClick={openPortfolioForm} className="button-primary min-h-10">Create portfolio</button>
        </section>}

        {authenticated && portfolioId && <section className="surface-card p-5 sm:p-6">
          <div className="mb-5 flex items-start gap-3">
            <span className="grid size-8 shrink-0 place-items-center rounded-full bg-forest text-xs font-semibold text-white">1</span>
            <div><h2 className="text-base font-semibold">Check portfolio records</h2><p className="mt-1 text-xs leading-5 text-secondary">Choose existing records after staging. Create or update them on the accounts page.</p></div>
          </div>
          <div className="flex flex-wrap items-center justify-between gap-4 rounded-xl border border-rule bg-[#fafbf8] p-4">
            <div>
              <p className="text-sm font-medium text-ink">{resourcesLoading ? "Loading portfolio records…" : `${accounts.length} ${accounts.length === 1 ? "account" : "accounts"} · ${assets.length} ${assets.length === 1 ? "asset" : "assets"}`}</p>
              <p className="mt-1 text-xs leading-5 text-secondary">Need to add your brokerage or workbook symbols? Manage them here, then refresh this list.</p>
            </div>
            <div className="flex flex-wrap items-center gap-2">
              <Link className="button-secondary min-h-10" href={`/accounts?portfolioId=${encodeURIComponent(portfolioId)}`}>Manage accounts and assets <ArrowUpRight size={14} /></Link>
              <button type="button" disabled={resourcesLoading || busy} onClick={() => void refreshRecords()} className="button-secondary min-h-10 disabled:opacity-50"><RefreshCw size={14} className={resourcesLoading ? "animate-spin" : ""} /> Refresh records</button>
            </div>
          </div>
        </section>}

        {authenticated && portfolioId && <section className="surface-card p-5 sm:p-6">
          <div className="flex flex-wrap items-center justify-between gap-4">
            <div className="flex items-start gap-3">
              <span className="grid size-8 shrink-0 place-items-center rounded-full bg-forest text-xs font-semibold text-white">2</span>
              <div><h2 className="text-base font-semibold">Stage the workbook</h2><p className="mt-1 text-xs leading-5 text-secondary">Upload only stages the source data. You can review before committing transactions.</p></div>
            </div>
            <label className="button-primary min-h-11 cursor-pointer px-4">
              {busy ? "Preparing preview…" : "Choose .xlsx file"}
              <input className="sr-only" type="file" accept=".xlsx" disabled={busy} onChange={upload} />
            </label>
          </div>
        </section>}

        {summary ? <>
          <section className="mt-5 grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
            {[
              ["Trade rows", summary.transaction_count], ["Unmapped rows", summary.unresolved_trade_rows],
              ["Missing FX", summary.missing_fx_rows], ["Carried FX", summary.carried_fx_rows],
              ["Missing fees", summary.missing_fee_rows], ["Missing source data", summary.missing_required_data_rows],
              ["Amount mismatches", summary.amount_mismatch_rows], ["Formula cells", summary.formula_count],
            ].map(([label, value]) => <div key={label} className="rounded-xl border border-[#e1e6df] bg-white p-4"><p className="text-xs text-[#6a756d]">{label}</p><p className="mt-1 text-2xl font-semibold tabular-nums">{value}</p></div>)}
          </section>

          <section className="mt-5 rounded-2xl border border-[#e1e6df] bg-white p-6">
            <h2 className="text-lg font-semibold">Map workbook assets</h2>
            <p className="mt-1 text-sm text-[#687269]">Match each workbook symbol to its asset and custody account. Keep the asset’s native quote currency; workbook trade values are in VND and are converted to the portfolio reporting currency with the reviewed FX rate.</p>
            <div className="mt-4 space-y-3">
              {detail.source_assets.map((sourceAsset) => <div key={sourceAsset} className="grid gap-3 rounded-xl bg-[#f7f8f6] p-3 sm:grid-cols-[100px_1fr_1fr] sm:items-center">
                <strong className="text-sm">{sourceAsset}</strong>
                <select aria-label={`${sourceAsset} account`} className="rounded-lg border border-[#d8ded6] bg-white px-3 py-2 text-sm" value={mappings[sourceAsset]?.account_id ?? ""} onChange={(event) => setMappings((old) => ({ ...old, [sourceAsset]: { ...old[sourceAsset], account_id: event.target.value } }))}>
                  <option value="">Select account…</option>{accounts.map((account) => <option key={account.id} value={account.id}>{account.name}</option>)}
                </select>
                <select aria-label={`${sourceAsset} asset`} className="rounded-lg border border-[#d8ded6] bg-white px-3 py-2 text-sm" value={mappings[sourceAsset]?.asset_id ?? ""} onChange={(event) => setMappings((old) => ({ ...old, [sourceAsset]: { ...old[sourceAsset], asset_id: event.target.value } }))}>
                  <option value="">Select asset…</option>{assets.map((asset) => <option key={asset.id} value={asset.id}>{asset.symbol} · {asset.name} ({asset.quote_currency})</option>)}
                </select>
              </div>)}
            </div>
            <button disabled={busy || !accounts.length || !assets.length || summary.status !== "staged"} onClick={() => runAction(saveMappings, "Asset mappings saved.")} className="mt-4 rounded-lg border border-[#cbd4cb] px-4 py-2 text-sm font-semibold disabled:opacity-50">Save mappings</button>
          </section>

          <section className="mt-5 rounded-2xl border border-[#e1e6df] bg-white p-6">
            <h2 className="text-lg font-semibold">FX and review decisions</h2>
            <p className="mt-1 text-sm text-[#687269]">Frankfurter provides daily reference rates for reporting. Carried rates retain their source date and need explicit approval.</p>
            <button disabled={busy || summary.status !== "staged"} onClick={() => runAction(fetchRates, "Historical USD/VND rates refreshed.")} className="mt-4 rounded-lg border border-[#cbd4cb] px-4 py-2 text-sm font-semibold disabled:opacity-50">Fetch historical USD/VND rates</button>
            <div className="mt-5 grid gap-3 sm:grid-cols-2">
              {[
                ["confirm_missing_fees_are_zero", "I reviewed missing fees and approve treating them as zero."],
                ["exclude_cash_layer_from_ledger", "Keep cash-layer totals staged; do not post them as dated cash movements."],
                ["exclude_undated_snapshot_from_ledger", "Keep the yearless historical snapshot staged; do not post it."],
                ["preserve_allocation_policy_for_later", "Keep target allocation policy staged for later use."],
                ["accept_carried_forward_fx", "I accept previous available daily FX rates where same-day rates were absent."],
              ].map(([key, label]) => <label key={key} className="flex gap-3 rounded-xl bg-[#f7f8f6] p-3 text-sm leading-5"><input type="checkbox" checked={decisions[key as keyof typeof decisions]} onChange={(event) => setDecisions((old) => ({ ...old, [key]: event.target.checked }))} /><span>{label}</span></label>)}
            </div>
            <div className="mt-4 flex flex-wrap items-center gap-3">
              <button disabled={busy || summary.status !== "staged"} onClick={() => runAction(saveDecisions, "Review decisions saved.")} className="rounded-lg border border-[#cbd4cb] px-4 py-2 text-sm font-semibold disabled:opacity-50">Save decisions</button>
              <button disabled={busy || summary.status !== "staged" || unresolved} onClick={() => runAction(commit, "Import committed to the financial ledger.")} className="rounded-lg bg-[#31483a] px-4 py-2 text-sm font-semibold text-white disabled:cursor-not-allowed disabled:opacity-40">Commit approved trades</button>
              {summary.status === "committed" && <span className="text-sm font-semibold text-green-800">Committed</span>}
            </div>
          </section>

          <section className="mt-5 rounded-2xl border border-[#e1e6df] bg-white p-6">
            <div className="flex flex-wrap items-end justify-between gap-2">
              <div>
                <h2 className="text-lg font-semibold">Applied FX rates</h2>
                <p className="mt-1 text-sm text-[#687269]">USD/VND shows how many VND equal 1 USD. The source date shows when Frankfurter observed the rate.</p>
              </div>
              <p className="text-xs text-[#748077]">{fxRows.length} VND trade dates</p>
            </div>
            {fxRows.length ? <div className="mt-4 overflow-x-auto rounded-xl border border-[#e6eae5]">
              <table className="w-full min-w-[680px] text-left text-sm">
                <thead className="bg-[#f7f8f6] text-xs text-[#687269]"><tr><th scope="col" className="px-4 py-3">Trade date</th><th scope="col" className="px-4 py-3">USD/VND · VND per USD</th><th scope="col" className="px-4 py-3">Rate source date</th><th scope="col" className="px-4 py-3">Source</th></tr></thead>
                <tbody>{fxRows.map((row) => {
                  const providerDetails = row.fx_source?.match(/providers=(.*)$/)?.[1];
                  return <tr key={row.activity_date} className="border-t border-[#edf0ec]">
                    <td className="px-4 py-3 tabular-nums">{row.activity_date}</td>
                    <td className="px-4 py-3 font-mono text-xs tabular-nums">{row.fx_rate_vnd_per_usd ? formatDecimalForDisplay(row.fx_rate_vnd_per_usd) : <span className="font-sans text-[#8b5b32]">Missing</span>}</td>
                    <td className="px-4 py-3 tabular-nums">{row.fx_observed_at ?? "—"}</td>
                    <td className="px-4 py-3">
                      <span>{row.fx_source?.split(";")[0] ?? "Not fetched"}</span>
                      {providerDetails && <details className="mt-1 text-xs text-[#687269]"><summary className="cursor-pointer">Provider details</summary><pre className="mt-2 max-w-xl overflow-x-auto whitespace-pre-wrap break-all rounded bg-[#f7f8f6] p-2">{providerDetails}</pre></details>}
                    </td>
                  </tr>;
                })}</tbody>
              </table>
            </div> : <p className="mt-4 rounded-xl bg-[#f7f8f6] p-4 text-sm text-[#687269]">No VND trade dates are available to review.</p>}
          </section>

          <section className="mt-5 rounded-2xl border border-[#e1e6df] bg-white p-6">
            <h2 className="text-lg font-semibold">Source preview</h2>
            <p className="mt-1 text-sm text-[#687269]">All workbook rows remain available in the API response, including the cash layer, allocation policy, snapshot, formulas, and cached cell values.</p>
            <div className="mt-4 overflow-x-auto">
              <table className="w-full min-w-[900px] table-fixed text-left text-sm">
                <colgroup><col className="w-[25%]" /><col className="w-[6%]" /><col className="w-[12%]" /><col className="w-[14%]" /><col className="w-[13%]" /><col className="w-[19%]" /><col className="w-[11%]" /></colgroup>
                <thead><tr className="border-b border-[#e6eae5] text-xs text-[#687269]"><th scope="col" className="py-3 pr-3">Sheet</th><th scope="col" className="px-3 py-3">Row</th><th scope="col" className="px-3 py-3">Source</th><th scope="col" className="px-3 py-3">Date</th><th scope="col" className="px-3 py-3 text-right">Quantity</th><th scope="col" className="px-4 py-3 text-right">Source amount <span className="text-[#89928b]">(VND)</span></th><th scope="col" className="py-3 pl-5">State</th></tr></thead>
                <tbody>{detail.rows.filter((row) => row.row_kind === "trade").slice(0, 20).map((row) => <tr key={row.id} className="border-b border-[#f0f2ef]"><td className="truncate py-3 pr-3" title={row.sheet_name}>{row.sheet_name}</td><td className="px-3 py-3 tabular-nums">{row.source_row}</td><td className="px-3 py-3 font-medium">{row.source_asset}</td><td className="px-3 py-3 tabular-nums">{row.activity_date ?? "Missing"}</td><td className="px-3 py-3 text-right tabular-nums">{row.quantity ?? "—"}</td><td className="px-4 py-3 text-right tabular-nums">{row.amount ?? "—"}</td><td className="py-3 pl-5">{row.transaction_id ? <span className="inline-flex rounded-full bg-[#edf4ee] px-2.5 py-1 text-[11px] font-semibold text-[#41664a]">Posted</span> : row.warnings.length ? <span className="inline-flex rounded-full bg-[#fbf2dc] px-2.5 py-1 text-[11px] font-semibold text-[#806829]">Review</span> : <span className="inline-flex rounded-full bg-[#f1f3f0] px-2.5 py-1 text-[11px] font-semibold text-[#5f6b61]">Staged</span>}</td></tr>)}</tbody>
              </table>
            </div>
            <p className="mt-3 text-xs text-[#748077]">Showing up to 20 of {summary.transaction_count} trade rows. TCBF has no transaction row, and the 30/6 snapshot has no year; neither is synthesized into the ledger.</p>
          </section>
        </> : null}
      </div>
    </WorkspaceShell>
  );
}

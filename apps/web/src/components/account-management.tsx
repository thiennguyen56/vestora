"use client";

import { useEffect, useState } from "react";
import { ArrowLeft, RefreshCw } from "lucide-react";
import WorkspaceShell from "@/components/workspace-shell";
import { MAX_ACCOUNTS_PER_PORTFOLIO, useWorkspacePortfolio } from "@/components/workspace-portfolio";

type Account = { id: string; name: string; account_type: string; default_currency: string };
type Asset = { id: string; symbol: string; name: string; asset_type: string; quote_currency: string };

async function api<T>(path: string, init?: RequestInit): Promise<T> {
  const response = await fetch(`/api/backend/${path}`, { ...init, cache: "no-store" });
  if (!response.ok) {
    const body = await response.json().catch(() => ({}));
    throw new Error(body.error ?? `The request failed (${response.status}).`);
  }
  return response.json() as Promise<T>;
}

export default function AccountManagement({ authenticated, page }: { authenticated: boolean; page: "Accounts" | "Assets" }) {
  const { portfolios, selectedPortfolioId: portfolioId, loadingPortfolios, openPortfolioForm } = useWorkspacePortfolio();
  const [accounts, setAccounts] = useState<Account[]>([]);
  const [assets, setAssets] = useState<Asset[]>([]);
  const [accountName, setAccountName] = useState("My brokerage");
  const [accountType, setAccountType] = useState("brokerage");
  const [accountCurrency, setAccountCurrency] = useState("VND");
  const [query, setQuery] = useState("");
  const [instrumentId, setInstrumentId] = useState("");
  const [instruments, setInstruments] = useState<{instrument_id:string; symbol:string; venue:string; category:string; market_pair:string|null; display_name:string|null}[]>([]);
  const matches = instruments.filter(i => query.trim() && (i.symbol + " " + (i.display_name || "") + " " + i.venue + " " + i.category).toLowerCase().includes(query.trim().toLowerCase())).slice(0,20);
  const [loading, setLoading] = useState(authenticated);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");
  const [refreshKey, setRefreshKey] = useState(0);

  useEffect(() => {
    if (!authenticated || !portfolioId) {
      setAccounts([]);
      setAssets([]);
      setLoading(false);
      return;
    }
    setQuery("");
    setInstrumentId("");
    let active = true;
    setLoading(true);
    setError("");
    Promise.all([
      api<Account[]>(`portfolios/${portfolioId}/accounts`),
      api<Asset[]>(`portfolios/${portfolioId}/assets`),
      page === "Assets" ? api<typeof instruments>(`portfolios/${portfolioId}/instruments`) : [],
    ])
      .then(([nextAccounts, nextAssets, directory]) => {
        if (!active) return;
        setAccounts(nextAccounts);
        setAssets(nextAssets);
        setInstruments(directory);
      })
      .catch((reason: Error) => { if (active) setError(reason.message); })
      .finally(() => { if (active) setLoading(false); });
    return () => { active = false; };
  }, [authenticated, portfolioId, refreshKey, page]);

  async function createAccount(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setBusy(true);
    setError("");
    setNotice("");
    try {
      const account = await api<Account>(`portfolios/${portfolioId}/accounts`, {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({ name: accountName, account_type: accountType, default_currency: accountCurrency }),
      });
      setAccounts((current) => [...current, account]);
      setNotice(`Created account “${account.name}”.`);
    } catch (reason) {
      setError((reason as Error).message);
    } finally {
      setBusy(false);
    }
  }

  async function createAsset(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setBusy(true);
    setError("");
    setNotice("");
    try {
      const asset = await api<Asset>(`portfolios/${portfolioId}/assets`, {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({instrument_id: instrumentId}),
      });
      setAssets((current) => current.some(a => a.id === asset.id) ? current : [...current, asset]);
      setQuery("");
      setInstrumentId("");
      setNotice(`Created asset “${asset.symbol}”.`);
    } catch (reason) {
      setError((reason as Error).message);
    } finally {
      setBusy(false);
    }
  }

  const portfolio = portfolios.find((item) => item.id === portfolioId);
  const returnToImport = portfolioId ? `/imports?portfolioId=${encodeURIComponent(portfolioId)}` : "/imports";

  return (
    <WorkspaceShell activePage={page} authenticated={authenticated}>
      <div className="space-y-5">
        <header className="flex flex-wrap items-end justify-between gap-4">
          <div><p className="eyebrow text-forest">PORTFOLIO SETUP</p><h1 className="mt-2 font-display text-[32px] tracking-[-0.035em] sm:text-[38px]">{page}</h1><p className="mt-2 text-sm text-secondary">Manage the records used by your ledger and workbook imports.</p></div>
          <a className="button-secondary min-h-11" href={returnToImport}><ArrowLeft size={14} /> Workbook import</a>
        </header>

        {!authenticated && <section className="surface-card p-5"><h2 className="text-sm font-semibold">Sign in to manage portfolio records</h2><p className="mt-1 text-sm text-secondary">Accounts and assets are private to their portfolio.</p></section>}
        {authenticated && <section className="surface-card p-5 sm:p-6">
          <div className="flex flex-wrap items-center justify-between gap-4">
            <p className="text-sm text-secondary">{loadingPortfolios ? "Loading portfolio…" : portfolio ? <>Managing <strong className="font-semibold text-ink">{portfolio.name}</strong> · {portfolio.reporting_currency}. Change portfolio from the sidebar.</> : "Choose a portfolio from the sidebar to manage its records."}</p>
            <button className="button-secondary min-h-11" disabled={loading} onClick={() => { setError(""); setRefreshKey((value) => value + 1); }}><RefreshCw size={14} className={loading ? "animate-spin" : ""} /> Refresh records</button>
          </div>
          <a className="subtle-link" href={page === "Accounts" ? "/assets" : "/accounts"}>{page === "Accounts" ? "Manage assets →" : "Manage accounts →"}</a>
          {error && <p role="alert" className="mt-4 rounded-lg border border-[#e4c8c0] bg-[#fff8f5] p-3 text-sm text-[#754838]">{error}</p>}
          {notice && <p role="status" className="mt-4 rounded-lg border border-[#d7e4d8] bg-[#f2f7f1] p-3 text-sm text-[#385d43]">{notice}</p>}
        </section>}

        {authenticated && portfolio && <div className="grid gap-5">
          {page === "Accounts" ? <section className="surface-card p-5 sm:p-6">
            <p className="eyebrow text-forest">CUSTODY</p><h2 className="mt-1 text-lg font-semibold">Accounts</h2>
            {loading ? <div className="mt-4 h-20 animate-pulse rounded-lg bg-canvas" /> : accounts.length === 0 ? <p className="mt-4 rounded-lg bg-canvas p-4 text-sm text-secondary">No accounts yet. Add the institution or account that holds your assets.</p> :
              <div className="mt-4 divide-y divide-rule">{accounts.map((account) => <div key={account.id} className="flex items-center justify-between gap-3 py-3 first:pt-0"><div><p className="text-sm font-medium text-ink">{account.name}</p><p className="mt-1 text-xs text-muted">{account.account_type}</p></div><span className="rounded-md bg-[#f3f5f1] px-2 py-1 text-[11px] font-semibold text-secondary">{account.default_currency}</span></div>)}</div>}
            {!loading && accounts.length >= MAX_ACCOUNTS_PER_PORTFOLIO && <p role="status" className="mt-3 text-xs leading-5 text-[#806829]">This portfolio has reached its limit of {MAX_ACCOUNTS_PER_PORTFOLIO} accounts.</p>}
            <form className="mt-5 border-t border-rule pt-5" onSubmit={createAccount}>
              <h3 className="text-sm font-semibold">Add an account</h3>
              <div className="mt-3 grid gap-3 sm:grid-cols-2">
                <label className="text-xs font-semibold text-secondary">Name<input required maxLength={100} className="mt-1.5 min-h-10 w-full rounded-lg border border-[#d8ded6] bg-white px-3 text-sm text-ink" value={accountName} onChange={(event) => setAccountName(event.target.value)} /></label>
                <label className="text-xs font-semibold text-secondary">Type<select className="mt-1.5 min-h-10 w-full rounded-lg border border-[#d8ded6] bg-white px-3 text-sm text-ink" value={accountType} onChange={(event) => setAccountType(event.target.value)}><option value="brokerage">Brokerage</option><option value="retirement">Retirement</option><option value="bank">Bank</option><option value="cash">Cash</option><option value="other">Other</option></select></label>
                <label className="text-xs font-semibold text-secondary">Default currency<input required minLength={3} maxLength={3} className="mt-1.5 min-h-10 w-full rounded-lg border border-[#d8ded6] bg-white px-3 text-sm uppercase text-ink" value={accountCurrency} onChange={(event) => setAccountCurrency(event.target.value.toUpperCase())} /></label>
              </div>
              <button disabled={busy || loading || accounts.length >= MAX_ACCOUNTS_PER_PORTFOLIO || !accountName.trim()} className="button-primary mt-4 min-h-10 disabled:opacity-50">{busy ? "Saving…" : accounts.length >= MAX_ACCOUNTS_PER_PORTFOLIO ? "Account limit reached" : "Create account"}</button>
            </form>
          </section> : <section className="surface-card p-5 sm:p-6">
            <p className="eyebrow text-forest">INSTRUMENTS</p><h2 className="mt-1 text-lg font-semibold">Assets</h2>
            {loading ? <div className="mt-4 h-20 animate-pulse rounded-lg bg-canvas" /> : assets.length === 0 ? <p className="mt-4 rounded-lg bg-canvas p-4 text-sm text-secondary">No assets yet. Add an instrument before recording a trade.</p> :
              <div className="mt-4 max-h-72 divide-y divide-rule overflow-y-auto">{assets.map((asset) => <div key={asset.id} className="flex items-center justify-between gap-3 py-3 first:pt-0"><div className="min-w-0"><p className="truncate text-sm font-medium text-ink">{asset.symbol} <span className="font-normal text-secondary">· {asset.name}</span></p><p className="mt-1 text-xs text-muted">{asset.asset_type}</p></div><span className="rounded-md bg-[#f3f5f1] px-2 py-1 text-[11px] font-semibold text-secondary">{asset.quote_currency}</span></div>)}</div>}
            <form className="mt-5 border-t border-rule pt-5" onSubmit={createAsset}>
              <h3 className="text-sm font-semibold">Add an asset</h3>
              <label className="mt-3 block text-sm">Search by symbol or market
                <input className="mt-2 block w-full rounded-lg border p-2" value={query} placeholder="BTC, XSPY, E1VFVN30…" onChange={e => {setQuery(e.target.value); setInstrumentId("");}} />
              </label>
              {query.trim() && <fieldset className="mt-2 max-h-60 overflow-auto">
                <legend className="sr-only">Matching instruments</legend>
                {matches.map(i => <label key={i.instrument_id} className="flex items-center gap-2 py-2 text-sm">
                  <input type="radio" name="instrument" checked={instrumentId===i.instrument_id} onChange={() => setInstrumentId(i.instrument_id)} />
                  {i.symbol} · {i.display_name && i.display_name + " · "}{i.venue} · {i.category}{!i.market_pair && i.instrument_id !== "OKX:USDT" && " · Manual valuation"}
                </label>)}
                {!matches.length && <p>No matching instrument.</p>}
              </fieldset>}
              <button disabled={busy || loading || !instrumentId} className="button-primary mt-4 min-h-10 disabled:opacity-50">{busy ? "Saving…" : "Create asset"}</button>
            </form>
          </section>}
        </div>}
        {authenticated && !loadingPortfolios && !portfolio && <section className="surface-card p-5"><h2 className="text-sm font-semibold">Choose a portfolio first</h2><p className="mt-1 text-sm text-secondary">Select one from the sidebar, or create a portfolio to get started.</p><button type="button" className="button-primary mt-4 min-h-10" onClick={openPortfolioForm}>Create a portfolio</button></section>}
      </div>
    </WorkspaceShell>
  );
}

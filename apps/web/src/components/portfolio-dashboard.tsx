"use client";

import { useEffect, useRef, useState, type FormEvent } from "react";
import {
  Activity,
  ArrowDownLeft,
  ArrowUpRight,
  BadgeDollarSign,
  Banknote,
  BriefcaseBusiness,
  CalendarDays,
  ChartNoAxesCombined,
  ChevronDown,
  ChevronRight,
  CircleHelp,
  Eye,
  EyeOff,
  FileSpreadsheet,
  FileUp,
  Landmark,
  LayoutDashboard,
  Menu,
  MoreHorizontal,
  Plus,
  Settings2,
  ShieldCheck,
  Sparkles,
  X,
} from "lucide-react";
import {
  Area,
  AreaChart,
  CartesianGrid,
  Cell,
  Pie,
  PieChart,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from "recharts";

type Scope = "Portfolio" | "Brokerage" | "Retirement" | "Cash accounts";
type DialogKind = "transaction" | "import" | null;

const scopes: Record<Scope, { total: number; subtitle: string }> = {
  Portfolio: { total: 248_560.18, subtitle: "Across 3 accounts" },
  Brokerage: { total: 142_880.32, subtitle: "Northstar brokerage" },
  Retirement: { total: 70_240.18, subtitle: "Long term account" },
  "Cash accounts": { total: 35_439.68, subtitle: "2 cash accounts" },
};

const allocation: Record<Scope, { name: string; value: number; color: string }[]> = {
  Portfolio: [
    { name: "US equities", value: 132_000, color: "var(--color-equity)" },
    { name: "International", value: 31_000, color: "var(--color-international)" },
    { name: "Fixed income", value: 43_240.18, color: "var(--color-bonds)" },
    { name: "Cash", value: 42_320, color: "var(--color-cash)" },
  ],
  Brokerage: [
    { name: "US equities", value: 85_000, color: "var(--color-equity)" },
    { name: "International", value: 31_000, color: "var(--color-international)" },
    { name: "Fixed income", value: 20_000, color: "var(--color-bonds)" },
    { name: "Cash", value: 6_880.32, color: "var(--color-cash)" },
  ],
  Retirement: [
    { name: "US equities", value: 47_000, color: "var(--color-equity)" },
    { name: "International", value: 0, color: "var(--color-international)" },
    { name: "Fixed income", value: 23_240.18, color: "var(--color-bonds)" },
    { name: "Cash", value: 0, color: "var(--color-cash)" },
  ],
  "Cash accounts": [
    { name: "US equities", value: 0, color: "var(--color-equity)" },
    { name: "International", value: 0, color: "var(--color-international)" },
    { name: "Fixed income", value: 0, color: "var(--color-bonds)" },
    { name: "Cash", value: 35_439.68, color: "var(--color-cash)" },
  ],
};

const holdings = [
  { name: "US equity index", symbol: "US broad market", category: "Equities", account: "Brokerage", value: 85_000, quantity: "126.42 units", color: "var(--color-equity)" },
  { name: "International index", symbol: "Developed + emerging", category: "Equities", account: "Brokerage", value: 31_000, quantity: "204.18 units", color: "var(--color-international)" },
  { name: "Treasury bond fund", symbol: "US government bonds", category: "Fixed income", account: "Brokerage", value: 20_000, quantity: "156.25 units", color: "var(--color-bonds)" },
  { name: "Cash balance", symbol: "US dollar", category: "Cash", account: "Brokerage", value: 6_880.32, quantity: "—", color: "var(--color-cash)" },
  { name: "US equity index", symbol: "US broad market", category: "Equities", account: "Retirement", value: 47_000, quantity: "69.93 units", color: "var(--color-equity)" },
  { name: "Treasury bond fund", symbol: "US government bonds", category: "Fixed income", account: "Retirement", value: 23_240.18, quantity: "181.50 units", color: "var(--color-bonds)" },
  { name: "Cash balance", symbol: "US dollar", category: "Cash", account: "Cash accounts", value: 35_439.68, quantity: "—", color: "var(--color-cash)" },
];

const chartSeries: Record<string, { month: string; value: number }[]> = {
  "1M": [
    { month: "Nov 12", value: 242_600 }, { month: "Nov 16", value: 243_100 },
    { month: "Nov 20", value: 241_900 }, { month: "Nov 24", value: 245_100 },
    { month: "Nov 28", value: 246_200 }, { month: "Dec 02", value: 245_500 },
    { month: "Dec 06", value: 247_300 }, { month: "Dec 10", value: 248_560 },
  ],
  "3M": [
    { month: "Sep 10", value: 228_200 }, { month: "Sep 24", value: 232_100 },
    { month: "Oct 08", value: 230_400 }, { month: "Oct 22", value: 238_800 },
    { month: "Nov 05", value: 237_900 }, { month: "Nov 19", value: 243_100 },
    { month: "Dec 03", value: 245_500 }, { month: "Dec 10", value: 248_560 },
  ],
  YTD: [
    { month: "Jan", value: 211_000 }, { month: "Mar", value: 218_500 },
    { month: "Apr", value: 215_900 }, { month: "Jun", value: 228_200 },
    { month: "Jul", value: 225_400 }, { month: "Sep", value: 237_800 },
    { month: "Oct", value: 235_100 }, { month: "Dec", value: 248_560 },
  ],
  "1Y": [
    { month: "Jan", value: 207_400 }, { month: "Feb", value: 211_900 },
    { month: "Mar", value: 217_100 }, { month: "Apr", value: 214_600 },
    { month: "May", value: 222_300 }, { month: "Jun", value: 228_200 },
    { month: "Jul", value: 225_400 }, { month: "Aug", value: 232_800 },
    { month: "Sep", value: 237_800 }, { month: "Oct", value: 235_100 },
    { month: "Nov", value: 242_700 }, { month: "Dec", value: 248_560 },
  ],
  All: [
    { month: "2021", value: 125_000 }, { month: "2022", value: 141_800 },
    { month: "2023", value: 168_400 }, { month: "2024", value: 193_200 },
    { month: "2025", value: 207_400 }, { month: "2026", value: 248_560 },
  ],
};

const accountCards = [
  { name: "Northstar brokerage", kind: "Investment account", value: 142_880.32, icon: BriefcaseBusiness, hint: "Updated manually" },
  { name: "Long term account", kind: "Retirement", value: 70_240.18, icon: Landmark, hint: "Updated manually" },
  { name: "Cash accounts", kind: "2 accounts", value: 35_439.68, icon: Banknote, hint: "Balances entered by you" },
];

const activityRows = [
  { title: "Monthly contribution", subtitle: "Northstar brokerage · Transfer in", account: "Brokerage", date: "Dec 06, 2026", amount: 2_000, type: "in" },
  { title: "US equity index", subtitle: "Northstar brokerage · Buy", account: "Brokerage", date: "Dec 02, 2026", amount: -1_250, type: "out" },
  { title: "Interest payment", subtitle: "Cash accounts · Income", account: "Cash accounts", date: "Nov 28, 2026", amount: 42.18, type: "in" },
];

const periods = ["1M", "3M", "YTD", "1Y", "All"];
const navItems = [
  { label: "Overview", href: "#overview", icon: LayoutDashboard },
  { label: "Holdings", href: "#holdings", icon: ChartNoAxesCombined },
  { label: "Activity", href: "#activity", icon: Activity },
  { label: "Accounts", href: "#accounts", icon: Landmark },
];

function money(value: number, digits = 0) {
  return new Intl.NumberFormat("en-US", {
    style: "currency",
    currency: "USD",
    minimumFractionDigits: digits,
    maximumFractionDigits: digits,
  }).format(value);
}

function compactMoney(value: number) {
  return `$${new Intl.NumberFormat("en-US", { maximumFractionDigits: 0 }).format(value)}`;
}

function MaskedValue({ value, visible, digits = 0 }: { value: number; visible: boolean; digits?: number }) {
  return <>{visible ? money(value, digits) : "••••••"}</>;
}

function Sidebar({ active, onNavigate, onImport, mobileOpen, onClose }: {
  active: string;
  onNavigate: (label: string) => void;
  onImport: () => void;
  mobileOpen: boolean;
  onClose: () => void;
}) {
  return (
    <>
      {mobileOpen && <button aria-label="Close navigation" className="fixed inset-0 z-30 bg-black/30 lg:hidden" onClick={onClose} />}
      <aside className={`sidebar fixed inset-y-0 left-0 z-40 flex w-[252px] flex-col px-4 py-5 text-white transition-transform duration-200 lg:translate-x-0 ${mobileOpen ? "translate-x-0" : "-translate-x-full"}`}>
        <div className="flex items-center justify-between px-2">
          <a href="#overview" className="flex min-h-11 items-center gap-3" onClick={() => { onNavigate("Overview"); onClose(); }}>
            <span className="brand-mark"><ChartNoAxesCombined size={19} strokeWidth={1.8} /></span>
            <span className="font-display text-[23px] tracking-[-0.04em]">vestora</span>
          </a>
          <button className="icon-button text-white/70 hover:bg-white/10 hover:text-white lg:hidden" aria-label="Close menu" onClick={onClose}><X size={18} /></button>
        </div>

        <div className="mt-9 px-2">
          <p className="eyebrow text-white/45">WORKSPACE</p>
          <div className="mt-3 rounded-xl border border-white/10 bg-white/[0.07] p-3">
          <div className="flex items-center gap-3">
              <div className="min-w-0">
                <p className="truncate text-sm font-medium">Personal portfolio</p>
                <p className="mt-1 text-xs text-white/50">USD reporting</p>
              </div>
            </div>
          </div>
        </div>

        <nav aria-label="Main navigation" className="mt-8 space-y-1">
          {navItems.map(({ label, href, icon: Icon }) => (
            <a key={label} href={href} onClick={() => { onNavigate(label); onClose(); }} className={`nav-link ${active === label ? "nav-link-active" : ""}`}>
              <Icon size={17} strokeWidth={1.8} />
              <span>{label}</span>
              {label === "Activity" && <span className="nav-count">3</span>}
            </a>
          ))}
          <button className="nav-link w-full" onClick={onImport}>
            <FileSpreadsheet size={17} strokeWidth={1.8} />
            <span>Workbook import</span>
          </button>
        </nav>

        <div className="mt-auto">
          <div className="source-note">
            <div className="flex items-center gap-2 text-[12px] font-medium text-[#d7e5d9]">
              <span className="source-dot" /> Demo workspace
            </div>
            <p className="mt-2 text-[11px] leading-[1.55] text-white/50">No accounts connected. Demo figures are illustrative only.</p>
          </div>
          <div className="mt-4 flex items-center gap-3 border-t border-white/10 px-2 pt-4">
            <span className="avatar">M</span>
            <span className="min-w-0 flex-1">
              <span className="block truncate text-xs font-medium">My workspace</span>
              <span className="mt-0.5 block text-[11px] text-white/45">Personal plan</span>
            </span>
            <Settings2 size={16} className="text-white/45" />
          </div>
        </div>
      </aside>
    </>
  );
}

function PortfolioChart({ scope, period, visible }: { scope: Scope; period: string; visible: boolean }) {
  const ratio = scopes[scope].total / scopes.Portfolio.total;
  const data = chartSeries[period].map((point) => ({ ...point, value: point.value * ratio }));

  return (
    <div className="chart-wrap">
      <ResponsiveContainer width="100%" height="100%">
        <AreaChart data={data} margin={{ top: 10, right: 8, left: 0, bottom: 0 }}>
          <defs>
            <linearGradient id="portfolioFill" x1="0" y1="0" x2="0" y2="1">
              <stop offset="0%" stopColor="var(--color-forest)" stopOpacity={0.15} />
              <stop offset="94%" stopColor="var(--color-forest)" stopOpacity={0} />
            </linearGradient>
          </defs>
          <CartesianGrid vertical={false} stroke="var(--color-rule)" strokeDasharray="3 5" />
          <XAxis dataKey="month" axisLine={false} tickLine={false} tick={{ fill: "var(--color-muted)", fontSize: 11 }} dy={10} minTickGap={22} />
          <YAxis hide domain={[(min: number) => Math.floor(min * 0.94), (max: number) => Math.ceil(max * 1.025)]} />
          <Tooltip
            cursor={{ stroke: "var(--color-forest)", strokeDasharray: "3 4" }}
            contentStyle={{ border: "1px solid var(--color-rule)", borderRadius: 12, boxShadow: "0 10px 28px rgba(30, 45, 38, 0.12)", fontSize: 12 }}
            formatter={(value) => [visible ? money(Number(value), 0) : "••••••", "Illustrative value"]}
            labelStyle={{ color: "var(--color-muted)", marginBottom: 4 }}
          />
          <Area type="monotone" dataKey="value" stroke="var(--color-forest)" strokeWidth={2.4} fill="url(#portfolioFill)" activeDot={{ r: 4, fill: "var(--color-forest)", stroke: "white", strokeWidth: 2 }} />
        </AreaChart>
      </ResponsiveContainer>
    </div>
  );
}

function AllocationChart({ scope, visible }: { scope: Scope; visible: boolean }) {
  const items = allocation[scope].filter((item) => item.value > 0);
  const total = scopes[scope].total;
  return (
    <div className="allocation-chart-wrap">
      <ResponsiveContainer width="100%" height="100%">
        <PieChart>
          <Pie data={items} dataKey="value" nameKey="name" innerRadius="72%" outerRadius="94%" paddingAngle={3} stroke="none" startAngle={90} endAngle={-270}>
            {items.map((item) => <Cell key={item.name} fill={item.color} />)}
          </Pie>
          <Tooltip formatter={(value) => [visible ? money(Number(value), 0) : "••••••", "Illustrative value"]} contentStyle={{ border: "1px solid var(--color-rule)", borderRadius: 12, fontSize: 12 }} />
        </PieChart>
      </ResponsiveContainer>
      <div className="donut-label">
        <span className="eyebrow">ASSETS</span>
        <strong className="tabular"><MaskedValue value={total} visible={visible} /></strong>
      </div>
    </div>
  );
}

function PrototypeDialog({ kind, onClose }: { kind: Exclude<DialogKind, null>; onClose: () => void }) {
  const ref = useRef<HTMLDialogElement>(null);
  const [complete, setComplete] = useState(false);
  const [selectedFile, setSelectedFile] = useState("");
  const [uploadError, setUploadError] = useState(false);

  useEffect(() => {
    const dialog = ref.current;
    if (dialog && !dialog.open) dialog.showModal();
  }, []);

  const isImport = kind === "import";
  const handleSubmit = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (isImport && !selectedFile) {
      setUploadError(true);
      return;
    }
    setComplete(true);
  };

  return (
    <dialog ref={ref} className="prototype-dialog" onClose={onClose} aria-labelledby="dialog-title">
      <div className="flex items-start justify-between gap-4">
        <div>
          <span className="dialog-icon">{isImport ? <FileUp size={19} /> : <Plus size={19} />}</span>
          <h2 id="dialog-title" className="mt-4 font-display text-[27px] tracking-[-0.025em] text-ink">{isImport ? "Bring in your workbook" : "Record a transaction"}</h2>
          <p className="mt-2 max-w-md text-sm leading-6 text-secondary">
            {isImport ? "Preview a workbook import and review the records before they enter your portfolio." : "Add a transaction to see how it fits into your portfolio activity."}
          </p>
        </div>
        <button className="icon-button -mr-1 -mt-1 text-muted hover:bg-canvas" aria-label="Close dialog" onClick={() => ref.current?.close()}><X size={18} /></button>
      </div>

      {complete ? (
        <div className="mt-6 rounded-xl border border-sage bg-sage/40 p-4">
          <p className="text-sm font-semibold text-forest">{isImport ? "Preview is ready" : "Transaction added to this preview"}</p>
          <p className="mt-1 text-xs leading-5 text-secondary">This prototype does not save data. Your workbook and account records have not been changed.</p>
          <button className="button-secondary mt-4" onClick={() => ref.current?.close()}>Done</button>
        </div>
      ) : (
        <form onSubmit={handleSubmit} className="mt-6 space-y-4">
          {isImport ? (
            <label className="upload-field">
              <span className="upload-icon"><FileSpreadsheet size={20} /></span>
              <span className="block text-sm font-semibold text-ink">{selectedFile || "Choose an Excel workbook"}</span>
              <span className="mt-1 block text-xs text-muted">.xlsx files · reviewed before posting</span>
              <input className="sr-only" type="file" accept=".xlsx" onChange={(event) => { setSelectedFile(event.target.files?.[0]?.name ?? ""); setUploadError(false); }} />
            </label>
          ) : (
            <>
              <label className="field-label">Transaction type
                <select className="form-control" defaultValue="Buy">
                  <option>Buy</option><option>Sell</option><option>Cash transfer</option><option>Interest</option>
                </select>
              </label>
              <label className="field-label">Asset or description
                <input className="form-control" placeholder="e.g. US equity index" required />
              </label>
              <div className="grid grid-cols-2 gap-3">
                <label className="field-label">Amount (USD)
                  <input className="form-control" type="number" min="0" step="0.01" placeholder="0.00" required />
                </label>
                <label className="field-label">Trade date
                  <input className="form-control" type="date" defaultValue="2026-12-10" required />
                </label>
              </div>
              <label className="field-label">Account
                <select className="form-control" defaultValue="Northstar brokerage">
                  <option>Northstar brokerage</option><option>Long term account</option><option>Cash accounts</option>
                </select>
              </label>
            </>
          )}
          {uploadError && <p role="alert" className="text-xs text-[#9c5745]">Choose a workbook to prepare a preview.</p>}
          <div className="flex items-center justify-end gap-2 border-t border-rule pt-4">
            <button type="button" className="button-secondary" onClick={() => ref.current?.close()}>Cancel</button>
            <button type="submit" className="button-primary">{isImport ? "Preview import" : "Add to preview"}<ChevronRight size={15} /></button>
          </div>
        </form>
      )}
      <p className="mt-4 flex items-center gap-2 text-[11px] text-muted"><ShieldCheck size={13} /> Prototype only · no data is sent or stored</p>
    </dialog>
  );
}

export default function PortfolioDashboard({ authenticated = false }: { authenticated?: boolean }) {
  const [scope, setScope] = useState<Scope>("Portfolio");
  const [period, setPeriod] = useState("1Y");
  const [showValues, setShowValues] = useState(true);
  const [active, setActive] = useState("Overview");
  const [dialog, setDialog] = useState<DialogKind>(null);
  const [mobileMenuOpen, setMobileMenuOpen] = useState(false);
  const data = allocation[scope].filter((item) => item.value > 0);
  const currentAccounts = scope === "Portfolio" ? accountCards : accountCards.filter((account) => {
    if (scope === "Brokerage") return account.name === "Northstar brokerage";
    if (scope === "Retirement") return account.name === "Long term account";
    return account.name === "Cash accounts";
  });
  const currentHoldings = scope === "Portfolio" ? holdings : holdings.filter((holding) => {
    if (scope === "Brokerage") return holding.account === "Brokerage";
    if (scope === "Retirement") return holding.account === "Retirement";
    return holding.account === "Cash accounts";
  });
  const currentActivity = scope === "Portfolio" ? activityRows : activityRows.filter((row) => {
    if (scope === "Brokerage") return row.account === "Brokerage";
    if (scope === "Retirement") return row.account === "Retirement";
    return row.account === "Cash accounts";
  });

  return (
    <div className="min-h-screen bg-canvas text-ink">
      <Sidebar active={active} onNavigate={setActive} onImport={() => setDialog("import")} mobileOpen={mobileMenuOpen} onClose={() => setMobileMenuOpen(false)} />

      <main className="min-h-screen lg:pl-[252px]">
        <header className="topbar">
          <div className="flex items-center gap-3">
            <button className="icon-button -ml-2 lg:hidden" aria-label="Open navigation" onClick={() => setMobileMenuOpen(true)}><Menu size={19} /></button>
            <span className="text-xs text-muted">Portfolio</span><ChevronRight size={13} className="text-[#b7beb8]" /><span className="text-xs font-semibold text-ink">Overview</span>
          </div>
          <div className="flex items-center gap-3">
            {authenticated && <a className="button-secondary hidden sm:inline-flex" href="/auth/logout">Sign out</a>}
            <button className="button-secondary hidden sm:inline-flex" onClick={() => setDialog("import")}><FileUp size={15} />Import workbook</button>
            <button className="button-primary" onClick={() => setDialog("transaction")}><Plus size={16} /> <span className="hidden sm:inline">Add transaction</span><span className="sm:hidden">Add</span></button>
          </div>
        </header>

        <div className="mx-auto max-w-[1440px] px-5 pb-12 pt-7 sm:px-8 lg:px-10">
          <div className="demo-banner">
            <span className="demo-banner-mark"><Sparkles size={14} /></span>
            <p><strong>Sample screen</strong><span className="hidden sm:inline"> — all amounts, holdings, and history below are fictional demo data.</span></p>
            <button aria-label="Why this is sample data" title="This prototype is not connected to an account or market data provider."><CircleHelp size={15} /></button>
          </div>

          <section id="overview" className="mt-7">
            <div className="flex flex-col justify-between gap-5 md:flex-row md:items-end">
              <div>
                <p className="eyebrow text-forest">YOUR FINANCIAL PICTURE</p>
                <h1 className="mt-2 font-display text-[34px] leading-tight tracking-[-0.035em] text-ink sm:text-[39px]">Good morning.</h1>
                <p className="mt-2 text-sm text-secondary">A considered view of what you own, and where it lives.</p>
              </div>
              <div className="flex flex-wrap items-center gap-2">
                <label className="scope-select-wrap"><Landmark size={15} /><select aria-label="Select portfolio or account" value={scope} onChange={(event) => setScope(event.target.value as Scope)}>{Object.keys(scopes).map((name) => <option key={name}>{name}</option>)}</select><ChevronDown size={14} /></label>
                <span className="as-of"><CalendarDays size={14} />Sample snapshot · Dec 10, 2026</span>
              </div>
            </div>

            <div className="mt-6 grid grid-cols-1 gap-4 xl:grid-cols-[minmax(0,1.65fr)_minmax(340px,0.9fr)]">
              <article className="surface-card overflow-hidden">
                <div className="flex flex-wrap items-start justify-between gap-4 px-5 pt-5 sm:px-7 sm:pt-6">
                  <div>
                    <div className="flex items-center gap-2 text-[13px] font-medium text-secondary">Net worth <span className="currency-tag">USD</span></div>
                    <div className="mt-2 flex flex-wrap items-baseline gap-x-3 gap-y-1">
                      <h2 className="font-display text-[40px] leading-none tracking-[-0.045em] text-ink tabular sm:text-[47px]"><MaskedValue value={scopes[scope].total} visible={showValues} digits={2} /></h2>
                      <span className="trend-pill"><ArrowUpRight size={14} />19.8%</span>
                    </div>
                    <p className="mt-2 text-xs text-muted">{scopes[scope].subtitle} <span className="mx-1.5 text-[#c5cbc5]">·</span> <span className="text-forest">Illustrative change over 1 year</span></p>
                  </div>
                  <button className="icon-button -mr-2 -mt-1 text-muted" aria-label={showValues ? "Hide portfolio values" : "Show portfolio values"} onClick={() => setShowValues(!showValues)}>{showValues ? <Eye size={17} /> : <EyeOff size={17} />}</button>
                </div>

                <div className="mt-4 flex flex-wrap items-center justify-between gap-3 border-t border-rule px-5 pt-4 sm:px-7">
                  <div className="flex items-center gap-2 text-xs text-secondary"><span className="legend-line" />Illustrative portfolio value <span className="info-dot" title="This series is fictional and does not use provider data."><CircleHelp size={13} /></span></div>
                  <div className="period-switch" role="group" aria-label="Chart period">
                    {periods.map((option) => <button key={option} aria-pressed={period === option} className={period === option ? "period-active" : ""} onClick={() => setPeriod(option)}>{option}</button>)}
                  </div>
                </div>
                <div className="px-2 pb-3 pt-2 sm:px-4"><PortfolioChart scope={scope} period={period} visible={showValues} /></div>
                <div className="chart-footnote"><span>Illustrative values only</span><span>Source timing is not modeled</span></div>
              </article>

              <article className="surface-card flex flex-col px-5 pb-5 pt-5 sm:px-6 sm:pt-6">
                <div className="flex items-start justify-between gap-2">
                  <div><p className="eyebrow">ALLOCATION</p><h2 className="mt-1.5 text-[16px] font-semibold tracking-[-0.02em]">Where it sits</h2></div>
                  <MoreHorizontal size={18} aria-hidden="true" className="-mr-1 text-muted" />
                </div>
                <p className="mt-1 text-xs text-muted">By asset class · {scope.toLowerCase()}</p>
                <div className="mt-1 flex flex-1 flex-col items-center sm:flex-row sm:justify-between sm:gap-3 xl:flex-col xl:gap-0 2xl:flex-row 2xl:gap-3">
                  <AllocationChart scope={scope} visible={showValues} />
                  <div className="w-full space-y-3 sm:max-w-[210px] xl:max-w-none 2xl:max-w-[210px]">
                    {data.map((item) => {
                      const share = (item.value / scopes[scope].total) * 100;
                      return <div key={item.name} className="flex items-center gap-2.5">
                        <span className="allocation-swatch" style={{ background: item.color }} />
                        <span className="min-w-0 flex-1 truncate text-xs text-secondary">{item.name}</span>
                        <span className="w-[35px] text-right text-[11px] tabular text-muted">{share.toFixed(0)}%</span>
                      </div>;
                    })}
                  </div>
                </div>
                <a className="subtle-link mt-3 border-t border-rule pt-4" href="#holdings" onClick={() => setActive("Holdings")}>See holdings <ChevronRight size={14} /></a>
              </article>
            </div>

            <div className="mt-4 grid grid-cols-1 gap-4 lg:grid-cols-[minmax(0,1.45fr)_minmax(340px,0.8fr)]">
              <article id="holdings" className="surface-card overflow-hidden">
                <div className="flex items-center justify-between gap-3 px-5 py-5 sm:px-6">
                  <div><p className="eyebrow">POSITIONS</p><h2 className="mt-1.5 text-[16px] font-semibold tracking-[-0.02em]">Your holdings</h2></div>
                  <a className="subtle-link" href="#holdings">View all <ChevronRight size={14} /></a>
                </div>
                <div className="table-scroll">
                  <table className="data-table">
                    <thead><tr><th>Holding</th><th>Account</th><th>Quantity</th><th className="text-right">Value · sample</th></tr></thead>
                    <tbody>{currentHoldings.map((holding) => <tr key={`${holding.name}-${holding.account}`}>
                      <td><div className="flex min-w-[190px] items-center gap-3"><span className="holding-mark" style={{ background: holding.color }}><span /></span><span><span className="block text-[13px] font-medium text-ink">{holding.name}</span><span className="mt-0.5 block text-[11px] text-muted">{holding.symbol}</span></span></div></td>
                      <td><span className="table-secondary">{holding.account}</span></td>
                      <td><span className="table-secondary tabular">{holding.quantity}</span></td>
                      <td className="text-right"><span className="tabular text-[13px] font-medium text-ink"><MaskedValue value={holding.value} visible={showValues} /></span></td>
                    </tr>)}</tbody>
                  </table>
                </div>
                <div className="table-endnote"><BadgeDollarSign size={14} /> Prices and quantities are examples, not provider quotes.</div>
              </article>

              <article id="accounts" className="surface-card">
                <div className="flex items-center justify-between px-5 py-5 sm:px-6">
                  <div><p className="eyebrow">CUSTODY</p><h2 className="mt-1.5 text-[16px] font-semibold tracking-[-0.02em]">Accounts</h2></div>
                  <MoreHorizontal size={18} aria-hidden="true" className="text-muted" />
                </div>
                <div className="divide-y divide-rule px-5 sm:px-6">
                  {currentAccounts.map(({ name, kind, value, icon: Icon, hint }) => <div key={name} className="flex items-center gap-3 py-4 first:pt-0 last:pb-4">
                    <span className="account-icon"><Icon size={17} strokeWidth={1.8} /></span>
                    <span className="min-w-0 flex-1"><span className="block truncate text-[13px] font-medium text-ink">{name}</span><span className="mt-1 block text-[11px] text-muted">{kind} · {hint}</span></span>
                    <span className="text-[13px] font-medium tabular text-ink"><MaskedValue value={value} visible={showValues} /></span>
                  </div>)}
                </div>
                <a className="subtle-link mx-5 mt-1 border-t border-rule pt-4 sm:mx-6" href="#accounts">Manage accounts <ChevronRight size={14} /></a>
              </article>
            </div>

            <article id="activity" className="surface-card mt-4 overflow-hidden">
              <div className="flex items-center justify-between gap-3 px-5 py-5 sm:px-6">
                <div><p className="eyebrow">LEDGER</p><h2 className="mt-1.5 text-[16px] font-semibold tracking-[-0.02em]">Recent activity</h2></div>
                <a className="subtle-link" href="#activity">Full activity <ChevronRight size={14} /></a>
              </div>
              <div className="divide-y divide-rule px-5 sm:px-6">
                {currentActivity.length ? currentActivity.map((row) => <div key={row.title} className="flex items-center gap-3 py-3.5 first:pt-0">
                  <span className={`activity-icon ${row.type === "in" ? "activity-in" : "activity-out"}`}>{row.type === "in" ? <ArrowDownLeft size={16} /> : <ArrowUpRight size={16} />}</span>
                  <span className="min-w-0 flex-1"><span className="block truncate text-[13px] font-medium text-ink">{row.title}</span><span className="mt-0.5 block truncate text-[11px] text-muted">{row.subtitle}</span></span>
                  <span className="hidden text-right text-[11px] text-muted sm:block">{row.date}</span>
                  <span className={`w-[104px] text-right text-[13px] font-medium tabular ${row.type === "in" ? "text-forest" : "text-ink"}`}>{row.amount > 0 ? "+" : "−"}{showValues ? money(Math.abs(row.amount), 2) : "••••••"}</span>
                  <span className="sample-tag">SAMPLE</span>
                </div>) : <p className="py-6 text-xs text-muted">No example activity for this account yet.</p>}
              </div>
            </article>

            <footer className="mt-7 flex flex-col gap-2 border-t border-rule py-4 text-[11px] text-muted sm:flex-row sm:items-center sm:justify-between">
              <span className="flex items-center gap-2"><ShieldCheck size={14} className="text-forest" /> Private by design · You control the records</span>
              <span>Prototype preview · No live provider data</span>
            </footer>
          </section>
        </div>
      </main>

      {dialog && <PrototypeDialog key={dialog} kind={dialog} onClose={() => setDialog(null)} />}
    </div>
  );
}

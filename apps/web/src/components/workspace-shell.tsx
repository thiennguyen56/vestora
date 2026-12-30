"use client";

import { useEffect, useState, type ReactNode } from "react";
import {
  BriefcaseBusiness,
  ChartPie,
  ChartColumn,
  Layers,
  Box,
  ArrowLeftRight,
  Settings,
  LogOut,
  Eye,
  EyeOff,
  ChevronDown,
  FileSpreadsheet,
  Landmark,
  LayoutDashboard,
  Menu,
  Plus,
  X,
} from "lucide-react";
import { usePreferences } from "./preferences";
import {
  MAX_PORTFOLIOS_PER_USER,
  useWorkspacePortfolio,
} from "@/components/workspace-portfolio";

export type Page =
  | "Dashboard"
  | "Holdings"
  | "Transactions"
  | "Assets"
  | "Settings"
  | "Allocation"
  | "Market data"
  | "Accounts"
  | "Workbook import";

function WorkspaceLayout({
  activePage,
  authenticated,
  children,
}: {
  activePage: Page;
  authenticated: boolean;
  children: ReactNode;
}) {
  const [mobileOpen, setMobileOpen] = useState(false);
  const [portfolioMenuOpen, setPortfolioMenuOpen] = useState(false);
  const {
    portfolios,
    selectedPortfolioId,
    selectPortfolio,
    createPortfolio,
    creatingPortfolioForm,
    openPortfolioForm,
    closePortfolioForm,
    loadingPortfolios,
    portfolioError,
  } = useWorkspacePortfolio();
  const selectedPortfolio = portfolios.find(
    (portfolio) => portfolio.id === selectedPortfolioId,
  );
  const [portfolioName, setPortfolioName] = useState("");
  const [creatingPortfolio, setCreatingPortfolio] = useState(false);
  const [createError, setCreateError] = useState("");
  const duplicateNames = new Set(
    portfolios
      .filter(
        (portfolio) =>
          portfolios.filter((item) => item.name === portfolio.name).length > 1,
      )
      .map((portfolio) => portfolio.name),
  );
  function portfolioLabel(portfolio: (typeof portfolios)[number]) {
    const isPostmanName = portfolio.name.match(
      /^(Vestora Postman)\s+[0-9a-f]{8}-[0-9a-f-]{27}$/i,
    );
    const name = isPostmanName ? isPostmanName[1] : portfolio.name;
    return duplicateNames.has(portfolio.name)
      ? `${name} · ${portfolio.id.slice(-4).toUpperCase()}`
      : name;
  }
  const { name, hidden, setHidden } = usePreferences();
  const navigation = [
    { label: "Dashboard" as const, href: "/", icon: LayoutDashboard },
    { label: "Holdings", href: "/holdings", icon: Layers },
    { label: "Transactions", href: "/transactions", icon: ArrowLeftRight },
    { label: "Accounts" as const, href: "/accounts", icon: Landmark },
    { label: "Assets", href: "/assets", icon: Box },
    { label: "Allocation", href: "/allocation", icon: ChartPie },
    {
      label: "Workbook import" as const,
      href: "/imports",
      icon: FileSpreadsheet,
    },
    { label: "Market data", href: "/market-data", icon: ChartColumn },
  ];

  useEffect(() => {
    if (!creatingPortfolioForm) return;
    function handleEscape(event: KeyboardEvent) {
      if (event.key === "Escape") closePortfolioForm();
    }
    window.addEventListener("keydown", handleEscape);
    return () => window.removeEventListener("keydown", handleEscape);
  }, [creatingPortfolioForm, closePortfolioForm]);

  useEffect(() => {
    if (!portfolioMenuOpen) return;
    function handleEscape(event: KeyboardEvent) {
      if (event.key === "Escape") setPortfolioMenuOpen(false);
    }
    window.addEventListener("keydown", handleEscape);
    return () => window.removeEventListener("keydown", handleEscape);
  }, [portfolioMenuOpen]);

  async function submitPortfolio(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setCreatingPortfolio(true);
    setCreateError("");
    try {
      await createPortfolio(portfolioName);
      setPortfolioName("");
      setMobileOpen(false);
    } catch (reason) {
      setCreateError((reason as Error).message);
    } finally {
      setCreatingPortfolio(false);
    }
  }

  return (
    <div className="min-h-screen bg-canvas text-ink">
      {mobileOpen && (
        <button
          aria-label="Close navigation"
          className="fixed inset-0 z-30 bg-ink/35 lg:hidden"
          onClick={() => setMobileOpen(false)}
        />
      )}
      <aside
        className={`sidebar fixed inset-y-0 left-0 z-40 flex w-[248px] flex-col overflow-y-auto px-4 py-5 text-white transition-transform duration-200 lg:translate-x-0 ${mobileOpen ? "translate-x-0" : "-translate-x-full"}`}
      >
        <a href="/" className="flex min-h-11 items-center gap-3 px-2">
          <svg width="38" height="30" viewBox="0 0 40 30" aria-hidden="true">
            <path fill="#78c695" d="M0 3h9q2 0 4 3l12 21H14z" />
            <path fill="#a8edb8" d="M14 27 26 6q2-3 5-3h9L26 27z" />
          </svg>
          <span className="font-display text-[30px] font-bold tracking-tight">
            Vestora
          </span>
        </a>
        {authenticated && (
          <div className="mt-6">
            <div className="relative">
              <button
                id="workspace-portfolio"
                type="button"
                aria-label="Current portfolio"
                aria-haspopup="listbox"
                aria-expanded={portfolioMenuOpen}
                disabled={loadingPortfolios || creatingPortfolioForm}
                onClick={() => setPortfolioMenuOpen((open) => !open)}
                title={selectedPortfolio?.name}
                className="flex w-full items-center gap-2 rounded-lg border border-white/40 px-2.5 py-3 text-left text-sm"
              >
                <BriefcaseBusiness size={17} className="shrink-0" />
                <span className="min-w-0 flex-1 truncate">
                  {loadingPortfolios
                    ? "Loading…"
                    : selectedPortfolio
                      ? portfolioLabel(selectedPortfolio)
                      : "Choose portfolio"}
                </span>
                <ChevronDown
                  aria-hidden="true"
                  size={15}
                  className={`shrink-0 text-white/60 transition-transform ${portfolioMenuOpen ? "rotate-180" : ""}`}
                />
              </button>
              {portfolioMenuOpen && (
                <>
                  <button
                    type="button"
                    tabIndex={-1}
                    aria-label="Close portfolio menu"
                    onClick={() => setPortfolioMenuOpen(false)}
                    className="fixed inset-0 z-30 cursor-default"
                  />
                  <div
                    role="listbox"
                    aria-label="Choose a portfolio"
                    className="absolute left-0 right-0 top-full z-50 mt-2 max-h-[55dvh] overflow-y-auto rounded-xl border border-white/10 bg-[#173b30] p-1.5 shadow-xl"
                  >
                    {portfolios.map((portfolio) => (
                      <button
                        key={portfolio.id}
                        type="button"
                        role="option"
                        aria-selected={portfolio.id === selectedPortfolioId}
                        onClick={() => {
                          selectPortfolio(portfolio.id);
                          setPortfolioMenuOpen(false);
                        }}
                        className={`flex min-h-11 w-full items-center justify-between gap-2 rounded-lg px-2.5 py-2 text-left text-xs transition hover:bg-white/10 ${portfolio.id === selectedPortfolioId ? "bg-white/10 text-white" : "text-white/75"}`}
                      >
                        <span className="min-w-0 truncate font-medium">
                          {portfolioLabel(portfolio)}
                        </span>
                        <span className="shrink-0 text-[10px] text-white/45">
                          {portfolio.reporting_currency}
                        </span>
                      </button>
                    ))}
                    <div className="my-1 border-t border-white/10" />
                    {portfolios.length < MAX_PORTFOLIOS_PER_USER ? (
                      <button
                        type="button"
                        onClick={() => {
                          setPortfolioMenuOpen(false);
                          openPortfolioForm();
                        }}
                        className="flex min-h-10 w-full items-center gap-2 rounded-lg px-2.5 text-left text-xs font-semibold text-[#d8e3bd] transition hover:bg-white/10"
                      >
                        <Plus size={14} />
                        Create portfolio
                      </button>
                    ) : (
                      <p className="px-2.5 py-3 text-[11px] leading-4 text-white/50">
                        Portfolio limit reached ({MAX_PORTFOLIOS_PER_USER}).
                      </p>
                    )}
                  </div>
                </>
              )}
            </div>
            {!loadingPortfolios &&
              !selectedPortfolio &&
              !creatingPortfolioForm && (
                <button
                  type="button"
                  onClick={openPortfolioForm}
                  className="mt-2 text-xs font-medium text-[#d8e3bd] hover:text-white"
                >
                  Create your first portfolio
                </button>
              )}
            {portfolioError && (
              <p role="alert" className="mt-2 text-xs leading-5 text-[#f0c9be]">
                {portfolioError}
              </p>
            )}
          </div>
        )}

        <nav aria-label="Main navigation" className="mt-7 space-y-1">
          {navigation.map(({ label, href, icon: Icon }) => (
            <a
              key={label}
              href={href}
              aria-current={activePage === label ? "page" : undefined}
              onClick={() => setMobileOpen(false)}
              className={`nav-link ${activePage === label ? "nav-link-active" : ""}`}
            >
              <Icon size={17} strokeWidth={1.8} />
              <span>{label}</span>
            </a>
          ))}
        </nav>
        <div className="relative mt-auto pt-12">
          <svg
            aria-hidden="true"
            viewBox="0 0 248 130"
            className="pointer-events-none absolute inset-x-0 bottom-20 -mx-4 w-[248px] opacity-35"
          >
            {Array.from({ length: 16 }, (_, i) => (
              <path
                key={i}
                d={`M-5 ${55 + i * 4} C65 ${110 - i * 4},135 ${-45 + i * 8},185 ${25 + i * 5} S240 62,265 ${10 + i * 4}`}
                fill="none"
                stroke="#8ce3ab"
                strokeWidth=".65"
              />
            ))}
          </svg>
          <a
            href="/settings"
            className={`nav-link ${activePage === "Settings" ? "nav-link-active" : ""}`}
          >
            <Settings size={18} /> Settings
          </a>
          {authenticated && (
            <div className="mt-2 flex items-center gap-2 border-t border-white/15 pt-4">
              <span className="avatar shrink-0">
                {name
                  .split(" ")
                  .slice(0, 2)
                  .map((word) => word[0])
                  .join("")
                  .toUpperCase()}
              </span>
              <span className="flex-1 truncate text-sm">{name}</span>
              <button
                aria-label={hidden ? "Show balances" : "Hide balances"}
                onClick={() => setHidden(!hidden)}
              >
                {hidden ? <EyeOff size={17} /> : <Eye size={17} />}
              </button>
              <a aria-label="Sign out" title="Sign out" href="/auth/logout">
                <LogOut size={17} />
              </a>
            </div>
          )}
        </div>
      </aside>

      {creatingPortfolioForm && (
        <div
          className="fixed inset-0 z-[60] flex items-center justify-center bg-[#13251d]/55 p-4"
          onMouseDown={(event) => {
            if (event.target === event.currentTarget && !creatingPortfolio)
              closePortfolioForm();
          }}
        >
          <section
            role="dialog"
            aria-modal="true"
            aria-labelledby="create-portfolio-title"
            className="w-full max-w-[440px] rounded-2xl border border-[#e0e6df] bg-white p-6 text-ink shadow-2xl sm:p-7"
          >
            <div className="flex items-start justify-between gap-4">
              <div>
                <p className="eyebrow text-forest">PORTFOLIO</p>
                <h2
                  id="create-portfolio-title"
                  className="mt-2 font-display text-2xl tracking-[-0.025em]"
                >
                  Create a portfolio
                </h2>
                <p className="mt-2 text-sm leading-5 text-secondary">
                  Give this group of accounts a name. You can add accounts and
                  assets next.
                </p>
              </div>
              <button
                type="button"
                aria-label="Close dialog"
                disabled={creatingPortfolio}
                onClick={() => {
                  closePortfolioForm();
                  setCreateError("");
                }}
                className="icon-button -mr-2 -mt-2 shrink-0"
              >
                <X size={17} />
              </button>
            </div>
            <form className="mt-5 space-y-4" onSubmit={submitPortfolio}>
              <label
                htmlFor="new-workspace-portfolio"
                className="block text-xs font-semibold text-secondary"
              >
                Portfolio name
                <input
                  id="new-workspace-portfolio"
                  autoFocus
                  required
                  maxLength={100}
                  value={portfolioName}
                  onChange={(event) => setPortfolioName(event.target.value)}
                  placeholder="For example, Long-term investments"
                  className="mt-1.5 min-h-11 w-full rounded-lg border border-[#d2dbd1] bg-white px-3 text-sm text-ink outline-none transition placeholder:text-[#929b93] focus:border-forest focus:ring-2 focus:ring-[#315d46]/15"
                />
              </label>
              <div className="flex items-center justify-between rounded-lg bg-[#f5f7f3] px-3 py-2.5">
                <span className="text-xs font-medium text-secondary">
                  Reporting currency
                </span>
                <span className="rounded-md bg-white px-2 py-1 text-xs font-semibold text-ink">
                  USD
                </span>
              </div>
              {createError && (
                <p
                  role="alert"
                  className="rounded-lg border border-[#e4c8c0] bg-[#fff8f5] p-3 text-sm text-[#754838]"
                >
                  {createError}
                </p>
              )}
              <div className="flex flex-col-reverse gap-2 pt-1 sm:flex-row sm:justify-end">
                <button
                  type="button"
                  disabled={creatingPortfolio}
                  onClick={() => {
                    closePortfolioForm();
                    setCreateError("");
                  }}
                  className="button-secondary min-h-11 justify-center"
                >
                  Cancel
                </button>
                <button
                  disabled={creatingPortfolio || !portfolioName.trim()}
                  className="button-primary min-h-11 justify-center disabled:opacity-50"
                >
                  <Plus size={15} />
                  {creatingPortfolio ? "Creating…" : "Create portfolio"}
                </button>
              </div>
            </form>
          </section>
        </div>
      )}

      <div className="min-h-screen lg:pl-[248px]">
        <header className="topbar lg:!hidden">
          <div className="flex items-center gap-3">
            <button
              className="icon-button -ml-2 lg:hidden"
              aria-label="Open navigation"
              onClick={() => setMobileOpen(true)}
            >
              <Menu size={19} />
            </button>
            <span className="text-xs text-muted">Vestora</span>
            <span aria-hidden="true" className="text-[#b7beb8]">
              /
            </span>
            <span className="text-xs font-semibold text-ink">{activePage}</span>
          </div>
        </header>
        <div className="mx-auto max-w-[1480px] px-5 pb-14 pt-8 sm:px-8 lg:px-10">
          {children}
        </div>
      </div>
      {mobileOpen && (
        <button
          className="icon-button fixed right-4 top-3 z-50 bg-white lg:hidden"
          aria-label="Close navigation"
          onClick={() => setMobileOpen(false)}
        >
          <X size={18} />
        </button>
      )}
    </div>
  );
}

export default function WorkspaceShell(props: {
  activePage: Page;
  authenticated: boolean;
  children: ReactNode;
}) {
  return <WorkspaceLayout {...props} />;
}

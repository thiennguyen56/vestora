"use client";

import { createContext, useCallback, useContext, useEffect, useMemo, useState, type ReactNode } from "react";

export type WorkspacePortfolio = { id: string; name: string; reporting_currency: string };
export const MAX_PORTFOLIOS_PER_USER = 10;
export const MAX_ACCOUNTS_PER_PORTFOLIO = 50;

type WorkspacePortfolioContextValue = {
  portfolios: WorkspacePortfolio[];
  selectedPortfolioId: string;
  selectPortfolio: (id: string) => void;
  createPortfolio: (name: string) => Promise<void>;
  creatingPortfolioForm: boolean;
  openPortfolioForm: () => void;
  closePortfolioForm: () => void;
  loadingPortfolios: boolean;
  portfolioError: string;
};

const WorkspacePortfolioContext = createContext<WorkspacePortfolioContextValue | null>(null);

export function WorkspacePortfolioProvider({ authenticated, children }: { authenticated: boolean; children: ReactNode }) {
  const [portfolios, setPortfolios] = useState<WorkspacePortfolio[]>([]);
  const [selectedPortfolioId, setSelectedPortfolioId] = useState("");
  const [creatingPortfolioForm, setCreatingPortfolioForm] = useState(false);
  const [loadingPortfolios, setLoadingPortfolios] = useState(authenticated);
  const [portfolioError, setPortfolioError] = useState("");

  useEffect(() => {
    if (!authenticated) return;
    let active = true;
    setLoadingPortfolios(true);
    fetch("/api/backend/portfolios", { cache: "no-store" })
      .then(async (response) => {
        if (!response.ok) throw new Error(`Could not load portfolios (${response.status}).`);
        return response.json() as Promise<WorkspacePortfolio[]>;
      })
      .then((items) => {
        if (!active) return;
        setPortfolios(items);
        const requestedId = new URLSearchParams(window.location.search).get("portfolioId");
        const savedId = window.localStorage.getItem("vestora.selectedPortfolioId");
        const selected = items.find((item) => item.id === requestedId)
          ?? items.find((item) => item.id === savedId)
          ?? items.find((item) => item.name === "Investment Account")
          ?? (items.length === 1 ? items[0] : undefined);
        setSelectedPortfolioId(selected?.id ?? "");
        if (selected) window.localStorage.setItem("vestora.selectedPortfolioId", selected.id);
      })
      .catch((reason: Error) => { if (active) setPortfolioError(reason.message); })
      .finally(() => { if (active) setLoadingPortfolios(false); });
    return () => { active = false; };
  }, [authenticated]);

  const applySelection = useCallback((id: string) => {
    setSelectedPortfolioId(id);
    window.localStorage.setItem("vestora.selectedPortfolioId", id);
    const params = new URLSearchParams(window.location.search);
    params.set("portfolioId", id);
    window.history.replaceState(null, "", `${window.location.pathname}?${params.toString()}`);
  }, []);

  const selectPortfolio = useCallback((id: string) => {
    if (!portfolios.some((portfolio) => portfolio.id === id)) return;
    applySelection(id);
  }, [applySelection, portfolios]);

  const createPortfolio = useCallback(async (name: string) => {
    if (portfolios.length >= MAX_PORTFOLIOS_PER_USER) {
      throw new Error(`You can have up to ${MAX_PORTFOLIOS_PER_USER} portfolios.`);
    }
    const response = await fetch("/api/backend/portfolios", {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ name: name.trim(), reporting_currency: "USD" }),
    });
    if (!response.ok) {
      const body = await response.json().catch(() => ({}));
      throw new Error(body.error ?? `Could not create portfolio (${response.status}).`);
    }
    const created = await response.json() as WorkspacePortfolio;
    setPortfolios((current) => [...current, created]);
    applySelection(created.id);
    setCreatingPortfolioForm(false);
  }, [applySelection, portfolios.length]);

  const openPortfolioForm = useCallback(() => setCreatingPortfolioForm(true), []);
  const closePortfolioForm = useCallback(() => setCreatingPortfolioForm(false), []);

  const value = useMemo(() => ({
    portfolios,
    selectedPortfolioId,
    selectPortfolio,
    createPortfolio,
    creatingPortfolioForm,
    openPortfolioForm,
    closePortfolioForm,
    loadingPortfolios,
    portfolioError,
  }), [portfolios, selectedPortfolioId, selectPortfolio, createPortfolio, creatingPortfolioForm, openPortfolioForm, closePortfolioForm, loadingPortfolios, portfolioError]);

  return <WorkspacePortfolioContext.Provider value={value}>{children}</WorkspacePortfolioContext.Provider>;
}

export function useWorkspacePortfolio() {
  const context = useContext(WorkspacePortfolioContext);
  if (!context) throw new Error("useWorkspacePortfolio must be used inside WorkspacePortfolioProvider.");
  return context;
}

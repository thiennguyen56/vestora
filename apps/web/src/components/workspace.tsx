import { auth0Client, auth0ConfigurationStatus } from "@/lib/auth0";
import { WorkspacePortfolioProvider } from "./workspace-portfolio";
import { PreferencesProvider } from "./preferences";
import AccountManagement from "./account-management";
import ImportReview from "./import-review";
import PortfolioOverview from "./portfolio-overview";
import SignInPage from "./sign-in-page";
import type { Page } from "./workspace-shell";

export default async function Workspace({ page }: { page: Page }) {
  const status = auth0ConfigurationStatus();
  if (status === "incomplete") return <SignInPage configurationIncomplete />;
  const session = status === "ready" ? await auth0Client().getSession() : null;
  if (status === "ready" && !session) return <SignInPage />;
  const user = session?.user;
  return (
    <PreferencesProvider
      userId={user?.sub ?? "guest"}
      name={user?.name || user?.nickname || "My profile"}
    >
      <WorkspacePortfolioProvider authenticated={!!user}>
        {page === "Workbook import" ? (
          <ImportReview authenticated={!!user} />
        ) : page === "Accounts" || page === "Assets" ? (
          <AccountManagement page={page} authenticated={!!user} />
        ) : (
          <PortfolioOverview page={page} authenticated={!!user} />
        )}
      </WorkspacePortfolioProvider>
    </PreferencesProvider>
  );
}

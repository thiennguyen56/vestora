import PortfolioDashboard from "@/components/portfolio-dashboard";
import SignInPage from "@/components/sign-in-page";
import { auth0Client, auth0ConfigurationStatus } from "@/lib/auth0";

export const dynamic = "force-dynamic";

export default function Home() {
  return <HomeContent />;
}

async function HomeContent() {
  const authStatus = auth0ConfigurationStatus();
  if (authStatus === "disabled") {
    return <PortfolioDashboard />;
  }
  if (authStatus === "incomplete") {
    return <SignInPage configurationIncomplete />;
  }

  const session = await auth0Client().getSession();
  if (!session) {
    return <SignInPage />;
  }

  return <PortfolioDashboard authenticated />;
}

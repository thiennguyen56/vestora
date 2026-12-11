import { NextResponse, type NextRequest } from "next/server";
import { auth0Client, auth0ConfigurationStatus } from "@/lib/auth0";

export async function proxy(request: NextRequest) {
  const authStatus = auth0ConfigurationStatus();
  if (authStatus === "disabled") {
    return NextResponse.next();
  }
  if (authStatus === "incomplete") {
    return NextResponse.json({ error: "Auth0 configuration is incomplete" }, { status: 503 });
  }

  return auth0Client().middleware(request);
}

export const config = {
  matcher: ["/((?!_next/static|_next/image|favicon.ico|sitemap.xml|robots.txt).*)"],
};

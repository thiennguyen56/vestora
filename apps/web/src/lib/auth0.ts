import { Auth0Client } from "@auth0/nextjs-auth0/server";

const requiredAuth0Settings = [
  "AUTH0_DOMAIN",
  "AUTH0_CLIENT_ID",
  "AUTH0_CLIENT_SECRET",
  "AUTH0_SECRET",
  "AUTH0_API_AUDIENCE",
] as const;

let client: Auth0Client | undefined;

export function auth0ConfigurationStatus() {
  const configuredCount = requiredAuth0Settings.filter((name) => Boolean(process.env[name]?.trim())).length;
  if (configuredCount === 0) return "disabled";
  if (configuredCount === requiredAuth0Settings.length) return "ready";
  return "incomplete";
}

export function isAuthConfigured() {
  return auth0ConfigurationStatus() === "ready";
}

export function auth0Client() {
  if (!isAuthConfigured()) {
    throw new Error("Auth0 is not configured. Set the AUTH0_* environment variables.");
  }

  client ??= new Auth0Client({
    authorizationParameters: {
      audience: process.env.AUTH0_API_AUDIENCE,
      scope: "openid profile email",
    },
  });

  return client;
}

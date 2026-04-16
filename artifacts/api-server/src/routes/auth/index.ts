import { Router, type IRouter, type Request, type Response } from "express";
import {
  generateRegistrationOptions,
  verifyRegistrationResponse,
  generateAuthenticationOptions,
  verifyAuthenticationResponse,
} from "@simplewebauthn/server";
import type {
  RegistrationResponseJSON,
  AuthenticationResponseJSON,
  AuthenticatorTransportFuture,
} from "@simplewebauthn/server";
import { db, passkeyCredentials } from "@workspace/db";
import { eq } from "drizzle-orm";
import crypto from "crypto";

const router: IRouter = Router();

function getRpConfig(req: Request) {
  const domains = process.env.REPLIT_DOMAINS ?? "";
  const firstDomain = domains.split(",")[0]?.trim();
  const host = firstDomain || req.hostname || "localhost";
  const rpID = host;
  const origin = `https://${host}`;
  return { rpID, origin, rpName: "Cerebras Chat" };
}

/* In-memory challenge store (userId → challenge, expires in 5min) */
const challengeStore = new Map<string, { challenge: string; expires: number }>();
const CHALLENGE_USER_ID = "cerebras-chat-user";

function setChallenge(challenge: string) {
  challengeStore.set(CHALLENGE_USER_ID, { challenge, expires: Date.now() + 5 * 60 * 1000 });
}

function getChallenge(): string | null {
  const entry = challengeStore.get(CHALLENGE_USER_ID);
  if (!entry) return null;
  if (Date.now() > entry.expires) { challengeStore.delete(CHALLENGE_USER_ID); return null; }
  challengeStore.delete(CHALLENGE_USER_ID);
  return entry.challenge;
}

/* Session store (token → expiry) */
export const sessionStore = new Map<string, number>();
const SESSION_TTL = 24 * 60 * 60 * 1000; // 24h

export function createSession(): string {
  const token = crypto.randomBytes(32).toString("hex");
  sessionStore.set(token, Date.now() + SESSION_TTL);
  return token;
}

export function validateSession(token: string | undefined): boolean {
  if (!token) return false;
  const exp = sessionStore.get(token);
  if (!exp) return false;
  if (Date.now() > exp) { sessionStore.delete(token); return false; }
  return true;
}

export function destroySession(token: string) {
  sessionStore.delete(token);
}

const SESSION_COOKIE = "ccs_session";

/* ── GET /auth/config ─────────────────────────────────── */
router.get("/auth/config", async (req, res) => {
  const creds = await db.select().from(passkeyCredentials).limit(1);
  const { rpID } = getRpConfig(req);
  res.json({ registered: creds.length > 0, rpID });
});

/* ── GET /auth/status ─────────────────────────────────── */
router.get("/auth/status", (req, res) => {
  const token = req.cookies?.[SESSION_COOKIE];
  res.json({ authenticated: validateSession(token) });
});

/* ── POST /auth/register/start ────────────────────────── */
router.post("/auth/register/start", async (req, res) => {
  const { rpID, rpName } = getRpConfig(req);

  const existingCreds = await db.select().from(passkeyCredentials);
  const excludeCredentials = existingCreds.map((c) => ({
    id: c.credentialId,
    transports: c.transports
      ? (c.transports.split(",") as AuthenticatorTransportFuture[])
      : undefined,
  }));

  const options = await generateRegistrationOptions({
    rpName,
    rpID,
    userID: new TextEncoder().encode(CHALLENGE_USER_ID),
    userName: "cerebras-chat",
    userDisplayName: "Cerebras Chat User",
    attestationType: "none",
    excludeCredentials,
    authenticatorSelection: {
      residentKey: "preferred",
      userVerification: "preferred",
    },
  });

  setChallenge(options.challenge);
  res.json(options);
});

/* ── POST /auth/register/finish ───────────────────────── */
router.post("/auth/register/finish", async (req: Request, res: Response) => {
  const { origin } = getRpConfig(req);
  const { rpID } = getRpConfig(req);
  const body = req.body as RegistrationResponseJSON;

  const expectedChallenge = getChallenge();
  if (!expectedChallenge) { res.status(400).json({ error: "Challenge expired or missing" }); return; }

  let verification;
  try {
    verification = await verifyRegistrationResponse({
      response: body,
      expectedChallenge,
      expectedOrigin: origin,
      expectedRPID: rpID,
    });
  } catch (err) {
    res.status(400).json({ error: String(err) });
    return;
  }

  if (!verification.verified || !verification.registrationInfo) {
    res.status(400).json({ error: "Registration verification failed" });
    return;
  }

  const { credential } = verification.registrationInfo;
  const { id: credentialId, publicKey, counter, transports } = credential;

  await db.insert(passkeyCredentials).values({
    credentialId,
    credentialPublicKey: Buffer.from(publicKey).toString("base64"),
    counter,
    transports: transports?.join(","),
  });

  const token = createSession();
  res.cookie(SESSION_COOKIE, token, {
    httpOnly: true,
    secure: true,
    sameSite: "strict",
    maxAge: SESSION_TTL,
  });
  res.json({ verified: true });
});

/* ── POST /auth/login/start ───────────────────────────── */
router.post("/auth/login/start", async (req, res) => {
  const { rpID } = getRpConfig(req);
  const existingCreds = await db.select().from(passkeyCredentials);

  if (existingCreds.length === 0) {
    res.status(400).json({ error: "No passkeys registered. Please register first." });
    return;
  }

  const allowCredentials = existingCreds.map((c) => ({
    id: c.credentialId,
    transports: c.transports
      ? (c.transports.split(",") as AuthenticatorTransportFuture[])
      : undefined,
  }));

  const options = await generateAuthenticationOptions({
    rpID,
    allowCredentials,
    userVerification: "preferred",
  });

  setChallenge(options.challenge);
  res.json(options);
});

/* ── POST /auth/login/finish ──────────────────────────── */
router.post("/auth/login/finish", async (req: Request, res: Response) => {
  const { origin, rpID } = getRpConfig(req);
  const body = req.body as AuthenticationResponseJSON;

  const expectedChallenge = getChallenge();
  if (!expectedChallenge) { res.status(400).json({ error: "Challenge expired or missing" }); return; }

  const [cred] = await db
    .select()
    .from(passkeyCredentials)
    .where(eq(passkeyCredentials.credentialId, body.id));

  if (!cred) { res.status(404).json({ error: "Credential not found" }); return; }

  let verification;
  try {
    verification = await verifyAuthenticationResponse({
      response: body,
      expectedChallenge,
      expectedOrigin: origin,
      expectedRPID: rpID,
      credential: {
        id: cred.credentialId,
        publicKey: Buffer.from(cred.credentialPublicKey, "base64"),
        counter: cred.counter,
        transports: cred.transports
          ? (cred.transports.split(",") as AuthenticatorTransportFuture[])
          : undefined,
      },
    });
  } catch (err) {
    res.status(400).json({ error: String(err) });
    return;
  }

  if (!verification.verified) {
    res.status(400).json({ error: "Authentication failed" });
    return;
  }

  /* Counter更新 */
  await db
    .update(passkeyCredentials)
    .set({ counter: verification.authenticationInfo.newCounter })
    .where(eq(passkeyCredentials.credentialId, cred.credentialId));

  const token = createSession();
  res.cookie(SESSION_COOKIE, token, {
    httpOnly: true,
    secure: true,
    sameSite: "strict",
    maxAge: SESSION_TTL,
  });
  res.json({ verified: true });
});

/* ── POST /auth/logout ────────────────────────────────── */
router.post("/auth/logout", (req, res) => {
  const token = req.cookies?.[SESSION_COOKIE];
  if (token) destroySession(token);
  res.clearCookie(SESSION_COOKIE);
  res.json({ ok: true });
});

export default router;

import type { Request, Response, NextFunction } from "express";
import { validateSession } from "../routes/auth/index";

const SESSION_COOKIE = "ccs_session";

export function requireAuth(req: Request, res: Response, next: NextFunction) {
  const token = req.cookies?.[SESSION_COOKIE];
  if (!validateSession(token)) {
    res.status(401).json({ error: "Unauthorized. Please authenticate with your passkey." });
    return;
  }
  next();
}

import { pgTable, serial, text, bigint, timestamp } from "drizzle-orm/pg-core";

export const passkeyCredentials = pgTable("passkey_credentials", {
  id: serial("id").primaryKey(),
  credentialId: text("credential_id").notNull().unique(),
  credentialPublicKey: text("credential_public_key").notNull(),
  counter: bigint("counter", { mode: "number" }).notNull().default(0),
  transports: text("transports"),
  createdAt: timestamp("created_at", { withTimezone: true }).defaultNow().notNull(),
});

export type PasskeyCredential = typeof passkeyCredentials.$inferSelect;

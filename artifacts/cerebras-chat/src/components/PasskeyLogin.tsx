import { useState, useEffect } from "react";
import {
  startRegistration,
  startAuthentication,
} from "@simplewebauthn/browser";
import { Fingerprint, ShieldCheck, AlertCircle, Loader2 } from "lucide-react";

interface Props {
  onSuccess: () => void;
}

type Step = "loading" | "register" | "login" | "processing" | "error";

export function PasskeyLogin({ onSuccess }: Props) {
  const [step, setStep] = useState<Step>("loading");
  const [message, setMessage] = useState("");
  const [isRegistered, setIsRegistered] = useState(false);

  useEffect(() => {
    (async () => {
      try {
        const res = await fetch("/api/auth/config");
        const data = await res.json() as { registered: boolean };
        setIsRegistered(data.registered);
        setStep(data.registered ? "login" : "register");
      } catch {
        setStep("error");
        setMessage("APIサーバーに接続できません");
      }
    })();
  }, []);

  async function handleRegister() {
    setStep("processing");
    setMessage("パスキーを登録しています…");
    try {
      const optRes = await fetch("/api/auth/register/start", { method: "POST" });
      if (!optRes.ok) throw new Error(await optRes.text());
      const options = await optRes.json();

      const credential = await startRegistration({ optionsJSON: options });

      const verifyRes = await fetch("/api/auth/register/finish", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        credentials: "include",
        body: JSON.stringify(credential),
      });
      const result = await verifyRes.json() as { verified?: boolean; error?: string };
      if (!result.verified) throw new Error(result.error ?? "登録に失敗しました");

      onSuccess();
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      if (msg.includes("cancel") || msg.includes("abort") || msg.includes("NotAllowed")) {
        setStep("register");
        setMessage("");
      } else {
        setStep("error");
        setMessage(msg);
      }
    }
  }

  async function handleLogin() {
    setStep("processing");
    setMessage("パスキーで認証しています…");
    try {
      const optRes = await fetch("/api/auth/login/start", { method: "POST" });
      if (!optRes.ok) throw new Error(await optRes.text());
      const options = await optRes.json();

      const credential = await startAuthentication({ optionsJSON: options });

      const verifyRes = await fetch("/api/auth/login/finish", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        credentials: "include",
        body: JSON.stringify(credential),
      });
      const result = await verifyRes.json() as { verified?: boolean; error?: string };
      if (!result.verified) throw new Error(result.error ?? "認証に失敗しました");

      onSuccess();
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      if (msg.includes("cancel") || msg.includes("abort") || msg.includes("NotAllowed")) {
        setStep("login");
        setMessage("");
      } else {
        setStep("error");
        setMessage(msg);
      }
    }
  }

  return (
    <div className="flex items-center justify-center h-screen bg-[#0d0d0d]">
      <div className="w-full max-w-sm px-6 text-center">
        {/* Icon */}
        <div className="inline-flex items-center justify-center w-16 h-16 rounded-2xl bg-[#19c37d]/10 border border-[#19c37d]/20 mb-6">
          {step === "processing" ? (
            <Loader2 size={28} className="text-[#19c37d] animate-spin" />
          ) : step === "error" ? (
            <AlertCircle size={28} className="text-red-400" />
          ) : isRegistered ? (
            <Fingerprint size={28} className="text-[#19c37d]" />
          ) : (
            <ShieldCheck size={28} className="text-[#19c37d]" />
          )}
        </div>

        <h1 className="text-2xl font-bold text-white mb-1">Cerebras Chat</h1>
        <p className="text-[#555] text-sm mb-8">bitRAG実験セッション</p>

        {step === "loading" && (
          <p className="text-[#555] text-sm">読み込み中…</p>
        )}

        {step === "register" && (
          <div className="space-y-4">
            <div className="bg-[#1a1a1a] border border-[#2a2a2a] rounded-xl px-4 py-3 text-left">
              <p className="text-[#ececec] text-sm font-medium mb-1">初回セットアップ</p>
              <p className="text-[#8e8ea0] text-xs leading-relaxed">
                指紋・顔認証・PINなどのパスキーを登録します。<br />
                次回からワンタップでログインできます。
              </p>
            </div>
            <button
              onClick={handleRegister}
              className="w-full bg-white text-black rounded-xl px-4 py-3 text-sm font-semibold hover:bg-[#e0e0e0] active:bg-[#ccc] transition-colors flex items-center justify-center gap-2"
            >
              <Fingerprint size={16} />
              パスキーを登録する
            </button>
          </div>
        )}

        {step === "login" && (
          <div className="space-y-4">
            <button
              onClick={handleLogin}
              className="w-full bg-white text-black rounded-xl px-4 py-3 text-sm font-semibold hover:bg-[#e0e0e0] active:bg-[#ccc] transition-colors flex items-center justify-center gap-2"
            >
              <Fingerprint size={16} />
              パスキーでログイン
            </button>
            <p className="text-[#333] text-xs">
              指紋・顔認証・PINで認証します
            </p>
          </div>
        )}

        {step === "processing" && (
          <p className="text-[#8e8ea0] text-sm">{message}</p>
        )}

        {step === "error" && (
          <div className="space-y-4">
            <div className="bg-red-900/20 border border-red-800/40 rounded-xl px-4 py-3">
              <p className="text-red-300 text-sm">{message}</p>
            </div>
            <button
              onClick={() => { setStep(isRegistered ? "login" : "register"); setMessage(""); }}
              className="w-full bg-[#1a1a1a] text-[#ececec] rounded-xl px-4 py-3 text-sm border border-[#2a2a2a] hover:bg-[#222] transition-colors"
            >
              やり直す
            </button>
          </div>
        )}
      </div>
    </div>
  );
}

import { useState, useEffect } from "react";
import { PasskeyLogin } from "@/components/PasskeyLogin";
import { ChatPage } from "@/pages/ChatPage";

type AuthState = "checking" | "authenticated" | "unauthenticated";

async function checkAuthStatus(): Promise<boolean> {
  try {
    const res = await fetch("/api/auth/status", { credentials: "include" });
    const data = await res.json() as { authenticated: boolean };
    return data.authenticated;
  } catch {
    return false;
  }
}

function App() {
  const [authState, setAuthState] = useState<AuthState>("checking");

  useEffect(() => {
    checkAuthStatus().then((ok) =>
      setAuthState(ok ? "authenticated" : "unauthenticated")
    );
  }, []);

  if (authState === "checking") {
    return (
      <div className="flex items-center justify-center h-screen bg-[#0d0d0d]">
        <div className="text-[#555] text-sm">読み込み中…</div>
      </div>
    );
  }

  if (authState === "unauthenticated") {
    return (
      <PasskeyLogin
        onSuccess={() => setAuthState("authenticated")}
      />
    );
  }

  async function handleLogout() {
    await fetch("/api/auth/logout", { method: "POST", credentials: "include" });
    setAuthState("unauthenticated");
  }

  return <ChatPage onLogout={handleLogout} />;
}

export default App;

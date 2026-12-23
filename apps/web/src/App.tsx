import React, { useCallback, useEffect, useState } from "react";
import { flushSync } from "react-dom";
import { forgetKeys, restoreSession, signOut } from "./lib/authApi";
import { SESSION_EXPIRED_EVENT } from "./lib/protoWire";
import { AuthScreen } from "./modules/auth/AuthScreen";
import { MessengerWorkspace } from "./modules/messaging/MessengerWorkspace";

const RECONNECT_MS = 2_000;

/** Перезагрузка стирает из памяти вкладки ключи, расшифрованную переписку и файлы. */
function leaveAccount(): void {
  window.location.replace("/auth");
}

export const App: React.FC = () => {
  const [theme, setTheme] = useState<"dark" | "light">(() => {
    const saved = localStorage.getItem("cryptox_theme");
    return saved === "light" ? "light" : "dark";
  });

  const [activeUser, setActiveUser] = useState<string | null>(null);
  const [isCheckingSession, setIsCheckingSession] = useState<boolean>(
    () => !window.location.pathname.startsWith("/auth"),
  );
  const [isOffline, setIsOffline] = useState(false);

  const showAuthScreen = useCallback(() => {
    if (window.location.pathname !== "/auth") {
      window.history.replaceState({}, "", "/auth");
    }
    setActiveUser(null);
  }, []);

  useEffect(() => {
    if (!isCheckingSession) return;
    let cancelled = false;
    let timer: number | undefined;
    const check = async () => {
      const result = await restoreSession();
      if (cancelled) return;
      if (result.status === "offline") {
        setIsOffline(true);
        timer = window.setTimeout(() => void check(), RECONNECT_MS);
        return;
      }
      if (result.status === "signed-in") {
        window.history.replaceState({}, "", "/");
        setActiveUser(result.username);
      } else {
        showAuthScreen();
      }
      setIsCheckingSession(false);
    };
    void check();
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [isCheckingSession, showAuthScreen]);

  useEffect(() => {
    const handleExpired = () => {
      void forgetKeys().then(() => {
        if (activeUser) leaveAccount();
      });
    };
    window.addEventListener(SESSION_EXPIRED_EVENT, handleExpired);
    return () => window.removeEventListener(SESSION_EXPIRED_EVENT, handleExpired);
  }, [activeUser]);

  useEffect(() => {
    const root = document.documentElement;
    if (theme === "dark") {
      root.classList.add("dark");
      root.setAttribute("data-theme", "dark");
    } else {
      root.classList.remove("dark");
      root.setAttribute("data-theme", "light");
    }
    localStorage.setItem("cryptox_theme", theme);
  }, [theme]);

  const handleLiquidThemeToggle = (e: React.MouseEvent<HTMLButtonElement>) => {
    const nextTheme = theme === "dark" ? "light" : "dark";
    const rect = e.currentTarget.getBoundingClientRect();
    const x = rect.left + rect.width / 2;
    const y = rect.top + rect.height / 2;
    const maxRadius = Math.hypot(
      Math.max(x, window.innerWidth - x),
      Math.max(y, window.innerHeight - y),
    );

    const docWithVT = document as Document & {
      startViewTransition?: (cb: () => void) => {
        ready: Promise<void>;
        finished: Promise<void>;
      };
    };

    const root = document.documentElement;
    if (typeof docWithVT.startViewTransition !== "function") {
      setTheme(nextTheme);
      return;
    }

    root.classList.add("theme-wave-active");

    const transition = docWithVT.startViewTransition(() => {
      if (nextTheme === "dark") {
        root.classList.add("dark");
        root.setAttribute("data-theme", "dark");
      } else {
        root.classList.remove("dark");
        root.setAttribute("data-theme", "light");
      }
      localStorage.setItem("cryptox_theme", nextTheme);
      flushSync(() => {
        setTheme(nextTheme);
      });
    });

    transition.ready
      .then(() => {
        document.documentElement.animate(
          [
            { clipPath: `circle(0px at ${x}px ${y}px)`, offset: 0 },
            {
              clipPath: `circle(${Math.round(maxRadius * 0.22)}px at ${Math.round(x - 24)}px ${Math.round(y + 18)}px)`,
              offset: 0.28,
            },
            {
              clipPath: `circle(${Math.round(maxRadius * 0.56)}px at ${Math.round(x - 54)}px ${Math.round(y + 42)}px)`,
              offset: 0.64,
            },
            {
              clipPath: `circle(${Math.round(maxRadius * 1.04)}px at ${Math.round(x - 84)}px ${Math.round(y + 64)}px)`,
              offset: 1,
            },
          ],
          {
            duration: 1650,
            easing: "cubic-bezier(0.4, 0, 0.2, 1)",
            pseudoElement: "::view-transition-new(root)",
          },
        );
      })
      .catch(() => {
        root.classList.remove("theme-wave-active");
      });

    transition.finished
      .then(() => {
        root.classList.remove("theme-wave-active");
      })
      .catch(() => {
        root.classList.remove("theme-wave-active");
      });
  };

  const finishAuth = (username: string) => {
    const clean = username.trim().replace(/^@/, "").toLowerCase();
    window.history.pushState({}, "", "/");
    setActiveUser(clean);
  };

  const handleLogout = useCallback(async () => {
    try {
      await signOut();
      leaveAccount();
    } catch {
      window.alert("Не удалось выйти: сервер недоступен. Попробуйте ещё раз.");
    }
  }, []);

  if (isCheckingSession) {
    return (
      <div
        role="status"
        aria-label="Проверка сессии"
        className={
          theme === "dark"
            ? "flex min-h-screen items-center justify-center bg-[#09090b] text-zinc-400"
            : "flex min-h-screen items-center justify-center bg-[#f3f3f6] text-zinc-600"
        }
      >
        {isOffline && "Нет связи с сервером, подключаемся..."}
      </div>
    );
  }

  if (activeUser) {
    return (
      <MessengerWorkspace
        key={activeUser}
        activeUsername={activeUser}
        theme={theme}
        onLogout={handleLogout}
      />
    );
  }

  return (
    <AuthScreen
      theme={theme}
      onToggleTheme={handleLiquidThemeToggle}
      onAuthenticated={finishAuth}
    />
  );
};

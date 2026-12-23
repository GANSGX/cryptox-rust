import React, { useCallback, useEffect, useState } from "react";
import { flushSync } from "react-dom";
import { SESSION_EXPIRED_EVENT } from "./lib/protoWire";
import { endSession, fetchSessionUsername } from "./lib/session";
import { AuthScreen } from "./modules/auth/AuthScreen";
import { MessengerWorkspace } from "./modules/messaging/MessengerWorkspace";

export const App: React.FC = () => {
  const [theme, setTheme] = useState<"dark" | "light">(() => {
    const saved = localStorage.getItem("cryptox_theme");
    return saved === "light" ? "light" : "dark";
  });

  const [activeUser, setActiveUser] = useState<string | null>(null);
  const [isCheckingSession, setIsCheckingSession] = useState<boolean>(
    () => !window.location.pathname.startsWith("/auth"),
  );

  const showAuthScreen = useCallback(() => {
    if (window.location.pathname !== "/auth") {
      window.history.replaceState({}, "", "/auth");
    }
    setActiveUser(null);
  }, []);

  useEffect(() => {
    if (!isCheckingSession) return;
    let cancelled = false;
    void fetchSessionUsername().then((username) => {
      if (cancelled) return;
      if (username) {
        window.history.replaceState({}, "", "/");
        setActiveUser(username);
      } else {
        showAuthScreen();
      }
      setIsCheckingSession(false);
    });
    return () => {
      cancelled = true;
    };
  }, [isCheckingSession, showAuthScreen]);

  useEffect(() => {
    window.addEventListener(SESSION_EXPIRED_EVENT, showAuthScreen);
    return () =>
      window.removeEventListener(SESSION_EXPIRED_EVENT, showAuthScreen);
  }, [showAuthScreen]);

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
      await endSession();
      showAuthScreen();
    } catch {
      window.alert("Не удалось выйти: сервер недоступен. Попробуйте ещё раз.");
    }
  }, [showAuthScreen]);

  if (isCheckingSession) {
    return (
      <div
        role="status"
        aria-label="Проверка сессии"
        className={
          theme === "dark" ? "min-h-screen bg-[#09090b]" : "min-h-screen bg-[#f3f3f6]"
        }
      />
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

import React, { useEffect, useState } from "react";
import { flushSync } from "react-dom";
import { AuthScreen } from "./modules/auth/AuthScreen";
import { MessengerWorkspace } from "./modules/messaging/MessengerWorkspace";

export const App: React.FC = () => {
  const [theme, setTheme] = useState<"dark" | "light">(() => {
    const saved = localStorage.getItem("cryptox_theme");
    return saved === "light" ? "light" : "dark";
  });

  const [activeUser, setActiveUser] = useState<string | null>(() => {
    if (window.location.pathname.startsWith("/auth")) {
      return null;
    }
    const params = new URLSearchParams(window.location.search);
    const fromQuery = params.get("user");
    if (fromQuery && /^[a-zA-Z0-9_.-]{1,32}$/.test(fromQuery.trim())) {
      return fromQuery.trim().toLowerCase();
    }
    return null;
  });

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
    window.history.pushState({}, "", "/?user=" + encodeURIComponent(clean));
    setActiveUser(clean);
  };

  const handleLogout = () => {
    window.history.pushState({}, "", "/auth");
    setActiveUser(null);
  };

  if (activeUser) {
    return (
      <MessengerWorkspace
        activeUsername={activeUser}
        theme={theme}
        wallpaper="unified"
        onChangeWallpaper={() => {}}
        onToggleTheme={handleLiquidThemeToggle}
        onSwitchAccount={finishAuth}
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

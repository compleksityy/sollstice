import { useEffect } from "react";
import { useStore } from "@/store";
import type { Page } from "@/lib/types";

const PAGE_KEYS: Record<string, Page> = {
  "1": "home",
  "2": "computer",
  "3": "memory",
  "4": "voice",
  "5": "settings",
  "6": "plugins",
};

/** App-wide keyboard shortcuts. Global push-to-talk is handled by the Rust backend. */
export function useShortcuts() {
  useEffect(() => {
    const handler = (e: KeyboardEvent) => {
      const state = useStore.getState();
      const mod = e.ctrlKey || e.metaKey;
      const key = e.key.toLowerCase();
      const target = e.target as HTMLElement | null;
      const typing =
        !!target && (target.tagName === "INPUT" || target.tagName === "TEXTAREA" || target.isContentEditable);

      // Do not change pages or start chats underneath onboarding or a blocking approval dialog.
      if (state.settings && !state.settings.general.onboarding_complete) return;
      if (state.approvals.length > 0) return;

      if (mod && key === "k") {
        e.preventDefault();
        useStore.getState().setPalette(!state.paletteOpen);
        return;
      }
      if (mod && key === "n") {
        e.preventDefault();
        useStore.getState().newChat();
        return;
      }
      if (mod && e.key === ",") {
        e.preventDefault();
        useStore.getState().setPage("settings");
        return;
      }
      if (mod && key === "b") {
        e.preventDefault();
        useStore.getState().toggleSidebar();
        return;
      }
      if (mod && !e.shiftKey && !e.altKey && PAGE_KEYS[e.key]) {
        e.preventDefault();
        useStore.getState().setPage(PAGE_KEYS[e.key]);
        return;
      }
      if (e.key === "Escape" && !typing && !state.paletteOpen) {
        if (state.stream) {
          e.preventDefault();
          void useStore.getState().cancelRun();
        }
      }
    };
    window.addEventListener("keydown", handler);
    return () => window.removeEventListener("keydown", handler);
  }, []);
}

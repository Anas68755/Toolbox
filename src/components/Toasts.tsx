import { useEffect, useState } from "preact/hooks";
import { store, type Toast } from "../store";
import { useStore } from "../store";

/**
 * Toasts come from the store (actions.toast) and from the `toolbox-toast`
 * window event that the shared UI helpers dispatch.
 */
export function Toasts() {
  const stored = useStore((s) => s.toasts);
  const [eventToasts, setEventToasts] = useState<Toast[]>([]);

  useEffect(() => {
    let id = 0;
    const onToast = (event: Event) => {
      const detail = (event as CustomEvent<{ text: string; kind?: "info" | "error" }>).detail;
      const toast: Toast = { id: ++id, text: detail.text, kind: detail.kind ?? "info" };
      setEventToasts((current) => [...current, toast]);
      window.setTimeout(() => {
        setEventToasts((current) => current.filter((item) => item.id !== toast.id));
      }, 3500);
    };
    window.addEventListener("toolbox-toast", onToast);
    return () => window.removeEventListener("toolbox-toast", onToast);
  }, []);

  const all = [...stored, ...eventToasts];
  if (all.length === 0) return null;
  return (
    <div class="toasts">
      {all.map((toast) => (
        <div key={`${toast.kind}-${toast.id}`} class={"toast toast-" + toast.kind}>
          {toast.text}
        </div>
      ))}
    </div>
  );
}

// Re-exported so tool views reach the store toast without a circular import.
export { store };

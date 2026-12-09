import { useCallback, useEffect, useRef, useState } from 'react';
import { CloseIcon } from '../icons';

export interface Toast {
  id: number;
  message: string;
}

const lifetime = 8000;

export function useToasts() {
  const [toasts, setToasts] = useState<Toast[]>([]);
  const nextId = useRef(0);
  const timers = useRef(new Set<ReturnType<typeof setTimeout>>());

  const dismiss = useCallback((id: number) => setToasts((toasts) => toasts.filter((toast) => toast.id !== id)), []);

  const push = useCallback(
    (message: string) => {
      const id = nextId.current++;
      setToasts((toasts) => [...toasts, { id, message }]);
      const timer = setTimeout(() => {
        timers.current.delete(timer);
        dismiss(id);
      }, lifetime);
      timers.current.add(timer);
    },
    [dismiss],
  );

  useEffect(() => {
    const pending = timers.current;
    return () => pending.forEach(clearTimeout);
  }, []);

  return { toasts, push, dismiss };
}

export function Toasts({ toasts, onDismiss }: { toasts: Toast[]; onDismiss: (id: number) => void }) {
  return (
    <div className="cab-toasts" role="alert">
      {toasts.map((toast) => (
        <div key={toast.id} className="cab-toast">
          <span>{toast.message}</span>
          <button type="button" className="cab-icon-button" onClick={() => onDismiss(toast.id)} aria-label="Dismiss">
            <CloseIcon />
          </button>
        </div>
      ))}
    </div>
  );
}

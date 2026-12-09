import { useCallback, useEffect, useRef, useState } from 'react';
import { useLabels } from '../customize';
import { Icon } from '../icons';

export type ToastTone = 'error' | 'info';

export interface Toast {
  id: number;
  message: string;
  tone: ToastTone;
}

const lifetime = 8000;

export function useToasts() {
  const [toasts, setToasts] = useState<Toast[]>([]);
  const nextId = useRef(0);
  const timers = useRef(new Set<ReturnType<typeof setTimeout>>());

  const dismiss = useCallback((id: number) => setToasts((toasts) => toasts.filter((toast) => toast.id !== id)), []);

  const push = useCallback(
    (message: string, tone: ToastTone = 'error') => {
      const id = nextId.current++;
      setToasts((toasts) => [...toasts, { id, message, tone }]);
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
  const labels = useLabels();
  return (
    <div className="cab-toasts" role="alert">
      {toasts.map((toast) => (
        <div key={toast.id} className="cab-toast" data-tone={toast.tone}>
          <span>{toast.message}</span>
          <button type="button" className="cab-icon-button" onClick={() => onDismiss(toast.id)} aria-label={labels.dismiss}>
            <Icon name="close" />
          </button>
        </div>
      ))}
    </div>
  );
}

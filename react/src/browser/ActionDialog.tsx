import { type FormEvent, useId, useState } from 'react';
import { useLabels } from '../customize';
import { asCabinetError } from '../hooks';
import { Modal } from '../Modal';
import type { ActionInput } from '../types';
import { FolderSelect } from './FolderSelect';

export interface DialogSpec {
  title: string;
  /** A question to show above the fields. */
  confirm: string | null;
  inputs: ActionInput[];
  danger: boolean;
  submit: string;
  /** Start values, such as the current folder for a `folder` input. */
  initial: Record<string, string>;
  /** Runs the action. A thrown error stays in the dialog. */
  run: (values: Record<string, string>) => Promise<void>;
}

export interface ActionDialogProps {
  spec: DialogSpec | null;
  /** The highest folder that a `folder` input can choose. */
  root: string;
  onClose: () => void;
  onError?: (error: ReturnType<typeof asCabinetError>) => void;
}

/** Asks for a confirmation and the input of an action, then runs it. Server errors show inside. */
export function ActionDialog({ spec, root, onClose, onError }: ActionDialogProps) {
  return (
    <Modal open={spec !== null} onClose={onClose} title={spec?.title ?? ''} className="cab-action-dialog">
      {spec && <DialogForm key={spec.title} spec={spec} root={root} onClose={onClose} onError={onError} />}
    </Modal>
  );
}

function DialogForm({ spec, root, onClose, onError }: { spec: DialogSpec } & Omit<ActionDialogProps, 'spec'>) {
  const labels = useLabels();
  const formId = useId();
  const [values, setValues] = useState(() => startValues(spec));
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const [errors, setErrors] = useState<Record<string, string[]>>({});

  const set = (name: string, value: string) => setValues((values) => ({ ...values, [name]: value }));

  async function submit(event: FormEvent) {
    event.preventDefault();
    setBusy(true);
    try {
      await spec.run(values);
      onClose();
    } catch (error) {
      const failure = asCabinetError(error);
      setMessage(failure.message);
      setErrors(failure.errors ?? {});
      onError?.(failure);
    } finally {
      setBusy(false);
    }
  }

  return (
    <form id={formId} className="cab-action-form" onSubmit={submit}>
      {spec.confirm && <p className="cab-action-confirm">{spec.confirm}</p>}
      {spec.inputs.map((input) => {
        const fieldErrors = errors[`input.${input.name}`] ?? errors[input.name] ?? [];
        const id = `${formId}-${input.name}`;
        return (
          <div key={input.name} className="cab-field">
            {input.type === 'folder' ? (
              <FolderSelect value={values[input.name] ?? root} onChange={(path) => set(input.name, path)} root={root} label={input.label} />
            ) : (
              <>
                <label htmlFor={id} className="cab-field-label">
                  {input.label}
                </label>
                <Control input={input} id={id} value={values[input.name] ?? ''} invalid={fieldErrors.length > 0} onChange={(value) => set(input.name, value)} />
              </>
            )}
            {fieldErrors.map((error) => (
              <p key={error} className="cab-field-error">
                {error}
              </p>
            ))}
          </div>
        );
      })}
      {message && Object.keys(errors).length === 0 && (
        <p className="cab-field-error" role="alert">
          {message}
        </p>
      )}
      <footer className="cab-modal-footer cab-action-footer">
        <button type="button" className="cab-button" data-autofocus={spec.inputs.length === 0 || undefined} onClick={onClose}>
          {labels.cancel}
        </button>
        <button type="submit" className={`cab-button ${spec.danger ? 'cab-button-danger' : 'cab-button-primary'}`} disabled={busy}>
          {spec.submit}
        </button>
      </footer>
    </form>
  );
}

function Control({ input, id, value, invalid, onChange }: { input: ActionInput; id: string; value: string; invalid: boolean; onChange: (value: string) => void }) {
  const common = { id, value, 'aria-invalid': invalid || undefined, className: 'cab-input-control' };
  switch (input.type) {
    case 'textarea':
      return <textarea {...common} rows={4} data-autofocus onChange={(event) => onChange(event.currentTarget.value)} />;
    case 'select':
      return (
        <select {...common} data-autofocus onChange={(event) => onChange(event.currentTarget.value)}>
          {(input.options ?? []).map((option) => (
            <option key={option.value} value={option.value}>
              {option.label}
            </option>
          ))}
        </select>
      );
    default:
      return <input {...common} type="text" data-autofocus onChange={(event) => onChange(event.currentTarget.value)} />;
  }
}

function startValues(spec: DialogSpec): Record<string, string> {
  const values: Record<string, string> = {};
  for (const input of spec.inputs) {
    values[input.name] = spec.initial[input.name] ?? (input.type === 'select' ? (input.options?.[0]?.value ?? '') : '');
  }
  return values;
}

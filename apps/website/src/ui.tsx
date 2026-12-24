import { Icon, type IconName } from '@voxform/ui';
import { useState, type ReactNode } from 'react';

export const REPO = 'https://github.com/V-Vendetta21/Voxform';
declare const __BRANCH__: string;
declare const __COMMIT__: string;
export const BRANCH = __BRANCH__;
export const doc = (path: string) => `${REPO}/blob/${__COMMIT__}/${path}`;
export const folder = (path = '') => (__COMMIT__ === 'main' && !path ? REPO : `${REPO}/tree/${__COMMIT__}/${path}`);

export function Out({ href, children, className }: { href: string; children: ReactNode; className?: string }) {
  return (
    <a href={href} className={className} rel="noreferrer">
      {children}
    </a>
  );
}

export function Button({ icon, tone = 'plain', children, ...rest }: { icon?: IconName; tone?: 'plain' | 'primary' } & React.ButtonHTMLAttributes<HTMLButtonElement>) {
  return (
    <button type="button" className={`btn ${tone}`} {...rest}>
      {icon && <Icon name={icon} size={18} />}
      {children}
    </button>
  );
}

export function Code({ children, label }: { children: string; label: string }) {
  const [copied, setCopied] = useState(false);
  return (
    <div className="code">
      <pre tabIndex={0} aria-label={label}>
        <code>{children}</code>
      </pre>
      <button type="button" onClick={() => navigator.clipboard.writeText(children).then(() => setCopied(true), () => setCopied(false))} onBlur={() => setCopied(false)}>
        <Icon name={copied ? 'check' : 'copy'} size={16} />
        <span role="status">{copied ? 'Copied' : 'Copy'}</span>
      </button>
    </div>
  );
}

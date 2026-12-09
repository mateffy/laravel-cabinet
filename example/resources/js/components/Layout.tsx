import { Link, usePage } from '@inertiajs/react';
import { CabinetProvider, createClient } from '@laravel-cabinet/react';
import type { ReactNode } from 'react';

const cabinet = createClient();

export function Layout({ title, children }: { title: string; children: ReactNode }) {
    const { url } = usePage();
    const active = (prefix: string) => (url === prefix || (prefix !== '/' && url.startsWith(prefix)) ? 'active' : undefined);

    return (
        <CabinetProvider client={cabinet}>
            <div className="shell">
                <header className="top">
                    <Link href="/" className="brand">
                        <i>A</i> Acme CRM
                    </Link>
                    <nav>
                        <Link href="/" className={url === '/' || url.startsWith('/contacts') ? 'active' : undefined}>
                            Contacts
                        </Link>
                        <Link href="/files" className={active('/files')}>
                            All files
                        </Link>
                    </nav>
                </header>
                <main>
                    <h1>{title}</h1>
                    {children}
                </main>
            </div>
        </CabinetProvider>
    );
}

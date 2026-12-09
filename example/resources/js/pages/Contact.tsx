import { Head, Link } from '@inertiajs/react';
import { FileBrowser } from '@laravel-cabinet/react';
import { Layout } from '../components/Layout';
import type { ContactCard } from '../types';

export default function Contact({ contact, folder }: { contact: ContactCard; folder: string }) {
    return (
        <Layout title={contact.name}>
            <Head title={contact.name} />
            <p className="lead">
                <Link href="/">Contacts</Link> / {contact.email} · {contact.city}. The browser below starts at{' '}
                <code>{folder}</code>: the contact's own folder.
            </p>
            <FileBrowser<'thumb' | 'large'> root={folder} thumbnail="thumb" height={620} />
        </Layout>
    );
}

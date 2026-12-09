import { Head, Link } from '@inertiajs/react';
import { Layout } from '../components/Layout';
import type { ContactCard } from '../types';

export default function Contacts({ contacts }: { contacts: ContactCard[] }) {
    return (
        <Layout title="Contacts">
            <Head title="Contacts" />
            <p className="lead">
                Each contact has a folder of its own, from its ID, with fixed folders for photos, documents, videos, and a
                logo. No folder rows: open a contact and add files.
            </p>
            <ul className="cards">
                {contacts.map((contact) => (
                    <li key={contact.id}>
                        <Link href={`/contacts/${contact.id}`} className="card" style={{ '--tint': contact.color } as React.CSSProperties}>
                            {contact.logo ? <img src={contact.logo} alt="" /> : <span className="logo-empty">{contact.name[0]}</span>}
                            <span>
                                <b>{contact.name}</b>
                                <small>
                                    {contact.city} · {contact.files} files
                                </small>
                            </span>
                        </Link>
                    </li>
                ))}
            </ul>
        </Layout>
    );
}

import { Head } from '@inertiajs/react';
import { FileBrowser } from '@laravel-cabinet/react';
import { Layout } from '../components/Layout';

export default function Files() {
    return (
        <Layout title="All files">
            <Head title="All files" />
            <p className="lead">
                Every folder: each contact's folder under <code>contacts</code>, and the company's folders under{' '}
                <code>shared</code>. Fixed folders have a lock. Add folders anywhere, also inside fixed ones.
            </p>
            <FileBrowser<'thumb' | 'large'> thumbnail="thumb" height={640} />
        </Layout>
    );
}

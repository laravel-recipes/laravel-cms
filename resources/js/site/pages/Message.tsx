import SiteLayout from '../layouts/SiteLayout';
import type { MessageProps } from '../types';

/** A short page that tells a visitor what happened, such as after posting a comment. */
export default function Message({ head, site, title, html }: MessageProps) {
    return (
        <SiteLayout head={head} site={site}>
            <h1 className="entry-title">{title}</h1>
            <div className="message" dangerouslySetInnerHTML={{ __html: html }} />
        </SiteLayout>
    );
}

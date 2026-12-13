import type { ReactNode } from 'react';
import { paletteCss } from '../palette';
import type { Head, Site } from '../types';

export default function SiteLayout({
    head,
    site,
    css,
    children,
}: {
    head: Head;
    site: Site;
    /** Styles the page's blocks need, such as their layouts. */
    css?: string;
    children: ReactNode;
}) {
    return (
        <html lang="en">
            <head>
                <meta charSet="utf-8" />
                <meta name="viewport" content="width=device-width, initial-scale=1" />
                <title>{head.title}</title>
                {head.description && <meta name="description" content={head.description} />}
                {head.canonical && <link rel="canonical" href={head.canonical} />}
                {head.noindex && <meta name="robots" content="noindex, nofollow" />}
                <link rel="stylesheet" href="/site.css" />
                {site.palette.length > 0 && <style dangerouslySetInnerHTML={{ __html: paletteCss(site.palette) }} />}
                {css && <style dangerouslySetInnerHTML={{ __html: css }} />}
            </head>
            <body>
                <header className="site-header">
                    <div className="wrap">
                        <a className="site-title" href="/">
                            {site.name}
                        </a>
                        {site.tagline && <p className="site-tagline">{site.tagline}</p>}
                        {site.menu.length > 0 && (
                            <nav aria-label="Main">
                                <ul className="menu">
                                    {site.menu.map((item) => (
                                        <li key={item.url + item.title}>
                                            <a href={item.url}>{item.title}</a>
                                            {item.children.length > 0 && (
                                                <ul className="sub-menu">
                                                    {item.children.map((child) => (
                                                        <li key={child.url + child.title}>
                                                            <a href={child.url}>{child.title}</a>
                                                        </li>
                                                    ))}
                                                </ul>
                                            )}
                                        </li>
                                    ))}
                                </ul>
                            </nav>
                        )}
                    </div>
                </header>
                <main className="wrap">{children}</main>
                <footer className="site-footer">
                    <div className="wrap">{site.name}</div>
                </footer>
            </body>
        </html>
    );
}

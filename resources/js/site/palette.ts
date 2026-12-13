/** A color in the site's palette, from the block editor's settings. */
export interface PaletteColor {
    slug: string;
    name: string;
    color: string;
    /** WordPress's own colors when the theme hides them from the editor; their classes still work. */
    hidden?: boolean;
}

/**
 * The palette's CSS as WordPress's global styles write it: a variable for each
 * color, and the `has-*-color`, `has-*-background-color` and `has-*-border-color`
 * classes content uses to pick one.
 */
export function paletteCss(palette: PaletteColor[]): string {
    if (!palette.length) return '';
    const variable = (slug: string) => `var(--wp--preset--color--${slug})`;
    const root = palette.map(({ slug, color }) => `--wp--preset--color--${slug}: ${color};`).join('');
    const classes = (property: string, suffix: string) =>
        palette.map(({ slug }) => `.has-${slug}-${suffix}{${property}: ${variable(slug)} !important;}`).join('');
    return `:root{${root}}${classes('color', 'color')}${classes('background-color', 'background-color')}${classes('border-color', 'border-color')}`;
}

<?php
/**
 * Plugin Name: Hollis & Grant templates
 * Description: Stands in for the agency's theme templates: renders each custom type's ACF fields on the front end.
 */
add_filter('the_content', function ($content) {
    if (!function_exists('get_field') || !in_the_loop() || !is_singular()) return $content;
    $id = get_the_ID();
    $type = get_post_type($id);
    $out = '';
    if ($type === 'case_study') {
        if ($img = get_field('hero_image', $id)) $out .= wp_get_attachment_image($img, 'large');
        $out .= '<p class="hg-client"><strong>Client:</strong> ' . esc_html(get_field('client_name', $id)) . ' (' . esc_html(get_field('project_year', $id)) . ')</p>';
        $out .= wpautop(esc_html(get_field('summary', $id)));
        if ($m = get_field('metrics', $id)) {
            $out .= '<ul class="hg-metrics">';
            foreach ($m as $row) $out .= '<li><strong>' . esc_html($row['value']) . '</strong> ' . esc_html($row['label']) . '</li>';
            $out .= '</ul>';
        }
        foreach (get_field('sections', $id) ?: [] as $s) {
            if ($s['acf_fc_layout'] === 'text_block') $out .= $s['body'];
            if ($s['acf_fc_layout'] === 'image_block') $out .= '<figure>' . wp_get_attachment_image($s['image'], 'large') . '<figcaption>' . esc_html($s['caption']) . '</figcaption></figure>';
            if ($s['acf_fc_layout'] === 'stat_row') $out .= '<p class="hg-stat"><strong>' . esc_html($s['stat']) . '</strong> ' . esc_html($s['stat_label']) . '</p>';
        }
        if ($q = get_field('testimonial', $id)) $out .= '<blockquote>' . esc_html($q) . '<cite>' . esc_html(get_field('testimonial_by', $id)) . '</cite></blockquote>';
        if ($team = get_field('team', $id)) {
            $out .= '<h2>The team</h2><ul>';
            foreach ($team as $t) $out .= '<li><a href="' . esc_url(get_permalink($t)) . '">' . esc_html(get_the_title($t)) . '</a></li>';
            $out .= '</ul>';
        }
    } elseif ($type === 'team_member') {
        $out .= '<p><strong>' . esc_html(get_field('job_title', $id)) . '</strong></p>' . $content;
        $out .= '<p><a href="mailto:' . esc_attr(get_field('email', $id)) . '">Email</a> · <a href="' . esc_url(get_field('linkedin', $id)) . '">LinkedIn</a></p>';
        return $out;
    } elseif ($type === 'location') {
        $out .= wpautop(esc_html(get_field('address', $id))) . '<p>' . esc_html(get_field('phone', $id)) . '</p>';
        foreach (get_field('hours', $id) ?: [] as $h) $out .= '<p>' . esc_html($h['days'] . ': ' . $h['times']) . '</p>';
    } elseif ($type === 'resource') {
        $out .= '<p><em>' . esc_html(ucfirst(get_field('resource_type', $id))) . '</em>' . (get_field('gated', $id) ? ' · sign-up required' : '') . '</p>';
    }
    return $out . $content;
}, 5);

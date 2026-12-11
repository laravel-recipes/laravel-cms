<?php
/**
 * Plugin Name: Testbed: no outgoing mail
 * Description: Test site with synthetic data. Every email is dropped and logged instead of sent.
 */
add_filter('pre_wp_mail', function ($null, $atts) {
    error_log('[testbed] dropped mail to ' . (is_array($atts['to']) ? implode(',', $atts['to']) : $atts['to']) . ': ' . $atts['subject']);
    return true;
}, 1, 2);

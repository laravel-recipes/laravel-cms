<?php
/**
 * Phase 0: things that must exist before content loads in a fresh process.
 * usage: wp eval-file setup.php spec.json
 */
$spec = json_decode(file_get_contents($args[0]), true);
$setup = $spec['setup'] ?? [];

// Custom post types and taxonomies through CPT UI, the way a site builder would make them.
if (!empty($setup['cptui'])) {
    update_option('cptui_post_types', $setup['cptui']['post_types'] ?? []);
    update_option('cptui_taxonomies', $setup['cptui']['taxonomies'] ?? []);
    echo "cptui: " . count($setup['cptui']['post_types'] ?? []) . " types, " . count($setup['cptui']['taxonomies'] ?? []) . " taxonomies\n";
}

// ACF / SCF field groups, stored as acf-field-group posts like the field group editor does.
foreach ($setup['field_groups'] ?? [] as $group) {
    if (!function_exists('acf_import_field_group')) {
        echo "no ACF\n";
        break;
    }
    $existing = acf_get_field_group($group['key']);
    if ($existing) {
        $group['ID'] = $existing['ID'];
    }
    acf_import_field_group($group);
    echo "field group: {$group['title']}\n";
}

// Custom roles, as Members or User Role Editor would leave them.
foreach ($setup['roles'] ?? [] as $role) {
    remove_role($role['name']);
    add_role($role['name'], $role['label'], $role['caps']);
    echo "role: {$role['name']}\n";
}

if (!empty($setup['woocommerce']) && class_exists('WooCommerce')) {
    foreach ($setup['woocommerce'] as $k => $v) {
        update_option($k, $v);
    }
    update_option('woocommerce_onboarding_profile', ['skipped' => true]);
    if (class_exists('WC_Install')) {
        WC_Install::create_pages();
    }
    echo "woocommerce configured\n";
}

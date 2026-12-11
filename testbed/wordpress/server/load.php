<?php
/**
 * Loads a site spec (made by gen/build.py) into an emptied WordPress site.
 * usage: wp eval-file load.php spec.json photos-dir
 */
if (!defined('WP_IMPORTING')) define('WP_IMPORTING', true);
require_once ABSPATH . 'wp-admin/includes/image.php';
require_once ABSPATH . 'wp-admin/includes/file.php';
require_once ABSPATH . 'wp-admin/includes/media.php';
require_once ABSPATH . 'wp-includes/class-phpass.php';

$spec = json_decode(file_get_contents($args[0]), true);
$photos = rtrim($args[1], '/');
wp_defer_term_counting(true);
wp_defer_comment_counting(true);
add_filter('pre_wp_mail', '__return_true');

$U = [];   // login => user ID
$M = [];   // media index => attachment ID
$P = [];   // post key => post ID
$F = [];   // form key => form ID
$T = [];   // "tax:slug" => term ID
$say = function ($s) { echo $s . "\n"; };

// Site options and permalinks
$site = $spec['site'];
foreach ($site['options'] ?? [] as $k => $v) update_option($k, $v);
foreach ($site['options_merge'] ?? [] as $k => $v) update_option($k, array_replace((array) get_option($k, []), $v));
update_option('permalink_structure', $site['permalink']);
update_option('category_base', $site['category_base'] ?? '');
update_option('tag_base', $site['tag_base'] ?? '');

// Users. A shared test password lets the CMS login be tried with a WordPress 7 hash and an old phpass hash.
$testpw = getenv('WP_TESTBED_USER_PASSWORD') ?: wp_generate_password(24, false);
global $wpdb;
foreach ($spec['users'] as $u) {
    $id = username_exists($u['login']);
    $data = [
        'user_login' => $u['login'], 'user_email' => $u['email'], 'first_name' => $u['first'],
        'last_name' => $u['last'], 'display_name' => $u['first'] . ' ' . $u['last'], 'nickname' => $u['first'],
        'role' => $u['role'], 'description' => $u['bio'] ?? '', 'user_url' => $u['url'] ?? '',
        'user_registered' => $u['registered'] ?? current_time('mysql', true),
        'user_pass' => wp_generate_password(24),
    ];
    if ($id) { $data['ID'] = $id; unset($data['user_pass']); $id = wp_update_user($data); }
    else $id = wp_insert_user($data);
    if (is_wp_error($id)) { $say('user error ' . $u['login'] . ': ' . $id->get_error_message()); continue; }
    if (($u['password'] ?? '') === 'modern') wp_set_password($testpw, $id);
    if (($u['password'] ?? '') === 'phpass') {
        $wpdb->update($wpdb->users, ['user_pass' => (new PasswordHash(8, true))->HashPassword($testpw)], ['ID' => $id]);
    }
    foreach ($u['extra_roles'] ?? [] as $r) (new WP_User($id))->add_role($r);
    $U[$u['login']] = $id;
}
$admin = get_users(['role' => 'administrator', 'number' => 1, 'orderby' => 'ID'])[0]->ID;
$U['admin'] = $admin;
$uid = fn($login) => $U[$login] ?? $admin;
$say('users: ' . count($spec['users']));
// Co-Authors Plus guest authors (writers with no login)
global $coauthors_plus;
foreach ($spec['guest_authors'] ?? [] as $g) {
    if ($coauthors_plus && !$coauthors_plus->guest_authors->get_guest_author_by('user_login', $g['login'])) {
        $r = $coauthors_plus->guest_authors->create(['display_name' => $g['name'], 'user_login' => $g['login'], 'first_name' => $g['first'], 'last_name' => $g['last'], 'user_email' => $g['email'], 'description' => $g['bio']]);
        if (is_wp_error($r)) $say('guest author error: ' . $r->get_error_message());
    }
}

// Terms, parents first because the generator lists them in order
foreach ($spec['terms'] ?? [] as $t) {
    $parent = isset($t['parent']) ? ($T[$t['tax'] . ':' . $t['parent']] ?? 0) : 0;
    $ex = term_exists($t['slug'], $t['tax']);
    $r = $ex ?: wp_insert_term($t['name'], $t['tax'], ['slug' => $t['slug'], 'parent' => $parent, 'description' => $t['description'] ?? '']);
    if (is_wp_error($r)) { $say("term error {$t['tax']}:{$t['slug']}: " . $r->get_error_message()); continue; }
    $T[$t['tax'] . ':' . $t['slug']] = (int) $r['term_id'];
    foreach ($t['meta'] ?? [] as $k => $v) update_term_meta($r['term_id'], $k, $v);
}
$say('terms: ' . count($T));

// Media
foreach ($spec['media'] ?? [] as $i => $m) {
    $tmp = wp_tempnam($m['file']);
    copy("$photos/{$m['file']}", $tmp);
    $file = ['name' => $m['filename'], 'tmp_name' => $tmp];
    $id = media_handle_sideload($file, 0, $m['title'], [
        'post_date' => $m['date'], 'post_date_gmt' => $m['date'], 'post_excerpt' => $m['caption'] ?? '',
        'post_content' => $m['description'] ?? '', 'post_author' => $uid($m['author'] ?? 'admin'),
    ]);
    if (is_wp_error($id)) { $say('media error: ' . $id->get_error_message()); continue; }
    if (!empty($m['alt'])) update_post_meta($id, '_wp_attachment_image_alt', $m['alt']);
    $M[$i] = $id;
}
$say('media: ' . count($M));

// Forms, before posts so content can embed them
foreach ($spec['forms'] ?? [] as $f) {
    $id = 0;
    if ($f['plugin'] === 'cf7' && class_exists('WPCF7_ContactForm')) {
        $cf = WPCF7_ContactForm::get_template(['title' => $f['title']]);
        $mail = $cf->prop('mail');
        $mail['recipient'] = $f['recipient'];
        $mail['subject'] = $f['subject'];
        $cf->set_properties(['form' => $f['markup'], 'mail' => $mail]);
        $id = $cf->save();
    } elseif ($f['plugin'] === 'wpforms') {
        $id = wp_insert_post(['post_type' => 'wpforms', 'post_status' => 'publish', 'post_title' => $f['title']]);
        $form = ['id' => (string) $id, 'field_id' => count($f['fields']) + 1, 'fields' => [], 'settings' => [
            'form_title' => $f['title'], 'submit_text' => $f['submit'] ?? 'Submit', 'notification_enable' => '1',
            'notifications' => ['1' => ['email' => '{admin_email}', 'subject' => 'New entry: ' . $f['title'], 'sender_name' => get_bloginfo('name'), 'message' => '{all_fields}']],
            'confirmations' => ['1' => ['type' => 'message', 'message' => '<p>' . ($f['thanks'] ?? 'Thanks, we will be in touch.') . '</p>']],
        ], 'meta' => ['template' => 'blank']];
        foreach ($f['fields'] as $n => $fld) {
            $fid = (string) ($n + 1);
            $form['fields'][$fid] = array_merge(['id' => $fid, 'size' => 'medium', 'required' => !empty($fld['required']) ? '1' : ''], $fld);
            unset($form['fields'][$fid]['choices_list']);
            if (!empty($fld['choices_list'])) {
                $form['fields'][$fid]['choices'] = [];
                foreach ($fld['choices_list'] as $k => $c) $form['fields'][$fid]['choices'][(string) ($k + 1)] = ['label' => $c, 'value' => ''];
            }
        }
        wp_update_post(['ID' => $id, 'post_content' => wp_slash(wp_json_encode($form))]);
    } elseif ($f['plugin'] === 'give' && post_type_exists('give_forms')) {
        $id = wp_insert_post(['post_type' => 'give_forms', 'post_status' => 'publish', 'post_title' => $f['title'], 'post_content' => $f['content'] ?? '']);
        $levels = [];
        foreach ($f['levels'] as $k => $amt) $levels[] = ['_give_id' => ['level_id' => $k + 1], '_give_amount' => number_format($amt, 6, '.', ''), '_give_text' => '', '_give_default' => $k === 1 ? 'default' : ''];
        foreach (['_give_price_option' => 'multi', '_give_donation_levels' => $levels, '_give_custom_amount' => 'enabled',
                  '_give_custom_amount_range_minimum' => '5.000000', '_give_display_style' => 'buttons', '_give_payment_display' => 'onpage',
                  '_give_goal_option' => 'enabled', '_give_set_goal' => number_format($f['goal'], 6, '.', ''), '_give_goal_format' => 'amount',
                  '_give_form_template' => 'sequoia', '_give_form_status' => 'open', '_give_form_earnings' => $f['raised'] ?? 0] as $k => $v) update_post_meta($id, $k, $v);
    }
    elseif ($f['plugin'] === 'mc4wp' && post_type_exists('mc4wp-form')) {
        $id = wp_insert_post(['post_type' => 'mc4wp-form', 'post_status' => 'publish', 'post_title' => $f['title'], 'post_content' => $f['markup']]);
        update_post_meta($id, '_mc4wp_settings', ['lists' => [], 'double_optin' => 1, 'update_existing' => 0, 'redirect' => '']);
        update_option('mc4wp_default_form_id', $id);
    } elseif ($f['plugin'] === 'ninja') {
        $id = (int) $f['existing'];
    }
    if ($id) $F[$f['key']] = $id; else $say("form skipped: {$f['title']}");
}
$say('forms: ' . count($F));

// TablePress tables
foreach ($spec['tables'] ?? [] as $t) {
    try {
        if (!class_exists('TablePress')) break;
        $model = TablePress::load_model('table');
        $rows = count($t['data']); $cols = count($t['data'][0]);
        $table = $model->get_table_template();
        $table['name'] = $t['name']; $table['description'] = $t['description'] ?? ''; $table['data'] = $t['data'];
        $table['visibility'] = ['rows' => array_fill(0, $rows, 1), 'columns' => array_fill(0, $cols, 1)];
        $table['options'] = array_merge($table['options'], ['table_head' => 1, 'print_name' => false, 'use_datatables' => true]);
        $tid = $model->add($table);
        if (is_wp_error($tid)) { $say('table error: ' . $tid->get_error_message()); continue; }
        $F[$t['key']] = $tid;
    } catch (\Throwable $e) { $say('table error: ' . $e->getMessage()); }
}

// Placeholders in content: images, forms, links (links in a second pass)
$fill = function ($s) use (&$M, &$F, &$P) {
    return preg_replace_callback('/%%(IMG_ID|IMG_URL|IMG_ALT|IMG_URL_FULL|FORM|POSTID):([\w-]+)%%/', function ($m) use (&$M, &$F, &$P) {
        if ($m[1] === 'FORM') return $F[$m[2]] ?? 0;
        if ($m[1] === 'POSTID') return $P[$m[2]] ?? 0;
        $id = $M[(int) $m[2]] ?? 0;
        if ($m[1] === 'IMG_ID') return $id;
        if ($m[1] === 'IMG_ALT') return esc_attr(get_post_meta($id, '_wp_attachment_image_alt', true));
        if ($m[1] === 'IMG_URL_FULL') return wp_get_attachment_url($id);
        return wp_get_attachment_image_url($id, 'large') ?: wp_get_attachment_url($id);
    }, $s);
};
$fillDeep = function ($v) use (&$fillDeep, $fill) {
    if (is_array($v)) return array_map($fillDeep, $v);
    if (!is_string($v)) return $v;
    if (preg_match('/^%%(IMG_ID|POSTID):[\w-]+%%$/', $v)) return (int) $fill($v);
    return $fill($v);
};


function add_comment_tree($post, $c, $parent, $U) {
    $user = isset($c['user']) ? ($U[$c['user']] ?? 0) : 0;
    $cid = wp_insert_comment(wp_slash([
        'comment_post_ID' => $post, 'comment_parent' => $parent, 'comment_author' => $c['author'],
        'comment_author_email' => $c['email'], 'comment_author_url' => $c['url'] ?? '', 'comment_content' => $c['content'],
        'comment_date' => $c['date'], 'comment_date_gmt' => get_gmt_from_date($c['date']), 'comment_approved' => $c['status'] ?? '1',
        'user_id' => $user, 'comment_author_IP' => $c['ip'] ?? '203.0.113.' . rand(1, 254), 'comment_agent' => 'Mozilla/5.0',
        'comment_type' => 'comment',
    ]));
    foreach ($c['replies'] ?? [] as $r) add_comment_tree($post, $r, $cid, $U);
}

function seo_meta($id, $s, $T) {
    if ($s['plugin'] === 'yoast') {
        foreach (['title' => '_yoast_wpseo_title', 'desc' => '_yoast_wpseo_metadesc', 'focus' => '_yoast_wpseo_focuskw',
                  'canonical' => '_yoast_wpseo_canonical', 'og_title' => '_yoast_wpseo_opengraph-title'] as $k => $meta) {
            if (!empty($s[$k])) update_post_meta($id, $meta, $s[$k]);
        }
        if (!empty($s['noindex'])) update_post_meta($id, '_yoast_wpseo_meta-robots-noindex', '1');
        if (!empty($s['primary_cat']) && isset($T['category:' . $s['primary_cat']])) update_post_meta($id, '_yoast_wpseo_primary_category', $T['category:' . $s['primary_cat']]);
    } elseif ($s['plugin'] === 'rankmath') {
        foreach (['title' => 'rank_math_title', 'desc' => 'rank_math_description', 'focus' => 'rank_math_focus_keyword', 'canonical' => 'rank_math_canonical_url'] as $k => $meta) {
            if (!empty($s[$k])) update_post_meta($id, $meta, $s[$k]);
        }
        if (!empty($s['noindex'])) update_post_meta($id, 'rank_math_robots', ['noindex']);
    } elseif ($s['plugin'] === 'aioseo') {
        if (class_exists('\AIOSEO\Plugin\Common\Models\Post')) try {
            $m = \AIOSEO\Plugin\Common\Models\Post::getPost($id);
            $m->post_id = $id;
            $m->title = $s['title'] ?? null;
            $m->description = $s['desc'] ?? null;
            $m->canonical_url = $s['canonical'] ?? null;
            $m->keyphrases = !empty($s['focus']) ? wp_json_encode(['focus' => ['keyphrase' => $s['focus'], 'score' => 0, 'analysis' => []], 'additional' => []]) : null;
            if (!empty($s['noindex'])) { $m->robots_default = 0; $m->robots_noindex = 1; }
            $m->save();
        } catch (\Throwable $e) { echo 'aioseo: ' . $e->getMessage() . "\n"; }
        // AIOSEO also mirrors these into post meta
        if (!empty($s['title'])) update_post_meta($id, '_aioseo_title', $s['title']);
        if (!empty($s['desc'])) update_post_meta($id, '_aioseo_description', $s['desc']);
    }
}

// The Events Calendar: venues, organisers, events
$V = [];
if (function_exists('tribe_events')) {
    foreach ($spec['venues'] ?? [] as $v) {
        $id = tribe_create_venue(['Venue' => $v['name'], 'Address' => $v['address'], 'City' => $v['city'], 'State' => $v['state'], 'Zip' => $v['zip'], 'Country' => 'United States', 'post_status' => 'publish']);
        $V[$v['key']] = $id;
    }
    $n = 0;
    foreach ($spec['events'] ?? [] as $e) {
        $s = strtotime($e['start']); $en = strtotime($e['end']);
        $id = tribe_create_event([
            'post_title' => $e['title'], 'post_content' => $fill($e['content']), 'post_status' => 'publish',
            'post_author' => $uid($e['author'] ?? 'admin'), 'post_excerpt' => $e['excerpt'] ?? '',
            'EventStartDate' => date('Y-m-d', $s), 'EventStartHour' => date('h', $s), 'EventStartMinute' => date('i', $s), 'EventStartMeridian' => date('a', $s),
            'EventEndDate' => date('Y-m-d', $en), 'EventEndHour' => date('h', $en), 'EventEndMinute' => date('i', $en), 'EventEndMeridian' => date('a', $en),
            'EventTimezone' => 'America/New_York', 'EventCost' => $e['cost'] ?? '', 'EventURL' => $e['url'] ?? '',
            'Venue' => ['VenueID' => $V[$e['venue']] ?? 0],
        ]);
        if (!$id) continue;
        $n++;
        $P[$e['key']] = $id;
        if (!empty($e['cats'])) wp_set_object_terms($id, $e['cats'], 'tribe_events_cat');
        if (isset($e['featured'], $M[$e['featured']])) set_post_thumbnail($id, $M[$e['featured']]);
        if (!empty($e['seo'])) seo_meta($id, $e['seo'], $T);
    }
    $say("events: $n");
}

// WooCommerce: products, customers' orders
if (class_exists('WooCommerce')) {
    $prods = [];
    foreach ($spec['products'] ?? [] as $pr) {
        $cats = array_values(array_filter(array_map(fn($s) => $T['product_cat:' . $s] ?? null, $pr['cats'])));
        if (!empty($pr['variations'])) {
            $p = new WC_Product_Variable();
            $attr = new WC_Product_Attribute();
            $attr->set_name($pr['attribute']); $attr->set_options(array_keys($pr['variations'])); $attr->set_visible(true); $attr->set_variation(true);
            $p->set_attributes([$attr]);
        } else {
            $p = new WC_Product_Simple();
            $p->set_regular_price($pr['price']);
            if (!empty($pr['sale'])) $p->set_sale_price($pr['sale']);
        }
        $p->set_name($pr['name']); $p->set_slug($pr['slug']); $p->set_sku($pr['sku']);
        $p->set_description($pr['description']); $p->set_short_description($pr['short']);
        $p->set_category_ids($cats); $p->set_manage_stock(true); $p->set_stock_quantity($pr['stock']);
        if (isset($M[$pr['image']])) $p->set_image_id($M[$pr['image']]);
        $p->set_date_created($pr['date']);
        $pid = $p->save();
        if (!empty($pr['variations'])) {
            foreach ($pr['variations'] as $opt => $price) {
                $v = new WC_Product_Variation();
                $v->set_parent_id($pid); $v->set_attributes([sanitize_title($pr['attribute']) => $opt]);
                $v->set_regular_price($price); $v->set_sku($pr['sku'] . '-' . sanitize_title($opt)); $v->set_manage_stock(true); $v->set_stock_quantity(20);
                $v->save();
            }
            WC_Product_Variable::sync($pid);
        }
        if (!empty($pr['seo'])) seo_meta($pid, $pr['seo'], $T);
        $prods[] = $pid;
        $P[$pr['key']] = $pid;
    }
    $say('products: ' . count($prods));
    $n = 0;
    foreach ($spec['orders'] ?? [] as $o) {
        $order = wc_create_order(['customer_id' => $U[$o['customer']] ?? 0]);
        foreach ($o['lines'] as [$idx, $qty]) {
            $prod = wc_get_product($prods[$idx] ?? 0);
            if (!$prod) continue;
            if ($prod->is_type('variable')) $prod = wc_get_product($prod->get_children()[0]);
            $order->add_product($prod, $qty);
        }
        $order->set_address($o['address'], 'billing');
        $order->set_address($o['address'], 'shipping');
        $order->set_payment_method('cod'); $order->set_payment_method_title('Cash on delivery');
        $order->calculate_totals();
        $order->set_date_created($o['date']);
        $order->set_status($o['status']);
        if ($o['status'] === 'completed') $order->set_date_completed($o['date']);
        $order->save();
        $n++;
    }
    $say("orders: $n");
}

// Posts of every type
foreach ($spec['posts'] as $p) {
    $date = $p['date'];
    $arr = [
        'post_type' => $p['type'], 'post_title' => $p['title'], 'post_name' => $p['slug'] ?? '',
        'post_status' => $p['status'] ?? 'publish', 'post_date' => $date, 'post_date_gmt' => get_gmt_from_date($date),
        'post_author' => $uid($p['author'] ?? 'admin'), 'post_content' => $fill($p['content'] ?? ''),
        'post_excerpt' => $p['excerpt'] ?? '', 'menu_order' => $p['menu_order'] ?? 0,
        'post_parent' => isset($p['parent']) ? ($P[$p['parent']] ?? 0) : 0,
        'post_password' => $p['password'] ?? '', 'comment_status' => $p['comment_status'] ?? ($p['type'] === 'post' ? 'open' : 'closed'),
    ];
    if (($p['status'] ?? '') === 'future') $arr['edit_date'] = true;
    $id = wp_insert_post(wp_slash($arr), true);
    if (is_wp_error($id)) { $say("post error {$p['title']}: " . $id->get_error_message()); continue; }
    $P[$p['key']] = $id;
    foreach ($p['terms'] ?? [] as $tax => $slugs) wp_set_object_terms($id, $slugs, $tax);
    if (isset($p['featured']) && isset($M[$p['featured']])) set_post_thumbnail($id, $M[$p['featured']]);
    if (!empty($p['template'])) update_post_meta($id, '_wp_page_template', $p['template']);
    if (!empty($p['format'])) set_post_format($id, $p['format']);
    if (!empty($p['sticky'])) stick_post($id);
    foreach ($p['old_slugs'] ?? [] as $s) add_post_meta($id, '_wp_old_slug', $s);
    foreach ($fillDeep($p['meta'] ?? []) as $k => $v) update_post_meta($id, $k, wp_slash($v));
    if (!empty($p['acf']) && function_exists('update_field')) foreach ($fillDeep($p['acf']) as $k => $v) update_field($k, $v, $id);
    if (!empty($p['elementor'])) {
        update_post_meta($id, '_elementor_edit_mode', 'builder');
        update_post_meta($id, '_elementor_template_type', $p['type'] === 'page' ? 'wp-page' : 'wp-post');
        update_post_meta($id, '_elementor_version', defined('ELEMENTOR_VERSION') ? ELEMENTOR_VERSION : '3.0.0');
        update_post_meta($id, '_elementor_data', wp_slash(wp_json_encode($fillDeep($p['elementor']))));
        update_post_meta($id, '_elementor_page_settings', ['hide_title' => 'yes']);
    }
    if (!empty($p['seo'])) seo_meta($id, $p['seo'], $T);
    if (!empty($p['revisions'])) {
        foreach ($p['revisions'] as $old) {
            wp_update_post(wp_slash(['ID' => $id, 'post_content' => $fill($old)]));
        }
        wp_update_post(wp_slash(['ID' => $id, 'post_content' => $arr['post_content']]));
    }
    foreach ($p['comments'] ?? [] as $c) add_comment_tree($id, $c, 0, $U);
    if (!empty($p['coauthors'])) { global $coauthors_plus; if ($coauthors_plus) $coauthors_plus->add_coauthors($id, $p['coauthors']); }
}
$say('posts: ' . count($P));

// Internal links, resolved now that every post exists
$link = fn($key) => isset($P[$key]) ? get_permalink($P[$key]) : home_url('/');
foreach ($P as $key => $id) {
    $c = get_post_field('post_content', $id);
    if (strpos($c, '%%LINK:') === false) continue;
    $c = preg_replace_callback('/%%LINK:([\w-]+)%%/', fn($m) => $link($m[1]), $c);
    $wpdb->update($wpdb->posts, ['post_content' => $c], ['ID' => $id]);
}

// Front page and posts page
if (!empty($site['front'])) {
    update_option('show_on_front', 'page');
    update_option('page_on_front', $P[$site['front']] ?? 0);
    update_option('page_for_posts', isset($site['blog']) ? ($P[$site['blog']] ?? 0) : 0);
}

// Classic menus
$menuItem = function ($menu, $it, $parent) use (&$menuItem, $P, $T) {
    $a = ['menu-item-title' => $it['title'], 'menu-item-status' => 'publish', 'menu-item-parent-id' => $parent];
    if (isset($it['post'])) {
        $a += ['menu-item-type' => 'post_type', 'menu-item-object' => get_post_type($P[$it['post']] ?? 0) ?: 'page', 'menu-item-object-id' => $P[$it['post']] ?? 0];
    } elseif (isset($it['term'])) {
        [$tax, $slug] = explode(':', $it['term'], 2);
        $a += ['menu-item-type' => 'taxonomy', 'menu-item-object' => $tax, 'menu-item-object-id' => $T[$it['term']] ?? 0];
    } elseif (isset($it['archive'])) {
        $a += ['menu-item-type' => 'post_type_archive', 'menu-item-object' => $it['archive']];
    } else {
        $a += ['menu-item-type' => 'custom', 'menu-item-url' => $it['url']];
    }
    $id = wp_update_nav_menu_item($menu, 0, $a);
    foreach ($it['children'] ?? [] as $ch) $menuItem($menu, $ch, $id);
};
$locations = get_theme_mod('nav_menu_locations', []);
foreach ($spec['menus'] ?? [] as $mn) {
    $old = wp_get_nav_menu_object($mn['name']);
    if ($old) wp_delete_nav_menu($old->term_id);
    $menu = wp_create_nav_menu($mn['name']);
    foreach ($mn['items'] as $it) $menuItem($menu, $it, 0);
    if (!empty($mn['location'])) $locations[$mn['location']] = $menu;
}
set_theme_mod('nav_menu_locations', $locations);

// Block theme navigation: a wp_navigation post used by the header's navigation block
foreach ($spec['navigation'] ?? [] as $nav) {
    $blocks = '';
    foreach ($nav['items'] as $it) {
        $id = isset($it['post']) ? ($P[$it['post']] ?? 0) : 0;
        $url = $id ? get_permalink($id) : $it['url'];
        $attrs = ['label' => $it['title'], 'url' => $url, 'kind' => $id ? 'post-type' : 'custom', 'isTopLevelLink' => true];
        if ($id) { $attrs['type'] = get_post_type($id); $attrs['id'] = $id; }
        $blocks .= '<!-- wp:navigation-link ' . wp_json_encode($attrs) . " /-->\n";
    }
    $nid = wp_insert_post(['post_type' => 'wp_navigation', 'post_status' => 'publish', 'post_title' => $nav['name'], 'post_content' => $blocks]);
    $say("navigation: $nid");
}

// Redirection rules
if (class_exists('Red_Item')) {
    $groups = Red_Group::get_all();
    $gid = $groups ? $groups[0]['id'] : (Red_Group::create('Redirections', 1))->get_id();
    $n = 0;
    foreach ($spec['redirects'] ?? [] as $r) {
        $item = Red_Item::create([
            'url' => $r['from'], 'match_type' => $r['match'] ?? 'url', 'action_type' => $r['action'] ?? 'url', 'action_code' => $r['code'] ?? 301,
            'group_id' => $gid, 'regex' => !empty($r['regex']), 'title' => $r['title'] ?? '',
            'action_data' => $r['action_data'] ?? ['url' => $r['to']],
        ]);
        if (is_wp_error($item)) $say('redirect error ' . $r['from'] . ': ' . $item->get_error_message()); else $n++;
    }
    $say("redirects: $n");
}

wp_defer_term_counting(false);
wp_defer_comment_counting(false);
flush_rewrite_rules(false);
$say('done');

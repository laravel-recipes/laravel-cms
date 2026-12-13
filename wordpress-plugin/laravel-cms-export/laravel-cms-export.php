<?php
/**
 * Plugin Name:       Laravel CMS Export
 * Description:       Lets Laravel CMS import what WordPress's REST API hides: password hashes, term IDs, all post meta and a few settings. Read-only, and only for administrators.
 * Version:           0.1.0
 * Requires at least: 5.6
 * Requires PHP:      7.4
 * License:           MIT
 * License URI:       https://opensource.org/licenses/MIT
 */

defined( 'ABSPATH' ) || exit;

add_action( 'rest_api_init', function () {
	$admin_only = function () {
		return current_user_can( 'manage_options' );
	};

	// Users' password hashes, term IDs as WordPress's relationships use them, and
	// the settings the REST API leaves out.
	register_rest_route( 'laravel-cms/v1', '/site', array(
		'methods'             => 'GET',
		'permission_callback' => $admin_only,
		'callback'            => function () {
			global $wpdb;

			$users = $wpdb->get_results( "SELECT ID AS id, user_pass AS password FROM {$wpdb->users} ORDER BY ID", ARRAY_A );
			$terms = $wpdb->get_results( "SELECT term_id, taxonomy, term_taxonomy_id FROM {$wpdb->term_taxonomy}", ARRAY_A );

			$options = array();
			$names = array(
				'permalink_structure', 'category_base', 'tag_base', 'blog_public', 'gmt_offset', 'WPLANG',
				// How comments are threaded, held for moderation and closed.
				'thread_comments', 'thread_comments_depth', 'comment_order', 'comment_moderation',
				'comment_previously_approved', 'comment_max_links', 'comment_registration', 'require_name_email',
				'close_comments_for_old_posts', 'close_comments_days_old', 'moderation_keys', 'disallowed_keys',
				'comments_notify', 'moderation_notify',
				// The sizes WordPress resizes uploads to, from its Media settings.
				'thumbnail_size_w', 'thumbnail_size_h', 'thumbnail_crop', 'medium_size_w', 'medium_size_h',
				'medium_large_size_w', 'medium_large_size_h', 'large_size_w', 'large_size_h',
			);
			foreach ( $names as $name ) {
				$value = get_option( $name );
				if ( false !== $value ) {
					$options[ $name ] = (string) $value;
				}
			}
			// Yoast SEO's separator and title templates, as WordPress stores them.
			$titles = get_option( 'wpseo_titles' );
			if ( is_array( $titles ) ) {
				$options['wpseo_titles'] = serialize( $titles );
			}

			// The color palette: WordPress's own, then the theme's and the user's, a later
			// origin replacing a slug. WordPress styles its own colors' classes even when the
			// theme hides them from the editor, so they're kept, marked hidden.
			if ( function_exists( 'wp_get_global_settings' ) ) {
				$origins = (array) wp_get_global_settings( array( 'color', 'palette' ) );
				$hidden  = false === wp_get_global_settings( array( 'color', 'defaultPalette' ) );
				$palette = array();
				foreach ( array( 'default', 'theme', 'custom' ) as $origin ) {
					foreach ( (array) ( $origins[ $origin ] ?? array() ) as $color ) {
						if ( isset( $color['slug'], $color['color'] ) ) {
							$palette[ $color['slug'] ] = array(
								'slug'   => $color['slug'],
								'name'   => $color['name'] ?? $color['slug'],
								'color'  => $color['color'],
								'hidden' => 'default' === $origin && $hidden,
							);
						}
					}
				}
				$options['color_palette'] = wp_json_encode( array_values( $palette ) );
			}

			// Plugins' types the REST API doesn't show, such as Contact Form 7's
			// forms, with how many posts each has, so the import report can list them.
			$hidden_types = array();
			foreach ( get_post_types( array( 'show_in_rest' => false, '_builtin' => false ), 'names' ) as $type ) {
				$count = (int) $wpdb->get_var( $wpdb->prepare(
					"SELECT COUNT(*) FROM {$wpdb->posts} WHERE post_type = %s AND post_status <> 'auto-draft'",
					$type
				) );
				if ( $count > 0 ) {
					$hidden_types[ $type ] = $count;
				}
			}

			return array(
				'users'   => array_map( function ( $user ) {
					return array( 'id' => (int) $user['id'], 'password' => $user['password'] );
				}, $users ),
				'terms'   => array_map( function ( $term ) {
					return array(
						'term_id'          => (int) $term['term_id'],
						'taxonomy'         => $term['taxonomy'],
						'term_taxonomy_id' => (int) $term['term_taxonomy_id'],
					);
				}, $terms ),
				'options'      => $options,
				'hidden_types' => (object) $hidden_types,
			);
		},
	) );

	// Every post's meta as stored, a page at a time in `meta_id` order. `next` is
	// the `after` value for the following page, or null after the last one.
	register_rest_route( 'laravel-cms/v1', '/meta', array(
		'methods'             => 'GET',
		'permission_callback' => $admin_only,
		'args'                => array(
			'after' => array( 'type' => 'integer', 'default' => 0, 'minimum' => 0 ),
		),
		'callback'            => function ( WP_REST_Request $request ) {
			global $wpdb;
			$limit = 2000;

			$rows = $wpdb->get_results( $wpdb->prepare(
				"SELECT meta_id, post_id, meta_key, meta_value FROM {$wpdb->postmeta}
				 WHERE meta_id > %d AND meta_key IS NOT NULL ORDER BY meta_id LIMIT %d",
				$request['after'],
				$limit
			), ARRAY_A );

			return array(
				'meta' => array_map( function ( $row ) {
					return array( (int) $row['post_id'], $row['meta_key'], (string) $row['meta_value'] );
				}, $rows ),
				'next' => count( $rows ) === $limit ? (int) end( $rows )['meta_id'] : null,
			);
		},
	) );
} );

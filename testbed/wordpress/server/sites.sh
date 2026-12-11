#!/usr/bin/env bash
# Installs each test site's theme and plugins. Run on the server as forge, from ~/testbed, after Forge has
# created the WordPress sites and `wp core install` has run. Safe to run again.
set -u
cd "$(dirname "$0")"
s=on-forge.com

./plugins.sh harbour-notes.$s twentytwentyfive
./plugins.sh riverside-pantry.$s astra wordfence wordpress-seo contact-form-7 give classic-editor updraftplus wp-mail-smtp
./plugins.sh northfield-arts.$s hello-elementor elementor the-events-calendar wpforms-lite seo-by-rank-math redirection \
  mailchimp-for-wp google-site-kit
./plugins.sh the-meridian-review.$s twentytwentyfive wordpress-seo redirection co-authors-plus wp-super-cache classic-widgets
./plugins.sh hollis-grant.$s kadence secure-custom-fields custom-post-type-ui all-in-one-seo-pack wpforms-lite members redirection
./plugins.sh kitchen-sink-co.$s hello-elementor elementor woocommerce wordpress-seo contact-form-7 ninja-forms wpforms-lite \
  wordfence redirection custom-post-type-ui tablepress smart-slider-3 the-events-calendar mailchimp-for-wp wp-mail-smtp \
  updraftplus complianz-gdpr duplicate-post user-role-editor insert-headers-and-footers safe-svg regenerate-thumbnails \
  ewww-image-optimizer simple-custom-post-order jetpack

# Official free ACF isn't on wordpress.org.
(cd ~/kitchen-sink-co.$s && { wp plugin is-installed advanced-custom-fields || wp plugin install https://www.advancedcustomfields.com/latest/; } && wp plugin activate advanced-custom-fields)

# Riverside keeps Wordfence's default block on Application Passwords; Kitchen Sink turns it back off.
(cd ~/kitchen-sink-co.$s && wp eval 'wfConfig::set("loginSec_disableApplicationPasswords", 0);')

# Stands in for the agency theme templates that display Hollis & Grant's custom fields.
cp hollis-templates.php ~/hollis-grant.$s/wp-content/mu-plugins/

# The companion plugin, copied from this repository's wordpress-plugin/ folder to ~/testbed first.
for d in ~/*.$s; do
  mkdir -p "$d/wp-content/plugins/laravel-cms-export"
  cp laravel-cms-export.php "$d/wp-content/plugins/laravel-cms-export/"
  (cd "$d" && wp plugin activate laravel-cms-export)
done

# Free-licensed photos the generators use as media (p1.jpg to p160.jpg).
mkdir -p photos
for i in $(seq 1 160); do
  w=$((1200 + (i % 4) * 200)); h=$(( i % 3 == 0 ? w : w * 2 / 3 ))
  [ -s photos/p$i.jpg ] || curl -sSL -o photos/p$i.jpg "https://picsum.photos/seed/testbed$i/$w/$h"
done

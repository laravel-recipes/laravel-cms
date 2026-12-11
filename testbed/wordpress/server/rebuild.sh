#!/usr/bin/env bash
# usage: rebuild.sh <site-dir> <spec.json>   (run on the server as forge; reads the shared user password on stdin)
# Empties the site's content and users (keeping the first admin), then loads the spec.
set -eu
site=$1; spec=$(realpath "$2")
read -r WP_TESTBED_USER_PASSWORD || true
export WP_TESTBED_USER_PASSWORD
cd "$HOME/$site"
wp() { command wp "$@" 2> >(grep -v 'Wordfence WAF' >&2); }
admin=$(wp user list --role=administrator --orderby=ID --order=ASC --field=ID | head -1)
others=$(wp user list --field=ID | grep -vx "$admin" || true)
[ -n "$others" ] && wp user delete $others --reassign="$admin" --yes >/dev/null
wp site empty --uploads --yes >/dev/null 2>&1 || wp db query "DELETE FROM $(wp db prefix)posts; DELETE FROM $(wp db prefix)postmeta; DELETE FROM $(wp db prefix)comments; DELETE FROM $(wp db prefix)commentmeta; DELETE FROM $(wp db prefix)term_relationships; DELETE FROM $(wp db prefix)termmeta; DELETE FROM $(wp db prefix)term_taxonomy; DELETE FROM $(wp db prefix)terms;" && rm -rf wp-content/uploads/[0-9][0-9][0-9][0-9]
wp post delete $(wp post list --post_type=wp_navigation,wpforms,give_forms,wpcf7_contact_form,mc4wp-form,acf-field-group,acf-field,tribe_venue,tribe_organizer,product_variation,shop_order,guest-author --post_status=any --format=ids) --force >/dev/null 2>&1 || true
# A plugin's shutdown hook can throw "Invalid post" for a post the reset just deleted; setup's own work is done by then.
wp eval-file "$HOME/testbed/setup.php" "$spec" || echo "setup exited non-zero; continuing"
wp plugin is-active redirection && wp redirection database install >/dev/null
wp eval-file "$HOME/testbed/load.php" "$spec" "$HOME/testbed/photos"
wp rewrite flush >/dev/null
wp cache flush >/dev/null 2>&1 || true

#!/usr/bin/env bash
# usage: plugins.sh <site-dir> <theme> <plugin...>   (run on the server as forge)
set -u
cd "$HOME/$1" || exit 1; shift
theme=$1; shift
mkdir -p wp-content/mu-plugins && cp "$HOME/testbed/no-mail.php" wp-content/mu-plugins/
[ "$theme" != "-" ] && { wp theme is-installed "$theme" || wp theme install "$theme" --quiet; wp theme activate "$theme"; }
for p in "$@"; do
  for try in 1 2 3; do wp plugin is-installed "$p" 2>/dev/null && break; wp plugin install "$p" --quiet >/dev/null 2>&1 || sleep 3; done
  wp plugin activate "$p" 2>&1 | grep -v '^Success' | tail -2
done
wp plugin delete hello akismet --quiet 2>/dev/null
echo "== $(basename "$PWD"): theme $(wp theme list --status=active --field=name), $(wp plugin list --status=active --format=count) active plugins"

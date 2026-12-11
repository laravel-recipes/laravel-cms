"""usage: python3 build.py <site-module> <out.json>"""
import importlib
import sys

from common import dump

mod = importlib.import_module(sys.argv[1])
spec = mod.build()
dump(spec, sys.argv[2])
print(f"{sys.argv[1]}: {len(spec.get('users', []))} users, {len(spec.get('media', []))} media, "
      f"{len(spec.get('posts', []))} posts, {len(spec.get('events', []))} events, {len(spec.get('products', []))} products")

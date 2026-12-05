#!/usr/bin/env python3
# Usage: snapshot-page.py web/dist snapshot.json out.html [workspace-href] [brand]
# workspace-href: the page with the server-rendered views (Map, Traces, Context,
# Inventory), linked from the tab strip; omit for a standalone page.
# snapshot.json comes from skills-view-snapshot (a scrub, showcase skills only).
# Assemble one self-contained page: the built Solid app with its CSS (fonts as
# data URIs), JS inline, and the scrubbed snapshot as <script id="snapshot">.
import base64, re, sys, pathlib
dist = pathlib.Path(sys.argv[1]); snap = pathlib.Path(sys.argv[2]).read_text(); out = pathlib.Path(sys.argv[3])
ws = sys.argv[4] if len(sys.argv) > 4 else ''
ws_attr = f' data-workspace="{ws}"' if re.fullmatch(r'[\w./-]*', ws) and ws else ''
brand = sys.argv[5] if len(sys.argv) > 5 else ''
if brand and re.fullmatch(r'[\w.-]+', brand): ws_attr += f' data-brand="{brand}"'
assets = dist / 'assets'
css = next(assets.glob('index-*.css')).read_text()
js = next(assets.glob('index-*.js')).read_text()
def font(m):
    name = m.group(1)
    if name.endswith('.woff'):
        return 'url(data:font/woff;base64,)'  # woff2 is enough; empty fallback is skipped by the browser
    data = base64.b64encode((assets / name).read_bytes()).decode()
    return f'url(data:font/woff2;base64,{data})'
css = re.sub(r'url\(\./([^)]+)\)', font, css)
css = re.sub(r',\s*url\(data:font/woff;base64,\)\s*format\("woff"\)', '', css)
snap = snap.strip().replace('</', '<\\/')
js = js.replace('</script', '<\\/script')
html = f'''<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><meta name="color-scheme" content="dark"></head>
<title>{'Skills Workspace' if ws else 'Skills Workspace App'}</title>
<style>{css}
html,body{{height:100%}} body{{margin:0}}</style>
<body class="bg-bg text-ink font-ui">
<div id="root"></div>
<script type="application/json" id="snapshot"{ws_attr}>{snap}</script>
<script type="module">{js}</script>
'''
out.write_text(html)
print(out, len(html))
